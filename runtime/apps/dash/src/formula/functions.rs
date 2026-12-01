// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native spreadsheet function library. Range versus scalar coercion follows
//! the persisted dash evaluator's rules; host requests only supply input and
//! locale/Unicode primitives, never formula evaluation.
use super::{date::*, types::*};
use serde_json::json;
use std::cmp::Ordering;
use std::collections::{BTreeSet, HashMap};

pub const AGG_NAMES: &[&str] = &[
    "VAR",
    "VARP",
    "STDEVP",
    "COUNTUNIQUE",
    "MODE",
    "SUM",
    "AVERAGE",
    "AVG",
    "MIN",
    "MAX",
    "COUNT",
    "COUNTA",
    "COUNTBLANK",
    "MEDIAN",
    "STDEV",
    "PRODUCT",
];
pub const RAW_NAMES: &[&str] = &[
    "NPV",
    "IRR",
    "PERCENTILE",
    "QUARTILE",
    "CORREL",
    "RANK",
    "SUMPRODUCT",
    "LARGE",
    "SMALL",
    "TEXTJOIN",
];
pub const SCALAR_NAMES: &[&str] = &[
    "TRUE",
    "FALSE",
    "IFS",
    "SWITCH",
    "XOR",
    "IFNA",
    "CHOOSE",
    "TEXT",
    "VALUE",
    "DATEVALUE",
    "SEARCH",
    "REPLACE",
    "PROPER",
    "REPT",
    "DATE",
    "TIME",
    "TIMEVALUE",
    "EOMONTH",
    "EDATE",
    "DAYS",
    "WEEKDAY",
    "DATEDIF",
    "HOUR",
    "MINUTE",
    "SECOND",
    "PMT",
    "FV",
    "PV",
    "IF",
    "AND",
    "OR",
    "NOT",
    "IFERROR",
    "ISBLANK",
    "ISNUMBER",
    "ISTEXT",
    "ISERROR",
    "ABS",
    "ROUND",
    "ROUNDUP",
    "ROUNDDOWN",
    "INT",
    "CEILING",
    "FLOOR",
    "SIGN",
    "SQRT",
    "POWER",
    "MOD",
    "EXP",
    "LN",
    "LOG10",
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
    "YEAR",
    "MONTH",
    "DAY",
];

fn number(n: f64) -> Cell {
    Cell::Number(n)
}
const MAX_TEXT_UNITS: usize = 4 * 1024 * 1024;
const MAX_MATCH_WORK: usize = 4 * 1024 * 1024;
fn compatibility(host: &mut Host) -> Cell {
    host.get(
        "compatibility",
        json!({"reason":"formula text resource budget"}),
    );
    simple_error("#HOST!")
}
fn append(out: &mut Vec<u16>, part: &[u16]) -> bool {
    if out
        .len()
        .checked_add(part.len())
        .is_none_or(|n| n > MAX_TEXT_UNITS)
    {
        return false;
    }
    out.extend_from_slice(part);
    true
}
fn blank(v: &Cell) -> bool {
    v.is_nullish()
        || matches!(v,Cell::Text(s) if s.is_empty())
        || matches!(v,Cell::Utf16(s) if s.is_empty())
}
fn default_arg(a: &[Cell], i: usize, default: Cell) -> Cell {
    let v = arg(a, i);
    if v.is_nullish() {
        default
    } else {
        v
    }
}
fn sorted(mut n: Vec<f64>, desc: bool) -> Vec<f64> {
    n.sort_by(|a, b| {
        let d = if desc { b - a } else { a - b };
        if d < 0.0 {
            Ordering::Less
        } else if d > 0.0 {
            Ordering::Greater
        } else {
            Ordering::Equal
        }
    });
    n
}
fn sum(n: &[f64]) -> f64 {
    n.iter().fold(0.0, |a, b| a + b)
}
fn variance(n: &[f64], sample: bool) -> Cell {
    if n.len() < if sample { 2 } else { 1 } {
        return simple_error("#DIV/0!");
    }
    let mean = sum(n) / n.len() as f64;
    number(
        n.iter().fold(0.0, |a, b| a + (b - mean).powi(2))
            / if sample {
                (n.len() - 1) as f64
            } else {
                n.len() as f64
            },
    )
}
fn sqrt_cell(c: Cell) -> Cell {
    match c {
        Cell::Number(n) => number(n.sqrt()),
        e => e,
    }
}
pub fn aggregate(name: &str, v: &[Cell], host: &mut Host) -> Option<Cell> {
    let n = numbers_in(v);
    if name == "MEDIAN" && n.iter().any(|n| n.is_nan()) {
        return Some(compatibility(host));
    }
    Some(match name {
        "VAR" => variance(&n, true),
        "VARP" => variance(&n, false),
        "STDEVP" => sqrt_cell(variance(&n, false)),
        "COUNTUNIQUE" => number(
            v.iter()
                .filter(|v| !blank(v))
                .map(utf16)
                .collect::<BTreeSet<_>>()
                .len() as f64,
        ),
        "MODE" => {
            if n.is_empty() {
                simple_error("#N/A")
            } else {
                let mut counts = HashMap::<u64, usize>::new();
                let mut best = n[0];
                let mut best_c = 0;
                for x in n {
                    let key = if x == 0.0 {
                        0
                    } else if x.is_nan() {
                        f64::NAN.to_bits()
                    } else {
                        x.to_bits()
                    };
                    let count = counts.entry(key).or_default();
                    *count += 1;
                    if *count > best_c {
                        best_c = *count;
                        best = x;
                    }
                }
                if best_c > 1 {
                    number(best)
                } else {
                    simple_error("#N/A")
                }
            }
        }
        "SUM" => number(sum(&n)),
        "AVERAGE" | "AVG" => {
            if n.is_empty() {
                simple_error("#DIV/0!")
            } else {
                number(sum(&n) / n.len() as f64)
            }
        }
        "MIN" | "MAX" => {
            if !n.is_empty() {
                let mut best = n[0];
                for x in n.iter().skip(1) {
                    if if name == "MIN" { *x < best } else { *x > best } {
                        best = *x;
                    }
                }
                number(best)
            } else {
                let mut best: Option<Temporal> = None;
                for x in v {
                    if let Some(t) = as_date(x) {
                        if best.as_ref().is_none_or(|b| {
                            if name == "MIN" {
                                t.days < b.days
                            } else {
                                t.days > b.days
                            }
                        }) {
                            best = Some(t);
                        }
                    }
                }
                best.map(write_temporal).unwrap_or(number(0.0))
            }
        }
        "COUNT" => number(n.len() as f64),
        "COUNTA" => number(v.iter().filter(|v| !blank(v)).count() as f64),
        "COUNTBLANK" => number(v.iter().filter(|v| blank(v)).count() as f64),
        "MEDIAN" => {
            let n = sorted(n, false);
            let len = n.len();
            if len == 0 {
                simple_error("#DIV/0!")
            } else if len % 2 == 1 {
                number(n[len / 2])
            } else {
                number((n[len / 2 - 1] + n[len / 2]) / 2.0)
            }
        }
        "STDEV" => sqrt_cell(variance(&n, true)),
        "PRODUCT" => number(n.iter().fold(1.0, |a, b| a * b)),
        _ => return None,
    })
}
fn nums(a: &[EvalValue], host: &mut Host) -> Vec<f64> {
    let mut out = Vec::new();
    for a in a {
        match a {
            EvalValue::Vector(v) => out.extend(numbers_in(&v.values)),
            EvalValue::Scalar(c) => {
                if let Ok(n) = num(c, host) {
                    out.push(n);
                }
            }
        }
    }
    out
}
fn nums_arg(a: &[EvalValue], index: usize, host: &mut Host) -> Vec<f64> {
    nums(
        std::slice::from_ref(a.get(index).unwrap_or(&EvalValue::Scalar(Cell::Undefined))),
        host,
    )
}
fn ordinal(n: f64) -> &'static str {
    let t = n % 100.0;
    if (11.0..=13.0).contains(&t) {
        "th"
    } else {
        match n % 10.0 {
            1.0 => "st",
            2.0 => "nd",
            3.0 => "rd",
            _ => "th",
        }
    }
}
fn percentile(n: Vec<f64>, k: f64, host: &mut Host) -> Cell {
    if n.is_empty() {
        return simple_error("#DIV/0!");
    }
    if !(0.0..=1.0).contains(&k) {
        return error("#NUM!", "percentile takes a fraction between 0 and 1");
    }
    if n.iter().any(|n| n.is_nan()) {
        return compatibility(host);
    }
    let n = sorted(n, false);
    let pos = k * (n.len() - 1) as f64;
    let lo = pos.floor() as usize;
    let hi = pos.ceil() as usize;
    number(if lo == hi {
        n[lo]
    } else {
        n[lo] + (n[hi] - n[lo]) * (pos - lo as f64)
    })
}
fn correl(xs: &[f64], ys: &[f64]) -> Cell {
    let n = xs.len().min(ys.len());
    if n < 2 {
        return simple_error("#DIV/0!");
    }
    let mx = sum(&xs[..n]) / n as f64;
    let my = sum(&ys[..n]) / n as f64;
    let (mut sxy, mut sxx, mut syy) = (0.0, 0.0, 0.0);
    for i in 0..n {
        let dx = xs[i] - mx;
        let dy = ys[i] - my;
        sxy += dx * dy;
        sxx += dx * dx;
        syy += dy * dy;
    }
    let d = (sxx * syy).sqrt();
    if d == 0.0 {
        simple_error("#DIV/0!")
    } else {
        number(sxy / d)
    }
}
fn irr(flows: &[f64]) -> Cell {
    let f = |r: f64| {
        flows
            .iter()
            .enumerate()
            .fold(0.0, |a, (i, c)| a + c / (1.0 + r).powf(i as f64))
    };
    let (mut lo, mut hi) = (-0.9999, 10.0);
    let mut flo = f(lo);
    let fhi = f(hi);
    if !flo.is_finite() || !fhi.is_finite() || flo * fhi > 0.0 {
        return error(
            "#NUM!",
            "no rate brackets a sign change in these cash flows",
        );
    }
    for _ in 0..200 {
        let mid = (lo + hi) / 2.0;
        let fm = f(mid);
        if fm.abs() < 1e-10 {
            return number(mid);
        }
        if flo * fm < 0.0 {
            hi = mid;
        } else {
            lo = mid;
            flo = fm;
        }
    }
    number((lo + hi) / 2.0)
}
pub fn raw(name: &str, a: &[EvalValue], host: &mut Host) -> Option<Cell> {
    if !RAW_NAMES.contains(&name) {
        return None;
    }
    Some((|| {
        macro_rules! n {
            ($i:expr) => {
                match num(&raw_arg(a, $i), host) {
                    Ok(v) => v,
                    Err(e) => return e,
                }
            };
        }
        match name {
            "NPV" => {
                let r = n!(0);
                number(
                    nums(a.get(1..).unwrap_or(&[]), host)
                        .iter()
                        .enumerate()
                        .fold(0.0, |acc, (i, f)| acc + f / (1.0 + r).powf((i + 1) as f64)),
                )
            }
            "IRR" => irr(&nums(a, host)),
            "PERCENTILE" | "QUARTILE" => {
                let k = n!(1);
                percentile(
                    nums_arg(a, 0, host),
                    if name == "QUARTILE" { k / 4.0 } else { k },
                    host,
                )
            }
            "CORREL" => correl(&nums_arg(a, 0, host), &nums_arg(a, 1, host)),
            "RANK" => {
                let v = n!(0);
                let desc = matches!(raw_arg(a, 2), Cell::Undefined)
                    || num(&raw_arg(a, 2), host) == Ok(0.0);
                let list = nums_arg(a, 1, host);
                if list.iter().any(|n| n.is_nan()) {
                    return compatibility(host);
                }
                let list = sorted(list, desc);
                list.iter()
                    .position(|x| *x == v)
                    .map(|i| number((i + 1) as f64))
                    .unwrap_or(simple_error("#N/A"))
            }
            "SUMPRODUCT" => {
                if a.is_empty() {
                    return value_error("SUMPRODUCT needs at least one range");
                }
                let arrays = a.iter().map(as_vec).collect::<Vec<_>>();
                let n = arrays[0].values.len();
                if let Some(odd) = arrays.iter().position(|x| x.values.len() != n) {
                    return value_error(format!("SUMPRODUCT pairs its ranges row by row, so they must be the same size — the first covers {n} cells and the {}{} covers {}",odd+1,ordinal((odd+1) as f64),arrays[odd].values.len()));
                }
                let mut total = 0.0;
                for i in 0..n {
                    let mut term = 1.0;
                    for arr in &arrays {
                        let x = &arr.values[i];
                        if x.is_error() {
                            return x.clone();
                        }
                        term *= num(x, host).unwrap_or(0.0);
                    }
                    total += term;
                }
                number(total)
            }
            "LARGE" | "SMALL" => {
                let k = n!(1).trunc();
                let list = nums_arg(a, 0, host);
                if k < 1.0 || k > list.len() as f64 {
                    return error(
                        "#NUM!",
                        if list.is_empty() {
                            "there are no numbers in that range to rank".into()
                        } else {
                            format!(
                                "there is no {}{} value in a list of {}",
                                js_number(k),
                                ordinal(k),
                                list.len()
                            )
                        },
                    );
                }
                if k.is_nan() {
                    Cell::Undefined
                } else {
                    if list.iter().any(|n| n.is_nan()) {
                        return compatibility(host);
                    }
                    number(sorted(list, name == "LARGE")[k as usize - 1])
                }
            }
            "TEXTJOIN" => {
                let sep = utf16(&raw_arg(a, 0));
                let skip = boolean(&raw_arg(a, 1));
                let mut out = Vec::new();
                let mut count = 0;
                for arg in a.iter().skip(2) {
                    let values = match arg {
                        EvalValue::Vector(v) => v.values.as_slice(),
                        EvalValue::Scalar(c) => std::slice::from_ref(c),
                    };
                    for value in values {
                        let part = utf16(value);
                        if skip && part.is_empty() {
                            continue;
                        }
                        if count > 0 && !append(&mut out, &sep) || !append(&mut out, &part) {
                            return compatibility(host);
                        }
                        count += 1;
                    }
                }
                from_utf16(out)
            }
            _ => unreachable!(),
        }
    })())
}

/// Browser Unicode tables are a host primitive, analogous to font metrics and
/// Intl separators. All substring indices and wildcard matching remain native.
pub fn case_text(v: &Cell, upper: bool, host: &mut Host) -> Cell {
    let units = utf16(v);
    if units.iter().all(|c| *c < 128) {
        return from_utf16(
            units
                .iter()
                .map(|c| {
                    if upper {
                        (*c as u8).to_ascii_uppercase() as u16
                    } else {
                        (*c as u8).to_ascii_lowercase() as u16
                    }
                })
                .collect(),
        );
    }
    host.get("case", json!({"value":v.wire(),"upper":upper}))
        .and_then(|v| Cell::from_wire(&v))
        .unwrap_or(simple_error("#HOST!"))
}
pub fn loose_eq(x: &Cell, y: &Cell, host: &mut Host) -> bool {
    if let Some(c) = compare_temporal(x, y) {
        return c == 0.0;
    }
    if matches!(x, Cell::Number(_)) || matches!(y, Cell::Number(_)) {
        let a = num(x, host);
        let b = num(y, host);
        return matches!((a,b),(Ok(a),Ok(b)) if a==b);
    }
    utf16(&case_text(x, false, host)) == utf16(&case_text(y, false, host))
}
fn slice_index(n: f64, len: usize) -> usize {
    let n = if n.is_nan() { 0.0 } else { n.trunc() };
    if n < 0.0 {
        (len as f64 + n).max(0.0) as usize
    } else {
        n.min(len as f64) as usize
    }
}
fn slice(units: &[u16], start: f64, end: f64) -> Vec<u16> {
    let i = slice_index(start, units.len());
    let j = slice_index(end, units.len()).max(i);
    units[i..j].to_vec()
}
fn substring_find(hay: &[u16], needle: &[u16]) -> Option<usize> {
    if needle.is_empty() {
        Some(0)
    } else if needle.len() > hay.len() {
        None
    } else {
        let mut prefix = vec![0; needle.len()];
        let mut matched = 0;
        for i in 1..needle.len() {
            while matched > 0 && needle[i] != needle[matched] {
                matched = prefix[matched - 1];
            }
            if needle[i] == needle[matched] {
                matched += 1;
            }
            prefix[i] = matched;
        }
        matched = 0;
        for (i, c) in hay.iter().enumerate() {
            while matched > 0 && *c != needle[matched] {
                matched = prefix[matched - 1];
            }
            if *c == needle[matched] {
                matched += 1;
            }
            if matched == needle.len() {
                return Some(i + 1 - needle.len());
            }
        }
        None
    }
}
fn canonical(units: &[u16], host: &mut Host) -> Vec<u16> {
    if units.iter().all(|c| *c < 128) {
        return units
            .iter()
            .map(|c| (*c as u8).to_ascii_uppercase() as u16)
            .collect();
    }
    host.get("regexpCanonical", json!({"units":units}))
        .and_then(|v| {
            v.as_array().map(|a| {
                a.iter()
                    .filter_map(|n| n.as_u64().and_then(|n| u16::try_from(n).ok()))
                    .collect()
            })
        })
        .unwrap_or_else(|| units.to_vec())
}
#[derive(Clone, Copy)]
enum Wild {
    Many,
    One,
    Text(u16),
}
fn search(hay: &[u16], needle: &[u16], host: &mut Host) -> Option<usize> {
    let hay = canonical(hay, host);
    let needle = canonical(needle, host);
    let mut ts = Vec::new();
    let mut i = 0;
    while i < needle.len() {
        let c = needle[i];
        if c == 126 && i + 1 < needle.len() && [126, 63, 42].contains(&needle[i + 1]) {
            i += 1;
            ts.push(Wild::Text(needle[i]));
        } else {
            ts.push(match c {
                42 => Wild::Many,
                63 => Wild::One,
                _ => Wild::Text(c),
            });
        }
        i += 1;
    }
    if ts.iter().all(|t| matches!(t, Wild::Text(_))) {
        let literal = ts
            .iter()
            .filter_map(|t| {
                if let Wild::Text(c) = t {
                    Some(*c)
                } else {
                    None
                }
            })
            .collect::<Vec<_>>();
        return substring_find(&hay, &literal);
    }
    if ts
        .len()
        .checked_mul(hay.len() + 1)
        .is_none_or(|n| n > MAX_MATCH_WORK)
    {
        compatibility(host);
        return None;
    }
    // Search all starting positions in O(text * pattern), with bounded memory;
    // unlike regex backtracking this remains safe on repeated star groups.
    let mut next = vec![true; hay.len() + 1];
    for t in ts.iter().rev() {
        let mut now = vec![false; hay.len() + 1];
        for j in (0..=hay.len()).rev() {
            now[j] = match t {
                Wild::Many => next[j] || j < hay.len() && now[j + 1],
                Wild::One => j < hay.len() && next[j + 1],
                Wild::Text(c) => j < hay.len() && hay[j] == *c && next[j + 1],
            };
        }
        next = now;
    }
    next.iter().position(|b| *b)
}
fn trim_units(v: &[u16]) -> Vec<u16> {
    let space = |u: u16| char::from_u32(u as u32).is_some_and(js_space);
    let start = v.iter().position(|c| !space(*c)).unwrap_or(v.len());
    let end = v
        .iter()
        .rposition(|c| !space(*c))
        .map(|i| i + 1)
        .unwrap_or(start);
    let mut out = Vec::new();
    let mut ws = false;
    for c in &v[start..end] {
        if space(*c) {
            if !ws {
                out.push(32);
            }
            ws = true;
        } else {
            out.push(*c);
            ws = false;
        }
    }
    out
}
fn proper(v: &Cell, host: &mut Host) -> Cell {
    let u = utf16(v);
    let word = |c: u16| (c < 128) && ((c as u8).is_ascii_alphanumeric() || c == 95);
    let space = |c: u16| char::from_u32(c as u32).is_some_and(js_space);
    let mut out = Vec::new();
    let mut i = 0;
    while i < u.len() {
        if !word(u[i]) {
            if out.len() == MAX_TEXT_UNITS {
                return compatibility(host);
            }
            out.push(u[i]);
            i += 1;
            continue;
        }
        let start = i;
        i += 1;
        while i < u.len() && !space(u[i]) {
            i += 1;
        }
        if !append(
            &mut out,
            &utf16(&case_text(&from_utf16(vec![u[start]]), true, host)),
        ) {
            return compatibility(host);
        }
        if !append(
            &mut out,
            &utf16(&case_text(
                &from_utf16(u[start + 1..i].to_vec()),
                false,
                host,
            )),
        ) {
            return compatibility(host);
        }
    }
    from_utf16(out)
}
pub fn power(b: f64, e: f64) -> f64 {
    if e == 0.0 {
        1.0
    } else if b.abs() == 1.0 && !e.is_finite() {
        f64::NAN
    } else {
        b.powf(e)
    }
}
fn finance(name: &str, r: f64, n: f64, p: f64, other: f64, t: f64) -> f64 {
    if r == 0.0 {
        return match name {
            "PMT" => -(p + other) / n,
            "FV" => -(other + p * n),
            _ => -(other + p * n),
        };
    }
    let pow = power(1.0 + r, n);
    let timing = if t != 0.0 && !t.is_nan() { 1.0 } else { 0.0 };
    match name {
        "PMT" => -(p * pow + other) * r / ((pow - 1.0) * (1.0 + r * timing)),
        "FV" => -(other * pow + p * (1.0 + r * timing) * (pow - 1.0) / r),
        _ => -(other + p * (1.0 + r * timing) * (pow - 1.0) / r) / pow,
    }
}
fn clock12(s: &str) -> String {
    let low = s.to_ascii_lowercase();
    let low = low.strip_suffix("m.").or_else(|| low.strip_suffix('m'));
    let Some(low) = low else {
        return s.into();
    };
    let low = low.strip_suffix('.').unwrap_or(low);
    let Some(ap) = low.chars().last().filter(|c| *c == 'a' || *c == 'p') else {
        return s.into();
    };
    let time = trim(&low[..low.len() - 1]);
    let v = time.split(':').collect::<Vec<_>>();
    if !(2..=3).contains(&v.len())
        || !(1..=2).contains(&v[0].len())
        || v[1].len() != 2
        || v.get(2).is_some_and(|v| v.len() != 2)
        || !v.iter().all(|p| p.bytes().all(|c| c.is_ascii_digit()))
    {
        return s.into();
    }
    let h = v[0].parse::<u32>().unwrap_or(0);
    if !(1..=12).contains(&h) {
        return s.into();
    }
    format!(
        "{}:{}{}",
        h % 12 + if ap == 'p' { 12 } else { 0 },
        v[1],
        v.get(2).map(|v| format!(":{v}")).unwrap_or_default()
    )
}
pub fn scalar(name: &str, a: &[Cell], host: &mut Host) -> Option<Cell> {
    if !SCALAR_NAMES.contains(&name) {
        return None;
    }
    Some((|| {
        macro_rules! n {
            ($i:expr) => {
                match num(&arg(a, $i), host) {
                    Ok(v) => v,
                    Err(e) => return e,
                }
            };
        }
        macro_rules! nd {
            ($i:expr,$d:expr) => {
                match num(&default_arg(a, $i, number($d)), host) {
                    Ok(v) => v,
                    Err(e) => return e,
                }
            };
        }
        macro_rules! date {
            ($i:expr) => {
                match as_date(&arg(a, $i)) {
                    Some(v) => v,
                    None => return not_date(&arg(a, $i)),
                }
            };
        }
        let first = arg(a, 0);
        match name {
            "TRUE" => Cell::Bool(true),
            "FALSE" => Cell::Bool(false),
            "IFS" => {
                for p in a.chunks_exact(2) {
                    if boolean(&p[0]) {
                        return p[1].clone();
                    }
                }
                simple_error("#N/A")
            }
            "SWITCH" => {
                for p in a.get(1..).unwrap_or(&[]).chunks_exact(2) {
                    if loose_eq(&first, &p[0], host) {
                        return p[1].clone();
                    }
                }
                if a.len() % 2 == 0 {
                    a.last().cloned().unwrap_or(Cell::Undefined)
                } else {
                    simple_error("#N/A")
                }
            }
            "XOR" => Cell::Bool(a.iter().filter(|v| boolean(v)).count() % 2 == 1),
            "IFNA" => {
                if matches!(&first,Cell::Error(e) if e.code=="#N/A") {
                    default_arg(a, 1, Cell::Text(String::new()))
                } else {
                    first
                }
            }
            "CHOOSE" => {
                let k = n!(0).trunc();
                if k < 1.0 || k >= a.len() as f64 {
                    let have = a.len() as i64 - 1;
                    value_error(format!(
                        "CHOOSE was given {have} choice{} and asked for number {}",
                        if have == 1 { "" } else { "s" },
                        js_number(k)
                    ))
                } else if k.is_nan() {
                    Cell::Undefined
                } else {
                    arg(a, k as usize)
                }
            }
            "TEXT" => {
                if first.is_error() {
                    return first;
                }
                let fmt = str(&arg(a, 1));
                if fmt.is_empty() {
                    return value_error("TEXT needs a format to print with, like \"#,##0.00\"");
                }
                let Some(p) = host.pattern(&fmt) else {
                    return simple_error("#HOST!");
                };
                if p["digits"] != true && p["temporal"] == true {
                    if let Some(shown) = host.format_temporal(&first, &fmt) {
                        if !shown.is_null() {
                            return Cell::from_wire(&shown).unwrap_or(simple_error("#HOST!"));
                        }
                    } else {
                        return simple_error("#HOST!");
                    }
                    if matches!(first, Cell::Number(_)) && p["timeOnly"] != true {
                        return value_error(format!("{} is a number, not a date — dash keeps a date as a date, not as a serial number. DATE(y, m, d) makes one.",str(&first)));
                    }
                    return value_error(format!(
                        "\"{}\" is not a date or a time, so \"{fmt}\" has nothing to print",
                        str(&first)
                    ));
                }
                if p["digits"] != true {
                    return value_error(format!("\"{fmt}\" is not a number format — it has no 0 or # in it. dash formats NUMBERS this way (a prefix, grouping, decimals, %); a date is already the date it is, and DAY/MONTH/YEAR take it apart."));
                }
                let n = n!(0);
                host.format_number(n, &fmt)
                    .map(Cell::Text)
                    .unwrap_or(simple_error("#HOST!"))
            }
            "VALUE" | "DATEVALUE" => {
                if first.is_error() {
                    return first;
                }
                if name == "VALUE" && matches!(first, Cell::Number(_)) {
                    return first;
                }
                let s = str(&first);
                let s = trim(&s);
                if s.is_empty() {
                    return value_error(format!("{name} was given nothing to read"));
                }
                let Some(inf) = host.infer(s) else {
                    return simple_error("#HOST!");
                };
                let typ = inf["type"].as_str().unwrap_or("");
                let coerced = Cell::from_wire(&inf["coerced"]).unwrap_or(Cell::Undefined);
                let detail = inf.get("ambiguousDetail").and_then(|v| v.as_str());
                if name == "VALUE" {
                    if ["number", "money", "percent"].contains(&typ)
                        && matches!(coerced, Cell::Number(_))
                    {
                        return coerced;
                    }
                    if typ == "date" || detail.is_some() {
                        return value_error(format!("\"{s}\" reads as a date, not a number. dash keeps a date as a date rather than as a serial number, so there is no number here to return — DATEVALUE reads a date, and DAYS() subtracts two of them."));
                    }
                    value_error(format!("\"{s}\" is not a number. VALUE reads the digits a number was typed with — grouping, a currency sign, a trailing %, accounting brackets — and refuses anything else rather than returning part of it."))
                } else {
                    if typ == "date" && matches!(coerced, Cell::Text(_) | Cell::Utf16(_)) {
                        return coerced;
                    }
                    if let Some(detail) = detail {
                        return value_error(format!("\"{s}\" is ambiguous: {detail}. Write it as 2026-03-04, or say which you mean with DATE(2026, 3, 4)."));
                    }
                    value_error(format!("\"{s}\" is not a date dash can read without guessing. It reads 2026-03-04, and a slash date only when the day is unmistakable (15/04/2026). DATE(y, m, d) says it outright."))
                }
            }
            "SEARCH" => {
                let needle = utf16(&first);
                let hay = utf16(&arg(a, 1));
                let from = if matches!(arg(a, 2), Cell::Undefined) {
                    1.0
                } else {
                    n!(2)
                };
                if from < 1.0 || from > hay.len() as f64 + 1.0 {
                    return value_error(format!(
                        "SEARCH starts at character 1, and \"{}\" has {}",
                        str(&arg(a, 1)),
                        hay.len()
                    ));
                }
                let sub = slice(&hay, from - 1.0, f64::INFINITY);
                search(&sub, &needle, host)
                    .map(|i| number(from + i as f64))
                    .unwrap_or(simple_error("#N/A"))
            }
            "REPLACE" => {
                let start = n!(1);
                let n = n!(2);
                if start < 1.0 {
                    return value_error("REPLACE counts characters from 1");
                }
                if n < 0.0 {
                    return value_error("a negative number of characters is not a length");
                }
                let u = utf16(&first);
                let mut out = slice(&u, 0.0, start - 1.0);
                if !append(&mut out, &utf16(&arg(a, 3)))
                    || !append(&mut out, &slice(&u, start - 1.0 + n, f64::INFINITY))
                {
                    return compatibility(host);
                }
                from_utf16(out)
            }
            "PROPER" => proper(&first, host),
            "REPT" => {
                let n = n!(1);
                if n < 0.0 {
                    return value_error("negative count");
                }
                if !n.is_finite() && !n.is_nan() {
                    return value_error(format!("Invalid count value: {}", js_number(n)));
                }
                let u = utf16(&first);
                let n = if n.is_nan() { 0 } else { n.floor() as usize };
                if u.len()
                    .checked_mul(n)
                    .is_none_or(|len| len > MAX_TEXT_UNITS)
                {
                    return compatibility(host);
                }
                from_utf16(u.repeat(n))
            }
            "DATE" => {
                let y = n!(0);
                let m = n!(1);
                let d = n!(2);
                date_from_parts(y, m, d)
                    .map(|d| Cell::Text(iso_day(d)))
                    .unwrap_or_else(|| {
                        value_error(format!(
                            "{}-{}-{} is not a day on the calendar",
                            js_number(y),
                            js_number(m),
                            js_number(d)
                        ))
                    })
            }
            "TIME" => {
                let h = n!(0);
                let m = nd!(1, 0.0);
                let s = nd!(2, 0.0);
                let secs = h.trunc() * 3600.0 + m.trunc() * 60.0 + s.trunc();
                if secs < 0.0 {
                    value_error("a time of day cannot be negative")
                } else {
                    write_temporal(Temporal {
                        kind: "time".into(),
                        days: secs / 86400.0,
                    })
                }
            }
            "TIMEVALUE" => {
                if first.is_error() {
                    return first;
                }
                let text = str(&first);
                let s = trim(&text);
                let t = read_temporal(&Cell::Text(s.into()))
                    .or_else(|| read_temporal(&Cell::Text(clock12(s))));
                if let Some(t) = t {
                    write_temporal(Temporal {
                        kind: "time".into(),
                        days: if t.kind == "time" {
                            t.days
                        } else {
                            t.days - t.days.floor()
                        },
                    })
                } else {
                    value_error(format!("\"{s}\" is not a time dash can read — it reads 14:30, 14:30:15 and 2:30 PM"))
                }
            }
            "EOMONTH" | "EDATE" => {
                let d = date!(0);
                let k = nd!(1, 0.0);
                let p = parts_of(d);
                let day = if name == "EOMONTH" {
                    date_from_parts(p.y, p.mo + k.trunc() + 1.0, 0.0)
                } else {
                    let total = p.y * 12.0 + (p.mo - 1.0) + k.trunc();
                    let y = (total / 12.0).floor();
                    let mo = total - y * 12.0 + 1.0;
                    date_from_parts(y, mo, p.d.min(days_in_month(y, mo)))
                };
                day.map(|d| Cell::Text(iso_day(d)))
                    .unwrap_or(simple_error("#VALUE!"))
            }
            "DAYS" => {
                let b = date!(0);
                let c = date!(1);
                number(b.days.floor() - c.days.floor())
            }
            "WEEKDAY" => {
                let d = date!(0);
                let typ = nd!(1, 1.0);
                let wd = parts_of(d).wd;
                if typ == 1.0 || typ == 17.0 {
                    number(wd + 1.0)
                } else if typ == 2.0 || typ == 11.0 {
                    number((wd + 6.0) % 7.0 + 1.0)
                } else if typ == 3.0 {
                    number((wd + 6.0) % 7.0)
                } else if (12.0..=16.0).contains(&typ) {
                    number((wd - (typ - 10.0) + 7.0) % 7.0 + 1.0)
                } else {
                    error(
                        "#NUM!",
                        format!("WEEKDAY's type is 1, 2, 3 or 11–17, not {}", js_number(typ)),
                    )
                }
            }
            "DATEDIF" => {
                let s = date!(0);
                let e = date!(1);
                let unit = trim(&str(&arg(a, 2))).to_uppercase();
                let ds = s.days.floor();
                let de = e.days.floor();
                if de < ds {
                    return error(
                        "#NUM!",
                        "DATEDIF needs the end date on or after the start date",
                    );
                }
                let p = parts_of(Temporal {
                    kind: "date".into(),
                    days: ds,
                });
                let q = parts_of(Temporal {
                    kind: "date".into(),
                    days: de,
                });
                let months = (q.y - p.y) * 12.0 + (q.mo - p.mo) - if q.d < p.d { 1.0 } else { 0.0 };
                match unit.as_str(){"D"=>number(de-ds),"M"=>number(months),"Y"=>number((months/12.0).floor()),"YM"=>number(months%12.0),"MD"=>{if q.d>=p.d{number(q.d-p.d)}else{let(y,m)=if q.mo==1.0{(q.y-1.0,12.0)}else{(q.y,q.mo-1.0)};date_from_parts(y,m,p.d.min(days_in_month(y,m))).map(|d|number(de-d)).unwrap_or(simple_error("#VALUE!"))}},"YD"=>{let mut anchor=date_from_parts(q.y,p.mo,p.d.min(days_in_month(q.y,p.mo)));if anchor.is_some_and(|a|a>de){anchor=date_from_parts(q.y-1.0,p.mo,p.d.min(days_in_month(q.y-1.0,p.mo)));}anchor.map(|d|number(de-d)).unwrap_or(simple_error("#VALUE!"))},_=>error("#NUM!",format!("DATEDIF's unit is \"Y\", \"M\", \"D\", \"YM\", \"MD\" or \"YD\", not \"{unit}\""))}
            }
            "HOUR" | "MINUTE" | "SECOND" | "YEAR" | "MONTH" | "DAY" => {
                let t = if ["HOUR", "MINUTE", "SECOND"].contains(&name) {
                    read_temporal(&first)
                } else {
                    as_date(&first)
                };
                let Some(t) = t else {
                    return not_date(&first);
                };
                let p = parts_of(t);
                number(match name {
                    "HOUR" => p.h,
                    "MINUTE" => p.mi,
                    "SECOND" => p.s,
                    "YEAR" => p.y,
                    "MONTH" => p.mo,
                    _ => p.d,
                })
            }
            "PMT" | "FV" | "PV" => {
                let r = n!(0);
                let n = n!(1);
                let p = n!(2);
                let other = num(&arg(a, 3), host).unwrap_or(f64::NAN);
                let t = match num(&arg(a, 4), host) {
                    Ok(n) => n,
                    Err(_) => 1.0,
                };
                number(finance(name, r, n, p, other, t))
            }
            "IF" => {
                if boolean(&first) {
                    default_arg(a, 1, Cell::Bool(true))
                } else {
                    default_arg(a, 2, Cell::Bool(false))
                }
            }
            "AND" => Cell::Bool(a.iter().all(boolean)),
            "OR" => Cell::Bool(a.iter().any(boolean)),
            "NOT" => Cell::Bool(!boolean(&first)),
            "IFERROR" => {
                if first.is_error() {
                    default_arg(a, 1, Cell::Text(String::new()))
                } else {
                    first
                }
            }
            "ISBLANK" => Cell::Bool(blank(&first)),
            "ISNUMBER" => Cell::Bool(matches!(first, Cell::Number(_))),
            "ISTEXT" => Cell::Bool(matches!(first, Cell::Text(_) | Cell::Utf16(_))),
            "ISERROR" => Cell::Bool(first.is_error()),
            "ABS" => number(n!(0).abs()),
            "INT" | "FLOOR" => number(n!(0).floor()),
            "CEILING" => number(n!(0).ceil()),
            "SIGN" => {
                let n = n!(0);
                number(if n == 0.0 || n.is_nan() {
                    n
                } else {
                    n.signum()
                })
            }
            "ROUND" => {
                let n = n!(0);
                let d = nd!(1, 0.0);
                let f = power(10.0, d);
                let sign = if n == 0.0 || n.is_nan() {
                    n
                } else {
                    n.signum()
                };
                number(js_round((n + f64::EPSILON * sign) * f) / f)
            }
            "ROUNDUP" | "ROUNDDOWN" => {
                let n = n!(0);
                let d = num(&default_arg(a, 1, number(0.0)), host).unwrap_or(0.0);
                let f = power(10.0, d);
                number(if name == "ROUNDUP" {
                    (n * f).ceil() / f
                } else {
                    (n * f).floor() / f
                })
            }
            "SQRT" => {
                let n = n!(0);
                if n < 0.0 {
                    value_error("negative")
                } else {
                    number(n.sqrt())
                }
            }
            "POWER" => {
                let b = n!(0);
                let e = n!(1);
                number(power(b, e))
            }
            "MOD" => {
                let x = n!(0);
                let y = n!(1);
                if y == 0.0 {
                    simple_error("#DIV/0!")
                } else {
                    number(x % y)
                }
            }
            "EXP" => number(n!(0).exp()),
            "LN" | "LOG10" => {
                let n = n!(0);
                if n <= 0.0 {
                    simple_error("#VALUE!")
                } else {
                    number(if name == "LN" { n.ln() } else { n.log10() })
                }
            }
            "CONCAT" | "CONCATENATE" => {
                let mut out = Vec::new();
                for v in a {
                    if !append(&mut out, &utf16(v)) {
                        return compatibility(host);
                    }
                }
                from_utf16(out)
            }
            "LEN" => number(utf16(&first).len() as f64),
            "LEFT" => {
                let n = num(&default_arg(a, 1, number(1.0)), host).unwrap_or(1.0);
                from_utf16(slice(&utf16(&first), 0.0, n))
            }
            "RIGHT" => {
                let n = nd!(1, 1.0);
                if n <= 0.0 {
                    Cell::Text(String::new())
                } else {
                    from_utf16(slice(&utf16(&first), -n, f64::INFINITY))
                }
            }
            "MID" => {
                let start = nd!(1, 1.0);
                let len = nd!(2, 0.0);
                from_utf16(slice(&utf16(&first), start - 1.0, start - 1.0 + len))
            }
            "LOWER" => case_text(&first, false, host),
            "UPPER" => case_text(&first, true, host),
            "TRIM" => from_utf16(trim_units(&utf16(&first))),
            "SUBSTITUTE" => {
                let s = utf16(&first);
                let needle = utf16(&arg(a, 1));
                let with = utf16(&arg(a, 2));
                let mut out = Vec::new();
                if needle.is_empty() {
                    for (i, c) in s.iter().enumerate() {
                        if i > 0 {
                            if !append(&mut out, &with) {
                                return compatibility(host);
                            }
                        }
                        if out.len() == MAX_TEXT_UNITS {
                            return compatibility(host);
                        }
                        out.push(*c);
                    }
                } else {
                    let mut at = 0;
                    while let Some(i) = substring_find(&s[at..], &needle) {
                        if !append(&mut out, &s[at..at + i]) || !append(&mut out, &with) {
                            return compatibility(host);
                        }
                        at += i + needle.len();
                    }
                    if !append(&mut out, &s[at..]) {
                        return compatibility(host);
                    }
                }
                from_utf16(out)
            }
            "FIND" => substring_find(&utf16(&arg(a, 1)), &utf16(&first))
                .map(|i| number((i + 1) as f64))
                .unwrap_or(simple_error("#N/A")),
            _ => unreachable!(),
        }
    })())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn host() -> Host {
        Host::new(json!({}))
    }
    fn call(name: &str, a: &[Cell]) -> Cell {
        scalar(name, a, &mut host()).unwrap()
    }
    #[test]
    fn preserves_utf16_and_negative_zero() {
        let s = Cell::Text("😀x".into());
        assert_eq!(call("LEN", std::slice::from_ref(&s)), number(3.0));
        assert_eq!(
            call("LEFT", &[s.clone(), number(1.0)]),
            Cell::Utf16(vec![0xd83d])
        );
        assert_eq!(
            call("RIGHT", &[s, number(2.0)]),
            Cell::Utf16(vec![0xde00, 120])
        );
        let Cell::Number(n) = call("ROUND", &[number(-0.1)]) else {
            panic!()
        };
        assert!(n.is_sign_negative());
    }
    #[test]
    fn whole_ranges_and_scalars_are_distinct() {
        let a = [
            EvalValue::Vector(VecData::plain(vec![Cell::Text("5".into()), number(2.0)])),
            EvalValue::Scalar(Cell::Bool(true)),
        ];
        assert_eq!(nums(&a, &mut host()), vec![2.0, 1.0]);
        assert_eq!(raw("SUMPRODUCT",&[EvalValue::Vector(VecData::plain(vec![number(2.0)])),EvalValue::Vector(VecData::plain(vec![]))],&mut host()).unwrap(),value_error("SUMPRODUCT pairs its ranges row by row, so they must be the same size — the first covers 1 cells and the 2nd covers 0"));
    }
    #[test]
    fn wildcard_is_utf16_case_insensitive_and_literal() {
        assert_eq!(
            search(
                &"ab(A)cd".encode_utf16().collect::<Vec<_>>(),
                &"(a)".encode_utf16().collect::<Vec<_>>(),
                &mut host()
            ),
            Some(2)
        );
        assert_eq!(search(&[0xd83d, 0xde00], &[63, 63], &mut host()), Some(0));
        assert_eq!(search(&[42, 120], &[126, 42], &mut host()), Some(0));
    }
    #[test]
    fn date_functions_clamp_and_refuse_ambiguity() {
        assert_eq!(
            call("EDATE", &[Cell::Text("2024-01-31".into()), number(1.0)]),
            Cell::Text("2024-02-29".into())
        );
        assert_eq!(
            call("TIMEVALUE", &[Cell::Text("2:30 p.m.".into())]),
            Cell::Text("14:30".into())
        );
        assert_eq!(
            call(
                "DATEDIF",
                &[
                    Cell::Text("2024-02-29".into()),
                    Cell::Text("2025-02-28".into()),
                    Cell::Text("Y".into())
                ]
            ),
            number(0.0)
        );
    }
    #[test]
    fn nan_numeric_sort_uses_atomic_compatibility() {
        let mut h = host();
        let values = [
            691.0,
            838.0,
            877.0,
            f64::NAN,
            484.0,
            505.0,
            768.0,
            562.0,
            765.0,
            48.0,
            773.0,
            734.0,
            700.0,
            409.0,
            720.0,
            974.0,
            876.0,
            737.0,
            954.0,
            80.0,
            519.0,
        ]
        .into_iter()
        .map(number)
        .collect::<Vec<_>>();
        assert_eq!(
            aggregate("MEDIAN", &values, &mut h),
            Some(simple_error("#HOST!"))
        );
        assert_eq!(h.requests[0]["kind"], "compatibility");
        assert!(power(-1.0, f64::INFINITY).is_nan());
        assert!(power(1.0, f64::NEG_INFINITY).is_nan());
    }
    #[test]
    fn expanded_text_and_wildcard_work_are_bounded_before_allocations() {
        let mut h = host();
        scalar(
            "REPT",
            &[Cell::Text("x".into()), number((MAX_TEXT_UNITS + 1) as f64)],
            &mut h,
        );
        assert_eq!(h.requests[0]["kind"], "compatibility");
        let mut h = host();
        scalar(
            "SUBSTITUTE",
            &[
                Cell::Text("a".repeat(2000)),
                Cell::Text("a".into()),
                Cell::Text("x".repeat(3000)),
            ],
            &mut h,
        );
        assert_eq!(h.requests[0]["kind"], "compatibility");
        let mut h = host();
        assert_eq!(search(&vec![98; 30000], &vec![97; 30000], &mut h), None);
        assert!(h.requests.is_empty());
        assert_eq!(search(&vec![98; 4096], &vec![63; 4096], &mut h), None);
        assert_eq!(h.requests[0]["kind"], "compatibility");
    }
}
