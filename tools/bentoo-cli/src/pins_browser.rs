// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Real save/download and pinned-CSP release checks, using native Chrome CDP.
//! No signer, output write, external request or JavaScript host process.
use crate::{
    browser::{Browser, Page},
    release_pins::{self, Pins},
};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use std::{
    collections::HashSet,
    fs, io,
    io::Read,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    thread,
    time::{Duration, Instant},
};
mod http;
// This one-route shell server is also a rejecting proxy for child contexts.
pub(crate) use http::Server as OfflineShell;
const LIMIT: u64 = 128 * 1024 * 1024;
const BINDING: &str = "__bentooPinsViolationNative";
// The original /i regex has no /u flag: ASCII word boundaries/case folding.
const DENY: &str = r"(?i-u:\b(delete|remove|stop sharing|rotate|revoke|discard|reset|sign out|publish|share link|invite|start live|go live|leave|quit|update now|install|download|save|print|export|import|replace from|open file|duplicate as new|encrypt|password)\b)";
static NEXT: AtomicU64 = AtomicU64::new(0);
fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::other(message.into())
}
fn pause(ms: u64) {
    thread::sleep(Duration::from_millis(ms));
}
fn read(path: &Path) -> io::Result<String> {
    let file = fs::File::open(path)?;
    if !file.metadata()?.is_file() || file.metadata()?.len() > LIMIT {
        return Err(invalid("pins input is not a bounded regular file"));
    }
    let mut bytes = vec![];
    file.take(LIMIT + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > LIMIT {
        return Err(invalid("pins input exceeds its byte budget"));
    }
    String::from_utf8(bytes).map_err(|_| invalid("pins input is not UTF8"))
}
struct Work {
    path: PathBuf,
}
impl Work {
    fn new() -> io::Result<Self> {
        let path = std::env::temp_dir().join(format!(
            "bentoo-pins-browser-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path)?;
        Ok(Self {
            path: path.canonicalize()?,
        })
    }
}
impl Drop for Work {
    fn drop(&mut self) {
        if self.path.parent() == std::env::temp_dir().canonicalize().ok().as_deref()
            && self
                .path
                .file_name()
                .is_some_and(|s| s.to_string_lossy().starts_with("bentoo-pins-browser-"))
        {
            for _ in 0..20 {
                if fs::remove_dir_all(&self.path).is_ok() {
                    break;
                }
                pause(50);
            }
        }
    }
}
pub struct SaveProof {
    pub html: String,
    pub doc_id: Option<String>,
    pub reopened: bool,
}
pub struct BootReport {
    pub expected: Vec<Value>,
    pub unexpected: Vec<Value>,
    pub errors: Vec<String>,
    pub clicked: usize,
    pub blocked_requests: Vec<String>,
    pub security_log_count: usize,
}
pub struct Derivation {
    pub pins: Pins,
    pub saved_doc_id: Option<String>,
    pub saved_bytes: usize,
    pub boot: BootReport,
}

fn prepare(page: &mut Page) -> io::Result<()> {
    page.command("Page.enable", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command("Network.enable", json!({}))?;
    page.command(
        "Network.setBlockedURLs",
        json!({"urls":["ws://*","wss://*"]}),
    )?;
    page.command("Log.enable", json!({}))?;
    page.command("Fetch.enable",json!({"patterns":[{"urlPattern":"http://*","requestStage":"Request"},{"urlPattern":"https://*","requestStage":"Request"}]}))?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1440,"height":900,"deviceScaleFactor":1,"mobile":false}),
    )?;
    page.command("Emulation.setLocaleOverride", json!({"locale":"en-US"}))?;
    page.set_auto_dismiss_dialogs(true);
    page.command("Runtime.addBinding", json!({"name":BINDING}))?;
    page.command("Page.addScriptToEvaluateOnNewDocument",json!({"source":format!(r#"(()=>{{try{{localStorage.setItem('bento-lang','en');localStorage.setItem('bento-auto-check','off')}}catch{{}}Object.defineProperty(navigator,'language',{{get:()=> 'en-US'}});Object.defineProperty(navigator,'languages',{{get:()=> ['en-US','en']}});document.addEventListener('securitypolicyviolation',e=>{{globalThis.{BINDING}(JSON.stringify({{directive:e.effectiveDirective,disposition:e.disposition,blockedURI:e.blockedURI,sourceFile:e.sourceFile,line:e.lineNumber,column:e.columnNumber}}))}},true)}})()"#)}))?;
    Ok(())
}
fn key(page: &mut Page, key: &str, code: &str, number: u32, modifiers: u32) -> io::Result<()> {
    for event in ["keyDown", "keyUp"] {
        page.command("Input.dispatchKeyEvent",json!({"type":event,"key":key,"code":code,"windowsVirtualKeyCode":number,"nativeVirtualKeyCode":number,"modifiers":modifiers}))?;
    }
    Ok(())
}
fn click(page: &mut Page, x: f64, y: f64) -> io::Result<()> {
    page.command(
        "Input.dispatchMouseEvent",
        json!({"type":"mouseMoved","x":x,"y":y}),
    )?;
    for event in ["mousePressed", "mouseReleased"] {
        page.command(
            "Input.dispatchMouseEvent",
            json!({"type":event,"x":x,"y":y,"button":"left","clickCount":1}),
        )?;
    }
    Ok(())
}
fn file_url(path: &Path) -> io::Result<String> {
    reqwest::Url::from_file_path(path.canonicalize()?)
        .map(|u| u.to_string())
        .map_err(|_| invalid("cannot form local pins fixture URL"))
}
fn download_path(path: &Path) -> String {
    let value = path.to_string_lossy();
    #[cfg(windows)]
    if let Some(value) = value.strip_prefix(r"\\?\UNC\") {
        return format!(r"\\{value}");
    }
    #[cfg(windows)]
    if let Some(value) = value.strip_prefix(r"\\?\") {
        return value.to_string();
    }
    value.into_owned()
}
fn doc_id(page: &mut Page) -> io::Result<Option<String>> {
    Ok(page
        .evaluate("window.bento.doc.docId ?? null")?
        .as_str()
        .map(String::from))
}
fn errors(events: &[Value]) -> Vec<String> {
    events
        .iter()
        .filter(|e| e["method"] == "Runtime.exceptionThrown")
        .map(|e| e["params"]["exceptionDetails"].to_string())
        .collect()
}
fn wait_doc(page: &mut Page, phase: &str) -> io::Result<()> {
    let until = Instant::now() + Duration::from_secs(30);
    loop {
        if page.evaluate("!!window.bento?.doc")? == true {
            return Ok(());
        }
        if Instant::now() >= until {
            let state = page
                .evaluate("({url:location.href,title:document.title,state:document.readyState})")?;
            let events = page.take_events();
            return Err(invalid(format!(
                "{phase} did not boot in 30 seconds ({state}); page errors: {:?}; security: {:?}",
                errors(&events),
                events
                    .iter()
                    .filter(|e| e["method"] == "Log.entryAdded")
                    .map(|e| e["params"]["entry"]["text"].clone())
                    .collect::<Vec<_>>()
            )));
        }
        pause(50);
    }
}

/// Ctrl+S must create the app's own download. A picker stub, serialization API,
/// or guessed remover never substitutes for the actual saved bytes.
pub fn saved_by(shell: &Path, historic: bool) -> io::Result<SaveProof> {
    let work = Work::new()?;
    let proxy = http::Server::deny()?;
    let browser = Browser::launch_with_proxy(&proxy.addr)?;
    let mut page = browser.page()?;
    prepare(&mut page)?;
    page.command(
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source":"delete window.showSaveFilePicker;delete window.showOpenFilePicker;"}),
    )?;
    page.command(
        "Browser.setDownloadBehavior",
        json!({"behavior":"allow","downloadPath":download_path(&work.path),"eventsEnabled":true}),
    )?;
    page.command("Page.navigate", json!({"url":file_url(shell)?}))?;
    wait_doc(&mut page, "initial save shell")?;
    pause(1500);
    let identity = doc_id(&mut page)?;
    if !historic && identity.as_ref().is_none_or(|s| s.is_empty()) {
        return Err(invalid("current shell has no document identity"));
    }
    click(&mut page, 5.0, 5.0)?;
    key(
        &mut page,
        "s",
        "KeyS",
        83,
        if cfg!(target_os = "macos") { 4 } else { 2 },
    )?;
    let until = Instant::now() + Duration::from_secs(20);
    let saved = loop {
        page.evaluate("true")?;
        let save_errors = errors(&page.take_events());
        if !save_errors.is_empty() {
            return Err(invalid(format!(
                "save produced page errors before download: {save_errors:?}"
            )));
        }
        let mut complete = vec![];
        for item in fs::read_dir(&work.path)? {
            let item = item?;
            if !item.file_type()?.is_file() {
                return Err(invalid("download created an unexpected non-file"));
            }
            if item.path().extension().is_some_and(|s| s == "crdownload") {
                continue;
            }
            complete.push(item.path());
        }
        if complete.len() > 1 {
            return Err(invalid("Ctrl+S produced more than one download"));
        }
        if let Some(path) = complete.pop() {
            break path;
        }
        if Instant::now() >= until {
            let page_errors = errors(&page.take_events());
            return Err(invalid(format!(
                "Ctrl+S did not produce the app's download; page errors: {page_errors:?}"
            )));
        }
        pause(50);
    };
    let html = read(&saved)?;
    let blocks = release_pins::scan_blocks(&html);
    let docs: Vec<_> = blocks
        .iter()
        .filter(|b| b.id.as_deref() == Some("bento-doc"))
        .collect();
    if docs.len() != 1 {
        return Err(invalid(
            "saved download has no unique plaintext document block",
        ));
    }
    let document: Value = serde_json::from_str(docs[0].text)
        .map_err(|_| invalid("saved download's document is not JSON"))?;
    if let Some(id) = &identity {
        if document["docId"] != *id {
            return Err(invalid("Ctrl+S changed the document identity"));
        }
    }
    let first_errors = errors(&page.take_events());
    if !first_errors.is_empty() {
        return Err(invalid(format!(
            "save produced page errors: {first_errors:?}"
        )));
    }
    page.command("Page.close", json!({}))?;
    let mut reopened = browser.page()?;
    prepare(&mut reopened)?;
    reopened.command("Page.navigate", json!({"url":file_url(&saved)?}))?;
    wait_doc(&mut reopened, "download reopen")?;
    if doc_id(&mut reopened)? != identity {
        return Err(invalid("download changed identity when reopened"));
    }
    if reopened.evaluate("document.querySelectorAll('[data-bento-preview]').length")? != 0 {
        return Err(invalid(
            "saved preview remover did not remove the preview on reopen",
        ));
    }
    let reopened_errors = errors(&reopened.take_events());
    if !reopened_errors.is_empty() {
        return Err(invalid(format!(
            "saved file reopen produced page errors: {reopened_errors:?}"
        )));
    }
    reopened.command("Page.close", json!({}))?;
    proxy.denied()?;
    Ok(SaveProof {
        html,
        doc_id: identity,
        reopened: true,
    })
}

pub fn pinned_policy(pins: &Pins) -> io::Result<String> {
    pins.validate().map_err(invalid)?;
    if pins.script_src.is_empty() || pins.script_src.len() > 8 {
        return Err(invalid("pins have no bounded CSP hashes"));
    }
    for hash in &pins.script_src {
        let Some(value) = hash.strip_prefix("sha256-") else {
            return Err(invalid("pins contain a non-SHA256 CSP source"));
        };
        let bytes = STANDARD
            .decode(value)
            .map_err(|_| invalid("pins contain malformed CSP hash"))?;
        if bytes.len() != 32 || STANDARD.encode(bytes) != value {
            return Err(invalid("pins contain malformed CSP hash"));
        }
    }
    Ok(format!(
        "script-src {} blob: 'wasm-unsafe-eval'; style-src 'unsafe-inline'",
        pins.script_src
            .iter()
            .map(|h| format!("'{h}'"))
            .collect::<Vec<_>>()
            .join(" ")
    ))
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Position {
    pub line: usize,
    pub column: usize,
}
#[derive(Debug)]
pub struct Span {
    pub from: Position,
    pub to: Position,
}
fn position(html: &str, offset: usize) -> Position {
    let mut line = 1;
    let mut column = 1;
    for unit in html.encode_utf16().take(offset) {
        if unit == 10 {
            line += 1;
            column = 1;
        } else {
            column += 1;
        }
    }
    Position { line, column }
}
pub fn loader_span(html: &str, hash: &str) -> io::Result<Span> {
    let blocks = release_pins::scan_blocks(html);
    let found: Vec<_> = blocks
        .iter()
        .filter(|b| b.tag == "script" && b.src.is_none() && release_pins::csp_hash(b.text) == hash)
        .collect();
    if found.len() != 1 {
        return Err(invalid(
            "exactly one script must match the pinned loader hash",
        ));
    }
    Ok(Span {
        from: position(html, found[0].start_utf16),
        // Block.end includes the closing tag. Only the loader's text can
        // originate a designed refusal; adjacent same-line markup cannot.
        to: position(
            html,
            found[0].start_utf16 + found[0].text.encode_utf16().count(),
        ),
    })
}
fn within(span: &Span, line: usize, column: usize) -> bool {
    let point = (line, column);
    point >= (span.from.line, span.from.column) && point <= (span.to.line, span.to.column)
}
fn classify(
    html: &str,
    pins: &Pins,
    url: &str,
    events: Vec<Value>,
    clicked: usize,
) -> io::Result<BootReport> {
    let span = loader_span(
        html,
        pins.script_src
            .first()
            .ok_or_else(|| invalid("no loader CSP hash"))?,
    )?;
    let mut expected = vec![];
    let mut unexpected = vec![];
    let mut inline = 0;
    let mut evals = 0;
    let mut loggable = 0;
    let mut logged = 0;
    let mut blocked_requests = vec![];
    for event in &events {
        if event["method"] == "Runtime.bindingCalled" && event["params"]["name"] == BINDING {
            let v: Value = serde_json::from_str(
                event["params"]["payload"]
                    .as_str()
                    .ok_or_else(|| invalid("CSP event binding has no payload"))?,
            )
            .map_err(|_| invalid("malformed CSP event binding"))?;
            if !["enforce", "report"].contains(&v["disposition"].as_str().unwrap_or(""))
                || ["directive", "blockedURI", "sourceFile"]
                    .iter()
                    .any(|k| !v[k].is_string())
                || ["line", "column"].iter().any(|k| v[k].as_u64().is_none())
            {
                return Err(invalid("malformed CSP violation fields"));
            }
            if v["disposition"] != "enforce" {
                continue;
            }
            if v["blockedURI"] != "eval" {
                loggable += 1;
            }
            let in_loader = v["sourceFile"] == url
                && within(
                    &span,
                    v["line"].as_u64().unwrap_or(0) as usize,
                    v["column"].as_u64().unwrap_or(0) as usize,
                );
            let designed = if in_loader
                && v["directive"] == "script-src-elem"
                && v["blockedURI"] == "inline"
            {
                inline += 1;
                inline == 1
            } else if in_loader && v["directive"] == "script-src" && v["blockedURI"] == "eval" {
                evals += 1;
                evals == 1
            } else {
                false
            };
            if designed {
                expected.push(v);
            } else {
                unexpected.push(v);
            }
        }
        if event["method"] == "Log.entryAdded" {
            let entry = &event["params"]["entry"];
            if entry["source"] == "security"
                && entry["level"] == "error"
                && entry["text"]
                    .as_str()
                    .is_some_and(|t| t.contains("Content Security Policy"))
            {
                logged += 1;
            }
        }
        if event["method"] == "Network.requestWillBeSent" {
            if let Some(request) = event["params"]["request"]["url"].as_str() {
                if request.starts_with("http") && request != url {
                    blocked_requests.push(request.to_string());
                }
            }
        }
    }
    if logged != loggable {
        return Err(invalid(format!("CSP observation disagrees: {loggable} non-eval events, {logged} browser security errors")));
    }
    Ok(BootReport {
        expected,
        unexpected,
        errors: errors(&events),
        clicked,
        blocked_requests,
        security_log_count: logged,
    })
}

/// Each phase owns a fresh Chrome profile. The real response header is served
/// by a loopback-only Rust HTTP listener; every other network request is denied.
pub fn boot_under_pins(shell: &Path, pins: &Pins) -> io::Result<BootReport> {
    boot_under_pins_inner(shell, pins, true, 1500)
}

/// Boot under the pinned CSP without driving controls; used by the pinned-CSP
/// boot refusal check, which compares exact violation positions of doctored shells.
pub fn boot_under_pins_wait(shell: &Path, pins: &Pins, wait_ms: u64) -> io::Result<BootReport> {
    boot_under_pins_inner(shell, pins, false, wait_ms)
}

fn boot_under_pins_inner(
    shell: &Path,
    pins: &Pins,
    drive: bool,
    wait_ms: u64,
) -> io::Result<BootReport> {
    let html = read(shell)?;
    let policy = pinned_policy(pins)?;
    let server = http::Server::new(html.clone(), policy)?;
    let browser = Browser::launch_with_proxy(&server.addr)?;
    let mut page = browser.page()?;
    prepare(&mut page)?;
    page.allow_http_prefix(&server.origin)?;
    page.command("Page.navigate", json!({"url":server.url}))?;
    wait_doc(&mut page, "pinned CSP shell")
        .map_err(|e| invalid(format!("{e}; proxy denied: {:?}", server.denied())))?;
    pause(wait_ms);
    let clicked = if drive {
        click_everything(&mut page)?
    } else {
        0
    };
    pause(500);
    page.evaluate("true")?;
    let mut report = classify(&html, pins, &server.url, page.take_events(), clicked)?;
    report.blocked_requests.extend(server.denied()?);
    page.command("Page.close", json!({}))?;
    Ok(report)
}
pub fn derive(shell: &Path, historic: bool) -> io::Result<Derivation> {
    let html = read(shell)?;
    let saved = saved_by(shell, historic)?;
    let pins = release_pins::derive_pins(&html, &saved.html, historic).map_err(invalid)?;
    let problems = release_pins::check_against_pins(&saved.html, &pins);
    if !problems.is_empty() {
        return Err(invalid(format!(
            "saved file does not match its derived pins: {}",
            problems.join("; ")
        )));
    }
    let boot = boot_under_pins(shell, &pins)?;
    if !historic && (!boot.unexpected.is_empty() || !boot.errors.is_empty()) {
        return Err(invalid(format!(
            "pinned CSP boot failed: {} unexpected refusals, {} page errors",
            boot.unexpected.len(),
            boot.errors.len()
        )));
    }
    Ok(Derivation {
        pins,
        saved_doc_id: saved.doc_id,
        saved_bytes: saved.html.len(),
        boot,
    })
}

pub fn click_everything(page: &mut Page) -> io::Result<usize> {
    let deny = regex::Regex::new(DENY).unwrap();
    let mut seen = HashSet::new();
    let mut clicked = 0;
    for _ in 0..3 {
        let controls=page.evaluate(r#"(()=>{const els=[...document.querySelectorAll('body :is(button,[role="button"],[role="menuitem"],[role="tab"],summary,select,[aria-haspopup])')];window.__nativePinsControls=els;return els.length})()"#)?.as_u64().ok_or_else(||invalid("cannot enumerate pinned UI"))?;
        if controls > 20_000 {
            return Err(invalid("pinned UI control-count budget exceeded"));
        }
        let mut fresh = 0;
        for i in 0..controls {
            if clicked >= 400 {
                break;
            }
            let info=page.evaluate(&format!(r#"(()=>{{const el=window.__nativePinsControls[{i}];if(!el?.isConnected)return null;const r=el.getBoundingClientRect(),cs=getComputedStyle(el),label=(el.getAttribute('aria-label')||el.getAttribute('title')||el.textContent||'').trim().replace(/\s+/g,' ').slice(0,60);return {{visible:r.width>0&&r.height>0&&cs.visibility!=='hidden'&&cs.display!=='none',disabled:!!el.disabled||el.getAttribute('aria-disabled')==='true',label,key:`${{el.tagName}}|${{el.className}}|${{label}}`}}}})()"#))?;
            let Some(label) = info["label"].as_str() else {
                continue;
            };
            let Some(id) = info["key"].as_str() else {
                continue;
            };
            if info["visible"] != true
                || info["disabled"] == true
                || deny.is_match(label)
                || !seen.insert(id.to_string())
            {
                continue;
            }
            fresh += 1;
            let locate = format!(
                r#"(()=>{{const el=window.__nativePinsControls[{i}];if(!el?.isConnected)return null;let r=el.getBoundingClientRect();if(r.top<0||r.left<0||r.bottom>innerHeight||r.right>innerWidth){{el.scrollIntoView({{block:'center',inline:'nearest',behavior:'instant'}});r=el.getBoundingClientRect()}}const x=r.left+r.width/2,y=r.top+r.height/2,hit=document.elementFromPoint(x,y);return hit&&(hit===el||el.contains(hit))?{{x,y}}:null}})()"#
            );
            let mut point = page.evaluate(&locate)?;
            if point.is_null() {
                pause(60);
                point = page.evaluate(&locate)?;
            }
            let (Some(x), Some(y)) = (point["x"].as_f64(), point["y"].as_f64()) else {
                continue;
            };
            click(page, x, y)?;
            clicked += 1;
            pause(120);
            key(page, "Escape", "Escape", 27, 0)?;
        }
        if fresh == 0 || clicked >= 400 {
            break;
        }
    }
    Ok(clicked)
}
#[cfg(test)]
mod tests;
