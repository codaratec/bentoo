// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The Bento authors
//
// GATE 1 and release pins for native tooling: is this file's runtime a genuine Bento release?
// (bento/connect K5, security §13–§18, §36 and the 2026-10-21 grammar ruling.)
//
// A PORT of kernel/src/gate1.ts, the reference. It is held to the conformance
// corpus in home/fixtures/gate1/ (tests/native_release_pins.rs): a row this port reads
// differently is a finding for kernel and security, never something to "fix"
// on one side alone.
//
// Port notes, where Rust and JavaScript could differ:
// - Byte offsets are retained for source splices. Explicit *_utf16 offsets
//   exactly match JavaScript/CDP strings, including astral text before blocks.
// - The tag-name window is 256 UTF-16 units, as in the reference; see
//   parse_start_tag for the one place a surrogate pair could split there.
// - `\s` in the <meta http-equiv> rule is JavaScript's set (js_space).
// - The input must be UTF-8; anything else is UNKNOWN.
//
// Scanner logic is adapted from the audited home/desktop/gate1 port. Hashing
// and release derivation remain independent of DOM/browser serializers.

use base64::{engine::general_purpose::STANDARD as B64, Engine};

use serde_json::Value;
use sha2::{Digest, Sha256};

// --- small helpers mirroring JavaScript ------------------------------------------

/// JavaScript's `\s`: WhiteSpace and LineTerminator (ECMA-262 §22.2.2.9).
pub fn js_space(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\u{0B}' | '\u{0C}' | '\r' | ' ' | '\u{A0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200A}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{202F}'
                | '\u{205F}'
                | '\u{3000}'
                | '\u{FEFF}'
    )
}

fn find_from(h: &str, needle: &str, from: usize) -> Option<usize> {
    h.get(from..)?.find(needle).map(|k| k + from)
}

/// sha256 HEX of a string's UTF-8 bytes: the encoding of every `blocks` pin.
pub fn sha256hex(s: &str) -> String {
    Sha256::digest(s.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// 'sha256-' + BASE64: the CSP encoding of every `scriptSrc` pin. Never compare it to a hex pin.
pub fn csp_hash(s: &str) -> String {
    format!("sha256-{}", B64.encode(Sha256::digest(s.as_bytes())))
}

// --- the scanner ---------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct Block<'a> {
    pub tag: &'static str,
    pub attrs: &'a str,
    /// the raw text, ending at the first `</script` / `</style` in any case
    pub text: &'a str,
    /// offset of the start tag's "<"
    pub tag_start: usize,
    /// offset of the text's first character
    pub start: usize,
    /// offset just past the end tag's ">", as the tokenizer ends it
    pub end: usize,
    pub tag_start_utf16: usize,
    pub start_utf16: usize,
    pub end_utf16: usize,
    pub type_: Option<String>,
    pub id: Option<String>,
    pub src: Option<String>,
    pub preview: bool,
    /// the start tag repeats an attribute name, or uses "/" between attributes (Bento writes neither)
    pub duplicate: bool,
    pub slash: bool,
}

/// The HTML tokenizer's whitespace between attributes: tab, LF, FF, CR, space.
fn html_ws(b: u8) -> bool {
    matches!(b, b'\t' | b'\n' | 0x0C | b'\r' | b' ')
}

/// ASCII-only case fold: the HTML spec's, and LENGTH-PRESERVING (the reference's asciiLower).
pub fn ascii_lower(s: &str) -> String {
    s.to_ascii_lowercase()
}

/// A start tag's attributes, read the way the HTML tokenizer reads them.
#[derive(Debug, Clone)]
pub struct StartTag {
    pub name: String,
    /// in source order; the FIRST of duplicate names wins
    pub attrs: Vec<(String, String)>,
    pub duplicate: bool,
    pub slash: bool,
    /// the offset just past the closing '>'
    pub end: usize,
}

impl StartTag {
    pub fn get(&self, n: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k == n)
            .map(|(_, v)| v.as_str())
    }
}

/// The reference's parseStartTag(). Whitespace OR "/" separates attributes; a
/// quoted value ends one even with no separator after it; a leading "=" is part
/// of a name; names fold ASCII case and NUL becomes U+FFFD; the first duplicate
/// wins. None: not a start tag, or unterminated.
///
/// The tag name is `^([a-zA-Z][^\t\n\f\r />]*)` over 256 UTF-16 units from its first character (read_tag).
/// If that boundary bisects an astral scalar, keep its non-ASCII diagnostic
/// spelling so the malformed-name rule still refuses it; an ASCII prefix must
/// never make a reference-rejected name look genuine. Source byte boundaries
/// and every block's explicit JavaScript UTF-16 offsets remain exact.
pub fn parse_start_tag(html: &str, i: usize) -> Option<StartTag> {
    if html.as_bytes().get(i) != Some(&b'<') {
        return None;
    }
    read_tag(html, i + 1)
}

/// An END tag, read exactly like a start tag: the tokenizer parses attributes
/// in end tags too, quoted values included, so `</p a="><b c='">` ends at its
/// SECOND ">". None if `i` isn't "</" and a letter, or it's unterminated.
pub fn parse_end_tag(html: &str, i: usize) -> Option<StartTag> {
    let b = html.as_bytes();
    if b.get(i) != Some(&b'<') || b.get(i + 1) != Some(&b'/') {
        return None;
    }
    read_tag(html, i + 2)
}

/// A tag's name and attributes, from its name's first character (the
/// reference's readTag; the name window is 256 UTF-16 units from `at`).
fn read_tag(html: &str, at: usize) -> Option<StartTag> {
    let b = html.as_bytes();
    if !b.get(at).is_some_and(|c| c.is_ascii_alphabetic()) {
        return None;
    }
    let mut units = 0usize;
    let mut j = at;
    for c in html[at..].chars() {
        if matches!(c, '\t' | '\n' | '\u{0C}' | '\r' | ' ' | '/' | '>') {
            break;
        }
        if units == 256 {
            break;
        }
        // JavaScript can bisect a surrogate pair at the 256-unit boundary.
        // Retain this non-ASCII scalar in our diagnostic name so that the
        // malformed-name guard cannot accidentally accept its ASCII prefix.
        if units + c.len_utf16() > 256 {
            j += c.len_utf8();
            break;
        }
        units += c.len_utf16();
        j += c.len_utf8();
    }
    let name = ascii_lower(&html[at..j]);
    let (mut attrs, mut duplicate, mut slash): (Vec<(String, String)>, bool, bool) =
        (vec![], false, false);
    while j < b.len() {
        let c = b[j];
        if html_ws(c) {
            j += 1;
            continue;
        }
        if c == b'/' {
            slash = true;
            j += 1;
            continue;
        }
        if c == b'>' {
            return Some(StartTag {
                name,
                attrs,
                duplicate,
                slash,
                end: j + 1,
            });
        }
        // the name: a leading "=" is part of it; it ends at whitespace, "/", ">" or "="
        let mut k = j;
        if b[k] == b'=' {
            k += 1
        }
        while k < b.len() && !html_ws(b[k]) && b[k] != b'/' && b[k] != b'>' && b[k] != b'=' {
            k += 1
        }
        let aname = ascii_lower(&html[j..k]).replace('\0', "\u{FFFD}");
        let mut value = String::new();
        let mut p = k;
        while p < b.len() && html_ws(b[p]) {
            p += 1
        }
        if b.get(p) == Some(&b'=') {
            p += 1;
            while p < b.len() && html_ws(b[p]) {
                p += 1
            }
            match b.get(p) {
                Some(&q @ (b'"' | b'\'')) => {
                    let close = find_from(html, if q == b'"' { "\"" } else { "'" }, p + 1)?;
                    value = html[p + 1..close].to_string();
                    k = close + 1;
                }
                _ => {
                    let mut e = p;
                    while e < b.len() && !html_ws(b[e]) && b[e] != b'>' {
                        e += 1
                    }
                    value = html[p..e].to_string();
                    k = e;
                }
            }
        }
        if attrs.iter().any(|(n, _)| *n == aname) {
            duplicate = true
        } else {
            attrs.push((aname, value))
        }
        j = k;
    }
    None // unterminated
}

/// Elements whose content is TEXT to a browser, never tags, up to their real end tag.
const RAW_TEXT: [&str; 4] = ["script", "style", "textarea", "title"];

/// `^[a-z][a-z0-9-]*$`: the only tag names Bento writes.
fn plain_tag_name(n: &str) -> bool {
    let b = n.as_bytes();
    !b.is_empty()
        && b[0].is_ascii_lowercase()
        && b.iter()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'-')
}

/// Where a raw-text element really ends: "</name" followed by whitespace, "/",
/// ">" or the end of the file. "</scriptx>" is text, not its end.
/// A "<" that could start markup in foreign content: before an ASCII letter, "!", "/" or "?".
fn markup_start(text: &[u8]) -> bool {
    text.windows(2)
        .any(|w| w[0] == b'<' && (w[1].is_ascii_alphabetic() || matches!(w[1], b'!' | b'/' | b'?')))
}

fn raw_text_end(lower: &str, name: &str, from: usize) -> Option<usize> {
    let needle = format!("</{name}");
    let mut at = from;
    while let Some(k) = find_from(lower, &needle, at) {
        match lower.as_bytes().get(k + needle.len()) {
            None => return Some(k),
            Some(&c) if html_ws(c) || c == b'/' || c == b'>' => return Some(k),
            _ => at = k + 2,
        }
    }
    None
}

/// ONE walk over the file in document order, tag by tag, as a browser's
/// tokenizer meets them (the reference's walk()). Blocks and markup problems
/// come from the same reading, so a "<style" inside another tag's name (a tag a
/// browser reads as "meta<style") can never be taken for a style element.
fn walk(html: &str) -> (Vec<Block<'_>>, Vec<String>) {
    let (mut blocks, mut problems) = (vec![], vec![]);
    // getElementById matches an element of any kind by its id, numeric character
    // references decoded: exactly one element may carry each UNIQUE_IDS id.
    let mut code_ids: Vec<(String, usize)> = vec![];
    let lower = ascii_lower(html);
    let b = html.as_bytes();
    let mut i = 0;
    while let Some(at) = find_from(html, "<", i) {
        i = at;
        if html[i..].starts_with("<!--") {
            // "<!-->" and "<!--->" are whole (empty) comments to a browser
            if html[i..].starts_with("<!-->") {
                i += 5;
                continue;
            }
            if html[i..].starts_with("<!--->") {
                i += 6;
                continue;
            }
            // a comment ends at "-->" or "--!>", whichever comes first
            let (dash, bang) = (
                find_from(html, "-->", i + 4),
                find_from(html, "--!>", i + 4),
            );
            let end = match (dash, bang) {
                (Some(d), Some(x)) => Some(d.min(x)),
                (d, x) => d.or(x),
            };
            if lower[i + 4..end.unwrap_or(html.len())].contains("<script") {
                problems.push("a comment holds a <script>".into())
            }
            let Some(end) = end else {
                problems.push("an unterminated comment".into());
                break;
            };
            i = end + if Some(end) == bang { 4 } else { 3 };
            continue;
        }
        if b.get(i + 1) == Some(&b'/') && b.get(i + 2).is_some_and(|c| c.is_ascii_alphabetic()) {
            // an end tag: tokenized with the start tag's attribute rules (see parse_end_tag)
            let Some(et) = parse_end_tag(html, i) else {
                problems.push("an unterminated end tag".into());
                break;
            };
            if !plain_tag_name(&et.name) {
                problems.push(format!(
                    "an end tag named {}",
                    serde_json::to_string(&et.name).unwrap_or_default()
                ))
            }
            // a browser drops them, but they move where the tag ends: Bento writes none
            if !et.attrs.is_empty() {
                problems.push(format!("an end tag </{}> carrying attributes", et.name))
            }
            i = et.end;
            continue;
        }
        if html[i..].starts_with("</>") {
            i += 3;
            continue;
        } // ignored entirely
          // "<![CDATA[" ends differently inside <svg>: Bento writes no "<!" but comments and the doctype
        if b.get(i + 1) == Some(&b'!') && !lower[i..].starts_with("<!doctype") {
            problems.push("a \"<!\" that is neither a comment nor the doctype".into())
        }
        if matches!(b.get(i + 1), Some(b'/' | b'!' | b'?')) {
            // a doctype or a bogus comment: it ends at the first ">", quotes or not
            let Some(end) = find_from(html, ">", i + 2) else {
                problems.push("an unterminated tag".into());
                break;
            };
            i = end + 1;
            continue;
        }
        if !b.get(i + 1).is_some_and(|c| c.is_ascii_alphabetic()) {
            i += 1;
            continue;
        } // a "<" that starts no tag is text
        let Some(tag) = parse_start_tag(html, i) else {
            problems.push("an unterminated start tag".into());
            break;
        };
        let name = tag.name.clone();
        if !plain_tag_name(&name) {
            problems.push(format!(
                "a start tag named {}",
                serde_json::to_string(&name).unwrap_or_default()
            ))
        }
        if ["iframe", "object", "embed", "base"].contains(&name.as_str()) {
            problems.push(format!("a <{name}>"))
        }
        // raw text to a browser, so "<!--" in them starts no comment: Bento writes none
        if ["xmp", "noembed", "noframes", "noscript", "plaintext"].contains(&name.as_str()) {
            problems.push(format!("a <{name}>"))
        }
        if name == "meta" && tag.get("http-equiv").is_some_and(meta_kind) {
            problems.push("a <meta> refresh or CSP".into())
        }
        // a browser decodes character references first: "&#114;efresh" IS a refresh.
        // Bento writes no "&" in an http-equiv, so any is refused.
        if name == "meta" && tag.get("http-equiv").is_some_and(|v| v.contains('&')) {
            problems.push("a <meta> http-equiv carrying a character reference".into())
        }
        if let Some(raw_id) = tag.get("id") {
            let id = decode_numeric_refs(raw_id);
            if UNIQUE_IDS.contains(&id.as_str()) {
                match code_ids.iter_mut().find(|(k, _)| *k == id) {
                    Some(e) => e.1 += 1,
                    None => code_ids.push((id, 1)),
                }
            }
        }
        if tag.attrs.iter().any(|(n, _)| n.starts_with("on")) {
            problems.push(format!("an on*= attribute on <{name}>"))
        }
        // markup that reaches the network or sends what a person types (kernel/src/gate1.ts)
        if name == "form" {
            problems.push("a <form>".into())
        }
        if tag.get("ping").is_some() {
            problems.push(format!("a ping= attribute on <{name}>"))
        }
        if (name == "use" || name == "image" || name == "feimage")
            && ["href", "xlink:href"]
                .iter()
                .any(|n| tag.get(n).is_some_and(|v| !local_ref(v)))
        {
            problems.push(format!("a <{name}> whose href is not \"#…\" or data:"))
        }
        if name == "link"
            && !(ascii_lower(tag.get("rel").unwrap_or(""))
                .trim_matches(|c| matches!(c, '\t' | '\n' | '\x0C' | '\r' | ' '))
                == "icon"
                && is_data_url(tag.get("href").unwrap_or("")))
        {
            problems.push("a <link> other than a data: icon".into())
        }
        if name == "script" && (tag.duplicate || tag.slash) {
            problems.push(format!(
                "a <script> start tag with a {} (Bento writes neither)",
                if tag.duplicate {
                    "duplicate attribute"
                } else {
                    "\"/\" between attributes"
                }
            ));
        }
        if let Some(raw) = RAW_TEXT.iter().find(|r| **r == name) {
            let Some(close) = raw_text_end(&lower, raw, tag.end) else {
                problems.push(format!("an unterminated <{name}>"));
                break;
            };
            // Text only in HTML: inside <svg> or <math> these hold TAGS (<title> is
            // an integration point, <img> breaks out of <style>), and a token walk
            // can't tell the context. Refuse any "<" that could start markup.
            if *raw != "script" && markup_start(&html.as_bytes()[tag.end..close]) {
                problems.push(format!(
                    "a <{name}> holds markup, which is a tag inside <svg> or <math>"
                ))
            }
            if *raw == "script" || *raw == "style" {
                let Some(et) = parse_end_tag(html, close) else {
                    problems.push(format!("an unterminated </{name}>"));
                    break;
                };
                let tagname: &'static str = if *raw == "script" { "script" } else { "style" };
                blocks.push(Block {
                    tag: tagname,
                    attrs: &html[i..tag.end],
                    text: &html[tag.end..close],
                    tag_start: i,
                    start: tag.end,
                    end: et.end,
                    tag_start_utf16: 0,
                    start_utf16: 0,
                    end_utf16: 0,
                    type_: tag.get("type").map(str::to_string),
                    id: tag.get("id").map(str::to_string),
                    src: tag.get("src").map(str::to_string),
                    preview: tag.get("data-bento-preview").is_some(),
                    duplicate: tag.duplicate,
                    slash: tag.slash,
                });
            }
            i = close; // its end tag is judged next, as an end tag
            continue;
        }
        i = tag.end;
    }
    for (id, n) in &code_ids {
        if *n > 1 {
            problems.push(format!("{n} elements carry the id {id} (exactly one may)"))
        }
    }
    let (mut byte, mut units) = (0, 0);
    for block in &mut blocks {
        for (at, out) in [
            (block.tag_start, &mut block.tag_start_utf16),
            (block.start, &mut block.start_utf16),
            (block.end, &mut block.end_utf16),
        ] {
            units += html[byte..at].encode_utf16().count();
            byte = at;
            *out = units;
        }
    }
    (blocks, problems)
}

/// An attribute value with its NUMERIC character references decoded, as a browser
/// decodes them (kernel/src/gate1.ts decodeNumericRefs): "&#" and decimal digits, or
/// "&#x"/"&#X" and hex digits, the ";" optional; zero, a surrogate or past U+10FFFF
/// is U+FFFD. Named references stay as written: none decodes to a code id's
/// characters. Exact for every ASCII result.
/// A URL attribute's value as a browser reads it: a raw NUL is already U+FFFD (the
/// tokenizer's doing, and the URL parser does not trim it), then numeric references
/// decoded, C0 controls and spaces trimmed.
fn url_value(v: &str) -> String {
    decode_numeric_refs(&v.replace('\0', "\u{FFFD}"))
        .trim_matches(|c: char| c <= '\u{20}')
        .to_string()
}
/// A data: URL, the scheme compared ASCII case-insensitively.
fn is_data_url(v: &str) -> bool {
    url_value(v)
        .get(..5)
        .is_some_and(|p| p.eq_ignore_ascii_case("data:"))
}
/// "#…" (this document) or a data: URL: the only hrefs a <use>/<image> may carry.
fn local_ref(v: &str) -> bool {
    url_value(v).starts_with('#') || is_data_url(v)
}

pub fn decode_numeric_refs(v: &str) -> String {
    let b = v.as_bytes();
    let mut out = String::with_capacity(v.len());
    let (mut i, mut copied) = (0, 0);
    while i < b.len() {
        if b[i] == b'&' && b.get(i + 1) == Some(&b'#') {
            let mut j = i + 2;
            let hex = matches!(b.get(j), Some(b'x' | b'X'));
            if hex {
                j += 1
            }
            let start = j;
            let (mut n, mut over) = (0u64, false);
            while let Some(d) = b
                .get(j)
                .and_then(|c| (*c as char).to_digit(if hex { 16 } else { 10 }))
            {
                if !over {
                    n = n * if hex { 16 } else { 10 } + d as u64;
                    if n > 0x10FFFF {
                        over = true
                    }
                }
                j += 1;
            }
            if j > start {
                if b.get(j) == Some(&b';') {
                    j += 1
                }
                out.push_str(&v[copied..i]);
                out.push(if over || n == 0 {
                    '\u{FFFD}'
                } else {
                    char::from_u32(n as u32).unwrap_or('\u{FFFD}')
                });
                i = j;
                copied = j;
                continue;
            }
        }
        i += 1;
    }
    out.push_str(&v[copied..]);
    out
}

/// Every <script> and <style> element in the file, with its raw text, in document order.
pub fn scan_blocks(html: &str) -> Vec<Block<'_>> {
    walk(html).0
}

// --- the grammar (security, 2026-10-21) ------------------------------------------

/// The ids the loader reads its code from (kernel/src/gate1.ts CODE_IDS).
pub const CODE_IDS: [&str; 2] = ["bento-rt", "bento-rt-css"];
/// Ids exactly one element may carry: the code ids and the document block (kernel/src/gate1.ts UNIQUE_IDS).
pub const UNIQUE_IDS: [&str; 3] = ["bento-rt", "bento-rt-css", "bento-doc"];

pub const DATA_TYPES: [&str; 5] = [
    "application/bento+json",
    "application/bento+lang",
    "bento/deflate-b64",
    "bento/deflate-b86",
    "bento/lzma-b91",
];

/// A <script> is inert ONLY if its type is exactly one of Bento's data types and it has no src.
pub fn is_data_script(b: &Block) -> bool {
    b.tag == "script"
        && b.src.is_none()
        && b.type_.as_deref().is_some_and(|t| DATA_TYPES.contains(&t))
}

/// Every script that isn't one of Bento's data blocks.
pub fn executable_scripts<'a, 'b>(blocks: &'b [Block<'a>]) -> Vec<&'b Block<'a>> {
    blocks
        .iter()
        .filter(|b| b.tag == "script" && !is_data_script(b))
        .collect()
}

/// `/^\s*(refresh|content-security-policy)\s*$/i`, with JavaScript's `\s`.
fn meta_kind(v: &str) -> bool {
    let t = v.trim_matches(js_space).to_ascii_lowercase();
    t == "refresh" || t == "content-security-policy"
}

/// Markup a genuine Bento file never carries, outside a script or style element's own text.
/// Returns the problems; empty = none.
pub fn markup_problems(html: &str) -> Vec<String> {
    let (blocks, mut problems) = walk(html);
    for bl in blocks
        .iter()
        .filter(|b| is_data_script(b) && b.text.contains('<'))
    {
        problems.push(format!(
            "the {} block contains \"<\"",
            bl.type_.as_deref().unwrap_or("")
        ));
    }
    // defence in depth: Bento writes no U+0000 anywhere (kernel/src/gate1.ts)
    if html.contains('\0') {
        problems.push("a raw NUL character (Bento writes none)".into())
    }
    problems
}

/// The exact version-1 JSON shape returned by scripts/lib/release-pins.mjs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pins {
    pub rt: String,
    pub rt_css: String,
    pub loader: String,
    pub remover: Option<String>,
    pub script_src: Vec<String>,
}
impl Pins {
    pub fn validate(&self) -> Result<(), String> {
        let mut executable = vec![self.loader.as_str()];
        if let Some(remover) = &self.remover {
            executable.push(remover);
        }
        for hash in [self.rt.as_str(), self.rt_css.as_str()]
            .into_iter()
            .chain(executable.iter().copied())
        {
            if hash.len() != 64
                || !hash
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            {
                return Err("release-pins: block hashes must be lowercase SHA-256 hex".into());
            }
        }
        if self.script_src.len() != executable.len() {
            return Err(
                "release-pins: CSP hashes must match the loader and optional remover".into(),
            );
        }
        for (source, hash) in self.script_src.iter().zip(executable) {
            let bytes = (0..32)
                .map(|i| u8::from_str_radix(&hash[2 * i..2 * i + 2], 16).expect("validated hex"))
                .collect::<Vec<_>>();
            if *source != format!("sha256-{}", B64.encode(bytes)) {
                return Err("release-pins: CSP hash differs from its executable block hash".into());
            }
        }
        Ok(())
    }
    pub fn to_json(&self) -> Value {
        // Preserve the original assignment order, including loader/remover
        // before the two code ids. JSON is later embedded in signed bytes.
        let mut blocks = serde_json::Map::new();
        blocks.insert("loader".into(), Value::String(self.loader.clone()));
        blocks.insert(
            "remover".into(),
            self.remover
                .as_ref()
                .map_or(Value::Null, |s| Value::String(s.clone())),
        );
        blocks.insert("bento-rt".into(), Value::String(self.rt.clone()));
        blocks.insert("bento-rt-css".into(), Value::String(self.rt_css.clone()));
        serde_json::json!({"v":1,"blocks":blocks,"scriptSrc":self.script_src})
    }
    pub fn from_json(v: &Value) -> Result<Self, String> {
        let fail = || "release-pins: malformed version-1 pins".to_string();
        if v["v"] != 1 {
            return Err(fail());
        }
        let b = &v["blocks"];
        let remover = match b.get("remover") {
            Some(Value::Null) => None,
            Some(Value::String(s)) => Some(s.clone()),
            _ => return Err(fail()),
        };
        let pins = Self {
            rt: b["bento-rt"].as_str().ok_or_else(fail)?.into(),
            rt_css: b["bento-rt-css"].as_str().ok_or_else(fail)?.into(),
            loader: b["loader"].as_str().ok_or_else(fail)?.into(),
            remover,
            script_src: v["scriptSrc"]
                .as_array()
                .ok_or_else(fail)?
                .iter()
                .map(|s| s.as_str().map(str::to_owned).ok_or_else(fail))
                .collect::<Result<_, _>>()?,
        };
        pins.validate()?;
        Ok(pins)
    }
}

/// Compare every code block and executable against ONE release's pins.
/// No early successful return: a foreign second block is always judged too.
pub fn check_against_pins(html: &str, pins: &Pins) -> Vec<String> {
    let mut problems = markup_problems(html);
    let blocks = scan_blocks(html);
    for (id, pin) in [("bento-rt", &pins.rt), ("bento-rt-css", &pins.rt_css)] {
        let found = blocks
            .iter()
            .filter(|b| b.id.as_deref() == Some(id))
            .collect::<Vec<_>>();
        if found.len() != 1 {
            problems.push(format!(
                "{} #{id} blocks (exactly one expected)",
                found.len()
            ))
        } else if sha256hex(found[0].text) != *pin {
            problems.push(format!("#{id} does not match"))
        }
    }
    let exec = executable_scripts(&blocks);
    let hashes = exec.iter().map(|b| sha256hex(b.text)).collect::<Vec<_>>();
    for (block, hash) in exec.iter().zip(&hashes) {
        let allowed = !pins.loader.is_empty() && hash == &pins.loader
            || pins
                .remover
                .as_ref()
                .is_some_and(|p| !p.is_empty() && hash == p);
        if block.src.is_some() || !allowed {
            problems.push(format!(
                "an executable script that is neither the pinned loader nor the remover ({})",
                match &block.src {
                    Some(src) => format!("src={src}"),
                    None => format!("{}B", block.text.encode_utf16().count()),
                }
            ));
        }
    }
    let count = |hash: &str| hashes.iter().filter(|h| *h == hash).count();
    match count(&pins.loader) {
        0 => problems.push("no pinned loader".into()),
        1 => {}
        _ => problems.push("more than one loader".into()),
    }
    if pins
        .remover
        .as_ref()
        .is_some_and(|p| !p.is_empty() && count(p) > 1)
    {
        problems.push("more than one remover".into())
    }
    problems
}

/// Derive release pins from a built shell and a REAL browser-saved document.
/// Hash raw block text as UTF-8, never inflated bytes or serialized markup.
pub fn derive_pins(shell_html: &str, saved_html: &str, historic: bool) -> Result<Pins, String> {
    let fail = |message: String| format!("release-pins: {message}");
    let shell = scan_blocks(shell_html);
    let saved = scan_blocks(saved_html);
    for (what, html) in [("built shell", shell_html), ("saved file", saved_html)] {
        let bad = markup_problems(html);
        if !bad.is_empty() {
            return Err(fail(format!(
                "the {what} carries markup a genuine file never does: {}",
                bad.join("; ")
            )));
        }
    }
    let shell_exec = executable_scripts(&shell);
    if shell_exec.len() != 1 {
        return Err(fail(format!(
            "the built shell has {} executable inline scripts; exactly one (the loader) expected",
            shell_exec.len()
        )));
    }
    let loader = shell_exec[0].text;
    let saved_exec = executable_scripts(&saved);
    let removers = saved_exec.iter().filter(|b| b.preview).collect::<Vec<_>>();
    let loaders = saved_exec.iter().filter(|b| !b.preview).collect::<Vec<_>>();
    if loaders.len() != 1 || loaders[0].text != loader {
        return Err(fail(
            "the saved file does not carry exactly the shell's loader, byte for byte".into(),
        ));
    }
    if removers.len() > 1 || removers.is_empty() && !historic {
        return Err(fail(format!("the saved file has {} preview removers; exactly one expected (save a document that gets a preview)",removers.len())));
    }
    let remover = removers.first().map(|b| b.text);
    let mut code = vec![];
    for id in CODE_IDS {
        let a = shell
            .iter()
            .filter(|b| b.id.as_deref() == Some(id))
            .collect::<Vec<_>>();
        let b = saved
            .iter()
            .filter(|b| b.id.as_deref() == Some(id))
            .collect::<Vec<_>>();
        for (what, len) in [("built shell", a.len()), ("saved file", b.len())] {
            if len != 1 {
                return Err(fail(format!(
                    "the {what} has {len} #{id} blocks; exactly one expected"
                )));
            }
        }
        if a[0].text != b[0].text {
            return Err(fail(format!("#{id} changed between the shell and a saved file: code blocks must survive a save byte for byte")));
        }
        code.push(sha256hex(a[0].text));
    }
    let mut script_src = vec![csp_hash(loader)];
    if let Some(remover) = remover {
        script_src.push(csp_hash(remover))
    }
    Ok(Pins {
        rt: code.remove(0),
        rt_css: code.remove(0),
        loader: sha256hex(loader),
        remover: remover.map(sha256hex),
        script_src,
    })
}

/// The served host's hash-pinned policy; JavaScript eval and workers stay shut.
pub fn host_policy(pins: &Pins, frame_ancestors: &str) -> Result<String, String> {
    pins.validate()?;
    Ok([
        "default-src 'none'".to_owned(),
        format!(
            "script-src {} blob: 'wasm-unsafe-eval'",
            pins.script_src
                .iter()
                .map(|s| format!("'{s}'"))
                .collect::<Vec<_>>()
                .join(" ")
        ),
        "style-src 'unsafe-inline'".into(),
        "img-src data: blob: https:".into(),
        "media-src data: blob: https:".into(),
        "font-src data: blob:".into(),
        "connect-src https://bento.page https://sync.bento.page wss://sync.bento.page".into(),
        "frame-src https:".into(),
        "object-src 'none'".into(),
        "base-uri 'none'".into(),
        "form-action 'none'".into(),
        "worker-src 'none'".into(),
        format!("frame-ancestors {frame_ancestors}"),
    ]
    .join("; "))
}
