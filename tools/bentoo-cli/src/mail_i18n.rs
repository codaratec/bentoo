// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native counterpart of bento/mail's live language-switching browser rig.
//! Locale override, trusted mouse/keyboard input and reload persistence are
//! driven over Chrome DevTools Protocol; no Playwright or Node process runs.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::Path,
    thread,
    time::{Duration, Instant},
};

const SOURCE: &str = "scripts/test-mail-i18n-browser.mjs";
const PIN: &str = "bc9337ddeeaecf346ab943778bbc1e366e7768aad7c9b90916ce1474b0d3b2a6";
const SHELL: &str = "mail/dist-single/bentoo_mail.bento.html";
const BOOT: &str = "!!window.bento?.doc";
const CLOCKS: &str = r#"(()=>{const set=window.setInterval,clear=window.clearInterval;
window.__mailClocks=new Set();
window.setInterval=(...args)=>{const id=set(...args);window.__mailClocks.add(id);return id};
window.clearInterval=id=>{window.__mailClocks.delete(id);return clear(id)}})()"#;

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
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

fn approve(root: &Path) -> io::Result<std::path::PathBuf> {
    let source = fs::read_to_string(root.join(SOURCE))?;
    let pin = format!(
        "{:x}",
        Sha256::digest(source.replace("\r\n", "\n").as_bytes())
    );
    if pin != PIN {
        return Err(invalid(
            "mail i18n original source changed; review its complete body before updating the pin",
        ));
    }
    root.join(SHELL).canonicalize().map_err(|_| {
        invalid("mail packaged shell is missing; build it with bentoo build --app mail")
    })
}

fn url(path: &Path) -> io::Result<String> {
    reqwest::Url::from_file_path(path.canonicalize()?)
        .map(|u| u.to_string())
        .map_err(|_| invalid("cannot form local shell URL"))
}

fn exceptions(page: &mut Page) -> Vec<String> {
    page.take_events()
        .into_iter()
        .filter(|event| event["method"] == "Runtime.exceptionThrown")
        .map(|event| event["params"]["exceptionDetails"].to_string())
        .collect()
}

fn wait_ready(page: &mut Page, expression: &str) -> io::Result<()> {
    let until = Instant::now() + Duration::from_secs(20);
    loop {
        match page.evaluate(expression) {
            Ok(value) if value == true => return Ok(()),
            Ok(_) => {}
            Err(error)
                if error
                    .to_string()
                    .contains("Inspected target navigated or closed") => {}
            Err(error) => return Err(error),
        }
        if Instant::now() >= until {
            return Err(invalid(format!(
                "browser condition timed out: {expression}"
            )));
        }
        thread::sleep(Duration::from_millis(50));
    }
}

fn point(page: &mut Page, selector: &str) -> io::Result<(f64, f64)> {
    let value = page.evaluate(&format!(
        "(()=>{{const e=document.querySelector({});if(!e)return null;const r=e.getBoundingClientRect();return {{x:r.x+r.width/2,y:r.y+r.height/2}}}})()",
        json!(selector)
    ))?;
    let (Some(x), Some(y)) = (value["x"].as_f64(), value["y"].as_f64()) else {
        return Err(invalid(format!("missing element: {selector}")));
    };
    Ok((x, y))
}

fn mouse_click(page: &mut Page, x: f64, y: f64) -> io::Result<()> {
    for kind in ["mouseMoved", "mousePressed", "mouseReleased"] {
        page.command(
            "Input.dispatchMouseEvent",
            json!({"type":kind,"x":x,"y":y,"modifiers":0,
                "button":if kind == "mouseMoved" { "none" } else { "left" },
                "buttons":if kind == "mousePressed" { 1 } else { 0 },
                "clickCount":1,"pointerType":"mouse"}),
        )?;
    }
    Ok(())
}

fn click(page: &mut Page, selector: &str) -> io::Result<()> {
    let (x, y) = point(page, selector)?;
    mouse_click(page, x, y)
}

fn click_title(page: &mut Page, title: &str) -> io::Result<()> {
    let value = page.evaluate(&format!(
        "(()=>{{const e=[...document.querySelectorAll('[title]')].find(x=>x.getAttribute('title')==={});if(!e)return null;const r=e.getBoundingClientRect();return {{x:r.x+r.width/2,y:r.y+r.height/2}}}})()",
        json!(title)
    ))?;
    let (Some(x), Some(y)) = (value["x"].as_f64(), value["y"].as_f64()) else {
        return Err(invalid(format!("missing title control: {title}")));
    };
    mouse_click(page, x, y)
}

fn click_button(page: &mut Page, label: &str) -> io::Result<()> {
    let value = page.evaluate(&format!(
        "(()=>{{const e=[...document.querySelectorAll('button')].find(x=>x.textContent.trim()==={});if(!e)return null;const r=e.getBoundingClientRect();return {{x:r.x+r.width/2,y:r.y+r.height/2}}}})()",
        json!(label)
    ))?;
    let (Some(x), Some(y)) = (value["x"].as_f64(), value["y"].as_f64()) else {
        return Err(invalid(format!("missing button: {label}")));
    };
    mouse_click(page, x, y)
}

fn key(page: &mut Page, name: &str, code: &str, vk: i32, modifiers: i32) -> io::Result<()> {
    for kind in ["rawKeyDown", "keyUp"] {
        page.command(
            "Input.dispatchKeyEvent",
            json!({"type":kind,"key":name,"code":code,"windowsVirtualKeyCode":vk,"nativeVirtualKeyCode":vk,"modifiers":if kind=="rawKeyDown" {modifiers} else {0}}),
        )?;
    }
    Ok(())
}

fn fill(page: &mut Page, selector: &str, text: &str) -> io::Result<()> {
    click(page, selector)?;
    let modifier = if page.evaluate("/Mac|iPhone|iPad/.test(navigator.platform)")? == true {
        4
    } else {
        2
    };
    key(page, "a", "KeyA", 65, modifier)?;
    page.command("Input.insertText", json!({"text":text}))?;
    Ok(())
}

fn select_locale(page: &mut Page, locale: &str) -> io::Result<()> {
    page.evaluate(&format!(
        "(()=>{{const s=document.querySelector('.m-language');s.value={};s.dispatchEvent(new Event('change',{{bubbles:true}}));return s.value}})()",
        json!(locale)
    ))?;
    Ok(())
}

fn visible(page: &mut Page, expression: &str) -> io::Result<bool> {
    Ok(page.evaluate(&format!(
        "(()=>{{const e={};if(!e)return false;const r=e.getBoundingClientRect();return r.width>0&&r.height>0&&getComputedStyle(e).visibility!=='hidden'}})()",
        expression
    ))? == true)
}

pub fn handles(command: &str) -> bool {
    command == "test-mail-i18n-browser"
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
    let browser = Browser::launch()?;
    let mut results = vec![];

    let mut page = browser.page()?;
    page.set_accept_dialogs(true);
    page.command("Page.enable", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command("Emulation.setLocaleOverride", json!({"locale":"zh-CN"}))?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1440,"height":1000,"deviceScaleFactor":1,"mobile":false}),
    )?;
    page.command(
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source":CLOCKS}),
    )?;
    page.set_mock_routes(vec![])?;
    page.command("Page.navigate", json!({"url":url(&shell)?}))?;
    page.wait(BOOT)?;
    page.wait("!!document.querySelector('[title=\"New message (c)\"]')")?;

    eq(
        &mut results,
        page.evaluate("window.bentoo.i18n.locale()")?,
        "en",
        "English default under zh-CN browser",
    );
    eq(
        &mut results,
        page.evaluate("document.querySelector('.m-language').value")?,
        "en",
        "language picker starts at en",
    );
    eq(
        &mut results,
        page.evaluate("document.documentElement.lang")?,
        "en",
        "html lang starts at en",
    );
    check(
        &mut results,
        visible(
            &mut page,
            "document.querySelector('[title=\"New message (c)\"]')",
        )?,
        "new message control is visible",
    );
    let original_title = page.evaluate("window.bento.doc.title")?;

    let before = page.evaluate(r#"(()=>{
      window.bentoo.store.commit(doc=>{doc.title='Save';doc.folders.push({id:'custom',name:'New message',messages:[]})});
      const store=window.bentoo.store,on=store.on.bind(store);
      window.__mailSubscriptions=0;
      store.on=fn=>{const off=on(fn);window.__mailSubscriptions++;return ()=>{window.__mailSubscriptions--;off()}};
      return {doc:window.bentoo.serialize(),rev:store.rev,dirty:store.dirty};
    })()"#)?;

    select_locale(&mut page, "zh-Hans")?;
    eq(
        &mut results,
        page.evaluate("document.documentElement.lang")?,
        "zh-Hans",
        "html lang switches to zh-Hans",
    );
    check(
        &mut results,
        visible(
            &mut page,
            "document.querySelector('[title=\"写邮件 (c)\"]')",
        )?,
        "Chinese new message control is visible",
    );
    check(
        &mut results,
        visible(
            &mut page,
            "[...document.querySelectorAll('button')].find(x=>x.textContent.trim()==='日历')",
        )?,
        "the calendar button is translated",
    );
    eq(
        &mut results,
        page.evaluate("document.querySelector('.m-title').textContent")?,
        "Save",
        "a user title named like chrome is not translated",
    );
    check(&mut results, page.evaluate("[...document.querySelectorAll('.mv-side-item')].some(x=>x.textContent==='New message')")? == true, "a user folder named like chrome is not translated");
    eq(
        &mut results,
        page.evaluate("({doc:window.bentoo.serialize(),rev:window.bentoo.store.rev,dirty:window.bentoo.store.dirty})")?,
        before,
        "switching language leaves document data and revision untouched",
    );

    for i in 0..6 {
        select_locale(&mut page, if i % 2 == 1 { "zh-Hans" } else { "en" })?;
        eq(
            &mut results,
            page.evaluate("window.__mailSubscriptions")?,
            3,
            format!("switch {i}: subscriptions stay balanced"),
        );
        eq(
            &mut results,
            page.evaluate("window.__mailClocks.size")?,
            1,
            format!("switch {i}: one interval clock"),
        );
        eq(
            &mut results,
            page.evaluate("document.querySelectorAll('.m-bar').length")?,
            1,
            format!("switch {i}: one bar"),
        );
        eq(
            &mut results,
            page.evaluate("document.querySelectorAll('.m-toast').length")?,
            1,
            format!("switch {i}: one toast"),
        );
        eq(
            &mut results,
            page.evaluate("document.querySelectorAll('.m-alert').length")?,
            1,
            format!("switch {i}: one alert"),
        );
    }

    eq(
        &mut results,
        page.evaluate("window.bentoo.store.undo()")?,
        true,
        "undo is available after language switches",
    );
    eq(
        &mut results,
        page.evaluate("window.bentoo.doc.title")?,
        original_title,
        "a language switch never consumes an undo step",
    );
    eq(
        &mut results,
        page.evaluate("window.bentoo.store.redo()")?,
        true,
        "redo restores the title",
    );
    eq(
        &mut results,
        page.evaluate("window.bentoo.doc.title")?,
        "Save",
        "redo lands on the user title",
    );

    click(&mut page, ".mv-row")?;
    let subject = page.evaluate("document.querySelector('.mv-subject').textContent")?;
    let seen_revision = page.evaluate("window.bentoo.store.rev")?;
    select_locale(&mut page, "en")?;
    eq(
        &mut results,
        page.evaluate("document.querySelector('.mv-subject').textContent")?,
        subject,
        "the open conversation remains open",
    );
    eq(
        &mut results,
        page.evaluate("window.bentoo.store.rev")?,
        seen_revision,
        "opening a conversation keeps the revision",
    );

    fill(&mut page, ".mv-search-input", "from:ana")?;
    select_locale(&mut page, "en")?;
    eq(
        &mut results,
        page.evaluate("document.querySelector('.mv-search-input').value")?,
        "from:ana",
        "a pending search edit survives",
    );
    fill(&mut page, ".mv-search-input", "")?;
    key(&mut page, "Enter", "Enter", 13, 0)?;
    click_title(&mut page, "New message (c)")?;
    // The refusal places its alert inside the open dialog's card, so compare
    // the modal's own content with the alert excluded.
    let modal = r#"(()=>{const d=document.querySelector('dialog.mv-overlay[open] .mv-dialog');if(!d)return null;
      return [...d.children].filter(c=>!c.classList.contains('m-alert')).map(c=>c.innerText).join('\n')})()"#;
    let modal_before = page.evaluate(modal)?;
    page.evaluate("window.bentoo.i18n.setLocale('zh-Hans')")?;
    eq(
        &mut results,
        page.evaluate("window.bentoo.i18n.locale()")?,
        "en",
        "switching with an unfinished modal is refused",
    );
    eq(
        &mut results,
        page.evaluate(modal)?,
        modal_before,
        "the unfinished modal is preserved",
    );
    key(&mut page, "Escape", "Escape", 27, 0)?;

    select_locale(&mut page, "zh-Hans")?;
    page.evaluate("window.bentoo.store.markSaved()")?;
    page.command("Page.reload", json!({"ignoreCache":true}))?;
    wait_ready(&mut page, BOOT)?;
    wait_ready(&mut page, "!!document.querySelector('.m-language')")?;
    eq(
        &mut results,
        page.evaluate("document.querySelector('.m-language').value")?,
        "zh-Hans",
        "language choice persists across reload",
    );
    check(
        &mut results,
        visible(
            &mut page,
            "document.querySelector('[title=\"写邮件 (c)\"]')",
        )?,
        "translated controls reappear after reload",
    );
    click_button(&mut page, "日历")?;
    check(
        &mut results,
        page.evaluate("document.querySelector('.cal-root')?.innerText?.includes('日程')")? == true,
        "the calendar shows Chinese after reload",
    );
    let errors = exceptions(&mut page);
    check(
        &mut results,
        errors.is_empty(),
        format!("no page errors ({errors:?})"),
    );
    page.command("Page.close", json!({}))?;

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let total = results.len();
    if machine {
        println!(
            "{}",
            json!({"command":"test-mail-i18n-browser","passed":passed,"checks":total,"failures":total-passed})
        );
    }
    println!("\n{passed}/{total} checks passed");
    if passed != total {
        return Err(invalid(format!("{} checks failed", total - passed)));
    }
    Ok(())
}
