// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
use super::*;
pub(super) fn decode_words(s: &[u16], h: &mut Host) -> Result<Text> {
    h.charge(s.len())?;
    if find(s, &t("=?"), 0).is_none() {
        return h.decode8(s);
    }
    let (mut out, mut pending) = (Text::new(), Vec::<u8>::new());
    let mut pending_cs = Text::new();
    let (mut lit, mut i, mut end_cache, mut ws_cache) = (0, 0, None, None);
    let mut after = false;
    while let Some(a) = find(s, &t("=?"), i) {
        let mut p = a + 2;
        let limit = s.len().min(p + 64);
        while p < limit {
            let c = s[p];
            if c == 63 || c <= 32 || c > 126 {
                break;
            }
            p += 1
        }
        if p == a + 2 || at(s, p) != 63 {
            i = a + 2;
            continue;
        }
        let enc = at(s, p + 1) | 32;
        if !matches!(enc, 98 | 113) || at(s, p + 2) != 63 {
            i = a + 2;
            continue;
        }
        let ps = p + 3;
        let e = match end_cache
            .filter(|e| *e >= ps)
            .or_else(|| find(s, &t("?="), ps))
        {
            Some(e) => e,
            None => break,
        };
        end_cache = Some(e);
        let mut w = ws_cache.unwrap_or(0);
        if w < ps {
            w = ps;
            while w < e && !matches!(s[w], 32 | 9) {
                w += 1
            }
            ws_cache = Some(w)
        }
        if w < e {
            i = a + 2;
            continue;
        }
        let gap = slice(s, lit, a);
        if !(after && is_blank(gap)) {
            if !pending.is_empty() {
                out.extend(h.decode(&pending, &pending_cs)?);
                pending.clear()
            }
            out.extend(h.decode8(gap)?)
        }
        let mut cs = h.case(slice(s, a + 2, p), false)?;
        if let Some(star) = index(&cs, 42, 0) {
            cs.truncate(star)
        }
        let decoded = if enc == 98 {
            unbase64(slice(s, ps, e))
        } else {
            q_word(slice(s, ps, e))
        };
        if !pending.is_empty() && cs != pending_cs {
            out.extend(h.decode(&pending, &pending_cs)?);
            pending.clear()
        }
        pending_cs = cs;
        pending.extend(decoded);
        after = true;
        i = e + 2;
        lit = i;
    }
    if !pending.is_empty() {
        out.extend(h.decode(&pending, &pending_cs)?)
    }
    out.extend(h.decode8(slice(s, lit, s.len()))?);
    Ok(out)
}
fn q_word(s: &[u16]) -> Vec<u8> {
    let mut out = vec![];
    let mut i = 0;
    while i < s.len() {
        let c = s[i];
        if c == 95 {
            out.push(32)
        } else if c == 61 && i + 2 < s.len() && hex(s[i + 1]).is_some() && hex(s[i + 2]).is_some() {
            out.push(hex(s[i + 1]).unwrap() * 16 + hex(s[i + 2]).unwrap());
            i += 2
        } else {
            out.push(c as u8)
        }
        i += 1
    }
    out
}
fn atom_end(c: u16) -> bool {
    matches!(c, 32 | 9 | 13 | 10 | 34 | 40 | 41 | 44 | 58 | 59 | 60 | 62)
}
pub(super) fn strip_space(s: &[u16]) -> Text {
    s.iter().copied().filter(|c| *c > 32 && *c != 127).collect()
}
fn address_finish(
    out: &mut Vec<Value>,
    phrase: &mut Text,
    bare: &mut Text,
    comment: &mut Text,
    angle: &mut Option<Text>,
    h: &mut Host,
) -> Result<()> {
    let addr = strip_space(angle.as_deref().unwrap_or(bare));
    let name = if angle.is_some() && !phrase.is_empty() {
        &*phrase
    } else {
        &*comment
    };
    if !addr.is_empty() {
        let decoded_name = decode_words(name, h)?;
        let decoded_addr = h.decode8(&addr)?;
        out.push(
            json!({"name":wire(&tidy(&decoded_name)),"addr":wire(&h.case(&decoded_addr,false)?)}),
        )
    }
    phrase.clear();
    bare.clear();
    comment.clear();
    *angle = None;
    Ok(())
}
pub(super) fn addresses(s: &[u16], h: &mut Host) -> Result<Value> {
    h.charge(s.len())?;
    let mut out = vec![];
    let (mut phrase, mut bare, mut comment) = (vec![], vec![], vec![]);
    let mut angle = None;
    let mut i = 0;
    while i < s.len() {
        let c = s[i];
        match c {
            32 | 9 | 13 | 10 => i += 1,
            34 => {
                i += 1;
                let mut buf = vec![];
                while i < s.len() && s[i] != 34 {
                    if s[i] == 92 && i + 1 < s.len() {
                        i += 1
                    }
                    buf.push(s[i]);
                    i += 1
                }
                i += 1;
                if !phrase.is_empty() {
                    phrase.push(32)
                }
                phrase.extend(&buf);
                bare.extend(buf)
            }
            40 => {
                let mut depth = 1usize;
                i += 1;
                let start = i;
                while i < s.len() && depth > 0 {
                    let c = s[i];
                    if c == 92 {
                        i += 1
                    } else if c == 40 {
                        depth += 1
                    } else if c == 41 {
                        depth -= 1
                    }
                    i += 1
                }
                comment = slice(s, start, if depth == 0 { i - 1 } else { i }).to_vec()
            }
            60 => {
                let e = index(s, 62, i + 1).unwrap_or(s.len());
                let mut a = slice(s, i + 1, e);
                if at(a, 0) == 64 {
                    if let Some(colon) = index(a, 58, 0) {
                        a = &a[colon + 1..]
                    }
                }
                if angle.is_none() {
                    angle = Some(a.to_vec())
                }
                i = e + 1
            }
            44 | 59 => {
                address_finish(
                    &mut out,
                    &mut phrase,
                    &mut bare,
                    &mut comment,
                    &mut angle,
                    h,
                )?;
                i += 1
            }
            58 => {
                phrase.clear();
                bare.clear();
                comment.clear();
                angle = None;
                i += 1
            }
            41 | 62 => i += 1,
            _ => {
                let st = i;
                while i < s.len() && !atom_end(s[i]) {
                    i += 1
                }
                if !phrase.is_empty() {
                    phrase.push(32)
                }
                phrase.extend(&s[st..i]);
                bare.extend(&s[st..i])
            }
        }
    }
    address_finish(
        &mut out,
        &mut phrase,
        &mut bare,
        &mut comment,
        &mut angle,
        h,
    )?;
    Ok(json!(out))
}
pub(super) type Headers = Vec<(Text, Text)>;
pub(super) fn valid_name(raw: &[u16], start: usize, colon: usize) -> bool {
    let mut e = colon;
    while e > start && matches!(raw[e - 1], 32 | 9) {
        e -= 1
    }
    e > start && e - start <= 256 && raw[start..e].iter().all(|c| (33..=126).contains(c))
}
pub(super) fn header_block(
    raw: &[u16],
    start: usize,
    end: usize,
    top: bool,
    h: &mut Host,
) -> Result<(Headers, usize)> {
    let mut list = vec![];
    let mut pos = start;
    if top {
        loop {
            if pos < end && raw[pos] == 10 {
                pos += 1
            } else if pos + 1 < end && raw[pos] == 13 && raw[pos + 1] == 10 {
                pos += 2
            } else {
                break;
            }
        }
        if starts(slice(raw, pos, end), "From ") {
            pos = index(raw, 10, pos)
                .filter(|e| *e < end)
                .map_or(end, |e| e + 1)
        }
    }
    let first = pos;
    let mut have = false;
    let (mut name, mut val) = (vec![], vec![]);
    while pos < end {
        let eol = index(raw, 10, pos).filter(|e| *e <= end).unwrap_or(end);
        let le = if eol > pos && raw[eol - 1] == 13 {
            eol - 1
        } else {
            eol
        };
        let next = if eol < end { eol + 1 } else { end };
        if le == pos {
            if have {
                list.push((name, trim(&val).to_vec()))
            }
            return Ok((list, next));
        }
        if matches!(raw[pos], 32 | 9) {
            if !have {
                return Ok((list, first));
            }
            val.extend(&raw[pos..le]);
            pos = next;
            continue;
        }
        let colon = index(raw, 58, pos).filter(|c| *c < le && valid_name(raw, pos, *c));
        let Some(colon) = colon else {
            if have {
                list.push((name, trim(&val).to_vec()))
            }
            let body = if list.is_empty() { first } else { pos };
            return Ok((list, body));
        };
        // Count structures before retaining another name/value pair. A short
        // source can contain millions of empty headers even below text limits.
        h.headers += 1;
        h.charge(1)?;
        if h.headers > 20000 {
            h.failed = true;
            return Err(());
        }
        if have {
            list.push((name, trim(&val).to_vec()))
        }
        name = trim(&raw[pos..colon]).to_vec();
        val = raw[colon + 1..le].to_vec();
        have = true;
        pos = next;
    }
    if have {
        list.push((name, trim(&val).to_vec()))
    }
    Ok((list, end))
}
fn header_is(name: &[u16], lower: &str) -> bool {
    name.len() == lower.len()
        && name
            .iter()
            .zip(lower.bytes())
            .all(|(a, b)| *a < 128 && (*a as u8).to_ascii_lowercase() == b)
}
pub(super) fn header_get<'a>(list: &'a Headers, lower: &str) -> &'a [u16] {
    list.iter()
        .find(|(name, _)| header_is(name, lower))
        .map_or(&[], |(_, v)| v)
}
pub(super) fn header_all(list: &Headers, lower: &str) -> Text {
    let mut out = vec![];
    for (name, v) in list {
        if header_is(name, lower) {
            if !out.is_empty() {
                out.extend(t(", "))
            }
            out.extend(v)
        }
    }
    out
}
#[derive(Default)]
pub(super) struct Params {
    pub value: Text,
    pub plain: Vec<(Text, Text)>,
    pub ext: Vec<(Text, Text)>,
}
impl Params {
    pub fn get_plain(&self, key: &str) -> Option<&[u16]> {
        self.plain
            .iter()
            .find(|(k, _)| eq(k, key))
            .map(|(_, v)| v.as_slice())
    }
    pub fn get_ext(&self, key: &str) -> Option<&[u16]> {
        self.ext
            .iter()
            .find(|(k, _)| eq(k, key))
            .map(|(_, v)| v.as_slice())
    }
    pub fn get(&self, key: &str) -> &[u16] {
        self.get_ext(key)
            .or_else(|| self.get_plain(key))
            .unwrap_or(&[])
    }
}
fn pct_decode(s: &[u16]) -> Text {
    let mut out = vec![];
    let mut i = 0;
    while i < s.len() {
        if s[i] == 37 && i + 2 < s.len() && hex(s[i + 1]).is_some() && hex(s[i + 2]).is_some() {
            out.push((hex(s[i + 1]).unwrap() * 16 + hex(s[i + 2]).unwrap()) as u16);
            i += 3
        } else {
            out.push(s[i]);
            i += 1
        }
    }
    out
}
pub(super) fn params(v: &[u16], h: &mut Host) -> Result<Params> {
    h.charge(v.len())?;
    let mut i = index(v, 59, 0).unwrap_or(v.len());
    let mut p = Params {
        value: h.case(trim(&v[..i]), false)?,
        ..Params::default()
    };
    type Sections = Vec<(Text, Vec<(usize, bool, Text)>)>;
    let mut sections: Sections = vec![];
    let mut count = 0;
    while i < v.len() {
        if matches!(v[i], 59 | 32 | 9) {
            i += 1;
            continue;
        }
        let ns = i;
        while i < v.len() && !matches!(v[i], 61 | 59) {
            i += 1
        }
        let name = h.case(trim(&v[ns..i]), false)?;
        if i >= v.len() || v[i] == 59 {
            continue;
        }
        i += 1;
        while i < v.len() && matches!(v[i], 32 | 9) {
            i += 1
        }
        let mut val = vec![];
        if at(v, i) == 34 {
            i += 1;
            while i < v.len() && v[i] != 34 {
                if v[i] == 92 && i + 1 < v.len() {
                    i += 1
                }
                val.push(v[i]);
                i += 1
            }
            while i < v.len() && v[i] != 59 {
                i += 1
            }
        } else {
            let vs = i;
            while i < v.len() && v[i] != 59 {
                i += 1
            }
            val = trim(&v[vs..i]).to_vec()
        }
        if name.is_empty() {
            continue;
        }
        count += 1;
        if count > 512 {
            continue;
        }
        let Some(star) = index(&name, 42, 0) else {
            if !p.plain.iter().any(|(k, _)| *k == name) {
                p.plain.push((name, val))
            }
            continue;
        };
        let base = &name[..star];
        let rest = &name[star + 1..];
        let enc = rest.is_empty() || rest.last() == Some(&42);
        let digits = if rest.last() == Some(&42) {
            &rest[..rest.len() - 1]
        } else {
            rest
        };
        if base.is_empty() || digits.len() > 4 || digits.iter().any(|c| !(48..=57).contains(c)) {
            continue;
        }
        let idx = digits.iter().fold(0, |n, c| n * 10 + (*c - 48) as usize);
        let list = match sections.iter().position(|(k, _)| k == base) {
            Some(at) => &mut sections[at].1,
            None => {
                sections.push((base.to_vec(), vec![]));
                &mut sections.last_mut().unwrap().1
            }
        };
        list.push((idx, enc, val));
    }
    for (base, mut list) in sections {
        list.sort_by_key(|(i, _, _)| *i);
        let (mut charset, mut data) = (vec![], vec![]);
        let mut encoded = false;
        for (k, (_, enc, mut val)) in list.into_iter().enumerate() {
            if enc {
                encoded = true;
                if k == 0 {
                    if let Some(q1) = index(&val, 39, 0) {
                        if let Some(q2) = index(&val, 39, q1 + 1) {
                            charset = val[..q1].to_vec();
                            val = val[q2 + 1..].to_vec()
                        }
                    }
                }
                val = pct_decode(&val)
            }
            data.extend(val)
        }
        if charset.is_empty() {
            charset = t("utf-8")
        }
        let decoded = if encoded {
            h.decode(&bytes(&data), &charset)?
        } else {
            decode_words(&data, h)?
        };
        p.ext.push((base, decoded));
    }
    Ok(p)
}
pub(super) fn param_text(p: &Params, key: &str, h: &mut Host) -> Result<Text> {
    if let Some(v) = p.get_ext(key) {
        Ok(v.to_vec())
    } else {
        h.decode8(p.get_plain(key).unwrap_or(&[]))
    }
}
pub(super) fn params_record(p: &Params, h: &mut Host) -> Result<Value> {
    let mut out = serde_json::Map::new();
    for (k, v) in p.ext.iter().chain(&p.plain) {
        if eq(k, "__proto__") {
            continue;
        }
        let key = String::from_utf16(k).map_err(|_| ())?;
        if out.contains_key(&key) {
            continue;
        }
        let value = if p.ext.iter().any(|(e, _)| e == k) || eq(k, "boundary") {
            v.clone()
        } else if eq(k, "name") || eq(k, "filename") {
            decode_words(v, h)?
        } else {
            h.decode8(v)?
        };
        out.insert(key, wire(&value));
    }
    Ok(Value::Object(out))
}
pub(super) fn clean_filename(s: &[u16]) -> Text {
    trim(
        &s.iter()
            .copied()
            .filter(|c| *c >= 32 && *c != 127 && *c != 47 && *c != 92)
            .collect::<Vec<_>>(),
    )
    .to_vec()
}
pub(super) fn strip_angles(s: &[u16]) -> Text {
    let s = trim(s);
    if let Some(a) = index(s, 60, 0) {
        strip_space(&s[a + 1..index(s, 62, a + 1).unwrap_or(s.len())])
    } else {
        strip_space(s)
    }
}
