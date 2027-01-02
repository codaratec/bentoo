// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native counterpart of the packaged type password browser rig. The original
//! wrapper is pinned; the FSA stub captures the bytes the real Save writes,
//! encrypted fixtures are those bytes reopened in a fresh profile, and every
//! password gate, purge, queued-save and read-only copy row is driven through
//! the packaged shell over CDP.
use crate::browser::{Browser, Page};
use crate::sealed_boot::{self, Scratch};
use regex::Regex;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::Path,
    time::{Duration, Instant},
};

const SOURCE: &str = "scripts/test-type-password-browser.mjs";
const PIN: &str = "41b8a9fd617198dd20570d4f9564b0eab47e586275f8cbe33cda7d964b89d8aa";
const SHELL: &str = "type/dist-single/Bento_Type.bento.html";
const MARKER: &str = "private-type-body-7924";
const TITLE: &str = "private-type-title-4482";
const OTHER: &str = "other-document-8301";
const PASSWORD: &str = "first-🔒-秘密";
const REPLACEMENT: &str = "second-🔑-Été";

/// The file-system-access stub the original registers per context. `__FSA__`
/// is replaced with true/false at open time; with it false the Save falls
/// through to the download path.
const FSA_STUB: &str = r#"(()=>{
  window.testWrites=[];window.testPickers=[];window.testCancel=false;
  window.testBlockFile=false;window.testFileReleases=[];window.testActiveFiles=0;window.testMaxActiveFiles=0;
  if (!__FSA__) { window.showSaveFilePicker = undefined; return }
  let held=''; let pick=0;
  window.showSaveFilePicker = async (opts) => {
    window.testPickers.push(opts);
    if (window.testCancel) throw new DOMException('cancelled','AbortError');
    const id=++pick;
    return { name:`test-${id}.bento.html`, async createWritable(){ return {
      async write(blob){
        window.testActiveFiles++; window.testMaxActiveFiles=Math.max(window.testMaxActiveFiles,window.testActiveFiles);
        held=await blob.text(); window.testWrites.push({id, html:held});
        if(window.testBlockFile) await new Promise((r)=>window.testFileReleases.push(r));
      },
      async close(){ window.testActiveFiles--; },
    }}, async getFile(){ return { text:async()=>held, lastModified:1, size:held.length } } };
  };
})()"#;

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}

fn approve(root: &Path) -> io::Result<()> {
    let source = fs::read_to_string(root.join(SOURCE))?;
    let pin = format!(
        "{:x}",
        Sha256::digest(source.replace("\r\n", "\n").as_bytes())
    );
    if pin != PIN {
        return Err(invalid(
            "type password original source changed; review its complete body before updating the pin",
        ));
    }
    Ok(())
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

/// One opened page plus the browser profile that isolates its storage, and the
/// uncaught exceptions it threw.
struct State {
    _browser: Browser,
    page: Page,
    errors: Vec<String>,
}

impl State {
    fn drain(&mut self) {
        for event in self.page.take_events() {
            if event["method"] == "Runtime.exceptionThrown" {
                let details = &event["params"]["exceptionDetails"];
                self.errors.push(
                    details["exception"]["description"]
                        .as_str()
                        .or_else(|| details["text"].as_str())
                        .unwrap_or("exception")
                        .to_string(),
                );
            }
        }
    }
}

fn open(_shell_path: &Path, url: &str, fsa: bool) -> io::Result<State> {
    let browser = Browser::launch()?;
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Page.bringToFront", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.set_mock_routes(vec![])?;
    page.command(
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source": FSA_STUB.replace("__FSA__", if fsa { "true" } else { "false" })}),
    )?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1280,"height":900,"deviceScaleFactor":1,"mobile":false}),
    )?;
    page.set_auto_dismiss_dialogs(true);
    page.command("Page.navigate", json!({"url": url}))?;
    if !sealed_boot::wait_until(
        &mut page,
        "!!window.bento?.doc || window.bento?.locked === true || window.bento?.refused === true",
        15_000,
    )? {
        return Err(invalid("type password boot did not reach a document or gate"));
    }
    Ok(State {
        _browser: browser,
        page,
        errors: vec![],
    })
}

fn wait_for(page: &mut Page, expression: &str, millis: u64, what: &str) -> io::Result<()> {
    if sealed_boot::wait_until(page, expression, millis)? {
        Ok(())
    } else {
        Err(invalid(format!("timed out waiting for {what}")))
    }
}

fn text_at(page: &mut Page, selector: &str) -> io::Result<String> {
    Ok(page
        .evaluate(&format!(
            "(()=>{{const el=document.querySelector({sel});return el?(el.textContent||'').trim():''}})()",
            sel = json!(selector)
        ))?
        .as_str()
        .unwrap_or("")
        .to_string())
}

fn click_button(page: &mut Page, name: &str) -> io::Result<()> {
    let expression = format!(
        "[...document.querySelectorAll('button')].find((b)=>(b.textContent||'').trim()==={name})",
        name = json!(name)
    );
    match sealed_boot::point_expr(page, &expression)? {
        Some((x, y)) => {
            sealed_boot::mouse_click(page, x, y)?;
            sealed_boot::sleep_ms(30);
            Ok(())
        }
        None => Err(invalid(format!("missing button {name}"))),
    }
}

fn button_disabled(page: &mut Page, name: &str) -> io::Result<Option<bool>> {
    Ok(page
        .evaluate(&format!(
            "(()=>{{const b=[...document.querySelectorAll('button')].find((b)=>(b.textContent||'').trim()==={name});return b?b.disabled:null}})()",
            name = json!(name)
        ))?
        .as_bool())
}

fn alert_count(page: &mut Page, text: &str) -> io::Result<usize> {
    Ok(page
        .evaluate(&format!(
            "[...document.querySelectorAll('[role=alert]')].filter((a)=>(a.textContent||'').includes({text})).length",
            text = json!(text)
        ))?
        .as_u64()
        .unwrap_or(0) as usize)
}

fn wait_alert(page: &mut Page, text: &str) -> io::Result<()> {
    wait_for(
        page,
        &format!(
            "[...document.querySelectorAll('[role=alert]')].some((a)=>(a.textContent||'').includes({text}))",
            text = json!(text)
        ),
        5_000,
        &format!("the alert {text}"),
    )
}

fn fill_label(page: &mut Page, label: &str, value: &str) -> io::Result<()> {
    let until = Instant::now() + Duration::from_secs(5);
    loop {
        let filled = page.evaluate(&format!(
            r#"(()=>{{const name={label};const l=[...document.querySelectorAll('label')].find(l=>(l.textContent||'').trim()===name);let el=l?(l.control||l.querySelector('input,textarea')):null;if(!el)el=[...document.querySelectorAll('[aria-label]')].find(e=>e.getAttribute('aria-label')===name)||null;if(!el)return false;el.focus();const p=el.tagName==='TEXTAREA'?HTMLTextAreaElement.prototype:HTMLInputElement.prototype;Object.getOwnPropertyDescriptor(p,'value').set.call(el,{val});el.dispatchEvent(new Event('input',{{bubbles:true}}));return true}})()"#,
            label = json!(label),
            val = json!(value)
        ))?;
        if filled == true {
            return Ok(());
        }
        if Instant::now() >= until {
            return Err(invalid(format!("missing field {label}")));
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn about(page: &mut Page) -> io::Result<()> {
    sealed_boot::click_sel(page, "#mark")?;
    wait_for(
        page,
        "[...document.querySelectorAll('[role=dialog]')].some((d)=>((d.getAttribute('aria-label')||'')+(d.textContent||'')).includes('About this document'))",
        5_000,
        "the About dialog",
    )
}

fn password_ui(page: &mut Page, change: bool) -> io::Result<()> {
    about(page)?;
    click_button(
        page,
        if change {
            "Change or remove password…"
        } else {
            "Protect with a password…"
        },
    )?;
    wait_for(page, "!!document.querySelector('.bkd-card')", 5_000, "the password card")
}

fn set_password(page: &mut Page, pass: &str, changing: bool) -> io::Result<()> {
    password_ui(page, changing)?;
    fill_label(page, "New password", pass)?;
    fill_label(page, "Repeat the password", pass)?;
    click_button(
        page,
        if changing { "Change password" } else { "Set password" },
    )?;
    wait_for(
        page,
        "!document.querySelector('.bkd-card')",
        5_000,
        "the password card to close",
    )
}

fn unlock(page: &mut Page, pass: &str) -> io::Result<()> {
    fill_label(page, "Password", pass)?;
    click_button(page, "Unlock")
}

/// `window.bento.save([copy])` through the stub, waiting for the captured
/// write it produces.
fn save(page: &mut Page, copy: bool) -> io::Result<Value> {
    let count = page
        .evaluate("window.testWrites.length")?
        .as_i64()
        .unwrap_or(0);
    if copy {
        page.evaluate("(()=>{window.bento.save(true);return true})()")?;
    } else {
        page.evaluate("(()=>{window.bento.save();return true})()")?;
    }
    wait_for(
        page,
        &format!("window.testWrites.length > {count}"),
        10_000,
        "the next captured write",
    )?;
    page.evaluate("window.testWrites[window.testWrites.length-1]")
}

/// The `#bento-doc` block parsed as JSON, as `bodyOf` does.
fn body_of(html: &str) -> io::Result<Value> {
    let re = Regex::new(r#"(?is)<script\b[^>]*id="bento-doc"[^>]*>([\s\S]*?)</script>"#)
        .map_err(|e| invalid(e.to_string()))?;
    let captured = re
        .captures(html)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().to_string())
        .ok_or_else(|| invalid("no #bento-doc block in the file"))?;
    serde_json::from_str(&captured).map_err(|e| invalid(format!("bad document block: {e}")))
}

fn close_last_overlay(page: &mut Page) -> io::Result<()> {
    let expression = "(()=>{const overlays=[...document.querySelectorAll('.t-overlay')];const o=overlays[overlays.length-1];if(!o)return null;return [...o.querySelectorAll('button')].find((x)=>(x.textContent||'').trim()==='Close')||null})()";
    match sealed_boot::point_expr(page, expression)? {
        Some((x, y)) => {
            sealed_boot::mouse_click(page, x, y)?;
            sealed_boot::sleep_ms(30);
            Ok(())
        }
        None => Err(invalid("missing the overlay Close button")),
    }
}

/// Poll the IndexedDB scan until `marker` shows up or `secs` elapse.
fn wait_scan(page: &mut Page, marker: &str, secs: u64) -> io::Result<Vec<String>> {
    let until = Instant::now() + Duration::from_secs(secs);
    loop {
        let hits = sealed_boot::scan_indexed_db(page, marker)?;
        if !hits.is_empty() {
            return Ok(hits);
        }
        if Instant::now() >= until {
            return Ok(hits);
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

fn fixture_url(dir: &Path, name: &str, html: &str) -> io::Result<String> {
    let path = dir.join(format!("{name}.bento.html"));
    fs::write(&path, html)?;
    sealed_boot::file_url(&path)
}

fn retitle(page: &mut Page, value: &str) -> io::Result<()> {
    sealed_boot::fill_sel(page, "#doctitle", value)?;
    sealed_boot::press(page, "Tab")
}

fn wait_download(dir: &Path, secs: u64) -> io::Result<(String, String)> {
    let until = Instant::now() + Duration::from_secs(secs);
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
            return Err(invalid("no stable .bento.html download appeared"));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

pub fn handles(command: &str) -> bool {
    command == "test-type-password-browser"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(invalid(format!("unexpected argument: {other}"))),
        }
    }
    approve(root)?;
    let scratch = Scratch::new("type-password")?;
    let dir = scratch.join("docs");
    fs::create_dir_all(&dir)?;
    let shell_path = root.join(SHELL);
    let shell_url = sealed_boot::file_url(&shell_path)?;
    let mut results: Vec<(bool, String)> = vec![];

    let mut main = open(&shell_path, &shell_url, true)?;
    let p = &mut main.page;
    let runtime = p.evaluate(
        "window.bentoo.runtime.app === 'type' && window.bentoo.runtime.backend === 'rust-wasm'",
    )?;
    check(
        &mut results,
        runtime == true,
        "plain file still uses its own type WASM",
    );
    let doc_id = p
        .evaluate("window.bento.doc.docId")?
        .as_str()
        .unwrap_or("")
        .to_string();
    retitle(p, TITLE)?;
    sealed_boot::click_expr(
        p,
        "[...document.querySelectorAll('#paper [data-kind=para]')][0]",
    )?;
    sealed_boot::press(p, "End")?;
    sealed_boot::type_text(p, &format!(" {MARKER}"))?;
    sealed_boot::sleep_ms(3500);
    // The autosave debounce is 2.5s; give the write a little slack before
    // judging the control row (the original's fixed wait rides on the same
    // debounce, and a first IndexedDB open on a fresh profile can land late).
    let control_hits = wait_scan(p, MARKER, 15)?;
    check(
        &mut results,
        !control_hits.is_empty(),
        "unprotected control really writes recovery/version text",
    );
    // Seed the other document's recovery record. A plain open can be blocked
    // for a moment while the app's own connection settles, so retry.
    p.evaluate(&format!(
        "(async()=>{{for(let i=0;i<6;i++){{try{{const db=await new Promise((res,rej)=>{{const r=indexedDB.open('bento-type-autosave');r.onblocked=()=>rej(new Error('blocked'));r.onsuccess=()=>res(r.result);r.onerror=()=>rej(new Error('open failed'))}});if(!db.objectStoreNames.contains('recovery')){{db.close();await new Promise((r)=>setTimeout(r,400));continue}};await new Promise((res,rej)=>{{const tx=db.transaction('recovery','readwrite');tx.objectStore('recovery').put({{docId:'other-doc',at:Date.now(),title:{other},json:{other}}});tx.oncomplete=res;tx.onerror=()=>rej(tx.error||new Error('put failed'));tx.onabort=()=>rej(tx.error||new Error('put aborted'))}});db.close();return true}}catch(e){{await new Promise((r)=>setTimeout(r,400))}}}}throw new Error('could not seed the other document')}})()",
        other = json!(OTHER)
    ))?;
    let depth = p
        .evaluate("window.bento.store.undoDepth")?
        .as_i64()
        .unwrap_or(0);
    password_ui(p, false)?;
    click_button(p, "Set password")?;
    check(
        &mut results,
        alert_count(p, "Enter a password.")? > 0,
        "empty password is rejected",
    );
    fill_label(p, "New password", PASSWORD)?;
    fill_label(p, "Repeat the password", "mismatch")?;
    click_button(p, "Set password")?;
    check(
        &mut results,
        alert_count(p, "The two passwords do not match.")? > 0,
        "different repeated password is rejected",
    );
    fill_label(p, "Repeat the password", PASSWORD)?;
    click_button(p, "Set password")?;
    wait_for(p, "!document.querySelector('.bkd-card')", 5_000, "the password card to close")?;
    sealed_boot::sleep_ms(300);
    let title_now = p.evaluate("document.title")?.as_str().unwrap_or("").to_string();
    check(
        &mut results,
        title_now == "bentoo/type",
        "setting a password immediately makes the tab title neutral",
    );
    let depth_now = p
        .evaluate("window.bento.store.undoDepth")?
        .as_i64()
        .unwrap_or(0);
    check(
        &mut results,
        depth_now == depth,
        "password change does not alter document undo history",
    );
    let marker_hits = sealed_boot::scan_indexed_db(p, MARKER)?;
    check(
        &mut results,
        marker_hits.is_empty(),
        "setting password purges prior recovery and versions",
    );
    let other_hits = sealed_boot::scan_indexed_db(p, OTHER)?;
    check(
        &mut results,
        !other_hits.is_empty(),
        "purge leaves another document intact",
    );
    let serialize_refused =
        p.evaluate("(()=>{try{window.bento.serialize();return false}catch{return true}})()")?;
    check(
        &mut results,
        serialize_refused == true,
        "plaintext scripting serialization refuses a protected document",
    );
    about(p)?;
    let copy_disabled = button_disabled(p, "Copy document JSON")?;
    check(
        &mut results,
        copy_disabled == Some(true),
        "plaintext JSON clipboard export is off while protected",
    );
    let history_disabled = button_disabled(p, "Version history…")?;
    check(
        &mut results,
        history_disabled == Some(true),
        "protected document offers no plaintext version-history command",
    );
    close_last_overlay(p)?;
    p.evaluate("(()=>{window.testCancel=true;return true})()")?;
    p.evaluate("(()=>{window.bento.save();return true})()")?;
    sealed_boot::sleep_ms(600);
    let label = text_at(p, "#save .t-lbl")?;
    check(
        &mut results,
        label == "Save",
        "cancelled save keeps password change unsaved",
    );
    p.evaluate("(()=>{window.testCancel=false;return true})()")?;
    let first = save(p, false)?;
    let first_id = first["id"].as_i64().unwrap_or(0);
    let first_html = first["html"].as_str().unwrap_or("").to_string();
    let env = body_of(&first_html)?;
    let iterations = env["it"].as_i64().unwrap_or(0);
    check(
        &mut results,
        env["format"].as_str() == Some("bento/enc") && iterations >= 600_000,
        "real Save writes the standard encrypted envelope",
    );
    let leaks = [MARKER, TITLE, "data-bento-preview", PASSWORD]
        .iter()
        .filter(|needle| first_html.contains(**needle))
        .count();
    check(
        &mut results,
        leaks == 0,
        "encrypted saved file contains no title/body/password/preview plaintext",
    );
    let suggested = p
        .evaluate("window.testPickers[window.testPickers.length-1]?.suggestedName ?? ''")?
        .as_str()
        .unwrap_or("")
        .to_string();
    check(
        &mut results,
        suggested == "Bento_Type.bento.html",
        "in-place save keeps the existing neutral filename",
    );
    let sealed_url = fixture_url(&dir, "encrypted", &first_html)?;

    let mut locked = open(&shell_path, &sealed_url, true)?;
    let lp = &mut locked.page;
    let gate_state = lp.evaluate("window.bento.locked === true && !window.bento.doc")?;
    let locked_title = lp
        .evaluate("document.title")?
        .as_str()
        .unwrap_or("")
        .to_string();
    check(
        &mut results,
        gate_state == true && locked_title == "bentoo/type",
        "reopened file publishes one locked gate with neutral title and no document",
    );
    let gates = lp
        .evaluate("document.querySelectorAll('.t-password-gate').length")?
        .as_i64()
        .unwrap_or(0);
    let papers = lp
        .evaluate("document.querySelectorAll('#paper').length")?
        .as_i64()
        .unwrap_or(0);
    check(
        &mut results,
        gates == 1 && papers == 0,
        "compressed loader mounts one gate and no editor behind it",
    );
    unlock(lp, "wrong password")?;
    wait_alert(lp, "That password did not open this document.")?;
    let no_doc = lp.evaluate("!window.bento.doc")?;
    check(
        &mut results,
        no_doc == true,
        "wrong password reveals no document",
    );
    unlock(lp, PASSWORD)?;
    wait_for(lp, "!!window.bento?.doc", 15_000, "the unlocked document")?;
    let restored = lp.evaluate(&format!(
        "window.bento.doc.docId === {doc_id} && JSON.stringify(window.bento.doc).includes({marker})",
        doc_id = json!(doc_id),
        marker = json!(MARKER)
    ))?;
    check(
        &mut results,
        restored == true,
        "correct Unicode password restores content and original docId",
    );
    let unlocked_title = lp
        .evaluate("document.title")?
        .as_str()
        .unwrap_or("")
        .to_string();
    check(
        &mut results,
        unlocked_title == "bentoo/type",
        "unlocked protected tab remains neutral",
    );
    let second = save(lp, false)?;
    let second_env = body_of(second["html"].as_str().unwrap_or(""))?;
    check(
        &mut results,
        second_env["format"].as_str() == Some("bento/enc"),
        "unlocked file keeps encrypting later saves",
    );
    retitle(lp, &format!("{TITLE} edited"))?;
    sealed_boot::sleep_ms(3300);
    let title_hits = sealed_boot::scan_indexed_db(lp, TITLE)?;
    check(
        &mut results,
        title_hits.is_empty(),
        "edits after unlock do not write plaintext recovery/version records",
    );

    set_password(p, REPLACEMENT, true)?;
    let changed = save(p, true)?;
    let changed_id = changed["id"].as_i64().unwrap_or(0);
    let changed_html = changed["html"].as_str().unwrap_or("").to_string();
    let label = text_at(p, "#save .t-lbl")?;
    check(
        &mut results,
        changed_id != first_id && label == "Save",
        "Save a copy uses a new handle and leaves the original dirty",
    );
    let identity = p.evaluate(&format!(
        "window.bento.doc.docId === {doc_id}",
        doc_id = json!(doc_id)
    ))?;
    check(
        &mut results,
        identity == true,
        "Save a copy preserves open document identity",
    );
    let held = save(p, false)?;
    check(
        &mut results,
        held["id"].as_i64().unwrap_or(0) == first_id,
        "save after a copy still targets the original handle",
    );

    let changed_url = fixture_url(&dir, "changed", &changed_html)?;
    let mut changed_open = open(&shell_path, &changed_url, true)?;
    let cp = &mut changed_open.page;
    unlock(cp, PASSWORD)?;
    wait_alert(cp, "That password did not open this document.")?;
    let no_doc = cp.evaluate("!window.bento.doc")?;
    check(
        &mut results,
        no_doc == true,
        "old password does not open the newly saved copy",
    );
    unlock(cp, REPLACEMENT)?;
    wait_for(cp, "!!window.bento?.doc", 15_000, "the re-keyed document")?;
    let identity = cp.evaluate(&format!(
        "window.bento.doc.docId === {doc_id}",
        doc_id = json!(doc_id)
    ))?;
    check(
        &mut results,
        identity == true,
        "new password opens the saved copy without changing docId",
    );

    password_ui(p, true)?;
    click_button(p, "Remove password…")?;
    click_button(p, "Cancel")?;
    let serialize_refused =
        p.evaluate("(()=>{try{window.bento.serialize();return false}catch{return true}})()")?;
    check(
        &mut results,
        serialize_refused == true,
        "cancelling removal keeps encryption active",
    );
    password_ui(p, true)?;
    click_button(p, "Remove password…")?;
    click_button(p, "Remove password")?;
    wait_for(p, "!document.querySelector('.bkd-card')", 5_000, "the removal card to close")?;
    let title_now = p.evaluate("document.title")?.as_str().unwrap_or("").to_string();
    check(
        &mut results,
        title_now.contains(TITLE),
        "removing password restores the document tab title",
    );
    let plain = save(p, false)?;
    let plain_html = plain["html"].as_str().unwrap_or("").to_string();
    let plain_env = body_of(&plain_html)?;
    check(
        &mut results,
        plain_env["format"].as_str() == Some("bento/type")
            && plain_env["docId"].as_str() == Some(doc_id.as_str()),
        "removal writes a plain document with unchanged identity",
    );
    let plain_url = fixture_url(&dir, "removed", &plain_html)?;
    let mut plain_open = open(&shell_path, &plain_url, true)?;
    let pp = &mut plain_open.page;
    let reopened = pp.evaluate("!!window.bento.doc && !window.bento.locked")?;
    check(
        &mut results,
        reopened == true,
        "plain file reopens directly after password removal",
    );

    let mut download = open(&shell_path, &sealed_url, false)?;
    let dp = &mut download.page;
    unlock(dp, PASSWORD)?;
    wait_for(dp, "!!window.bento?.doc", 15_000, "the downloaded document")?;
    let dl_dir = scratch.join("dl");
    fs::create_dir_all(&dl_dir)?;
    dp.command(
        "Browser.setDownloadBehavior",
        json!({"behavior":"allow","downloadPath":dl_dir}),
    )?;
    sealed_boot::click_sel(dp, "#save")?;
    let (file_name, downloaded) = wait_download(&dl_dir, 15)?;
    check(
        &mut results,
        file_name == "bentoo_type.bento.html",
        "download fallback uses neutral filename",
    );
    let downloaded_env = body_of(&downloaded)?;
    check(
        &mut results,
        downloaded_env["format"].as_str() == Some("bento/enc") && !downloaded.contains(MARKER),
        "download fallback stays encrypted",
    );

    // The read-only and receive-only copies: a doc carrying the presentation
    // flag (and, for receive-only, a reader capability), encrypted with the
    // password the way the app's own Save encrypts. The rig flips
    // store.doc.readonly around the dialog the way the original flips it
    // after unlock.
    let original: Value = lp.evaluate("JSON.parse(JSON.stringify(window.bento.doc))")?;
    for mode in ["readonly", "receive-only"] {
        // The sealed copy carries the presentation flag (and, for receive-only,
        // the reader capability) INSIDE the envelope. The UI cannot set a
        // password on a capability-locked page, so the plain fixture boots
        // without the collab field, the password is set through the real
        // dialog, and the flag and capability are restored before the save
        // serializes them into the envelope.
        let mut doc = original.clone();
        doc["readonly"] = json!(true);
        let plain_fixture = sealed_boot::shell_with_doc(
            &shell_path,
            &doc.to_string(),
            &dir,
            &format!("{mode}-plain"),
        )?;
        let mut builder = open(&shell_path, &plain_fixture, true)?;
        let bp = &mut builder.page;
        bp.evaluate("(()=>{window.bento.store.doc.readonly = false;return true})()")?;
        set_password(bp, PASSWORD, false)?;
        let restore = if mode == "receive-only" {
            "window.bento.store.doc.readonly = true;window.bento.store.doc.collab = {v:2,on:false,room:'offline-reader',key:'offline-key',role:'reader'}"
        } else {
            "window.bento.store.doc.readonly = true"
        };
        bp.evaluate(&format!("(()=>{{{restore};return true}})()"))?;
        let sealed = save(bp, false)?;
        let mode_url = fixture_url(&dir, mode, sealed["html"].as_str().unwrap_or(""))?;
        drop(builder);
        let mut source = open(&shell_path, &mode_url, true)?;
        let sp = &mut source.page;
        unlock(sp, PASSWORD)?;
        wait_for(sp, "!!window.bento?.doc", 15_000, "the mode document")?;
        about(sp)?;
        let change_disabled = button_disabled(sp, "Change or remove password…")?;
        check(
            &mut results,
            change_disabled == Some(true),
            format!("{mode} copy cannot change password protection"),
        );
        let retained = sp.evaluate(&format!(
            "window.bento.doc.docId === {doc_id} && window.bento.doc.readonly === true && ({receive_only} ? window.bento.store.locked === true : true)",
            doc_id = json!(doc_id),
            receive_only = if mode == "receive-only" { "true" } else { "false" }
        ))?;
        check(
            &mut results,
            retained == true,
            format!("{mode} mode and identity are retained"),
        );
        close_last_overlay(sp)?;
        sp.evaluate("(()=>{window.bento.store.doc.readonly = false;return true})()")?;
        if mode == "receive-only" {
            about(sp)?;
            let capability_blocks = button_disabled(sp, "Change or remove password…")?;
            check(
                &mut results,
                capability_blocks == Some(true),
                "receive-only capability alone blocks password changes",
            );
        }
        drop(source);
    }

    // Hold an autosave before it reaches IndexedDB. It began while
    // unprotected, then lands after protection is set: deletion must wait for
    // that write.
    let mut race = open(&shell_path, &shell_url, true)?;
    let rp = &mut race.page;
    rp.evaluate(
        r#"(()=>{
        window.testRecoveryReleases = []
        const originalPut = IDBObjectStore.prototype.put
        IDBObjectStore.prototype.put = function(value, ...args) {
          if (this.name !== 'recovery' || !String(value.title).includes('delayed-private-0921')) return originalPut.call(this, value, ...args)
          const db = this.transaction.db, name = this.name
          const fake = { result: undefined, onsuccess: null, onerror: null }
          window.testRecoveryReleases.push(() => {
            const tx = db.transaction(name, 'readwrite')
            const req = originalPut.call(tx.objectStore(name), value, ...args)
            req.onsuccess = () => { fake.result = req.result; fake.onsuccess?.() }
            req.onerror = () => fake.onerror?.()
          })
          return fake
        }
        return true
    })()"#,
    )?;
    retitle(rp, "delayed-private-0921")?;
    wait_for(
        rp,
        "window.testRecoveryReleases.length === 1",
        15_000,
        "the held recovery write",
    )?;
    set_password(rp, PASSWORD, false)?;
    let race_title = rp
        .evaluate("document.title")?
        .as_str()
        .unwrap_or("")
        .to_string();
    check(
        &mut results,
        race_title == "bentoo/type",
        "password becomes active while an older recovery write is pending",
    );
    rp.evaluate("(()=>{window.testRecoveryReleases.shift()();return true})()")?;
    sealed_boot::sleep_ms(400);
    let late_hits = sealed_boot::scan_indexed_db(rp, "delayed-private-0921")?;
    check(
        &mut results,
        late_hits.is_empty(),
        "late pre-protection autosave cannot restore plaintext after the purge",
    );

    let mut in_flight = open(&shell_path, &shell_url, true)?;
    let fp = &mut in_flight.page;
    retitle(fp, "in-flight-protection-5723")?;
    fp.evaluate(
        "(()=>{window.testBlockFile=true;window.testFirstSave=window.bento.save();return true})()",
    )?;
    wait_for(
        fp,
        "window.testFileReleases.length === 1",
        10_000,
        "the held file write",
    )?;
    set_password(fp, PASSWORD, false)?;
    fp.evaluate("(()=>{window.testSecondSave=window.bento.save();return true})()")?;
    let writes = fp
        .evaluate("window.testWrites.length")?
        .as_i64()
        .unwrap_or(0);
    check(
        &mut results,
        writes == 1,
        "new protected save waits behind an earlier plaintext save",
    );
    fp.evaluate(
        "(async()=>{window.testFileReleases.shift()();await window.testFirstSave;return true})()",
    )?;
    wait_for(
        fp,
        "window.testFileReleases.length === 1 && window.testWrites.length === 2",
        10_000,
        "the queued second write",
    )?;
    let label = text_at(fp, "#save .t-lbl")?;
    check(
        &mut results,
        label == "Save",
        "an older save cannot acknowledge a password change made during its write",
    );
    let max_active = fp
        .evaluate("window.testMaxActiveFiles")?
        .as_i64()
        .unwrap_or(0);
    check(
        &mut results,
        max_active == 1,
        "writes to the file do not overlap",
    );
    let revisions = fp.evaluate("window.testWrites.map((w)=>w.html)")?;
    let revisions: Vec<String> = revisions
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    let first_format = revisions
        .first()
        .map(|html| body_of(html))
        .transpose()?
        .map(|value| value["format"].as_str().unwrap_or("").to_string())
        .unwrap_or_default();
    let second_format = revisions
        .get(1)
        .map(|html| body_of(html))
        .transpose()?
        .map(|value| value["format"].as_str().unwrap_or("").to_string())
        .unwrap_or_default();
    check(
        &mut results,
        first_format == "bento/type" && second_format == "bento/enc",
        "queued saves finish with the current protected format",
    );
    fp.evaluate(
        "(async()=>{window.testBlockFile=false;window.testFileReleases.shift()();await window.testSecondSave;return true})()",
    )?;
    wait_for(
        fp,
        "document.querySelector('#save .t-lbl')?.textContent === 'Saved'",
        5_000,
        "the saved acknowledgement",
    )?;

    for (what, state) in [
        ("main", &mut main),
        ("locked", &mut locked),
        ("changedOpen", &mut changed_open),
        ("plainOpen", &mut plain_open),
        ("download", &mut download),
        ("race", &mut race),
        ("inFlight", &mut in_flight),
    ] {
        state.drain();
        let errors = &state.errors;
        check(
            &mut results,
            errors.is_empty(),
            format!(
                "no page errors in offline edit/unlock/save mode ({what}: {})",
                if errors.is_empty() {
                    String::new()
                } else {
                    errors.join(" | ")
                }
            ),
        );
    }

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    println!();
    println!("{passed}/{} checks passed", results.len());
    if machine {
        println!(
            "{}",
            json!({"command":"test-type-password-browser","passed":passed,"checks":results.len(),"failures":results.len()-passed})
        );
    }
    if passed != results.len() {
        return Err(invalid("type password checks failed"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_type_password_pins_the_complete_original() {
        let source = fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../scripts/test-type-password-browser.mjs"
        ))
        .unwrap();
        let normalized = source.replace("\r\n", "\n");
        assert_eq!(format!("{:x}", Sha256::digest(normalized.as_bytes())), PIN);
        assert!(handles("test-type-password-browser"));
        assert!(!handles("test-type-password-browser-extra"));
    }
}
