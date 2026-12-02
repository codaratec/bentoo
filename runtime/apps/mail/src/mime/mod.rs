// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! MIME's scanners, tree, summaries and writer. Browser codecs, Unicode tables,
//! clocks and entropy are request-local primitives, never MIME decisions.
use serde_json::{json, Value};
use std::collections::BTreeSet;
mod build;
mod headers;
mod parse;
use headers::*;
type Text = Vec<u16>;
type Result<T> = std::result::Result<T, ()>;
const MAX_TEXT: usize = 4_000_000;
fn t(s: &str) -> Text {
    s.encode_utf16().collect()
}
fn wire(s: &[u16]) -> Value {
    String::from_utf16(s).map_or_else(|_| json!({"utf16":s}), |s| json!(s))
}
fn text(v: &Value) -> Result<Text> {
    if let Some(s) = v.as_str() {
        if s.len() > MAX_TEXT * 3 {
            return Err(());
        }
        let count = s.encode_utf16().count();
        if count > MAX_TEXT {
            return Err(());
        }
        return Ok(s.encode_utf16().collect());
    }
    let a = v.get("utf16").and_then(Value::as_array).ok_or(())?;
    if a.len() > MAX_TEXT {
        return Err(());
    }
    a.iter()
        .map(|v| v.as_u64().and_then(|n| u16::try_from(n).ok()).ok_or(()))
        .collect()
}
fn ws(c: u16) -> bool {
    matches!(c,9..=13|32|160|5760|8192..=8202|8232|8233|8239|8287|12288|65279)
}
fn trim(s: &[u16]) -> &[u16] {
    let a = s.iter().position(|c| !ws(*c)).unwrap_or(s.len());
    let b = s.iter().rposition(|c| !ws(*c)).map_or(a, |i| i + 1);
    &s[a..b]
}
fn tidy(s: &[u16]) -> Text {
    let mut out = vec![];
    let mut space = true;
    for c in s {
        if ws(*c) {
            if !space {
                out.push(32);
                space = true
            }
        } else {
            out.push(*c);
            space = false
        }
    }
    if out.last() == Some(&32) {
        out.pop();
    }
    out
}
fn is_blank(s: &[u16]) -> bool {
    s.iter().all(|c| matches!(c, 32 | 9 | 13 | 10))
}
fn ascii(s: &[u16]) -> Option<String> {
    s.iter()
        .map(|c| u8::try_from(*c).ok().filter(|c| *c < 128).map(char::from))
        .collect()
}
fn eq(s: &[u16], v: &str) -> bool {
    s.iter().copied().eq(v.encode_utf16())
}
fn starts(s: &[u16], v: &str) -> bool {
    s.starts_with(&t(v))
}
fn at(s: &[u16], i: usize) -> u16 {
    s.get(i).copied().unwrap_or(u16::MAX)
}
fn find(s: &[u16], needle: &[u16], from: usize) -> Option<usize> {
    if from > s.len() {
        return None;
    }
    if needle.is_empty() {
        return Some(from);
    }
    let mut p = vec![0; needle.len()];
    let mut k = 0;
    for i in 1..needle.len() {
        while k > 0 && needle[i] != needle[k] {
            k = p[k - 1]
        }
        if needle[i] == needle[k] {
            k += 1
        }
        p[i] = k
    }
    k = 0;
    for (i, c) in s.iter().enumerate().skip(from) {
        while k > 0 && *c != needle[k] {
            k = p[k - 1]
        }
        if *c == needle[k] {
            k += 1
        }
        if k == needle.len() {
            return Some(i + 1 - k);
        }
    }
    None
}
fn index(s: &[u16], c: u16, from: usize) -> Option<usize> {
    s.get(from..)?
        .iter()
        .position(|v| *v == c)
        .map(|i| i + from)
}
fn slice(s: &[u16], a: usize, b: usize) -> &[u16] {
    &s[a.min(s.len())..b.max(a).min(s.len())]
}
fn bytes(s: &[u16]) -> Vec<u8> {
    s.iter().map(|c| *c as u8).collect()
}
fn bin(b: &[u8]) -> Text {
    b.iter().map(|c| *c as u16).collect()
}
fn utf8(s: &[u16]) -> Vec<u8> {
    String::from_utf16_lossy(s).into_bytes()
}
fn hex(c: u16) -> Option<u8> {
    match c {
        48..=57 => Some((c - 48) as u8),
        65..=70 => Some((c - 55) as u8),
        97..=102 => Some((c - 87) as u8),
        _ => None,
    }
}
fn unbase64(s: &[u16]) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0);
    for c in s {
        if *c == 61 {
            acc = 0;
            bits = 0;
            continue;
        }
        let v = match c {
            65..=90 => *c - 65,
            97..=122 => *c - 71,
            48..=57 => *c + 4,
            43 | 45 => 62,
            47 | 95 => 63,
            _ => continue,
        };
        acc = (acc << 6) | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1
        }
    }
    out
}
fn base64(b: &[u8]) -> String {
    const A: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::new();
    for a in b.chunks(3) {
        let v = (a[0] as u32) << 16
            | (a.get(1).copied().unwrap_or(0) as u32) << 8
            | a.get(2).copied().unwrap_or(0) as u32;
        s.push(A[(v >> 18) as usize] as char);
        s.push(A[((v >> 12) & 63) as usize] as char);
        s.push(if a.len() > 1 {
            A[((v >> 6) & 63) as usize] as char
        } else {
            '='
        });
        s.push(if a.len() > 2 {
            A[(v & 63) as usize] as char
        } else {
            '='
        });
    }
    s
}
struct Host<'a> {
    values: &'a Value,
    requests: Vec<Value>,
    requested: BTreeSet<String>,
    work: usize,
    request_bytes: usize,
    headers: usize,
    failed: bool,
}
impl Host<'_> {
    fn charge(&mut self, n: usize) -> Result<()> {
        self.work = self.work.saturating_add(n);
        if self.work > 32_000_000 {
            self.failed = true;
            Err(())
        } else {
            Ok(())
        }
    }
    fn primitive(&mut self, kind: &str, args: Value, fallback: Value) -> Result<Value> {
        let id = serde_json::to_string(&json!({"kind":kind,"args":args})).map_err(|_| ())?;
        self.charge(id.len())?;
        if let Some(value) = self.values.get(&id) {
            return Ok(value.clone());
        }
        if self.requests.len() >= 1024 {
            self.failed = true;
            return Err(());
        }
        if self.requested.insert(id.clone()) {
            self.request_bytes = self
                .request_bytes
                .saturating_add(id.len().saturating_mul(3) + 128);
            if self.request_bytes > 8_000_000 {
                self.failed = true;
                return Err(());
            }
            self.requests.push(json!({"id":id,"kind":kind,"args":args}))
        }
        Ok(fallback)
    }
    fn case(&mut self, s: &[u16], upper: bool) -> Result<Text> {
        self.charge(s.len())?;
        if s.iter().all(|c| *c < 128) {
            return Ok(s
                .iter()
                .map(|c| {
                    if upper {
                        (*c as u8).to_ascii_uppercase() as u16
                    } else {
                        (*c as u8).to_ascii_lowercase() as u16
                    }
                })
                .collect());
        }
        text(&self.primitive(
            if upper { "upper" } else { "lower" },
            json!({"text":wire(s)}),
            wire(s),
        )?)
    }
    fn decode(&mut self, b: &[u8], cs: &[u16]) -> Result<Text> {
        self.charge(b.len())?;
        // Browser TextDecoder owns the WHATWG encoding labels, BOM and malformed
        // sequences. The Rust scanner owns which bytes and charset to decode.
        if b.iter().all(u8::is_ascii) && trim(cs).is_empty() {
            return Ok(bin(b));
        }
        text(&self.primitive(
            "decode",
            json!({"bytes":wire(&bin(b)),"charset":wire(cs)}),
            json!(""),
        )?)
    }
    fn decode8(&mut self, s: &[u16]) -> Result<Text> {
        if s.iter().any(|c| *c > 255) || s.iter().all(|c| *c < 128) {
            Ok(s.to_vec())
        } else {
            self.decode(&bytes(s), &[])
        }
    }
}
fn run(req: &Value, h: &mut Host) -> Result<Value> {
    let op = req["op"].as_str().ok_or(())?;
    if op == "mail.mime.build" {
        return build::message(req.get("message").ok_or(())?, h).map(|s| wire(&s));
    }
    let raw = text(req.get("text").ok_or(())?)?;
    if raw.len() > MAX_TEXT {
        return Err(());
    }
    h.charge(raw.len())?;
    match op {
        "mail.mime.parse" => parse::message(&raw, false, h),
        "mail.mime.summarize" => parse::summary(&raw, h),
        "mail.mime.decodeWords" => decode_words(&raw, h).map(|s| wire(&s)),
        "mail.mime.addresses" => addresses(&raw, h),
        "mail.mime.looksMbox" => Ok(json!(parse::looks_mbox(&raw))),
        "mail.mime.splitMbox" => Ok(json!(parse::split_mbox(&raw)
            .iter()
            .map(|s| wire(s))
            .collect::<Vec<_>>())),
        "mail.mime.bytesToBinary" => Ok(wire(&bin(&bytes(&raw)))),
        "mail.mime.binaryToBytes" => Ok(wire(&bin(&bytes(&raw)))),
        _ => Err(()),
    }
}
pub fn dispatch(req: &Value) -> Option<Value> {
    if !req["op"]
        .as_str()
        .is_some_and(|s| s.starts_with("mail.mime."))
    {
        return None;
    }
    let empty = json!({});
    let mut h = Host {
        values: req.get("host").unwrap_or(&empty),
        requests: vec![],
        requested: BTreeSet::new(),
        work: 0,
        request_bytes: 0,
        headers: 0,
        failed: false,
    };
    let result = run(req, &mut h);
    Some(match result {
        _ if !h.failed && !h.requests.is_empty() => json!({"ok":true,"requests":h.requests}),
        Ok(value) if serde_json::to_vec(&value).is_ok_and(|v| v.len() <= 12_000_000) => {
            json!({"ok":true,"result":value})
        }
        _ => {
            json!({"ok":false,"error":{"code":"mime_compat","message":"MIME input or work requires the compatibility implementation"}})
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn call(op: &str, source: &str) -> Value {
        dispatch(&json!({"op":format!("mail.mime.{op}"),"text":source})).unwrap()
    }
    #[test]
    fn ascii_parse_and_multiline_headers() {
        let out=call("parse","From: Alice <A@X>\r\nSubject: first\r\n second\r\nDate: Fri, 1 Jan 21 00:00:00 +0000\r\n\r\nHello\r\n");
        assert_eq!(out["ok"], true);
        assert_eq!(out["result"]["from"][0]["addr"], "a@x");
        assert_eq!(out["result"]["subject"], "first second");
        assert_eq!(out["result"]["text"], "Hello");
        assert_eq!(out["result"]["date"], 1609459200000i64);
    }
    #[test]
    fn multipart_attachment_decoding_stays_native() {
        let out=call("parse","Content-Type: multipart/mixed; boundary=b\n\n--b\n\nbody\n--b\nContent-Type: image/png\nContent-Disposition: attachment; filename=\"a/b.png\"\nContent-Transfer-Encoding: base64\n\nAAE=/w==\n--b--\n");
        assert_eq!(out["ok"], true);
        assert_eq!(out["result"]["text"], "body");
        let a = &out["result"]["attachments"][0];
        assert_eq!(a["filename"], "ab.png");
        assert_eq!(text(&a["bytes"]).unwrap(), vec![0, 1, 255]);
    }
    #[test]
    fn codec_is_a_primitive_not_a_mime_parser() {
        let out = call("decodeWords", "=?windows-1252?Q?caf=E9?=");
        assert_eq!(out["ok"], true);
        let request = &out["requests"][0];
        assert_eq!(request["kind"], "decode");
        let id = request["id"].as_str().unwrap();
        let mut host = json!({});
        host[id] = json!("café");
        let done = dispatch(
            &json!({"op":"mail.mime.decodeWords","text":"=?windows-1252?Q?caf=E9?=","host":host}),
        )
        .unwrap();
        assert_eq!(done["result"], "café");
    }
    #[test]
    fn mbox_unquotes_once_and_preserves_lines() {
        let raw =
            "From a now\nSubject: one\n\n>From x\n>>From y\n\nFrom b now\nSubject: two\n\ntwo\n";
        let out = call("splitMbox", raw);
        assert_eq!(
            out["result"],
            json!(["Subject: one\n\nFrom x\n>From y\n", "Subject: two\n\ntwo\n"])
        );
        assert_eq!(call("looksMbox", raw)["result"], true);
    }
    #[test]
    fn summary_strips_active_markup_and_decodes_entities() {
        let out = call(
            "summarize",
            "Content-Type: text/html\n\n<head>hidden</head><p>visible &amp; &#128512;</p>",
        );
        assert_eq!(out["result"]["snippet"], "visible & 😀");
    }
    #[test]
    fn utf16_is_lossless_and_invalid_requests_refuse() {
        assert_eq!(call("decodeWords", "ASCII")["result"], "ASCII");
        let out =
            dispatch(&json!({"op":"mail.mime.decodeWords","text":{"utf16":[0xd800,65]}})).unwrap();
        assert_eq!(out["result"], json!({"utf16":[0xd800,65]}));
        assert_eq!(
            dispatch(&json!({"op":"mail.mime.parse","text":{"utf16":[65536]}})).unwrap()["ok"],
            false
        );
        assert!(dispatch(&json!({"op":"other"})).is_none());
    }
    #[test]
    fn request_budget_refuses_without_retaining_state() {
        let many = format!("{}\nbody", "X:\n".repeat(20001));
        assert_eq!(call("parse", &many)["ok"], false);
        let mut req =
            json!({"op":"mail.mime.parse","text":"Content-Type: multipart/mixed; boundary=b\n\n"});
        req["text"] = json!(format!(
            "Content-Type: multipart/mixed; boundary={}\n\n",
            "b".repeat(16385)
        ));
        assert_eq!(dispatch(&req).unwrap()["ok"], false);
        assert_eq!(call("parse", "\nnormal")["result"]["text"], "normal");
    }
}
