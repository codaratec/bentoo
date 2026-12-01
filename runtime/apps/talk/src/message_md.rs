// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! A bounded message-to-data parser; this module never emits HTML.
use super::{slice_end, space, trim, wire, Host, Result};
use serde_json::{json, Value};
fn ascii_prefix(source: &[u16], prefix: &[u8]) -> bool {
    source.len() >= prefix.len()
        && source
            .iter()
            .zip(prefix)
            .all(|(a, b)| *a < 128 && (*a as u8).eq_ignore_ascii_case(b))
}
fn forbidden(c: u16) -> bool {
    space(c) || [60, 62, 34, 39, 96].contains(&c)
}
pub(super) fn safe_href(source: &[u16]) -> Option<&[u16]> {
    let s = trim(source);
    if ascii_prefix(s, b"https://") || ascii_prefix(s, b"http://") {
        let n = if ascii_prefix(s, b"https://") { 8 } else { 7 };
        if s.len() > n && s[n..].iter().all(|c| !forbidden(*c)) {
            return Some(s);
        }
    }
    if ascii_prefix(s, b"mailto:")
        && s.len() > 9
        && s[7..].iter().all(|c| !forbidden(*c))
        && s[8..s.len() - 1].contains(&64)
    {
        return Some(s);
    }
    None
}
fn find(source: &[u16], needle: &[u16], start: usize, host: &mut Host) -> Result<Option<usize>> {
    if start > source.len() || source.len() - start < needle.len() {
        host.charge(source.len().saturating_sub(start))?;
        return Ok(None);
    }
    let found = source[start..]
        .windows(needle.len())
        .position(|s| s == needle)
        .map(|i| i + start);
    host.charge(
        found
            .map(|i| i - start + needle.len())
            .unwrap_or(source.len() - start),
    )?;
    Ok(found)
}
fn flush(out: &mut Vec<Value>, buf: &mut Vec<u16>, host: &mut Host) -> Result<()> {
    if !buf.is_empty() {
        host.node()?;
        out.push(json!({"t":"text","v":wire(buf)}));
        buf.clear();
    }
    Ok(())
}
fn trim_url(source: &[u16]) -> &[u16] {
    let mut end = source.len();
    let mut opens = source.iter().filter(|c| **c == 40).count();
    let mut closes = source.iter().filter(|c| **c == 41).count();
    while end > 0 && [46, 44, 59, 58, 33, 63, 41, 93, 125, 39, 34].contains(&source[end - 1]) {
        let last = source[end - 1];
        if last == 41 && opens >= closes {
            break;
        }
        if last == 41 {
            closes -= 1;
        }
        if last == 40 {
            opens -= 1;
        }
        end -= 1;
    }
    &source[..end]
}
pub(super) fn inline(source: &[u16], depth: f64, host: &mut Host) -> Result<Value> {
    let mut out = Vec::new();
    let mut buf = Vec::new();
    let mut i = 0;
    while i < source.len() {
        host.charge(1)?;
        let rest = &source[i..];
        if source[i] == 92 && i + 1 < source.len() && [92, 42, 95, 126, 96].contains(&source[i + 1])
        {
            buf.push(source[i + 1]);
            i += 2;
            continue;
        }
        if source[i] == 96 {
            if let Some(end) = find(source, &[96], i + 1, host)? {
                if end > i + 1 {
                    flush(&mut out, &mut buf, host)?;
                    host.node()?;
                    out.push(json!({"t":"code","v":wire(&source[i+1..end])}));
                    i = end + 1;
                    continue;
                }
            }
        }
        if ascii_prefix(rest, b"http://") || ascii_prefix(rest, b"https://") {
            let n = if ascii_prefix(rest, b"https://") {
                8
            } else {
                7
            };
            let end = rest[n..]
                .iter()
                .position(|c| forbidden(*c))
                .map(|p| p + n)
                .unwrap_or(rest.len());
            if end > n {
                let url = trim_url(&rest[..end]);
                if let Some(href) = safe_href(url) {
                    flush(&mut out, &mut buf, host)?;
                    host.node()?;
                    out.push(json!({"t":"link","href":wire(href),"v":wire(url)}));
                    i += url.len();
                    continue;
                }
            }
        }
        let mut matched = false;
        if depth < 6.0 {
            for (open, kind) in [
                (&[42, 42][..], "b"),
                (&[126, 126][..], "s"),
                (&[42][..], "i"),
                (&[95][..], "i"),
            ] {
                if !rest.starts_with(open) {
                    continue;
                }
                let Some(after) = source.get(i + open.len()).copied() else {
                    continue;
                };
                if space(after) {
                    continue;
                }
                if open == [95] && (after == 95 || i > 0 && host.word(source[i - 1])) {
                    continue;
                }
                let mut end = find(source, open, i + open.len() + 1, host)?;
                while let Some(e) = end {
                    if !space(source[e - 1]) {
                        break;
                    }
                    end = find(source, open, e + 1, host)?;
                }
                let Some(mut end) = end else {
                    continue;
                };
                if open.len() == 2 {
                    while source.get(end + 2) == Some(&open[0]) {
                        host.charge(1)?;
                        end += 1;
                    }
                }
                if open == [95] && source.get(end + 1).is_some_and(|c| host.word(*c)) {
                    continue;
                }
                flush(&mut out, &mut buf, host)?;
                host.node()?;
                let children = inline(&source[i + open.len()..end], depth + 1.0, host)?;
                out.push(json!({"t":kind,"c":children}));
                i = end + open.len();
                matched = true;
                break;
            }
        }
        if matched {
            continue;
        }
        buf.push(source[i]);
        i += 1;
    }
    flush(&mut out, &mut buf, host)?;
    Ok(json!(out))
}
fn flush_para(out: &mut Vec<Value>, para: &mut Vec<Vec<u16>>, host: &mut Host) -> Result<()> {
    if !para.is_empty() {
        let mut src = Vec::new();
        for (i, line) in para.iter().enumerate() {
            if i > 0 {
                src.push(10);
            }
            src.extend(line);
        }
        host.node()?;
        out.push(json!({"t":"p","c":inline(&src,0.0,host)?}));
        para.clear();
    }
    Ok(())
}
pub(super) fn parse(source: &[u16], host: &mut Host) -> Result<Value> {
    host.charge(source.len())?;
    let mut normalized = Vec::with_capacity(source.len());
    let mut i = 0;
    while i < source.len() {
        let c = source[i];
        normalized.push(if c == 13 { 10 } else { c });
        if c == 13 && source.get(i + 1) == Some(&10) {
            i += 1;
        }
        i += 1;
    }
    let lines = normalized.split(|c| *c == 10).collect::<Vec<_>>();
    let mut closing = vec![None; lines.len()];
    let mut next = None;
    for (i, line) in lines.iter().enumerate().rev() {
        closing[i] = next;
        if line.starts_with(&[96, 96, 96]) && line[3..].iter().all(|c| space(*c)) {
            next = Some(i);
        }
    }
    let mut out = Vec::new();
    let mut para = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        host.charge(1)?;
        let line = lines[i];
        if line.starts_with(&[96, 96, 96]) {
            if let Some(end) = closing[i] {
                flush_para(&mut out, &mut para, host)?;
                host.node()?;
                let mut src = Vec::new();
                for (j, line) in lines[i + 1..end].iter().enumerate() {
                    if j > 0 {
                        src.push(10);
                    }
                    src.extend_from_slice(line);
                }
                out.push(json!({"t":"pre","v":wire(&src)}));
                i = end + 1;
                continue;
            }
        }
        if line.first() == Some(&62) && line.len() > 1 {
            flush_para(&mut out, &mut para, host)?;
            host.node()?;
            let at = if space(line[1]) { 2 } else { 1 };
            out.push(json!({"t":"quote","c":inline(&line[at..],0.0,host)?}));
            i += 1;
            continue;
        }
        if line.first().is_some_and(|c| *c == 45 || *c == 42)
            && line.get(1).is_some_and(|c| space(*c))
        {
            let at = line[1..].iter().position(|c| !space(*c)).map(|j| j + 1);
            if let Some(at) = at {
                flush_para(&mut out, &mut para, host)?;
                host.node()?;
                out.push(json!({"t":"li","c":inline(&line[at..],0.0,host)?}));
                i += 1;
                continue;
            }
        }
        if trim(line).is_empty() {
            flush_para(&mut out, &mut para, host)?;
        } else {
            para.push(line.to_vec());
        }
        i += 1;
    }
    flush_para(&mut out, &mut para, host)?;
    Ok(json!(out))
}
fn walk(nodes: &[Value], out: &mut Vec<u16>) -> Result<()> {
    for n in nodes {
        if let Some(c) = n.get("c") {
            walk(c.as_array().ok_or("invalid nodes")?, out)?;
        } else {
            out.extend(super::text(&n["v"])?);
        }
    }
    Ok(())
}
pub(super) fn plain(source: &[u16], max: f64, host: &mut Host) -> Result<Value> {
    let blocks = parse(source, host)?;
    let mut s = Vec::new();
    for (i, b) in blocks
        .as_array()
        .ok_or("invalid blocks")?
        .iter()
        .enumerate()
    {
        if i > 0 {
            s.push(32);
        }
        if b["t"] == "pre" {
            s.extend(super::text(&b["v"])?);
        } else {
            walk(b["c"].as_array().ok_or("invalid inline")?, &mut s)?;
        }
    }
    let mut out = Vec::new();
    let mut ws = false;
    for c in trim(&s) {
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
    if out.len() as f64 > max {
        let end = slice_end(max - 1.0, out.len());
        out.truncate(end);
        out.push(8230);
    }
    Ok(wire(&out))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn links_never_emit_other_protocols() {
        for s in [
            "javascript:x",
            "data:x",
            "file:///x",
            "https://x y",
            "https://x\"x",
        ] {
            assert!(safe_href(&s.encode_utf16().collect::<Vec<_>>()).is_none());
        }
        assert!(safe_href(&"mailto:a@b".encode_utf16().collect::<Vec<_>>()).is_some());
    }
    #[test]
    fn formatting_is_only_data() {
        let req = json!({});
        let mut h = Host::new(&req).unwrap();
        assert_eq!(
            inline(
                &"**bold and *both***".encode_utf16().collect::<Vec<_>>(),
                0.0,
                &mut h
            )
            .unwrap(),
            json!([{"t":"b","c":[{"t":"text","v":"bold and "},{"t":"i","c":[{"t":"text","v":"both"}]}]}])
        );
    }
}
