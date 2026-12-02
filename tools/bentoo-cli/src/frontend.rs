// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Fresh TypeScript/CSS -> one inline HTML, using a native esbuild executable.
//! No Vite, Node executable, JavaScript config evaluation or built dist input.
#[path = "frontend/reveal.rs"]
mod reveal;

use regex::Regex;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::{Path, PathBuf},
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

pub struct FrontendBuild {
    pub html: String,
    pub javascript: String,
    pub css: String,
    pub inputs: Vec<PathBuf>,
    pub staged_inputs: BTreeMap<PathBuf, String>,
}
const APPS: [&str; 8] = [
    "slides", "spaces", "dash", "type", "draw", "form", "talk", "mail",
];
const SCRIPT_END: &str = concat!("</scr", "ipt>");
fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}
fn rx(pattern: &str) -> Regex {
    Regex::new(pattern).expect("authored frontend expression")
}
fn json(path: &Path) -> io::Result<Value> {
    let bytes = fs::read(path).map_err(|e| invalid(format!("{}: {e}", path.display())))?;
    serde_json::from_slice(&bytes).map_err(|e| invalid(format!("{}: {e}", path.display())))
}

pub(crate) struct Stage {
    pub(crate) path: PathBuf,
    parent: PathBuf,
}
impl Stage {
    pub(crate) fn new() -> io::Result<Self> {
        let parent = std::env::temp_dir().canonicalize()?;
        let seed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| invalid("system clock is before the epoch"))?
            .as_nanos();
        for suffix in 0..100 {
            let path = parent.join(format!(
                "bentoo-frontend-{}-{seed}-{suffix}",
                std::process::id()
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Self { path, parent }),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        }
        Err(invalid(
            "cannot allocate isolated frontend staging directory",
        ))
    }
}
impl Drop for Stage {
    fn drop(&mut self) {
        // Cleanup is restricted to the exact generated child of the temp root.
        if self.path.parent() == Some(self.parent.as_path())
            && self
                .path
                .file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with("bentoo-frontend-"))
        {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}
pub(crate) fn copy_tree(
    source: &Path,
    target: &Path,
    copied: &mut BTreeMap<PathBuf, String>,
) -> io::Result<()> {
    copy_tree_mode(source, target, true, copied)
}
fn copy_tree_mode(
    source: &Path,
    target: &Path,
    workspace: bool,
    copied: &mut BTreeMap<PathBuf, String>,
) -> io::Result<()> {
    fs::create_dir_all(target)?;
    let mut entries = fs::read_dir(source)?.collect::<Result<Vec<_>, _>>()?;
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let name = entry.file_name();
        let name_text = name.to_string_lossy();
        if name_text == "node_modules"
            || name_text == ".git"
            || name_text == "target"
            || name_text == ".cache"
            || name_text == "probe"
            || (workspace && name_text.starts_with("dist"))
        {
            continue;
        }
        let kind = entry.file_type()?;
        if kind.is_symlink() {
            return Err(invalid(format!(
                "source staging refuses symlink: {}",
                entry.path().display()
            )));
        }
        if kind.is_dir() {
            copy_tree_mode(&entry.path(), &target.join(name), false, copied)?;
        } else if kind.is_file() {
            let bytes = fs::read(entry.path())?;
            copied.insert(entry.path(), format!("{:x}", Sha256::digest(&bytes)));
            fs::write(target.join(name), bytes)
                .map_err(|e| invalid(format!("stage {}: {e}", entry.path().display())))?;
        }
    }
    Ok(())
}

/// Only lock-pinned browser dependencies are copied; installed build tools are
/// never searched, invoked, copied or used as a fallback.
fn browser_dependencies(
    root: &Path,
    dependency_root: &Path,
    stage: &Path,
    copied: &mut BTreeMap<PathBuf, String>,
) -> io::Result<()> {
    let lock = json(&root.join("slides/package-lock.json"))?;
    let packages = lock["packages"]
        .as_object()
        .ok_or_else(|| invalid("slides lockfile has no package table"))?;
    let mut pending = vec![
        "moveable".to_string(),
        "selecto".to_string(),
        "reveal.js".to_string(),
    ];
    let mut seen = BTreeSet::new();
    while let Some(name) = pending.pop() {
        if !seen.insert(name.clone()) {
            continue;
        }
        if name
            .split('/')
            .any(|piece| piece == "." || piece == ".." || piece.is_empty())
            || name.contains('\\')
        {
            return Err(invalid("invalid browser dependency name"));
        }
        let path = format!("node_modules/{name}");
        let expected = packages
            .get(&path)
            .ok_or_else(|| invalid(format!("browser dependency {name} is not lock-pinned")))?;
        if expected["hasInstallScript"] == true {
            return Err(invalid(format!(
                "browser dependency {name} requires an install script"
            )));
        }
        let source = dependency_root.join(&name);
        let package = json(&source.join("package.json"))?;
        if package["name"] != name || package["version"] != expected["version"] {
            return Err(invalid(format!(
                "browser dependency {name} differs from the lockfile"
            )));
        }
        copy_tree_mode(
            &source,
            &stage.join("node_modules").join(&name),
            false,
            copied,
        )?;
        if let Some(dependencies) = expected["dependencies"].as_object() {
            pending.extend(dependencies.keys().cloned());
        }
    }
    reveal::stage(&stage.join("node_modules"))
        .map_err(|e| invalid(format!("slides dependency security transforms: {e}")))
}

fn source_files(dir: &Path, result: &mut Vec<PathBuf>) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            source_files(&entry.path(), result)?;
        } else if matches!(
            entry.path().extension().and_then(|s| s.to_str()),
            Some("ts" | "js" | "mts" | "mjs")
        ) {
            result.push(entry.path());
        }
    }
    Ok(())
}
fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for group in bytes.chunks(3) {
        let a = group[0] as usize;
        let b = group.get(1).copied().unwrap_or(0) as usize;
        let c = group.get(2).copied().unwrap_or(0) as usize;
        out.push(ALPHABET[a >> 2] as char);
        out.push(ALPHABET[((a & 3) << 4) | (b >> 4)] as char);
        out.push(if group.len() > 1 {
            ALPHABET[((b & 15) << 2) | (c >> 6)] as char
        } else {
            '='
        });
        out.push(if group.len() > 2 {
            ALPHABET[c & 63] as char
        } else {
            '='
        });
    }
    out
}
fn mime(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "ico" => "image/x-icon",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "txt" | "md" => "text/plain",
        "json" => "application/json",
        "wasm" => "application/wasm",
        _ => "application/octet-stream",
    }
}
fn ignored_spans(source: &str) -> Vec<std::ops::Range<usize>> {
    let bytes = source.as_bytes();
    let mut spans = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let start = at;
        if bytes[at] == b'/' && bytes.get(at + 1) == Some(&b'/') {
            while at < bytes.len() && bytes[at] != b'\n' {
                at += 1;
            }
            spans.push(start..at);
        } else if bytes[at] == b'/' && bytes.get(at + 1) == Some(&b'*') {
            at += 2;
            while at + 1 < bytes.len() && &bytes[at..at + 2] != b"*/" {
                at += 1;
            }
            at = (at + 2).min(bytes.len());
            spans.push(start..at);
        } else if matches!(bytes[at], b'\'' | b'"' | b'`') {
            let quote = bytes[at];
            at += 1;
            while at < bytes.len() {
                if bytes[at] == b'\\' {
                    at = (at + 2).min(bytes.len());
                } else if bytes[at] == quote {
                    at += 1;
                    break;
                } else {
                    at += 1;
                }
            }
            spans.push(start..at);
        } else {
            at += 1;
        }
    }
    spans
}
fn inline_queries(stage: &Path) -> io::Result<BTreeMap<PathBuf, PathBuf>> {
    let pattern =
        rx(r#"(?m)(\bfrom\s+|\bimport\s*\(\s*|\bimport\s+)(['"])([^'"\r\n]+\?(?:raw|url))['"]"#);
    let mut files = Vec::new();
    source_files(stage, &mut files)?;
    files.sort();
    let mut index = 0;
    let mut virtuals = BTreeMap::new();
    for path in files {
        let source = fs::read_to_string(&path)?;
        let mut out = String::new();
        let mut at = 0;
        let ignored = ignored_spans(&source);
        for found in pattern.captures_iter(&source) {
            let full = found.get(0).unwrap();
            let specifier = found.get(3).unwrap();
            if ignored.iter().any(|span| span.contains(&full.start())) {
                continue;
            }
            let (file, query) = specifier.as_str().rsplit_once('?').unwrap();
            if !file.starts_with('.') {
                return Err(invalid(
                    "raw/url asset imports must be relative to their source module",
                ));
            }
            let asset = path.parent().unwrap().join(file).canonicalize()?;
            if !asset.starts_with(stage) {
                return Err(invalid("raw/url asset escapes the isolated source tree"));
            }
            let bytes = fs::read(&asset)?;
            if bytes.len() > 100_000_000 {
                return Err(invalid(
                    "inline asset exceeds the existing single-file build limit",
                ));
            }
            let value = if query == "raw" {
                String::from_utf8(bytes).map_err(|_| invalid("raw text asset is not UTF-8"))?
            } else {
                format!("data:{};base64,{}", mime(&asset), base64(&bytes))
            };
            let name = format!("__bentoo_native_asset_{index}.js");
            index += 1;
            let literal = serde_json::to_string(&value)
                .map_err(|e| invalid(e.to_string()))?
                .replace('<', "\\u003c");
            let virtual_path = path.parent().unwrap().join(&name);
            fs::write(&virtual_path, format!("export default {literal};\n"))?;
            virtuals.insert(virtual_path.canonicalize()?, asset);
            out.push_str(&source[at..full.start()]);
            out.push_str(found.get(1).unwrap().as_str());
            out.push_str(&serde_json::to_string(&format!("./{name}")).unwrap());
            at = full.end();
        }
        if at != 0 {
            out.push_str(&source[at..]);
            fs::write(path, out)?;
        }
    }
    Ok(virtuals)
}

/// `dependency_root` is an explicitly bootstrapped, isolated node_modules
/// directory. In particular, this never discovers workspace-installed modules.
pub fn build_frontend(
    root: &Path,
    app: &str,
    esbuild: &Path,
    dependency_root: Option<&Path>,
    sealed: bool,
) -> io::Result<FrontendBuild> {
    if !APPS.contains(&app) {
        return Err(invalid("unknown frontend application"));
    }
    let root = root.canonicalize()?;
    let executable = esbuild.canonicalize()?;
    let stage = Stage::new()?;
    let mut staged_inputs = BTreeMap::new();
    copy_tree(&root.join(app), &stage.path.join(app), &mut staged_inputs)?;
    copy_tree(
        &root.join("kernel"),
        &stage.path.join("kernel"),
        &mut staged_inputs,
    )?;
    if app == "type" {
        copy_tree(
            &root.join("convert/src"),
            &stage.path.join("convert/src"),
            &mut staged_inputs,
        )?;
    }
    let dependencies = dependency_root.map(Path::canonicalize).transpose()?;
    if app == "slides" {
        browser_dependencies(
            &root,
            dependencies.as_deref().ok_or_else(|| {
                invalid("slides requires the isolated lock-verified browser dependency directory")
            })?,
            &stage.path,
            &mut staged_inputs,
        )?;
    }
    let virtuals = inline_queries(&stage.path)?;
    let package = json(&root.join(app).join("package.json"))?;
    let version = package["version"]
        .as_str()
        .ok_or_else(|| invalid("app package has no version"))?;
    let output = stage.path.join("out");
    fs::create_dir(&output)?;
    let javascript_path = output.join("runtime.js");
    let meta_path = output.join("meta.json");
    let mut command = Command::new(executable);
    command
        .current_dir(stage.path.join(app))
        .args([
            "src/main.ts",
            "--bundle",
            "--platform=browser",
            "--format=iife",
            "--target=es2022",
            "--charset=utf8",
            "--minify",
            "--legal-comments=none",
            "--tree-shaking=true",
            "--main-fields=browser,module,main",
            "--banner:js=\"use strict\";",
            "--log-level=warning",
        ])
        .arg(format!(
            "--define:__APP_VERSION__={}",
            serde_json::to_string(version).unwrap()
        ))
        .arg(format!("--define:__BENTO_TEST_SEAL__={sealed}"))
        .arg(format!("--outfile={}", javascript_path.display()))
        .arg(format!("--metafile={}", meta_path.display()));
    // Do not let an inherited Node/npm resolver path pull code into the build.
    command.env_remove("NODE_PATH").env_remove("NODE_OPTIONS");
    for extension in [
        "svg", "png", "jpg", "jpeg", "gif", "webp", "avif", "ico", "woff", "woff2", "ttf", "otf",
    ] {
        command.arg(format!("--loader:.{extension}=dataurl"));
    }
    for extension in ["txt", "md"] {
        command.arg(format!("--loader:.{extension}=text"));
    }
    let result = command.output()?;
    if !result.status.success() {
        return Err(invalid(format!(
            "native esbuild failed for {app}: {}",
            String::from_utf8_lossy(&result.stderr)
        )));
    }
    let javascript = fs::read_to_string(&javascript_path)?;
    let css = fs::read_to_string(output.join("runtime.css"))?;
    if javascript
        .to_ascii_lowercase()
        .contains(concat!("</scr", "ipt"))
        || css.to_ascii_lowercase().contains("</style")
    {
        return Err(invalid(
            "bundled code contains an unsafe inline closing tag",
        ));
    }
    let meta = json(&meta_path)?;
    for record in meta["outputs"]
        .as_object()
        .ok_or_else(|| invalid("esbuild returned no output graph"))?
        .values()
    {
        for import in record["imports"].as_array().into_iter().flatten() {
            let path = import["path"].as_str().unwrap_or("");
            if !path.starts_with("data:") {
                return Err(invalid(format!(
                    "single-file bundle retains an external dependency: {path}"
                )));
            }
        }
    }
    let mut inputs = Vec::new();
    for name in meta["inputs"]
        .as_object()
        .ok_or_else(|| invalid("esbuild returned no input graph"))?
        .keys()
    {
        let staged = stage
            .path
            .join(app)
            .join(name)
            .canonicalize()
            .map_err(|e| invalid(format!("bundler input {name}: {e}")))?;
        let staged = virtuals.get(&staged).unwrap_or(&staged);
        let relative = staged
            .strip_prefix(&stage.path)
            .map_err(|_| invalid("bundler read outside the isolated source tree"))?;
        if relative.ends_with("__bentoo_fit_stub.js") {
            inputs.push(root.join("tools/bentoo-cli/src/frontend/reveal.rs"));
        } else {
            inputs.push(
                if let Ok(dependency) = relative.strip_prefix("node_modules") {
                    dependencies.as_ref().unwrap().join(dependency)
                } else {
                    root.join(relative)
                },
            );
        }
    }
    if app == "slides" {
        reveal::check_inputs(&meta)?;
    }
    inputs.extend(
        ["index.html", "package.json", "tsconfig.json"].map(|name| root.join(app).join(name)),
    );
    inputs.push(root.join("tools/bentoo-cli/src/frontend.rs"));
    if app == "slides" {
        inputs.push(root.join("slides/package-lock.json"));
    }
    inputs.sort();
    inputs.dedup();
    let html = assemble(
        &fs::read_to_string(root.join(app).join("index.html"))?,
        &javascript,
        &css,
    )?;
    Ok(FrontendBuild {
        html,
        javascript,
        css,
        inputs,
        staged_inputs,
    })
}

fn assemble(source: &str, javascript: &str, css: &str) -> io::Result<String> {
    let scripts =
        rx(r#"(?is)<script\b([^>]*\btype\s*=\s*['"]module['"][^>]*)>[\s\S]*?</script\s*>"#);
    let entries: Vec<_> = scripts.captures_iter(source).collect();
    if entries.len() != 1 {
        return Err(invalid(
            "app HTML must contain exactly one frontend module entry",
        ));
    }
    let entry = &entries[0];
    let src = rx(r#"\bsrc\s*=\s*['"]([^'"]+)['"]"#)
        .captures(entry.get(1).unwrap().as_str())
        .and_then(|c| c.get(1).map(|m| m.as_str().to_string()));
    if !matches!(
        src.as_deref(),
        Some("/src/main.ts" | "./src/main.ts" | "src/main.ts")
    ) {
        return Err(invalid("unexpected app HTML frontend entry"));
    }
    let doc = rx(r#"(?is)<script\b[^>]*\bid\s*=\s*['"]bento-doc['"][^>]*>"#);
    if doc.find_iter(source).count() != 1 {
        return Err(invalid(
            "app HTML must retain exactly one plaintext document block",
        ));
    }
    let full = entry.get(0).unwrap();
    let mut html = format!(
        "{}<script type=\"module\">\n{javascript}\n{SCRIPT_END}{}",
        &source[..full.start()],
        &source[full.end()..]
    );
    let head_end = html
        .to_ascii_lowercase()
        .find("</head>")
        .ok_or_else(|| invalid("app HTML has no head closing tag"))?;
    html.insert_str(
        head_end,
        &format!("<style rel=\"stylesheet\">{css}</style>\n"),
    );
    if rx(r#"(?is)<script\b[^>]*\bsrc\s*="#).is_match(&html)
        || rx(r#"(?is)<link\b[^>]*\brel\s*=\s*['"]stylesheet['"]"#).is_match(&html)
    {
        return Err(invalid(
            "single-file HTML retains an external script or stylesheet",
        ));
    }
    Ok(html)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn inline_assembly_keeps_document() {
        let source = format!("<!doctype html><html><head><title>fixture</title></head><body><script type=\"application/bento+json\" id=\"bento-doc\">{{\"text\":\"\\u003cscript\"}}{SCRIPT_END}<script type=\"module\" src=\"/src/main.ts\">{SCRIPT_END}</body></html>");
        let html = assemble(&source, "(()=>{})();", "body{color:red}").unwrap();
        assert!(html.contains("id=\"bento-doc\">{\"text\":\"\\u003cscript\"}"));
        assert_eq!(html.matches("<style rel=\"stylesheet\">").count(), 1);
        assert!(assemble(
            &source.replace("/src/main.ts", "https://example.invalid/main.js"),
            "",
            ""
        )
        .is_err());
    }
    #[test]
    fn raw_and_url_assets_are_offline() {
        let stage = Stage::new().unwrap();
        fs::write(stage.path.join("asset.svg"), "<svg>中文</svg>").unwrap();
        fs::write(stage.path.join("entry.ts"), "// import unused from './missing.txt?raw'\nconst label=\"from './unavailable.txt?raw'\";\nimport raw from './asset.svg?raw'; import url from './asset.svg?url'; console.log(raw,url,label)").unwrap();
        inline_queries(&stage.path).unwrap();
        let source = fs::read_to_string(stage.path.join("entry.ts")).unwrap();
        assert!(
            source.contains("'./missing.txt?raw'") && source.contains("'./unavailable.txt?raw'")
        );
        assert!(!source.contains("'./asset.svg?raw'") && !source.contains("'./asset.svg?url'"));
        assert!(
            fs::read_to_string(stage.path.join("__bentoo_native_asset_0.js"))
                .unwrap()
                .contains("\\u003csvg>")
        );
        assert!(
            fs::read_to_string(stage.path.join("__bentoo_native_asset_1.js"))
                .unwrap()
                .contains("data:image/svg+xml;base64,")
        );
    }
}
