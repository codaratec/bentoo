// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Mail's complete query grammar, scope and matcher. Only Unicode lowercase,
//! Intl wall clocks and lazy body lookup cross a request-local primitive tape.
use serde_json::{json, Value};
use std::collections::BTreeMap;
type Text = Vec<u16>;
#[derive(Debug)]
enum Fault {
    Need(Value),
    Invalid,
}
type Result<T> = std::result::Result<T, Fault>;
fn text(v: &Value) -> Result<Text> {
    if let Some(s) = v.as_str() {
        return Ok(s.encode_utf16().collect());
    }
    v.get("utf16")
        .and_then(Value::as_array)
        .ok_or(Fault::Invalid)?
        .iter()
        .map(|n| {
            n.as_u64()
                .and_then(|n| u16::try_from(n).ok())
                .ok_or(Fault::Invalid)
        })
        .collect()
}
fn wire(s: &[u16]) -> Value {
    String::from_utf16(s).map_or_else(|_| json!({"utf16":s}), |s| json!(s))
}
fn ascii(s: &[u16]) -> Option<String> {
    s.iter()
        .map(|c| u8::try_from(*c).ok().filter(|c| *c < 128).map(char::from))
        .collect()
}
fn ws(c: u16) -> bool {
    matches!(c,0x9..=0xd|0x20|0xa0|0x1680|0x2000..=0x200a|0x2028|0x2029|0x202f|0x205f|0x3000|0xfeff)
}
fn trim(s: &[u16]) -> &[u16] {
    let a = s.iter().position(|c| !ws(*c)).unwrap_or(s.len());
    let b = s.iter().rposition(|c| !ws(*c)).map_or(a, |i| i + 1);
    &s[a..b]
}
fn contains(s: &[u16], v: &[u16]) -> bool {
    find(s, v, 0).is_some()
}
fn find(s: &[u16], needle: &[u16], from: usize) -> Option<usize> {
    if from > s.len() {
        return None;
    }
    if needle.is_empty() {
        return Some(from);
    }
    if needle.len() > s.len() - from {
        return None;
    }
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
    for (i, c) in s.iter().enumerate().skip(from) {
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
struct Host<'a> {
    values: &'a Value,
    at: usize,
    lower_cache: BTreeMap<Text, Text>,
    lower_units: usize,
}
impl Host<'_> {
    fn get(&mut self, kind: &str, args: Value) -> Result<Value> {
        let at = self.at;
        self.at += 1;
        self.values
            .get(at)
            .cloned()
            .ok_or_else(|| Fault::Need(json!({"index":at,"kind":kind,"args":args})))
    }
    fn lower(&mut self, s: &[u16]) -> Result<Text> {
        self.lower_units = self.lower_units.saturating_add(s.len());
        if self.lower_units > 4_000_000 {
            return Err(Fault::Invalid);
        }
        if let Some(value) = self.lower_cache.get(s) {
            return Ok(value.clone());
        }
        if s.iter().all(|c| *c < 128) {
            return Ok(s
                .iter()
                .map(|c| (*c as u8).to_ascii_lowercase() as u16)
                .collect());
        }
        let result = text(&self.get("lower", json!({"text":wire(s)}))?)?;
        self.lower_cache.insert(s.to_vec(), result.clone());
        Ok(result)
    }
}
const OPS: [&str; 9] = [
    "from", "to", "subject", "has", "is", "in", "label", "before", "after",
];
fn parse_day(s: &[u16]) -> Option<[i64; 3]> {
    let s = ascii(s)?;
    let a = s.split('-').collect::<Vec<_>>();
    if a.len() != 3
        || a[0].len() != 4
        || !(1..=2).contains(&a[1].len())
        || !(1..=2).contains(&a[2].len())
        || !a.iter().all(|s| s.bytes().all(|c| c.is_ascii_digit()))
    {
        return None;
    }
    let y = a[0].parse().ok()?;
    let mo = a[1].parse().ok()?;
    let d = a[2].parse().ok()?;
    ((1..=12).contains(&mo) && (1..=31).contains(&d)).then_some([y, mo, d])
}
fn parse(s: &[u16], host: &mut Host) -> Result<Value> {
    let mut terms = vec![];
    let mut i = 0;
    let space = |c: u16| c <= 32 || c == 0xa0 || c == 0x3000;
    while i < s.len() && terms.len() < 40 {
        while i < s.len() && space(s[i]) {
            i += 1
        }
        if i == s.len() {
            break;
        }
        let neg = s[i] == 45 && i + 1 < s.len() && !space(s[i + 1]);
        if neg {
            i += 1
        }
        let start = i;
        let mut j = i;
        while j < s.len() && j - i < 10 && (65..=90).contains(&s[j])
            || j < s.len() && j - i < 10 && (97..=122).contains(&s[j])
        {
            j += 1
        }
        let mut op = "text".to_string();
        if j > i && s.get(j) == Some(&58) && j + 1 < s.len() && !space(s[j + 1]) {
            let word = ascii(&s[i..j]).unwrap().to_ascii_lowercase();
            if OPS.contains(&word.as_str()) {
                op = word;
                i = j + 1
            }
        }
        let raw;
        if s[i] == 34 {
            let end = s[i + 1..]
                .iter()
                .position(|c| *c == 34)
                .map_or(s.len(), |n| i + 1 + n);
            raw = &s[i + 1..end];
            i = if end == s.len() { end } else { end + 1 }
        } else {
            let mut end = i;
            while end < s.len() && !space(s[end]) {
                end += 1
            }
            raw = &s[i..end];
            i = end
        }
        let value = host.lower(trim(raw))?;
        if value.is_empty() {
            continue;
        }
        let plain = ascii(&value);
        let day = if op == "before" || op == "after" {
            parse_day(&value)
        } else {
            None
        };
        let invalid = op == "has"
            && !plain.as_deref().is_some_and(|v| {
                [
                    "attachment",
                    "attachments",
                    "invite",
                    "invitation",
                    "calendar",
                ]
                .contains(&v)
            })
            || op == "is"
                && !plain.as_deref().is_some_and(|v| {
                    ["unread", "read", "starred", "unstarred", "draft"].contains(&v)
                })
            || (op == "before" || op == "after") && day.is_none();
        if invalid {
            terms.push(
                json!({"op":"text","value":wire(&host.lower(trim(&s[start..i]))?),"neg":neg}),
            );
        } else {
            let mut t = json!({"op":op,"value":wire(&value),"neg":neg});
            if let Some(day) = day {
                t["day"] = json!(day)
            }
            terms.push(t)
        }
    }
    Ok(json!({"terms":terms}))
}
fn scoped(q: &Value) -> bool {
    q["terms"]
        .as_array()
        .is_some_and(|a| a.iter().any(|t| t["op"] == "in" && !truthy(&t["neg"])))
}
fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|n| n != 0.),
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}
fn number(v: &Value) -> Result<f64> {
    v.as_f64().filter(|n| n.is_finite()).ok_or(Fault::Invalid)
}
fn utc(a: [f64; 6]) -> Option<f64> {
    if a.iter().any(|n| !n.is_finite()) {
        return None;
    }
    let mut y = a[0];
    let yi = y.trunc();
    if (0. ..=99.).contains(&yi) {
        y = yi + 1900.
    }
    let m = a[1];
    if y.abs() > 1e6 || m.abs() > 1e7 {
        return None;
    }
    let mm = m.trunc() as i64;
    let year = y.trunc() as i64 + mm.div_euclid(12);
    let month = mm.rem_euclid(12) as usize;
    let delta = 399999;
    let count = |y: i64| 365 * y + y / 4 - y / 100 + y / 400;
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let day = (count(year + delta) - count(1970 + delta)
        + [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334][month]
        + if month >= 2 && leap { 1 } else { 0 }) as f64
        - 1.
        + a[2].trunc();
    let time = a[3].trunc() * 3600000. + a[4].trunc() * 60000. + a[5].trunc() * 1000.;
    let ms = day * 86400000. + time;
    (ms.is_finite() && ms.abs() <= 8.64e15).then_some(ms.trunc())
}
fn day_start(day: &Value, tz: &Value, host: &mut Host) -> Result<f64> {
    let y = number(&day[0])?;
    let m = number(&day[1])?;
    let d = number(&day[2])?;
    let want = utc([y, m - 1., d, 0., 0., 0.]).ok_or(Fault::Invalid)?;
    let mut t = want;
    for _ in 0..2 {
        let w = host.get("wall", json!({"at":t,"tz":tz}))?;
        let actual = utc([
            number(&w["y"])?,
            number(&w["mo"])? - 1.,
            number(&w["d"])?,
            number(&w["h"])?,
            number(&w["mi"])?,
            number(&w["s"])?,
        ])
        .ok_or(Fault::Invalid)?;
        t = want - (actual - t)
    }
    Ok(t)
}
#[derive(Default)]
struct Effects {
    hays: Vec<Value>,
    days: BTreeMap<String, f64>,
}
fn joined(parts: &[Text], sep: u16) -> Text {
    let mut out = vec![];
    for (i, s) in parts.iter().enumerate() {
        if i > 0 {
            out.push(sep)
        }
        out.extend(s)
    }
    out
}
fn hit(
    t: &Value,
    position: (usize, usize),
    m: &Value,
    req: &Value,
    host: &mut Host,
    effect: &mut Effects,
    hay: &mut Option<Text>,
) -> Result<bool> {
    let (term, entry) = position;
    let v = text(&t["value"])?;
    let s = &m["sum"];
    Ok(match t["op"].as_str().ok_or(Fault::Invalid)? {
        "text" => {
            if hay.is_none() {
                let to = s["to"]
                    .as_array()
                    .ok_or(Fault::Invalid)?
                    .iter()
                    .map(text)
                    .collect::<Result<Vec<_>>>()?;
                let h = host.lower(&joined(
                    &[
                        text(&s["subject"])?,
                        text(&s["fromName"])?,
                        text(&s["from"])?,
                        joined(&to, 32),
                        text(&s["snippet"])?,
                    ],
                    10,
                ))?;
                effect.hays.push(json!([entry, wire(&h)]));
                *hay = Some(h)
            }
            if contains(hay.as_ref().unwrap(), &v) {
                true
            } else if req["body"] == true {
                let answer = host.get("body", json!({"id":m["id"],"entry":entry,"term":term}))?;
                !answer.is_null() && contains(&text(&answer)?, &v)
            } else {
                false
            }
        }
        "from" => contains(
            &host.lower(&joined(&[text(&s["fromName"])?, text(&s["from"])?], 10))?,
            &v,
        ),
        "to" => contains(
            &host.lower(&joined(
                &s["to"]
                    .as_array()
                    .ok_or(Fault::Invalid)?
                    .iter()
                    .map(text)
                    .collect::<Result<Vec<_>>>()?,
                10,
            ))?,
            &v,
        ),
        "subject" => contains(&host.lower(&text(&s["subject"])?)?, &v),
        "has" => {
            if v.starts_with(&"attachment".encode_utf16().collect::<Vec<_>>()) {
                number(&s["att"])? > 0.
            } else {
                s["cal"].as_bool().ok_or(Fault::Invalid)?
            }
        }
        "is" => {
            let f = &m["flags"];
            let seen = f["seen"] == true;
            let draft = f["draft"] == true;
            let star = f["star"] == true;
            match ascii(&v).as_deref() {
                Some("unread") => !seen && !draft,
                Some("read") => seen,
                Some("starred") => star,
                Some("unstarred") => !star,
                _ => draft,
            }
        }
        "in" => {
            let folder = &m["folder"];
            v == "anywhere".encode_utf16().collect::<Vec<_>>()
                || v == "all".encode_utf16().collect::<Vec<_>>()
                || folder["role"]
                    .as_str()
                    .is_some_and(|s| s.encode_utf16().eq(v.iter().copied()))
                || host.lower(&text(&folder["name"])?)? == v
        }
        "label" => {
            let mut found = false;
            for l in req["labels"].as_array().ok_or(Fault::Invalid)? {
                if host.lower(&text(&l["name"])?)? == v
                    && m["labels"]
                        .as_array()
                        .ok_or(Fault::Invalid)?
                        .contains(&l["id"])
                {
                    found = true;
                    break;
                }
            }
            found
        }
        "before" | "after" => {
            let date = number(&s["date"])?;
            if t["op"] == "before" && date <= 0. {
                false
            } else {
                let key = term.to_string();
                let at = if let Some(at) = effect.days.get(&key) {
                    *at
                } else if let Some(at) = req["days"].get(&key).and_then(Value::as_f64) {
                    at
                } else {
                    let at = day_start(&t["day"], &req["tz"], host)?;
                    effect.days.insert(key, at);
                    at
                };
                if t["op"] == "before" {
                    date < at
                } else {
                    date >= at
                }
            }
        }
        _ => return Err(Fault::Invalid),
    })
}
fn matching(req: &Value, host: &mut Host, effect: &mut Effects) -> Result<Value> {
    let q = &req["query"];
    let terms = q["terms"].as_array().ok_or(Fault::Invalid)?;
    if terms.len() > 40 {
        return Err(Fault::Invalid);
    }
    let groups = req["groups"].as_array().ok_or(Fault::Invalid)?;
    if groups.len() > 32
        || groups
            .iter()
            .map(|g| g.as_array().map_or(257, Vec::len))
            .sum::<usize>()
            > 256
        || req["labels"].as_array().is_some_and(|a| a.len() > 2048)
    {
        return Err(Fault::Invalid);
    }
    let mut results = vec![];
    let mut index = 0;
    for group in groups {
        let mut matched = false;
        for m in group.as_array().ok_or(Fault::Invalid)? {
            let entry = index;
            index += 1;
            if matched {
                continue;
            }
            let role = m["folder"]["role"].as_str().unwrap_or("");
            if (role == "trash" || role == "spam") && !scoped(q) {
                continue;
            }
            let mut hay = m
                .get("hay")
                .filter(|v| !v.is_null())
                .map(text)
                .transpose()?;
            let mut pass = true;
            for (i, t) in terms.iter().enumerate() {
                if hit(t, (i, entry), m, req, host, effect, &mut hay)?
                    == t["neg"].as_bool().ok_or(Fault::Invalid)?
                {
                    pass = false;
                    break;
                }
            }
            if pass {
                matched = true
            }
        }
        results.push(matched)
    }
    Ok(json!(results))
}
fn replace(s: &[u16], needle: &str, value: u16) -> Text {
    let n = needle.encode_utf16().collect::<Vec<_>>();
    let mut out = vec![];
    let mut at = 0;
    while let Some(i) = find(s, &n, at) {
        out.extend(&s[at..i]);
        out.push(value);
        at = i + n.len()
    }
    out.extend(&s[at..]);
    out
}
fn body(text: &[u16], html: &[u16], host: &mut Host) -> Result<Text> {
    if !trim(text).is_empty() {
        return host.lower(&text[..text.len().min(40000)]);
    }
    let src = &html[..html.len().min(160000)];
    let lower = host.lower(src)?;
    let mut out = vec![];
    let mut i = 0;
    while i < src.len() && out.len() < 40000 {
        let Some(lt) = src[i..].iter().position(|c| *c == 60).map(|n| n + i) else {
            out.extend(&src[i..]);
            break;
        };
        out.extend(&src[i..lt]);
        out.push(32);
        let mut skip = None;
        for (tag, close) in [("<style", "</style"), ("<script", "</script")] {
            let tag = tag.encode_utf16().collect::<Vec<_>>();
            if lower.get(lt..).is_some_and(|v| v.starts_with(&tag)) {
                skip = find(&lower, &close.encode_utf16().collect::<Vec<_>>(), lt);
                break;
            }
        }
        let from = skip.unwrap_or(lt);
        let Some(gt) = src
            .get(from..)
            .and_then(|v| v.iter().position(|c| *c == 62))
            .map(|n| n + from)
        else {
            break;
        };
        i = gt + 1
    }
    for (n, c) in [("&nbsp;", 32), ("&amp;", 38), ("&lt;", 60), ("&gt;", 62)] {
        out = replace(&out, n, c)
    }
    let mut collapsed = vec![];
    let mut prev = false;
    for c in out {
        if ws(c) {
            if !prev {
                collapsed.push(32)
            }
            prev = true
        } else {
            collapsed.push(c);
            prev = false
        }
    }
    collapsed.truncate(40000);
    host.lower(&collapsed)
}
pub fn dispatch(req: &Value) -> Option<Value> {
    let op = req["op"].as_str()?;
    if !op.starts_with("mail.search.") {
        return None;
    }
    if serde_json::to_vec(req).ok()?.len() > 2 * 1024 * 1024 {
        return Some(
            json!({"ok":false,"error":{"code":"search_budget","message":"Search projection exceeds its budget"}}),
        );
    }
    let mut host = Host {
        values: &req["host"],
        at: 0,
        lower_cache: BTreeMap::new(),
        lower_units: 0,
    };
    let mut effect = Effects::default();
    let result = match op {
        "mail.search.parse" => text(&req["source"]).and_then(|s| {
            if s.len() > 131072 {
                Err(Fault::Invalid)
            } else {
                parse(&s, &mut host)
            }
        }),
        "mail.search.scope" => Ok(json!(scoped(&req["query"]))),
        "mail.search.match" => matching(req, &mut host, &mut effect),
        "mail.search.dayStart" => day_start(&req["day"], &req["tz"], &mut host).map(|n| json!(n)),
        "mail.search.body" => text(&req["text"])
            .and_then(|s| text(&req["html"]).and_then(|h| body(&s, &h, &mut host)))
            .map(|s| wire(&s)),
        _ => return None,
    };
    let mut reply = json!({"ok":true,"hays":effect.hays,"days":effect.days});
    match result {
        Ok(v) => reply["result"] = v,
        Err(Fault::Need(v)) => reply["need"] = v,
        Err(Fault::Invalid) => {
            return Some(
                json!({"ok":false,"error":{"code":"search_compat","message":"Unsupported search projection"}}),
            )
        }
    }
    Some(reply)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parser_preserves_unknown_operators_dates_and_negation() {
        let out=dispatch(&json!({"op":"mail.search.parse","source":"FROM:Ana -has:cheese before:2024-2-31 - \"two words\"","host":[]})).unwrap();
        assert_eq!(
            out["result"]["terms"],
            json!([
                {"op":"from","value":"ana","neg":false},
                {"op":"text","value":"has:cheese","neg":true},
                {"op":"before","value":"2024-2-31","neg":false,"day":[2024,2,31]},
                {"op":"text","value":"-","neg":false},
                {"op":"text","value":"two words","neg":false}
            ])
        );
        let out = dispatch(&json!({"op":"mail.search.parse","source":"x ".repeat(100),"host":[]}))
            .unwrap();
        assert_eq!(out["result"]["terms"].as_array().unwrap().len(), 40);
    }
    #[test]
    fn body_normalization_uses_only_bounded_forward_passes() {
        let out=dispatch(&json!({"op":"mail.search.body","text":"","html":"<script>no</script><style>bad</style><p>A &amp;lt;B&nbsp; C</p>","host":[]})).unwrap();
        assert_eq!(out["result"], " a <b c ");
        let a = vec![97; 40000];
        let mut b = vec![97; 19999];
        b.push(98);
        assert!(!contains(&a, &b));
        assert!(contains(&[0xd83d, 0xde00, 120], &[0xde00, 120]));
        assert_eq!(utc([0., 0., 1., 0., 0., 0.]), Some(-2208988800000.));
        assert_eq!(
            utc([2026., 1., 31., 0., 0., 0.]),
            utc([2026., 2., 3., 0., 0., 0.])
        );
    }
    #[test]
    fn scope_short_circuit_and_body_callback_tape() {
        let mut request = json!({"op":"mail.search.match","query":{"terms":[{"op":"text","value":"needle","neg":false}]},"groups":[[{"id":"m","sum":{"subject":"header","fromName":"","from":"","to":[],"snippet":""},"flags":{},"labels":[],"folder":{"name":"Inbox","role":"trash"},"hay":null}]],"labels":[],"body":true,"tz":"UTC","host":[]});
        assert_eq!(dispatch(&request).unwrap()["result"], json!([false]));
        request["groups"][0][0]["folder"]["role"] = json!("inbox");
        let need = dispatch(&request).unwrap();
        assert_eq!(need["need"]["kind"], "body");
        assert_eq!(need["need"]["args"]["term"], 0);
        assert_eq!(need["hays"].as_array().unwrap().len(), 1);
        request["host"] = json!(["a needle here"]);
        assert_eq!(dispatch(&request).unwrap()["result"], json!([true]));
        request["groups"] = json!(vec![json!([]); 33]);
        assert_eq!(dispatch(&request).unwrap()["ok"], false);
    }
}
