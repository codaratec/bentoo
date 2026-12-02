// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! The complete bounded pivot engine. No document or continuation is retained.
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

type Result<T> = std::result::Result<T, ()>;
const AGGS: [&str; 7] = [
    "sum",
    "avg",
    "count",
    "min",
    "max",
    "median",
    "countDistinct",
];
const WORK: usize = 1_000_000;
#[derive(Clone)]
enum Cell {
    Null,
    Bool(bool),
    Number(f64),
    Text(Vec<u16>),
}
fn parse(v: &Value) -> Result<Cell> {
    Ok(match v {
        Value::Null => Cell::Null,
        Value::Bool(b) => Cell::Bool(*b),
        Value::Number(n) => Cell::Number(n.as_f64().ok_or(())?),
        Value::String(s) => Cell::Text(s.encode_utf16().collect()),
        _ => match v.get("$pivot").and_then(Value::as_str) {
            Some("undefined") => Cell::Null,
            Some("number") => Cell::Number(match v["value"].as_str().ok_or(())? {
                "NaN" => f64::NAN,
                "Infinity" => f64::INFINITY,
                "-Infinity" => f64::NEG_INFINITY,
                "-0" => -0.0,
                _ => return Err(()),
            }),
            Some("utf16") => Cell::Text(
                array(&v["units"])?
                    .iter()
                    .map(|n| u16::try_from(n.as_u64().ok_or(())?).map_err(|_| ()))
                    .collect::<Result<_>>()?,
            ),
            _ => return Err(()),
        },
    })
}
fn array(v: &Value) -> Result<&Vec<Value>> {
    v.as_array().ok_or(())
}
fn text(v: &Value) -> Result<&str> {
    v.as_str().ok_or(())
}
fn usize_(v: &Value) -> Result<usize> {
    usize::try_from(v.as_u64().ok_or(())?).map_err(|_| ())
}
fn strings(v: &Value) -> Result<Vec<String>> {
    array(v)?.iter().map(|v| Ok(text(v)?.into())).collect()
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
fn blank(c: &Cell) -> bool {
    matches!(c, Cell::Null) || matches!(c,Cell::Text(t) if trim(t).is_empty())
}
fn numeric(c: &Cell) -> Option<f64> {
    let n = match c {
        Cell::Number(n) => *n,
        Cell::Bool(b) => {
            if *b {
                1.0
            } else {
                0.0
            }
        }
        Cell::Text(t) => {
            let t = trim(t);
            let s = String::from_utf16(t).ok()?;
            let s = s.strip_prefix(['+', '-']).unwrap_or(&s);
            let mut split = s.split('.');
            let int = split.next()?;
            let frac = split.next();
            if split.next().is_some() {
                return None;
            }
            if let Some(f) = frac {
                if f.is_empty() || !f.bytes().all(|b| b.is_ascii_digit()) {
                    return None;
                }
            }
            if int.is_empty() {
                frac?;
            } else if int.contains(',') {
                let mut groups = int.split(',');
                let first = groups.next()?;
                if first.is_empty() || first.len() > 3 || !first.bytes().all(|b| b.is_ascii_digit())
                {
                    return None;
                }
                if !groups.all(|g| g.len() == 3 && g.bytes().all(|b| b.is_ascii_digit())) {
                    return None;
                }
            } else if !int.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            String::from_utf16(t)
                .ok()?
                .replace(',', "")
                .parse::<f64>()
                .ok()?
        }
        Cell::Null => return None,
    };
    n.is_finite().then_some(n)
}
fn number(n: f64) -> Value {
    if !n.is_finite() || n == 0.0 && n.is_sign_negative() {
        json!({"$pivot":"number","value":if n.is_nan(){"NaN"}else if n==f64::INFINITY{"Infinity"}else if n==f64::NEG_INFINITY{"-Infinity"}else{"-0"}})
    } else {
        json!(n)
    }
}
fn num_text(n: f64) -> String {
    if n == 0.0 {
        "0".into()
    } else {
        ryu_js::Buffer::new().format(n).into()
    }
}
fn wire_text(t: &[u16]) -> Value {
    match String::from_utf16(t) {
        Ok(s) => json!(s),
        Err(_) => json!({"$pivot":"utf16","units":t}),
    }
}
struct Host<'a> {
    values: &'a Value,
    requests: BTreeMap<String, Value>,
    work: usize,
}
impl Host<'_> {
    fn charge(&mut self, n: usize) -> Result<()> {
        self.work = self.work.checked_add(n).ok_or(())?;
        if self.work > WORK {
            Err(())
        } else {
            Ok(())
        }
    }
    fn key(&mut self, c: &Cell) -> Result<Vec<u16>> {
        if blank(c) {
            return Ok(" blank".encode_utf16().collect());
        }
        if let Some(n) = numeric(c) {
            return Ok(format!("n:{}", num_text(n)).encode_utf16().collect());
        }
        let units = match c {
            Cell::Text(t) => trim(t).to_vec(),
            Cell::Number(n) => num_text(*n).encode_utf16().collect(),
            _ => return Err(()),
        };
        self.charge(units.len() + 1)?;
        let lower = if units.iter().all(|c| *c < 128) {
            units
                .iter()
                .map(|c| if (65..=90).contains(c) { c + 32 } else { *c })
                .collect()
        } else {
            let value = wire_text(&units);
            let id = serde_json::to_string(&value).map_err(|_| ())?;
            if let Some(v) = self.values.get(&id) {
                match parse(v)? {
                    Cell::Text(t) => t,
                    _ => return Err(()),
                }
            } else {
                self.requests
                    .insert(id.clone(), json!({"id":id,"kind":"lower","value":value}));
                units
            }
        };
        Ok("t:".encode_utf16().chain(lower).collect())
    }
}
struct Column {
    values: Vec<Cell>,
    idx: Option<Vec<Option<usize>>>,
}
impl Column {
    fn read(&self, row: usize) -> &Cell {
        static NULL: Cell = Cell::Null;
        match &self.idx {
            Some(idx) => idx
                .get(row)
                .and_then(|i| *i)
                .and_then(|i| self.values.get(i))
                .unwrap_or(&NULL),
            None => self.values.get(row).unwrap_or(&NULL),
        }
    }
    fn group(&self, n: usize, host: &mut Host) -> Result<Vec<i32>> {
        let mut seen = BTreeMap::new();
        let mut codes = vec![];
        let len = if self.idx.is_some() {
            self.values.len()
        } else {
            n
        };
        for i in 0..len {
            let c = if self.idx.is_some() {
                &self.values[i]
            } else {
                self.read(i)
            };
            if blank(c) {
                codes.push(-1);
                continue;
            }
            let k = host.key(c)?;
            let next = if self.idx.is_some() { i } else { seen.len() };
            let id = *seen
                .entry(k)
                .or_insert(i32::try_from(next).map_err(|_| ())?);
            codes.push(id);
        }
        if let Some(idx) = &self.idx {
            Ok((0..n)
                .map(|r| {
                    idx.get(r)
                        .and_then(|k| *k)
                        .and_then(|k| codes.get(k))
                        .copied()
                        .unwrap_or(-1)
                })
                .collect())
        } else {
            Ok(codes)
        }
    }
}
fn column(v: Option<&Value>) -> Result<Column> {
    let Some(v) = v else {
        return Ok(Column {
            values: vec![],
            idx: None,
        });
    };
    if v["enc"] == "dict" {
        Ok(Column {
            values: array(&v["dict"])?
                .iter()
                .map(parse)
                .collect::<Result<_>>()?,
            idx: Some(
                array(&v["idx"])?
                    .iter()
                    .map(|v| {
                        if v.is_null() {
                            Ok(None)
                        } else {
                            Ok(Some(usize_(v)?))
                        }
                    })
                    .collect::<Result<_>>()?,
            ),
        })
    } else if v["enc"] == "raw" {
        Ok(Column {
            values: array(&v["v"])?.iter().map(parse).collect::<Result<_>>()?,
            idx: None,
        })
    } else {
        Err(())
    }
}
#[derive(Default)]
struct Acc {
    present: usize,
    numeric: usize,
    skipped: usize,
    sum: f64,
    min: Option<f64>,
    max: Option<f64>,
    vals: Vec<f64>,
    keys: BTreeSet<Vec<u16>>,
}
struct Bucket {
    rows: usize,
    acc: Vec<Acc>,
}
struct Node {
    depth: usize,
    code: i32,
    label: Option<usize>,
    kids: BTreeMap<i32, usize>,
    order: Vec<usize>,
    cells: BTreeMap<usize, Bucket>,
}
fn new_node(depth: usize, code: i32, label: Option<usize>) -> Node {
    Node {
        depth,
        code,
        label,
        kids: BTreeMap::new(),
        order: vec![],
        cells: BTreeMap::new(),
    }
}
fn descend(nodes: &mut Vec<Node>, parent: usize, code: i32, row: usize) -> usize {
    if let Some(i) = nodes[parent].kids.get(&code) {
        return *i;
    }
    let id = nodes.len();
    nodes.push(new_node(
        nodes[parent].depth + 1,
        code,
        if code == -1 { None } else { Some(row) },
    ));
    nodes[parent].kids.insert(code, id);
    nodes[parent].order.push(id);
    id
}
struct Group {
    node: usize,
    codes: Vec<i32>,
    labels: Vec<Option<usize>>,
    kind: &'static str,
}
fn flatten(nodes: &[Node], root: usize, depth: usize, sub: bool, grand: bool) -> Vec<Group> {
    fn walk(
        nodes: &[Node],
        id: usize,
        depth: usize,
        sub: bool,
        codes: &mut Vec<i32>,
        labels: &mut Vec<Option<usize>>,
        out: &mut Vec<Group>,
    ) {
        let n = &nodes[id];
        if n.depth == depth {
            out.push(Group {
                node: id,
                codes: codes.clone(),
                labels: labels.clone(),
                kind: "leaf",
            });
            return;
        }
        for &k in &n.order {
            codes.push(nodes[k].code);
            labels.push(nodes[k].label);
            walk(nodes, k, depth, sub, codes, labels, out);
            codes.pop();
            labels.pop();
        }
        if n.depth > 0 && sub {
            out.push(Group {
                node: id,
                codes: codes.clone(),
                labels: labels.clone(),
                kind: "subtotal",
            })
        }
    }
    let mut out = vec![];
    walk(nodes, root, depth, sub, &mut vec![], &mut vec![], &mut out);
    if depth > 0 && grand {
        out.push(Group {
            node: root,
            codes: vec![],
            labels: vec![],
            kind: "grand",
        })
    }
    out
}
fn group_json(g: &Group) -> Value {
    json!({"codes":g.codes,"labels":g.labels,"kind":g.kind})
}
fn finish(b: Option<&Bucket>, vi: usize, agg: &str) -> Value {
    let Some(b) = b else { return Value::Null };
    let a = &b.acc[vi];
    let v = match agg {
        "count" => Some(a.present as f64),
        "countDistinct" => Some(a.keys.len() as f64),
        "sum" => {
            if a.numeric > 0 {
                Some(a.sum)
            } else {
                None
            }
        }
        "avg" => {
            if a.numeric > 0 {
                Some(a.sum / a.numeric as f64)
            } else {
                None
            }
        }
        "min" => a.min,
        "max" => a.max,
        "median" => {
            if a.vals.is_empty() {
                None
            } else {
                let mut s = a.vals.clone();
                s.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
                let m = s.len() / 2;
                Some(if s.len() % 2 == 1 {
                    s[m]
                } else {
                    (s[m - 1] + s[m]) / 2.0
                })
            }
        }
        _ => None,
    };
    json!({"rows":b.rows,"present":a.present,"numeric":a.numeric,"skipped":a.skipped,"v":v.map(number)})
}
fn run(req: &Value, host: &mut Host) -> Result<Value> {
    let n = usize_(&req["n"])?;
    if n > 20000 {
        return Err(());
    }
    let spec = &req["spec"];
    let cols = array(&req["columns"])?;
    let computed = strings(&req["computed"])?;
    if cols.len() > 10000
        || computed.len() > 10000
        || array(&spec["rows"])?.len() + array(&spec["cols"])?.len() > 16
        || array(&spec["values"])?.len() > 32
    {
        return Err(());
    }
    let has = |id: &str| cols.iter().any(|c| c["id"] == id) || computed.iter().any(|c| c == id);
    let name = |id: &str| {
        cols.iter()
            .find(|c| c["id"] == id)
            .and_then(|c| c["name"].as_str())
            .unwrap_or(id)
            .to_string()
    };
    let mut findings = vec![];
    let mut fields = |ids: Vec<String>, axis: &str| -> Vec<String> {
        ids.into_iter().filter(|id|{if has(id){true}else{findings.push(json!({"kind":"missing-column","detail":format!("the {axis} field \"{id}\" names a column this sheet no longer has, so it is not being grouped by")}));false}}).collect()
    };
    let rf = fields(strings(&spec["rows"])?, "row");
    let cf = fields(strings(&spec["cols"])?, "column");
    let mut values = vec![];
    let vs = array(&spec["values"])?;
    for (i, v) in vs.iter().enumerate() {
        let col = text(&v["col"])?;
        let agg = text(&v["fn"])?;
        if !has(col) {
            findings.push(json!({"kind":"missing-column","detail":format!("the value \"{col}\" names a column this sheet no longer has")}))
        } else if !AGGS.contains(&agg) {
            findings.push(json!({"kind":"unknown-agg","detail":format!("\"{agg}\" is not an aggregation this build knows, so {} is not summarised",name(col))}))
        } else {
            values.push(i)
        }
    }
    if values.is_empty() {
        findings
            .push(json!({"kind":"no-values","detail":"this pivot has nothing to summarise yet"}))
    }
    if n == 0 {
        findings.push(json!({"kind":"empty-source","detail":"the source sheet has no rows"}))
    }
    if rf.len() + cf.len() > 16 || values.len() > 32 {
        return Err(());
    }
    let data = &req["data"];
    let mut count = 0usize;
    let mut units = 0usize;
    for d in data.as_object().ok_or(())?.values() {
        for field in ["v", "dict", "idx"] {
            if let Some(values) = d.get(field) {
                let values = array(values)?;
                count = count.checked_add(values.len()).ok_or(())?;
                if count > 40000 {
                    return Err(());
                }
                for v in values {
                    units = units
                        .checked_add(match v {
                            Value::String(s) => s.len(),
                            Value::Object(_) => {
                                v.get("units").and_then(Value::as_array).map_or(0, Vec::len)
                            }
                            _ => 0,
                        })
                        .ok_or(())?;
                    if units > 4_000_000 {
                        return Err(());
                    }
                }
            }
        }
    }
    let cached = data
        .as_object()
        .ok_or(())?
        .iter()
        .map(|(id, v)| Ok((id.clone(), column(Some(v))?)))
        .collect::<Result<BTreeMap<_, _>>>()?;
    let missing = Column {
        values: vec![],
        idx: None,
    };
    let rp = rf
        .iter()
        .map(|id| cached.get(id).unwrap_or(&missing).group(n, host))
        .collect::<Result<Vec<_>>>()?;
    let cp = cf
        .iter()
        .map(|id| cached.get(id).unwrap_or(&missing).group(n, host))
        .collect::<Result<Vec<_>>>()?;
    let vp = values
        .iter()
        .map(|i| Ok(cached.get(text(&vs[*i]["col"])?).unwrap_or(&missing)))
        .collect::<Result<Vec<_>>>()?;
    // Dictionary measure parsing/keying is once per distinct value, exactly as the original planes.
    let mut measures = vec![];
    for (vi, p) in vp.iter().enumerate() {
        let keys = vs[values[vi]]["fn"] == "countDistinct";
        let mut out = vec![];
        for c in &p.values {
            host.charge(1)?;
            out.push((
                !blank(c),
                numeric(c),
                if keys && !blank(c) {
                    Some(host.key(c)?)
                } else {
                    None
                },
            ));
        }
        measures.push(out);
    }
    for id in strings(&req["missingFilters"])? {
        findings.push(json!({"kind":"missing-column","detail":format!("the filter field \"{id}\" names a column this sheet no longer has, so it is not filtering")}))
    }
    if !host.requests.is_empty() {
        return Ok(Value::Null);
    }
    let rows = array(&req["rows"])?
        .iter()
        .map(usize_)
        .collect::<Result<Vec<_>>>()?;
    if rows.len() > 20000 || rows.iter().any(|r| *r >= n) {
        return Err(());
    }
    let mut nodes = vec![new_node(0, -1, None), new_node(0, -1, None)];
    let mut scanned = 0;
    let mut accumulator_count = 0usize;
    let multiplicity = (rf.len() + 1) * (cf.len() + 1) * values.len().max(1);
    host.charge(rows.len().checked_mul(multiplicity).ok_or(())?)?;
    for &r in &rows {
        if spec["blanks"] == false
            && (rp.iter().any(|p| p[r] == -1) || cp.iter().any(|p| p[r] == -1))
        {
            continue;
        }
        scanned += 1;
        let mut rc = vec![0];
        for p in &rp {
            let id = descend(&mut nodes, *rc.last().ok_or(())?, p[r], r);
            rc.push(id)
        }
        let mut cc = vec![1];
        for p in &cp {
            let id = descend(&mut nodes, *cc.last().ok_or(())?, p[r], r);
            cc.push(id)
        }
        if nodes.len() > 20000 {
            return Err(());
        }
        for rn in rc {
            for &cn in &cc {
                if !nodes[rn].cells.contains_key(&cn) {
                    accumulator_count = accumulator_count
                        .checked_add(values.len().max(1))
                        .ok_or(())?;
                    if accumulator_count > 100000 {
                        return Err(());
                    }
                }
                let b = nodes[rn].cells.entry(cn).or_insert_with(|| Bucket {
                    rows: 0,
                    acc: (0..values.len()).map(|_| Acc::default()).collect(),
                });
                b.rows += 1;
                for (vi, p) in vp.iter().enumerate() {
                    let k = match &p.idx {
                        Some(idx) => idx.get(r).and_then(|i| *i),
                        None => Some(r),
                    };
                    let Some((present, num, key)) = k.and_then(|i| measures[vi].get(i)) else {
                        continue;
                    };
                    if !present {
                        continue;
                    }
                    let a = &mut b.acc[vi];
                    a.present += 1;
                    if let Some(k) = key {
                        host.charge(k.len() + 1)?;
                        a.keys.insert(k.clone());
                    }
                    if let Some(num) = num {
                        a.numeric += 1;
                        a.sum += num;
                        if a.min.is_none_or(|v| *num < v) {
                            a.min = Some(*num)
                        }
                        if a.max.is_none_or(|v| *num > v) {
                            a.max = Some(*num)
                        }
                        if vs[values[vi]]["fn"] == "median" {
                            host.charge(1)?;
                            a.vals.push(*num)
                        }
                    } else {
                        a.skipped += 1
                    }
                }
            }
        }
    }
    let rg = flatten(
        &nodes,
        0,
        rf.len(),
        spec["subtotals"] != false,
        spec["grandTotals"] != false,
    );
    let cg = flatten(
        &nodes,
        1,
        cf.len(),
        spec["subtotals"] != false,
        spec["grandTotals"] != false,
    );
    let column_count = cg.len().checked_mul(values.len()).ok_or(())?;
    let cell_count = rg.len().checked_mul(column_count).ok_or(())?;
    if cell_count > 100000 {
        return Err(());
    }
    host.charge(cell_count)?;
    let mut columns = vec![];
    for (gi, g) in cg.iter().enumerate() {
        for vi in 0..values.len() {
            columns.push(json!({"group":gi,"vi":vi,"kind":g.kind}))
        }
    }
    for g in &rg {
        for c in &cg {
            if let Some(b) = nodes[g.node].cells.get(&c.node) {
                for a in &b.acc {
                    host.charge(a.vals.len())?;
                }
            }
        }
    }
    let cells = rg
        .iter()
        .map(|g| {
            cg.iter()
                .flat_map(|c| {
                    values.iter().enumerate().map(|(vi, idx)| {
                        finish(
                            nodes[g.node].cells.get(&c.node),
                            vi,
                            vs[*idx]["fn"].as_str().unwrap_or(""),
                        )
                    })
                })
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    let mut header = vec![];
    for l in 0..cf.len() {
        let mut row: Vec<Value> = vec![];
        let mut prev: Option<Vec<i32>> = None;
        for c in &columns {
            let ci = usize_(&c["group"])?;
            let g = &cg[ci];
            let key = g.codes[..(l + 1).min(g.codes.len())].to_vec();
            if prev.as_ref() == Some(&key) {
                let last = row.last_mut().ok_or(())?;
                last["span"] = json!(last["span"].as_u64().ok_or(())? + 1);
                continue;
            }
            prev = Some(key);
            row.push(
                json!({"column":ci,"level":l,"span":1,"kind":g.kind,"total":l>=g.codes.len()}),
            );
        }
        header.push(row);
    }
    if values.len() > 1 || cf.is_empty() {
        header.push(
            columns
                .iter()
                .map(|c| json!({"value":c["vi"],"span":1,"kind":c["kind"],"total":false}))
                .collect(),
        )
    }
    Ok(
        json!({"rowFields":rf,"colFields":cf,"values":values,"rowPlanes":rp,"colPlanes":cp,"rowGroups":rg.iter().map(group_json).collect::<Vec<_>>(),"colGroups":cg.iter().map(group_json).collect::<Vec<_>>(),"columns":columns,"cells":cells,"header":header,"scanned":scanned,"findings":findings}),
    )
}
fn drill(req: &Value, host: &mut Host) -> Result<Value> {
    let rows = array(&req["rows"])?;
    let rp = array(&req["rowPlanes"])?;
    let cp = array(&req["colPlanes"])?;
    let rc = array(&req["rowCodes"])?;
    let cc = array(&req["colCodes"])?;
    if rows.len() > 20000 || rp.len() + cp.len() > 16 || rc.len() > rp.len() || cc.len() > cp.len()
    {
        return Err(());
    }
    host.charge(rows.len() * (1 + rp.len() + cp.len()))?;
    let cap = match parse(&req["cap"])? {
        Cell::Number(n) => n,
        _ => return Err(()),
    };
    let mut out = vec![];
    let mut total = 0;
    for row in rows {
        let i = usize_(row)?;
        let read =
            |p: &Value| -> Result<i64> { array(p)?.get(i).and_then(Value::as_i64).ok_or(()) };
        if req["blanks"] == false
            && (rp.iter().any(|p| read(p) == Ok(-1)) || cp.iter().any(|p| read(p) == Ok(-1)))
        {
            continue;
        }
        let mut keep = true;
        for (planes, codes) in [(rp, rc), (cp, cc)] {
            for (l, c) in codes.iter().enumerate() {
                if read(&planes[l])? != c.as_i64().ok_or(())? {
                    keep = false;
                    break;
                }
            }
        }
        if !keep {
            continue;
        }
        total += 1;
        if (out.len() as f64) < cap {
            out.push(i)
        }
    }
    Ok(json!({"rows":out,"total":total,"truncated":total>out.len()}))
}
fn default(req: &Value) -> Result<Value> {
    let n = usize_(&req["n"])?;
    let cols = array(&req["columns"])?;
    if cols.len() > 10000 {
        return Err(());
    }
    let cat = cols
        .iter()
        .filter(|c| matches!(c["type"].as_str(), Some("text" | "enum" | "bool")))
        .filter(|c| {
            !(n >= 8 && c["distinct"].as_f64().unwrap_or(n as f64) > 8.0f64.max(n as f64 / 2.0))
        })
        .collect::<Vec<_>>();
    let num = cols
        .iter()
        .find(|c| matches!(c["type"].as_str(), Some("number" | "money" | "percent")));
    Ok(if let (Some(first), Some(num)) = (cat.first(), num) {
        json!({"from":req["id"],"rows":[first["id"]],"cols":cat.get(1).map(|c|vec![c["id"].clone()]).unwrap_or_default(),"values":[{"col":num["id"],"fn":"sum"}]})
    } else {
        Value::Null
    })
}
pub fn dispatch(req: &Value) -> Option<Value> {
    let op = req.get("op")?.as_str()?;
    if !op.starts_with("dash.pivot.") {
        return None;
    }
    let empty = json!({});
    let mut host = Host {
        values: req.get("host").unwrap_or(&empty),
        requests: BTreeMap::new(),
        work: 0,
    };
    let result = match op {
        "dash.pivot.run" => run(req, &mut host),
        "dash.pivot.drill" => drill(req, &mut host),
        "dash.pivot.default" => default(req),
        "dash.pivot.new" => Ok(json!({"id":req["id"],"name":req["name"],"kind":"pivot"})),
        _ => return None,
    };
    Some(match result {
        Ok(result) => {
            if host.requests.is_empty() {
                json!({"ok":true,"result":result})
            } else {
                json!({"ok":true,"requests":host.requests.into_values().collect::<Vec<_>>()})
            }
        }
        Err(()) => {
            json!({"ok":false,"error":{"code":"compatibility","message":"pivot input or work budget"}})
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> Value {
        json!({"op":"dash.pivot.run","n":3,"columns":[{"id":"a","name":"A"},{"id":"v","name":"V"}],"computed":[],
        "spec":{"rows":["a"],"cols":[],"values":AGGS.iter().map(|f|json!({"col":"v","fn":f})).collect::<Vec<_>>()},
        "data":{"a":{"enc":"dict","dict":["NORTH","north","South"],"idx":[1,0,2]},"v":{"enc":"raw","v":[1,"bad",null]}},"rows":[0,1,2],"missingFilters":[],"host":{}})
    }
    #[test]
    fn dictionary_codes_first_labels_all_aggregates_and_gap_counts() {
        let r = dispatch(&sample()).unwrap();
        assert_eq!(r["ok"], true);
        let r = &r["result"];
        assert_eq!(r["rowPlanes"], json!([[0, 0, 2]]));
        assert_eq!(r["rowGroups"][0]["labels"], json!([0]));
        assert_eq!(
            r["cells"][0][0],
            json!({"rows":2,"present":2,"numeric":1,"skipped":1,"v":1.0})
        );
        assert_eq!(r["cells"][0][6]["v"], 2.0);
        assert_eq!(r["cells"][1][2]["v"], 0.0);
        assert_eq!(r["cells"][2][2]["v"], 2.0);
    }
    #[test]
    fn strict_numeric_lexemes_booleans_and_signed_zero() {
        for s in ["1.", "1e3", "0x10", "1,00", "12%", "", "+", "1\n2"] {
            assert_eq!(
                numeric(&Cell::Text(s.encode_utf16().collect())),
                None,
                "{s}"
            )
        }
        assert_eq!(
            numeric(&Cell::Text(" -1,234.50 ".encode_utf16().collect())),
            Some(-1234.5)
        );
        assert_eq!(numeric(&Cell::Bool(true)), Some(1.0));
        assert!(numeric(&Cell::Text("-0".encode_utf16().collect()))
            .unwrap()
            .is_sign_negative());
    }
    #[test]
    fn unicode_requires_only_a_lowercase_host_primitive() {
        let mut r = sample();
        r["data"]["a"] = json!({"enc":"raw","v":["ΟΣ","ος","X"]});
        let reply = dispatch(&r).unwrap();
        assert!(reply["requests"].is_array());
        assert!(reply["requests"]
            .as_array()
            .unwrap()
            .iter()
            .all(|r| r["kind"] == "lower"));
        assert!(reply.get("result").is_none());
    }
    #[test]
    fn malformed_and_expansion_budgets_refuse_without_retained_state() {
        let mut r = sample();
        r["n"] = json!(20001);
        assert_eq!(dispatch(&r).unwrap()["ok"], false);
        r = sample();
        r["spec"]["rows"] = json!(vec!["a"; 17]);
        assert_eq!(dispatch(&r).unwrap()["ok"], false);
        r = sample();
        r["data"]["a"]["idx"][0] = json!(-1);
        assert_eq!(dispatch(&r).unwrap()["ok"], false);
        r = sample();
        r["n"] = json!(4000);
        r["data"]["a"] = json!({"enc":"raw","v":(0..4000).collect::<Vec<_>>()});
        r["data"]["v"] = json!({"enc":"raw","v":vec![1;4000]});
        r["spec"]["cols"] = json!(["a"]);
        r["spec"]["values"] = json!(vec![json!({"col":"v","fn":"sum"}); 32]);
        r["rows"] = json!((0..4000).collect::<Vec<_>>());
        assert_eq!(dispatch(&r).unwrap()["ok"], false);
        assert_eq!(dispatch(&sample()).unwrap()["ok"], true);
        assert!(dispatch(&json!({"op":"type.pivot.run"})).is_none());
    }
    #[test]
    fn drill_keeps_fractional_cap_and_code_membership() {
        let r = json!({"op":"dash.pivot.drill","rows":[0,1,2,3],"rowPlanes":[[0,0,0,-1]],"colPlanes":[],"rowCodes":[],"colCodes":[],"blanks":false,"cap":1.5});
        assert_eq!(
            dispatch(&r).unwrap()["result"],
            json!({"rows":[0,1],"total":3,"truncated":true})
        );
    }
}
