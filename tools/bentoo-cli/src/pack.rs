// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native shell packing and conformance for all three permanent carriers.
#[path = "pack/carriers.rs"]
mod carriers;
#[path = "pack/conformance.rs"]
mod conformance;
use std::{
    collections::{BTreeMap, BTreeSet},
    num::NonZeroU64,
    ops::Range,
    path::Path,
};

const TYPE: &str = "bento/deflate-b86";
const MAX_HTML: usize = 64 * 1024 * 1024;
const MAX_PAYLOAD: usize = 32 * 1024 * 1024;
const CLOSE: &str = concat!("</scr", "ipt>");
const DOC_OPEN: &str = "<script type=\"application/bento+json\" id=\"bento-doc\">";
const TRANSIENT: &str = "[data-bento-transient]";
const APPS: [&str; 8] = [
    "slides", "spaces", "dash", "type", "draw", "form", "talk", "mail",
];
const FORBIDDEN: [&str; 5] = [concat!("</scr", "ipt"), "<!--", "-->", "]]>", "${"];

#[derive(Debug)]
struct Element {
    name: String,
    attrs: BTreeMap<String, String>,
    start: usize,
    open: usize,
    close: usize,
    end: usize,
}
impl Element {
    fn attr(&self, name: &str) -> &str {
        self.attrs.get(name).map(String::as_str).unwrap_or("")
    }
    fn body<'a>(&self, html: &'a str) -> &'a str {
        &html[self.open..self.close]
    }
    fn span(&self) -> Range<usize> {
        self.start..self.end
    }
}
struct Html {
    elements: Vec<Element>,
    comments: Vec<Range<usize>>,
    closes: Vec<(String, usize, usize)>,
}
type ContainerSpans = (Range<usize>, Range<usize>, Range<usize>);
fn error(message: &str) -> String {
    format!("shell: {message}")
}

/// Package fresh inline frontend output, preserving document bytes and identity.
pub fn pack_html(root: &Path, app: &str, html: &str) -> Result<String, String> {
    pack_html_mode(root, app, html, false)
}

/// Pack a build:sealtest shell for the sealed browser rigs. The same
/// conformance checks as a release shell apply, except that the sealed-test key
/// handoff is required instead of refused. The result is test-only tooling:
/// `shell-gate` and the release pipeline keep refusing it, so it must never be
/// installed as `dist-single`.
pub fn pack_sealtest_html(root: &Path, app: &str, html: &str) -> Result<String, String> {
    pack_html_mode(root, app, html, true)
}

fn pack_html_mode(
    root: &Path,
    app: &str,
    html: &str,
    sealtest: bool,
) -> Result<String, String> {
    if !APPS.contains(&app) {
        return Err(error("unknown application"));
    }
    if html.len() > MAX_HTML {
        return Err(error("frontend HTML exceeds the build budget"));
    }
    let parsed = scan(html)?;
    if parsed.elements.iter().any(|e| e.attr("id") == "bento-rt") {
        return Err(error(
            "input is already packed; provide a fresh frontend build",
        ));
    }
    check_data(html, &parsed)?;
    let modules: Vec<_> = parsed
        .elements
        .iter()
        .filter(|e| e.name == "script" && e.attr("type") == "module")
        .collect();
    if modules.len() != 1 {
        return Err(error("expected one fresh inline module script"));
    }
    for element in &parsed.elements {
        if (element.name == "script" && element.attrs.contains_key("src"))
            || (element.name == "link"
                && matches!(element.attr("rel"), "stylesheet" | "modulepreload"))
        {
            return Err(error(
                "external script or stylesheet remains in frontend output",
            ));
        }
    }
    let styles: Vec<_> = parsed
        .elements
        .iter()
        .filter(|e| e.name == "style" && e.attr("rel") == "stylesheet")
        .collect();
    if styles.len() != 1 {
        return Err(error("expected one inline app style rel=stylesheet"));
    }
    let js = modules[0].body(html);
    let css = styles[0].body(html);
    if js.trim().is_empty() || !js.contains(TRANSIENT) {
        return Err(error(
            "runtime is empty or no longer strips transient nodes when saving",
        ));
    }
    if !css.contains('{') || css.trim_start().starts_with('<') {
        return Err(error("app stylesheet does not look like CSS"));
    }
    let js = packed(js)?;
    let css = packed(css)?;
    let (head_open, head_body, _) = container(&parsed, "head")?;
    let (body_open, body_body, _) = container(&parsed, "body")?;
    let notice: Vec<_> = parsed
        .comments
        .iter()
        .filter(|range| {
            html[range.start + 4..range.end - 3]
                .trim_start()
                .starts_with("NOTICE")
        })
        .cloned()
        .collect();
    let blocks: Vec<_> = parsed
        .elements
        .iter()
        .filter(|e| e.name == "script" && e.attr("type").starts_with("application/bento+"))
        .collect();
    let mut remove = vec![modules[0].span(), styles[0].span()];
    remove.extend(notice.iter().cloned());
    remove.extend(blocks.iter().map(|e| e.span()));
    // A fresh build normally has no tooling note; preserve the authored note
    // if present, otherwise embed this app's source-owned authoring contract.
    let authored_tooling = parsed
        .comments
        .iter()
        .find(|range| html[(*range).clone()].contains("AI AGENTS / TOOLING"));
    let tooling = authored_tooling
        .map(|range| &html[range.clone()])
        .unwrap_or(if app == "slides" {
            include_str!("pack/assets/slides-tooling.html")
        } else {
            include_str!("pack/assets/generic-tooling.html")
        });
    if let Some(range) = authored_tooling {
        remove.push(range.clone());
    }
    let mut chrome = clean_range(html, head_body, &remove)?;
    if !parsed.elements.iter().any(|e| e.name == "title") {
        chrome.push_str(&format!("<title>bentoo/{app}</title>"));
    }
    let body = clean_range(html, body_body, &remove)?;
    let kind = match app {
        "slides" => "presentation",
        "spaces" => "space",
        "dash" => "spreadsheet",
        "type" => "document",
        "draw" => "drawing",
        "mail" => "mailbox",
        "form" => "form",
        _ => "conversation",
    };
    let loader = include_str!("pack/assets/loader.js")
        .replace(
            "__BENTOO_INFLATER__",
            &include_str!("pack/assets/inflate-raw.js")
                .replace("export function inflateRaw", "function inflateRaw"),
        )
        .replace(
            "__BENTOO_ALPHABET__",
            &serde_json::to_string(&alphabet()).map_err(|e| e.to_string())?,
        )
        .replace(
            "__BENTOO_KIND__",
            &serde_json::to_string(&format!("bentoo/{app} {kind}")).map_err(|e| e.to_string())?,
        )
        .replace("__BENTOO_SOURCE_URL__", &format!("bentoo-{app}.js"));
    if loader
        .to_ascii_lowercase()
        .contains(&CLOSE.to_ascii_lowercase())
    {
        return Err(error("loader contains an unsafe raw script terminator"));
    }
    let mut output = format!(
        "<!DOCTYPE html>\n<html lang=\"en\">\n{}\n{chrome}\n",
        &html[head_open]
    );
    for range in notice {
        output.push_str(&html[range]);
        output.push('\n');
    }
    output.push_str(tooling);
    output.push('\n');
    for block in blocks {
        output.push_str(&html[block.span()]);
        output.push('\n');
    }
    output.push_str("</head>\n");
    output.push_str(&html[body_open]);
    output.push_str(&body);
    output.push_str(&format!("\n<script id=\"bento-rt-css\" type=\"{TYPE}\" data-len=\"{}\">{css}{CLOSE}\n<script id=\"bento-rt\" type=\"{TYPE}\" data-len=\"{}\">{js}{CLOSE}\n<script>\n{loader}\n{CLOSE}\n</body>\n</html>\n", css.len(), js.len()));
    // The original HTML owns its title, favicon, generator and splash. Verify
    // the app identity instead of silently rewriting a mismatched build.
    let identity = format!("bento-{app}");
    if !parsed
        .elements
        .iter()
        .any(|e| e.name == "meta" && e.attr("name") == "generator" && e.attr("content") == identity)
    {
        return Err(error("frontend generator does not match this app"));
    }
    check_source_contract(root)?;
    gate_html_mode(&output, sealtest)?;
    Ok(output)
}

fn packed(text: &str) -> Result<String, String> {
    if text.len() > MAX_PAYLOAD {
        return Err(error("runtime payload exceeds the build budget"));
    }
    let mut bytes = Vec::new();
    zopfli::compress(
        zopfli::Options {
            iteration_count: NonZeroU64::new(15).unwrap(),
            maximum_block_splits: 0,
            ..Default::default()
        },
        zopfli::Format::Deflate,
        text.as_bytes(),
        &mut bytes,
    )
    .map_err(|e| e.to_string())?;
    let restored = miniz_oxide::inflate::decompress_to_vec_with_limit(&bytes, text.len())
        .map_err(|e| format!("independent deflate verification failed: {e:?}"))?;
    if restored != text.as_bytes() {
        return Err(error("packed payload did not round-trip byte exactly"));
    }
    Ok(encode86(&bytes))
}

/// Inspect both fresh and historical shells without executing their runtime.
pub fn runtime_javascript(html: &str) -> Result<String, String> {
    runtime_payload(html, "bento-rt")
}

/// Inspect the exact decompressed stylesheet bytes used by the loader.
pub fn runtime_stylesheet(html: &str) -> Result<String, String> {
    runtime_payload(html, "bento-rt-css")
}

fn runtime_payload(html: &str, id: &str) -> Result<String, String> {
    gate_html(html)?;
    let parsed = scan(html)?;
    let script = parsed
        .elements
        .iter()
        .find(|e| e.attr("id") == id)
        .ok_or_else(|| error("missing runtime block"))?;
    carriers::unpack(script.attr("type"), script.body(html))
}

pub fn gate_html(html: &str) -> Result<(), String> {
    gate_html_mode(html, false)
}

fn gate_html_mode(html: &str, sealtest: bool) -> Result<(), String> {
    if html.len() > MAX_HTML {
        return Err(error("shell exceeds the inspection budget"));
    }
    let parsed = scan(html)?;
    check_data(html, &parsed)?;
    let docs: Vec<_> = parsed
        .elements
        .iter()
        .filter(|e| e.attr("id") == "bento-doc")
        .collect();
    if docs.len() != 1
        || !html[docs[0].start..docs[0].open].eq(DOC_OPEN)
        || &html[docs[0].close..docs[0].end] != CLOSE
    {
        return Err(error(
            "document block is not extractable by the frozen updater",
        ));
    }
    let mut ids = BTreeSet::new();
    for element in &parsed.elements {
        if !element.attr("id").is_empty() && !ids.insert(element.attr("id")) {
            return Err(error("duplicate element id in shell"));
        }
    }
    let mut payloads = BTreeMap::new();
    for script in parsed
        .elements
        .iter()
        .filter(|e| e.name == "script" && e.attr("type").starts_with("bento/"))
    {
        if !carriers::TYPES.contains(&script.attr("type")) {
            return Err(error("unknown runtime carrier type"));
        }
        if !matches!(script.attr("id"), "bento-rt" | "bento-rt-css") {
            return Err(error("unexpected runtime payload id"));
        }
        let text = script.body(html).trim();
        if FORBIDDEN.iter().any(|word| text.contains(word)) {
            return Err(error("unsafe carrier text"));
        }
        if script.attrs.contains_key("data-len")
            && script.attr("data-len").parse::<usize>().ok() != Some(text.len())
        {
            return Err(error("runtime carrier length does not match metadata"));
        }
        let value = carriers::unpack(script.attr("type"), text)?;
        if value.trim().is_empty() {
            return Err(error("empty runtime payload"));
        }
        payloads.insert(script.attr("id"), value);
    }
    if payloads.len() != 2 {
        return Err(error("expected exactly two compressed runtime payloads"));
    }
    for value in payloads.values() {
        if parsed
            .elements
            .iter()
            .filter(|e| {
                e.name == "style" || (e.name == "script" && !e.attr("type").starts_with("bento/"))
            })
            .any(|element| element.body(html).contains(value))
        {
            return Err(error("runtime payload also appears as plaintext"));
        }
    }
    if !payloads["bento-rt"].contains(TRANSIENT) {
        return Err(error("runtime no longer strips transient nodes"));
    }
    let loader = parsed
        .elements
        .iter()
        .rev()
        .find(|e| e.name == "script" && e.attr("type").is_empty())
        .ok_or_else(|| error("boot loader missing"))?
        .body(html);
    if !regex::Regex::new(r#"setAttribute\(\s*['\"]data-bento-transient['\"]"#)
        .unwrap()
        .is_match(loader)
    {
        return Err(error("loader does not mark injected runtime as transient"));
    }
    // A frozen text updater replaces precisely this script; it must leave all
    // other shell bytes and data blocks intact, even with adversarial text.
    let doc = docs[0];
    let probe = serde_json::json!({"format":"bento/slides", "probe":"<tag> & </close> 🎌 مرحبا"})
        .to_string()
        .replace('<', "\\u003c");
    let spliced = format!(
        "{}{DOC_OPEN}\n{probe}\n{CLOSE}{}",
        &html[..doc.start],
        &html[doc.end..]
    );
    check_data(&spliced, &scan(&spliced)?)?;
    conformance::check_mode(html, &payloads, sealtest)?;
    Ok(())
}

fn check_data(html: &str, parsed: &Html) -> Result<(), String> {
    let mut count = 0;
    for block in parsed
        .elements
        .iter()
        .filter(|e| e.name == "script" && e.attr("type").starts_with("application/bento+"))
    {
        if block.attr("id") == "bento-doc" {
            count += 1;
            if block.attr("type") != "application/bento+json" {
                return Err(error("document has the wrong block type"));
            }
        }
        let text = block.body(html).trim();
        if text.contains('<') {
            return Err(error(
                "plaintext data must escape every less-than character",
            ));
        }
        if !text.is_empty() {
            let json: serde_json::Value =
                serde_json::from_str(text).map_err(|e| format!("invalid plaintext JSON: {e}"))?;
            if block.attr("id") == "bento-doc"
                && json.get("format").and_then(|value| value.as_str()) == Some("bento/enc")
                && parsed
                    .elements
                    .iter()
                    .any(|e| e.attrs.contains_key("data-bento-preview"))
            {
                return Err(error("encrypted document carries a plaintext preview"));
            }
        }
    }
    if count != 1 {
        return Err(error("expected one plaintext document block"));
    }
    Ok(())
}

pub fn check_source_contract(root: &Path) -> Result<(), String> {
    let path = root.join("kernel/src/save.ts");
    if !path.is_file() {
        return Ok(());
    }
    let source = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    if regex::Regex::new(r"replace\(/</g, *'\\\\u003c'\)")
        .unwrap()
        .find_iter(&source)
        .count()
        < 2
    {
        return Err(error(
            "save source no longer escapes both plaintext data write paths",
        ));
    }
    for (pattern, message) in [
        (
            r"previewAllowed\s*\(\s*body\s*\)",
            "save source no longer gates previews on previewAllowed(body)",
        ),
        (
            r"parseEnvelope\(body\) === null",
            "save source no longer checks the encrypted envelope",
        ),
        (
            r"!encrypted",
            "save source no longer checks the password flag",
        ),
        (
            r"previewIsSafe\(host\.innerHTML\)",
            "save source no longer refuses unsafe preview markup",
        ),
        (
            r"PREVIEW_REMOVER",
            "save source no longer emits a preview remover",
        ),
        (r"removeChild", "save source no longer removes the preview"),
        (
            r"insertBefore\(remover, host\.nextSibling\)",
            "save source no longer places the preview remover immediately after the preview",
        ),
    ] {
        if !regex::Regex::new(pattern).unwrap().is_match(&source) {
            return Err(error(message));
        }
    }
    Ok(())
}

fn alphabet() -> String {
    (b'!'..=b'~')
        .filter(|byte| !b"<>&\"'\\-{ \t".contains(byte))
        .map(char::from)
        .collect()
}
pub(crate) fn encode86(bytes: &[u8]) -> String {
    let alphabet = alphabet();
    let alphabet = alphabet.as_bytes();
    let mut output = String::with_capacity(bytes.len().div_ceil(4) * 5);
    for group in bytes.chunks(4) {
        let mut value = 0u64;
        for at in 0..4 {
            value = value * 256 + u64::from(group.get(at).copied().unwrap_or(0));
        }
        let mut digits = [0; 5];
        for at in (0..5).rev() {
            digits[at] = alphabet[(value % 86) as usize];
            value /= 86;
        }
        for byte in digits
            .iter()
            .take(if group.len() == 4 { 5 } else { group.len() + 1 })
        {
            output.push(char::from(*byte));
        }
    }
    output
}
pub(crate) fn decode86(text: &str) -> Result<Vec<u8>, String> {
    if text.len() % 5 == 1 {
        return Err(error("invalid base86 tail"));
    }
    let alphabet = alphabet();
    let alphabet = alphabet.as_bytes();
    let mut output = Vec::with_capacity(text.len() / 5 * 4 + 3);
    for group in text.as_bytes().chunks(5) {
        let mut value = 0u64;
        for at in 0..5 {
            let digit = if let Some(byte) = group.get(at) {
                alphabet
                    .iter()
                    .position(|candidate| byte == candidate)
                    .ok_or_else(|| error("invalid base86 character"))?
            } else {
                85
            };
            value = value * 86 + digit as u64;
        }
        if value > u32::MAX as u64 {
            return Err(error("noncanonical base86 group"));
        }
        output.extend_from_slice(
            &(value as u32).to_be_bytes()[..if group.len() == 5 { 4 } else { group.len() - 1 }],
        );
    }
    Ok(output)
}

fn clean_range(
    html: &str,
    range: Range<usize>,
    removes: &[Range<usize>],
) -> Result<String, String> {
    let mut selected: Vec<_> = removes
        .iter()
        .filter(|remove| remove.start >= range.start && remove.end <= range.end)
        .cloned()
        .collect();
    selected.sort_by_key(|range| range.start);
    let mut output = String::new();
    let mut cursor = range.start;
    for remove in selected {
        if remove.start < cursor {
            return Err(error("overlapping frontend HTML blocks"));
        }
        output.push_str(&html[cursor..remove.start]);
        cursor = remove.end;
    }
    output.push_str(&html[cursor..range.end]);
    Ok(output)
}
fn container(parsed: &Html, name: &str) -> Result<ContainerSpans, String> {
    let nodes: Vec<_> = parsed.elements.iter().filter(|e| e.name == name).collect();
    let ends: Vec<_> = parsed
        .closes
        .iter()
        .filter(|(tag, _, _)| tag == name)
        .collect();
    if nodes.len() != 1 || ends.len() != 1 || nodes[0].open > ends[0].1 {
        return Err(error("frontend head/body structure is ambiguous"));
    }
    Ok((
        nodes[0].start..nodes[0].open,
        nodes[0].open..ends[0].1,
        ends[0].1..ends[0].2,
    ))
}

fn scan(html: &str) -> Result<Html, String> {
    let lower = html.to_ascii_lowercase();
    let bytes = html.as_bytes();
    let mut result = Html {
        elements: Vec::new(),
        comments: Vec::new(),
        closes: Vec::new(),
    };
    let mut at = 0;
    while let Some(offset) = lower[at..].find('<') {
        at += offset;
        if lower[at..].starts_with("<!--") {
            let end = lower[at + 4..]
                .find("-->")
                .ok_or_else(|| error("unterminated HTML comment"))?
                + at
                + 7;
            result.comments.push(at..end);
            at = end;
            continue;
        }
        if lower[at..].starts_with("<!") {
            at = lower[at..]
                .find('>')
                .ok_or_else(|| error("unterminated declaration"))?
                + at
                + 1;
            continue;
        }
        let start = at;
        at += 1;
        let closing = bytes.get(at) == Some(&b'/');
        if closing {
            at += 1;
        }
        let name_start = at;
        while bytes
            .get(at)
            .is_some_and(|b| b.is_ascii_alphanumeric() || b"_:.-".contains(b))
        {
            at += 1;
        }
        if at == name_start {
            continue;
        }
        let name = lower[name_start..at].to_string();
        let mut attrs = BTreeMap::new();
        loop {
            while bytes.get(at).is_some_and(u8::is_ascii_whitespace) {
                at += 1;
            }
            if bytes.get(at) == Some(&b'>') {
                at += 1;
                break;
            }
            if bytes.get(at..at + 2) == Some(b"/>") {
                at += 2;
                break;
            }
            let key_start = at;
            while bytes
                .get(at)
                .is_some_and(|b| !b.is_ascii_whitespace() && !b"=/>\"'".contains(b))
            {
                at += 1;
            }
            if key_start == at {
                return Err(error("malformed HTML tag or attribute"));
            }
            let key = lower[key_start..at].to_string();
            while bytes.get(at).is_some_and(u8::is_ascii_whitespace) {
                at += 1;
            }
            let mut value = String::new();
            if bytes.get(at) == Some(&b'=') {
                at += 1;
                while bytes.get(at).is_some_and(u8::is_ascii_whitespace) {
                    at += 1;
                }
                if matches!(bytes.get(at), Some(b'\'' | b'"')) {
                    let quote = bytes[at];
                    at += 1;
                    let begin = at;
                    while bytes.get(at).is_some_and(|b| *b != quote) {
                        at += 1;
                    }
                    if at >= bytes.len() {
                        return Err(error("unterminated attribute value"));
                    }
                    value = html[begin..at].to_string();
                    at += 1;
                } else {
                    let begin = at;
                    while bytes
                        .get(at)
                        .is_some_and(|b| !b.is_ascii_whitespace() && *b != b'>')
                    {
                        at += 1;
                    }
                    value = html[begin..at].to_string();
                }
            }
            if attrs.insert(key, value).is_some() {
                return Err(error("duplicate HTML attribute"));
            }
        }
        if closing {
            if name == "script" {
                return Err(error("stray script terminator"));
            }
            result.closes.push((name, start, at));
            continue;
        }
        let mut element = Element {
            name: name.clone(),
            attrs,
            start,
            open: at,
            close: at,
            end: at,
        };
        if matches!(name.as_str(), "script" | "style") {
            let needle = format!("</{name}");
            let mut search = at;
            loop {
                let close = lower[search..]
                    .find(&needle)
                    .ok_or_else(|| error("unterminated raw HTML block"))?
                    + search;
                let after = close + needle.len();
                if bytes
                    .get(after)
                    .is_some_and(|b| b.is_ascii_whitespace() || b"/>".contains(b))
                {
                    element.close = close;
                    element.end = lower[after..]
                        .find('>')
                        .ok_or_else(|| error("unterminated raw closing tag"))?
                        + after
                        + 1;
                    at = element.end;
                    break;
                }
                search = after;
            }
        }
        result.elements.push(element);
    }
    Ok(result)
}
