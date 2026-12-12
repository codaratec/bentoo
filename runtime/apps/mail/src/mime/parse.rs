// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
use super::*;
struct Node {
    kind: Text,
    ct: Params,
    cte: Text,
    disposition: &'static str,
    filename: Text,
    cid: Text,
    bs: usize,
    be: usize,
    kids: Option<Vec<Node>>,
}
struct Context<'a> {
    raw: &'a [u16],
    nodes: usize,
    lite: bool,
}
fn node(
    ctx: &mut Context,
    list: &Headers,
    bs: usize,
    be: usize,
    depth: usize,
    h: &mut Host,
) -> Result<Node> {
    h.charge(be.saturating_sub(bs))?;
    ctx.nodes += 1;
    let ct = params(header_get(list, "content-type"), h)?;
    let mut kind = ct.value.clone();
    if index(&kind, 47, 0).is_none_or(|i| i == 0)
        || kind.iter().any(|c| ws(*c) || matches!(c, 34 | 60 | 62))
    {
        kind = t("text/plain")
    }
    let cd = params(header_get(list, "content-disposition"), h)?;
    let disposition = if eq(&cd.value, "attachment") {
        "attachment"
    } else if eq(&cd.value, "inline") {
        "inline"
    } else {
        ""
    };
    let filename = if let Some(v) = cd.get_ext("filename") {
        v.to_vec()
    } else if let Some(v) = cd.get_plain("filename") {
        decode_words(v, h)?
    } else if let Some(v) = ct.get_ext("name") {
        v.to_vec()
    } else if let Some(v) = ct.get_plain("name") {
        decode_words(v, h)?
    } else {
        vec![]
    };
    let mut out = Node {
        kind,
        ct,
        cte: h.case(trim(header_get(list, "content-transfer-encoding")), false)?,
        disposition,
        filename: clean_filename(&filename),
        cid: h.decode8(&strip_angles(header_get(list, "content-id")))?,
        bs,
        be,
        kids: None,
    };
    if !starts(&out.kind, "multipart/") {
        return Ok(out);
    }
    let boundary = out
        .ct
        .get_plain("boundary")
        .or_else(|| out.ct.get_ext("boundary"))
        .unwrap_or(&[]);
    if boundary.is_empty() || depth >= 50 {
        if boundary.is_empty() {
            out.kind = t("text/plain")
        }
        return Ok(out);
    }
    if boundary.len() > 16384 {
        return Err(());
    }
    let mut delimiter = t("--");
    delimiter.extend(boundary);
    let mut kids = vec![];
    let mut pos = bs;
    let mut part_start = None;
    while pos < be {
        // Charge prefix construction and every scanned unit, including rejected
        // overlapping hits. Search only this node's body, not later siblings.
        h.charge(delimiter.len())?;
        let Some(idx) = find(&ctx.raw[..be], &delimiter, pos) else {
            h.charge(be - pos)?;
            break;
        };
        h.charge(idx - pos + delimiter.len())?;
        if idx != bs && ctx.raw[idx - 1] != 10 {
            pos = idx + 1;
            continue;
        }
        let mut j = idx + delimiter.len();
        let close = j + 2 <= be && at(ctx.raw, j) == 45 && at(ctx.raw, j + 1) == 45;
        if close {
            j += 2
        }
        let mut k = j;
        while k < be && matches!(ctx.raw[k], 32 | 9 | 13) {
            k += 1
        }
        if k < be && ctx.raw[k] != 10 {
            pos = idx + 1;
            continue;
        }
        if let Some(st) = part_start {
            let mut pe = idx;
            if pe > st && ctx.raw[pe - 1] == 10 {
                pe -= 1;
                if pe > st && ctx.raw[pe - 1] == 13 {
                    pe -= 1
                }
            }
            let (list, body) = header_block(ctx.raw, st, pe, false, h)?;
            kids.push(node(ctx, &list, body, pe, depth + 1, h)?)
        }
        part_start = None;
        if close || ctx.nodes >= 20000 {
            break;
        }
        let st = if k < be { k + 1 } else { be };
        part_start = Some(st);
        pos = st;
    }
    if let Some(st) = part_start {
        let (list, body) = header_block(ctx.raw, st, be, false, h)?;
        kids.push(node(ctx, &list, body, be, depth + 1, h)?)
    }
    if kids.is_empty() {
        out.kind = t("text/plain")
    } else {
        out.kids = Some(kids)
    }
    Ok(out)
}
fn unqp(s: &[u16]) -> Vec<u8> {
    let mut out = vec![0; s.len()];
    let (mut n, mut keep, mut i) = (0, 0, 0);
    while i < s.len() {
        let c = s[i];
        match c {
            61 => {
                if i + 2 < s.len() {
                    if let (Some(a), Some(b)) = (hex(s[i + 1]), hex(s[i + 2])) {
                        out[n] = a * 16 + b;
                        n += 1;
                        keep = n;
                        i += 3;
                        continue;
                    }
                }
                let mut j = i + 1;
                while j < s.len() && matches!(s[j], 32 | 9) {
                    j += 1
                }
                if j >= s.len() {
                    break;
                }
                if s[j] == 13 && at(s, j + 1) == 10 {
                    i = j + 2;
                    continue;
                }
                if matches!(s[j], 10 | 13) {
                    i = j + 1;
                    continue;
                }
                out[n] = 61;
                n += 1;
                keep = n
            }
            32 | 9 | 13 => {
                out[n] = c as u8;
                n += 1
            }
            10 => {
                let cr = n > keep && out[n - 1] == 13;
                n = keep;
                if cr {
                    out[n] = 13;
                    n += 1
                }
                out[n] = 10;
                n += 1;
                keep = n
            }
            _ => {
                out[n] = c as u8;
                n += 1;
                keep = n
            }
        }
        i += 1;
    }
    out.truncate(n);
    out
}
fn leaf_bytes(ctx: &Context, n: &Node, top: bool) -> Vec<u8> {
    let mut end = n.be;
    if top && end > n.bs && ctx.raw[end - 1] == 10 {
        end -= 1;
        if end > n.bs && ctx.raw[end - 1] == 13 {
            end -= 1
        }
    }
    let source = &ctx.raw[n.bs..end];
    if eq(&n.cte, "base64") {
        unbase64(source)
    } else if eq(&n.cte, "quoted-printable") {
        unqp(source)
    } else {
        bytes(source)
    }
}
fn leaf_text(ctx: &Context, n: &Node, top: bool, h: &mut Host) -> Result<Text> {
    let decoded = h.decode(&leaf_bytes(ctx, n, top), n.ct.get("charset"))?;
    let mut out = vec![];
    for (i, c) in decoded.iter().enumerate() {
        if *c == 13 && at(&decoded, i + 1) == 10 {
            continue;
        }
        out.push(*c)
    }
    Ok(out)
}
#[derive(Default)]
struct Sink {
    calendar: Vec<Value>,
    attachments: Vec<Value>,
    inline: Vec<Value>,
}
fn join(a: Option<Text>, b: Option<Text>) -> Option<Text> {
    match (a, b) {
        (a, None) => a,
        (None, b) => b,
        (Some(mut a), Some(b)) => {
            a.push(10);
            a.extend(b);
            Some(a)
        }
    }
}
fn walk(
    ctx: &Context,
    n: &Node,
    related: bool,
    top: bool,
    sink: &mut Sink,
    h: &mut Host,
) -> Result<(Option<Text>, Option<Text>)> {
    if let Some(kids) = &n.kids {
        let alt = eq(&n.kind, "multipart/alternative");
        let rel = related || eq(&n.kind, "multipart/related");
        let (mut txt, mut html) = (None, None);
        for kid in kids {
            let (a, b) = walk(ctx, kid, rel, false, sink, h)?;
            if alt {
                if a.is_some() {
                    txt = a
                }
                if b.is_some() {
                    html = b
                }
            } else {
                txt = join(txt, a);
                html = join(html, b)
            }
        }
        return Ok((txt, html));
    }
    let as_body = top || (n.disposition != "attachment" && n.filename.is_empty());
    if eq(&n.kind, "text/plain") && as_body {
        return Ok((Some(leaf_text(ctx, n, top, h)?), None));
    }
    if eq(&n.kind, "text/html") && as_body {
        return Ok((None, Some(leaf_text(ctx, n, top, h)?)));
    }
    if eq(&n.kind, "text/calendar") || eq(&n.kind, "application/ics") {
        let method = param_text(&n.ct, "method", h)?;
        sink.calendar.push(json!({"method":wire(&h.case(&method,true)?),"text":wire(&if ctx.lite{vec![]}else{leaf_text(ctx,n,top,h)?})}));
        if eq(&n.kind, "text/calendar") && n.disposition != "attachment" {
            return Ok((None, None));
        }
    }
    let part = json!({"type":wire(&n.kind),"params":params_record(&n.ct,h)?,"disposition":n.disposition,"filename":wire(&n.filename),"cid":wire(&n.cid),"bytes":wire(&if ctx.lite{vec![]}else{bin(&leaf_bytes(ctx,n,top))})});
    if related && !n.cid.is_empty() && n.disposition != "attachment" {
        sink.inline.push(part)
    } else {
        sink.attachments.push(part)
    }
    Ok((None, None))
}
fn digits(s: &[u16]) -> Option<i64> {
    if s.is_empty() || s.len() > 6 || s.iter().any(|c| !(48..=57).contains(c)) {
        None
    } else {
        Some(s.iter().fold(0, |n, c| n * 10 + (*c - 48) as i64))
    }
}
fn zone(tok: &[u16]) -> Option<i64> {
    let sign = if at(tok, 0) == 45 { -1 } else { 1 };
    let mut body = slice(tok, 1, tok.len()).to_vec();
    if let Some(i) = index(&body, 58, 0) {
        body.remove(i);
    }
    let v = digits(&body)?;
    if body.len() <= 2 {
        Some(sign * v * 60)
    } else if body.len() == 4 {
        Some(sign * ((v / 100) * 60 + v % 100))
    } else {
        None
    }
}
fn civil_days(mut year: i64, month: i64, day: i64) -> i64 {
    year -= i64::from(month <= 2);
    let era = year.div_euclid(400);
    let yoe = year - era * 400;
    let shifted = month + if month > 2 { -3 } else { 9 };
    let doy = (153 * shifted + 2) / 5 + day - 1;
    era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719468
}
fn date(v: &[u16], h: &mut Host) -> Result<Value> {
    let s = trim(slice(v, 0, 200));
    if s.len() >= 11
        && [0, 1, 2, 3, 5, 6, 8, 9]
            .iter()
            .all(|i| (48..=57).contains(&s[*i]))
        && s[4] == 45
        && s[7] == 45
        && matches!(s[10], 84 | 32)
    {
        let mut value = s.to_vec();
        if let Some(i) = index(&value, 32, 0) {
            value[i] = 84
        }
        return h.primitive("dateParse", json!({"text":wire(&value)}), Value::Null);
    }
    let mut cleaned = vec![];
    let mut depth = 0;
    for c in s {
        if *c == 40 {
            depth += 1
        } else if *c == 41 {
            if depth > 0 {
                depth -= 1
            }
        } else if depth == 0 {
            cleaned.push(if *c == 44 { 32 } else { *c })
        }
    }
    let (mut day, mut mon, mut year, mut hh, mut mm, mut ss, mut offset) = (-1, -1, -1, 0, 0, 0, 0);
    let mut got_time = false;
    for token in cleaned.split(|c| ws(*c)).filter(|s| !s.is_empty()) {
        let mut tok = token;
        if matches!(tok[0], 43 | 45) {
            if let Some(z) = zone(tok) {
                offset = z
            }
            continue;
        }
        if let Some(colon) = index(tok, 58, 0).filter(|i| *i > 0) {
            if let Some(cut) = index(tok, 43, colon)
                .or_else(|| index(tok, 45, colon))
                .filter(|i| *i > 0)
            {
                if let Some(z) = zone(&tok[cut..]) {
                    offset = z
                }
                tok = &tok[..cut]
            }
            let parts = tok.split(|c| *c == 58).collect::<Vec<_>>();
            if parts.len() < 2 {
                return Ok(Value::Null);
            }
            let (Some(a), Some(b), Some(c)) = (
                digits(parts[0]),
                digits(parts[1]),
                if parts.len() > 2 {
                    digits(parts[2])
                } else {
                    Some(0)
                },
            ) else {
                return Ok(Value::Null);
            };
            hh = a;
            mm = b;
            ss = c;
            got_time = true;
            continue;
        }
        if let Some(num) = digits(tok) {
            if day < 0 {
                day = num
            } else if year < 0 {
                year = if tok.len() <= 2 {
                    if num < 50 {
                        2000 + num
                    } else {
                        1900 + num
                    }
                } else if tok.len() == 3 {
                    1900 + num
                } else {
                    num
                }
            }
            continue;
        }
        let low = h.case(tok, false)?;
        if mon < 0 && low.len() >= 3 {
            if let Some(m) = find(&t("janfebmaraprmayjunjulaugsepoctnovdec"), &low[..3], 0)
                .filter(|m| m % 3 == 0)
            {
                mon = (m / 3) as i64;
                continue;
            }
        }
        if got_time {
            offset = match ascii(&low).as_deref() {
                Some("est") => -300,
                Some("edt") => -240,
                Some("cst") => -360,
                Some("cdt") => -300,
                Some("mst") => -420,
                Some("mdt") => -360,
                Some("pst") => -480,
                Some("pdt") => -420,
                _ => 0,
            };
        }
    }
    if !(1..=31).contains(&day)
        || mon < 0
        || !(0..=9999).contains(&year)
        || hh > 23
        || mm > 59
        || ss > 60
    {
        return Ok(Value::Null);
    }
    Ok(json!(
        civil_days(year, mon + 1, day) * 86400000 + (hh * 3600 + mm * 60 + ss) * 1000
            - offset * 60000
    ))
}
fn ids(v: &[u16], h: &mut Host) -> Result<Vec<Text>> {
    let mut out = vec![];
    let mut i = 0;
    while out.len() < 1000 {
        let Some(a) = index(v, 60, i) else { break };
        let Some(b) = index(v, 62, a + 1) else { break };
        let id = h.decode8(&strip_space(&v[a + 1..b]))?;
        if !id.is_empty() {
            out.push(id)
        }
        i = b + 1
    }
    if out.is_empty() && index(v, 60, 0).is_none() {
        for tok in trim(v)
            .split(|c| ws(*c))
            .filter(|s| !s.is_empty())
            .take(1000)
        {
            out.push(h.decode8(tok)?)
        }
    }
    Ok(out)
}
pub(super) fn message(raw: &[u16], lite: bool, h: &mut Host) -> Result<Value> {
    let (list, body) = header_block(raw, 0, raw.len(), true, h)?;
    let mut ctx = Context {
        raw,
        nodes: 0,
        lite,
    };
    let root = node(&mut ctx, &list, body, raw.len(), 0, h)?;
    let mut sink = Sink::default();
    let (txt, html) = walk(&ctx, &root, false, true, &mut sink, h)?;
    let message_ids = ids(header_get(&list, "message-id"), h)?;
    let reply_ids = ids(header_get(&list, "in-reply-to"), h)?;
    let mut headers = vec![];
    for (name, value) in &list {
        headers.push(json!([wire(name), wire(&h.decode8(value)?)]))
    }
    let mut out = json!({"headers":headers});
    for (key, name) in [
        ("from", "from"),
        ("to", "to"),
        ("cc", "cc"),
        ("bcc", "bcc"),
        ("replyTo", "reply-to"),
    ] {
        out[key] = addresses(&header_all(&list, name), h)?
    }
    out["subject"] = wire(&tidy(&decode_words(header_get(&list, "subject"), h)?));
    let date_header = header_get(&list, "date");
    out["date"] = if date_header.is_empty() {
        Value::Null
    } else {
        date(date_header, h)?
    };
    out["messageId"] = wire(message_ids.first().map_or(&[], Vec::as_slice));
    out["inReplyTo"] = wire(reply_ids.first().map_or(&[], Vec::as_slice));
    out["references"] = json!(ids(header_get(&list, "references"), h)?
        .iter()
        .map(|v| wire(v))
        .collect::<Vec<_>>());
    out["text"] = wire(&txt.unwrap_or_default());
    out["html"] = wire(&html.unwrap_or_default());
    out["calendar"] = json!(sink.calendar);
    out["attachments"] = json!(sink.attachments);
    out["inline"] = json!(sink.inline);
    Ok(out)
}
fn clip(s: &[u16], max: usize) -> Text {
    let s = tidy(s);
    if s.len() <= max {
        return s;
    }
    let e = if (0xd800..=0xdbff).contains(&s[max - 1]) {
        max - 1
    } else {
        max
    };
    trim(&s[..e]).to_vec()
}
fn html_text(html: &[u16], want: usize, h: &mut Host) -> Result<Text> {
    let n = html.len().min(262144);
    let source = &html[..n];
    let low = h.case(source, false)?;
    let (mut out, mut i) = (vec![], 0);
    let mut space = true;
    fn put(out: &mut Text, space: &mut bool, s: &[u16]) {
        for c in s {
            if *c <= 32 || *c == 160 {
                if !*space {
                    out.push(32);
                    *space = true
                }
            } else {
                out.push(*c);
                *space = false
            }
        }
    }
    while i < n && out.len() < want {
        match source[i] {
            60 => {
                if starts(&source[i..], "<!--") {
                    i = find(source, &t("-->"), i + 4).map_or(n, |e| e + 3);
                    continue;
                }
                let mut k = i + 1;
                let closing = at(source, k) == 47;
                if closing {
                    k += 1
                }
                let ns = k;
                while k < n && k - ns < 16 {
                    let c = at(&low, k);
                    if !((97..=122).contains(&c) || ((48..=57).contains(&c) && k > ns)) {
                        break;
                    }
                    k += 1
                }
                if k == ns && !matches!(at(source, i + 1), 33 | 63) {
                    put(&mut out, &mut space, &[60]);
                    i += 1;
                    continue;
                }
                let name = slice(&low, ns, k);
                let mut quote = 0;
                while k < n {
                    let c = source[k];
                    if quote != 0 {
                        if c == quote {
                            quote = 0
                        }
                    } else if matches!(c, 34 | 39) {
                        quote = c
                    } else if c == 62 {
                        break;
                    }
                    k += 1
                }
                i = k + 1;
                if !closing
                    && [
                        "script", "style", "title", "head", "textarea", "noscript", "template",
                    ]
                    .iter()
                    .any(|n| eq(name, n))
                {
                    let mut close = t("</");
                    close.extend(name);
                    i = find(&low, &close, i).unwrap_or(n)
                }
                put(&mut out, &mut space, &[32]);
            }
            38 => {
                if let Some(semi) =
                    index(source, 59, i + 1).filter(|semi| *semi > i + 1 && *semi - i <= 10)
                {
                    let ent = &source[i + 1..semi];
                    let mut rep = None;
                    if at(ent, 0) == 35 {
                        let hexed = at(ent, 1) | 32 == 120;
                        let st = if hexed { 2 } else { 1 };
                        let mut cp = 0u32;
                        let mut good = ent.len() > st;
                        for c in &ent[st.min(ent.len())..] {
                            let d = if hexed {
                                hex(*c)
                            } else if (48..=57).contains(c) {
                                Some((*c - 48) as u8)
                            } else {
                                None
                            };
                            if let Some(d) = d {
                                cp = cp
                                    .saturating_mul(if hexed { 16 } else { 10 })
                                    .saturating_add(d as u32)
                            } else {
                                good = false;
                                break;
                            }
                        }
                        if good && cp > 0 {
                            rep = char::from_u32(cp).map(|c| c.encode_utf16(&mut [0; 2]).to_vec())
                        }
                    } else {
                        rep = match ascii(ent).as_deref() {
                            Some("amp") => Some(t("&")),
                            Some("lt") => Some(t("<")),
                            Some("gt") => Some(t(">")),
                            Some("quot") => Some(t("\"")),
                            Some("apos") => Some(t("'")),
                            Some("nbsp") => Some(t(" ")),
                            Some("ndash") => Some(t("–")),
                            Some("mdash") => Some(t("—")),
                            Some("hellip") => Some(t("…")),
                            Some("copy") => Some(t("©")),
                            Some("lsquo") => Some(t("‘")),
                            Some("rsquo") => Some(t("’")),
                            Some("ldquo") => Some(t("“")),
                            Some("rdquo") => Some(t("”")),
                            _ => None,
                        }
                    }
                    if let Some(rep) = rep {
                        put(&mut out, &mut space, &rep);
                        i = semi + 1;
                        continue;
                    }
                }
                put(&mut out, &mut space, &[38]);
                i += 1;
            }
            _ => {
                let mut end = i + 1;
                while end < n && end - i < 512 && !matches!(source[end], 60 | 38) {
                    end += 1
                }
                put(&mut out, &mut space, &source[i..end]);
                i = end
            }
        }
    }
    Ok(out)
}
pub(super) fn summary(raw: &[u16], h: &mut Host) -> Result<Value> {
    let p = message(raw, true, h)?;
    let from = p["from"].as_array().ok_or(())?;
    let to = p["to"].as_array().ok_or(())?;
    let mut refs = p["references"].as_array().ok_or(())?.clone();
    let reply = text(&p["inReplyTo"])?;
    if !reply.is_empty() {
        refs.push(wire(&reply))
    }
    let mut seen = std::collections::BTreeSet::new();
    refs.retain(|v| text(v).is_ok_and(|s| !s.is_empty() && seen.insert(s)));
    let txt = text(&p["text"])?;
    let snippet = if !trim(&txt).is_empty() {
        clip(slice(&txt, 0, 4096), 140)
    } else {
        clip(&html_text(&text(&p["html"])?, 280, h)?, 140)
    };
    Ok(
        json!({"from":from.first().map_or(json!(""),|v|v["addr"].clone()),"fromName":from.first().map_or(json!(""),|v|v["name"].clone()),"to":to.iter().map(|v|v["addr"].clone()).collect::<Vec<_>>(),"subject":p["subject"],"date":p["date"].as_f64().unwrap_or(0.0),"snippet":wire(&snippet),"msgid":p["messageId"],"refs":refs,"att":p["attachments"].as_array().ok_or(())?.len(),"cal":!p["calendar"].as_array().ok_or(())?.is_empty()}),
    )
}
pub(super) fn looks_mbox(raw: &[u16]) -> bool {
    let mut i = 0;
    while i < raw.len() && matches!(raw[i], 10 | 13) {
        i += 1
    }
    if !starts(slice(raw, i, raw.len()), "From ") {
        return false;
    }
    let Some(e) = index(raw, 10, i) else {
        return false;
    };
    let le = index(raw, 10, e + 1).unwrap_or(raw.len()).min(e + 2000);
    index(raw, 58, e + 1)
        .is_some_and(|colon| colon > e + 1 && colon < le && valid_name(raw, e + 1, colon))
}
pub(super) fn split_mbox(raw: &[u16]) -> Vec<Text> {
    let mut out = vec![];
    let mut chunks = vec![];
    let (mut seg, mut pos) = (0, 0);
    let (mut prev_blank, mut found, mut any) = (true, false, false);
    let mut blank_start = None;
    fn close(
        raw: &[u16],
        chunks: &mut Text,
        seg: usize,
        end: usize,
        any: bool,
        out: &mut Vec<Text>,
    ) {
        if end > seg {
            chunks.extend(slice(raw, seg, end))
        }
        if any && !chunks.is_empty() {
            out.push(std::mem::take(chunks))
        } else {
            chunks.clear()
        }
    }
    while pos < raw.len() {
        let eol = index(raw, 10, pos).unwrap_or(raw.len());
        let next = if eol < raw.len() { eol + 1 } else { raw.len() };
        let le = if eol > pos && raw[eol - 1] == 13 {
            eol - 1
        } else {
            eol
        };
        if raw[pos] == 70 && prev_blank && starts(&raw[pos..], "From ") {
            close(
                raw,
                &mut chunks,
                seg,
                blank_start.filter(|b| *b >= seg).unwrap_or(pos),
                any,
                &mut out,
            );
            any = false;
            found = true;
            seg = next;
            prev_blank = false;
            blank_start = None;
            pos = next;
            continue;
        }
        if raw[pos] == 62 {
            let mut k = pos + 1;
            while k < le && raw[k] == 62 {
                k += 1
            }
            if starts(slice(raw, k, raw.len()), "From ") {
                if pos > seg {
                    chunks.extend(&raw[seg..pos])
                }
                seg = pos + 1
            }
        }
        if le == pos {
            prev_blank = true;
            blank_start = Some(pos)
        } else {
            prev_blank = false;
            blank_start = None;
            any = true
        }
        pos = next;
    }
    if !found {
        return if is_blank(raw) {
            vec![]
        } else {
            vec![raw.to_vec()]
        };
    }
    close(
        raw,
        &mut chunks,
        seg,
        blank_start.filter(|b| *b >= seg).unwrap_or(raw.len()),
        any,
        &mut out,
    );
    out
}
