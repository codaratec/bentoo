// SPDX-License-Identifier: MIT
use super::*;
pub type Headers = BTreeMap<String, String>;
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct HeaderRule {
    pub pattern: String,
    pub headers: Vec<(String, String)>,
}
pub fn parse_headers(text: &str) -> io::Result<Vec<HeaderRule>> {
    if text.len() > 128 * 1024 {
        return Err(invalid("_headers byte budget exceeded"));
    }
    let mut rules: Vec<HeaderRule> = vec![];
    // JS \s and trim (including BOM, excluding U+0085), not Rust's \s.
    let ws = crate::release_pins::js_space;
    // No multiline flag: the original `$` is a strict end assertion. In
    // particular a nonempty value followed by CR does NOT match a CRLF line.
    let field=regex::Regex::new(r"^[\t\v\f\r \u{00a0}\u{1680}\u{2000}-\u{200a}\u{2028}\u{2029}\u{202f}\u{205f}\u{3000}\u{feff}]+([^:]+):[\t\v\f\r \u{00a0}\u{1680}\u{2000}-\u{200a}\u{2028}\u{2029}\u{202f}\u{205f}\u{3000}\u{feff}]*([^\r\n\u{2028}\u{2029}]*)$").map_err(invalid)?;
    for line in text.split('\n') {
        let trimmed = line.trim_matches(ws);
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if !line.chars().next().is_some_and(ws) {
            rules.push(HeaderRule {
                pattern: trimmed.into(),
                headers: vec![],
            });
        } else if let (Some(capture), Some(rule)) = (field.captures(line), rules.last_mut()) {
            if reserved(capture[1].trim_matches(ws)) {
                return Err(invalid(
                    "reserved JavaScript object header name is unsupported",
                ));
            }
            rule.headers.push((
                capture[1].trim_matches(ws).into(),
                capture[2].trim_matches(ws).into(),
            ));
        }
        if rules.len() > 1024 || rules.iter().map(|r| r.headers.len()).sum::<usize>() > 4096 {
            return Err(invalid("_headers rule budget exceeded"));
        }
    }
    Ok(rules)
}
pub fn headers_for(rules: &[HeaderRule], path: &str) -> Headers {
    let mut out = Headers::new();
    for rule in rules {
        let matches = rule
            .pattern
            .strip_suffix('*')
            .map_or(rule.pattern == path, |prefix| path.starts_with(prefix));
        if matches {
            for (k, v) in &rule.headers {
                let key = k.to_lowercase();
                out.entry(key)
                    .and_modify(|old| {
                        old.push_str(", ");
                        old.push_str(v)
                    })
                    .or_insert_with(|| v.clone());
            }
        }
    }
    out
}
pub(super) fn token(value: &str) -> bool {
    !value.is_empty()
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b))
}
pub(super) fn value(value: &str) -> bool {
    value
        .chars()
        .all(|c| c == '\t' || matches!(c as u32,0x20..=0x7e|0x80..=0xff))
}
fn reserved(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        "__proto__" | "constructor"
    )
}
pub(super) fn validate(headers: &Headers) -> io::Result<()> {
    let mut size = 0;
    for (k, v) in headers {
        if !token(k)
            || reserved(k)
            || !value(v)
            || matches!(
                k.as_str(),
                "connection" | "transfer-encoding" | "content-length"
            )
        {
            return Err(invalid("unsafe or unsupported response header"));
        }
        size += k.len() + v.len() + 4;
    }
    if size > 128 * 1024 {
        return Err(invalid("response header budget exceeded"));
    }
    Ok(())
}
