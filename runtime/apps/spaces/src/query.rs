// SPDX-License-Identifier: MIT
//! Fixed view-query language. JS supplies Unicode/calendar primitives, never
//! predicate results; Rust owns normalization, readable values and selection.
use serde_json::{json, Value};
use std::{
    cell::RefCell,
    collections::{BTreeMap, HashMap, HashSet},
};

const OPS: [&str; 11] = [
    "eq",
    "ne",
    "gt",
    "gte",
    "lt",
    "lte",
    "contains",
    "notContains",
    "empty",
    "notEmpty",
    "in",
];
const WINDOWS: [&str; 5] = ["today", "week", "month", "past", "future"];
const MAX_ROWS: usize = 10_000;
const MAX_CLAUSES: usize = 256;
const MAX_BYTES: usize = 32 * 1024 * 1024;
const MAX_SESSIONS: usize = 32;
type Result<T> = std::result::Result<T, &'static str>;
fn fail(message: &str) -> Value {
    json!({"ok":false,"error":{"code":"invalid_query","message":message}})
}
fn text(v: &Value) -> &str {
    v["s"].as_str().unwrap_or("")
}
fn kind(v: &Value) -> &str {
    v["k"].as_str().unwrap_or("u")
}
fn empty(v: &Value) -> bool {
    matches!(kind(v), "u" | "null")
        || (kind(v) == "s" && text(v).is_empty())
        || (kind(v) == "a" && v["items"].as_array().is_some_and(Vec::is_empty))
}
fn truthy(v: &Value) -> bool {
    match kind(v) {
        "u" | "null" => false,
        "s" => !text(v).is_empty(),
        "b" => text(v) == "true",
        "n" => {
            v["n"].as_f64().is_some_and(|n| n != 0.0) || matches!(text(v), "Infinity" | "-Infinity")
        }
        _ => true,
    }
}
fn utf16_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}
fn validate_value(v: &Value) -> Result<()> {
    if !matches!(kind(v), "u" | "null" | "s" | "n" | "b" | "a" | "o") || !v.is_object() {
        return Err("invalid value tag");
    }
    if !v["s"].is_string() {
        return Err("missing value spelling");
    }
    if kind(v) == "a" {
        let items = v["items"].as_array().ok_or("array items required")?;
        if items.len() > 100_000 {
            return Err("too many array values");
        }
        for item in items {
            if item.is_null() {
                continue;
            }
            if !item["s"].is_string() || !item["k"].is_string() {
                return Err("invalid array scalar");
            }
        }
    }
    Ok(())
}
fn option<'a>(f: &'a Value, id: &str) -> Option<&'a Value> {
    f["options"]
        .as_array()?
        .iter()
        .find(|o| o["id"].as_str() == Some(id))
}
fn readable_piece<'a>(f: &'a Value, x: &'a Value) -> &'a str {
    option(f, text(x))
        .and_then(|o| o["label"].as_str())
        .unwrap_or(text(x))
}
fn readable(f: &Value, v: &Value) -> Result<String> {
    const MAX_READABLE: usize = 4 * 1024 * 1024;
    let mut out = String::new();
    if kind(v) == "a" {
        let items = v["items"].as_array().unwrap();
        let options = f["options"].as_array().map(Vec::len).unwrap_or(0);
        if items.len().saturating_mul(options) > 5_000_000 {
            return Err("query option lookup budget exceeded");
        }
        for (i, x) in items.iter().enumerate() {
            let value = if x.is_null() {
                ""
            } else {
                readable_piece(f, x)
            };
            let size = out
                .len()
                .checked_add(value.len())
                .and_then(|n| n.checked_add(if i > 0 { 2 } else { 0 }))
                .ok_or("query readable budget exceeded")?;
            if size > MAX_READABLE {
                return Err("query readable budget exceeded");
            }
            if i > 0 {
                out.push_str(", ");
            }
            out.push_str(value);
        }
    } else if !empty(v) {
        let value = readable_piece(f, v);
        if value.len() > MAX_READABLE {
            return Err("query readable budget exceeded");
        }
        out.push_str(value);
    }
    Ok(out)
}
fn stored_has(v: &Value, want: &str) -> bool {
    if kind(v) == "a" {
        v["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|x| !x.is_null() && text(x) == want)
    } else {
        !empty(v) && text(v) == want
    }
}
fn cmp_text(v: &Value) -> String {
    if kind(v) == "a" {
        v["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| {
                if x.is_null() || matches!(kind(x), "u" | "null") {
                    ""
                } else {
                    text(x)
                }
            })
            .collect::<Vec<_>>()
            .join(", ")
    } else {
        text(v).into()
    }
}
#[derive(Clone)]
struct Clause {
    key: String,
    op: String,
    value: Option<Value>,
    index: usize,
}
impl Clause {
    fn usable(&self) -> bool {
        OPS.contains(&self.op.as_str())
            && (matches!(self.op.as_str(), "empty" | "notEmpty")
                || self
                    .value
                    .as_ref()
                    .is_some_and(|v| kind(v) != "s" || !text(v).is_empty()))
    }
    fn applies(&self) -> bool {
        !OPS.contains(&self.op.as_str()) || self.usable()
    }
    fn want(&self) -> &str {
        self.value.as_ref().map(text).unwrap_or("undefined")
    }
}
fn clauses(filter: &Value) -> Result<Vec<Clause>> {
    let mut out = vec![];
    if let Some(raw) = filter["where"].as_array() {
        if raw.len() > MAX_CLAUSES {
            return Err("query clause budget exceeded");
        }
        for (index, c) in raw.iter().enumerate() {
            let (Some(key), Some(op)) = (
                c["key"].as_str().filter(|s| !s.is_empty()),
                c["op"].as_str().filter(|s| !s.is_empty()),
            ) else {
                continue;
            };
            let value = c.get("v").filter(|v| matches!(kind(v), "s" | "n")).cloned();
            if let Some(v) = &value {
                validate_value(v)?;
            }
            out.push(Clause {
                key: key.into(),
                op: op.into(),
                value,
                index,
            });
        }
    }
    Ok(out)
}
fn metadata(filter: &Value) -> Result<Value> {
    let clauses = clauses(filter)?;
    let mut unknown = vec![];
    for c in &clauses {
        let key = if !OPS.contains(&c.op.as_str()) {
            Some(c.op.clone())
        } else if c.op == "in" && !WINDOWS.contains(&c.want()) {
            Some(format!("in:{}", c.want()))
        } else {
            None
        };
        if let Some(key) = key {
            if !unknown.contains(&key) {
                unknown.push(key);
            }
        }
    }
    let count = clauses.iter().filter(|c| c.usable()).count();
    let is_count = filter["is"]
        .as_array()
        .map(|a| a.iter().filter(|v| truthy(&v["length"])).count())
        .unwrap_or(0);
    Ok(
        json!({"indices":clauses.iter().map(|c|c.index).collect::<Vec<_>>(),"any":kind(&filter["any"])=="b"&&text(&filter["any"])=="true","unknown":unknown,"count":count,"filterCount":count+is_count+usize::from(truthy(&filter["open"]))}),
    )
}
fn ops(vt: &str) -> Value {
    json!(match vt {
        "number" => vec!["eq", "ne", "gt", "gte", "lt", "lte", "empty", "notEmpty"],
        "date" => vec!["in", "eq", "ne", "lt", "lte", "gt", "gte", "empty", "notEmpty"],
        "select" => vec!["eq", "ne", "contains", "empty", "notEmpty"],
        "labels" => vec!["eq", "ne", "contains", "notContains", "empty", "notEmpty"],
        _ => vec!["contains", "notContains", "eq", "ne", "empty", "notEmpty"],
    })
}
fn field<'a>(fields: &'a [Value], key: &str) -> &'a Value {
    fields
        .iter()
        .find(|f| f["key"].as_str() == Some(key))
        .unwrap_or(&Value::Null)
}
fn value<'a>(row: &'a Value, key: &str) -> &'a Value {
    if key == ":title" {
        let v = &row["title"];
        return if matches!(kind(v), "u" | "null") {
            &EMPTY_STRING
        } else {
            v
        };
    }
    row["values"]
        .as_array()
        .and_then(|a| a.iter().rev().find(|e| e[0].as_str() == Some(key)))
        .map(|e| &e[1])
        .unwrap_or(&UNDEFINED)
}
// A missing field value and a missing page title have different legacy shapes.
static EMPTY_STRING: std::sync::LazyLock<Value> =
    std::sync::LazyLock::new(|| json!({"k":"s","s":"","n":0}));
static UNDEFINED: std::sync::LazyLock<Value> =
    std::sync::LazyLock::new(|| json!({"k":"u","s":"undefined","n":null}));

#[derive(Default)]
struct Range {
    from: Option<String>,
    to: Option<String>,
}
struct CalendarTask {
    word: String,
    stage: u8,
    from: String,
}
struct Session {
    input: Value,
    clauses: Vec<Clause>,
    folds: HashMap<String, String>,
    fold_inputs: Vec<String>,
    ranges: HashMap<String, Range>,
    tasks: Vec<CalendarTask>,
    task: usize,
    pending: Vec<Value>,
    bytes: usize,
}
impl Session {
    fn new(req: &Value) -> Result<Self> {
        let bytes = req
            .to_string()
            .len()
            .checked_mul(6)
            .ok_or("query byte budget exceeded")?;
        if bytes > MAX_BYTES {
            return Err("query byte budget exceeded");
        }
        let mode = req["mode"].as_str().ok_or("query mode required")?;
        if !matches!(mode, "clauses" | "filter" | "clause" | "window") {
            return Err("unknown query mode");
        }
        let clauses = if mode == "window" {
            vec![]
        } else {
            clauses(&req["filter"])?
        };
        let rows = req["rows"].as_array().ok_or("query rows required")?;
        if rows.len() > MAX_ROWS || rows.len().saturating_mul(clauses.len()) > 1_000_000 {
            return Err("query work budget exceeded");
        }
        let fields = req["fields"].as_array().ok_or("query fields required")?;
        if mode == "clause" && (rows.len() != 1 || clauses.len() != 1) {
            return Err("one direct clause and row required");
        }
        if fields.len() > 10_000 {
            return Err("query schema budget exceeded");
        }
        for row in rows {
            validate_value(&row["title"])?;
            let vs = row["values"].as_array().ok_or("row values required")?;
            for entry in vs {
                if !entry[0].is_string() {
                    return Err("value key required");
                }
                validate_value(&entry[1])?;
            }
        }
        let schema_size = fields
            .iter()
            .map(|f| f["options"].as_array().map(Vec::len).unwrap_or(0))
            .sum::<usize>()
            + fields.len()
            + 1;
        let value_count = rows
            .iter()
            .map(|r| r["values"].as_array().unwrap().len())
            .sum::<usize>();
        let is_count = req["filter"]["is"].as_array().map(Vec::len).unwrap_or(0);
        let lookup_work = rows
            .len()
            .saturating_mul(clauses.len() + 1)
            .saturating_mul(schema_size)
            .saturating_add(value_count.saturating_mul(clauses.len() + is_count));
        if lookup_work > 5_000_000 {
            return Err("query lookup budget exceeded");
        }
        let mut fold_inputs = vec![];
        let mut seen = HashSet::new();
        let mut fold_bytes = 0usize;
        let mut readable_work = 0usize;
        let mut push = |s: String| -> Result<()> {
            readable_work = readable_work
                .checked_add(s.len())
                .ok_or("query text work budget exceeded")?;
            if readable_work > MAX_BYTES {
                return Err("query text work budget exceeded");
            }
            if !seen.contains(&s) {
                fold_bytes = fold_bytes
                    .checked_add(s.len())
                    .ok_or("query fold budget exceeded")?;
                if bytes.saturating_add(fold_bytes.saturating_mul(4)) > MAX_BYTES {
                    return Err("query fold budget exceeded");
                }
                seen.insert(s.clone());
                fold_inputs.push(s);
            }
            Ok(())
        };
        for c in clauses
            .iter()
            .filter(|c| c.usable() && matches!(c.op.as_str(), "contains" | "notContains"))
        {
            push(c.want().to_owned())?;
            for row in rows {
                push(readable(
                    if c.key == ":title" {
                        &Value::Null
                    } else {
                        field(fields, &c.key)
                    },
                    value(row, &c.key),
                )?)?;
            }
        }
        let words: Vec<String> = if mode == "window" {
            vec![req["window"].as_str().ok_or("window word required")?.into()]
        } else {
            clauses
                .iter()
                .filter(|c| c.usable() && c.op == "in")
                .map(|c| c.want().into())
                .collect()
        };
        let mut tasks = vec![];
        let mut unique = HashSet::new();
        for word in words {
            if WINDOWS.contains(&word.as_str()) && unique.insert(word.clone()) {
                tasks.push(CalendarTask {
                    word,
                    stage: 0,
                    from: String::new(),
                });
            }
        }
        let extra = fold_inputs
            .iter()
            .map(String::len)
            .sum::<usize>()
            .checked_mul(4)
            .ok_or("query fold budget exceeded")?;
        let bytes = bytes
            .checked_add(extra)
            .ok_or("query fold budget exceeded")?;
        if bytes > MAX_BYTES {
            return Err("query fold budget exceeded");
        }
        Ok(Self {
            input: req.clone(),
            clauses,
            folds: HashMap::new(),
            fold_inputs,
            ranges: HashMap::new(),
            tasks,
            task: 0,
            pending: vec![],
            bytes,
        })
    }
    fn requests(&mut self) -> Result<Vec<Value>> {
        if !self.fold_inputs.is_empty() {
            return Ok(self
                .fold_inputs
                .iter()
                .map(|s| json!({"kind":"lower","value":s}))
                .collect());
        }
        let today = self.input["today"]
            .as_str()
            .ok_or("viewer today required")?;
        while self.task < self.tasks.len() {
            let t = &mut self.tasks[self.task];
            let request = match (t.word.as_str(), t.stage) {
                ("today", _) => {
                    self.ranges.insert(
                        t.word.clone(),
                        Range {
                            from: Some(today.into()),
                            to: Some(today.into()),
                        },
                    );
                    self.task += 1;
                    continue;
                }
                ("past", 0) => json!({"kind":"step","iso":today,"days":-1}),
                ("future", 0) => json!({"kind":"step","iso":today,"days":1}),
                ("month" | "week", 0) => json!({"kind":"parts","iso":today}),
                ("week", 1) => json!({"kind":"step","iso":today,"days":self.input["weekBack"]}),
                ("week", 2) => json!({"kind":"step","iso":t.from,"days":6}),
                _ => return Err("invalid calendar state"),
            };
            return Ok(vec![request]);
        }
        Ok(vec![])
    }
    fn advance(&mut self, results: &Value) -> Result<()> {
        let a = results
            .as_array()
            .ok_or("host primitive results required")?;
        if a.len() != self.pending.len() {
            return Err("wrong primitive result count");
        }
        if !self.fold_inputs.is_empty() {
            for (s, result) in std::mem::take(&mut self.fold_inputs).into_iter().zip(a) {
                self.folds.insert(
                    s,
                    result
                        .as_str()
                        .ok_or("lowercase result must be text")?
                        .into(),
                );
            }
            return Ok(());
        }
        let t = self.tasks.get_mut(self.task).ok_or("no calendar task")?;
        let result = &a[0];
        match (t.word.as_str(), t.stage) {
            ("past", 0) => {
                self.ranges.insert(
                    t.word.clone(),
                    Range {
                        from: None,
                        to: Some(result.as_str().ok_or("calendar date required")?.into()),
                    },
                );
                self.task += 1;
            }
            ("future", 0) => {
                self.ranges.insert(
                    t.word.clone(),
                    Range {
                        from: Some(result.as_str().ok_or("calendar date required")?.into()),
                        to: None,
                    },
                );
                self.task += 1;
            }
            ("month", 0) => {
                let y = result["year"].as_str().ok_or("calendar year required")?;
                let m = result["month"].as_str().ok_or("calendar month required")?;
                let m = if m.len() < 2 {
                    format!("0{m}")
                } else {
                    m.into()
                };
                self.ranges.insert(
                    t.word.clone(),
                    Range {
                        from: Some(format!("{y}-{m}-01")),
                        to: Some(
                            result["last"]
                                .as_str()
                                .ok_or("calendar last day required")?
                                .into(),
                        ),
                    },
                );
                self.task += 1;
            }
            ("week", 0) => {
                let dow = result["weekday"]
                    .as_i64()
                    .filter(|d| (0..=6).contains(d))
                    .ok_or("invalid local weekday")?;
                let first = self.input["weekStart"]
                    .as_i64()
                    .filter(|d| (0..=6).contains(d))
                    .ok_or("invalid week start")?;
                self.input["weekBack"] = json!(-((dow - first + 7) % 7));
                t.stage = 1;
            }
            ("week", 1) => {
                t.from = result.as_str().ok_or("calendar date required")?.into();
                t.stage = 2;
            }
            ("week", 2) => {
                self.ranges.insert(
                    t.word.clone(),
                    Range {
                        from: Some(t.from.clone()),
                        to: Some(result.as_str().ok_or("calendar date required")?.into()),
                    },
                );
                self.task += 1;
            }
            _ => return Err("unexpected calendar result"),
        }
        Ok(())
    }
    fn clause(&self, row: &Value, c: &Clause) -> Option<bool> {
        if !OPS.contains(&c.op.as_str()) {
            return None;
        }
        let fields = self.input["fields"].as_array().unwrap();
        let f = if c.key == ":title" {
            &Value::Null
        } else {
            field(fields, &c.key)
        };
        let v = value(row, &c.key);
        if c.op == "empty" {
            return Some(empty(v));
        }
        if c.op == "notEmpty" {
            return Some(!empty(v));
        }
        let want = c.value.as_ref()?;
        if kind(want) == "s" && text(want).is_empty() {
            return None;
        }
        Some(match c.op.as_str() {
            "eq" => stored_has(v, text(want)),
            "ne" => !stored_has(v, text(want)),
            "contains" | "notContains" => {
                let a = readable(f, v).ok()?;
                let yes = self.folds.get(&a)?.contains(self.folds.get(text(want))?);
                if c.op == "contains" {
                    yes
                } else {
                    !yes
                }
            }
            "in" => {
                let r = self.ranges.get(text(want))?;
                !empty(v)
                    && r.from
                        .as_ref()
                        .is_none_or(|from| utf16_cmp(text(v), from) != std::cmp::Ordering::Less)
                    && r.to
                        .as_ref()
                        .is_none_or(|to| utf16_cmp(text(v), to) != std::cmp::Ordering::Greater)
            }
            _ => {
                if empty(v) {
                    return Some(false);
                }
                let d = if f["vt"] == "number" {
                    if kind(v) == "a" {
                        return Some(false);
                    }
                    let (Some(a), Some(b)) = (v["n"].as_f64(), want["n"].as_f64()) else {
                        return Some(false);
                    };
                    a.partial_cmp(&b)?
                } else {
                    utf16_cmp(&cmp_text(v), text(want))
                };
                match c.op.as_str() {
                    "gt" => d.is_gt(),
                    "gte" => !d.is_lt(),
                    "lt" => d.is_lt(),
                    _ => !d.is_gt(),
                }
            }
        })
    }
    fn passes(&self, row: &Value) -> bool {
        let filter = &self.input["filter"];
        if self.input["mode"] == "filter" {
            if truthy(&filter["open"]) {
                let fields = self.input["fields"].as_array().unwrap();
                let pf = fields
                    .iter()
                    .find(|f| {
                        f["options"]
                            .as_array()
                            .is_some_and(|opts| opts.iter().any(|o| truthy(&o["group"])))
                    })
                    .unwrap_or(&Value::Null);
                let v = value(row, pf["key"].as_str().unwrap_or(""));
                if option(pf, text(v))
                    .is_some_and(|o| matches!(text(&o["group"]), "done" | "cancelled"))
                {
                    return false;
                }
            }
            if let Some(is) = filter["is"].as_array() {
                for entry in is {
                    let v = &entry["value"];
                    if kind(v) != "a" || v["items"].as_array().unwrap().is_empty() {
                        continue;
                    }
                    let mine = value(row, entry["key"].as_str().unwrap_or(""));
                    let yes = v["items"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .filter(|v| !v.is_null())
                        .any(|w| {
                            if kind(mine) == "a" {
                                stored_has(mine, text(w))
                            } else {
                                (if matches!(kind(mine), "u" | "null") {
                                    ""
                                } else {
                                    text(mine)
                                }) == text(w)
                            }
                        });
                    if !yes {
                        return false;
                    }
                }
            }
        }
        let list: Vec<_> = self.clauses.iter().filter(|c| c.applies()).collect();
        if list.is_empty() {
            return true;
        }
        if kind(&filter["any"]) == "b" && text(&filter["any"]) == "true" {
            list.iter().any(|c| self.clause(row, c) != Some(false))
        } else {
            list.iter().all(|c| self.clause(row, c) != Some(false))
        }
    }
    fn next(&mut self, handle: u32) -> Result<Value> {
        let requests = self.requests()?;
        if !requests.is_empty() {
            self.pending = requests;
            return Ok(json!({"ok":true,"status":"host","handle":handle,"requests":self.pending}));
        }
        let mode = self.input["mode"].as_str().unwrap();
        let value = if mode == "window" {
            self.ranges
                .get(self.input["window"].as_str().unwrap())
                .map(|r| {
                    let mut m = serde_json::Map::new();
                    if let Some(v) = &r.from {
                        m.insert("from".into(), json!(v));
                    }
                    if let Some(v) = &r.to {
                        m.insert("to".into(), json!(v));
                    }
                    Value::Object(m)
                })
                .unwrap_or(Value::Null)
        } else if mode == "clause" {
            let row = &self.input["rows"][0];
            self.clauses
                .first()
                .and_then(|c| self.clause(row, c))
                .map(Value::Bool)
                .unwrap_or(Value::Null)
        } else {
            json!(self.input["rows"]
                .as_array()
                .unwrap()
                .iter()
                .enumerate()
                .filter(|(_, r)| self.passes(r))
                .map(|(i, _)| i)
                .collect::<Vec<_>>())
        };
        Ok(json!({"ok":true,"status":"done","handle":handle,"value":value}))
    }
}
thread_local! {static SESSIONS:RefCell<BTreeMap<u32,Session>>=const{RefCell::new(BTreeMap::new())};}
fn handle(req: &Value) -> Result<u32> {
    req["handle"]
        .as_u64()
        .filter(|n| *n > 0 && *n <= u32::MAX as u64)
        .map(|n| n as u32)
        .ok_or("query handle must be nonzero u32")
}
pub(super) fn dispatch(req: &Value) -> Option<Value> {
    let op = req["op"].as_str()?;
    if !op.starts_with("spaces.query.") {
        return None;
    }
    let result = (|| -> Result<Value> {
        match op {
            "spaces.query.meta" => Ok(json!({"ok": true, "value": metadata(&req["filter"])?})),
            "spaces.query.ops" => Ok(json!({"ok": true, "value": ops(req["vt"].as_str().unwrap_or(""))})),
            "spaces.query.readable" => {
                validate_value(&req["value"])?;
                Ok(json!({"ok": true, "value": readable(&req["field"], &req["value"])?}))
            }
            _ => SESSIONS.with(|store| -> Result<Value> {
                let mut store = store.borrow_mut();
                match op {
                    "spaces.query.stats" => Ok(json!({"ok": true, "sessions": store.len(), "bytes": store.values().map(|s| s.bytes).sum::<usize>()})),
                    "spaces.query.dispose" => { store.remove(&handle(req)?); Ok(json!({"ok": true})) }
                    "spaces.query.start" => {
                        let id = handle(req)?;
                        if store.contains_key(&id) { return Err("query handle already active"); }
                        if store.len() >= MAX_SESSIONS { return Err("query session budget exceeded"); }
                        let mut session = Session::new(req)?;
                        if store.values().map(|s| s.bytes).sum::<usize>() + session.bytes > MAX_BYTES { return Err("query retained budget exceeded"); }
                        let result = session.next(id)?;
                        if result["status"] == "host" { store.insert(id, session); }
                        Ok(result)
                    }
                    "spaces.query.advance" => {
                        let id = handle(req)?;
                        let mut session = store.remove(&id).ok_or("unknown query handle")?;
                        session.advance(&req["results"])?;
                        let result = session.next(id)?;
                        if result["status"] == "host" { store.insert(id, session); }
                        Ok(result)
                    }
                    _ => Err("unknown query operation"),
                }
            }),
        }
    })();
    Some(result.unwrap_or_else(fail))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn string(s: &str) -> Value {
        json!({"k":"s","s":s,"n":null})
    }
    fn filter_input(any: Value) -> Value {
        json!({"mode":"filter","fields":[],"rows":[{"title":string("page"),"values":[["n",{"k":"n","s":"0","n":0}]]}],"today":"2026-03-08","weekStart":1,
            "filter":{"any":any,"where":[{"key":"n","op":"gt","v":{"k":"n","s":"3","n":3}},{"key":"n","op":"future-op"}]}})
    }
    #[test]
    fn unknown_clauses_preserve_superset_and_strict_any() {
        let mut any = Session::new(&filter_input(json!({"k":"b","s":"true"}))).unwrap();
        assert_eq!(any.next(1).unwrap()["value"], json!([0]));
        let mut all = Session::new(&filter_input(string("true"))).unwrap();
        assert_eq!(all.next(2).unwrap()["value"], json!([]));
        let m=metadata(&json!({"where":[null,{"key":"x","op":"future"},{"key":"x","op":"in","v":string("fortnight")},{"key":"x","op":"future"},{"key":"x","op":"eq","v":string("")}]})).unwrap();
        assert_eq!(m["unknown"], json!(["future", "in:fortnight"]));
        assert_eq!(m["count"], 1);
        assert_eq!(m["indices"], json!([1, 2, 3, 4]));
    }
    #[test]
    fn readable_rules_keep_first_option_and_sparse_array_slots() {
        let f = json!({"options":[{"id":"a","label":"ΟΣ"},{"id":"a","label":"wrong"}]});
        let v = json!({"k":"a","s":"a,,","items":[string("a"),null,{"k":"null","s":"null"}]});
        assert_eq!(readable(&f, &v).unwrap(), "ΟΣ, , null");
        assert!(stored_has(&v, "null"));
        assert!(!stored_has(&v, "undefined"));
        assert!(utf16_cmp("😀", "\u{e000}").is_lt());
    }
    #[test]
    fn week_offsets_are_rust_decisions_over_exact_local_date_primitives() {
        let mut s=Session::new(&json!({"mode":"window","window":"week","today":"2026-03-08","weekStart":1,"fields":[],"rows":[]})).unwrap();
        assert_eq!(s.next(7).unwrap()["requests"][0]["kind"], "parts");
        s.advance(&json!([{"year":"2026","month":"3","weekday":0,"last":"2026-03-31"}]))
            .unwrap();
        assert_eq!(
            s.next(7).unwrap()["requests"][0],
            json!({"kind":"step","iso":"2026-03-08","days":-6})
        );
        s.advance(&json!(["2026-03-02"])).unwrap();
        assert_eq!(
            s.next(7).unwrap()["requests"][0],
            json!({"kind":"step","iso":"2026-03-02","days":6})
        );
        s.advance(&json!(["2026-03-08"])).unwrap();
        assert_eq!(
            s.next(7).unwrap()["value"],
            json!({"from":"2026-03-02","to":"2026-03-08"})
        );
    }
    #[test]
    fn invalid_advance_drops_the_owned_handle() {
        let request = json!({"op":"spaces.query.start","handle":22,"mode":"window","window":"week","today":"2026-03-08","weekStart":1,"fields":[],"rows":[]});
        assert_eq!(dispatch(&request).unwrap()["status"], "host");
        assert_eq!(
            dispatch(&json!({"op":"spaces.query.advance","handle":22,"results":[]})).unwrap()["ok"],
            false
        );
        assert_eq!(
            dispatch(&json!({"op":"spaces.query.stats"})).unwrap()["sessions"],
            0
        );
        assert_eq!(
            dispatch(&json!({"op":"spaces.query.start","handle":4294967296u64})).unwrap()["ok"],
            false
        );
    }
    #[test]
    fn repeated_option_labels_cannot_amplify_into_unbounded_strings() {
        let f = json!({"options":[{"id":"a","label":"x".repeat(16384)}]});
        let v = json!({"k":"a","s":"a","items":vec![string("a");10000]});
        assert_eq!(
            readable(&f, &v).unwrap_err(),
            "query readable budget exceeded"
        );
        let mut req = filter_input(json!({"k":"b","s":"true"}));
        req["fields"] = json!([{"key":"n","options":[{"id":"a","label":"x".repeat(1_000_000)}]}]);
        req["rows"] = json!(vec![
            json!({"title":string("p"),"values":[["n",string("a")]]});
            100
        ]);
        req["filter"] = json!({"where":[{"key":"n","op":"contains","v":string("x")}]});
        assert_eq!(
            Session::new(&req).err().unwrap(),
            "query text work budget exceeded"
        );
    }
}
