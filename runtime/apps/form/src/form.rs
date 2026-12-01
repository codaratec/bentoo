// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Form-specific business rules. JSON and the document format stay unchanged;
//! the host provides ECMAScript trim/lowercase/Number lexical results so Unicode
//! and numeric input retain precisely the semantics of the existing editor.
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet};

const OTHER: &str = "~other";
const MAX_TEXT: usize = 20_000;
const TYPES: &[&str] = &[
    "text",
    "paragraph",
    "choice",
    "multi",
    "dropdown",
    "scale",
    "number",
    "date",
    "yesno",
    "rating",
    "ranking",
    "matrix",
    "time",
    "email",
    "url",
    "phone",
    "consent",
    "note",
];
fn array(v: &Value) -> &[Value] {
    v.as_array().map(Vec::as_slice).unwrap_or(&[])
}
fn text(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}
fn kind(item: &Value) -> &str {
    text(&item["type"])
}
fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|n| n != 0.0),
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}
fn option_ids(item: &Value) -> Vec<String> {
    let mut ids = Vec::new();
    for option in array(&item["options"]) {
        if let Some(id) = option["id"].as_str() {
            if !ids.iter().any(|x| x == id) {
                ids.push(id.to_owned());
            }
        }
    }
    ids
}
fn rows(item: &Value) -> Vec<String> {
    array(&item["rows"])
        .iter()
        .filter_map(|r| r["id"].as_str())
        .map(str::to_owned)
        .collect()
}
fn has_other(item: &Value) -> bool {
    item["other"] == true && matches!(kind(item), "choice" | "multi")
}
fn choice_ids(item: &Value) -> Vec<String> {
    let mut ids = option_ids(item);
    if has_other(item) && !ids.iter().any(|s| s == OTHER) {
        ids.push(OTHER.to_owned());
    }
    ids
}
fn integer(v: &Value, fallback: f64) -> f64 {
    v.as_f64()
        .filter(|n| n.is_finite() && n.fract() == 0.0)
        .unwrap_or(fallback)
}
fn scale(item: &Value) -> (f64, f64) {
    let min = integer(&item["min"], 1.0);
    let max = integer(&item["max"], 5.0);
    if max < min || max - min > 100.0 {
        (1.0, 5.0)
    } else {
        (min, max)
    }
}
fn rating(item: &Value) -> f64 {
    let max = integer(&item["max"], 5.0);
    if !(3.0..=10.0).contains(&max) {
        5.0
    } else {
        max
    }
}
fn utf16_len(s: &str) -> usize {
    s.encode_utf16().count()
}

struct Lexicon<'a>(&'a Value);
impl Lexicon<'_> {
    fn trim<'a>(&'a self, s: &'a str) -> &'a str {
        self.0.get(s).and_then(|v| v["trim"].as_str()).unwrap_or(s)
    }
    fn lower<'a>(&'a self, s: &'a str) -> &'a str {
        self.0.get(s).and_then(|v| v["lower"].as_str()).unwrap_or(s)
    }
    fn number(&self, v: &Value) -> Option<f64> {
        if let Some(n) = v.as_f64() {
            return n.is_finite().then_some(n);
        }
        v.as_str()
            .and_then(|s| self.0.get(s))
            .and_then(|v| v["number"].as_f64())
            .filter(|n| n.is_finite())
    }
}
fn known_values(ids: &[String], raw: &Value) -> Vec<Value> {
    let mut kept = Vec::new();
    for value in array(raw) {
        if value.as_str().is_some_and(|s| ids.iter().any(|id| id == s)) && !kept.contains(value) {
            kept.push(value.clone());
        }
    }
    kept
}
fn permutation(item: &Value, value: &Value) -> bool {
    let ids = option_ids(item);
    value.is_array()
        && !ids.is_empty()
        && array(value).len() == ids.len()
        && known_values(&ids, value).len() == ids.len()
}
fn clean_matrix(item: &Value, value: &Value) -> Option<Value> {
    if !value.is_object() {
        return None;
    }
    let cols = option_ids(item);
    let mut out = Map::new();
    for row in rows(item) {
        let Some(x) = value.get(&row) else {
            continue;
        };
        if item["multiple"] == true {
            if !x.is_array() {
                continue;
            }
            let kept = known_values(&cols, x);
            if !kept.is_empty() {
                out.insert(row, Value::Array(kept));
            }
        } else if x.as_str().is_some_and(|s| cols.iter().any(|c| c == s)) {
            out.insert(row, x.clone());
        }
    }
    (!out.is_empty()).then_some(Value::Object(out))
}
fn clean(item: &Value, value: &Value, lex: &Lexicon<'_>) -> Option<Value> {
    match kind(item) {
        "text" | "paragraph" | "date" => value
            .as_str()
            .filter(|s| !lex.trim(s).is_empty())
            .map(|_| value.clone()),
        "time" | "email" | "url" | "phone" => value
            .as_str()
            .map(|s| lex.trim(s))
            .filter(|s| !s.is_empty())
            .map(|s| json!(s)),
        "number" => lex.number(value).map(|n| json!(n)),
        "scale" => {
            let n = lex.number(value)?;
            let (min, max) = scale(item);
            (n.fract() == 0.0 && n >= min && n <= max).then(|| json!(n))
        }
        "rating" => {
            let n = lex.number(value)?;
            (n.fract() == 0.0 && n >= 1.0 && n <= rating(item)).then(|| json!(n))
        }
        "yesno" => matches!(value.as_str(), Some("yes" | "no")).then(|| value.clone()),
        "consent" => (value == "yes").then(|| value.clone()),
        "ranking" => permutation(item, value).then(|| value.clone()),
        "matrix" => clean_matrix(item, value),
        "choice" | "dropdown" => value
            .as_str()
            .filter(|s| choice_ids(item).iter().any(|id| id == *s))
            .map(|_| value.clone()),
        "multi" => {
            let kept = known_values(&choice_ids(item), value);
            (value.is_array() && !kept.is_empty()).then(|| Value::Array(kept))
        }
        _ => None,
    }
}

struct Hit<'a> {
    id: String,
    item: &'a Value,
    value: Value,
}
fn equals(item: &Value, a: &Value, value: &Value, lex: &Lexicon<'_>) -> bool {
    if !value.is_string() && !value.is_number() {
        return false;
    }
    if let Some(a) = a.as_f64() {
        return lex.number(value).is_some_and(|v| a == v);
    }
    if matches!(kind(item), "matrix" | "ranking") || a.is_object() {
        return false;
    }
    // The host projects numeric condition operands to their JS String value.
    let Some(v) = value.as_str() else {
        return false;
    };
    if let Some(a) = a.as_array() {
        return a.len() == 1 && a[0] == v;
    }
    if matches!(kind(item), "choice" | "multi" | "dropdown") {
        return a == v;
    }
    a.as_str().is_some_and(|a| lex.lower(a) == lex.lower(v))
}
fn holds(c: &Value, known: &[Hit<'_>], lex: &Lexicon<'_>) -> bool {
    if !c.is_object() && !c.is_array() {
        return false;
    }
    let hit = c["q"]
        .as_str()
        .and_then(|q| known.iter().find(|h| h.id == q));
    let v = &c["v"];
    match text(&c["op"]) {
        "answered" => hit.is_some(),
        "empty" => hit.is_none(),
        "is" => hit.is_some_and(|h| equals(h.item, &h.value, v, lex)),
        "isNot" => hit.is_none_or(|h| !equals(h.item, &h.value, v, lex)),
        "has" => hit.is_some_and(|h| {
            if matches!(kind(h.item), "matrix" | "ranking") {
                return false;
            }
            let Some(v) = v.as_str() else {
                return false;
            };
            if let Some(a) = h.value.as_array() {
                a.iter().any(|a| a == v)
            } else {
                h.value == v
            }
        }),
        "lt" | "gt" => hit
            .and_then(|h| h.value.as_f64())
            .zip(lex.number(v))
            .is_some_and(|(a, b)| if c["op"] == "lt" { a < b } else { a > b }),
        _ => false,
    }
}
fn shown(show_if: &Value, known: &[Hit<'_>], lex: &Lexicon<'_>) -> bool {
    if let Some(all) = show_if["all"].as_array() {
        if !all.iter().all(|c| holds(c, known, lex)) {
            return false;
        }
    }
    if let Some(any) = show_if["any"].as_array() {
        if !any.is_empty() && !any.iter().any(|c| holds(c, known, lex)) {
            return false;
        }
    }
    true
}
struct Walk<'a> {
    ids: Vec<String>,
    known: Vec<Hit<'a>>,
    others: BTreeMap<String, String>,
}
fn walk<'a>(doc: &'a Value, answers: &Value, lex: &Lexicon<'_>) -> Walk<'a> {
    let mut out = Walk {
        ids: Vec::new(),
        known: Vec::new(),
        others: BTreeMap::new(),
    };
    let mut seen = BTreeSet::new();
    for page in array(&doc["pages"]) {
        if !shown(&page["showIf"], &out.known, lex) {
            continue;
        }
        if let Some(id) = page["id"].as_str() {
            if seen.insert(id.to_owned()) {
                out.ids.push(id.to_owned());
            }
        }
        for item in array(&page["items"]) {
            if !shown(&item["showIf"], &out.known, lex) {
                continue;
            }
            let id = text(&item["id"]);
            if seen.insert(id.to_owned()) {
                out.ids.push(id.to_owned());
            }
            let Some(value) = clean(item, &answers[id], lex) else {
                continue;
            };
            let other_chosen = has_other(item)
                && (value == OTHER
                    || value
                        .as_array()
                        .is_some_and(|a| a.iter().any(|v| v == OTHER)));
            if other_chosen {
                if let Some(text) = answers[format!("{id}~other")]
                    .as_str()
                    .filter(|s| !lex.trim(s).is_empty())
                {
                    out.others.insert(id.to_owned(), text.to_owned());
                }
            }
            let next = Hit {
                id: id.to_owned(),
                item,
                value,
            };
            if let Some(at) = out.known.iter().position(|h| h.id == id) {
                out.known[at] = next;
            } else {
                out.known.push(next);
            }
        }
    }
    out
}

fn score(doc: &Value, answers: &Value, lex: &Lexicon<'_>) -> Value {
    if !truthy(&doc["quiz"]["on"]) {
        return Value::Null;
    }
    let walked = walk(doc, answers, lex);
    let mut keyed = false;
    let mut got = 0.0;
    let mut max = 0.0;
    let mut per = Map::new();
    for page in array(&doc["pages"]) {
        for item in array(&page["items"]) {
            let keys = array(&item["correct"]);
            if kind(item) == "note" || keys.is_empty() || !keys.iter().all(Value::is_string) {
                continue;
            }
            keyed = true;
            let id = text(&item["id"]);
            if !walked.ids.iter().any(|s| s == id) {
                continue;
            }
            let points = item["points"]
                .as_f64()
                .filter(|n| n.is_finite() && *n >= 0.0)
                .unwrap_or(1.0);
            let answer = walked.known.iter().find(|h| h.id == id).map(|h| &h.value);
            let right = answer.is_some_and(|a| {
                if matches!(kind(item), "ranking" | "matrix") || a.is_object() {
                    return false;
                }
                if let Some(a) = a.as_array() {
                    let want: BTreeSet<_> = keys.iter().map(text).collect();
                    return a.len() == want.len() && a.iter().all(|v| want.contains(text(v)));
                }
                if let Some(n) = a.as_f64() {
                    return keys
                        .iter()
                        .any(|key| lex.number(key).is_some_and(|v| v == n));
                }
                if matches!(kind(item), "choice" | "multi" | "dropdown") {
                    return keys.contains(a);
                }
                a.as_str()
                    .is_some_and(|a| keys.iter().any(|key| lex.lower(text(key)) == lex.lower(a)))
            });
            let earned = if right { points } else { 0.0 };
            got += earned;
            max += points;
            per.insert(
                id.to_owned(),
                json!({"got":earned,"max":points,"right":right}),
            );
        }
    }
    if keyed {
        json!({"got":got,"max":max,"per":per})
    } else {
        Value::Null
    }
}

fn real_date(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 10
        || b[4] != b'-'
        || b[7] != b'-'
        || b.iter()
            .enumerate()
            .any(|(i, c)| i != 4 && i != 7 && !c.is_ascii_digit())
    {
        return false;
    }
    let Ok(year) = s[..4].parse::<u32>() else {
        return false;
    };
    let month = s[5..7].parse::<usize>().unwrap_or(0);
    let day = s[8..].parse::<u32>().unwrap_or(0);
    if year == 0 || !(1..=12).contains(&month) || day == 0 {
        return false;
    }
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = [
        31,
        if leap { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    day <= days[month - 1]
}
fn whitespace(c: char) -> bool {
    matches!(c, '\u{0009}'..='\u{000d}' | '\u{0020}' | '\u{00a0}' | '\u{1680}' | '\u{2000}'..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}')
}
fn time(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 5
        && b[2] == b':'
        && [0, 1, 3, 4].iter().all(|i| b[*i].is_ascii_digit())
        && &s[..2] <= "23"
        && &s[3..] <= "59"
}
fn email(s: &str) -> bool {
    if utf16_len(s) > 254 || s.chars().any(whitespace) {
        return false;
    }
    let parts: Vec<_> = s.split('@').collect();
    if parts.len() != 2 || parts[0].is_empty() {
        return false;
    }
    parts[1]
        .char_indices()
        .any(|(i, c)| c == '.' && i > 0 && i + 1 < parts[1].len())
}
fn phone(s: &str) -> bool {
    utf16_len(s) <= 40
        && s.chars()
            .all(|c| c.is_ascii_digit() || whitespace(c) || matches!(c, '+' | '-' | '(' | ')'))
        && s.chars().filter(char::is_ascii_digit).count() >= 6
}
fn blank(v: &Value, lex: &Lexicon<'_>) -> bool {
    match v {
        Value::Null => true,
        Value::String(s) => lex.trim(s).is_empty(),
        Value::Array(a) => a.is_empty(),
        Value::Object(o) => o.is_empty(),
        _ => false,
    }
}
fn matrix_problem(item: &Value, value: &Value) -> Option<&'static str> {
    let Some(values) = value.as_object() else {
        return Some("badOption");
    };
    let rows = rows(item);
    let cols = option_ids(item);
    for (row, v) in values {
        if !rows.contains(row) {
            return Some("badOption");
        }
        let valid = if item["multiple"] == true {
            v.as_array().is_some_and(|a| {
                !a.is_empty()
                    && a.iter()
                        .all(|v| v.as_str().is_some_and(|c| cols.iter().any(|id| id == c)))
            })
        } else {
            v.as_str().is_some_and(|c| cols.iter().any(|id| id == c))
        };
        if !valid {
            return Some("badOption");
        }
    }
    (truthy(&item["required"]) && rows.iter().any(|r| !values.contains_key(r)))
        .then_some("required")
}
fn problem(item: &Value, v: &Value, lex: &Lexicon<'_>) -> Option<&'static str> {
    match kind(item) {
        "text" | "paragraph" => {
            let Some(s) = v.as_str() else {
                return truthy(&item["required"]).then_some("required");
            };
            let cap = item["maxLength"]
                .as_f64()
                .filter(|n| n.fract() == 0.0 && *n > 0.0)
                .map(|n| n.min(MAX_TEXT as f64) as usize)
                .unwrap_or(MAX_TEXT);
            (utf16_len(s) > cap).then_some("tooLong")
        }
        "number" => {
            let Some(n) = lex.number(v) else {
                return Some("notNumber");
            };
            if item["min"].as_f64().is_some_and(|min| n < min) {
                Some("tooSmall")
            } else if item["max"].as_f64().is_some_and(|max| n > max) {
                Some("tooLarge")
            } else {
                None
            }
        }
        "scale" | "rating" => {
            let Some(n) = lex.number(v).filter(|n| n.fract() == 0.0) else {
                return Some("notNumber");
            };
            let (min, max) = if kind(item) == "scale" {
                scale(item)
            } else {
                (1.0, rating(item))
            };
            if n < min {
                Some("tooSmall")
            } else if n > max {
                Some("tooLarge")
            } else {
                None
            }
        }
        "date" => (!v.as_str().is_some_and(|s| real_date(lex.trim(s)))).then_some("badDate"),
        "time" => (!v.as_str().is_some_and(|s| time(lex.trim(s)))).then_some("badTime"),
        "email" => (!v.as_str().is_some_and(|s| email(lex.trim(s)))).then_some("badEmail"),
        "phone" => (!v.as_str().is_some_and(|s| phone(lex.trim(s)))).then_some("badPhone"),
        "yesno" => (!matches!(v.as_str(), Some("yes" | "no"))).then_some("badOption"),
        "consent" => (v != "yes").then_some("badOption"),
        "ranking" => (!permutation(item, v)).then_some("badOption"),
        "matrix" => matrix_problem(item, v),
        "choice" | "dropdown" => (!v
            .as_str()
            .is_some_and(|s| choice_ids(item).iter().any(|id| id == s)))
        .then_some("badOption"),
        "multi" => {
            let ids = choice_ids(item);
            (!v.as_array().is_some_and(|a| {
                a.iter()
                    .all(|v| v.as_str().is_some_and(|s| ids.iter().any(|id| id == s)))
            }))
            .then_some("badOption")
        }
        _ => None,
    }
}
fn validate(doc: &Value, answers: &Value, lex: &Lexicon<'_>) -> Value {
    let walked = walk(doc, answers, lex);
    let mut problems = Vec::new();
    for page in array(&doc["pages"]) {
        for item in array(&page["items"]) {
            let id = text(&item["id"]);
            if kind(item) == "note"
                || !TYPES.contains(&kind(item))
                || !walked.ids.iter().any(|s| s == id)
            {
                continue;
            }
            let v = &answers[id];
            let mut code = if blank(v, lex) {
                truthy(&item["required"]).then_some("required")
            } else {
                problem(item, v, lex)
            };
            if code.is_none()
                && !blank(v, lex)
                && has_other(item)
                && (v == OTHER || v.as_array().is_some_and(|a| a.iter().any(|v| v == OTHER)))
            {
                let other = &answers[format!("{id}~other")];
                code = match other.as_str() {
                    Some(s) if !lex.trim(s).is_empty() => {
                        (utf16_len(s) > MAX_TEXT).then_some("tooLong")
                    }
                    _ => Some("otherEmpty"),
                };
            }
            if let Some(code) = code {
                problems.push(json!({"item":id,"code":code}))
            }
        }
    }
    Value::Array(problems)
}
fn lint(doc: &Value, lex: &Lexicon<'_>) -> Value {
    let mut at = BTreeMap::new();
    let mut n = 0;
    for page in array(&doc["pages"]) {
        for item in array(&page["items"]) {
            if kind(item) != "note" {
                at.insert(text(&item["id"]), n);
            }
            n += 1;
        }
    }
    let mut out = Vec::new();
    let mut said = BTreeSet::new();
    let mut say = |code: &str, item: Option<&str>| {
        let key = format!("{code}\n{}", item.unwrap_or(""));
        if said.insert(key) {
            out.push(match item {
                Some(id) => json!({"item":id,"code":code}),
                None => json!({"code":code}),
            });
        }
    };
    if at.is_empty() {
        say("noQuestions", None)
    }
    let conds =
        |show_if: &Value, owner: &str, pos: usize, say: &mut dyn FnMut(&str, Option<&str>)| {
            for c in array(&show_if["all"]).iter().chain(array(&show_if["any"])) {
                let target = c["q"].as_str().and_then(|q| at.get(q));
                match target {
                    None => say("condMissing", Some(owner)),
                    Some(where_) if *where_ >= pos => say("condLater", Some(owner)),
                    _ => {}
                }
            }
        };
    let mut pos = 0;
    for page in array(&doc["pages"]) {
        conds(&page["showIf"], text(&page["id"]), pos, &mut say);
        for item in array(&page["items"]) {
            let id = text(&item["id"]);
            if kind(item) != "note" {
                if item["label"]
                    .as_str()
                    .is_none_or(|s| lex.trim(s).is_empty())
                {
                    say("noLabel", Some(id))
                }
                if matches!(
                    kind(item),
                    "choice" | "multi" | "dropdown" | "ranking" | "matrix"
                ) && array(&item["options"]).len() < 2
                {
                    say("fewOptions", Some(id))
                }
                if kind(item) == "matrix" && rows(item).is_empty() {
                    say("noRows", Some(id))
                }
            }
            conds(&item["showIf"], id, pos, &mut say);
            pos += 1;
        }
    }
    Value::Array(out)
}

/// Unknown operations belong to the generic core. Recognized requests always
/// answer with data, including a refusal the host can route to compatibility.
pub fn dispatch(request: &Value) -> Option<Value> {
    let op = request["op"].as_str()?;
    if !matches!(
        op,
        "form.scaleRange"
            | "form.ratingMax"
            | "form.cleanAnswer"
            | "form.visibleIds"
            | "form.cleanAnswers"
            | "form.otherText"
            | "form.validate"
            | "form.score"
            | "form.lint"
    ) {
        return None;
    }
    let lex = Lexicon(&request["lexicon"]);
    let item = &request["item"];
    let doc = &request["doc"];
    let answers = &request["answers"];
    if !request["lexicon"].is_object()
        || (matches!(
            op,
            "form.visibleIds" | "form.cleanAnswers" | "form.validate" | "form.score" | "form.lint"
        ) && !doc["pages"].is_array())
    {
        return Some(
            json!({"ok":false,"error":{"code":"form_input","message":"form logic needs a projected document and lexical data"}}),
        );
    }
    if op == "form.validate"
        && array(&doc["pages"])
            .iter()
            .any(|p| array(&p["items"]).iter().any(|i| kind(i) == "url"))
    {
        return Some(
            json!({"ok":false,"error":{"code":"form_url_compatibility","message":"WHATWG URL validation belongs to the browser"}}),
        );
    }
    let result = match op {
        "form.scaleRange" => {
            let (min, max) = scale(item);
            json!({"min":min,"max":max})
        }
        "form.ratingMax" => json!(rating(item)),
        "form.cleanAnswer" => clean(item, &request["value"], &lex).unwrap_or(Value::Null),
        "form.visibleIds" => json!(walk(doc, answers, &lex).ids),
        "form.cleanAnswers" => {
            let walked = walk(doc, answers, &lex);
            let mut out = Map::new();
            for hit in walked.known {
                out.insert(hit.id.clone(), hit.value);
                if let Some(text) = walked.others.get(&hit.id) {
                    out.insert(format!("{}~other", hit.id), json!(text));
                }
            }
            Value::Object(out)
        }
        "form.otherText" => {
            let id = text(&item["id"]);
            let a = clean(item, &answers[id], &lex);
            if has_other(item)
                && a.is_some_and(|a| {
                    a == OTHER || a.as_array().is_some_and(|a| a.iter().any(|a| a == OTHER))
                })
            {
                answers[format!("{id}~other")]
                    .as_str()
                    .filter(|s| !lex.trim(s).is_empty())
                    .map(|s| json!(s))
                    .unwrap_or(Value::Null)
            } else {
                Value::Null
            }
        }
        "form.validate" => validate(doc, answers, &lex),
        "form.score" => score(doc, answers, &lex),
        "form.lint" => lint(doc, &lex),
        _ => unreachable!(),
    };
    // JSON cannot carry a nonfinite score, whereas the original in-memory API
    // can. Leave extreme finite point totals to that compatibility path.
    if op == "form.score"
        && result.is_object()
        && (!result["got"].is_number() || !result["max"].is_number())
    {
        return Some(
            json!({"ok":false,"error":{"code":"form_score_overflow","message":"score exceeds finite JSON numbers"}}),
        );
    }
    Some(json!({"ok":true,"result":result}))
}
