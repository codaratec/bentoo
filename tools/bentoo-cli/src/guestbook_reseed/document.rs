// SPDX-License-Identifier: MIT
use super::*;
use regex::Regex;

const OPEN: &str = "<script type=\"application/bento+json\" id=\"bento-doc\">";
const CLOSE: &str = concat!("</scr", "ipt>");
pub(super) fn app_hash(html: &str) -> Option<String> {
    let pattern =
        Regex::new(r#"type="bento/(?:deflate-b(?:64|86)|lzma-b91)"[^>]*>([^<]+)<"#).unwrap();
    let mut joined = String::new();
    let mut count = 0;
    for capture in pattern.captures_iter(html) {
        joined.push_str(&capture[1]);
        count += 1;
    }
    (count != 0).then(|| hash(joined))
}
pub(super) fn response_text(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    text.strip_prefix('\u{feff}').unwrap_or(&text).to_owned()
}
fn range(html: &str) -> io::Result<(usize, usize)> {
    let from = html
        .find(OPEN)
        .ok_or_else(|| invalid("no #bento-doc block"))?;
    let to = html[from + OPEN.len()..]
        .find(CLOSE)
        .ok_or_else(|| invalid("no #bento-doc closing tag"))?
        + from
        + OPEN.len()
        + CLOSE.len();
    Ok((from, to))
}
pub(super) fn extract(html: &str) -> io::Result<Value> {
    let (from, to) = range(html)?;
    serde_json::from_str(html[from + OPEN.len()..to - CLOSE.len()].trim_matches(source::js_space))
        .map_err(|_| invalid("document JSON exceeds reviewed syntax/structure/numeric admission"))
}
/// ECMAScript GetSubstitution with zero capture groups, exactly the original
/// guestbook-deck.mjs string replacement. `$1` etc. therefore remain literal.
fn substitution(replacement: &str, text: &str, from: usize, to: usize) -> io::Result<String> {
    let mut out = String::new();
    let mut chars = replacement.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '$' {
            match chars.peek() {
                Some('$') => {
                    chars.next();
                    out.push('$');
                }
                Some('&') => {
                    chars.next();
                    out.push_str(&text[from..to]);
                }
                Some('`') => {
                    chars.next();
                    out.push_str(&text[..from]);
                }
                Some('\'') => {
                    chars.next();
                    out.push_str(&text[to..]);
                }
                _ => out.push(c),
            }
        } else {
            out.push(c);
        }
        if out.len() > SHELL_LIMIT {
            return Err(invalid("original splice expansion exceeds shell budget"));
        }
    }
    Ok(out)
}
pub(super) fn splice_original(shell: &str, doc: &Value) -> io::Result<String> {
    let json = crate::release_artifacts::payload_json(doc)?.replace('<', "\\u003c");
    let replacement = format!("{OPEN}\n{json}\n{CLOSE}");
    let out = match range(shell) {
        Ok((from, to)) => {
            let replacement = substitution(&replacement, shell, from, to)?;
            let size = from
                .saturating_add(replacement.len())
                .saturating_add(shell.len() - to);
            if size > SHELL_LIMIT {
                return Err(invalid("re-shelled guestbook exceeds shell budget"));
            }
            format!("{}{}{}", &shell[..from], replacement, &shell[to..])
        }
        Err(_) => shell.to_owned(),
    };
    if !out.contains(&json) {
        return Err(invalid("splice failed"));
    }
    Ok(out)
}
pub(super) fn verify_preserved(fresh: &str, reshelled: &str, doc: &Value) -> io::Result<()> {
    let expected = crate::release_artifacts::payload_json(doc)?;
    let actual = crate::release_artifacts::payload_json(&extract(reshelled)?)?;
    if actual != expected || app_hash(fresh).is_none() || app_hash(fresh) != app_hash(reshelled) {
        return Err(invalid(
            "original string replacement changes the document or fresh app payload; PUT refused",
        ));
    }
    Ok(())
}
/// The original log evaluates doc.collab?.room?.split('/').pop() and template
/// coercion of guestbookEpoch before dry/PUT. Withholding that sensitive log
/// must preserve its real TypeError -> warning/no-PUT branches.
pub(super) fn diagnostic_fields_admitted(doc: &Value) -> bool {
    fn string_coerces(value: &Value) -> bool {
        match value {
            Value::Object(object) => !object.contains_key("toString"),
            Value::Array(values) => values.iter().all(string_coerces),
            _ => true,
        }
    }
    if doc.is_null() {
        return false;
    }
    let Some(object) = doc.as_object() else {
        return true;
    };
    if let Some(room) = object
        .get("collab")
        .and_then(Value::as_object)
        .and_then(|collab| collab.get("room"))
    {
        if !room.is_null() && !room.is_string() {
            return false;
        }
    }
    object.get("guestbookEpoch").is_none_or(string_coerces)
}
pub(super) fn gate(root: &Path, html: &str) -> io::Result<()> {
    crate::shell_gate::check_authorities(root)
        .map_err(|_| invalid("shell-gate authority changed"))?;
    crate::shell_gate::check_html(html, None).map_err(|_| {
        invalid("guestbook fresh/re-shelled shell failed splice/data/preview/runtime conformance")
    })?;
    Ok(())
}
