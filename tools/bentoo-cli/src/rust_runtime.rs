// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native counterpart of the real packaged slides Rust-history runtime rig.
//! Edits, Rust undo/redo, JSON import, offline save/reopen and persisted locale
//! are exercised over Chrome DevTools Protocol with no JavaScript host process.
use crate::browser::{Browser, Page};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::{Path, PathBuf},
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const SOURCE: &str = "scripts/test-rust-runtime-browser.mjs";
const PIN: &str = "f17e9a364fc1de7a104464528dfc9c5444ec25bd3a7b869cc07f7e5c8c18d03a";
const SHELL: &str = "slides/dist-single/bentoo_slides.bento.html";
const BOOT: &str = "!!window.bentoo?.doc && !!window.bento?.i18n";
const INIT: &str = "Object.defineProperty(navigator,'language',{get:()=> 'zh-CN'});Object.defineProperty(navigator,'languages',{get:()=> ['zh-CN','zh']});try{localStorage.setItem('bento-auto-check','off')}catch{}";

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}

struct Work {
    path: PathBuf,
}
impl Work {
    fn new() -> io::Result<Self> {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(invalid)?
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "bentoo-native-runtime-{}-{nonce}",
            std::process::id()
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
                .is_some_and(|s| s.to_string_lossy().starts_with("bentoo-native-runtime-"))
        {
            for _ in 0..20 {
                if fs::remove_dir_all(&self.path).is_ok() {
                    break;
                }
                thread::sleep(Duration::from_millis(50));
            }
        }
    }
}

fn approve(root: &Path) -> io::Result<PathBuf> {
    let source = fs::read_to_string(root.join(SOURCE))?;
    let pin = format!(
        "{:x}",
        Sha256::digest(source.replace("\r\n", "\n").as_bytes())
    );
    if pin != PIN {
        return Err(invalid(
            "rust runtime original source changed; review its complete body before updating the pin",
        ));
    }
    root.join(SHELL).canonicalize().map_err(|_| {
        invalid("slides packaged shell is missing; build it with bentoo build --app slides")
    })
}

fn check(results: &mut Vec<(bool, String)>, condition: bool, message: impl Into<String>) {
    let message = message.into();
    println!("  {}    {}", if condition { "ok" } else { "FAIL" }, message);
    results.push((condition, message));
}

fn eq(
    results: &mut Vec<(bool, String)>,
    got: impl Into<Value>,
    want: impl Into<Value>,
    message: impl Into<String>,
) {
    let got = got.into();
    let want = want.into();
    let message = message.into();
    let ok = got == want;
    let note = if ok {
        message
    } else {
        format!("{message} (got {got}, want {want})")
    };
    check(results, ok, note);
}

fn url(path: &Path) -> io::Result<String> {
    reqwest::Url::from_file_path(path.canonicalize()?)
        .map(|u| u.to_string())
        .map_err(|_| invalid("cannot form local shell URL"))
}

fn reload(page: &mut Page) -> io::Result<()> {
    page.evaluate("window.__nativeRuntimeOldContext=true")?;
    page.command("Page.reload", json!({"ignoreCache":true}))?;
    let until = std::time::Instant::now() + Duration::from_secs(20);
    loop {
        if page.evaluate(
            "!window.__nativeRuntimeOldContext && !!window.bento?.doc && !!window.bento?.i18n",
        )? == true
        {
            return Ok(());
        }
        if std::time::Instant::now() >= until {
            let state = page.evaluate("({old:window.__nativeRuntimeOldContext,bento:!!window.bento,bentoo:!!window.bentoo,doc:!!window.bento?.doc,i18n:!!window.bento?.i18n,ready:document.readyState,url:location.href})")?;
            return Err(invalid(format!("runtime reload timed out: {state}")));
        }
        thread::sleep(Duration::from_millis(50));
    }
}

fn exceptions(page: &mut Page) -> Vec<String> {
    page.take_events()
        .into_iter()
        .filter(|event| event["method"] == "Runtime.exceptionThrown")
        .map(|event| event["params"]["exceptionDetails"].to_string())
        .collect()
}

fn wasm_requests(page: &mut Page) -> Vec<String> {
    page.take_events()
        .into_iter()
        .filter(|event| event["method"] == "Network.requestWillBeSent")
        .filter_map(|event| event["params"]["request"]["url"].as_str().map(String::from))
        .filter(|url| {
            url.split(['?', '#'])
                .next()
                .is_some_and(|s| s.ends_with(".wasm"))
        })
        .collect()
}

pub fn handles(command: &str) -> bool {
    command == "test-rust-runtime-browser"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(invalid(format!("unexpected argument: {other}"))),
        }
    }
    let shell = approve(root)?;
    let work = Work::new()?;
    let browser = Browser::launch()?;
    let mut page = browser.page()?;
    page.set_accept_dialogs(true);
    page.command("Page.enable", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command("Network.enable", json!({}))?;
    page.command("Emulation.setLocaleOverride", json!({"locale":"zh-CN"}))?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1440,"height":1000,"deviceScaleFactor":1,"mobile":false}),
    )?;
    page.command(
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source":INIT}),
    )?;
    page.set_mock_routes(vec![])?;
    let mut results = vec![];

    page.command("Page.navigate", json!({"url":url(&shell)?}))?;
    page.wait(BOOT)?;
    check(
        &mut results,
        page.evaluate("window.bentoo === window.bento")? == true,
        "new and legacy APIs address the same editor",
    );
    let opened = page.evaluate("({id:window.bentoo.doc.docId,title:window.bentoo.doc.title,locale:window.bentoo.i18n.locale(),runtime:window.bentoo.runtime})")?;
    eq(
        &mut results,
        opened["locale"].clone(),
        "en",
        "fresh Chinese browser defaults to English",
    );
    eq(
        &mut results,
        opened["runtime"]["backend"].clone(),
        "rust-wasm",
        "the runtime backend is Rust WASM",
    );
    eq(
        &mut results,
        opened["runtime"]["document"]["backend"].clone(),
        "rust-wasm",
        "the document history actually uses Rust",
    );
    check(
        &mut results,
        page.evaluate("document.title.includes('bentoo/slides')")? == true,
        "the real editor tab carries bentoo/slides branding",
    );

    let modifier = if page.evaluate("/Mac|iPhone|iPad/.test(navigator.platform)")? == true {
        4
    } else {
        2
    };
    let point = page.evaluate("(()=>{const e=document.querySelector('.ed-title');if(!e)return null;const r=e.getBoundingClientRect();return {x:r.x+r.width/2,y:r.y+r.height/2}})()")?;
    for kind in ["mousePressed", "mouseReleased"] {
        page.command(
            "Input.dispatchMouseEvent",
            json!({"type":kind,"x":point["x"],"y":point["y"],"button":"left","clickCount":1}),
        )?;
    }
    for kind in ["rawKeyDown", "keyUp"] {
        page.command(
            "Input.dispatchKeyEvent",
            json!({"type":kind,"key":"a","code":"KeyA","windowsVirtualKeyCode":65,"nativeVirtualKeyCode":65,"modifiers":if kind=="rawKeyDown" {modifier} else {0}}),
        )?;
    }
    page.command("Input.insertText", json!({"text":"Rust 🦀 中文"}))?;
    for kind in ["rawKeyDown", "keyUp"] {
        page.command(
            "Input.dispatchKeyEvent",
            json!({"type":kind,"key":"Tab","code":"Tab","windowsVirtualKeyCode":9,"nativeVirtualKeyCode":9,"modifiers":0}),
        )?;
    }
    page.wait("window.bentoo.doc.title==='Rust 🦀 中文'")?;
    check(
        &mut results,
        page.evaluate("window.bentoo.doc.title")? == "Rust 🦀 中文",
        "the Unicode title edit commits",
    );
    page.evaluate("window.bentoo.undo()")?;
    eq(
        &mut results,
        page.evaluate("window.bentoo.doc.title")?,
        opened["title"].clone(),
        "Rust undo restores the title",
    );
    page.evaluate("window.bentoo.redo()")?;
    eq(
        &mut results,
        page.evaluate("window.bentoo.doc.title")?,
        "Rust 🦀 中文",
        "Rust redo restores the Unicode title",
    );

    let imported = page.evaluate(
        r#"(()=>{
      const doc=window.bentoo.read();
      doc.title='Imported 😀';
      const result=window.bentoo.loadDoc(JSON.stringify(doc));
      return {ok:!!result,id:window.bentoo.doc.docId,title:window.bentoo.doc.title};
    })()"#,
    )?;
    eq(
        &mut results,
        imported,
        json!({"ok":true,"id":opened["id"],"title":"Imported 😀"}),
        "JSON import preserves document identity",
    );
    let saved = page
        .evaluate("window.bentoo.serialize()")?
        .as_str()
        .unwrap_or("")
        .to_string();
    eq(
        &mut results,
        saved.matches("id=\"bento-doc\"").count(),
        1,
        "saving writes one plaintext bento-doc block",
    );
    check(
        &mut results,
        ["bento/deflate-b86", "bento/lzma-b91", "bento/deflate-b64"]
            .iter()
            .any(|codec| saved.contains(codec)),
        "saving keeps the embedded compressed runtime",
    );
    let saved_path = work.path.join("saved.bento.html");
    fs::write(&saved_path, &saved)?;
    eq(
        &mut results,
        fs::read_to_string(&saved_path)?,
        saved,
        "the saved file round-trips byte for byte",
    );

    let saved_url = url(&saved_path)?;
    let nav = page.command("Page.navigate", json!({"url":saved_url.clone()}))?;
    if nav["errorText"].is_string() {
        return Err(invalid(format!("saved file navigation failed: {nav}")));
    }
    page.wait(BOOT)?;
    eq(
        &mut results,
        page.evaluate("window.bentoo.doc.title")?,
        "Imported 😀",
        "the saved document reopens with its title",
    );
    eq(
        &mut results,
        page.evaluate("window.bentoo.doc.docId")?,
        opened["id"].clone(),
        "the saved document reopens with its identity",
    );
    eq(
        &mut results,
        page.evaluate("window.bentoo.runtime.document.backend")?,
        "rust-wasm",
        "the reopened document still uses Rust history",
    );
    page.evaluate("window.bentoo.i18n.setLocale('zh-Hans')")?;
    reload(&mut page)?;
    eq(
        &mut results,
        page.evaluate("window.bentoo.i18n.locale()")?,
        "zh-Hans",
        "the locale persists across reload",
    );
    eq(
        &mut results,
        page.evaluate("window.bentoo.i18n.t('Save')")?,
        "保存",
        "the selected locale translates Save",
    );
    check(
        &mut results,
        page.evaluate("[...document.querySelectorAll('[title], [aria-label]')].map(n=>(n.getAttribute('title')??'')+' '+(n.getAttribute('aria-label')??'')).some(s=>s.includes('保存'))")? == true,
        "the rendered editor also uses the selected language",
    );
    page.wait("!document.getElementById('bento-splash')")?;
    let shot = page.command("Page.captureScreenshot", json!({"format":"png"}))?;
    let png = STANDARD
        .decode(
            shot["data"]
                .as_str()
                .ok_or_else(|| invalid("screenshot has no data"))?,
        )
        .map_err(invalid)?;
    let cache = root.join("scripts/.cache");
    fs::create_dir_all(&cache)?;
    fs::write(cache.join("bentoo-runtime.png"), png)?;
    page.evaluate("window.bentoo.i18n.setLocale('en')")?;
    reload(&mut page)?;
    eq(
        &mut results,
        page.evaluate("window.bentoo.i18n.locale()")?,
        "en",
        "English can be restored after a persisted locale",
    );
    let errs = exceptions(&mut page);
    let wasm = wasm_requests(&mut page);
    let err_note = if errs.is_empty() {
        String::new()
    } else {
        format!(": {}", errs.join(" | "))
    };
    check(
        &mut results,
        errs.is_empty(),
        format!("no page errors{err_note}"),
    );
    check(
        &mut results,
        wasm.is_empty(),
        format!("WASM is embedded; no model or module downloads are needed ({wasm:?})"),
    );
    page.command("Page.close", json!({}))?;

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let total = results.len();
    if machine {
        println!(
            "{}",
            json!({"command":"test-rust-runtime-browser","passed":passed,"checks":total,"failures":total-passed})
        );
    }
    println!("\n{passed}/{total} checks passed");
    if passed != total {
        return Err(invalid(format!("{} checks failed", total - passed)));
    }
    Ok(())
}
