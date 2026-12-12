// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Complete checks from the whole-source-pinned original packer. Locale lengths
//! and source ordering use ECMAScript UTF-16 semantics, not UTF-8 byte counts.
use super::{inputs::Tree, invalid};
use regex::{Regex, RegexBuilder};
use serde_json::Value;
use std::{collections::BTreeSet, io};
pub struct Validation {
    pub payload: Vec<String>,
    pub excluded: Vec<String>,
    pub problems: Vec<String>,
    pub manifest: Option<Value>,
}
pub fn patterns() -> io::Result<(Vec<Regex>, Vec<Regex>)> {
    fn compile(patterns: &[&str]) -> io::Result<Vec<Regex>> {
        patterns
            .iter()
            .map(|s| Regex::new(s).map_err(invalid))
            .collect()
    }
    Ok((
        compile(&[
            r"^manifest\.json$",
            r"^icons/[^/]+\.(png|svg)$",
            r"^src/[^/]+\.(js|html|css)$",
            r"^src/id/(gen/)?[^/]+\.js$",
            r"^src/id/vendor/noble-hashes/([^/]+\.js|LICENSE)$",
            r"^src/serve/[^/]+\.(js|html)$",
            r"^_locales/[a-zA-Z_]+/messages\.json$",
        ])?,
        compile(&[
            r"^probe/",
            r"^README\.md$",
            r"^STORE\.md$",
            r"^src/id/vendor/[^/]+/VENDOR\.json$",
        ])?,
    ))
}
fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(v) => *v,
        Value::String(v) => !v.is_empty(),
        Value::Number(v) => v.as_f64().is_some_and(|n| n != 0.0),
        _ => true,
    }
}
fn string(v: &Value) -> io::Result<String> {
    Ok(match v {
        Value::Null => "null".into(),
        Value::Bool(v) => v.to_string(),
        Value::String(v) => v.clone(),
        Value::Number(_) => crate::release_artifacts::payload_json(v)?,
        Value::Array(a) => a
            .iter()
            .map(|v| {
                if v.is_null() {
                    Ok(String::new())
                } else {
                    string(v)
                }
            })
            .collect::<io::Result<Vec<_>>>()?
            .join(","),
        Value::Object(o) => {
            if o.contains_key("toString") || o.contains_key("valueOf") {
                return Err(invalid(
                    "manifest data must not override object string coercion",
                ));
            }
            "[object Object]".into()
        }
    })
}
fn js_space(c: char) -> bool {
    matches!(c,'\u{0009}'..='\u{000d}'|'\u{0020}'|'\u{00a0}'|'\u{1680}'|'\u{2000}'..='\u{200a}'|'\u{2028}'|'\u{2029}'|'\u{202f}'|'\u{205f}'|'\u{3000}'|'\u{feff}')
}
fn trim(s: &str) -> &str {
    s.trim_matches(js_space)
}
fn slice(s: &str, limit: usize) -> String {
    String::from_utf16_lossy(&s.encode_utf16().take(limit).collect::<Vec<_>>())
}
fn msg_file(tree: &Tree, locale: &str) -> Option<Value> {
    let bytes = tree
        .bytes(&format!("_locales/{locale}/messages.json"))
        .ok()?;
    serde_json::from_slice(bytes).ok()
}
fn resolve(value: &Value, locale: &str, tree: &Tree, placeholder: &Regex) -> io::Result<String> {
    let text = if value.is_null() {
        String::new()
    } else {
        string(value)?
    };
    let messages = msg_file(tree, locale);
    let mut result = String::new();
    let mut at = 0;
    for capture in placeholder.captures_iter(&text) {
        let all = capture.get(0).unwrap();
        result.push_str(&text[at..all.start()]);
        let value = messages
            .as_ref()
            .and_then(|m| m.get(&capture[1]))
            .and_then(|e| e.get("message"));
        if let Some(value) = value.filter(|v| !v.is_null()) {
            result.push_str(&string(value)?)
        } else {
            result.push_str(all.as_str())
        }
        at = all.end();
    }
    result.push_str(&text[at..]);
    Ok(result)
}
fn named(value: &Value, names: &mut BTreeSet<String>) -> io::Result<()> {
    if truthy(value) {
        let path = value
            .as_str()
            .ok_or_else(|| invalid("manifest path must be a string"))?;
        let path = path.strip_prefix('/').unwrap_or(path);
        names.insert(path.split(['#', '?']).next().unwrap_or("").into());
    }
    Ok(())
}
fn array<'a>(value: &'a Value, field: &str) -> io::Result<&'a [Value]> {
    if value.is_null() {
        Ok(&[])
    } else {
        value
            .as_array()
            .map(Vec::as_slice)
            .ok_or_else(|| invalid(format!("manifest {field} must be an array")))
    }
}
fn icon_bytes<'a>(tree: &'a Tree, path: &str) -> io::Result<&'a [u8]> {
    let mut parts = vec![];
    for p in path.split('/') {
        match p {
            "" | "." => {}
            ".." => {
                if parts.pop().is_none() {
                    return Err(invalid("manifest icon escapes its source tree"));
                }
            }
            p => parts.push(p),
        }
    }
    tree.bytes(&parts.join("/"))
}
pub fn validate(tree: &Tree) -> io::Result<Validation> {
    let (include, exclude) = patterns()?;
    let (mut payload, mut excluded, mut problems) = (vec![], vec![], vec![]);
    for path in &tree.all {
        if exclude.iter().any(|r| r.is_match(path)) {
            excluded.push(path.clone())
        } else if include.iter().any(|r| r.is_match(path)) {
            payload.push(path.clone())
        } else {
            problems.push(format!("unexpected file in home/webext — add it to INCLUDE or EXCLUDE deliberately: {path}"))
        }
    }
    // Original header contract deliberately checks exactly its four signature
    // bytes and colour byte, not a new PNG decoder or a different alpha rule.
    for path in tree
        .all
        .iter()
        .filter(|p| p.starts_with("icons/") && p.ends_with(".png"))
    {
        let bytes = tree.bytes(path)?;
        if bytes.len() < 26 || bytes[..4] != [0x89, 0x50, 0x4e, 0x47] {
            problems.push(format!("{path} is not a PNG"));
            continue;
        }
        let ct = bytes[25];
        if ct != 6 && ct != 4 {
            problems.push(format!("{path} has no alpha channel (colour type {ct}) — its corners are opaque, so the rounded mark will render as a square. Re-export from icons/icon.svg."))
        }
    }
    let comments = Regex::new(r"<!--[\s\S]*?-->").map_err(invalid)?;
    let svg_open=Regex::new(r"<svg[\t\n\x0B\x0C\r \x{a0}\x{1680}\x{2000}-\x{200a}\x{2028}\x{2029}\x{202f}\x{205f}\x{3000}\x{feff}>]").map_err(invalid)?;
    for path in payload.iter().filter(|p| p.ends_with(".svg")) {
        let text = tree.text(path)?;
        for comment in comments.find_iter(&text) {
            let inner = &comment.as_str()[4..comment.as_str().len() - 3];
            if inner.contains("--") {
                problems.push(format!("{path} has a comment containing \"--\", which is not valid XML — the file will not parse and the image will not render. Command line flags belong in the README."))
            }
        }
        if !svg_open.is_match(&text) || !text.contains("</svg>") {
            problems.push(format!("{path} has no <svg> root element"))
        }
    }
    let colour = RegexBuilder::new(r"#[0-9a-fA-F]{3,8}\b")
        .unicode(false)
        .build()
        .map_err(invalid)?;
    for path in payload
        .iter()
        .filter(|p| (p.ends_with(".html") || p.ends_with(".js")) && *p != "src/ui.css")
    {
        let text = tree.text(path)?;
        for line in text.split('\n') {
            if !colour.is_match(line) || line.contains("setBadgeBackgroundColor") {
                continue;
            }
            let leading = line.trim_start_matches(js_space);
            if leading.starts_with('*') || leading.starts_with("//") || leading.starts_with("<!--")
            {
                continue;
            }
            problems.push(format!(
                "{path} has a literal colour — the palette lives in ui.css: {}",
                slice(trim(line), 72)
            ));
        }
    }
    let manifest = match tree.bytes("manifest.json") {
        Ok(bytes) => match serde_json::from_slice::<Value>(bytes) {
            Ok(v) => Some(v),
            Err(e) => {
                problems.push(format!("manifest.json does not parse: {e}"));
                None
            }
        },
        Err(e) => {
            problems.push(format!("manifest.json does not parse: {e}"));
            None
        }
    };
    let mut locales = Vec::new();
    for path in &tree.all {
        if let Some(rest) = path.strip_prefix("_locales/") {
            let loc = rest.split('/').next().unwrap();
            if !locales.iter().any(|s| s == loc) {
                locales.push(loc.to_string())
            }
        }
    }
    let placeholder = Regex::new(r"__MSG_([A-Za-z0-9_]+)__").map_err(invalid)?;
    let localized = manifest.as_ref().is_some_and(truthy) && !locales.is_empty();
    let mut default_locale = String::new();
    if localized {
        let m = manifest.as_ref().unwrap();
        let def = &m["default_locale"];
        if !truthy(def) {
            problems.push(
                "there is a _locales directory, so the manifest must set \"default_locale\"".into(),
            )
        } else {
            default_locale = string(def)?
        }
        let base = if truthy(def) {
            msg_file(tree, &default_locale)
        } else {
            None
        };
        if truthy(def) && base.as_ref().is_none_or(|v| !truthy(v)) {
            problems.push(format!("default_locale is \"{default_locale}\" but _locales/{default_locale}/messages.json is missing or invalid"))
        }
        for loc in &locales {
            let messages = msg_file(tree, loc);
            if messages.as_ref().is_none_or(|v| !truthy(v)) {
                problems.push(format!("_locales/{loc}/messages.json does not parse"));
                continue;
            }
            let object = messages
                .as_ref()
                .unwrap()
                .as_object()
                .ok_or_else(|| invalid("extension locale messages must be a JSON object"))?;
            let mut keys = object.keys().collect::<Vec<_>>();
            keys.sort_by(|a, b| js_property_cmp(a, b));
            for key in keys {
                let entry = &object[key];
                if !entry["message"].is_string() || entry["message"].as_str() == Some("") {
                    problems.push(format!(
                        "_locales/{loc}/messages.json: \"{key}\" has no message"
                    ));
                }
            }
        }
        for field in ["name", "description"] {
            let text = if m[field].is_null() {
                String::new()
            } else {
                string(&m[field])?
            };
            for capture in placeholder.captures_iter(&text) {
                if base
                    .as_ref()
                    .and_then(|b| b.get(&capture[1]))
                    .is_none_or(|v| !truthy(v))
                {
                    problems.push(format!("manifest.{field} uses __MSG_{}__ but the default locale does not define it",&capture[1]));
                }
            }
        }
        for loc in &locales {
            let desc = resolve(&m["description"], loc, tree, &placeholder)?;
            if desc.starts_with("__MSG_") {
                continue;
            }
            let len = desc.encode_utf16().count();
            if len > 132 {
                problems.push(format!(
                    "{loc} description is {len} chars; the store truncates at 132"
                ));
            }
        }
    }
    if let Some(m) = manifest.as_ref().filter(|m| truthy(m)) {
        if m["manifest_version"].as_f64() != Some(3.0) {
            problems.push("manifest_version must be 3".into())
        }
        for field in ["name", "version", "description"] {
            if !truthy(&m[field]) {
                problems.push(format!(
                    "manifest is missing \"{field}\" — the store requires it"
                ));
            }
        }
        if m["version"] == "0.0.1" {
            problems.push("manifest version is still the scaffold placeholder 0.0.1".into())
        }
        let desc = if localized {
            resolve(&m["description"], &default_locale, tree, &placeholder)?
        } else {
            m["description"]
                .as_str()
                .ok_or_else(|| invalid("unlocalized manifest description must be a string"))?
                .into()
        };
        let len = desc.encode_utf16().count();
        if len > 132 {
            problems.push(format!(
                "description is {len} chars; the store truncates at 132"
            ));
        }
        if desc.starts_with("__MSG_") {
            problems.push("manifest.description does not resolve — check _locales".into())
        }
        // JS Set insertion order matters to the problem report. Keep a separate
        // ordered vector while using a set only for de-duplication.
        let mut names = BTreeSet::new();
        let mut ordered = vec![];
        let mut claim = |v: &Value| -> io::Result<()> {
            let mut one = BTreeSet::new();
            named(v, &mut one)?;
            for name in one {
                if names.insert(name.clone()) {
                    ordered.push(name)
                }
            }
            Ok(())
        };
        for value in [
            &m["background"]["service_worker"],
            &m["options_page"],
            &m["action"]["default_popup"],
            &m["side_panel"]["default_path"],
        ] {
            claim(value)?;
        }
        for content in array(&m["content_scripts"], "content_scripts")? {
            for value in array(&content["js"], "content_scripts.js")? {
                claim(value)?;
            }
        }
        for size in ["16", "32", "48", "128"] {
            let p = &m["icons"][size];
            if !truthy(p) {
                problems.push(format!("manifest.icons is missing the {size}px entry — the store requires 128 and uses the rest"))
            } else {
                claim(p)?;
            }
        }
        for name in ordered {
            if !payload.contains(&name) {
                problems.push(format!(
                    "manifest names \"{name}\" but it is not in the package"
                ));
            }
        }
        if !m["icons"].is_null() {
            let icons = m["icons"]
                .as_object()
                .ok_or_else(|| invalid("manifest icons must be an object"))?;
            let mut keys = icons.keys().collect::<Vec<_>>();
            keys.sort_by(|a, b| js_property_cmp(a, b));
            for size in keys {
                let p = string(&icons[size])?;
                let dimensions = icon_bytes(tree, &p).and_then(|bytes| {
                    if bytes.len() < 24 {
                        return Err(invalid("PNG header is shorter than the icon dimensions"));
                    }
                    Ok((
                        u32::from_be_bytes(bytes[16..20].try_into().unwrap()),
                        u32::from_be_bytes(bytes[20..24].try_into().unwrap()),
                    ))
                });
                match dimensions {
                    Ok((w, h)) => {
                        let n = number(size);
                        if n != Some(f64::from(w)) || n != Some(f64::from(h)) {
                            problems.push(format!(
                                "{p} is {w}x{h} but is declared as the {size}px icon"
                            ));
                        }
                    }
                    Err(e) => problems.push(format!("cannot read icon {p}: {e}")),
                }
            }
        }
        let text = payload
            .iter()
            .filter(|p| p.ends_with(".js"))
            .map(|p| tree.text(p))
            .collect::<io::Result<Vec<_>>>()?
            .join("\n");
        for permission in array(&m["permissions"], "permissions")? {
            let permission = string(permission)?;
            let expression = if permission == "downloads.ui" {
                r"chrome\.downloads\.setUiOptions".to_string()
            } else {
                format!(r"chrome\.{permission}\b")
            };
            let expression = RegexBuilder::new(&expression)
                .unicode(false)
                .build()
                .map_err(|_| invalid("unsupported malformed permission regular expression"))?;
            if !expression.is_match(&text) && permission != "storage" {
                problems.push(format!(
                    "permission \"{permission}\" is declared but never used in the shipped code"
                ));
            }
        }
    }
    Ok(Validation {
        payload,
        excluded,
        problems,
        manifest,
    })
}
fn js_property_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    fn index(s: &str) -> Option<u32> {
        s.parse::<u32>()
            .ok()
            .filter(|n| *n < u32::MAX && n.to_string() == s)
    }
    match (index(a), index(b)) {
        (Some(a), Some(b)) => a.cmp(&b),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        _ => std::cmp::Ordering::Equal,
    }
}
fn number(s: &str) -> Option<f64> {
    let s = trim(s);
    if s.is_empty() {
        return Some(0.0);
    }
    for (prefix, radix) in [
        ("0x", 16),
        ("0X", 16),
        ("0o", 8),
        ("0O", 8),
        ("0b", 2),
        ("0B", 2),
    ] {
        if let Some(n) = s.strip_prefix(prefix) {
            return u64::from_str_radix(n, radix).ok().map(|n| n as f64);
        }
    }
    s.parse().ok()
}
