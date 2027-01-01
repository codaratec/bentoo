// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native counterpart of the packaged form password-protection rig.
//! The original wrapper is pinned; the first-response suggestion, IndexedDB
//! recovery snapshots, the password dialog and envelope saves, plain form
//! copies, the reopen gate and password removal are driven in Chrome over CDP.
use crate::browser::{Browser, Page};
use regex::Regex;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const SOURCE: &str = "scripts/test-form-password-browser.mjs";
const PIN: &str = "5f8acd448f91faf6c3d1959265d23acb5a1ff4ce73295e58ef4d588d0ce229aa";
const SHELL: &str = "form/dist-single/Bento_Form.bento.html";
const TITLE: &str = "Quince Lantern Picnic";
const NAME: &str = "Persimmon Orchard Seventeen";
const NAME2: &str = "Medlar Harbour Ninety";
const CHOICE: &str = "Yes, I will be there";
const PASS: &str = "correct horse battery staple";
const OPEN: &str = "<script type=\"application/bento+json\" id=\"bento-doc\">";
const SUGGESTION: &str = "[data-password-suggestion]";
const INIT: &str = r#"(()=>{try{delete window.showSaveFilePicker}catch{}window.__nativeConsoleErrors=[];const ce=console.error.bind(console);console.error=(...a)=>{try{window.__nativeConsoleErrors.push(a.map(x=>typeof x==='string'?x:(x&&x.stack)||String(x)).join(' '))}catch{};return ce(...a)}})();"#;

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}

fn approve(root: &Path) -> io::Result<String> {
    let source = fs::read_to_string(root.join(SOURCE))?;
    let pin = format!(
        "{:x}",
        Sha256::digest(source.replace("\r\n", "\n").as_bytes())
    );
    if pin != PIN {
        return Err(invalid(
            "form password original source changed; review its complete body before updating the pin",
        ));
    }
    let shell = root.join(SHELL).canonicalize().map_err(|_| {
        invalid("form packaged shell is missing; build it with bentoo build --app form")
    })?;
    reqwest::Url::from_file_path(&shell)
        .map_err(|_| invalid("invalid packaged shell path"))
        .map(|url| url.to_string())
}

fn file_url(path: &Path) -> io::Result<String> {
    reqwest::Url::from_file_path(path)
        .map_err(|_| invalid("invalid file path"))
        .map(|url| url.to_string())
}

fn check(results: &mut Vec<(bool, String)>, condition: bool, message: impl Into<String>) {
    let message = message.into();
    println!(
        "  {}    {}",
        if condition { "ok" } else { "FAIL" },
        message
    );
    results.push((condition, message));
}

fn sleep(ms: u64) {
    thread::sleep(Duration::from_millis(ms));
}

fn block_of(html: &str) -> Option<&str> {
    let start = html.find(OPEN)? + OPEN.len();
    let end = html[start..].find("</script>")? + start;
    Some(&html[start..end])
}

fn parsed(html: &str) -> Option<Value> {
    serde_json::from_str(block_of(html)?).ok()
}

struct Scratch(PathBuf);
impl Scratch {
    fn new(prefix: &str) -> io::Result<Self> {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(invalid)?
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "bentoo-native-{prefix}-{}-{nonce}",
            std::process::id()
        ));
        fs::create_dir(&path)?;
        Ok(Self(path))
    }
    fn join(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        if self.0.parent() == Some(std::env::temp_dir().as_path())
            && self
                .0
                .file_name()
                .is_some_and(|s| s.to_string_lossy().starts_with("bentoo-native-form-password-"))
        {
            for _ in 0..10 {
                if fs::remove_dir_all(&self.0).is_ok() {
                    break;
                }
                thread::sleep(Duration::from_millis(30));
            }
        }
    }
}

#[derive(Default)]
struct Watch {
    errors: Vec<String>,
    requests: Vec<String>,
    outside: Vec<String>,
    sockets: Vec<String>,
}

fn collect(page: &mut Page, name: &str, watch: &mut Watch) {
    for event in page.take_events() {
        match event["method"].as_str() {
            Some("Runtime.exceptionThrown") => {
                let details = &event["params"]["exceptionDetails"];
                let text = details["exception"]["description"]
                    .as_str()
                    .or_else(|| details["text"].as_str())
                    .unwrap_or("exception");
                let first = text.lines().next().unwrap_or(text).to_string();
                watch.errors.push(format!("{name}: {first}"));
            }
            Some("Network.requestWillBeSent") => {
                if let Some(url) = event["params"]["request"]["url"].as_str() {
                    watch.requests.push(url.to_string());
                    if !(url.starts_with("file:")
                        || url.starts_with("blob:")
                        || url.starts_with("data:"))
                    {
                        watch.outside.push(url.to_string());
                    }
                }
            }
            _ => {}
        }
    }
    if let Ok(value) = page.evaluate("window.__nativeConsoleErrors||[]") {
        if let Some(items) = value.as_array() {
            for item in items {
                if let Some(text) = item.as_str() {
                    watch.errors.push(format!("{name}: console: {text}"));
                }
            }
        }
        let _ = page.evaluate(
            "(()=>{if(window.__nativeConsoleErrors)window.__nativeConsoleErrors.length=0;return true})()",
        );
    }
    if let Ok(value) = page.evaluate("window.__nativeBlockedWebSockets||[]") {
        if let Some(items) = value.as_array() {
            for item in items {
                if let Some(url) = item.as_str() {
                    watch.sockets.push(url.to_string());
                }
            }
        }
        let _ = page.evaluate(
            "(()=>{if(window.__nativeBlockedWebSockets)window.__nativeBlockedWebSockets.length=0;return true})()",
        );
    }
}

fn mouse_click(page: &mut Page, x: f64, y: f64) -> io::Result<()> {
    page.command(
        "Input.dispatchMouseEvent",
        json!({"type":"mouseMoved","x":x,"y":y,"button":"none","buttons":0,"clickCount":0,"modifiers":0,"pointerType":"mouse"}),
    )?;
    page.command(
        "Input.dispatchMouseEvent",
        json!({"type":"mousePressed","x":x,"y":y,"button":"left","buttons":1,"clickCount":1,"modifiers":0,"pointerType":"mouse"}),
    )?;
    page.command(
        "Input.dispatchMouseEvent",
        json!({"type":"mouseReleased","x":x,"y":y,"button":"left","buttons":0,"clickCount":1,"modifiers":0,"pointerType":"mouse"}),
    )?;
    sleep(40);
    Ok(())
}

fn point_of(page: &mut Page, expression: &str) -> io::Result<Option<(f64, f64)>> {
    let until = Instant::now() + Duration::from_secs(8);
    loop {
        let value = page.evaluate(&format!(
            "(()=>{{const e={expression};if(!e)return null;const r=e.getBoundingClientRect();if(!r.width||!r.height||getComputedStyle(e).display==='none'||getComputedStyle(e).visibility==='hidden')return null;e.scrollIntoView({{block:'center',inline:'center'}});const q=e.getBoundingClientRect();return {{x:q.x+q.width/2,y:q.y+q.height/2}}}})()"
        ))?;
        if let (Some(x), Some(y)) = (value["x"].as_f64(), value["y"].as_f64()) {
            return Ok(Some((x, y)));
        }
        if Instant::now() >= until {
            return Ok(None);
        }
        sleep(50);
    }
}

fn click_expr(page: &mut Page, expression: &str) -> io::Result<()> {
    let (x, y) = point_of(page, expression)?
        .ok_or_else(|| invalid(format!("missing visible element {expression}")))?;
    mouse_click(page, x, y)
}

fn click_sel(page: &mut Page, selector: &str) -> io::Result<()> {
    click_expr(page, &format!("document.querySelector({})", json!(selector)))
}

fn click_text(page: &mut Page, selector: &str, text: &str, exact: bool) -> io::Result<bool> {
    let condition = if exact {
        format!("e.textContent.trim()==={}", json!(text))
    } else {
        format!("e.textContent.includes({})", json!(text))
    };
    let value = page.evaluate(&format!(
        r#"(()=>{{const e=[...document.querySelectorAll({sel})].find(e=>({cond})&&(()=>{{const r=e.getBoundingClientRect();const c=getComputedStyle(e);return r.width>0&&r.height>0&&c.display!=='none'&&c.visibility!=='hidden'}})());if(!e)return null;e.scrollIntoView({{block:'center',inline:'center'}});const q=e.getBoundingClientRect();return {{x:q.x+q.width/2,y:q.y+q.height/2}}}})()"#,
        sel = json!(selector),
        cond = condition
    ))?;
    if let (Some(x), Some(y)) = (value["x"].as_f64(), value["y"].as_f64()) {
        mouse_click(page, x, y)?;
        return Ok(true);
    }
    Ok(false)
}

fn press_named(page: &mut Page, key: &str, code: &str, vk: u32) -> io::Result<()> {
    page.command(
        "Input.dispatchKeyEvent",
        json!({"type":"rawKeyDown","key":key,"code":code,"windowsVirtualKeyCode":vk,"nativeVirtualKeyCode":vk,"modifiers":0}),
    )?;
    page.command(
        "Input.dispatchKeyEvent",
        json!({"type":"keyUp","key":key,"code":code,"windowsVirtualKeyCode":vk,"nativeVirtualKeyCode":vk,"modifiers":0}),
    )?;
    Ok(())
}

fn press_enter(page: &mut Page) -> io::Result<()> {
    page.command(
        "Input.dispatchKeyEvent",
        json!({"type":"keyDown","key":"Enter","code":"Enter","windowsVirtualKeyCode":13,"nativeVirtualKeyCode":13,"text":"\r","unmodifiedText":"\r","modifiers":0}),
    )?;
    page.command(
        "Input.dispatchKeyEvent",
        json!({"type":"keyUp","key":"Enter","code":"Enter","windowsVirtualKeyCode":13,"nativeVirtualKeyCode":13,"modifiers":0}),
    )?;
    Ok(())
}

fn press_escape(page: &mut Page) -> io::Result<()> {
    press_named(page, "Escape", "Escape", 27)
}

fn fill_nth(page: &mut Page, selector: &str, index: usize, value: &str) -> io::Result<()> {
    page.evaluate(&format!(
        r#"(()=>{{const el=document.querySelectorAll({sel})[{index}];if(!el)throw new Error('missing '+{sel});el.focus();const p=el.tagName==='TEXTAREA'?HTMLTextAreaElement.prototype:HTMLInputElement.prototype;Object.getOwnPropertyDescriptor(p,'value').set.call(el,{val});el.dispatchEvent(new Event('input',{{bubbles:true}}));return true}})()"#,
        sel = json!(selector),
        val = json!(value)
    ))?;
    Ok(())
}

fn fill_sel(page: &mut Page, selector: &str, value: &str) -> io::Result<()> {
    fill_nth(page, selector, 0, value)
}

fn count_sel(page: &mut Page, selector: &str) -> io::Result<usize> {
    Ok(page
        .evaluate(&format!(
            "document.querySelectorAll({}).length",
            json!(selector)
        ))?
        .as_u64()
        .unwrap_or(0) as usize)
}

fn count_text(page: &mut Page, selector: &str, text: &str) -> io::Result<usize> {
    Ok(page
        .evaluate(&format!(
            "[...document.querySelectorAll({sel})].filter(e=>e.textContent.includes({text})).length",
            sel = json!(selector),
            text = json!(text)
        ))?
        .as_u64()
        .unwrap_or(0) as usize)
}

fn wait_for(page: &mut Page, expression: &str, secs: u64) -> io::Result<bool> {
    let until = Instant::now() + Duration::from_secs(secs);
    loop {
        if page.evaluate(expression)? == true {
            return Ok(true);
        }
        if Instant::now() >= until {
            return Ok(false);
        }
        sleep(50);
    }
}

fn open_page(browser: &Browser, url: &str) -> io::Result<Page> {
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Page.bringToFront", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command("Network.enable", json!({}))?;
    page.set_mock_routes(vec![])?;
    page.command(
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source":INIT}),
    )?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1280,"height":900,"deviceScaleFactor":1,"mobile":false,"screenWidth":1280,"screenHeight":900}),
    )?;
    page.command("Page.navigate", json!({"url":url}))?;
    Ok(page)
}

fn close_page(page: &mut Page) {
    let _ = page.command("Page.close", json!({}));
}

fn menu_item(page: &mut Page, label: &str) -> io::Result<()> {
    click_sel(page, ".fm-right .bkm-trigger")?;
    sleep(120);
    if !click_text(page, ".bkm-item", label, false)? {
        return Err(invalid(format!("menu item {label} not found")));
    }
    sleep(120);
    Ok(())
}

fn menu_labels(page: &mut Page) -> io::Result<Vec<String>> {
    click_sel(page, ".fm-right .bkm-trigger")?;
    sleep(120);
    let value =
        page.evaluate("[...document.querySelectorAll('.bkm-item .bkm-text')].map(n=>n.textContent)")?;
    press_escape(page)?;
    sleep(120);
    Ok(value
        .as_array()
        .into_iter()
        .flatten()
        .map(|v| v.as_str().unwrap_or("").to_string())
        .collect())
}

fn download_of(
    page: &mut Page,
    dir: &Path,
    action: impl FnOnce(&mut Page) -> io::Result<()>,
) -> io::Result<(String, String)> {
    fs::create_dir_all(dir)?;
    page.command(
        "Browser.setDownloadBehavior",
        json!({"behavior":"allow","downloadPath":dir}),
    )?;
    action(page)?;
    let until = Instant::now() + Duration::from_secs(15);
    let mut last_size = 0u64;
    loop {
        if let Ok(entries) = fs::read_dir(dir) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                if !name.ends_with(".bento.html") || name.ends_with(".crdownload") {
                    continue;
                }
                if let Ok(meta) = entry.metadata() {
                    let size = meta.len();
                    if meta.is_file()
                        && size > 0
                        && size == last_size
                        && !dir.join(format!("{name}.crdownload")).exists()
                    {
                        let bytes = fs::read(entry.path())?;
                        return Ok((name, String::from_utf8_lossy(&bytes).into_owned()));
                    }
                    last_size = size;
                }
            }
        }
        if Instant::now() >= until {
            return Err(invalid("download did not arrive"));
        }
        sleep(40);
    }
}

fn recovery_of(page: &mut Page, doc_id: &str) -> io::Result<Option<String>> {
    let value = page.evaluate(&format!(
        r#"(async()=>{{if(!(await indexedDB.databases()).some(d=>d.name==='bento-form-autosave'))return null;const db=await new Promise((res,rej)=>{{const r=indexedDB.open('bento-form-autosave');r.onsuccess=()=>res(r.result);r.onerror=()=>rej(r.error)}});try{{if(!db.objectStoreNames.contains('recovery'))return null;const row=await new Promise((res,rej)=>{{const r=db.transaction('recovery').objectStore('recovery').get({doc});r.onsuccess=()=>res(r.result);r.onerror=()=>rej(r.error)}});return row?row.json:null}}finally{{db.close()}}}})()"#,
        doc = json!(doc_id)
    ))?;
    Ok(value.as_str().map(|s| s.to_string()))
}

fn answer(
    browser: &Browser,
    file: &Path,
    name: &str,
    watch: &mut Watch,
) -> io::Result<(Value, String)> {
    let url = file_url(file)?;
    let mut page = open_page(browser, &url)?;
    wait_for(&mut page, "!!window.bento?.doc", 20)?;
    let shape = page.evaluate(
        "({mode:window.bento.mode,locked:window.bento.locked,fill:document.querySelectorAll('[data-fill]').length,gate:document.querySelectorAll('[data-gate]').length,builder:document.querySelectorAll('[data-builder]').length})",
    )?;
    fill_sel(&mut page, "[data-item=\"q-name\"] input", name)?;
    if !click_text(&mut page, "[data-item=\"q-coming\"] label", CHOICE, false)? {
        return Err(invalid("choice label not found"));
    }
    for _ in 0..10 {
        if !click_text(&mut page, "[data-fill] button", "Next", true)? {
            break;
        }
        sleep(80);
    }
    click_sel(&mut page, "[data-fill] button[type=\"submit\"]")?;
    let _ = wait_for(
        &mut page,
        "!!document.querySelector('[data-response-code]')",
        5,
    )?;
    let code = page
        .evaluate("document.querySelector('[data-response-code]')?.value ?? ''")?
        .as_str()
        .unwrap_or("")
        .to_string();
    collect(&mut page, "form copy", watch);
    close_page(&mut page);
    Ok((shape, code))
}

fn save_of(
    page: &mut Page,
    dir: &Path,
) -> io::Result<(String, String)> {
    download_of(page, dir, |page| {
        click_sel(page, ".fm-right button[aria-label=\"Save\"]")
    })
}

fn string_array(values: &[&str], html: &str) -> Vec<String> {
    values
        .iter()
        .filter(|needle| html.contains(*needle))
        .map(|needle| needle.to_string())
        .collect()
}

pub fn handles(command: &str) -> bool {
    command == "test-form-password-browser"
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
    let scratch = Scratch::new("form-password")?;
    let browser = Browser::launch()?;
    let mut watch = Watch::default();
    let mut results = vec![];
    let mut download_index = 0usize;
    let next_dir = |index: &mut usize| -> PathBuf {
        *index += 1;
        scratch.0.join(format!("dl-{index}"))
    };

    // ---- the owner file, a title of its own, and two answered copies
    let mut owner = open_page(&browser, &shell)?;
    wait_for(&mut owner, "!!window.bento?.doc", 20)?;
    let _ = wait_for(&mut owner, "!!window.bento.doc.collect?.priv", 5)?;
    owner.evaluate(&format!(
        "window.bento.loadDoc({{...window.bento.doc, title:{}}})",
        json!(TITLE)
    ))?;
    let info = owner.evaluate(
        "({docId:window.bento.doc.docId,priv:window.bento.doc.collect.priv})",
    )?;
    let doc_id = info["docId"].as_str().unwrap_or("").to_string();
    let priv_key = info["priv"].as_str().unwrap_or("").to_string();
    check(
        &mut results,
        priv_key.len() > 20,
        "the owner file holds a private key (the needle for the saved bytes)",
    );
    let plain_copy = scratch.join("plain-form.bento.html");
    fs::write(
        &plain_copy,
        owner
            .evaluate("window.bento.serializeCopy()")?
            .as_str()
            .unwrap_or(""),
    )?;
    let (_, code_one) = answer(&browser, &plain_copy, NAME, &mut watch)?;
    let (_, code_two) = answer(&browser, &plain_copy, NAME2, &mut watch)?;
    check(
        &mut results,
        code_one.len() > 40 && code_two.len() > 40 && code_one != code_two,
        "two people answered the form copy",
    );

    // ---- 1. the suggestion, once
    check(
        &mut results,
        count_sel(&mut owner, SUGGESTION)? == 0,
        "before any response there is no password suggestion",
    );
    click_sel(&mut owner, "[data-tab=\"results\"]")?;
    owner.evaluate(&format!(
        "window.bento.importResponses([{}])",
        json!(code_one)
    ))?;
    let said = owner.evaluate(&format!(
        "document.querySelector({})?.textContent ?? ''",
        json!(SUGGESTION)
    ))?;
    let said = said.as_str().unwrap_or("");
    let said_re = Regex::new(r"holds people's answers\. Set a password to protect it\.").map_err(invalid)?;
    let suggestion_buttons = format!("{SUGGESTION} button");
    check(
        &mut results,
        count_sel(&mut owner, SUGGESTION)? == 1
            && said_re.is_match(said)
            && count_text(&mut owner, &suggestion_buttons, "Set password…")? == 1,
        format!(
            "the first response to arrive suggests a password, with a Set password… button (\"{said}\")"
        ),
    );
    if !click_text(&mut owner, &suggestion_buttons, "Not now", false)? {
        return Err(invalid("the Not now button was not found"));
    }
    check(
        &mut results,
        count_sel(&mut owner, SUGGESTION)? == 0
            && owner.evaluate("window.bento.sealed === false")? == true,
        "\"Not now\" dismisses it and sets nothing",
    );
    let second = owner.evaluate(&format!(
        "window.bento.importResponses([{}])",
        json!(code_two)
    ))?;
    check(
        &mut results,
        second["added"].as_i64() == Some(1) && count_sel(&mut owner, SUGGESTION)? == 0,
        format!("a second response is added and does not ask again ({second})"),
    );

    // ---- 2. unprotected: the browser keeps a recovery snapshot
    sleep(3200);
    let recovery = recovery_of(&mut owner, &doc_id)?;
    check(
        &mut results,
        recovery.as_deref().is_some_and(|json| json.contains(NAME)),
        "before a password, the browser keeps a recovery snapshot holding the answers (the probe sees one)",
    );
    let labels = menu_labels(&mut owner)?;
    check(
        &mut results,
        labels.iter().any(|l| l == "Set password…")
            && !labels.iter().any(|l| l == "Remove password…"),
        "the menu offers Set password… and not the other two",
    );

    // ---- 3. set a password through the menu and the dialog
    menu_item(&mut owner, "Set password…")?;
    fill_nth(&mut owner, ".bkd-card input[type=password]", 0, PASS)?;
    fill_nth(
        &mut owner,
        ".bkd-card input[type=password]",
        1,
        &format!("{PASS} typo"),
    )?;
    click_sel(&mut owner, ".bkd-actions .fm-primary")?;
    sleep(120);
    let dialog = owner.evaluate(
        "({sealed:window.bento.sealed,alert:document.querySelector('.bkd-card [role=alert]')?.textContent||'',says:/cannot be recovered by anyone/.test(document.querySelector('.bkd-card')?.textContent||''),fields:document.querySelectorAll('.bkd-card label input[type=password]').length})",
    )?;
    let mismatch = Regex::new("do not match").map_err(invalid)?;
    check(
        &mut results,
        dialog["sealed"].as_bool() == Some(false)
            && mismatch.is_match(dialog["alert"].as_str().unwrap_or(""))
            && dialog["says"].as_bool() == Some(true)
            && dialog["fields"].as_i64() == Some(2),
        "the dialog asks twice in labelled fields, refuses two that differ, and says a lost password cannot be recovered by anyone",
    );
    fill_nth(&mut owner, ".bkd-card input[type=password]", 1, PASS)?;
    click_sel(&mut owner, ".bkd-actions .fm-primary")?;
    let _ = wait_for(&mut owner, "window.bento.sealed === true", 5)?;
    let after_set = owner.evaluate(
        "({sealed:window.bento.sealed,status:document.querySelector('.fm-status')?.textContent||'',dirty:document.querySelector('.fm-right button[aria-label=\"Save\"]')?.classList.contains('fm-dirty')??false,title:document.title,keys:Object.keys(window.bento).join(),json:JSON.stringify(window.bento.doc)})",
    )?;
    let applies = Regex::new("applies from the next save").map_err(invalid)?;
    check(
        &mut results,
        after_set["sealed"].as_bool() == Some(true)
            && after_set["dirty"].as_bool() == Some(true)
            && applies.is_match(after_set["status"].as_str().unwrap_or(""))
            && !after_set["title"].as_str().unwrap_or("").contains(TITLE),
        format!(
            "with a password set the form is unsaved, says it applies from the next save, and the tab drops the title (\"{}\")",
            after_set["status"].as_str().unwrap_or("")
        ),
    );
    let keys = after_set["keys"].as_str().unwrap_or("");
    check(
        &mut results,
        !keys.to_lowercase().contains("pass")
            && !after_set["json"].as_str().unwrap_or("").contains(PASS),
        format!("window.bento exposes no password ({keys})"),
    );
    let labels = menu_labels(&mut owner)?;
    check(
        &mut results,
        labels.iter().any(|l| l == "Change password…")
            && labels.iter().any(|l| l == "Remove password…")
            && !labels.iter().any(|l| l == "Set password…"),
        "the menu now offers Change password… and Remove password…",
    );
    sleep(400);
    check(
        &mut results,
        recovery_of(&mut owner, &doc_id)?.is_none(),
        "setting a password deletes the plaintext snapshot the browser was keeping",
    );
    owner.evaluate(&format!(
        "window.bento.loadDoc({{...window.bento.doc, title:{}}})",
        json!(format!("{TITLE} Two"))
    ))?;
    sleep(3200);
    check(
        &mut results,
        recovery_of(&mut owner, &doc_id)?.is_none()
            && owner
                .evaluate("window.bento.doc.title.endsWith('Two')")?
                == true,
        "an edit made while a password is set is not kept in the browser in the clear",
    );

    // ---- 4. the saved owner file
    let sealed_dir = next_dir(&mut download_index);
    let (sealed_name, sealed_html) = save_of(&mut owner, &sealed_dir)?;
    let env = parsed(&sealed_html);
    let env_keys = env
        .as_ref()
        .and_then(|v| v.as_object())
        .map(|o| {
            let mut keys: Vec<String> = o.keys().cloned().collect();
            keys.sort();
            keys.join(",")
        })
        .unwrap_or_default();
    check(
        &mut results,
        env.as_ref().is_some_and(|env| {
            env["format"] == "bento/enc"
                && env["v"].as_i64() == Some(1)
                && env["data"].as_str().is_some_and(|s| s.len() > 200)
        }) && env_keys == "data,format,it,iv,salt,v",
        format!(
            "the saved block is a bento/enc envelope and nothing else ({env_keys})"
        ),
    );
    let clear: [&str; 8] = [
        NAME,
        NAME2,
        CHOICE,
        TITLE,
        &priv_key,
        PASS,
        "\"responses\"",
        "\"collect\"",
    ];
    let leaks = string_array(&clear, &sealed_html);
    let short_leaks: Vec<String> = leaks
        .iter()
        .map(|s| s.chars().take(12).collect())
        .collect();
    check(
        &mut results,
        leaks.is_empty() && !sealed_name.contains("Quince"),
        format!(
            "no answer, no private key, no title and no password is anywhere in the saved bytes or the file name ({:?}, {sealed_name})",
            short_leaks
        ),
    );

    // ---- 5. the form copy is never encrypted; the duplicate is
    let copy_dir = next_dir(&mut download_index);
    let (copy_name, copy_html) = download_of(&mut owner, &copy_dir, |page| {
        menu_item(page, "Save form for respondents…")
    })?;
    let copy_doc = parsed(&copy_html);
    let copy_name_re = Regex::new(r"^Quince_Lantern_Picnic_Two-form\.bento\.html$").map_err(invalid)?;
    check(
        &mut results,
        copy_doc.as_ref().is_some_and(|doc| {
            doc["format"] == "bento/form"
                && doc["copy"] == "form"
                && doc["collect"]["pub"].as_str().is_some_and(|s| !s.is_empty())
        }) && copy_name_re.is_match(&copy_name),
        format!(
            "the form copy saved from a protected owner file is a plain bento/form document, not an envelope, under its own name ({}, {copy_name})",
            copy_doc
                .as_ref()
                .map(|d| d["format"].as_str().unwrap_or("").to_string())
                .unwrap_or_default()
        ),
    );
    let copy_clean = !copy_html.contains(&priv_key)
        && !copy_html.contains(PASS)
        && !copy_html.contains(NAME)
        && copy_doc
            .as_ref()
            .and_then(|doc| doc.as_object())
            .is_some_and(|o| !o.contains_key("responses"))
        && !Regex::new("\"salt\"|bento/enc")
            .map_err(invalid)?
            .is_match(block_of(&copy_html).unwrap_or(""));
    check(
        &mut results,
        copy_clean,
        "it holds no private key, no password, no answers and no mark of encryption",
    );
    let collector_dir = next_dir(&mut download_index);
    let (collector_name, collector_html) = download_of(&mut owner, &collector_dir, |page| {
        menu_item(page, "Save collector for one shared device…")
    })?;
    let col_doc = parsed(&collector_html);
    let collector_ok = col_doc.as_ref().is_some_and(|doc| {
        doc["format"] == "bento/form"
            && doc["copy"] == "collector"
            && doc["collects"].as_str() == Some(doc_id.as_str())
            && doc["sealed"] == json!([])
    }) && !collector_html.contains(&priv_key)
        && !collector_html.contains(PASS)
        && !collector_html.contains(NAME);
    check(
        &mut results,
        collector_ok,
        format!(
            "the collector saved beside it is plain too, with no private key, password or answer ({}, {})",
            col_doc
                .as_ref()
                .map(|d| d["format"].as_str().unwrap_or("").to_string())
                .unwrap_or_default(),
            col_doc
                .as_ref()
                .map(|d| d["copy"].as_str().unwrap_or("").to_string())
                .unwrap_or_default()
        ),
    );
    let _ = collector_name;
    let dup_dir = next_dir(&mut download_index);
    let (_, dup_html) = download_of(&mut owner, &dup_dir, |page| {
        menu_item(page, "Duplicate as new form…")
    })?;
    check(
        &mut results,
        parsed(&dup_html)
            .as_ref()
            .is_some_and(|doc| doc["format"] == "bento/enc")
            && string_array(&clear, &dup_html).is_empty(),
        "the duplicate saved at the same moment IS an envelope: the password was held when the form copy was written plain",
    );
    let copy_file = scratch.join("sent-form.bento.html");
    fs::write(&copy_file, &copy_html)?;
    let (three_shape, three_code) = answer(&browser, &copy_file, "Third Person", &mut watch)?;
    check(
        &mut results,
        three_shape["mode"] == "fill"
            && three_shape["fill"].as_i64() == Some(1)
            && three_shape["gate"].as_i64() == Some(0)
            && three_shape["builder"].as_i64() == Some(0)
            && three_shape["locked"].is_null()
            && three_code.len() > 40,
        format!("that form copy opens straight into fill mode, no gate, and can be answered ({three_shape})"),
    );
    collect(&mut owner, "owner", &mut watch);
    close_page(&mut owner);

    // ---- 6. reopen: the gate
    let sealed_file = scratch.join("owner-sealed.bento.html");
    fs::write(&sealed_file, &sealed_html)?;
    let mut g = open_page(&browser, &file_url(&sealed_file)?)?;
    wait_for(&mut g, "!!window.bento", 20)?;
    wait_for(
        &mut g,
        "!!document.querySelector('[data-gate] input[type=password]')",
        8,
    )?;
    let gate = g.evaluate(
        r#"(()=>{const input=document.querySelector('[data-gate] input[type=password]');return {keys:Object.keys(window.bento).filter(k=>k!=='loader').sort().join(),locked:window.bento.locked,builder:document.querySelectorAll('[data-builder], [data-fill], [data-results], [role="tab"]').length,text:document.body.innerText,title:document.title,label:document.querySelector(`label[for="${input.id}"]`)?.textContent??'',focused:document.activeElement===input,unlock:[...document.querySelectorAll('[data-gate] button')].map(b=>b.textContent).join(),live:document.querySelector('[data-gate] [aria-live]')?.textContent??null}})()"#,
    )?;
    check(
        &mut results,
        gate["locked"].as_bool() == Some(true)
            && gate["keys"].as_str() == Some("format,locked,version")
            && gate["builder"].as_i64() == Some(0),
        format!(
            "reopening shows the gate: window.bento is {{ {} }}, and there is no builder, form or tab in the page",
            gate["keys"].as_str().unwrap_or("")
        ),
    );
    check(
        &mut results,
        !gate["text"].as_str().unwrap_or("").contains("Quince")
            && !gate["title"].as_str().unwrap_or("").contains("Quince")
            && gate["title"].as_str() == Some("bentoo/form"),
        format!(
            "nothing of the form is on screen or in the tab before unlocking (\"{}\")",
            gate["title"].as_str().unwrap_or("")
        ),
    );
    check(
        &mut results,
        gate["label"].as_str() == Some("Password")
            && gate["focused"].as_bool() == Some(true)
            && gate["unlock"].as_str() == Some("Unlock")
            && gate["live"].as_str() == Some(""),
        format!(
            "the gate is one labelled password field with focus, an Unlock button and an empty live message ({})",
            json!([gate["label"], gate["focused"], gate["unlock"]])
        ),
    );
    check(
        &mut results,
        recovery_of(&mut g, &doc_id)?.is_none(),
        "and the browser holds no plaintext snapshot for this form",
    );

    fill_sel(&mut g, "[data-gate] input", &format!("{PASS}!"))?;
    press_enter(&mut g)?;
    let _ = wait_for(
        &mut g,
        "!!document.querySelector('[data-gate] [aria-live]')?.textContent",
        15,
    )?;
    check(
        &mut results,
        g.evaluate(
            "window.bento.locked === true && !window.bento.doc && !!document.querySelector('[data-gate]') && !document.querySelector('[data-builder]') && /did not open/.test(document.querySelector('[data-gate] [aria-live]')?.textContent||'')",
        )? == true,
        "a wrong password stays locked, with a message",
    );
    fill_sel(&mut g, "[data-gate] input", PASS)?;
    click_sel(&mut g, "[data-gate] button[type=submit]")?;
    let _ = wait_for(&mut g, "window.bento.doc", 15)?;
    let opened = g.evaluate(
        "({docId:window.bento.doc?.docId,n:Object.keys(window.bento.doc?.responses??{}).length,csv:window.bento.toCSV?.()??'',builder:document.querySelectorAll('[data-builder]').length,gate:document.querySelectorAll('[data-gate]').length,locked:window.bento.locked,sealed:window.bento.sealed,title:document.title,bar:document.querySelector('.fm-title')?.textContent??'',notices:document.querySelectorAll('.fm-notice').length})",
    )?;
    check(
        &mut results,
        opened["docId"].as_str() == Some(doc_id.as_str())
            && opened["builder"].as_i64() == Some(1)
            && opened["gate"].as_i64() == Some(0)
            && opened["locked"].is_null(),
        "the right password boots the same form into the builder",
    );
    let csv = opened["csv"].as_str().unwrap_or("");
    check(
        &mut results,
        opened["n"].as_i64() == Some(2)
            && csv.contains(NAME)
            && csv.contains(NAME2)
            && opened["bar"].as_str() == Some(format!("{TITLE} Two").as_str()),
        format!(
            "with both responses and the title still there ({} responses, \"{}\")",
            opened["n"],
            opened["bar"].as_str().unwrap_or("")
        ),
    );
    check(
        &mut results,
        opened["sealed"].as_bool() == Some(true)
            && !opened["title"].as_str().unwrap_or("").contains("Quince")
            && opened["notices"].as_i64() == Some(0),
        "it still counts itself protected: neutral tab, and no recovery offer",
    );
    g.evaluate(&format!(
        "window.bento.loadDoc({{...window.bento.doc, title:{}}})",
        json!(format!("{TITLE} Three"))
    ))?;
    let again_dir = next_dir(&mut download_index);
    let (_, again_html) = save_of(&mut g, &again_dir)?;
    check(
        &mut results,
        parsed(&again_html)
            .as_ref()
            .is_some_and(|doc| doc["format"] == "bento/enc")
            && string_array(&clear, &again_html).is_empty()
            && block_of(&again_html) != block_of(&sealed_html),
        "saving after unlocking is still an envelope, sealed afresh (the held password)",
    );

    // ---- 7. remove the password
    menu_item(&mut g, "Remove password…")?;
    let card = g.evaluate("document.querySelector('.bkd-card')?.textContent??''")?;
    check(
        &mut results,
        Regex::new("without a password")
            .map_err(invalid)?
            .is_match(card.as_str().unwrap_or("")),
        "removing asks first, and says what the next save does",
    );
    click_sel(&mut g, ".bkd-actions .fm-primary")?;
    let _ = wait_for(&mut g, "window.bento.sealed === false", 5)?;
    let labels = menu_labels(&mut g)?;
    check(
        &mut results,
        labels.iter().any(|l| l == "Set password…")
            && g.evaluate("document.title.includes('Quince')")? == true,
        "the menu offers Set password… again and the tab has its title back",
    );
    let open_dir = next_dir(&mut download_index);
    let (_, open_html) = save_of(&mut g, &open_dir)?;
    let open_doc = parsed(&open_html);
    check(
        &mut results,
        open_doc.as_ref().is_some_and(|doc| {
            doc["format"] == "bento/form"
                && doc["title"] == format!("{TITLE} Three")
                && doc["responses"]
                    .as_object()
                    .is_some_and(|responses| responses.len() == 2)
        }) && open_html.contains(NAME)
            && open_doc
                .as_ref()
                .is_some_and(|doc| doc["collect"]["priv"].as_str() == Some(priv_key.as_str())),
        "the next save is a plain bento/form document again, answers and key included",
    );

    // ---- 8. and through all of it
    collect(&mut g, "gate", &mut watch);
    check(
        &mut results,
        watch.errors.is_empty(),
        format!(
            "no page or console error in any window ({})",
            json!(watch.errors)
        ),
    );
    check(
        &mut results,
        watch.outside.is_empty() && watch.sockets.is_empty(),
        format!(
            "no request left the file: {} file/blob/data, {} other, {} socket(s) {}",
            watch.requests.len(),
            watch.outside.len(),
            watch.sockets.len(),
            json!([watch.outside, watch.sockets])
        ),
    );
    close_page(&mut g);
    drop(browser);

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    println!();
    println!("{passed}/{} checks passed", results.len());
    if machine {
        println!(
            "{}",
            json!({"command":"test-form-password-browser","passed":passed,"checks":results.len(),"failures":results.len()-passed})
        );
    }
    if passed != results.len() {
        return Err(invalid("form password checks failed"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_form_password_pins_the_complete_original() {
        let source = fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../scripts/test-form-password-browser.mjs"
        ))
        .unwrap();
        let normalized = source.replace("\r\n", "\n");
        assert_eq!(format!("{:x}", Sha256::digest(normalized.as_bytes())), PIN);
        assert!(handles("test-form-password-browser"));
        assert!(!handles("test-form-password-browser-extra"));
    }
}
