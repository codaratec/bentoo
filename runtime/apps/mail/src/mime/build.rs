// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
use super::*;
const CRLF: &str = "\r\n";
const HEX: &[u8] = b"0123456789ABCDEF";
fn field(v: &Value, key: &str) -> Result<Text> {
    v.get(key).filter(|v| !v.is_null()).map_or(Ok(vec![]), text)
}
fn one_line(s: &[u16]) -> Text {
    let mut out = vec![];
    let mut space = false;
    for c in s {
        let c = if *c <= 31 || *c == 127 { 32 } else { *c };
        if c == 32 {
            if !space {
                out.push(c)
            }
            space = true
        } else {
            out.push(c);
            space = false
        }
    }
    trim(&out).to_vec()
}
fn is_ascii(s: &[u16]) -> bool {
    s.iter().all(|c| (32..=126).contains(c))
}
fn clean_addr(s: &[u16]) -> Text {
    s.iter()
        .copied()
        .filter(|c| *c > 32 && *c != 127 && !t("<>,;:()\"\\").contains(c))
        .collect()
}
fn clean_id(s: &[u16]) -> Text {
    s.iter()
        .copied()
        .filter(|c| (33..=126).contains(c) && *c != 60 && *c != 62)
        .collect()
}
fn encode_words(s: &[u16]) -> Text {
    let mut words = vec![];
    let (mut chunk, mut size, mut i) = (vec![], 0, 0);
    while i < s.len() {
        let c = s[i];
        let pair = (0xd800..=0xdbff).contains(&c) && (0xdc00..=0xdfff).contains(&at(s, i + 1));
        let len = if pair {
            4
        } else if c < 128 {
            1
        } else if c < 2048 {
            2
        } else {
            3
        };
        if size + len > 39 {
            words.push(std::mem::take(&mut chunk));
            size = 0
        }
        chunk.push(c);
        if pair {
            i += 1;
            chunk.push(s[i])
        }
        size += len;
        i += 1
    }
    if !chunk.is_empty() {
        words.push(chunk)
    }
    t(&words
        .iter()
        .map(|w| format!("=?UTF-8?B?{}?=", base64(&utf8(w))))
        .collect::<Vec<_>>()
        .join(" "))
}
fn unstructured(s: &[u16]) -> Text {
    let s = one_line(s);
    if is_ascii(&s) && find(&s, &t("=?"), 0).is_none() {
        s
    } else {
        encode_words(&s)
    }
}
fn escaped(s: &[u16]) -> Text {
    let mut out = vec![];
    for c in s {
        if matches!(c, 92 | 34) {
            out.push(92)
        }
        out.push(*c)
    }
    out
}
fn address(a: &Value) -> Result<Text> {
    let addr = bin(&utf8(&clean_addr(&field(a, "addr")?)));
    let name = one_line(&field(a, "name")?);
    if name.is_empty() {
        return Ok(addr);
    }
    let mut shown = if !is_ascii(&name) || find(&name, &t("=?"), 0).is_some() {
        encode_words(&name)
    } else if name
        .iter()
        .all(|c| matches!(*c,48..=57|65..=90|97..=122) || t(" !#$%&'*+-/=?^_`{|}~").contains(c))
    {
        name
    } else {
        let mut s = vec![34];
        s.extend(escaped(&name));
        s.push(34);
        s
    };
    shown.extend(t(" <"));
    shown.extend(addr);
    shown.push(62);
    Ok(shown)
}
fn fold(name: &str, value: &[u16]) -> Text {
    let mut rest = t(&format!("{name}: "));
    rest.extend(value);
    let mut min = name.len() + 2;
    let mut out = vec![];
    let mut cursor = 0;
    while rest.len() - cursor > 78 {
        let at = rest[cursor..=cursor + 78]
            .iter()
            .rposition(|c| *c == 32)
            .filter(|i| *i >= min)
            .or_else(|| index(&rest[cursor..], 32, 78));
        let Some(at) = at.filter(|i| *i >= min) else {
            break;
        };
        out.extend(&rest[cursor..cursor + at]);
        out.extend(t(CRLF));
        cursor += at;
        min = 1
    }
    out.extend(&rest[cursor..]);
    out
}
fn percent(s: &[u16]) -> Text {
    let mut out = vec![];
    for c in utf8(s) {
        if c.is_ascii_alphanumeric() || b"-._~".contains(&c) {
            out.push(c as u16)
        } else {
            out.push(37);
            out.push(HEX[(c >> 4) as usize] as u16);
            out.push(HEX[(c & 15) as usize] as u16)
        }
    }
    out
}
fn parameter(name: &str, value: &[u16]) -> Vec<Text> {
    if is_ascii(value) && value.len() <= 60 && find(value, &t("=?"), 0).is_none() {
        let mut out = t(&format!("{name}=\""));
        out.extend(escaped(value));
        out.push(34);
        return vec![out];
    }
    let pct = percent(value);
    if pct.len() <= 52 {
        let mut out = t(&format!("{name}*=UTF-8''"));
        out.extend(pct);
        return vec![out];
    }
    let mut out = vec![];
    let mut i = 0;
    while i < pct.len() {
        let mut e = pct.len().min(i + 52);
        if e < pct.len() {
            if pct[e - 1] == 37 {
                e -= 1
            } else if e >= 2 && pct[e - 2] == 37 {
                e -= 2
            }
        }
        let mut entry = t(&format!(
            "{name}*{}*={}",
            out.len(),
            if out.is_empty() { "UTF-8''" } else { "" }
        ));
        entry.extend(&pct[i..e]);
        out.push(entry);
        i = e
    }
    out
}
fn join_text(list: &[Text], separator: &str) -> Text {
    let mut out = vec![];
    for (i, s) in list.iter().enumerate() {
        if i > 0 {
            out.extend(t(separator))
        }
        out.extend(s)
    }
    out
}
fn base64_lines(b: &[u8]) -> Text {
    t(&b.chunks(57).map(base64).collect::<Vec<_>>().join(CRLF))
}
fn qp(b: &[u8]) -> Text {
    let mut out = vec![];
    let mut line = String::new();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c == 13 && b.get(i + 1) == Some(&10) {
            out.push(std::mem::take(&mut line));
            i += 2;
            continue;
        }
        let tok = if matches!(c, 32 | 9) {
            if i + 1 >= b.len() || (b.get(i + 1) == Some(&13) && b.get(i + 2) == Some(&10)) {
                format!("={:02X}", c)
            } else {
                (c as char).to_string()
            }
        } else if (33..=126).contains(&c) && c != 61 {
            let from = c == 70 && b.get(i + 1..i + 5) == Some(b"rom ");
            if line.is_empty() && (from || c == 46) {
                format!("={:02X}", c)
            } else {
                (c as char).to_string()
            }
        } else {
            format!("={:02X}", c)
        };
        if line.len() + tok.len() > 75 {
            out.push(line + "=");
            line = String::new()
        }
        line.push_str(&tok);
        i += 1
    }
    out.push(line);
    t(&out.join(CRLF))
}
struct Built {
    head: Vec<Text>,
    body: Text,
}
fn text_part(content_type: &[u16], text: &[u16]) -> Built {
    let mut canon = vec![];
    let mut i = 0;
    while i < text.len() {
        let c = text[i];
        if c == 13 {
            if at(text, i + 1) == 10 {
                i += 1
            }
            canon.extend([13, 10])
        } else if c == 10 {
            canon.extend([13, 10])
        } else {
            canon.push(c)
        }
        i += 1
    }
    let b = utf8(&canon);
    let odd = b
        .iter()
        .filter(|c| **c > 126 || (**c < 32 && !matches!(c, 13 | 10 | 9)))
        .count();
    let b64 = odd * 4 > b.len();
    Built {
        head: vec![
            fold("Content-Type", content_type),
            t(&format!(
                "Content-Transfer-Encoding: {}",
                if b64 { "base64" } else { "quoted-printable" }
            )),
        ],
        body: if b64 { base64_lines(&b) } else { qp(&b) },
    }
}
fn random(n: usize, slot: &str, h: &mut Host) -> Result<Text> {
    let b = text(&h.primitive("random", json!({"length":n,"slot":slot}), wire(&vec![0; n]))?)?;
    if b.len() != n || b.iter().any(|c| *c > 255) {
        return Err(());
    }
    Ok(t(&b.iter().map(|c| format!("{c:02x}")).collect::<String>()))
}
fn multipart(subtype: &str, parts: Vec<Built>, h: &mut Host) -> Result<Built> {
    let mut boundary = t("=_bento_");
    boundary.extend(random(12, subtype, h)?);
    let mut body = vec![];
    for part in parts {
        body.extend(t("--"));
        body.extend(&boundary);
        body.extend(t(CRLF));
        body.extend(join_text(&part.head, CRLF));
        body.extend(t("\r\n\r\n"));
        body.extend(part.body);
        body.extend(t(CRLF))
    }
    body.extend(t("--"));
    body.extend(&boundary);
    body.extend(t("--"));
    let mut content = t(&format!("multipart/{subtype}; boundary=\""));
    content.extend(boundary);
    content.push(34);
    Ok(Built {
        head: vec![fold("Content-Type", &content)],
        body,
    })
}
fn format_date(ms: Value, h: &mut Host) -> Result<Text> {
    let parts = h.primitive(
        "dateParts",
        json!({"ms":ms}),
        json!([0, 1, 0, 1970, 0, 0, 0]),
    )?;
    let p = parts.as_array().ok_or(())?;
    if p.len() != 7 {
        return Err(());
    }
    let nums = p
        .iter()
        .map(|n| n.as_i64().ok_or(()))
        .collect::<Result<Vec<_>>>()?;
    let days = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    let months = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let year = nums[3].to_string();
    let year = format!("{}{}", "0".repeat(4usize.saturating_sub(year.len())), year);
    Ok(t(&format!(
        "{}, {} {} {} {:02}:{:02}:{:02} +0000",
        days.get(nums[0] as usize).ok_or(())?,
        nums[1],
        months.get(nums[2] as usize).ok_or(())?,
        year,
        nums[4],
        nums[5],
        nums[6]
    )))
}
pub(super) fn message(m: &Value, h: &mut Host) -> Result<Text> {
    // Bound expansion before codecs, header folding, MIME assembly or entropy.
    // Filename RFC2231 plus legacy RFC2047 is the widest header projection;
    // body QP is at most nine UTF8 hex characters per UTF16 unit, plus folding.
    let mut pending = vec![(m, "")];
    let (mut projected, mut nodes) = (0usize, 0usize);
    while let Some((value, key)) = pending.pop() {
        nodes += 1;
        if nodes > 40000 {
            return Err(());
        }
        let size = if value.is_string() || value.get("utf16").is_some() {
            let len = text(value)?.len();
            len.saturating_mul(if key == "bytes" {
                2
            } else if key == "text" {
                10
            } else {
                24
            })
        } else if let Some(values) = value.as_array() {
            if values.len() > 20000 {
                return Err(());
            }
            for v in values {
                pending.push((v, key))
            }
            values.len().saturating_mul(128)
        } else if let Some(values) = value.as_object() {
            for (k, v) in values {
                pending.push((v, k.as_str()))
            }
            values.len().saturating_mul(128)
        } else {
            128
        };
        projected = projected.saturating_add(size);
        if projected > 8_000_000 {
            return Err(());
        }
    }
    let mut head = vec![];
    let date = if m.get("date").is_none_or(Value::is_null) {
        h.primitive("now", json!({"slot":"date"}), json!(0))?
    } else {
        m["date"].clone()
    };
    let mut date_head = t("Date: ");
    date_head.extend(format_date(date, h)?);
    head.push(date_head);
    head.push(fold("From", &address(m.get("from").ok_or(())?)?));
    for (key, name) in [("to", "To"), ("cc", "Cc")] {
        let mut a = vec![];
        if let Some(list) = m.get(key).filter(|v| !v.is_null()) {
            for item in list.as_array().ok_or(())? {
                let s = address(item)?;
                if !s.is_empty() {
                    a.push(s)
                }
            }
        }
        if !a.is_empty() {
            head.push(fold(name, &join_text(&a, ", ")))
        }
    }
    head.push(fold("Subject", &unstructured(&field(m, "subject")?)));
    let mut id = clean_id(&field(m, "messageId")?);
    if id.is_empty() {
        let from = clean_addr(&field(&m["from"], "addr")?);
        let at = from.iter().rposition(|c| *c == 64);
        let domain = at.map_or(vec![], |i| {
            from[i + 1..]
                .iter()
                .copied()
                .filter(|c| matches!(*c,48..=57|65..=90|97..=122) || matches!(c, 46 | 45))
                .collect::<Vec<_>>()
        });
        id = random(16, "message-id", h)?;
        id.push(64);
        id.extend(if domain.is_empty() {
            t("localhost")
        } else {
            domain
        })
    }
    let mut shown = vec![60];
    shown.extend(id);
    shown.push(62);
    head.push(fold("Message-ID", &shown));
    let irt = clean_id(&field(m, "inReplyTo")?);
    if !irt.is_empty() {
        let mut s = vec![60];
        s.extend(irt);
        s.push(62);
        head.push(fold("In-Reply-To", &s))
    }
    let mut refs = vec![];
    if let Some(list) = m.get("references").filter(|v| !v.is_null()) {
        for id in list.as_array().ok_or(())? {
            let id = clean_id(&text(id)?);
            if !id.is_empty() {
                let mut s = vec![60];
                s.extend(id);
                s.push(62);
                refs.push(s)
            }
        }
    }
    if !refs.is_empty() {
        head.push(fold("References", &join_text(&refs, " ")))
    }
    head.push(t("MIME-Version: 1.0"));
    let mut root = text_part(&t("text/plain; charset=utf-8"), &field(m, "text")?);
    if let Some(cal) = m.get("calendar").filter(|v| !v.is_null()) {
        let method = h
            .case(&field(cal, "method")?, true)?
            .into_iter()
            .filter(|c| matches!(c,65..=90|48..=57|45))
            .collect::<Vec<_>>();
        let mut kind = t("text/calendar; ");
        if !method.is_empty() {
            kind.extend(t("method="));
            kind.extend(method);
            kind.extend(t("; "))
        }
        kind.extend(t("charset=utf-8"));
        root = multipart(
            "alternative",
            vec![root, text_part(&kind, &field(cal, "text")?)],
            h,
        )?
    }
    if let Some(list) = m
        .get("attachments")
        .filter(|v| !v.is_null())
        .and_then(Value::as_array)
        .filter(|v| !v.is_empty())
    {
        let mut parts = vec![root];
        for a in list {
            let mut kind = h.case(trim(&field(a, "type")?), false)?;
            let valid = |s: &[u16]| {
                !s.is_empty()
                    && s.iter().all(|c| {
                        matches!(*c,48..=57|65..=90|97..=122) || t("!#$&^_.+-").contains(c)
                    })
            };
            let slash = index(&kind, 47, 0);
            if !slash.is_some_and(|i| i > 0 && valid(&kind[..i]) && valid(&kind[i + 1..]))
                || starts(&kind, "multipart/")
            {
                kind = t("application/octet-stream")
            }
            let filename = clean_filename(&field(a, "filename")?);
            let mut heads = vec![];
            if !filename.is_empty() {
                let mut legacy = vec![34];
                legacy.extend(
                    if is_ascii(&filename) && find(&filename, &t("=?"), 0).is_none() {
                        escaped(&filename)
                    } else {
                        encode_words(&filename)
                    },
                );
                legacy.push(34);
                let mut content = kind;
                content.extend(t("; name="));
                content.extend(legacy);
                heads.push(fold("Content-Type", &content));
                let mut disposition = t("attachment; ");
                disposition.extend(join_text(&parameter("filename", &filename), "; "));
                heads.push(fold("Content-Disposition", &disposition))
            } else {
                let mut content = t("Content-Type: ");
                content.extend(kind);
                heads.push(content);
                heads.push(t("Content-Disposition: attachment"))
            }
            heads.push(t("Content-Transfer-Encoding: base64"));
            let b = bytes(&field(a, "bytes")?);
            h.charge(b.len())?;
            parts.push(Built {
                head: heads,
                body: base64_lines(&b),
            })
        }
        root = multipart("mixed", parts, h)?;
    }
    let mut result = join_text(&head, CRLF);
    result.extend(t(CRLF));
    result.extend(join_text(&root.head, CRLF));
    result.extend(t("\r\n\r\n"));
    result.extend(root.body);
    result.extend(t(CRLF));
    if result.len() > MAX_TEXT * 2 {
        return Err(());
    }
    Ok(result)
}
