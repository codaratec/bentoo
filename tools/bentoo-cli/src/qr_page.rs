// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native QR-page builder. QR encoding is the original pinned browser library,
//! used only while building; the shipped projector template remains unchanged.
#[path = "../recipe_hash.rs"]
mod recipe_hash;
use crate::{
    browser::{Browser, Page},
    deps, frontend,
};
use base64::{
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD},
    Engine,
};
use flate2::{write::DeflateEncoder, Compression};
use regex::Regex;
use serde::Serialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256, Sha512};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{self, Read, Write},
    net::TcpListener,
    path::{Path, PathBuf},
    process::Command,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

pub const BUILDER_HASH: &str = "b423e40a9b130340a06bbae52dd40e433a6de0b78d6df627147d6e49519dff7c";
pub const BROWSER_RIG_HASH: &str =
    "e49390041dd2de1c7f7bd0ea87a163dd70e18649ff9d6d0dcc03cbdc1abcd049";
const CLOSE: &str = concat!("</scr", "ipt>");
const BASE_URL: &str = "https://bento.page/q#";
const QRCODE_INTEGRITY:&str="sha512-1ca71Zgiu6ORjHqFBDpnSMTR2ReToX4l1Au1VFLyVeBTFavzQnv5JxMFr3ukHVKpSrSA2MCk0lNJSykjUfz7Zg==";
const DIJKSTRA_INTEGRITY:&str="sha512-qiSlmBq9+BCdCA/L46dw8Uy93mloxsPSbwnm5yrKn2vMPiy8KyAskTF6zuV/j5BMsmOGZDPs7KjU+mjb670kfA==";
fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}
fn digest(bytes: impl AsRef<[u8]>) -> String {
    format!("{:x}", Sha256::digest(bytes.as_ref()))
}
fn linked(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        metadata.file_type().is_symlink() || metadata.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        metadata.file_type().is_symlink()
    }
}
fn read(path: &Path, limit: u64) -> io::Result<Vec<u8>> {
    let metadata = fs::symlink_metadata(path)?;
    if linked(&metadata) || !metadata.is_file() || metadata.len() > limit {
        return Err(invalid("QR input must be a bounded regular file"));
    }
    let mut bytes = vec![];
    fs::File::open(path)?
        .take(limit + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(invalid("QR input grew beyond its budget"));
    }
    Ok(bytes)
}
fn text(path: &Path) -> io::Result<String> {
    String::from_utf8(read(path, 4 * 1024 * 1024)?).map_err(invalid)
}
fn canonical_text(path: &Path) -> io::Result<String> {
    Ok(text(path)?.replace("\r\n", "\n"))
}
pub fn check_authorities(root: &Path) -> io::Result<()> {
    for (path, want) in [
        ("scripts/build-qr-page.mjs", BUILDER_HASH),
        ("scripts/test-qr-page-browser.mjs", BROWSER_RIG_HASH),
    ] {
        if digest(canonical_text(&root.join(path))?) != want {
            return Err(invalid(format!(
                "original QR authority changed: {path}; review the native builder/browser contract"
            )));
        }
    }
    let lock: Value = serde_json::from_slice(&read(
        &root.join("slides/package-lock.json"),
        4 * 1024 * 1024,
    )?)
    .map_err(invalid)?;
    for (name, version, integrity) in [
        ("qrcode", "1.5.4", QRCODE_INTEGRITY),
        ("dijkstrajs", "1.0.3", DIJKSTRA_INTEGRITY),
    ] {
        let entry = &lock["packages"][format!("node_modules/{name}")];
        if entry["version"] != version || entry["integrity"] != integrity {
            return Err(invalid(format!(
                "QR source archive changed: {name}; re-prove renderer parity"
            )));
        }
    }
    Ok(())
}
pub fn check_recipe(root: &Path) -> io::Result<()> {
    if recipe_hash::fingerprint(&root.join("tools/bentoo-cli"))? != env!("BENTOO_COMPILED_RECIPE") {
        return Err(invalid("native CLI source differs from this executable; rebuild bentoo before generating the QR page"));
    }
    Ok(())
}
pub fn original_doc_source(builder: &str) -> io::Result<&str> {
    let start = "const INK = ";
    let end = "\nconst payload = ";
    if builder.matches(start).count() != 1 || builder.matches(end).count() != 1 {
        return Err(invalid("original QR document declaration changed"));
    }
    let from = builder.find(start).unwrap();
    let to = builder.find(end).unwrap();
    if from >= to {
        return Err(invalid("invalid QR document source interval"));
    }
    Ok(&builder[from..to])
}
pub fn compress_document(document: &str) -> io::Result<String> {
    if document.len() > 32768 {
        return Err(invalid("QR document exceeds the tiny-deck budget"));
    }
    let mut encoder = DeflateEncoder::new(vec![], Compression::new(9));
    encoder.write_all(document.as_bytes())?;
    let payload = URL_SAFE_NO_PAD.encode(encoder.finish()?);
    if payload.len() + BASE_URL.len() > 2331 {
        return Err(invalid("QR URL exceeds medium-correction byte capacity"));
    }
    Ok(payload)
}
pub fn brand_document(original: &str) -> io::Result<String> {
    let doc: Value = serde_json::from_str(original).map_err(invalid)?;
    if !doc
        .pointer("/slides/1/elements/1/html")
        .and_then(Value::as_str)
        .is_some_and(|text| text.starts_with("Real Bento decks "))
        || original.matches("Real Bento decks").count() != 1
    {
        return Err(invalid("reviewed QR branding text changed"));
    }
    Ok(original.replacen("Real Bento decks", "Real bentoo decks", 1))
}
pub fn validate_svg(svg: &str) -> io::Result<()> {
    if svg.len() > 512 * 1024 {
        return Err(invalid("QR SVG exceeds its budget"));
    }
    let valid=Regex::new(r##"\A<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 [0-9]+ [0-9]+" shape-rendering="crispEdges"><path fill="#ffffff" d="M0 0h[0-9]+v[0-9]+H0z"/><path stroke="#000000" d="[Mmh0-9. ]+"/></svg>\n\z"##).unwrap();
    if !valid.is_match(svg) {
        return Err(invalid(
            "QR renderer output is outside the original inert SVG grammar",
        ));
    }
    Ok(())
}
pub fn assemble(template: &str, payload: &str, svg: &str) -> io::Result<(String, String)> {
    validate_svg(svg)?;
    if payload.is_empty()
        || !payload
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err(invalid("invalid base64url QR payload"));
    }
    for token in ["__QR_SVG__", "__PAYLOAD__", "__SCRIPT_HASH__"] {
        if template.matches(token).count() != 1 {
            return Err(invalid(format!(
                "QR template must contain exactly one {token}"
            )));
        }
    }
    // Browser HTML parsing normalizes CRLF before enforcing inline-script CSP.
    let mut html = template
        .replace("\r\n", "\n")
        .replacen("__QR_SVG__", svg, 1)
        .replacen("__PAYLOAD__", payload, 1);
    let script = Regex::new(&format!("<script>(?s:(.*?)){}", regex::escape(CLOSE))).unwrap();
    let scripts = script.captures_iter(&html).collect::<Vec<_>>();
    if scripts.len() != 1 {
        return Err(invalid(format!(
            "expected one inline script, found {}",
            scripts.len()
        )));
    }
    let script_hash = format!(
        "sha256-{}",
        STANDARD.encode(Sha256::digest(
            scripts[0].get(1).unwrap().as_str().as_bytes()
        ))
    );
    html = html.replacen("__SCRIPT_HASH__", &script_hash, 1);
    if ["__QR_SVG__", "__PAYLOAD__", "__SCRIPT_HASH__"]
        .iter()
        .any(|token| html.contains(token))
    {
        return Err(invalid("QR placeholder not replaced"));
    }
    Ok((html, script_hash))
}
fn worker_page(browser: &Browser, stage: &Path, bundle: &str) -> io::Result<Page> {
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command("Network.enable", json!({}))?;
    page.command(
        "Fetch.enable",
        json!({"patterns":[{"urlPattern":"http://*"},{"urlPattern":"https://*"}]}),
    )?;
    let holder = stage.join("qr-builder.html");
    fs::write(&holder,"<!doctype html><meta charset=utf-8><meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; script-src blob:; worker-src blob:; connect-src 'none'\">")?;
    page.command("Page.navigate",json!({"url":reqwest::Url::from_file_path(holder).map_err(|_|invalid("QR holder URL"))?.as_str()}))?;
    page.wait("document.readyState==='complete'")?;
    let worker=format!("const send=self.postMessage.bind(self);for(const n of ['fetch','WebSocket','XMLHttpRequest','EventSource','WebTransport','Worker','importScripts','BroadcastChannel','MessageChannel','setTimeout','setInterval'])Object.defineProperty(self,n,{{value:()=>{{send({{kind:'error',error:'forbidden QR build capability '+n}});throw Error(n)}}}});self.addEventListener('error',e=>send({{kind:'error',error:String(e.message)}}));self.addEventListener('unhandledrejection',e=>send({{kind:'error',error:String(e.reason)}}));self.addEventListener('securitypolicyviolation',e=>send({{kind:'error',error:'QR CSP '+e.violatedDirective}}));try{{\n{bundle}\n}}catch(e){{send({{kind:'error',error:String(e.stack||e)}})}}");
    page.evaluate(&format!("window.__qrResults=[];window.__qrErrors=[];window.__qrWorker=new Worker(URL.createObjectURL(new Blob([{}],{{type:'text/javascript'}})),{{type:'module'}});__qrWorker.onmessage=e=>__qrResults.push(e.data);__qrWorker.onerror=e=>__qrErrors.push(String(e.message));true",serde_json::to_string(&worker).map_err(invalid)?))?;
    Ok(page)
}
fn validate_worker(page: &mut Page, expected: usize) -> io::Result<Value> {
    let result = page.evaluate("({results:__qrResults,errors:__qrErrors})")?;
    if result["errors"].as_array().is_none_or(|v| !v.is_empty())
        || result["results"]
            .as_array()
            .is_none_or(|v| v.len() != expected)
        || result["results"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v["kind"] == "error")
    {
        return Err(invalid(format!(
            "QR worker did not complete exactly once per phase: {result}"
        )));
    }
    for event in page.take_events() {
        if event["method"] == "Runtime.exceptionThrown"
            || event["params"]["request"]["url"]
                .as_str()
                .is_some_and(|url| url.starts_with("http:") || url.starts_with("https:"))
        {
            return Err(invalid(
                "QR worker raised an exception or attempted network",
            ));
        }
    }
    Ok(result)
}
pub fn validate_bundle(
    metadata: &Value,
    stage: &Path,
    allowed: &BTreeMap<PathBuf, String>,
) -> io::Result<()> {
    let inputs = metadata["inputs"]
        .as_object()
        .filter(|v| !v.is_empty())
        .ok_or_else(|| invalid("QR bundle has no input evidence"))?;
    for file in inputs.keys() {
        let path = stage.join(file).canonicalize()?;
        let expected = allowed
            .get(&path)
            .ok_or_else(|| invalid(format!("unowned QR bundle input {file}")))?;
        if &digest(read(&path, 4 * 1024 * 1024)?) != expected {
            return Err(invalid("QR bundle source changed during staging"));
        }
    }
    let outputs = metadata["outputs"]
        .as_object()
        .filter(|v| v.len() == 1)
        .ok_or_else(|| invalid("QR bundle must have one output"))?;
    for output in outputs.values() {
        if output["imports"].as_array().is_none_or(|v| !v.is_empty())
            || output["exports"].as_array().is_none_or(|v| !v.is_empty())
        {
            return Err(invalid("QR bundle has an unresolved import or export"));
        }
    }
    Ok(())
}
#[derive(Debug, Serialize)]
pub struct QrReport {
    pub path: PathBuf,
    pub bytes: usize,
    pub sha256: String,
    pub payload: String,
    pub url: String,
    pub script_hash: String,
    pub document_json: String,
    // Only the independent integration oracle needs the pre-branding document.
    #[cfg(test)]
    #[allow(dead_code)]
    #[serde(skip)]
    pub legacy_document_json: String,
    pub svg_sha256: String,
    pub template_sha256: String,
    pub browser_checked: bool,
}
pub fn generate(root: &Path) -> io::Result<(String, QrReport)> {
    generate_mode(root, true)
}
#[cfg(test)]
// Used by the integration test's real module instance, not the binary's unit tests.
#[allow(dead_code)]
pub(crate) fn generate_original_for_test(root: &Path) -> io::Result<(String, QrReport)> {
    generate_mode(root, false)
}
pub(crate) fn verify_package_copy(
    modules: &Path,
    name: &str,
    integrity: &str,
    copied: &BTreeMap<PathBuf, String>,
) -> io::Result<()> {
    let package = modules.join(name);
    let archive = read(&package.join(".bentoo-source.tgz"), 64 * 1024 * 1024)?;
    if format!("sha512-{}", STANDARD.encode(Sha512::digest(&archive))) != integrity {
        return Err(invalid(
            "QR source archive does not match its pinned integrity",
        ));
    }
    let input = flate2::read::GzDecoder::new(archive.as_slice()).take(256 * 1024 * 1024);
    let mut tar = tar::Archive::new(input);
    let mut expected = BTreeMap::new();
    for entry in tar.entries()? {
        let mut entry = entry?;
        if !entry.header().entry_type().is_file() {
            continue;
        }
        let path = entry.path()?.into_owned();
        let relative = path
            .components()
            .skip(1)
            .map(|c| c.as_os_str().to_owned())
            .collect::<PathBuf>();
        if entry.size() > 96 * 1024 * 1024 {
            return Err(invalid("QR archive entry exceeds its budget"));
        }
        let mut bytes = vec![];
        entry.read_to_end(&mut bytes)?;
        expected.insert(relative, digest(bytes));
    }
    for (path, hash) in copied {
        if let Ok(relative) = path.strip_prefix(&package) {
            if relative == Path::new(".bentoo-source.tgz")
                || relative == Path::new(".bentoo-integrity.json")
            {
                continue;
            }
            if expected.get(relative) != Some(hash) {
                return Err(invalid(format!(
                    "staged QR source is not the pinned archive byte sequence: {}",
                    relative.display()
                )));
            }
        }
    }
    Ok(())
}
fn generate_mode(root: &Path, brand: bool) -> io::Result<(String, QrReport)> {
    let root = root.canonicalize()?;
    check_recipe(&root)?;
    check_authorities(&root)?;
    let builder_path = root.join("scripts/build-qr-page.mjs");
    let template_path = root.join("site-src/q.html");
    let lock_path = root.join("slides/package-lock.json");
    let mut copied = BTreeMap::new();
    let builder_bytes = read(&builder_path, 4 * 1024 * 1024)?;
    let template_bytes = read(&template_path, 4 * 1024 * 1024)?;
    copied.insert(builder_path.clone(), digest(&builder_bytes));
    copied.insert(template_path, digest(&template_bytes));
    copied.insert(
        lock_path.clone(),
        digest(read(&lock_path, 4 * 1024 * 1024)?),
    );
    let builder = String::from_utf8(builder_bytes)
        .map_err(invalid)?
        .replace("\r\n", "\n");
    if digest(&builder) != BUILDER_HASH {
        return Err(invalid(
            "consumed QR builder bytes differ from the reviewed authority",
        ));
    }
    let template = String::from_utf8(template_bytes).map_err(invalid)?;
    let tools = deps::prepare_with_sources(&root, &["qrcode"])?;
    let stage = frontend::Stage::new()?;
    for name in ["qrcode", "dijkstrajs"] {
        frontend::copy_tree(
            &tools.modules.join(name),
            &stage.path.join("node_modules").join(name),
            &mut copied,
        )?;
    }
    verify_package_copy(&tools.modules, "qrcode", QRCODE_INTEGRITY, &copied)?;
    verify_package_copy(&tools.modules, "dijkstrajs", DIJKSTRA_INTEGRITY, &copied)?;
    let mut allowed = BTreeMap::new();
    for (path, hash) in &copied {
        if let Ok(relative) = path.strip_prefix(&tools.modules) {
            allowed.insert(
                stage
                    .path
                    .join("node_modules")
                    .join(relative)
                    .canonicalize()?,
                hash.clone(),
            );
        }
    }
    // The server wrapper exports this exact SVG-tag function; its only other
    // method writes files through fs, which must never enter the worker bundle.
    if !Regex::new(r"exports\.render\s*=\s*svgTagRenderer\.render")
        .unwrap()
        .is_match(&text(&tools.modules.join("qrcode/lib/renderer/svg.js"))?)
    {
        return Err(invalid("original server SVG renderer alias changed"));
    }
    let entry = stage.path.join("qr-entry.js");
    fs::write(&entry,format!("import QRCode from './node_modules/qrcode/lib/browser.js';import Core from './node_modules/qrcode/lib/core/qrcode.js';import Svg from './node_modules/qrcode/lib/renderer/svg-tag.js';\n{}\nsend({{kind:'document',body:JSON.stringify(doc)}});self.onmessage=async e=>{{try{{if(e.data?.kind!=='render'||typeof e.data.url!=='string')throw Error('invalid QR render request');const opts={{type:'svg',errorCorrectionLevel:'M'}};const browser=await QRCode.toString(e.data.url,opts);const server=Svg.render(Core.create(e.data.url,{{errorCorrectionLevel:'M'}}),{{type:'svg',errorCorrectionLevel:'M'}});if(browser!==server)throw Error('original browser/server SVG renderers differ');send({{kind:'svg',svg:browser}})}}catch(error){{send({{kind:'error',error:String(error.stack||error)}})}}}};",original_doc_source(&builder)?))?;
    allowed.insert(
        entry.canonicalize()?,
        digest(read(&entry, 4 * 1024 * 1024)?),
    );
    let output = stage.path.join("qr.js");
    let meta = stage.path.join("qr-meta.json");
    let bundled = Command::new(&tools.esbuild)
        .current_dir(&stage.path)
        .arg(&entry)
        .args([
            "--bundle",
            "--platform=browser",
            "--format=esm",
            "--target=chrome120",
            "--log-level=warning",
        ])
        .arg(format!("--outfile={}", output.display()))
        .arg(format!("--metafile={}", meta.display()))
        .env_remove("NODE_OPTIONS")
        .env_remove("NODE_PATH")
        .output()?;
    if !bundled.status.success() {
        return Err(invalid(format!(
            "native QR bundle: {}",
            String::from_utf8_lossy(&bundled.stderr)
        )));
    }
    let metadata: Value =
        serde_json::from_slice(&read(&meta, 4 * 1024 * 1024)?).map_err(invalid)?;
    validate_bundle(&metadata, &stage.path, &allowed)?;
    let proxy = "127.0.0.1:9".parse().unwrap();
    let browser = Browser::launch_with_proxy(&proxy)?;
    let mut page = worker_page(&browser, &stage.path, &text(&output)?)?;
    page.wait("__qrResults.length>0||__qrErrors.length>0")?;
    let first = validate_worker(&mut page, 1)?;
    if first["results"][0]["kind"] != "document" {
        return Err(invalid("missing original QR document"));
    }
    let legacy_document = first["results"][0]["body"]
        .as_str()
        .ok_or_else(|| invalid("invalid original QR document"))?
        .to_owned();
    let document = if brand {
        brand_document(&legacy_document)?
    } else {
        legacy_document.clone()
    };
    let payload = compress_document(&document)?;
    let url = format!("{BASE_URL}{payload}");
    page.evaluate(&format!(
        "__qrWorker.postMessage({{kind:'render',url:{}}});true",
        serde_json::to_string(&url).map_err(invalid)?
    ))?;
    page.wait("__qrResults.length>1||__qrErrors.length>0")?;
    page.evaluate("new Promise(resolve=>setTimeout(()=>resolve(true),100))")?;
    let second = validate_worker(&mut page, 2)?;
    if second["results"][1]["kind"] != "svg" {
        return Err(invalid("missing original QR SVG"));
    }
    let svg = second["results"][1]["svg"]
        .as_str()
        .ok_or_else(|| invalid("invalid QR SVG"))?;
    let (html, script_hash) = assemble(&template, &payload, svg)?;
    page.evaluate("__qrWorker.terminate();true")?;
    page.command("Page.close", json!({}))?;
    for (path, hash) in &copied {
        if digest(read(path, 128 * 1024 * 1024)?) != *hash {
            return Err(invalid(format!(
                "QR input changed during generation: {}",
                path.display()
            )));
        }
    }
    check_recipe(&root)?;
    check_authorities(&root)?;
    let report = QrReport {
        path: PathBuf::new(),
        bytes: html.len(),
        sha256: digest(html.as_bytes()),
        payload,
        url,
        script_hash,
        document_json: document,
        #[cfg(test)]
        legacy_document_json: legacy_document,
        svg_sha256: digest(svg.as_bytes()),
        template_sha256: digest(template.as_bytes()),
        browser_checked: false,
    };
    Ok((html, report))
}
fn output_parent(path: &Path) -> io::Result<PathBuf> {
    let absolute = std::path::absolute(path)?;
    let parent = absolute
        .parent()
        .ok_or_else(|| invalid("QR output has no parent"))?;
    let mut current = PathBuf::new();
    for component in parent.components() {
        current.push(component.as_os_str());
        if matches!(
            component,
            std::path::Component::Prefix(_) | std::path::Component::RootDir
        ) {
            continue;
        }
        match fs::symlink_metadata(&current) {
            Ok(meta) if linked(&meta) || !meta.is_dir() => {
                return Err(invalid("QR output ancestor must be a direct directory"))
            }
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => fs::create_dir(&current)?,
            Err(error) => return Err(error),
        }
    }
    if let Ok(meta) = fs::symlink_metadata(&absolute) {
        if linked(&meta) || !meta.is_file() {
            return Err(invalid("QR output must be a regular file"));
        }
    }
    Ok(absolute)
}
pub fn write_output(path: &Path, html: &str) -> io::Result<PathBuf> {
    let path = output_parent(path)?;
    let parent = path.parent().unwrap();
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(invalid)?
        .as_nanos();
    let temporary = parent.join(format!(".bentoo-qr-{}-{nonce}.tmp", std::process::id()));
    let mut file = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&temporary)?;
    let result = file
        .write_all(html.as_bytes())
        .and_then(|_| file.sync_all());
    drop(file);
    let result = result.and_then(|_| fs::rename(&temporary, &path));
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result?;
    Ok(path)
}
pub fn build(root: &Path, out: &Path) -> io::Result<QrReport> {
    let (html, mut report) = generate(root)?;
    report.path = write_output(out, &html)?;
    Ok(report)
}
pub fn build_checked(root: &Path, out: &Path) -> io::Result<QrReport> {
    let (html, mut report) = generate(root)?;
    let stage = frontend::Stage::new()?;
    let candidate = stage.path.join("qr-candidate.html");
    fs::write(&candidate, &html)?;
    check_browser(&candidate)?;
    check_recipe(root)?;
    check_authorities(root)?;
    if digest(read(&root.join("site-src/q.html"), 4 * 1024 * 1024)?) != report.template_sha256 {
        return Err(invalid("QR template changed while checking the candidate"));
    }
    report.browser_checked = true;
    report.path = write_output(out, &html)?;
    Ok(report)
}
pub fn handles(command: &str) -> bool {
    command == "qr-page"
}
pub fn run(args: &[String], default_root: &Path) -> io::Result<()> {
    if args.first().is_none_or(|s| !handles(s)) {
        return Err(invalid("expected qr-page command"));
    }
    if args.len() == 2 && matches!(args[1].as_str(), "--help" | "-h") {
        println!("bentoo qr-page [--out PATH] [--root PATH] [--check] [--json]\nDefault output: tools/bentoo-cli/.cache/qr-page/index.html");
        return Ok(());
    }
    let mut root = default_root.to_owned();
    let mut out = None;
    let mut check = false;
    let mut json = false;
    let mut seen = BTreeSet::new();
    let mut at = 1;
    while at < args.len() {
        let flag = args[at].as_str();
        if !seen.insert(flag) {
            return Err(invalid(format!("duplicate QR option {flag}")));
        }
        match flag {
            "--check" => {
                check = true;
                at += 1
            }
            "--json" => {
                json = true;
                at += 1
            }
            "--root" | "--out" => {
                let value = args
                    .get(at + 1)
                    .filter(|s| !s.starts_with('-'))
                    .ok_or_else(|| invalid(format!("{flag} needs a path")))?;
                if flag == "--root" {
                    root = value.into();
                } else {
                    out = Some(PathBuf::from(value));
                }
                at += 2
            }
            _ => return Err(invalid(format!("unknown qr-page option {flag}"))),
        }
    }
    let root = root.canonicalize()?;
    let out = root.join(out.unwrap_or_else(|| "tools/bentoo-cli/.cache/qr-page/index.html".into()));
    let report = if check {
        build_checked(&root, &out)?
    } else {
        build(&root, &out)?
    };
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&report).map_err(invalid)?
        );
    } else {
        println!(
            "QR page: {} ({} bytes, {} payload chars, browser checked: {})",
            report.path.display(),
            report.bytes,
            report.payload.len(),
            report.browser_checked
        );
    }
    Ok(())
}

fn new_page(browser: &Browser, base: &str, hash: &str, allowed_prefix: &str) -> io::Result<Page> {
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.allow_http_prefix(allowed_prefix)?;
    page.command("Runtime.enable", json!({}))?;
    page.command("Network.enable", json!({}))?;
    page.command(
        "Fetch.enable",
        json!({"patterns":[{"urlPattern":"http://*"},{"urlPattern":"https://*"}]}),
    )?;
    page.command("Page.addScriptToEvaluateOnNewDocument",json!({"source":"window.__qrCsp=[];addEventListener('securitypolicyviolation',e=>__qrCsp.push({directive:e.violatedDirective,blocked:e.blockedURI}));"}))?;
    let mut url = reqwest::Url::parse(base).map_err(invalid)?;
    url.set_fragment(if hash.is_empty() { None } else { Some(hash) });
    page.command("Page.navigate", json!({"url":url.as_str()}))?;
    page.wait("document.readyState==='complete'")?;
    Ok(page)
}
fn no_remote_or_exceptions(page: &mut Page, allowed_prefix: &str) -> io::Result<()> {
    for event in page.take_events() {
        if event["method"] == "Runtime.exceptionThrown"
            || (event["method"] == "Fetch.requestPaused"
                && event["params"]["request"]["url"]
                    .as_str()
                    .is_some_and(|url| {
                        (url.starts_with("http:") || url.starts_with("https:"))
                            && !url.starts_with(allowed_prefix)
                    }))
        {
            return Err(invalid(format!(
                "QR page error or remote request: {} {}",
                event["method"], event["params"]["request"]["url"]
            )));
        }
    }
    Ok(())
}
struct LocalServer {
    prefix: String,
    stop: Arc<AtomicBool>,
    thread: Option<thread::JoinHandle<io::Result<()>>>,
    paths: Arc<Mutex<Vec<String>>>,
}
impl LocalServer {
    fn start(body: Vec<u8>) -> io::Result<Self> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let prefix = format!("http://{}/", listener.local_addr()?);
        listener.set_nonblocking(true)?;
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        let paths = Arc::new(Mutex::new(vec![]));
        let requests = paths.clone();
        let worker = thread::spawn(move || {
            while !stopped.load(Ordering::Acquire) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        stream.set_read_timeout(Some(Duration::from_millis(250)))?;
                        stream.set_write_timeout(Some(Duration::from_secs(2)))?;
                        let mut header = vec![];
                        let mut buffer = [0u8; 1024];
                        while header.len() < 16384 && !header.windows(4).any(|w| w == b"\r\n\r\n") {
                            match stream.read(&mut buffer) {
                                Ok(0) => break,
                                Ok(n) => header.extend_from_slice(&buffer[..n]),
                                Err(error)
                                    if matches!(
                                        error.kind(),
                                        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                                    ) =>
                                {
                                    break
                                }
                                Err(error) => return Err(error),
                            }
                        }
                        let first = String::from_utf8_lossy(&header);
                        if let Some(path) = first
                            .lines()
                            .next()
                            .and_then(|line| line.split_whitespace().nth(1))
                        {
                            requests
                                .lock()
                                .map_err(|_| invalid("QR HTTP evidence lock"))?
                                .push(path.to_owned());
                            let response=format!("HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",body.len());
                            stream.write_all(response.as_bytes())?;
                            stream.write_all(&body)?;
                        }
                    }
                    Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(5))
                    }
                    Err(error) => return Err(error),
                }
            }
            Ok(())
        });
        Ok(Self {
            prefix,
            stop,
            thread: Some(worker),
            paths,
        })
    }
    fn finish(mut self) -> io::Result<Vec<String>> {
        self.stop.store(true, Ordering::Release);
        if let Some(worker) = self.thread.take() {
            worker
                .join()
                .map_err(|_| invalid("QR HTTP server panicked"))??;
        }
        let paths = self
            .paths
            .lock()
            .map_err(|_| invalid("QR HTTP evidence lock"))?
            .clone();
        Ok(paths)
    }
}
impl Drop for LocalServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(worker) = self.thread.take() {
            let _ = worker.join();
        }
    }
}
pub fn check_browser(path: &Path) -> io::Result<usize> {
    let server = LocalServer::start(read(path, 4 * 1024 * 1024)?)?;
    let base = format!("{}q/", server.prefix);
    let browser = Browser::launch()?;
    let mut checks = 0;
    let mut page = new_page(&browser, &base, "", &server.prefix)?;
    page.evaluate("document.getElementById('play').click();true")?;
    page.wait("document.getElementById('stage').textContent.includes('You scanned')")?;
    checks += 1;
    page.evaluate("document.getElementById('navnext').click();true")?;
    page.wait("document.getElementById('counter').textContent==='2 / 2'")?;
    checks += 1;
    page.evaluate("document.getElementById('navprev').click();true")?;
    page.wait("document.getElementById('counter').textContent==='1 / 2'")?;
    checks += 1;
    if page.evaluate("__qrCsp.length===0")? != true {
        return Err(invalid("QR page's own script violated CSP"));
    }
    checks += 1;
    no_remote_or_exceptions(&mut page, &server.prefix)?;
    page.command("Page.close", json!({}))?;
    let one = |element: Value, slide: Value| {
        let mut el = json!({"type":"text","x":96,"y":170,"w":800,"h":260,"html":"x"});
        for (k, v) in element.as_object().unwrap() {
            el[k] = v.clone();
        }
        let mut sl = slide;
        sl["elements"] = json!([el]);
        json!({"slides":[sl]})
    };
    let formatted = one(
        json!({"html":"<b>bold</b> and <i>italic</i><br>two"}),
        json!({}),
    );
    let mut page = new_page(
        &browser,
        &base,
        &compress_document(&formatted.to_string())?,
        &server.prefix,
    )?;
    page.wait("!!(document.querySelector('#stage b')&&document.querySelector('#stage i')&&document.querySelector('#stage br'))")?;
    if page.evaluate("document.getElementById('stage').textContent.includes('bold and italictwo')&&__qrCsp.length===0")?!=true{return Err(invalid("QR formatting/control policy failed"));}
    checks += 2;
    no_remote_or_exceptions(&mut page, &server.prefix)?;
    page.command("Page.close", json!({}))?;
    let rows = [
        one(
            json!({"html":"<img src=x onerror=\"window.__rowMark=1\">"}),
            json!({}),
        ),
        one(
            json!({"html":"<svg onload=\"window.__rowMark=1\"></svg>"}),
            json!({}),
        ),
        one(
            json!({"html":format!("<iframe srcdoc=\"<script>parent.__rowMark=1{CLOSE}\"></iframe>")}),
            json!({}),
        ),
        one(
            json!({"html":"<b onmouseover=\"window.__rowMark=1\" style=\"background:url(http://example.invalid/b.png)\">hover</b>"}),
            json!({}),
        ),
        one(
            json!({"html":format!("<script>window.__rowMark=1{CLOSE}")}),
            json!({}),
        ),
        one(
            json!({"x":"1px;background:url(http://example.invalid/x.png);y:","html":"pos"}),
            json!({}),
        ),
        one(
            json!({"html":"bg"}),
            json!({"background":"url(http://example.invalid/bg.png)"}),
        ),
    ];
    for (row, doc) in rows.into_iter().enumerate() {
        let mut page = new_page(
            &browser,
            &base,
            &compress_document(&doc.to_string())?,
            &server.prefix,
        )?;
        page.wait("!!document.querySelector('#stage .el')")?;
        page.evaluate("document.querySelector('#stage .el b')?.dispatchEvent(new MouseEvent('mouseover',{bubbles:true}));true")?;
        let result=page.evaluate("({drawn:!!document.querySelector('#stage .el'),mark:window.__rowMark===1,foreign:[...document.querySelectorAll('#stage .el *')].filter(e=>!['B','STRONG','I','EM','U','S','CODE','BR','SPAN','SUB','SUP'].includes(e.tagName)||e.attributes.length).length})")?;
        if result["drawn"] != true || result["mark"] != false || result["foreign"] != 0 {
            return Err(invalid(format!("QR hostile row {row} failed: {result}")));
        }
        checks += 3;
        no_remote_or_exceptions(&mut page, &server.prefix)?;
        checks += 1;
        page.command("Page.close", json!({}))?;
    }
    // Observer negative control: a separate HTTP page without CSP requests
    // another loopback origin. Fetch must refuse it before forwarding it;
    // this does not depend on mixed-content or CSP rejection.
    // A lax-policy probe otherwise permits Chrome's automatic /favicon.ico
    // fetch. Give that browser resource an explicit local data URL; every
    // unexpected HTTP path must still fail rather than being filtered out.
    let probe_server = LocalServer::start(
        b"<!doctype html><meta charset=utf-8><link rel=icon href=\"data:,\"><title>transport probe</title>".to_vec(),
    )?;
    let mut probe = new_page(
        &browser,
        &format!("{}q/", probe_server.prefix),
        "",
        &probe_server.prefix,
    )?;
    probe.evaluate(&format!(
        "fetch({},{{mode:'no-cors'}}).catch(()=>{{}});true",
        serde_json::to_string(&format!("{}__qr_transport_probe", server.prefix))
            .map_err(invalid)?
    ))?;
    probe.evaluate("new Promise(resolve=>setTimeout(()=>resolve(true),150))")?;
    let observed = no_remote_or_exceptions(&mut probe, &probe_server.prefix)
        .err()
        .ok_or_else(|| invalid("QR transport negative control passed without request evidence"))?;
    if !observed.to_string().contains("Fetch.requestPaused")
        || !observed.to_string().contains("__qr_transport_probe")
    {
        return Err(invalid(
            "QR transport negative control failed for the wrong reason",
        ));
    }
    probe.command("Page.close", json!({}))?;
    let probe_paths = probe_server.finish()?;
    if probe_paths.iter().any(|path| path != "/q/") {
        return Err(invalid(format!(
            "QR transport probe received an unexpected request: {probe_paths:?}"
        )));
    }
    checks += 1;
    let paths = server.finish()?;
    if paths.len() < 9 || paths.iter().any(|path| path != "/q/") {
        return Err(invalid(
            "QR HTTP server received an unexpected path or a fragment payload",
        ));
    }
    checks += 1;
    eprintln!("QR projector: {checks} real Chrome controls passed (original seven hostile rows, formatting, default deck, navigation, CSP and no remote requests)");
    Ok(checks)
}
