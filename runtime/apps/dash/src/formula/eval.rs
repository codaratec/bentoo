// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
use super::{
    date, functions,
    parser::{self, Node},
    types::*,
};
use serde_json::{json, Value};
use std::cmp::Ordering;
use std::collections::BTreeMap;

pub struct EvalCtx {
    pub cols: Vec<(String, VecData)>,
    pub n: usize,
    pub wall: Option<date::Temporal>,
}
pub const CONDITIONAL: &[&str] = &["SUMIF", "COUNTIF", "AVERAGEIF"];
pub const MULTI: &[&str] = &["SUMIFS", "COUNTIFS", "AVERAGEIFS", "MINIFS", "MAXIFS"];
pub const LOOKUPS: &[&str] = &[
    "XLOOKUP", "XMATCH", "VLOOKUP", "HLOOKUP", "INDEX", "MATCH", "LOOKUP",
];
pub const SHAPED: &[&str] = &["FILTER", "UNIQUE", "SORT", "SUBTOTAL", "TRANSPOSE"];
pub const COUNTING: &[&str] = &["COUNT", "COUNTA", "COUNTBLANK", "COUNTUNIQUE"];
fn scalar(c: Cell) -> EvalValue {
    EvalValue::Scalar(c)
}
fn name_error(name: &str) -> Cell {
    error("#NAME?", format!("unknown name \"{name}\""))
}
fn carry(values: Vec<Cell>, from: &[&EvalValue]) -> VecData {
    let cols = from.iter().find_map(|v| match v {
        EvalValue::Vector(v) if v.values.len() == values.len() => v.cols.filter(|c| *c > 1),
        _ => None,
    });
    VecData {
        values,
        cols,
        hidden: None,
    }
}
fn vector_values(
    n: usize,
    host: &mut Host,
    mut f: impl FnMut(usize, &mut Host) -> Cell,
) -> Vec<Cell> {
    if !host.charge(n, 0) {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let c = f(i, host);
        if !host.charge(0, text_cost(&c)) {
            return Vec::new();
        }
        out.push(c);
    }
    out
}
fn map_one(
    value: EvalValue,
    host: &mut Host,
    mut f: impl FnMut(&Cell, &mut Host) -> Cell,
) -> EvalValue {
    match &value {
        EvalValue::Scalar(c) => scalar(f(c, host)),
        EvalValue::Vector(v) => EvalValue::Vector(carry(
            vector_values(v.values.len(), host, |i, host| f(&v.values[i], host)),
            &[&value],
        )),
    }
}
fn is_text(value: &Cell) -> bool {
    matches!(value, Cell::Text(_) | Cell::Utf16(_))
}
fn string_compare(a: &Cell, b: &Cell) -> Ordering {
    utf16(a).cmp(&utf16(b))
}
pub fn binary_one(op: &str, x: &Cell, y: &Cell, host: &mut Host) -> Cell {
    if x.is_error() {
        return x.clone();
    }
    if y.is_error() {
        return y.clone();
    }
    if op == "&" {
        if !host.charge(0, utf16(x).len().saturating_add(utf16(y).len())) {
            return simple_error("#HOST!");
        }
        let mut units = utf16(x);
        units.extend(utf16(y));
        return from_utf16(units);
    }
    if op == "=" || op == "<>" {
        let eq = functions::loose_eq(x, y, host);
        return Cell::Bool(if op == "=" { eq } else { !eq });
    }
    if ["<", ">", "<=", ">="].contains(&op) {
        let comparison = if let Some(c) = date::compare_temporal(x, y) {
            Some(c)
        } else if is_text(x) && is_text(y) {
            Some(match string_compare(x, y) {
                Ordering::Less => -1.0,
                Ordering::Equal => 0.0,
                Ordering::Greater => 1.0,
            })
        } else {
            let a = match num(x, host) {
                Ok(n) => n,
                Err(e) => return e,
            };
            let b = match num(y, host) {
                Ok(n) => n,
                Err(e) => return e,
            };
            if a == b {
                Some(0.0)
            } else if a < b {
                Some(-1.0)
            } else if a > b {
                Some(1.0)
            } else {
                None
            }
        };
        return Cell::Bool(comparison.is_some_and(|c| match op {
            "<" => c < 0.0,
            ">" => c > 0.0,
            "<=" => c <= 0.0,
            _ => c >= 0.0,
        }));
    }
    if op == "+" || op == "-" {
        let a = if date::read_temporal(x).is_some() {
            None
        } else {
            num(x, host).ok()
        };
        let b = if date::read_temporal(y).is_some() {
            None
        } else {
            num(y, host).ok()
        };
        if let Some(answer) = date::temporal_arith(op, x, y, a, b) {
            return answer;
        }
    }
    let a = match num(x, host) {
        Ok(n) => n,
        Err(e) => return e,
    };
    let b = match num(y, host) {
        Ok(n) => n,
        Err(e) => return e,
    };
    Cell::Number(match op {
        "+" => a + b,
        "-" => a - b,
        "*" => a * b,
        "/" if b == 0.0 => return simple_error("#DIV/0!"),
        "/" => a / b,
        "^" => functions::power(a, b),
        _ => return value_error(format!("unknown operator {op}")),
    })
}
fn binop(op: &str, left: EvalValue, right: EvalValue, host: &mut Host) -> EvalValue {
    let n = match &left {
        EvalValue::Vector(v) => Some(v.values.len()),
        _ => match &right {
            EvalValue::Vector(v) => Some(v.values.len()),
            _ => None,
        },
    };
    if let Some(n) = n {
        let values = vector_values(n, host, |i, host| {
            binary_one(op, &at(&left, i), &at(&right, i), host)
        });
        EvalValue::Vector(carry(values, &[&left, &right]))
    } else {
        scalar(binary_one(
            op,
            &raw_arg(&[left], 0),
            &raw_arg(&[right], 0),
            host,
        ))
    }
}
fn matches(value: &Cell, criterion: &Cell, host: &mut Host) -> bool {
    if has_unpaired(criterion) {
        host.get(
            "compatibility",
            json!({"reason":"UTF16 criterion diagnostic compatibility"}),
        );
        return false;
    }
    let raw = str(criterion);
    let c = date::trim(&raw);
    let op = ["<=", ">=", "<>", "<", ">", "="]
        .into_iter()
        .find(|op| c.starts_with(op));
    let Some(op) = op else {
        return functions::loose_eq(value, criterion, host);
    };
    let rest = c[op.len()..]
        .trim_start_matches(date::js_space)
        .split(['\n', '\r', '\u{2028}', '\u{2029}'])
        .next()
        .unwrap_or("");
    let target = if rest.is_empty() {
        Cell::Null
    } else if ["0x", "0b", "0o"]
        .iter()
        .any(|prefix| date::trim(rest).to_ascii_lowercase().starts_with(prefix))
    {
        host.get("criterionNumber", json!({"text":rest}))
            .and_then(|v| Cell::from_wire(&v))
            .filter(|v| matches!(v,Cell::Number(n)if n.is_finite()))
            .unwrap_or_else(|| Cell::Text(rest.into()))
    } else if let Ok(n) = date::trim(rest).parse::<f64>() {
        if n.is_finite() {
            Cell::Number(n)
        } else {
            Cell::Text(rest.into())
        }
    } else {
        Cell::Text(rest.into())
    };
    boolean(&binary_one(op, value, &target, host))
}
fn cell_at(v: &VecData, r: f64, c: f64) -> Cell {
    let (_, cols) = shape(v);
    let at = r * cols as f64 + c;
    if !at.is_finite() || at < 0.0 || at.fract() != 0.0 {
        return Cell::Null;
    }
    v.values
        .get(at as usize)
        .cloned()
        .filter(|c| !matches!(c, Cell::Undefined))
        .unwrap_or(Cell::Null)
}
fn find_index(hay: &[Cell], needle: &Cell, approx: bool, host: &mut Host) -> isize {
    let mut best = -1;
    for (i, value) in hay.iter().enumerate() {
        if !approx {
            if functions::loose_eq(value, needle, host) {
                return i as isize;
            }
        } else if matches!(binary_one("<=", value, needle, host), Cell::Bool(true)) {
            best = i as isize
        }
    }
    best
}
fn lower(c: &Cell, host: &mut Host) -> Cell {
    functions::case_text(c, false, host)
}
fn lookup_order(x: &Cell, y: &Cell, host: &mut Host) -> Result<f64, Cell> {
    if x.is_error() {
        return Err(x.clone());
    }
    if y.is_error() {
        return Err(y.clone());
    }
    if let Some(c) = date::compare_temporal(x, y) {
        return Ok(if c == 0.0 { 0.0 } else { c.signum() });
    }
    if is_text(x) && is_text(y) {
        return Ok(match string_compare(&lower(x, host), &lower(y, host)) {
            Ordering::Less => -1.0,
            Ordering::Equal => 0.0,
            Ordering::Greater => 1.0,
        });
    }
    let a = num(x, host)?;
    let b = num(y, host)?;
    let c = a - b;
    Ok(if c == 0.0 { c } else { c.signum() })
}
#[derive(Clone, Copy)]
enum Wild {
    Many,
    One,
    Unit(u16),
}
fn wildcard(pattern: &Cell, value: &Cell, host: &mut Host) -> bool {
    let p = utf16(&lower(pattern, host));
    let value = utf16(&lower(value, host));
    let mut tokens = Vec::new();
    let mut i = 0;
    while i < p.len() {
        let c = p[i];
        if c == 126 && p.get(i + 1).is_some_and(|c| [126, 63, 42].contains(c)) {
            i += 1;
            tokens.push(Wild::Unit(p[i]));
        } else if c == 42 {
            if !matches!(tokens.last(), Some(Wild::Many)) {
                tokens.push(Wild::Many)
            }
        } else {
            tokens.push(if c == 63 { Wild::One } else { Wild::Unit(c) })
        }
        i += 1
    }
    let (mut at, mut token, mut star, mut retry) = (0, 0, None, 0);
    while at < value.len() {
        if !host.work(1) {
            return false;
        }
        match tokens.get(token) {
            Some(Wild::One) => {
                at += 1;
                token += 1
            }
            Some(Wild::Unit(c)) if *c == value[at] => {
                at += 1;
                token += 1
            }
            Some(Wild::Many) => {
                star = Some(token);
                token += 1;
                retry = at
            }
            _ => {
                if let Some(s) = star {
                    token = s + 1;
                    retry += 1;
                    at = retry
                } else {
                    return false;
                }
            }
        }
    }
    while matches!(tokens.get(token), Some(Wild::Many)) {
        token += 1
    }
    token == tokens.len()
}
fn modern_match(
    hay: &[Cell],
    needle: &Cell,
    mode: &Cell,
    search: &Cell,
    host: &mut Host,
) -> Result<isize, Cell> {
    if needle.is_error() {
        return Err(needle.clone());
    }
    let mm = num(
        &if mode.is_nullish() {
            Cell::Number(0.0)
        } else {
            mode.clone()
        },
        host,
    )?;
    let sm = num(
        &if search.is_nullish() {
            Cell::Number(1.0)
        } else {
            search.clone()
        },
        host,
    )?;
    if ![0.0, -1.0, 1.0, 2.0].contains(&mm) || ![1.0, -1.0, 2.0, -2.0].contains(&sm) {
        return Err(value_error(
            "lookup match mode must be 0, -1, 1 or 2, and search mode 1, -1, 2 or -2",
        ));
    }
    if sm.abs() == 2.0 {
        for pair in hay.windows(2) {
            let c = lookup_order(&pair[0], &pair[1], host)?;
            if (sm == 2.0 && c > 0.0) || (sm == -2.0 && c < 0.0) {
                return Err(value_error("binary lookup needs a sorted lookup range"));
            }
        }
    }
    let mut best: Option<usize> = None;
    for step in 0..hay.len() {
        let i = if sm < 0.0 { hay.len() - step - 1 } else { step };
        let x = &hay[i];
        if x.is_error() {
            return Err(x.clone());
        }
        if if mm == 2.0 {
            wildcard(needle, x, host)
        } else {
            functions::loose_eq(x, needle, host)
        } {
            return Ok(i as isize);
        }
        if mm != -1.0 && mm != 1.0 {
            continue;
        }
        let Ok(c) = lookup_order(x, needle, host) else {
            continue;
        };
        if (mm == -1.0 && c < 0.0) || (mm == 1.0 && c > 0.0) {
            if let Some(old) = best {
                if let Ok(c) = lookup_order(x, &hay[old], host) {
                    if (mm == -1.0 && c > 0.0) || (mm == 1.0 && c < 0.0) {
                        best = Some(i)
                    }
                }
            } else {
                best = Some(i)
            }
        }
    }
    Ok(best.map_or(-1, |i| i as isize))
}
fn lookup(name: &str, args: &[EvalValue], host: &mut Host) -> EvalValue {
    let one = |c| scalar(c);
    let a = |i| raw_arg(args, i);
    if name == "MATCH" {
        let approx = num(
            &if a(2).is_nullish() {
                Cell::Number(0.0)
            } else {
                a(2)
            },
            host,
        ) != Ok(0.0);
        let index = find_index(
            &as_vec(args.get(1).unwrap_or(&scalar(Cell::Undefined))).values,
            &a(0),
            approx,
            host,
        );
        return one(if index < 0 {
            simple_error("#N/A")
        } else {
            Cell::Number(index as f64 + 1.0)
        });
    }
    let vector = |i| {
        args.get(i)
            .map(as_vec)
            .unwrap_or_else(|| VecData::plain(vec![Cell::Undefined]))
    };
    if name == "INDEX" {
        let v = vector(0);
        let n = match num(&a(1), host) {
            Ok(n) => n,
            Err(e) => return one(e),
        };
        if args.len() > 2 {
            let c = match num(&a(2), host) {
                Ok(n) => n,
                Err(e) => return one(e),
            };
            return one(cell_at(&v, n - 1.0, c - 1.0));
        }
        return one(if n >= 1.0 && n <= v.values.len() as f64 {
            if n.fract() == 0.0 {
                v.values[n as usize - 1].clone()
            } else {
                Cell::Undefined
            }
        } else {
            error("#REF!", "index is outside the range")
        });
    }
    if name == "XLOOKUP" || name == "XMATCH" {
        if args.len() < if name == "XMATCH" { 2 } else { 3 } {
            return one(value_error(format!(
                "{name} needs a lookup value and ranges"
            )));
        }
        let hay = vector(1);
        let (rows, cols) = shape(&hay);
        if rows > 1 && cols > 1 {
            return one(value_error("lookup range must be one row or one column"));
        }
        let index = match modern_match(
            &hay.values,
            &a(0),
            &a(if name == "XMATCH" { 2 } else { 4 }),
            &a(if name == "XMATCH" { 3 } else { 5 }),
            host,
        ) {
            Ok(i) => i,
            Err(e) => return one(e),
        };
        if name == "XMATCH" {
            return one(if index < 0 {
                simple_error("#N/A")
            } else {
                Cell::Number(index as f64 + 1.0)
            });
        }
        let result = vector(2);
        let (rr, rc) = shape(&result);
        let vertical = cols == 1;
        if (if vertical { rr } else { rc }) != hay.values.len() {
            return one(value_error(
                "lookup and return ranges must have matching lengths",
            ));
        }
        if index < 0 {
            return args
                .get(3)
                .cloned()
                .unwrap_or_else(|| one(simple_error("#N/A")));
        }
        let values = if vertical {
            let start = index as usize * rc;
            result.values[start..(start + rc).min(result.values.len())].to_vec()
        } else {
            (0..rr)
                .map(|r| cell_at(&result, r as f64, index as f64))
                .collect()
        };
        return if values.len() == 1 {
            one(values[0].clone())
        } else {
            EvalValue::Vector(VecData {
                values,
                cols: if vertical { Some(rc) } else { None },
                hidden: None,
            })
        };
    }
    if name == "LOOKUP" {
        let hay = vector(1);
        let index = find_index(&hay.values, &a(0), true, host);
        let result = if a(2).is_nullish() { hay } else { vector(2) };
        return one(if index < 0 {
            simple_error("#N/A")
        } else {
            result
                .values
                .get(index as usize)
                .cloned()
                .filter(|c| !c.is_nullish())
                .unwrap_or(Cell::Null)
        });
    }
    let grid = vector(1);
    let (rows, cols) = shape(&grid);
    let n = match num(&a(2), host) {
        Ok(n) => n,
        Err(e) => return one(e),
    };
    if name == "HLOOKUP" {
        if n < 1.0 || n > rows as f64 {
            return one(error(
                "#REF!",
                format!("row {} is outside a {rows}-row range", js_number(n)),
            ));
        }
        let first = (0..cols)
            .map(|c| cell_at(&grid, 0.0, c as f64))
            .collect::<Vec<_>>();
        let index = find_index(
            &first,
            &a(0),
            !matches!(a(3), Cell::Undefined) && boolean(&a(3)),
            host,
        );
        return one(if index < 0 {
            simple_error("#N/A")
        } else {
            cell_at(&grid, n - 1.0, index as f64)
        });
    }
    if n < 1.0 || n > cols as f64 {
        return one(error(
            "#REF!",
            format!("column {} is outside a {cols}-column range", js_number(n)),
        ));
    }
    let first = (0..rows)
        .map(|r| cell_at(&grid, r as f64, 0.0))
        .collect::<Vec<_>>();
    let index = find_index(
        &first,
        &a(0),
        !matches!(a(3), Cell::Undefined) && boolean(&a(3)),
        host,
    );
    one(if index < 0 {
        simple_error("#N/A")
    } else {
        cell_at(&grid, index as f64, n - 1.0)
    })
}
fn units(v: &VecData, by_column: bool) -> Vec<Vec<Cell>> {
    let (rows, cols) = shape(v);
    (0..if by_column { cols } else { rows })
        .map(|i| {
            (0..if by_column { rows } else { cols })
                .map(|j| {
                    if by_column {
                        cell_at(v, j as f64, i as f64)
                    } else {
                        cell_at(v, i as f64, j as f64)
                    }
                })
                .collect()
        })
        .collect()
}
fn join_units(units: Vec<Vec<Cell>>, by_column: bool) -> VecData {
    if units.is_empty() {
        return VecData::default();
    }
    let width = if by_column {
        units.len()
    } else {
        units[0].len()
    };
    let values = if by_column {
        (0..units[0].len() * width)
            .map(|i| units[i % width][i / width].clone())
            .collect()
    } else {
        units.into_iter().flatten().collect()
    };
    VecData {
        values,
        cols: if width > 1 { Some(width) } else { None },
        hidden: None,
    }
}
fn empty_array() -> EvalValue {
    scalar(error("#CALC!", "the array has no results"))
}
fn unique_key(c: &Cell, host: &mut Host) -> Value {
    match c {
        Cell::Text(_) | Cell::Utf16(_) => json!(["s", lower(c, host).wire()]),
        Cell::Number(n) => json!([
            "number",
            if n.is_finite() {
                json!(if *n == 0.0 { 0.0 } else { *n })
            } else {
                Value::Null
            }
        ]),
        Cell::Bool(b) => json!(["boolean", b]),
        Cell::Undefined => json!(["undefined", null]),
        _ => json!(["object", null]),
    }
}
fn rank(c: &Cell) -> u8 {
    match c {
        Cell::Null | Cell::Undefined => 3,
        Cell::Text(s) if s.is_empty() => 3,
        Cell::Number(_) => 0,
        Cell::Text(_) | Cell::Utf16(_) => 1,
        _ => 2,
    }
}
fn shaped(name: &str, args: &[EvalValue], host: &mut Host) -> EvalValue {
    if let Some(EvalValue::Vector(v)) = args.first() {
        let (r, c) = shape(v);
        if !host.charge(r.saturating_mul(c).saturating_mul(2), 0) {
            return scalar(simple_error("#HOST!"));
        }
    }
    let vector = |i| {
        args.get(i)
            .map(as_vec)
            .unwrap_or_else(|| VecData::plain(vec![Cell::Undefined]))
    };
    let a = |i| raw_arg(args, i);
    if name == "FILTER" {
        if args.len() < 2 {
            return scalar(value_error("FILTER needs an array and an include mask"));
        }
        let v = vector(0);
        let mask = vector(1);
        if let Some(e) = mask.values.iter().find(|c| c.is_error()) {
            return scalar(e.clone());
        }
        let (rows, cols) = shape(&v);
        let (mr, mc) = shape(&mask);
        let by_column = mr == 1 && mc == cols && !(mc == 1 && mr == rows);
        if !(by_column || mc == 1 && mr == rows) {
            return scalar(value_error(
                "FILTER mask must match the array height or width",
            ));
        }
        let groups = units(&v, by_column);
        let mut selected = Vec::new();
        for (i, c) in mask.values.iter().enumerate() {
            let keep = if let Cell::Bool(b) = c {
                *b
            } else {
                match num(c, host) {
                    Ok(n) => n != 0.0 && !n.is_nan(),
                    Err(e) => return scalar(e),
                }
            };
            if keep {
                selected.push(groups[i].clone())
            }
        }
        return if selected.is_empty() {
            args.get(2)
                .cloned()
                .filter(|v| !matches!(v,EvalValue::Scalar(c)if c.is_nullish()))
                .unwrap_or_else(empty_array)
        } else {
            EvalValue::Vector(join_units(selected, by_column))
        };
    }
    if name == "UNIQUE" {
        if args.is_empty() {
            return scalar(value_error("UNIQUE needs an array"));
        }
        let v = vector(0);
        let by_column = boolean(&a(1));
        let once = boolean(&a(2));
        if let Some(e) = v.values.iter().find(|c| c.is_error()).cloned().or_else(|| {
            args.iter().skip(1).find_map(|v| {
                if let EvalValue::Scalar(c) = v {
                    if c.is_error() {
                        Some(c.clone())
                    } else {
                        None
                    }
                } else {
                    None
                }
            })
        }) {
            return scalar(e);
        }
        let mut groups: Vec<(String, Vec<Cell>, usize)> = Vec::new();
        let mut keys = BTreeMap::<String, usize>::new();
        for unit in units(&v, by_column) {
            let key = serde_json::to_string(
                &unit.iter().map(|c| unique_key(c, host)).collect::<Vec<_>>(),
            )
            .unwrap();
            if let Some(index) = keys.get(&key).copied() {
                groups[index].2 += 1
            } else {
                keys.insert(key.clone(), groups.len());
                groups.push((key, unit, 1))
            }
        }
        let selected = groups
            .into_iter()
            .filter(|g| !once || g.2 == 1)
            .map(|g| g.1)
            .collect::<Vec<_>>();
        return if selected.is_empty() {
            empty_array()
        } else {
            EvalValue::Vector(join_units(selected, by_column))
        };
    }
    if name == "SORT" {
        if args.is_empty() {
            return scalar(value_error("SORT needs an array"));
        }
        let v = vector(0);
        if v.values
            .iter()
            .any(|c| matches!(c,Cell::Number(n)if n.is_nan()))
        {
            host.get("compatibility", json!({"reason":"NaN sort compatibility"}));
            return scalar(simple_error("#HOST!"));
        }
        let index = match num(
            &if a(1).is_nullish() {
                Cell::Number(1.0)
            } else {
                a(1)
            },
            host,
        ) {
            Ok(n) => n,
            Err(e) => return scalar(e),
        };
        let order = match num(
            &if a(2).is_nullish() {
                Cell::Number(1.0)
            } else {
                a(2)
            },
            host,
        ) {
            Ok(n) => n,
            Err(e) => return scalar(e),
        };
        if let Some(e) = v.values.iter().find(|c| c.is_error()).cloned().or_else(|| {
            args.iter().skip(3).find_map(|v| {
                if let EvalValue::Scalar(c) = v {
                    if c.is_error() {
                        Some(c.clone())
                    } else {
                        None
                    }
                } else {
                    None
                }
            })
        }) {
            return scalar(e);
        }
        let by_column = boolean(&a(3));
        let (rows, cols) = shape(&v);
        if index.fract() != 0.0
            || !index.is_finite()
            || index < 1.0
            || index > if by_column { rows } else { cols } as f64
            || ![1.0, -1.0].contains(&order)
        {
            return scalar(value_error(
                "SORT needs a valid sort index and order 1 or -1",
            ));
        }
        let mut groups = units(&v, by_column);
        let index = index as usize - 1;
        groups.sort_by(|a, b| {
            let x = &a[index];
            let y = &b[index];
            let rx = rank(x);
            let ry = rank(y);
            let cmp = if rx != ry {
                rx.cmp(&ry)
            } else if rx == 3 {
                Ordering::Equal
            } else if is_text(x) {
                string_compare(&lower(x, host), &lower(y, host))
            } else {
                let xn = match x {
                    Cell::Number(n) => *n,
                    Cell::Bool(b) if *b => 1.0,
                    _ => 0.0,
                };
                let yn = match y {
                    Cell::Number(n) => *n,
                    Cell::Bool(b) if *b => 1.0,
                    _ => 0.0,
                };
                if xn == yn {
                    Ordering::Equal
                } else if xn < yn {
                    Ordering::Less
                } else {
                    Ordering::Greater
                }
            };
            if order == -1.0 {
                cmp.reverse()
            } else {
                cmp
            }
        });
        return if groups.is_empty() {
            empty_array()
        } else {
            EvalValue::Vector(join_units(groups, by_column))
        };
    }
    if name == "SUBTOTAL" {
        let k = match num(&a(0), host) {
            Ok(n) => n,
            Err(e) => return scalar(e),
        };
        if k.fract() != 0.0 || !((1.0..=11.0).contains(&k) || (101.0..=111.0).contains(&k)) {
            return scalar(value_error(format!("SUBTOTAL's first argument says WHICH total: 1-11, or 101-111 to say the same thing about a filtered view. {} is neither (109 is SUM, which is what Excel writes into a table's totals row).",js_number(k))));
        }
        if args.len() < 2 {
            return scalar(value_error("SUBTOTAL needs something to total"));
        }
        let names = [
            "AVERAGE", "COUNT", "COUNTA", "MAX", "MIN", "PRODUCT", "STDEV", "STDEVP", "SUM", "VAR",
            "VARP",
        ];
        let name = names[if k > 100.0 {
            k as usize - 101
        } else {
            k as usize - 1
        }];
        let mut values = Vec::new();
        for v in args.iter().skip(1) {
            match v {
                EvalValue::Scalar(c) => values.push(c.clone()),
                EvalValue::Vector(v) => values.extend(
                    v.values
                        .iter()
                        .enumerate()
                        .filter(|(i, _)| {
                            !v.hidden
                                .as_ref()
                                .and_then(|m| m.get(*i))
                                .copied()
                                .unwrap_or(false)
                        })
                        .map(|(_, c)| c.clone()),
                ),
            }
        }
        if !COUNTING.contains(&name) {
            if let Some(e) = values.iter().find(|c| c.is_error()) {
                return scalar(e.clone());
            }
        }
        return scalar(
            functions::aggregate(name, &values, host).unwrap_or_else(|| name_error(name)),
        );
    }
    let value = args
        .first()
        .cloned()
        .unwrap_or_else(|| scalar(Cell::Undefined));
    match value {
        EvalValue::Scalar(c) => scalar(if c.is_nullish() { Cell::Null } else { c }),
        EvalValue::Vector(v) => {
            if v.values.is_empty() {
                return scalar(value_error("TRANSPOSE was given nothing to transpose"));
            }
            let (rows, cols) = shape(&v);
            let mut values = vec![Cell::Null; rows * cols];
            for r in 0..rows {
                for c in 0..cols {
                    values[c * rows + r] = cell_at(&v, r as f64, c as f64)
                }
            }
            EvalValue::Vector(VecData {
                values,
                cols: if rows > 1 { Some(rows) } else { None },
                hidden: None,
            })
        }
    }
}
fn aggregate_args(
    name: &str,
    args: &[Node],
    ctx: &EvalCtx,
    host: &mut Host,
) -> Result<Vec<Cell>, Cell> {
    let mut values = Vec::new();
    for node in args {
        let v = eval_node(node, ctx, host);
        if let EvalValue::Vector(v) = v {
            values.extend(v.values);
            continue;
        }
        let EvalValue::Scalar(v) = v else {
            unreachable!()
        };
        if ["COUNTA", "COUNTBLANK", "COUNTUNIQUE"].contains(&name)
            || v.is_error()
            || matches!(v, Cell::Null | Cell::Number(_))
        {
            values.push(v);
            continue;
        }
        match num(&v, host) {
            Ok(n) => values.push(Cell::Number(n)),
            Err(_) if name == "COUNT" => {}
            Err(e) => return Err(e),
        }
    }
    Ok(values)
}
fn scalar_call(name: &str, args: &[Cell], host: &mut Host) -> Cell {
    if args.iter().any(has_unpaired)
        && ![
            "TRUE",
            "FALSE",
            "IFS",
            "SWITCH",
            "XOR",
            "IFNA",
            "CHOOSE",
            "IF",
            "AND",
            "OR",
            "NOT",
            "IFERROR",
            "ISBLANK",
            "ISNUMBER",
            "ISTEXT",
            "ISERROR",
            "CONCAT",
            "CONCATENATE",
            "LEN",
            "LEFT",
            "RIGHT",
            "MID",
            "LOWER",
            "UPPER",
            "TRIM",
            "SUBSTITUTE",
            "FIND",
            "SEARCH",
            "REPLACE",
            "REPT",
            "PROPER",
        ]
        .contains(&name)
    {
        host.get(
            "compatibility",
            json!({"reason":"UTF16 formula diagnostic compatibility"}),
        );
        return simple_error("#HOST!");
    }
    functions::scalar(name, args, host).unwrap()
}
fn call(name: &str, args: &[Node], ctx: &EvalCtx, host: &mut Host) -> EvalValue {
    if host.exhausted {
        return scalar(simple_error("#HOST!"));
    }
    if name == "TODAY" || name == "NOW" {
        return scalar(if let Some(t) = &ctx.wall {
            date::write_temporal(if name == "TODAY" {
                date::Temporal {
                    kind: "date".into(),
                    days: t.days.floor(),
                }
            } else {
                t.clone()
            })
        } else {
            value_error("the document has no readable time to show")
        });
    }
    if name == "NETWORKDAYS" || name == "WORKDAY" {
        let a = args
            .iter()
            .map(|n| eval_node(n, ctx, host))
            .collect::<Vec<_>>();
        if host.exhausted {
            return scalar(simple_error("#HOST!"));
        }
        if a.len() < 2 {
            return scalar(value_error(format!(
                "{name} needs a start and an {}",
                if name == "WORKDAY" {
                    "number of days"
                } else {
                    "end date"
                }
            )));
        }
        let hol = date::holiday_set(a.get(2));
        let f = |x: &Cell, y: &Cell, host: &mut Host| {
            if name == "NETWORKDAYS" {
                date::network_days(x, y, &hol)
            } else {
                date::work_day(x, y, &hol, host)
            }
        };
        if matches!(&a[0], EvalValue::Scalar(_)) && matches!(&a[1], EvalValue::Scalar(_)) {
            return scalar(f(&at(&a[0], 0), &at(&a[1], 0), host));
        }
        let n = a[..2]
            .iter()
            .filter_map(|v| {
                if let EvalValue::Vector(v) = v {
                    Some(v.values.len())
                } else {
                    None
                }
            })
            .max()
            .unwrap_or(0);
        let values = vector_values(n, host, |i, host| f(&at(&a[0], i), &at(&a[1], i), host));
        return EvalValue::Vector(carry(values, &[&a[0], &a[1]]));
    }
    if SHAPED.contains(&name) {
        let a = args
            .iter()
            .map(|n| eval_node(n, ctx, host))
            .collect::<Vec<_>>();
        if host.exhausted {
            return scalar(simple_error("#HOST!"));
        }
        return shaped(name, &a, host);
    }
    if functions::AGG_NAMES.contains(&name) {
        let values = match aggregate_args(name, args, ctx, host) {
            Ok(v) => v,
            Err(e) => return scalar(e),
        };
        if !COUNTING.contains(&name) {
            if let Some(e) = values.iter().find(|c| c.is_error()) {
                return scalar(e.clone());
            }
        }
        return scalar(functions::aggregate(name, &values, host).unwrap());
    }
    if CONDITIONAL.contains(&name) {
        let range = args
            .first()
            .map(|n| eval_node(n, ctx, host))
            .unwrap_or_else(|| scalar(Cell::Undefined));
        let crit = args
            .get(1)
            .map(|n| eval_node(n, ctx, host))
            .unwrap_or_else(|| scalar(Cell::Undefined));
        let sum = args
            .get(2)
            .map(|n| eval_node(n, ctx, host))
            .unwrap_or_else(|| range.clone());
        let rv = as_vec(&range);
        let sv = as_vec(&sum);
        let keep = rv
            .values
            .iter()
            .enumerate()
            .filter_map(|(i, x)| {
                if matches(x, &at(&crit, i), host) {
                    Some(i)
                } else {
                    None
                }
            })
            .collect::<Vec<_>>();
        if name == "COUNTIF" {
            return scalar(Cell::Number(keep.len() as f64));
        }
        let nums = keep
            .iter()
            .filter_map(|i| sv.values.get(*i).and_then(Cell::as_number))
            .collect::<Vec<_>>();
        return scalar(if name == "SUMIF" {
            Cell::Number(nums.iter().fold(0.0, |sum, n| sum + n))
        } else if nums.is_empty() {
            simple_error("#DIV/0!")
        } else {
            Cell::Number(nums.iter().fold(0.0, |sum, n| sum + n) / nums.len() as f64)
        });
    }
    if MULTI.contains(&name) {
        let counting = name == "COUNTIFS";
        let a = args
            .iter()
            .map(|n| eval_node(n, ctx, host))
            .collect::<Vec<_>>();
        if host.exhausted {
            return scalar(simple_error("#HOST!"));
        }
        let target = if counting {
            None
        } else {
            Some(
                a.first()
                    .map(as_vec)
                    .unwrap_or_else(|| VecData::plain(vec![Cell::Undefined])),
            )
        };
        let start = if counting { 0 } else { 1 };
        let pairs = (start..a.len().saturating_sub(1))
            .step_by(2)
            .map(|i| (as_vec(&a[i]), &a[i + 1]))
            .collect::<Vec<_>>();
        if pairs.is_empty() {
            return scalar(value_error(format!(
                "{name} needs at least one range and criterion"
            )));
        }
        let rows = pairs
            .iter()
            .map(|(r, _)| r.values.len())
            .chain(target.as_ref().map(|v| v.values.len()))
            .max()
            .unwrap_or(0);
        let keep = (0..rows)
            .filter(|i| {
                pairs.iter().all(|(r, c)| {
                    matches(r.values.get(*i).unwrap_or(&Cell::Null), &at(c, *i), host)
                })
            })
            .collect::<Vec<_>>();
        if counting {
            return scalar(Cell::Number(keep.len() as f64));
        }
        let values = keep
            .iter()
            .filter_map(|i| {
                target
                    .as_ref()
                    .unwrap()
                    .values
                    .get(*i)
                    .and_then(Cell::as_number)
            })
            .collect::<Vec<_>>();
        return scalar(if name == "SUMIFS" {
            Cell::Number(values.iter().fold(0.0, |sum, n| sum + n))
        } else if values.is_empty() {
            if name == "AVERAGEIFS" {
                simple_error("#DIV/0!")
            } else {
                Cell::Number(0.0)
            }
        } else if name == "AVERAGEIFS" {
            Cell::Number(values.iter().fold(0.0, |sum, n| sum + n) / values.len() as f64)
        } else {
            let mut result = values[0];
            for n in values.iter().skip(1) {
                if if name == "MINIFS" {
                    *n < result
                } else {
                    *n > result
                } {
                    result = *n
                }
            }
            Cell::Number(result)
        });
    }
    if LOOKUPS.contains(&name) {
        let a = args
            .iter()
            .map(|n| eval_node(n, ctx, host))
            .collect::<Vec<_>>();
        if host.exhausted {
            return scalar(simple_error("#HOST!"));
        }
        return lookup(name, &a, host);
    }
    if functions::RAW_NAMES.contains(&name) {
        let a = args
            .iter()
            .map(|n| eval_node(n, ctx, host))
            .collect::<Vec<_>>();
        if host.exhausted {
            return scalar(simple_error("#HOST!"));
        }
        for value in &a {
            if let EvalValue::Vector(v) = value {
                if !host.charge_vector(v) {
                    return scalar(simple_error("#HOST!"));
                }
            }
        }
        return scalar(functions::raw(name, &a, host).unwrap());
    }
    if !functions::SCALAR_NAMES.contains(&name) {
        return scalar(name_error(name));
    }
    let a = args
        .iter()
        .map(|n| eval_node(n, ctx, host))
        .collect::<Vec<_>>();
    if host.exhausted {
        return scalar(simple_error("#HOST!"));
    }
    let width = a
        .iter()
        .filter_map(|v| {
            if let EvalValue::Vector(v) = v {
                Some(v.values.len())
            } else {
                None
            }
        })
        .max();
    if let Some(n) = width {
        let values = vector_values(n, host, |i, host| {
            scalar_call(name, &a.iter().map(|v| at(v, i)).collect::<Vec<_>>(), host)
        });
        EvalValue::Vector(carry(values, &a.iter().collect::<Vec<_>>()))
    } else {
        scalar(scalar_call(
            name,
            &a.iter().map(|v| at(v, 0)).collect::<Vec<_>>(),
            host,
        ))
    }
}
fn eval_node(node: &Node, ctx: &EvalCtx, host: &mut Host) -> EvalValue {
    if host.exhausted {
        return scalar(simple_error("#HOST!"));
    }
    match node {
        Node::Lit(c) => {
            if host.charge(1, text_cost(c)) {
                scalar(c.clone())
            } else {
                scalar(simple_error("#HOST!"))
            }
        }
        Node::Ref(name) => {
            if !host.work(ctx.cols.len()) {
                return scalar(simple_error("#HOST!"));
            }
            let lower = name.to_lowercase();
            ctx.cols
                .iter()
                .rev()
                .find(|(k, _)| k == name)
                .or_else(|| ctx.cols.iter().rev().find(|(k, _)| k == &lower))
                .map_or_else(
                    || scalar(name_error(name)),
                    |(_, v)| {
                        if host.charge_vector(v) {
                            EvalValue::Vector(v.clone())
                        } else {
                            scalar(simple_error("#HOST!"))
                        }
                    },
                )
        }
        Node::Neg(n) => {
            let value = eval_node(n, ctx, host);
            map_one(value, host, |c, host| match num(c, host) {
                Ok(n) => Cell::Number(-n),
                Err(e) => e,
            })
        }
        Node::Bin(op, l, r) => {
            let l = eval_node(l, ctx, host);
            let r = eval_node(r, ctx, host);
            if host.exhausted {
                return scalar(simple_error("#HOST!"));
            }
            binop(op, l, r, host)
        }
        Node::Call(name, args) => call(name, args, ctx, host),
    }
}
pub fn evaluate(source: &str, ctx: &EvalCtx, host: &mut Host) -> Result<VecData, ()> {
    if let Some(sheet) = parser::sheet_qualifier(source) {
        let e=error("#NAME?",format!("\"{sheet}\" is another sheet. This expression is computed over the columns of its own sheet only — a formula in a single CELL can reference another sheet, and a join step brings another sheet's rows across."));
        if !host.charge(ctx.n, ctx.n.saturating_mul(text_cost(&e))) {
            return Ok(VecData::default());
        }
        return Ok(VecData::plain(vec![e; ctx.n]));
    }
    let node = parser::parse(source)?;
    let result = match eval_node(&node, ctx, host) {
        EvalValue::Scalar(c) => {
            if host.charge(ctx.n, ctx.n.saturating_mul(text_cost(&c))) {
                VecData::plain(vec![c; ctx.n])
            } else {
                VecData::default()
            }
        }
        EvalValue::Vector(v) => v,
    };
    Ok(if let Some(message) = host.fault.take() {
        let error = value_error(message);
        if host.charge(ctx.n, ctx.n.saturating_mul(text_cost(&error))) {
            VecData::plain(vec![error; ctx.n])
        } else {
            VecData::default()
        }
    } else {
        result
    })
}
pub fn functions() -> Vec<String> {
    let mut names = functions::AGG_NAMES
        .iter()
        .chain(CONDITIONAL)
        .chain(MULTI)
        .chain(LOOKUPS)
        .chain(functions::RAW_NAMES)
        .chain(functions::SCALAR_NAMES)
        .chain(SHAPED)
        .copied()
        .chain(["TODAY", "NOW", "NETWORKDAYS", "WORKDAY"])
        .chain(parser::ALIASES.iter().map(|(a, _)| *a))
        .map(String::from)
        .collect::<Vec<_>>();
    names.sort();
    names
}
pub fn recalc(request: &Value, host: &mut Host) -> Result<Value, String> {
    let n = request["n"]
        .as_u64()
        .and_then(|n| usize::try_from(n).ok())
        .filter(|n| *n <= 1_000_000)
        .ok_or("compat")?;
    let columns = request["columns"]
        .as_array()
        .ok_or("invalid formula columns")?;
    let wall = request.get("wall").and_then(|v| {
        Some(date::Temporal {
            kind: v["kind"].as_str()?.into(),
            days: v["days"].as_f64()?,
        })
    });
    let mut ctx = EvalCtx {
        cols: Vec::new(),
        n,
        wall,
    };
    let mut formulas = Vec::new();
    let put = |ctx: &mut EvalCtx, key: String, v: VecData| {
        ctx.cols.push((key.to_lowercase(), v.clone()));
        ctx.cols.push((key, v));
    };
    for c in columns {
        let id = c["id"].as_str().ok_or("invalid column id")?.to_owned();
        let name = c["name"].as_str().ok_or("invalid column name")?.to_owned();
        if let Some(formula) = c["formula"].as_str().filter(|s| !s.is_empty()) {
            if formula.len() > 65536 {
                return Err("compat".into());
            }
            formulas.push((id, name, formula.to_owned()))
        } else {
            let values = VecData::from_wire(&c["values"]).ok_or("invalid base column values")?;
            for _ in 0..4 {
                if !host.charge_vector(&values) {
                    return Err("compat".into());
                }
            }
            put(&mut ctx, id, values.clone());
            put(&mut ctx, name, values);
        }
    }
    let mut deps = Vec::new();
    if !host.work(
        formulas
            .len()
            .saturating_mul(formulas.len())
            .saturating_mul(4),
    ) {
        return Err("compat".into());
    }
    for (id, _, source) in &formulas {
        let node = parser::parse(source).map_err(|_| "compat")?;
        let mut edges = Vec::new();
        for reference in parser::dependencies(&node) {
            if !host.work(formulas.len()) {
                return Err("compat".into());
            }
            let lower = reference.to_lowercase();
            if let Some((target, _, _)) = formulas
                .iter()
                .rev()
                .find(|(id, name, _)| id.to_lowercase() == lower || name.to_lowercase() == lower)
            {
                if !edges.contains(target) {
                    edges.push(target.clone());
                }
            }
        }
        deps.push((id.clone(), edges));
    }
    let mut queue = deps
        .iter()
        .filter(|(_, d)| d.is_empty())
        .map(|(id, _)| id.clone())
        .collect::<Vec<_>>();
    let mut order = Vec::new();
    let mut at = 0;
    while at < queue.len() {
        let id = queue[at].clone();
        at += 1;
        order.push(id.clone());
        for (other, edges) in &mut deps {
            if let Some(index) = edges.iter().position(|d| d == &id) {
                edges.remove(index);
                if edges.is_empty() {
                    queue.push(other.clone());
                }
            }
        }
    }
    let cycles = formulas
        .iter()
        .map(|(id, _, _)| id.clone())
        .filter(|id| !order.contains(id))
        .collect::<Vec<_>>();
    let mut values = Vec::new();
    for id in &order {
        let (_, name, source) = formulas.iter().find(|(key, _, _)| key == id).unwrap();
        let value = evaluate(source, &ctx, host).map_err(|_| "compat")?;
        if host.exhausted {
            return Err("compat".into());
        }
        for _ in 0..4 {
            if !host.charge_vector(&value) {
                return Err("compat".into());
            }
        }
        values.push(json!([id, value.wire()]));
        put(&mut ctx, id.clone(), value.clone());
        put(&mut ctx, name.clone(), value);
    }
    for id in &cycles {
        if !host.charge(n.saturating_mul(2), 0) {
            return Err("compat".into());
        }
        values.push(json!([
            id,
            VecData::plain(vec![simple_error("#CYCLE!"); n]).wire()
        ]));
    }
    Ok(json!({"values":values,"cycles":cycles,"order":order}))
}
