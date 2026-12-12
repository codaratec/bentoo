// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Stateless filtering phases and client-owned distinct continuation. No
//! accessor or display callback is executed or retained by the module.
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
type Text = Vec<u16>;
#[derive(Clone, Debug)]
enum Cell {
    Null,
    Undefined,
    Number(f64),
    Bool(bool),
    Text(Text),
}
fn number(n: f64) -> Value {
    if !n.is_finite() || n == 0.0 && n.is_sign_negative() {
        json!({"$filter":"number","value":if n.is_nan(){"NaN"}else if n==f64::INFINITY{"Infinity"}else if n==f64::NEG_INFINITY{"-Infinity"}else{"-0"}})
    } else {
        json!(n)
    }
}
fn wire_text(text: &[u16]) -> Value {
    match String::from_utf16(text) {
        Ok(s) => json!(s),
        Err(_) => json!({"$filter":"utf16","units":text}),
    }
}
fn parse(v: &Value) -> Result<Cell, ()> {
    Ok(match v {
        Value::Null => Cell::Null,
        Value::Bool(b) => Cell::Bool(*b),
        Value::Number(n) => Cell::Number(n.as_f64().ok_or(())?),
        Value::String(s) => {
            if s.len() > 4_000_000 {
                return Err(());
            }
            Cell::Text(s.encode_utf16().collect())
        }
        Value::Object(o) => match o.get("$filter").and_then(Value::as_str) {
            Some("undefined") => Cell::Undefined,
            Some("number") => {
                Cell::Number(match o.get("value").and_then(Value::as_str).ok_or(())? {
                    "NaN" => f64::NAN,
                    "Infinity" => f64::INFINITY,
                    "-Infinity" => f64::NEG_INFINITY,
                    "-0" => -0.0,
                    _ => return Err(()),
                })
            }
            Some("utf16") => Cell::Text(
                o.get("units")
                    .and_then(Value::as_array)
                    .ok_or(())?
                    .iter()
                    .map(|v| u16::try_from(v.as_u64().ok_or(())?).map_err(|_| ()))
                    .collect::<Result<Vec<_>, _>>()?,
            ),
            _ => return Err(()),
        },
        _ => return Err(()),
    })
}
fn wire(c: &Cell) -> Value {
    match c {
        Cell::Null => Value::Null,
        Cell::Undefined => json!({"$filter":"undefined"}),
        Cell::Number(n) => number(*n),
        Cell::Bool(b) => json!(b),
        Cell::Text(t) => wire_text(t),
    }
}
fn space(c: u16) -> bool {
    matches!(c,9..=13|32|160|5760|8192..=8202|8232|8233|8239|8287|12288|65279)
}
fn trim(t: &[u16]) -> &[u16] {
    let mut a = 0;
    let mut b = t.len();
    while a < b && space(t[a]) {
        a += 1
    }
    while b > a && space(t[b - 1]) {
        b -= 1
    }
    &t[a..b]
}
fn raw_text(c: &Cell) -> Text {
    match c {
        Cell::Null | Cell::Undefined => vec![],
        Cell::Text(t) => t.clone(),
        Cell::Bool(b) => b.to_string().encode_utf16().collect(),
        Cell::Number(n) => {
            let s = if n.is_nan() {
                "NaN".into()
            } else if *n == f64::INFINITY {
                "Infinity".into()
            } else if *n == f64::NEG_INFINITY {
                "-Infinity".into()
            } else if *n == 0.0 {
                "0".into()
            } else {
                ryu_js::Buffer::new().format(*n).to_string()
            };
            s.encode_utf16().collect()
        }
    }
}
fn blank(c: &Cell) -> bool {
    matches!(c, Cell::Null | Cell::Undefined) || matches!(c,Cell::Text(t)if trim(t).is_empty())
}
fn strict_number(c: &Cell) -> Option<f64> {
    if let Cell::Number(n) = c {
        return if n.is_finite() { Some(*n) } else { None };
    }
    let Cell::Text(t) = c else { return None };
    let t = trim(t);
    if t.is_empty() || t.iter().any(|c| *c > 127) {
        return None;
    }
    let s = String::from_utf16(t).ok()?;
    let unsigned = s.strip_prefix(['+', '-']).unwrap_or(&s);
    let mut split = unsigned.split('.');
    let integer = split.next()?;
    let fraction = split.next();
    if split.next().is_some()
        || fraction.is_some_and(|s| s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()))
    {
        return None;
    }
    let valid = if integer.contains(',') {
        let groups = integer.split(',').collect::<Vec<_>>();
        !groups[0].is_empty()
            && groups[0].len() <= 3
            && groups[0].bytes().all(|b| b.is_ascii_digit())
            && groups[1..]
                .iter()
                .all(|s| s.len() == 3 && s.bytes().all(|b| b.is_ascii_digit()))
    } else {
        (!integer.is_empty() || fraction.is_some()) && integer.bytes().all(|b| b.is_ascii_digit())
    };
    if !valid {
        return None;
    }
    let n = s.replace(',', "").parse::<f64>().ok()?;
    n.is_finite().then_some(n)
}
struct Host {
    results: Value,
    requests: Vec<Value>,
    seen: BTreeSet<String>,
    work: usize,
    failed: bool,
}
impl Host {
    fn new(v: Value) -> Self {
        Self {
            results: v,
            requests: vec![],
            seen: BTreeSet::new(),
            work: 0,
            failed: false,
        }
    }
    fn primitive(&mut self, kind: &str, args: Value) -> Option<Value> {
        let id = serde_json::to_string(&json!({"kind":kind,"args":args})).unwrap();
        if let Some(v) = self.results.get(&id) {
            return Some(v.clone());
        }
        if self.seen.insert(id.clone()) {
            self.requests.push(json!({"id":id,"kind":kind,"args":args}));
        }
        None
    }
    fn charge(&mut self, n: usize) -> Result<(), ()> {
        self.work = self.work.saturating_add(n);
        if self.work > 4_000_000 {
            self.failed = true;
            return Err(());
        }
        Ok(())
    }
    fn key(&mut self, c: &Cell) -> Text {
        let raw = raw_text(c);
        let t = trim(&raw);
        if t.iter().all(|c| *c < 128) {
            return t
                .iter()
                .map(|c| (*c as u8).to_ascii_lowercase() as u16)
                .collect();
        }
        self.primitive("lower", json!({"value":wire_text(t)}))
            .and_then(|v| match parse(&v) {
                Ok(Cell::Text(t)) => Some(t),
                _ => None,
            })
            .unwrap_or_else(|| t.to_vec())
    }
    fn match_key(&mut self, c: &Cell) -> Text {
        if blank(c) {
            return "\0blank".encode_utf16().collect();
        }
        let mut out = if let Some(n) = strict_number(c) {
            format!(
                "n:{}",
                if n == 0.0 {
                    "0".to_owned()
                } else {
                    ryu_js::Buffer::new().format(n).to_owned()
                }
            )
            .encode_utf16()
            .collect::<Vec<_>>()
        } else {
            let mut t = vec![116, 58];
            t.extend(self.key(c));
            t
        };
        out.shrink_to_fit();
        out
    }
}
fn temporal(a: &Cell, b: &Cell) -> Option<f64> {
    let (Cell::Text(a), Cell::Text(b)) = (a, b) else {
        return None;
    };
    // The canonical date helper has this UTF-16 fast path even for a legacy
    // invalid day. Keep it before converting potentially unpaired units.
    let raw_day = |t: &Text| t.len() == 10 && t[4] == 45 && t[7] == 45 && (48..=57).contains(&t[0]);
    if raw_day(a) && raw_day(b) {
        return Some(if a < b {
            -1.0
        } else if a > b {
            1.0
        } else {
            0.0
        });
    }
    if !a.first().is_some_and(|c| (48..=57).contains(c))
        || !b.first().is_some_and(|c| (48..=57).contains(c))
    {
        return None;
    }
    let (a, b) = (String::from_utf16(a).ok()?, String::from_utf16(b).ok()?);
    super::formula::filter_compare_temporal(&a, &b)
}
fn baseline(a: &Cell, b: &Cell, h: &mut Host) -> f64 {
    let (x, y) = (strict_number(a), strict_number(b));
    if let (Some(x), Some(y)) = (x, y) {
        return if x < y {
            -1.0
        } else if x > y {
            1.0
        } else {
            0.0
        };
    }
    if x.is_some() {
        return -1.0;
    }
    if y.is_some() {
        return 1.0;
    }
    if let (Cell::Bool(a), Cell::Bool(b)) = (a, b) {
        return if a == b {
            0.0
        } else if *a {
            1.0
        } else {
            -1.0
        };
    }
    let (a, b) = (h.key(a), h.key(b));
    if a < b {
        -1.0
    } else if a > b {
        1.0
    } else {
        0.0
    }
}
fn compare(a: &Cell, b: &Cell, h: &mut Host) -> f64 {
    temporal(a, b).unwrap_or_else(|| baseline(a, b, h))
}
fn eq(a: &Cell, b: &Cell, h: &mut Host) -> bool {
    if blank(b) {
        blank(a)
    } else {
        !blank(a) && compare(a, b, h) == 0.0
    }
}
fn contains(a: &[u16], b: &[u16], h: &mut Host) -> bool {
    if h.charge(a.len().saturating_add(b.len())).is_err() {
        return false;
    }
    if b.is_empty() {
        return true;
    }
    let mut prefix = vec![0; b.len()];
    let mut length = 0;
    for i in 1..b.len() {
        while length > 0 && b[i] != b[length] {
            length = prefix[length - 1]
        }
        if b[i] == b[length] {
            length += 1
        }
        prefix[i] = length;
    }
    length = 0;
    for c in a {
        while length > 0 && *c != b[length] {
            length = prefix[length - 1]
        }
        if *c == b[length] {
            length += 1
        }
        if length == b.len() {
            return true;
        }
    }
    false
}
fn whole(p: &Value) -> bool {
    matches!(p["op"].as_str(), Some("topN" | "bottomN"))
}
fn passes(v: &Cell, p: &Value, h: &mut Host) -> Result<bool, ()> {
    let op = p["op"].as_str().ok_or(())?;
    let target = || parse(p.get("v").unwrap_or(&json!({"$filter":"undefined"})));
    Ok(match op {
        "isBlank" => blank(v),
        "notBlank" => !blank(v),
        "equals" => eq(v, &target()?, h),
        "notEquals" => !eq(v, &target()?, h),
        "contains" | "notContains" | "startsWith" | "endsWith" => {
            let a = h.key(v);
            let b = h.key(&target()?);
            match op {
                "contains" => contains(&a, &b, h),
                "notContains" => !contains(&a, &b, h),
                "startsWith" => a.starts_with(&b),
                _ => a.ends_with(&b),
            }
        }
        "greater" | "less" | "greaterOrEqual" | "lessOrEqual" => {
            let t = target()?;
            if blank(v) || blank(&t) || strict_number(v).is_some() != strict_number(&t).is_some() {
                false
            } else {
                let c = compare(v, &t, h);
                match op {
                    "greater" => c > 0.0,
                    "less" => c < 0.0,
                    "greaterOrEqual" => c >= 0.0,
                    _ => c <= 0.0,
                }
            }
        }
        "between" => {
            if blank(v) {
                false
            } else {
                let mut lo = parse(p.get("lo").unwrap_or(&Value::Null))?;
                let mut hi = parse(p.get("hi").unwrap_or(&Value::Null))?;
                if !blank(&lo) && !blank(&hi) && compare(&lo, &hi, h) > 0.0 {
                    std::mem::swap(&mut lo, &mut hi)
                }
                (!(!blank(&lo)
                    && (strict_number(v).is_some() != strict_number(&lo).is_some()
                        || compare(v, &lo, h) < 0.0)))
                    && (!(!blank(&hi)
                        && (strict_number(v).is_some() != strict_number(&hi).is_some()
                            || compare(v, &hi, h) > 0.0)))
            }
        }
        "isOneOf" => {
            let key = h.match_key(v);
            let mut found = false;
            for c in p["set"].as_array().ok_or(())? {
                if h.match_key(&parse(c)?) == key {
                    found = true;
                    break;
                }
            }
            found
        }
        _ => return Err(()),
    })
}
fn cells(v: &Value) -> Result<Vec<Cell>, ()> {
    let values = v.as_array().ok_or(())?;
    if values.len() > 40000 {
        return Err(());
    }
    let mut out = Vec::with_capacity(values.len());
    let mut units = 0usize;
    for v in values {
        let c = parse(v)?;
        if let Cell::Text(t) = &c {
            units = units.saturating_add(t.len());
            if units > 4_000_000 {
                return Err(());
            }
        }
        out.push(c)
    }
    Ok(out)
}
fn indices(v: &Value) -> Result<Vec<usize>, ()> {
    v.as_array()
        .ok_or(())?
        .iter()
        .map(|v| v.as_u64().and_then(|n| usize::try_from(n).ok()).ok_or(()))
        .collect()
}
fn rankable(c: &Cell, h: &mut Host) -> bool {
    match c {
        Cell::Number(n) => n.is_finite(),
        Cell::Bool(_) => true,
        Cell::Text(t) => {
            let t = trim(t);
            if t.is_empty() {
                return false;
            }
            let stripped = t
                .iter()
                .copied()
                .filter(|c| !space(*c) && ![44, 163, 36, 8364, 165, 37].contains(c))
                .collect::<Vec<_>>();
            if stripped.is_empty() {
                return true;
            }
            let s = String::from_utf16_lossy(&stripped);
            if ["0x", "0b", "0o"]
                .iter()
                .any(|prefix| s.to_ascii_lowercase().starts_with(prefix))
            {
                return h
                    .primitive("number", json!({"value":wire_text(&stripped)}))
                    .and_then(|v| parse(&v).ok())
                    .is_some_and(|c| matches!(c,Cell::Number(n)if n.is_finite()));
            }
            s.parse::<f64>().is_ok_and(f64::is_finite)
        }
        _ => false,
    }
}
fn sort_indices(
    mut order: Vec<usize>,
    mut cmp: impl FnMut(usize, usize) -> Result<f64, ()>,
) -> Result<Vec<usize>, ()> {
    // A local stable merge avoids Rust's total-order panic on legacy comparators.
    // The caller proves the date override is a weak order before accepting it.
    let mut width = 1;
    let mut scratch = order.clone();
    while width < order.len() {
        let mut start = 0;
        while start < order.len() {
            let mid = (start + width).min(order.len());
            let end = (mid + width).min(order.len());
            let (mut a, mut b, mut out) = (start, mid, start);
            while a < mid && b < end {
                if cmp(order[a], order[b])? <= 0.0 {
                    scratch[out] = order[a];
                    a += 1
                } else {
                    scratch[out] = order[b];
                    b += 1
                }
                out += 1
            }
            while a < mid {
                scratch[out] = order[a];
                a += 1;
                out += 1
            }
            while b < end {
                scratch[out] = order[b];
                b += 1;
                out += 1
            }
            start = end;
        }
        std::mem::swap(&mut order, &mut scratch);
        width = width.saturating_mul(2);
    }
    Ok(order)
}
fn rank(keep: &[usize], values: &[Cell], p: &Value, h: &mut Host) -> Result<Vec<usize>, ()> {
    let n = match parse(&p["n"])? {
        Cell::Number(n) => n.floor(),
        _ => return Err(()),
    };
    let present = keep
        .iter()
        .copied()
        .filter(|i| {
            !blank(values.get(*i).unwrap_or(&Cell::Undefined))
                && rankable(values.get(*i).unwrap_or(&Cell::Undefined), h)
        })
        .collect::<Vec<_>>();
    if n.is_nan() || n <= 0.0 {
        return Ok(vec![]);
    }
    if present.len() as f64 <= n {
        return Ok(present);
    }
    let ranked = sort_indices(present.clone(), |a, b| {
        h.charge(1)?;
        Ok(compare(&values[a], &values[b], h))
    })?;
    let top = p["op"] == "topN";
    let cut = &values[ranked[if top {
        ranked.len() - n as usize
    } else {
        n as usize - 1
    }]];
    Ok(present
        .into_iter()
        .filter(|i| {
            if top {
                compare(&values[*i], cut, h) >= 0.0
            } else {
                compare(&values[*i], cut, h) <= 0.0
            }
        })
        .collect())
}
fn memo_key(c: &Cell) -> Vec<u16> {
    let prefix = match c {
        Cell::Null => "z:",
        Cell::Undefined => "u:",
        Cell::Bool(_) => "b:",
        Cell::Number(_) => "n:",
        Cell::Text(_) => "s:",
    };
    let mut out = prefix.encode_utf16().collect::<Vec<_>>();
    out.extend(raw_text(c));
    out
}
fn temporal_group(c: &Cell) -> Option<usize> {
    let Cell::Text(t) = c else { return None };
    let s = String::from_utf16(t).ok()?;
    if !t.first().is_some_and(|c| (48..=57).contains(c)) {
        return None;
    }
    if super::formula::filter_compare_temporal(&s, "2000-01-01 00:00").is_some() {
        Some(0)
    } else if super::formula::filter_compare_temporal(&s, "12:00").is_some() {
        Some(1)
    } else {
        None
    }
}
fn prove_sort(values: &[Cell], keep: &[usize], h: &mut Host) -> Result<(), ()> {
    for i in keep {
        if let Cell::Text(t) = &values[*i] {
            if t.len() == 10
                && t[4] == 45
                && t[7] == 45
                && (48..=57).contains(&t[0])
                && temporal_group(&values[*i]).is_none()
            {
                return Err(());
            }
        }
    }
    let base = sort_indices(keep.to_vec(), |a, b| {
        h.charge(1)?;
        Ok(baseline(&values[a], &values[b], h))
    })?;
    let mut last = [None, None];
    let mut override_order = false;
    for i in &base {
        if let Some(g) = temporal_group(&values[*i]) {
            if let Some(old) = last[g] {
                let actual = compare(&values[old], &values[*i], h);
                if actual > 0.0 || actual == 0.0 && baseline(&values[old], &values[*i], h) != 0.0 {
                    override_order = true
                }
            }
            last[g] = Some(*i)
        }
    }
    if !override_order {
        return Ok(());
    }
    let mut seen = BTreeSet::new();
    let mut unique = Vec::new();
    for i in keep {
        if seen.insert(memo_key(&values[*i])) {
            unique.push(*i);
            if unique.len() > 256 {
                return Err(());
            }
        }
    }
    let sorted = sort_indices(unique, |a, b| {
        h.charge(1)?;
        Ok(compare(&values[a], &values[b], h))
    })?;
    let mut parents = (0..sorted.len()).collect::<Vec<_>>();
    fn root(p: &[usize], mut i: usize) -> usize {
        while p[i] != i {
            i = p[i]
        }
        i
    }
    let mut edges = Vec::new();
    for i in 0..sorted.len() {
        for j in i + 1..sorted.len() {
            h.charge(1)?;
            let c = compare(&values[sorted[i]], &values[sorted[j]], h);
            if c > 0.0 {
                return Err(());
            }
            if c == 0.0 {
                let a = root(&parents, i);
                let b = root(&parents, j);
                parents[b] = a
            } else {
                edges.push((i, j));
            }
        }
    }
    for (i, j) in edges {
        if root(&parents, i) == root(&parents, j) {
            return Err(());
        }
    }
    // Equal moments with T/space spellings may surround an unrelated lexical
    // value. Collapsing that non-contiguous tie class creates a quotient cycle
    // even when no strict edge lies inside the class itself.
    let mut finished = BTreeSet::new();
    let mut previous = None;
    for i in 0..sorted.len() {
        let group = root(&parents, i);
        if previous != Some(group) {
            if finished.contains(&group) {
                return Err(());
            }
            if let Some(old) = previous {
                finished.insert(old);
            }
            previous = Some(group);
        }
    }
    Ok(())
}
fn run(req: &Value, h: &mut Host) -> Result<Value, ()> {
    let kind = req["kind"].as_str().unwrap_or("");
    match req["op"].as_str().ok_or(())? {
        "dash.filter.scalar" => {
            if kind == "passes" && whole(&req["pred"]) {
                return Ok(
                    json!({"throw":format!("\"{}\" ranks a whole column and cannot be judged one row at a time; use buildOrder (needsWholeColumn reports this)",req["pred"]["op"].as_str().unwrap())}),
                );
            }
            let a = parse(req.get("a").unwrap_or(&Value::Null))?;
            Ok(
                json!({"result":match kind{"blank"=>json!(blank(&a)),"key"=>wire_text(&h.match_key(&a)),"textKey"=>wire_text(&h.key(&a)),"whole"=>json!(whole(&req["pred"])),"compare"=>number(compare(&a,&parse(&req["b"])?,h)),"passes"=>json!(passes(&a,&req["pred"],h)?),_=>return Err(())}}),
            )
        }
        "dash.filter.keys" => Ok(
            json!({"result":cells(&req["values"])?.iter().map(|c|wire_text(&h.match_key(c))).collect::<Vec<_>>()}),
        ),
        "dash.filter.filter" => {
            let rows = req["rows"].as_u64().ok_or(())? as usize;
            if rows > 20000 {
                return Err(());
            }
            let mut cols = BTreeMap::new();
            let mut total = 0usize;
            for col in req["columns"].as_array().ok_or(())? {
                total = total.saturating_add(col["values"].as_array().ok_or(())?.len());
                if total > 40000 {
                    return Err(());
                }
                cols.insert(
                    col["id"].as_str().ok_or(())?.to_string(),
                    cells(&col["values"])?,
                );
            }
            let tests = req["tests"].as_array().ok_or(())?;
            let mut keys = BTreeMap::<usize, BTreeSet<Text>>::new();
            for (i, t) in tests.iter().enumerate() {
                if let Some(list) = t["keys"].as_array() {
                    keys.insert(
                        i,
                        list.iter()
                            .map(|v| match parse(v) {
                                Ok(Cell::Text(t)) => Ok(t),
                                _ => Err(()),
                            })
                            .collect::<Result<BTreeSet<_>, _>>()?,
                    );
                }
            }
            let mut keep = Vec::new();
            'rows: for row in 0..rows {
                for (i, t) in tests.iter().enumerate() {
                    h.charge(1)?;
                    let value = cols
                        .get(t["col"].as_str().ok_or(())?)
                        .and_then(|v| v.get(row))
                        .unwrap_or(&Cell::Undefined);
                    let pass = if let Some(keys) = keys.get(&i) {
                        keys.contains(&h.match_key(value))
                    } else {
                        passes(value, &t["pred"], h)?
                    };
                    if !pass {
                        continue 'rows;
                    }
                }
                keep.push(row)
            }
            Ok(json!({"result":keep}))
        }
        "dash.filter.rank" => Ok(
            json!({"result":rank(&indices(&req["keep"])?,&cells(&req["values"])?,&req["pred"],h)?}),
        ),
        "dash.filter.sort" => {
            let keep = indices(&req["keep"])?;
            let mut keys = Vec::new();
            let mut total = 0usize;
            for k in req["keys"].as_array().ok_or(())? {
                total = total.saturating_add(k["values"].as_array().ok_or(())?.len());
                if total > 40000 {
                    return Err(());
                }
                let values = cells(&k["values"])?;
                if keep.iter().any(|i| *i >= values.len()) {
                    return Err(());
                }
                prove_sort(&values, &keep, h)?;
                keys.push((values, if k["sign"] == -1 { -1.0 } else { 1.0 }));
            }
            let sorted = sort_indices(keep, |a, b| {
                h.charge(1)?;
                for (values, sign) in &keys {
                    let (x, y) = (&values[a], &values[b]);
                    let (bx, by) = (blank(x), blank(y));
                    if bx != by {
                        return Ok(if bx { 1.0 } else { -1.0 });
                    }
                    if bx {
                        continue;
                    }
                    let c = compare(x, y, h);
                    if c != 0.0 {
                        return Ok(c * sign);
                    }
                }
                Ok(a as f64 - b as f64)
            })?;
            Ok(json!({"result":sorted}))
        }
        "dash.filter.distinct" => distinct(req, h),
        _ => Err(()),
    }
}
fn distinct(req: &Value, h: &mut Host) -> Result<Value, ()> {
    let state = &req["state"];
    let mut seen = Vec::<(Text, usize)>::new();
    for s in state["seen"].as_array().ok_or(())? {
        let Cell::Text(k) = parse(&s[0])? else {
            return Err(());
        };
        seen.push((k, s[1].as_u64().ok_or(())? as usize));
    }
    let mut seen_keys = seen.iter().map(|(k, _)| k.clone()).collect::<BTreeSet<_>>();
    let mut memo_cells = cells(&state["memo"])?;
    let mut memo = memo_cells.iter().map(memo_key).collect::<BTreeSet<_>>();
    let mut blanks = state["blanks"] == true;
    let mut truncated = state["truncated"] == true;
    let cap = req["cap"].as_u64().ok_or(())? as usize;
    if cap > 20000 {
        return Err(());
    }
    let memo_cap = cap.saturating_mul(4);
    let Cell::Text(needle) = parse(&req["needle"])? else {
        return Err(());
    };
    let inputs = req["inputs"].as_array().ok_or(())?;
    let mut consumed = 0;
    let mut done = false;
    for input in inputs {
        h.charge(1)?;
        let c = parse(&input["value"])?;
        let slot = input["slot"].as_u64().ok_or(())? as usize;
        if blank(&c) {
            consumed += 1;
            if !needle.is_empty() {
                continue;
            }
            blanks = true;
            if truncated {
                done = true;
                break;
            }
            continue;
        }
        let raw = memo_key(&c);
        if memo.contains(&raw) {
            consumed += 1;
            continue;
        }
        if memo.len() < memo_cap {
            memo.insert(raw);
            memo_cells.push(c.clone());
        }
        if !needle.is_empty() && !contains(&h.key(&c), &needle, h) {
            if input["hasDisplay"] == true {
                let Some(display) = input.get("display") else {
                    return Ok(json!({"needDisplay":slot}));
                };
                if !contains(&h.key(&parse(display)?), &needle, h) {
                    consumed += 1;
                    continue;
                }
            } else {
                consumed += 1;
                continue;
            }
        }
        let k = h.match_key(&c);
        if seen_keys.contains(&k) {
            consumed += 1;
            continue;
        }
        if seen.len() >= cap {
            truncated = true;
            consumed += 1;
            if blanks || !needle.is_empty() {
                done = true;
                break;
            }
            continue;
        }
        seen_keys.insert(k.clone());
        seen.push((k, slot));
        consumed += 1;
    }
    Ok(
        json!({"result":{"state":{"seen":seen.iter().map(|(k,i)|json!([wire_text(k),i])).collect::<Vec<_>>(),"memo":memo_cells.iter().map(wire).collect::<Vec<_>>(),"blanks":blanks,"truncated":truncated},"consumed":consumed,"done":done}}),
    )
}
pub fn dispatch(req: &Value) -> Option<Value> {
    if !req["op"]
        .as_str()
        .is_some_and(|s| s.starts_with("dash.filter."))
    {
        return None;
    }
    let mut h = Host::new(req.get("host").cloned().unwrap_or_else(|| json!({})));
    let result = run(req, &mut h);
    if !h.requests.is_empty() {
        return Some(json!({"ok":true,"requests":h.requests}));
    }
    Some(match result {
        Ok(mut value) if !h.failed => {
            value["ok"] = json!(true);
            value
        }
        _ => {
            json!({"ok":false,"error":{"code":"filter_compat","message":"filter data or comparator needs compatibility"}})
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rank_keeps_ties_and_never_promotes_blanks() {
        let out=dispatch(&json!({"op":"dash.filter.rank","keep":[0,1,2,3],"values":[1,5,5,null],"pred":{"op":"topN","n":2}})).unwrap();
        assert_eq!(out["result"], json!([1, 2]));
    }
    #[test]
    fn distinct_display_is_an_uncommitted_continuation() {
        let state = json!({"seen":[],"memo":[],"blanks":false,"truncated":false});
        let mut request = json!({"op":"dash.filter.distinct","state":state,"cap":3,"needle":"shown","inputs":[{"slot":7,"value":"original","hasDisplay":true}]});
        assert_eq!(dispatch(&request).unwrap()["needDisplay"], 7);
        assert_eq!(request["state"], state);
        request["inputs"][0]["display"] = json!("shown value");
        let out = dispatch(&request).unwrap();
        assert_eq!(out["result"]["state"]["seen"], json!([["t:original", 7]]));
        assert_eq!(out["result"]["consumed"], 1);
    }
    #[test]
    fn legacy_date_cycle_refuses_without_a_sort_panic() {
        let out=dispatch(&json!({"op":"dash.filter.sort","keep":[0,1,2],"keys":[{"values":["2026-03-04T09:00","2026-03-04 10:00","2026-03-04#"],"sign":1}]})).unwrap();
        assert_eq!(out["ok"], false);
        let ties=dispatch(&json!({"op":"dash.filter.sort","keep":[0,1,2],"keys":[{"values":["2026-03-04!","2026-03-04T09:00","2026-03-04 09:00"],"sign":1}]})).unwrap();
        assert_eq!(ties["ok"], false);
        assert_eq!(
            dispatch(&json!({"op":"dash.filter.scalar","kind":"compare","a":"9","b":"10"}))
                .unwrap()["result"],
            json!(-1.0)
        );
    }
    #[test]
    fn contains_is_linear_and_escaped_units_are_literal() {
        let a = format!("{}b", "a".repeat(20000));
        let b = format!("{}b", "a".repeat(10000));
        assert_eq!(dispatch(&json!({"op":"dash.filter.scalar","kind":"passes","a":a,"pred":{"op":"contains","v":b}})).unwrap()["result"],true);
        assert_eq!(dispatch(&json!({"op":"dash.filter.scalar","kind":"passes","a":"(a)","pred":{"op":"contains","v":"(a)"}})).unwrap()["result"],true);
    }
}
