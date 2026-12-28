// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Independent port of the legacy release/CI shell conformance gate. Unlike
//! the packer's stricter gate, this also accepts historical uncompressed shells.
use regex::Regex;
use serde::{de::IgnoredAny, Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    fmt, fs,
    io::{self, Cursor, Read, Write},
    path::{Path, PathBuf},
};

const CLOSE: &str = concat!("</scr", "ipt>");
const DOC_OPEN: &str = "<script type=\"application/bento+json\" id=\"bento-doc\">";
const TYPES: [&str; 3] = ["bento/deflate-b64", "bento/deflate-b86", "bento/lzma-b91"];
const FORBIDDEN: [&str; 5] = [concat!("</scr", "ipt"), "<!--", "-->", "]]>", "${"];
const MAX_SHELL: usize = 64 * 1024 * 1024;
const MAX_PAYLOAD: usize = 256 * 1024 * 1024;
const WS: &str = r"[\x09-\x0d\x20\u{00a0}\u{1680}\u{2000}-\u{200a}\u{2028}\u{2029}\u{202f}\u{205f}\u{3000}\u{feff}]";
pub const AUTHORITIES: [(&str, &str); 5] = [
    (
        "scripts/shell-gate.mjs",
        "50a48ef7af4f8acd00d82e113c0b80df38b60a47f3967df926aab4e31225ceee",
    ),
    (
        "scripts/lib/payload.mjs",
        "7976763ffbcee58272d1711d65b062dabbe8d6f1e85abbf1e59b6c972c1cb897",
    ),
    (
        "scripts/lib/b86.mjs",
        "f5500c544df9b89fe1e571e1fa02daaeed642cc117ed8bba5b31f281d1425be6",
    ),
    (
        "scripts/lib/b91.mjs",
        "a33008c31c2088228fe58c8352370dc9f152da55ac7740acbeb3cf15a750411f",
    ),
    (
        "scripts/lib/unlzma.js",
        "3320575e80ca1ddab29903437ff4e501e00ac73fe980f37c415ca360eddc9565",
    ),
];
#[derive(Debug)]
pub struct GateError {
    pub exit_code: i32,
    pub message: String,
}
impl fmt::Display for GateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}
impl std::error::Error for GateError {}
fn fail(message: impl fmt::Display) -> GateError {
    GateError {
        exit_code: 1,
        message: format!("GATE: {message}"),
    }
}
fn usage(message: impl fmt::Display) -> GateError {
    GateError {
        exit_code: 2,
        message: message.to_string(),
    }
}
fn rx(pattern: &str) -> Regex {
    Regex::new(&pattern.replace(r"\s", WS)).expect("authored gate regex")
}
fn js_whitespace(c: char) -> bool {
    matches!(c, '\u{0009}'..='\u{000d}' | '\u{0020}' | '\u{00a0}' | '\u{1680}' | '\u{2000}'..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}')
}
fn trimmed(text: &str) -> &str {
    text.trim_matches(js_whitespace)
}
fn doc_re() -> Regex {
    rx(&format!(
        "{}(?s:.*?){}",
        regex::escape(DOC_OPEN),
        regex::escape(CLOSE)
    ))
}
fn escaped(value: &Value) -> String {
    value.to_string().replace('<', "\\u003c")
}
#[derive(Debug)]
pub struct Script<'a> {
    pub id: &'a str,
    pub kind: &'a str,
    pub text: &'a str,
}
pub fn scan_scripts(html: &str) -> Result<Vec<Script<'_>>, GateError> {
    let open = rx(r"(?i-u:<script)(?-u:\b)([^>]*)>");
    let close = rx(r"(?i-u:</script)(?:\s|/|>)");
    let id = rx(r#"(?i-u:\bid=")([^"]*)""#);
    let kind = rx(r#"(?i-u:\btype=")([^"]*)""#);
    let mut scripts = vec![];
    let mut at = 0;
    while let Some(found) = open.captures(&html[at..]) {
        let tag = found.get(0).unwrap();
        let start = at + tag.start();
        let body_start = at + tag.end();
        let end = close.find(&html[body_start..]).ok_or_else(|| {
            fail(format!(
                "unterminated <script> at offset {}",
                html[..start].encode_utf16().count()
            ))
        })?;
        let attrs = found.get(1).unwrap().as_str();
        scripts.push(Script {
            id: id
                .captures(attrs)
                .and_then(|m| m.get(1))
                .map_or("", |m| m.as_str()),
            kind: kind
                .captures(attrs)
                .and_then(|m| m.get(1))
                .map_or("", |m| m.as_str()),
            text: &html[body_start..body_start + end.start()],
        });
        // Each closer delimiter is one UTF-16 unit, including all JS spaces.
        at = body_start + end.end();
    }
    Ok(scripts)
}
fn splice(html: &str, label: &str) -> Result<String, GateError> {
    let re = doc_re();
    let block = re
        .find(html)
        .ok_or_else(|| fail(format!("#bento-doc block not found/extractable ({label})")))?;
    let opens = rx(r"<script(?:\s|>)").find_iter(html).count();
    let closes = html.matches(CLOSE).count();
    if opens != closes {
        return Err(fail(format!(
            "script tag imbalance {opens}/{closes} ({label})"
        )));
    }
    let fake = escaped(&json!({"format":"bento/slides","probe":"<tag> & </close>"}));
    let spliced = format!(
        "{}{DOC_OPEN}\n{fake}\n{CLOSE}{}",
        &html[..block.start()],
        &html[block.end()..]
    );
    if !spliced.contains(&fake) {
        return Err(fail(format!("splice failed ({label})")));
    }
    if rx(r"<script(?:\s|>)").find_iter(&spliced).count() != spliced.matches(CLOSE).count() {
        return Err(fail(format!("spliced document imbalanced ({label})")));
    }
    Ok(spliced)
}
fn check_data<'a>(html: &'a str, label: &str) -> Result<Vec<Script<'a>>, GateError> {
    let blocks = scan_scripts(html)?
        .into_iter()
        .filter(|s| s.kind.starts_with("application/bento+"))
        .collect::<Vec<_>>();
    let docs = blocks.iter().filter(|s| s.id == "bento-doc").count();
    if docs != 1 {
        return Err(fail(format!(
            "expected exactly one #bento-doc, found {docs} ({label})"
        )));
    }
    let mut ids = BTreeSet::new();
    for block in &blocks {
        if !block.id.is_empty() && !ids.insert(block.id) {
            return Err(fail(format!("duplicate block id {} ({label})", block.id)));
        }
        let where_ = format!(
            "{}#{} ({label})",
            block.kind,
            if block.id.is_empty() {
                "(no id)"
            } else {
                block.id
            }
        );
        if block.text.contains('<') {
            return Err(fail(format!(
                "unescaped \"<\" in {where_} — must be written as \\u003c"
            )));
        }
        let text = trimmed(block.text);
        if text.is_empty() {
            continue;
        }
        // Validate JSON syntax without converting numbers or surrogate escapes.
        // This preserves JSON.parse's acceptance of 1e400 and lone \uD800.
        let mut parser = serde_json::Deserializer::from_str(text);
        IgnoredAny::deserialize(&mut parser)
            .and_then(|_| parser.end())
            .map_err(|error| fail(format!("{where_} is not parseable JSON: {error}")))?;
    }
    Ok(blocks)
}
fn attr(text: &str) -> String {
    text.replace('&', "&amp;").replace('"', "&quot;")
}
fn adversarial_pack() -> Value {
    json!({
        "app":"slides","version":"9.9.9","lang":"zz-Adv&\"ersarial","label":"한국어 · 日本語 · Ελληνικά · «Z» 🎌",
        "strings":{"Save":CLOSE,"Open":format!("{DOC_OPEN}{{\"format\":\"bento/slides\",\"hijacked\":true}}{CLOSE}"),
        "Close":concat!("</SCRIPT\t> ","</scr","ipt/ <script> <!-- --> <![CDATA["),"Quotes":"\"'`\\ & &amp; &quot; \u{0000}\u{001f}","Separators":"a\u{2028}b\u{2029}c","RTL":"مرحبا — שלום"}
    })
}
fn pack_block(pack: &Value, escape: bool) -> String {
    let lang = pack["lang"].as_str().unwrap();
    format!(
        "<script type=\"application/bento+lang\" id=\"{}\" data-lang=\"{}\">\n{}\n{CLOSE}",
        attr(&format!("bento-lang-{lang}")),
        attr(lang),
        if escape {
            escaped(pack)
        } else {
            pack.to_string()
        }
    )
}
fn inserted_pack(html: &str, block: &str, before: bool) -> String {
    let marker = if before { DOC_OPEN } else { "</head>" };
    html.replacen(marker, &format!("{block}\n{marker}"), 1)
}
fn check_packs(shell: &str) -> Result<(), GateError> {
    let pack = adversarial_pack();
    let block = pack_block(&pack, true);
    let re = doc_re();
    let real_doc = re.find(shell).unwrap().as_str();
    for (before, label) in [
        (false, "pack after #bento-doc"),
        (true, "pack before #bento-doc"),
    ] {
        let html = inserted_pack(shell, &block, before);
        splice(&html, label)?;
        let blocks = check_data(&html, label)?;
        if re.find(&html).unwrap().as_str() != real_doc {
            return Err(fail(format!(
                "#bento-doc extraction hijacked by a pack ({label})"
            )));
        }
        let want = attr(&format!("bento-lang-{}", pack["lang"].as_str().unwrap()));
        let got = blocks
            .iter()
            .find(|s| s.id == want)
            .ok_or_else(|| fail(format!("pack block not found after insertion ({label})")))?;
        if trimmed(got.text) != escaped(&pack) {
            return Err(fail(format!(
                "pack block text changed on round-trip ({label})"
            )));
        }
        if serde_json::from_str::<Value>(got.text).map_err(fail)? != pack {
            return Err(fail(format!(
                "pack did not round-trip losslessly ({label})"
            )));
        }
        let spliced = splice(&html, &format!("{label} + splice"))?;
        if !spliced.contains(&block) {
            return Err(fail(format!(
                "pack block did not survive the doc splice ({label})"
            )));
        }
        check_data(&spliced, &format!("{label} + splice"))?;
    }
    let raw = pack_block(&pack, false);
    let mut caught = 0;
    for before in [false, true] {
        let html = inserted_pack(shell, &raw, before);
        if splice(&html, "unescaped control")
            .and_then(|_| check_data(&html, "unescaped control"))
            .is_err()
            || re.find(&html).map(|m| m.as_str()) != Some(real_doc)
        {
            caught += 1;
        }
    }
    if caught != 2 {
        return Err(fail(
            "negative control passed — the pack-block checks have no teeth",
        ));
    }
    Ok(())
}
fn preview(unsafe_: bool) -> String {
    if unsafe_ {
        return format!("<div data-bento-preview=\"1\"><div>{CLOSE} {DOC_OPEN}{{\"hijacked\":true}}{CLOSE}</div></div>");
    }
    format!("<div data-bento-preview=\"1\"><div style=\"position:fixed;left:0;top:0;background:#0D1B2E\"><div>&lt;/script&gt; &lt;script&gt;alert(1)&lt;/script&gt; &lt;script type=\"application/bento+json\" id=\"bento-doc\"&gt;{{\"hijacked\":true}}&lt;/script&gt;&lt;/noscript&gt; &lt;!-- --&gt; &lt;![CDATA[ &amp; &quot; ' ` \\ مرحبا שלום 🎌 a\u{2028}b\u{2029}c</div></div></div><script data-bento-preview=\"1\">/* remover */{CLOSE}")
}
fn with_preview(html: &str, preview: &str) -> String {
    if html.contains("<div id=\"bento-splash\"") {
        html.replacen(
            "<div id=\"app\">",
            &format!("{preview}\n    <div id=\"app\">"),
            1,
        )
    } else {
        html.replacen("</body>", &format!("{preview}\n</body>"), 1)
    }
}
fn check_previews(shell: &str) -> Result<(), GateError> {
    let re = doc_re();
    let real_doc = re.find(shell).unwrap().as_str();
    let preview = preview(false);
    let html = with_preview(shell, &preview);
    splice(&html, "preview-carrying shell")?;
    check_data(&html, "preview-carrying shell")?;
    if re.find(&html).unwrap().as_str() != real_doc {
        return Err(fail("#bento-doc extraction hijacked by a preview"));
    }
    let spliced = splice(&html, "preview-carrying shell + splice")?;
    if !spliced.contains(&preview) {
        return Err(fail("preview did not survive the doc splice"));
    }
    check_data(&spliced, "preview-carrying shell + splice")?;
    if splice(
        &with_preview(shell, &self::preview(true)),
        "unsafe preview control",
    )
    .is_ok()
    {
        return Err(fail(
            "negative control passed — the preview checks have no teeth",
        ));
    }
    Ok(())
}
fn decode64(text: &str) -> Vec<u8> {
    // Buffer.from(text, 'base64') accepts URL-safe digits, ignores other
    // characters, stops at padding, and discards an incomplete final byte.
    let mut bytes = vec![];
    let (mut bits, mut acc) = (0, 0u32);
    for byte in text.bytes() {
        let digit = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' => break,
            _ => continue,
        };
        acc = (acc << 6) | u32::from(digit);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            bytes.push((acc >> bits) as u8);
        }
    }
    bytes
}
fn decode86(text: &str) -> Result<Vec<u8>, GateError> {
    let alphabet = (b'!'..=b'~')
        .filter(|b| !b"<>&\"'\\-{ ".contains(b))
        .collect::<Vec<_>>();
    let units = text.encode_utf16().collect::<Vec<_>>();
    if units.len() % 5 == 1 {
        return Err(fail(
            "b86: a trailing single character cannot encode a byte",
        ));
    }
    let mut out = vec![];
    for group in units.chunks(5) {
        let mut value = 0u64;
        let mut nan = false;
        for at in 0..5 {
            let digit = if let Some(unit) = group.get(at) {
                if *unit >= 128 {
                    nan = true;
                    0
                } else {
                    alphabet
                        .iter()
                        .position(|b| u16::from(*b) == *unit)
                        .ok_or_else(|| fail("b86: bad character"))?
                }
            } else {
                85
            };
            value = value * 86 + digit as u64;
        }
        let bytes = if nan {
            [0; 4]
        } else {
            (value as u32).to_be_bytes()
        };
        out.extend_from_slice(&bytes[..if group.len() == 5 { 4 } else { group.len() - 1 }]);
    }
    Ok(out)
}
fn decode91(text: &str) -> Result<Vec<u8>, GateError> {
    let alphabet = (b'!'..=b'~')
        .filter(|b| !b"<>{".contains(b))
        .collect::<Vec<_>>();
    let units = text.encode_utf16().collect::<Vec<_>>();
    let mut out = vec![];
    let (mut acc, mut bits) = (0u32, 0);
    for pair in units.chunks(2) {
        let mut digits = vec![];
        for unit in pair {
            digits.push(
                alphabet
                    .iter()
                    .position(|b| u16::from(*b) == *unit)
                    .ok_or_else(|| fail("base91: bad character"))? as u32,
            );
        }
        let (value, count) = if digits.len() == 2 {
            (digits[0] * 91 + digits[1], 13)
        } else {
            (digits[0], 6)
        };
        acc = acc.wrapping_shl(count) | value;
        bits += count;
        while bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    Ok(out)
}
struct Bounded {
    bytes: Vec<u8>,
    limit: usize,
}
impl Write for Bounded {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if bytes.len() > self.limit.saturating_sub(self.bytes.len()) {
            return Err(io::Error::other("LZMA output exceeds declared size"));
        }
        self.bytes.extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
fn unpack(kind: &str, text: &str) -> Result<String, GateError> {
    let text = trimmed(text);
    let bytes = match kind {
        "bento/deflate-b64" => decode64(text),
        "bento/deflate-b86" => decode86(text)?,
        "bento/lzma-b91" => decode91(text)?,
        _ => return Err(fail("not a payload block type")),
    };
    let output = if kind == "bento/lzma-b91" {
        if bytes.len() < 9 {
            return Err(fail("lzma: the stream is truncated"));
        }
        let size = u32::from_le_bytes(bytes[..4].try_into().unwrap()) as usize;
        if size > MAX_PAYLOAD {
            return Err(fail("lzma: declared output exceeds inspection budget"));
        }
        let mut alone = vec![3];
        alone.extend_from_slice(&(size.max(4096) as u32).to_le_bytes());
        alone.extend_from_slice(&(size as u64).to_le_bytes());
        alone.extend_from_slice(&bytes[4..]);
        // The original raw decoder starts its range code at bytes 5..9 and
        // ignores byte 4. Adapt that wire behavior to the .lzma reader's prefix.
        alone[13] = 0;
        let mut output = Bounded {
            bytes: vec![],
            limit: size,
        };
        let options = lzma_rs::decompress::Options {
            memlimit: Some(MAX_PAYLOAD + 4096),
            ..Default::default()
        };
        lzma_rs::lzma_decompress_with_options(&mut Cursor::new(alone), &mut output, &options)
            .map_err(fail)?;
        if output.bytes.len() != size {
            return Err(fail("lzma: output length mismatch"));
        }
        output.bytes
    } else {
        miniz_oxide::inflate::decompress_to_vec_with_limit(&bytes, MAX_PAYLOAD)
            .map_err(|e| fail(format!("deflate: {e:?}")))?
    };
    Ok(String::from_utf8_lossy(&output).into_owned())
}
pub fn payloads(html: &str) -> Result<Vec<(String, String)>, GateError> {
    let mut out: Vec<(String, String)> = vec![];
    let mut inflated_bytes = 0usize;
    for script in scan_scripts(html)?
        .into_iter()
        .filter(|s| TYPES.contains(&s.kind))
    {
        for forbidden in FORBIDDEN {
            if script.text.contains(forbidden) {
                return Err(fail(format!(
                    "payload #{} contains {} — a payload must not be able to end its own block",
                    script.id,
                    serde_json::to_string(forbidden).unwrap()
                )));
            }
        }
        let value = unpack(script.kind, script.text).map_err(|e| {
            fail(format!(
                "payload #{} does not inflate: {}",
                script.id,
                e.message.trim_start_matches("GATE: ")
            ))
        })?;
        inflated_bytes = inflated_bytes.saturating_add(value.len());
        if inflated_bytes > MAX_PAYLOAD {
            return Err(fail(
                "inflated payloads exceed the aggregate inspection budget",
            ));
        }
        if let Some((_, current)) = out.iter_mut().find(|(id, _)| id == script.id) {
            *current = value;
        } else {
            out.push((script.id.to_owned(), value));
        }
    }
    Ok(out)
}
fn compressed_only(html: &str, label: &str) -> Result<bool, GateError> {
    let payloads = payloads(html)?;
    if payloads.is_empty() {
        return Ok(false);
    }
    let mut plain = rx(r"(?i-u:<style)(?-u:\b)[^>]*>(?s:(.*?))(?i-u:</style>)")
        .captures_iter(html)
        .map(|m| m.get(1).unwrap().as_str())
        .collect::<Vec<_>>();
    plain.extend(
        scan_scripts(html)?
            .into_iter()
            .filter(|s| !TYPES.contains(&s.kind))
            .map(|s| s.text),
    );
    for (id, value) in payloads {
        if plain.iter().any(|body| body.contains(&value)) {
            return Err(fail(format!("#{id} also appears as plaintext in the file — the runtime must ship deflated only ({label})")));
        }
    }
    Ok(true)
}
fn transient_marking(shell: &str) -> Result<(), GateError> {
    let scripts = scan_scripts(shell)?;
    let loader = scripts
        .iter()
        .find(|s| s.kind.is_empty() && s.text.contains("bento-rt-css"))
        .ok_or_else(|| fail("boot loader not found in the shell"))?;
    if !rx(r#"setAttribute\(\s*['"]data-bento-transient['"]"#).is_match(loader.text) {
        return Err(fail("the boot loader injects the stylesheet without marking it data-bento-transient — every save would write it back as plaintext (scripts/postbuild-compress.mjs)"));
    }
    let values = payloads(shell)?;
    if !values
        .iter()
        .find(|(id, _)| id == "bento-rt")
        .is_some_and(|(_, rt)| rt.contains("[data-bento-transient]"))
    {
        return Err(fail("the runtime no longer strips [data-bento-transient] when serializing — saved files would grow by the stylesheet on every save (kernel/src/save.ts)"));
    }
    if let Some((_, css)) = values
        .iter()
        .find(|(id, _)| id == "bento-rt-css")
        .filter(|(_, s)| !s.is_empty())
    {
        let bloated = shell.replacen("</head>", &format!("<style>{css}</style>\n</head>"), 1);
        if compressed_only(&bloated, "plaintext-runtime control").is_ok() {
            return Err(fail(
                "negative control passed — the plaintext-runtime check has no teeth",
            ));
        }
    }
    Ok(())
}
pub fn check_source_contract(source: Option<&str>) -> Result<(), GateError> {
    let Some(source) = source else { return Ok(()) };
    let count = rx(r"replace\(/</g, *'\\\\u003c'\)")
        .find_iter(source)
        .count();
    if count < 2 {
        return Err(fail(format!("kernel/src/save.ts no longer applies the \\u003c escape on both write paths (#bento-doc and registerShellBlocks) — found {count}")));
    }
    for(pattern,message)in[(r"previewAllowed\s*\(\s*body\s*\)","kernel/src/save.ts no longer gates the first-page preview on previewAllowed(body) — an encrypted deck could ship a plaintext page one"),(r"parseEnvelope\(body\) === null","kernel/src/save.ts previewAllowed no longer checks BOTH the password flag and the body envelope"),(r"!encrypted","kernel/src/save.ts previewAllowed no longer checks BOTH the password flag and the body envelope"),(r"previewIsSafe\(host\.innerHTML\)","kernel/src/save.ts no longer refuses unsafe first-page preview markup"),(r"PREVIEW_REMOVER","kernel/src/save.ts no longer emits the preview remover — every reader would stare at page one"),(r"removeChild","kernel/src/save.ts no longer emits the preview remover — every reader would stare at page one"),(r"insertBefore\(remover, host\.nextSibling\)","kernel/src/save.ts no longer places the remover immediately after the preview — a frame could paint between the two")]{if !rx(pattern).is_match(source){return Err(fail(message));}}
    Ok(())
}
#[derive(Debug, Serialize)]
pub struct GateReport {
    pub compressed: bool,
    pub source_checks_run: bool,
}
impl GateReport {
    pub fn success_message(&self) -> String {
        format!("conformance gate: old-updater splice contract OK (incl. pack- and preview-carrying shells); no test-seal hook{}",if self.compressed{"; runtime ships compressed only"}else{""})
    }
}
/// The standalone `checkNoTestSeal` control: the hook must be absent from the
/// raw HTML AND from every inflated payload, not just from a plain text scan.
pub fn check_no_test_seal(shell: &str) -> Result<(), GateError> {
    const SEAL: &str = "__bentoTestSeal";
    if shell.contains(SEAL) {
        return Err(fail(format!("the shell carries the sealed-test key handoff ({SEAL}): a build:sealtest shell, never a release")));
    }
    for (id, text) in payloads(shell)? {
        if text.contains(SEAL) {
            return Err(fail(format!("payload #{id} carries the sealed-test key handoff ({SEAL}): a build:sealtest shell, never a release (shell)")));
        }
    }
    Ok(())
}
pub fn check_html(shell: &str, save_source: Option<&str>) -> Result<GateReport, GateError> {
    if shell.len() > MAX_SHELL {
        return Err(fail("shell exceeds inspection budget"));
    }
    check_no_test_seal(shell)?;
    splice(shell, "shell")?;
    check_data(shell, "shell")?;
    check_packs(shell)?;
    check_previews(shell)?;
    let compressed = compressed_only(shell, "shell")?;
    if compressed {
        transient_marking(shell)?;
    }
    check_source_contract(save_source)?;
    Ok(GateReport {
        compressed,
        source_checks_run: save_source.is_some(),
    })
}
fn read(path: &Path, limit: u64) -> Result<String, GateError> {
    let metadata = fs::symlink_metadata(path).map_err(fail)?;
    if !metadata.is_file() || metadata.file_type().is_symlink() || metadata.len() > limit {
        return Err(fail(format!(
            "not a bounded regular gate input: {}",
            path.display()
        )));
    }
    let mut bytes = vec![];
    fs::File::open(path)
        .map_err(fail)?
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(fail)?;
    if bytes.len() as u64 > limit {
        return Err(fail("gate input grew beyond inspection budget"));
    }
    // Match readFileSync(path, 'utf8'), including replacement of invalid bytes.
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}
pub fn check_authorities(root: &Path) -> Result<(), GateError> {
    for (path, want) in AUTHORITIES {
        let source = read(&root.join(path), 4 * 1024 * 1024)?.replace("\r\n", "\n");
        let actual = format!("{:x}", Sha256::digest(source.as_bytes()));
        if actual != want {
            return Err(fail(format!("original shell-gate authority changed: {path}; review and migrate the native contract before accepting shells")));
        }
    }
    Ok(())
}
pub fn gate_file(root: &Path, target: &Path) -> Result<GateReport, GateError> {
    check_authorities(root)?;
    let shell = read(target, MAX_SHELL as u64)?;
    let source = root.join("kernel/src/save.ts");
    let save = if source.try_exists().map_err(fail)? {
        Some(read(&source, 4 * 1024 * 1024)?)
    } else {
        None
    };
    check_html(&shell, save.as_deref())
}
pub fn handles(command: &str) -> bool {
    command == "shell-gate"
}
pub fn run(args: &[String], default_root: &Path) -> Result<(), GateError> {
    if args.first().is_none_or(|s| !handles(s)) {
        return Err(usage("expected shell-gate command"));
    }
    if args.len() == 2 && matches!(args[1].as_str(), "--help" | "-h") {
        println!("bentoo shell-gate <shell.html> [--root PATH] [--json]");
        return Ok(());
    }
    let mut root = default_root.to_owned();
    let mut target = None;
    let mut json = false;
    let mut seen = BTreeSet::new();
    let mut at = 1;
    while at < args.len() {
        let arg = &args[at];
        if arg == "--root" {
            if !seen.insert("root") {
                return Err(usage("duplicate --root"));
            }
            root = PathBuf::from(
                args.get(at + 1)
                    .filter(|s| !s.starts_with('-'))
                    .ok_or_else(|| usage("--root needs a path"))?,
            );
            at += 2;
        } else if arg == "--json" {
            if json {
                return Err(usage("duplicate --json"));
            }
            json = true;
            at += 1;
        } else if arg.starts_with('-') || target.is_some() {
            return Err(usage(format!("unexpected shell-gate argument {arg}")));
        } else {
            target = Some(PathBuf::from(arg));
            at += 1;
        }
    }
    let target = target.ok_or_else(|| usage("usage: bentoo shell-gate <shell.html>"))?;
    let report = gate_file(&root, &target)?;
    if json {
        println!("{}", serde_json::to_string_pretty(&report).map_err(fail)?);
    } else {
        println!("{}", report.success_message());
    }
    Ok(())
}
