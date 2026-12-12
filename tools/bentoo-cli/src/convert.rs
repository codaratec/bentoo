// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Build the existing converter page from source with a native executable.
//! All conversion pairs remain in convert/src; the native host only bundles
//! the same DOM-free engine/page and hashes the exact inline script and CSS.
use base64::{engine::general_purpose::STANDARD, Engine};
use regex::{Captures, Regex};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::{Path, PathBuf},
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

const CSP_SLOT: &str = "<!--CONVERT_CSP-->";
const SCRIPT_SLOT: &str = "<!--CONVERT_SCRIPT-->";
const SCRIPT_CLOSE: &str = concat!("</scr", "ipt>");
fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.to_string())
}
fn regex(pattern: &str) -> Regex {
    Regex::new(pattern).expect("authored converter expression")
}
fn hash(value: &str) -> String {
    format!(
        "'sha256-{}'",
        STANDARD.encode(Sha256::digest(value.as_bytes()))
    )
}
struct Temporary(PathBuf);
impl Temporary {
    fn new() -> io::Result<Self> {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(invalid)?
            .as_nanos();
        let path =
            std::env::temp_dir().join(format!("bentoo-converter-{}-{nonce}", std::process::id()));
        fs::create_dir(&path)?;
        Ok(Self(path))
    }
}
impl Drop for Temporary {
    fn drop(&mut self) {
        if self.0.parent() == Some(std::env::temp_dir().as_path())
            && self
                .0
                .file_name()
                .is_some_and(|s| s.to_string_lossy().starts_with("bentoo-converter-"))
        {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}
fn read(path: &Path) -> io::Result<String> {
    fs::read_to_string(path).map_err(|e| invalid(format!("{}: {e}", path.display())))
}
fn validate_graph(meta: &Value, javascript: &str) -> io::Result<()> {
    let inputs = meta["inputs"]
        .as_object()
        .ok_or_else(|| invalid("converter compiler returned no input graph"))?;
    if inputs.is_empty() {
        return Err(invalid("converter bundle has no source inputs"));
    }
    for name in inputs.keys() {
        let path = name.replace('\\', "/");
        if path.split('/').any(|piece| piece == "node_modules")
            || path.ends_with("runtime-bytes.generated.ts")
            || path.ends_with(".wasm")
        {
            return Err(invalid(format!(
                "converter must not bundle package-installed code or an app WASM: {name}"
            )));
        }
    }
    let outputs = meta["outputs"]
        .as_object()
        .ok_or_else(|| invalid("converter compiler returned no output graph"))?;
    if outputs.len() != 1 {
        return Err(invalid("converter must build one inline JavaScript output"));
    }
    for record in outputs.values() {
        if !record["imports"]
            .as_array()
            .ok_or_else(|| invalid("converter output has no dependency table"))?
            .is_empty()
        {
            return Err(invalid(
                "converter bundle retains an external module or resource dependency",
            ));
        }
    }
    if regex(r#"['"`]AGFzbQ[A-Za-z0-9+/]*={0,2}['"`]"#).is_match(javascript) {
        return Err(invalid(
            "converter bundle contains an embedded WebAssembly module",
        ));
    }
    Ok(())
}
fn assemble(source: &str, javascript: &str) -> io::Result<String> {
    // HTML normalizes newlines; hash the bytes the browser sees on every OS.
    let source = source.replace("\r\n", "\n").replace('\r', "\n");
    if source.matches(CSP_SLOT).count() != 1 || source.matches(SCRIPT_SLOT).count() != 1 {
        return Err(invalid(
            "converter template needs one CSP slot and one script slot",
        ));
    }
    if regex(r"(?is)<script\b").is_match(&source)
        || regex(r#"(?i)http-equiv\s*=\s*['"]Content-Security-Policy"#).is_match(&source)
    {
        return Err(invalid(
            "converter template has an unexpected script or existing CSP",
        ));
    }
    let styles = regex(r"(?is)<style>([\s\S]*?)</style\s*>");
    let blocks: Vec<_> = styles.captures_iter(&source).collect();
    if blocks.len() != 1 {
        return Err(invalid(
            "converter template must have exactly one inline style block",
        ));
    }
    let style = blocks[0].get(1).unwrap().as_str();
    let markup = styles.replace_all(&source, "");
    if regex(r#"(?i)\son[a-z]+\s*=|\sstyle\s*="#).is_match(&markup) {
        return Err(invalid(
            "converter template cannot contain inline event handlers or style attributes",
        ));
    }
    if regex(r"(?i)<(?:img|iframe|embed|object|audio|video|source|track|frame)\b").is_match(&markup)
    {
        return Err(invalid(
            "converter template cannot load a resource or frame",
        ));
    }
    for found in regex(r"(?is)<link\b[^>]*>").find_iter(&markup) {
        let tag = found.as_str();
        if !regex(r#"(?i)\brel\s*=\s*['"]canonical['"]"#).is_match(tag)
            && !regex(r#"(?i)\bhref\s*=\s*['"]data:"#).is_match(tag)
        {
            return Err(invalid("converter template has an external resource link"));
        }
    }
    let javascript = regex(r"(?i)</(script)")
        .replace_all(javascript, |c: &Captures<'_>| format!(r"<\/{}", &c[1]))
        .into_owned();
    let csp = [
        "default-src 'none'".to_string(),
        format!("script-src {}", hash(&javascript)),
        format!("style-src {}", hash(style)),
        "connect-src 'self'".into(),
        "img-src 'self' data:".into(),
        "base-uri 'none'".into(),
        "form-action 'none'".into(),
    ]
    .join("; ");
    // Literal replacements preserve $&, $', $` and every other JS byte.
    let html = source
        .replace(
            CSP_SLOT,
            &format!("<meta http-equiv=\"Content-Security-Policy\" content=\"{csp}\">"),
        )
        .replace(
            SCRIPT_SLOT,
            &format!("<script type=\"module\">{javascript}{SCRIPT_CLOSE}"),
        );
    if html
        .matches("http-equiv=\"Content-Security-Policy\"")
        .count()
        != 1
    {
        return Err(invalid("converter output does not have exactly one CSP"));
    }
    let scripts = regex(r#"(?is)<script type="module">([\s\S]*?)</script\s*>"#);
    let inline: Vec<_> = scripts.captures_iter(&html).collect();
    if inline.len() != 1
        || inline[0].get(1).unwrap().as_str() != javascript
        || !csp.contains(&hash(inline[0].get(1).unwrap().as_str()))
    {
        return Err(invalid("converter inline script differs from its CSP hash"));
    }
    Ok(html)
}

/// `output` is a directory (index.html is written inside), or an explicit HTML
/// filename. Source conversion modules and the authored template are untouched.
pub fn build(root: &Path, esbuild: &Path, output: &Path) -> io::Result<()> {
    let root = root.canonicalize()?;
    let compiler = esbuild.canonicalize()?;
    let temporary = Temporary::new()?;
    let js_path = temporary.0.join("convert.js");
    let meta_path = temporary.0.join("meta.json");
    let result = Command::new(compiler)
        .current_dir(&root)
        .arg("convert/page/convert-page.ts")
        .args([
            "--bundle",
            "--format=esm",
            "--minify",
            "--platform=browser",
            "--target=es2022",
            "--log-level=error",
            "--legal-comments=none",
            "--charset=utf8",
        ])
        .arg(format!("--outfile={}", js_path.display()))
        .arg(format!("--metafile={}", meta_path.display()))
        .env_remove("NODE_PATH")
        .env_remove("NODE_OPTIONS")
        .output()?;
    if !result.status.success() {
        return Err(invalid(format!(
            "native converter bundle failed: {}",
            String::from_utf8_lossy(&result.stderr)
        )));
    }
    let javascript = read(&js_path)?;
    let meta: Value = serde_json::from_str(&read(&meta_path)?).map_err(invalid)?;
    validate_graph(&meta, &javascript)?;
    let html = assemble(&read(&root.join("site-src/convert.html"))?, &javascript)?;
    let target = if output
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("html"))
    {
        output.to_path_buf()
    } else {
        output.join("index.html")
    };
    if target.is_file()
        && target.canonicalize()? == root.join("site-src/convert.html").canonicalize()?
    {
        return Err(invalid(
            "converter output must not overwrite its authored template",
        ));
    }
    if let Some(parent) = target.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    fs::write(&target, html)?;
    println!("native converter page: {}", target.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn template() -> String {
        format!("<!doctype html><html><head>{CSP_SLOT}<style>body{{color:red}}</style></head><body><input id=\"file\" type=\"file\">{SCRIPT_SLOT}</body></html>")
    }
    #[test]
    fn hashes_exact_literals_and_escapes_closing_script() {
        let js = r#"window.fixture="$& $' $` 中文 </ScRiPt>";"#;
        let html = assemble(&template(), js).unwrap();
        assert!(html.contains(r"$& $' $` 中文 <\/ScRiPt>"));
        assert!(html.contains(&hash("body{color:red}")));
        assert_eq!(html.matches(SCRIPT_CLOSE).count(), 1);
        let crlf = template().replace("body{color:red}", "\r\nbody{color:red}\r\n");
        assert!(assemble(&crlf, "ok()")
            .unwrap()
            .contains(&hash("\nbody{color:red}\n")));
    }
    #[test]
    fn template_negative_controls_refuse_policy_widening() {
        let base = template();
        for bad in [
            base.replace(CSP_SLOT, ""),
            base.replace(SCRIPT_SLOT, ""),
            base.replace(CSP_SLOT, &format!("{CSP_SLOT}{CSP_SLOT}")),
            base.replace("<body>", "<body onload=\"bad()\">"),
            base.replace(
                "<body>",
                "<body><img src=\"https://example.invalid/pixel\">",
            ),
            base.replace(
                "<head>",
                "<head><link rel=\"stylesheet\" href=\"/external.css\">",
            ),
            base.replace("<head>", &format!("<head><script>bad(){SCRIPT_CLOSE}")),
        ] {
            assert!(assemble(&bad, "ok()").is_err());
        }
    }
}
