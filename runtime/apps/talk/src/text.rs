// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Text-only decisions. Strings are UTF-16 so slicing, word boundaries and
//! previews retain the original editor's code-unit semantics.
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
#[path = "message_md.rs"]
mod md;

type Result<T> = std::result::Result<T, &'static str>;
const MAX_UNITS: usize = 131072;
const MAX_ROWS: usize = 10000;
const MAX_WORK: usize = 4 * 1024 * 1024;
pub(super) fn text(v: &Value) -> Result<Vec<u16>> {
    let s = if let Some(s) = v.as_str() {
        if s.len() > MAX_UNITS * 3 {
            return Err("text budget");
        }
        s.encode_utf16().collect::<Vec<_>>()
    } else if v["$talkText"] == "utf16" {
        let a = v["units"].as_array().ok_or("invalid UTF-16")?;
        if a.len() > MAX_UNITS {
            return Err("text budget");
        }
        a.iter()
            .map(|v| {
                v.as_u64()
                    .and_then(|n| u16::try_from(n).ok())
                    .ok_or("invalid UTF-16 unit")
            })
            .collect::<Result<Vec<_>>>()?
    } else {
        return Err("text must be a string");
    };
    if s.len() > MAX_UNITS {
        return Err("text budget");
    }
    Ok(s)
}
pub(super) fn wire(s: &[u16]) -> Value {
    match String::from_utf16(s) {
        Ok(s) => json!(s),
        Err(_) => json!({"$talkText":"utf16","units":s}),
    }
}
pub(super) fn space(c: u16) -> bool {
    matches!(c,9..=13|32|160|5760|8192..=8202|8232|8233|8239|8287|12288|65279)
}
pub(super) fn trim(s: &[u16]) -> &[u16] {
    let start = s.iter().position(|c| !space(*c)).unwrap_or(s.len());
    let end = s
        .iter()
        .rposition(|c| !space(*c))
        .map(|i| i + 1)
        .unwrap_or(start);
    &s[start..end]
}
fn number(v: &Value) -> Result<f64> {
    if let Some(n) = v.as_f64() {
        return Ok(n);
    }
    match v["$talkNumber"].as_str() {
        Some("NaN") => Ok(f64::NAN),
        Some("Infinity") => Ok(f64::INFINITY),
        Some("-Infinity") => Ok(f64::NEG_INFINITY),
        Some("-0") => Ok(-0.0),
        _ => Err("number required"),
    }
}
pub(super) fn slice_end(n: f64, len: usize) -> usize {
    let n = if n.is_nan() { 0.0 } else { n.trunc() };
    if n < 0.0 {
        (len as f64 + n).max(0.0) as usize
    } else {
        n.min(len as f64) as usize
    }
}
struct Host<'a> {
    results: &'a Value,
    requests: Vec<Value>,
    seen: BTreeSet<String>,
    words: BTreeSet<u16>,
    work: usize,
    request_bytes: usize,
    nodes: usize,
}
impl<'a> Host<'a> {
    fn new(req: &'a Value) -> Result<Self> {
        let mut words = BTreeSet::new();
        if let Some(w) = req.get("words") {
            let units = w.as_array().ok_or("word units must be an array")?;
            if units.len() > 65536 {
                return Err("word table budget");
            }
            for c in units {
                words.insert(
                    u16::try_from(c.as_u64().ok_or("invalid word unit")?)
                        .map_err(|_| "invalid word unit")?,
                );
            }
        }
        Ok(Self {
            results: &req["host"],
            requests: vec![],
            seen: BTreeSet::new(),
            words,
            work: MAX_WORK,
            request_bytes: 0,
            nodes: 0,
        })
    }
    fn charge(&mut self, n: usize) -> Result<()> {
        self.work = self.work.checked_sub(n).ok_or("text work budget")?;
        Ok(())
    }
    fn node(&mut self) -> Result<()> {
        self.nodes += 1;
        if self.nodes > 20000 {
            return Err("text tree budget");
        }
        self.charge(1)
    }
    fn word(&self, c: u16) -> bool {
        (c < 128 && ((c as u8).is_ascii_alphanumeric() || c == 95)) || self.words.contains(&c)
    }
    fn lower(&mut self, s: &[u16]) -> Result<Vec<u16>> {
        self.charge(s.len())?;
        if s.iter().all(|c| *c < 128) {
            return Ok(s
                .iter()
                .map(|c| (*c as u8).to_ascii_lowercase() as u16)
                .collect());
        }
        let query = json!({"kind":"lower","text":wire(s)});
        let id = query.to_string();
        if let Some(v) = self.results.get(&id) {
            return text(v);
        }
        if self.seen.insert(id.clone()) {
            self.request_bytes = self
                .request_bytes
                .checked_add(id.len())
                .ok_or("projection budget")?;
            if self.request_bytes > 2 * 1024 * 1024 || self.requests.len() >= 4096 {
                return Err("projection budget");
            }
            self.requests
                .push(json!({"id":id,"kind":"lower","text":query["text"]}));
        }
        Ok(s.to_vec())
    }
}
fn find(hay: &[u16], needle: &[u16], host: &mut Host) -> Result<Option<usize>> {
    if needle.is_empty() {
        return Ok(Some(0));
    }
    if needle.len() > hay.len() {
        host.charge(hay.len())?;
        return Ok(None);
    }
    // Prefix links bound repeated near-matches in search and mention names.
    host.charge(hay.len().saturating_add(needle.len()))?;
    let mut p = vec![0; needle.len()];
    let mut k = 0;
    for i in 1..needle.len() {
        while k > 0 && needle[k] != needle[i] {
            k = p[k - 1];
        }
        if needle[k] == needle[i] {
            k += 1;
        }
        p[i] = k;
    }
    k = 0;
    for (i, c) in hay.iter().enumerate() {
        while k > 0 && needle[k] != *c {
            k = p[k - 1];
        }
        if needle[k] == *c {
            k += 1;
        }
        if k == needle.len() {
            return Ok(Some(i + 1 - k));
        }
    }
    Ok(None)
}
fn split_mentions(source: &[u16], names: &[Vec<u16>], host: &mut Host) -> Result<Vec<Value>> {
    let mut seen = BTreeSet::new();
    let mut names = names
        .iter()
        .filter(|s| !s.is_empty() && seen.insert((*s).clone()))
        .collect::<Vec<_>>();
    names.sort_by_key(|n| std::cmp::Reverse(n.len()));
    if names.is_empty() {
        return Ok(if source.is_empty() {
            vec![]
        } else {
            vec![json!({"v":wire(source)})]
        });
    }
    let (mut from, mut at) = (0, 0);
    let mut out = Vec::new();
    while at < source.len() {
        host.charge(1)?;
        if source[at] != 64 {
            at += 1;
            continue;
        }
        let mut matched = None;
        if at == 0 || !host.word(source[at - 1]) {
            for n in &names {
                host.charge(n.len())?;
                let end = at + 1 + n.len();
                if end <= source.len()
                    && source[at + 1..end] == n[..]
                    && !source.get(end).is_some_and(|c| host.word(*c))
                {
                    matched = Some(*n);
                    break;
                }
            }
        }
        if let Some(name) = matched {
            if at > from {
                out.push(json!({"v":wire(&source[from..at])}));
            }
            out.push(json!({"v":wire(&source[at..at+1+name.len()]),"name":wire(name)}));
            from = at + 1 + name.len();
            at = from;
        } else {
            at += 1;
        }
    }
    if from < source.len() {
        out.push(json!({"v":wire(&source[from..])}));
    }
    Ok(out)
}
fn strings(v: &Value) -> Result<Vec<Vec<u16>>> {
    let a = v.as_array().ok_or("strings must be an array")?;
    if a.len() > MAX_ROWS {
        return Err("row budget");
    }
    let mut units = 0usize;
    let mut out = Vec::with_capacity(a.len());
    for value in a {
        let s = text(value)?;
        units = units.checked_add(s.len()).ok_or("string-list budget")?;
        if units > 512 * 1024 {
            return Err("string-list budget");
        }
        out.push(s);
    }
    Ok(out)
}
fn records(v: &Value) -> Result<&Vec<Value>> {
    let a = v.as_array().ok_or("rows must be an array")?;
    if a.len() > MAX_ROWS {
        return Err("row budget");
    }
    Ok(a)
}
fn people(req: &Value, host: &mut Host) -> Result<Value> {
    let mut positions = BTreeMap::new();
    let mut out: Vec<(Vec<u16>, Vec<Vec<u16>>)> = Vec::new();
    for row in records(&req["messages"])? {
        let by = text(&row["by"])?;
        let name = text(&row["name"])?;
        host.charge(by.len() + name.len() + 1)?;
        if by.is_empty() || name.is_empty() {
            continue;
        }
        let i = if let Some(i) = positions.get(&by) {
            *i
        } else {
            let i = out.len();
            positions.insert(by.clone(), i);
            out.push((by, vec![]));
            i
        };
        let names = &mut out[i].1;
        if names.last() != Some(&name) {
            host.charge(names.len().saturating_mul(name.len().min(64) + 1))?;
            if let Some(i) = names.iter().position(|n| *n == name) {
                names.remove(i);
            }
            names.push(name);
        }
    }
    Ok(json!(out
        .into_iter()
        .map(|(by, names)| json!([wire(&by), names.iter().map(|n| wire(n)).collect::<Vec<_>>()]))
        .collect::<Vec<_>>()))
}
fn search(req: &Value, host: &mut Host) -> Result<Value> {
    let query = host.lower(&text(&req["query"])?)?;
    let words = query
        .split(|c| space(*c))
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>();
    if words.is_empty() {
        return Ok(json!([]));
    }
    let rows = records(&req["messages"])?;
    let mut hits = Vec::new();
    for (row_index, row) in rows.iter().enumerate() {
        let mut hay = text(&row["text"])?;
        hay.push(10);
        hay.extend(text(&row["name"])?);
        for file in strings(&row["files"])? {
            hay.push(10);
            hay.extend(file);
        }
        if hay.len() > MAX_UNITS {
            return Err("search text budget");
        }
        let hay = host.lower(&hay)?;
        let mut matches = true;
        for word in &words {
            if find(&hay, word, host)?.is_none() {
                matches = false;
                break;
            }
        }
        if matches {
            let at = number(&row["at"])?;
            if !at.is_finite() {
                return Err("nonfinite search ordering");
            }
            hits.push((row_index, at));
        }
    }
    hits.sort_by(|a, b| b.1.partial_cmp(&a.1).expect("finite timestamps"));
    let end = slice_end(number(&req["limit"])?, hits.len());
    Ok(json!(hits[..end]
        .iter()
        .map(|(i, _)| *i)
        .collect::<Vec<_>>()))
}
fn run(req: &Value, host: &mut Host) -> Result<Value> {
    match req["op"].as_str().ok_or("operation required")? {
        "talk.text.safeHref" => {
            let source = text(&req["source"])?;
            Ok(md::safe_href(&source).map(wire).unwrap_or(Value::Null))
        }
        "talk.text.inline" => {
            let depth = number(&req["depth"])?;
            if depth < 0.0 {
                return Err("negative parser depth");
            }
            md::inline(&text(&req["source"])?, depth, host)
        }
        "talk.text.parse" => md::parse(&text(&req["source"])?, host),
        "talk.text.plain" => md::plain(&text(&req["source"])?, number(&req["max"])?, host),
        "talk.text.splitMentions" => Ok(json!(split_mentions(
            &text(&req["source"])?,
            &strings(&req["names"])?,
            host
        )?)),
        "talk.text.mentionIds" => {
            let source = text(&req["source"])?;
            let mut out = Vec::<Vec<u16>>::new();
            let mut seen = BTreeSet::new();
            for p in records(&req["picks"])? {
                let by = text(&p["by"])?;
                let name = text(&p["name"])?;
                host.charge(by.len() + name.len() + 1)?;
                if by.is_empty() || name.is_empty() || seen.contains(&by) {
                    continue;
                }
                if split_mentions(&source, &[name], host)?
                    .iter()
                    .any(|r| r.get("name").is_some())
                {
                    seen.insert(by.clone());
                    out.push(by);
                }
            }
            Ok(json!(out
                .iter()
                .take(50)
                .map(|s| wire(s))
                .collect::<Vec<_>>()))
        }
        "talk.text.people" => people(req, host),
        "talk.text.search" => search(req, host),
        _ => Err("unknown text operation"),
    }
}
pub(super) fn dispatch(req: &Value) -> Option<Value> {
    let op = req["op"].as_str()?;
    if !op.starts_with("talk.text.") {
        return None;
    }
    let mut host = match Host::new(req) {
        Ok(h) => h,
        Err(e) => return Some(json!({"ok":false,"error":{"code":"talk_text_compat","reason":e}})),
    };
    let result = run(req, &mut host);
    Some(match result {
        Err(e) => json!({"ok":false,"error":{"code":"talk_text_compat","reason":e}}),
        Ok(_) if !host.requests.is_empty() => json!({"ok":true,"requests":host.requests}),
        Ok(value) => json!({"ok":true,"value":value}),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn typed_utf16_survives_preview_cut() {
        let r = dispatch(&json!({"op":"talk.text.plain","source":"😀x","max":2})).unwrap();
        assert_eq!(
            r["value"],
            json!({"$talkText":"utf16","units":[0xd83d,8230]})
        );
    }
    #[test]
    fn longest_mentions_and_boundaries() {
        let r=dispatch(&json!({"op":"talk.text.splitMentions","source":"@Ann Lee, x@Ann @Ann_ @Ann!","names":["Ann","Ann Lee"]})).unwrap();
        assert_eq!(
            r["value"],
            json!([{"v":"@Ann Lee","name":"Ann Lee"},{"v":", x@Ann @Ann_ "},{"v":"@Ann","name":"Ann"},{"v":"!"}])
        );
    }
    #[test]
    fn local_search_is_stable_and_slices_like_js() {
        let r=dispatch(&json!({"op":"talk.text.search","query":"hi","limit":-1,"messages":[{"text":"hi","name":"A","files":[],"at":1},{"text":"hi","name":"B","files":[],"at":3},{"text":"hi","name":"C","files":[],"at":3}]})).unwrap();
        assert_eq!(r["value"], json!([1, 2]));
    }
    #[test]
    fn bounds_refuse_before_recursive_parsing() {
        let r = dispatch(&json!({"op":"talk.text.inline","source":"**x**","depth":-1})).unwrap();
        assert_eq!(r["error"]["code"], "talk_text_compat");
    }
    #[test]
    fn aggregate_projection_budget_precedes_unbounded_name_lists() {
        let large = "x".repeat(100000);
        let r=dispatch(&json!({"op":"talk.text.splitMentions","source":"x","names":[large,large,large,large,large,large]})).unwrap();
        assert_eq!(r["error"]["code"], "talk_text_compat");
        let messages = (0..1000)
            .map(|i| json!({"by":"same","name":format!("{}{}","n".repeat(64),i)}))
            .collect::<Vec<_>>();
        let r = dispatch(&json!({"op":"talk.text.people","messages":messages})).unwrap();
        assert_eq!(r["error"]["code"], "talk_text_compat");
        assert_eq!(
            dispatch(&json!({"op":"talk.text.plain","source":"still safe","max":140})).unwrap()
                ["value"],
            "still safe"
        );
    }
}
