// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native counterpart of the packaged dash chrome rig.
//! The original wrapper is pinned; the bar order, one-line Save menu, Share
//! popover and WebSocket gating, live language switch, Start from scratch,
//! phone layouts and comment accent are measured in Chrome over CDP.
use crate::browser::{Browser, Page};
use regex::Regex;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::Path,
    thread,
    time::{Duration, Instant},
};

const SOURCE: &str = "scripts/test-dash-chrome-browser.mjs";
const PIN: &str = "a34e6e2b35fd49d337a92534689fa153756ccab0f0a0eba39ed025b81b6e34d9";
const SHELL: &str = "dash/dist-single/Bento_Dash.bento.html";
const BOOT: &str = ".dx-bar";

const WS_STUB: &str = "window.__ws=[];window.WebSocket=class extends EventTarget{constructor(u){super();window.__ws.push(String(u));this.readyState=0}send(){}close(){}};try{localStorage.clear();sessionStorage.clear()}catch{}";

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
            "dash chrome original source changed; review its complete body before updating the pin",
        ));
    }
    let shell = root.join(SHELL).canonicalize().map_err(|_| {
        invalid("dash packaged shell is missing; build it with bentoo build --app dash")
    })?;
    Ok(reqwest::Url::from_file_path(&shell)
        .map_err(|_| invalid("invalid packaged shell path"))?
        .to_string())
}

fn check(results: &mut Vec<(bool, String)>, condition: bool, message: impl Into<String>) {
    let message = message.into();
    println!("  {}    {}", if condition { "ok" } else { "FAIL" }, message);
    results.push((condition, message));
}

fn exceptions(page: &mut Page) -> Vec<String> {
    page.take_events()
        .into_iter()
        .filter(|event| event["method"] == "Runtime.exceptionThrown")
        .map(|event| {
            let details = &event["params"]["exceptionDetails"];
            details["exception"]["description"]
                .as_str()
                .or_else(|| details["text"].as_str())
                .unwrap_or("exception")
                .to_string()
        })
        .collect()
}

fn modifier(name: &str) -> Option<(&'static str, &'static str, u32, u32)> {
    match name {
        "Shift" => Some(("Shift", "ShiftLeft", 16, 8)),
        "Control" => Some(("Control", "ControlLeft", 17, 2)),
        "Meta" => Some(("Meta", "MetaLeft", 91, 4)),
        "Alt" => Some(("Alt", "AltLeft", 18, 1)),
        _ => None,
    }
}

fn key_event(page: &mut Page, kind: &str, key: &str, code: &str, vk: u32, modifiers: u32) -> io::Result<()> {
    page.command(
        "Input.dispatchKeyEvent",
        json!({"type":kind,"key":key,"code":code,"windowsVirtualKeyCode":vk,"nativeVirtualKeyCode":vk,"modifiers":modifiers}),
    )?;
    Ok(())
}

fn hold_modifiers(page: &mut Page, names: &[&str]) -> io::Result<u32> {
    let mut mask = 0u32;
    for name in names {
        let (key, code, vk, bit) = modifier(name).ok_or_else(|| invalid(format!("unknown modifier {name}")))?;
        mask |= bit;
        key_event(page, "rawKeyDown", key, code, vk, mask)?;
    }
    Ok(mask)
}

fn release_modifiers(page: &mut Page, names: &[&str], mut mask: u32) {
    for name in names.iter().rev() {
        if let Some((key, code, vk, bit)) = modifier(name) {
            mask &= !bit;
            let _ = key_event(page, "keyUp", key, code, vk, mask);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn mouse_event(
    page: &mut Page,
    kind: &str,
    x: f64,
    y: f64,
    button: &str,
    buttons: i32,
    click_count: i32,
    modifiers: u32,
) -> io::Result<()> {
    page.command(
        "Input.dispatchMouseEvent",
        json!({"type":kind,"x":x,"y":y,"button":button,"buttons":buttons,"clickCount":click_count,"modifiers":modifiers,"pointerType":"mouse"}),
    )?;
    Ok(())
}

fn point_expr(page: &mut Page, expression: &str) -> io::Result<Option<(f64, f64)>> {
    let until = Instant::now() + Duration::from_secs(8);
    loop {
        let point = page.evaluate(&format!(
            "(()=>{{const e={expression};if(!e)return null;const r=e.getBoundingClientRect();if(!r.width||!r.height||getComputedStyle(e).display==='none'||getComputedStyle(e).visibility==='hidden')return null;e.scrollIntoView({{block:'center',inline:'center'}});const q=e.getBoundingClientRect();return {{x:q.x+q.width/2,y:q.y+q.height/2}}}})()"
        ))?;
        if let (Some(x), Some(y)) = (point["x"].as_f64(), point["y"].as_f64()) {
            return Ok(Some((x, y)));
        }
        if Instant::now() >= until {
            return Ok(None);
        }
        thread::sleep(Duration::from_millis(50));
    }
}

fn click_expr(
    page: &mut Page,
    expression: &str,
    button: &str,
    click_count: i32,
    modifiers: &[&str],
) -> io::Result<()> {
    let (x, y) = point_expr(page, expression)?
        .ok_or_else(|| invalid(format!("missing visible element {expression}")))?;
    let mask = hold_modifiers(page, modifiers)?;
    mouse_event(page, "mouseMoved", x, y, "none", 0, 0, mask)?;
    let pressed = if button == "right" { 2 } else { 1 };
    for n in 1..=click_count {
        let count = if click_count > 1 { n } else { 1 };
        mouse_event(page, "mousePressed", x, y, button, pressed, count, mask)?;
        mouse_event(page, "mouseReleased", x, y, button, 0, count, mask)?;
    }
    release_modifiers(page, modifiers, mask);
    Ok(())
}

fn click_sel(page: &mut Page, selector: &str) -> io::Result<()> {
    click_expr(
        page,
        &format!("document.querySelector({})", json!(selector)),
        "left",
        1,
        &[],
    )?;
    thread::sleep(Duration::from_millis(30));
    Ok(())
}

fn click_nth(page: &mut Page, selector: &str, index: usize) -> io::Result<()> {
    click_expr(
        page,
        &format!("document.querySelectorAll({})[{index}]", json!(selector)),
        "left",
        1,
        &[],
    )?;
    thread::sleep(Duration::from_millis(30));
    Ok(())
}

fn click_has_text(page: &mut Page, selector: &str, text: &str) -> io::Result<()> {
    click_expr(
        page,
        &format!(
            "[...document.querySelectorAll({})].find((e)=>e.textContent.includes({}))",
            json!(selector),
            json!(text)
        ),
        "left",
        1,
        &[],
    )?;
    thread::sleep(Duration::from_millis(30));
    Ok(())
}

fn tap_sel(page: &mut Page, selector: &str) -> io::Result<bool> {
    let Some((x, y)) = point_expr(page, &format!("document.querySelector({})", json!(selector)))? else {
        return Ok(false);
    };
    page.command(
        "Input.dispatchTouchEvent",
        json!({"type":"touchStart","touchPoints":[{"x":x,"y":y,"id":1}]}),
    )?;
    page.command(
        "Input.dispatchTouchEvent",
        json!({"type":"touchEnd","touchPoints":[]}),
    )?;
    thread::sleep(Duration::from_millis(30));
    Ok(true)
}

fn press(page: &mut Page, key: &str) -> io::Result<()> {
    if let Some((rest, main)) = key.rsplit_once('+') {
        let mods: Vec<&str> = rest.split('+').collect();
        let mask = hold_modifiers(page, &mods)?;
        let (name, code, vk) = match main {
            "z" => ("z", "KeyZ", 90),
            "c" => ("c", "KeyC", 67),
            "x" => ("x", "KeyX", 88),
            "a" => ("a", "KeyA", 65),
            other => return Err(invalid(format!("unsupported key {other}"))),
        };
        key_event(page, "keyDown", name, code, vk, mask)?;
        key_event(page, "keyUp", name, code, vk, mask)?;
        release_modifiers(page, &mods, mask);
        return Ok(());
    }
    let (name, code, vk) = match key {
        "Enter" => ("Enter", "Enter", 13),
        "Escape" => ("Escape", "Escape", 27),
        other => return Err(invalid(format!("unsupported key {other}"))),
    };
    key_event(page, "rawKeyDown", name, code, vk, 0)?;
    key_event(page, "keyUp", name, code, vk, 0)?;
    Ok(())
}

fn type_text(page: &mut Page, text: &str) -> io::Result<()> {
    page.command("Input.insertText", json!({"text":text}))?;
    Ok(())
}

fn fresh(browser: &Browser, shell: &str, w: u32, h: u32, mobile: bool, accept: bool) -> io::Result<Page> {
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Page.bringToFront", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command(
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source":WS_STUB}),
    )?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":w,"height":h,"deviceScaleFactor":1,"mobile":mobile,"screenWidth":w,"screenHeight":h}),
    )?;
    if mobile {
        page.command(
            "Emulation.setTouchEmulationEnabled",
            json!({"enabled":true,"maxTouchPoints":1}),
        )?;
    }
    if accept {
        page.set_accept_dialogs(true);
    } else {
        page.set_auto_dismiss_dialogs(true);
    }
    page.command("Page.navigate", json!({"url":shell}))?;
    let until = Instant::now() + Duration::from_secs(15);
    loop {
        if page.evaluate(&format!("!!document.querySelector({})", json!(BOOT)))? == true {
            break;
        }
        if Instant::now() >= until {
            return Err(invalid(format!("timed out waiting for {BOOT}")));
        }
        thread::sleep(Duration::from_millis(100));
    }
    thread::sleep(Duration::from_millis(500));
    Ok(page)
}

fn close_page(page: &mut Page) {
    let _ = page.command("Page.close", json!({}));
}

fn js_display(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

pub fn handles(command: &str) -> bool {
    command == "test-dash-chrome-browser"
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
    let dir = std::env::temp_dir().join(format!("bentoo-dash-chrome-{}", std::process::id()));
    fs::create_dir_all(&dir)?;
    let browser = Browser::launch()?;
    let mut results = vec![];

    // 1 - order and look
    println!("the bar, at 1440");
    {
        let mut page = fresh(&browser, &shell, 1440, 900, false, false)?;
        let m = page.evaluate(
            r#"(()=>{
              const bar=document.querySelector('.dx-bar');
              const x=(sel)=>{const el=bar.querySelector(sel);if(!el||!el.offsetParent)return null;return el.getBoundingClientRect().x};
              const ink=(()=>{const d=document.createElement('div');d.style.color=getComputedStyle(document.documentElement).getPropertyValue('--ink');document.body.append(d);const c=getComputedStyle(d).color;d.remove();return c})();
              const save=bar.querySelector('[data-act="save"]');
              return {xs:{mark:x('.dx-mark'),title:x('.dx-title'),undo:x('[data-act="undo"]'),redo:x('[data-act="redo"]'),formula:x('[data-act="formula"]'),story:x('[data-act="story"]'),comment:x('[data-act="comment"]'),share:x('.dx-share'),save:x('[data-act="save"]'),lang:x('.dx-lang-trig'),help:x('.dx-help-btn')},text:bar.textContent,settingsInBar:!!bar.querySelector('[data-act="settings"]'),saveBg:save?getComputedStyle(save).backgroundColor:'',ink};
            })()"#,
        )?;
        let order = [
            "mark", "title", "undo", "redo", "formula", "story", "comment", "share", "save", "lang",
            "help",
        ];
        let mut missing = vec![];
        let mut seq: Vec<(&str, f64)> = vec![];
        for key in order {
            match m["xs"][key].as_f64() {
                Some(x) => seq.push((key, x)),
                None => missing.push(key),
            }
        }
        check(
            &mut results,
            missing.is_empty(),
            format!(
                "every control of the house order is in the bar{}",
                if missing.is_empty() {
                    String::new()
                } else {
                    format!(" — missing: {}", missing.join(", "))
                }
            ),
        );
        let sorted = {
            let mut s = seq.clone();
            s.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
            s
        };
        let seq_names: Vec<&str> = seq.iter().map(|(k, _)| *k).collect();
        let sorted_names: Vec<&str> = sorted.iter().map(|(k, _)| *k).collect();
        check(
            &mut results,
            seq_names == sorted_names,
            format!(
                "left to right: {} (measured: {})",
                order.join(" · "),
                sorted_names.join(" · ")
            ),
        );
        let title_text = m["text"].as_str().unwrap_or("");
        let version = Regex::new(r"\bv\d+\.\d+\.\d+").map_err(invalid)?;
        check(
            &mut results,
            !version.is_match(title_text),
            "no version text in the bar (it lives in About)",
        );
        check(
            &mut results,
            m["settingsInBar"].as_bool() != Some(true),
            "no settings/theme button in the bar (Settings is reached from About and ⋯)",
        );
        check(
            &mut results,
            m["saveBg"].as_str() == m["ink"].as_str(),
            format!(
                "Save is ink-filled, the suite's primary (background {}, --ink {})",
                m["saveBg"].as_str().unwrap_or(""),
                m["ink"].as_str().unwrap_or("")
            ),
        );
        let errors = exceptions(&mut page);
        check(
            &mut results,
            errors.is_empty(),
            format!(
                "no page errors{}",
                errors.first().map(|e| format!(": {e}")).unwrap_or_default()
            ),
        );
        close_page(&mut page);
    }

    // 2 - Save menu
    println!("\nthe Save ▾ menu");
    {
        let mut page = fresh(&browser, &shell, 1440, 900, false, false)?;
        click_sel(&mut page, ".dxs-caret")?;
        thread::sleep(Duration::from_millis(150));
        let rows = page.evaluate(
            r#"[...document.querySelectorAll('.dxs-menu .dxs-item')].map((b)=>({
              name:(b.querySelector('.dx-mi-name')??b).textContent.trim(),
              h:b.getBoundingClientRect().height,
              tip:b.title,
              icon:!!b.querySelector('svg'),
              small:!!b.querySelector('small'),
              shownText:[...b.querySelectorAll('*')].filter((n)=>n.childElementCount===0&&n.offsetParent&&n.getBoundingClientRect().height>2).map((n)=>n.textContent.trim()).filter(Boolean)
            }))"#,
        )?;
        let rows = rows.as_array().cloned().unwrap_or_default();
        check(
            &mut results,
            rows.len() >= 8,
            format!("the menu has its rows ({})", rows.len()),
        );
        let tall: Vec<String> = rows
            .iter()
            .filter(|r| {
                r["h"].as_f64().unwrap_or(0.0) > 34.0
                    || r["small"].as_bool() == Some(true)
                    || r["shownText"].as_array().map(|a| a.len()).unwrap_or(0) > 1
            })
            .map(|r| {
                format!(
                    "{} {}px",
                    r["name"].as_str().unwrap_or(""),
                    r["h"].as_f64().unwrap_or(0.0).round() as i64
                )
            })
            .collect();
        check(
            &mut results,
            tall.is_empty(),
            format!(
                "every row is ONE line (≤34px, one visible run of text){}",
                if tall.is_empty() {
                    String::new()
                } else {
                    format!(" — two-line: {}", tall.join(", "))
                }
            ),
        );
        check(
            &mut results,
            rows.iter().all(|r| r["icon"].as_bool() == Some(true)),
            "every row has an icon",
        );
        check(
            &mut results,
            rows.iter()
                .filter(|r| r["name"].as_str() != Some("Save"))
                .all(|r| r["tip"].as_str().map(|t| t.chars().count()).unwrap_or(0) > 10),
            "every row's description is its TOOLTIP",
        );
        for want in [
            "Version history…",
            "Copy document JSON",
            "Replace from JSON…",
            "Start from scratch…",
        ] {
            check(
                &mut results,
                rows.iter().any(|r| r["name"].as_str() == Some(want)),
                format!("\"{want}\" is in Save ▾, as in slides"),
            );
        }
        close_page(&mut page);
    }

    // 3 - Share gating
    println!("\nShare: a popover, and nothing connects until \"Go live\"");
    {
        let mut page = fresh(&browser, &shell, 1440, 900, false, false)?;
        let ws_len = |page: &mut Page| -> io::Result<usize> {
            Ok(page.evaluate("window.__ws.length")?.as_u64().unwrap_or(0) as usize)
        };
        check(
            &mut results,
            ws_len(&mut page)? == 0,
            "a fresh workbook opens NO socket at boot",
        );
        click_nth(&mut page, ".dg-row .dg-cell[data-ci]", 2)?;
        type_text(&mut page, "edited")?;
        press(&mut page, "Enter")?;
        thread::sleep(Duration::from_millis(300));
        check(
            &mut results,
            ws_len(&mut page)? == 0,
            "and an edit does not connect it either",
        );
        let opened = match click_sel(&mut page, ".dx-share") {
            Ok(()) => {
                thread::sleep(Duration::from_millis(200));
                Value::Bool(true)
            }
            Err(error) => Value::String(format!(
                "ERR {}",
                error.to_string().lines().next().unwrap_or("")
            )),
        };
        check(
            &mut results,
            opened.as_bool() == Some(true),
            format!("the Share button opens a popover ({})", js_display(&opened)),
        );
        let pop = page.evaluate(
            r#"(()=>{const el=document.querySelector('.dx-share-pop');if(!el||!el.offsetParent)return null;
              return {name:!!el.querySelector('input'),text:el.textContent,acts:[...el.querySelectorAll('[data-share]')].map((b)=>b.dataset.share)}})()"#,
        )?;
        check(
            &mut results,
            pop.is_object() && pop["name"].as_bool() == Some(true),
            "the popover asks for your name",
        );
        let pop_text = pop["text"].as_str().unwrap_or("");
        check(
            &mut results,
            pop.is_object()
                && pop_text.contains("People")
                && pop_text.to_ascii_lowercase().contains("share a copy"),
            "it lists People and offers \"Share a copy\"",
        );
        let acts: Vec<String> = pop["acts"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|v| v.as_str().map(str::to_string))
            .collect();
        check(
            &mut results,
            pop.is_object()
                && ["reading", "invite", "viewonly", "golive"]
                    .iter()
                    .all(|a| acts.iter().any(|x| x == a)),
            format!(
                "reading copy · invite to edit · view-only copy · Go live are all there ({})",
                if pop.is_object() {
                    acts.join(", ")
                } else {
                    "no popover".into()
                }
            ),
        );
        check(
            &mut results,
            ws_len(&mut page)? == 0,
            "opening the popover connects nothing",
        );
        let _ = click_sel(&mut page, "[data-share=\"golive\"]");
        thread::sleep(Duration::from_millis(400));
        let ws = page.evaluate("window.__ws")?;
        let ws: Vec<String> = ws
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|v| v.as_str().map(str::to_string))
            .collect();
        let room = Regex::new(r"^wss://[^/]+/d/w").map_err(invalid)?;
        check(
            &mut results,
            ws.len() == 1 && ws.first().is_some_and(|u| room.is_match(u)),
            format!(
                "\"Go live\" opens exactly one socket, to the room (positive control: {} recorded)",
                ws.len()
            ),
        );
        let lab = page.evaluate("document.querySelector('.dx-share-lab')?.textContent")?;
        check(
            &mut results,
            lab.as_str() == Some("Live"),
            format!("and the button now SAYS so: \"{}\"", lab.as_str().unwrap_or("")),
        );
        let html = page.evaluate("window.bento.serialize()")?
            .as_str()
            .unwrap_or("")
            .to_string();
        close_page(&mut page);
        let file = dir.join("shared.bento.html");
        fs::write(&file, html)?;
        let url = reqwest::Url::from_file_path(&file)
            .map_err(|_| invalid("invalid shared workbook path"))?
            .to_string();
        // A file that arrives shared rejoins its room on open.
        let mut page2 = browser.page()?;
        page2.command("Page.enable", json!({}))?;
        page2.command("Page.bringToFront", json!({}))?;
        page2.command("Runtime.enable", json!({}))?;
        page2.command(
            "Page.addScriptToEvaluateOnNewDocument",
            json!({"source":WS_STUB}),
        )?;
        page2.command(
            "Emulation.setDeviceMetricsOverride",
            json!({"width":1440,"height":900,"deviceScaleFactor":1,"mobile":false,"screenWidth":1440,"screenHeight":900}),
        )?;
        page2.set_auto_dismiss_dialogs(true);
        page2.command("Page.navigate", json!({"url":url}))?;
        let until = Instant::now() + Duration::from_secs(15);
        loop {
            if page2.evaluate("!!document.querySelector('.dx-bar')")? == true {
                break;
            }
            if Instant::now() >= until {
                return Err(invalid("timed out waiting for shared workbook"));
            }
            thread::sleep(Duration::from_millis(100));
        }
        thread::sleep(Duration::from_millis(600));
        let ws2 = page2.evaluate("window.__ws.length")?.as_u64().unwrap_or(0);
        check(
            &mut results,
            ws2 == 1,
            format!("a saved SHARED workbook rejoins its room on open ({ws2} socket at boot)"),
        );
        close_page(&mut page2);
    }

    // 4 - the word at every width
    println!("\nthe live state is a word at every width");
    for w in [1440u32, 1024, 768] {
        let mut page = fresh(&browser, &shell, w, 900, false, false)?;
        let r = page.evaluate(
            r#"(()=>{const lab=document.querySelector('.dx-share-lab');const inMore=!!lab?.closest('.dx-more-menu');
              const vis=!!lab&&lab.getBoundingClientRect().width>8&&getComputedStyle(lab).display!=='none';
              return {inMore,vis,text:lab?.textContent??''}})()"#,
        )?;
        if r["inMore"].as_bool() == Some(true) {
            let _ = click_sel(&mut page, ".dx-more-trig");
            thread::sleep(Duration::from_millis(150));
            let v = page.evaluate(
                "(()=>{const l=document.querySelector('.dx-more-menu .dx-share-lab');return !!l&&l.getBoundingClientRect().width>8})()",
            )?;
            let text = r["text"].as_str().unwrap_or("");
            check(
                &mut results,
                v.as_bool() == Some(true) && !text.is_empty(),
                format!("{w}px: the bar is folded and Share is a LABELLED row in ⋯ (\"{text}\")"),
            );
        } else {
            let text = r["text"].as_str().unwrap_or("");
            check(
                &mut results,
                r["vis"].as_bool() == Some(true) && !text.is_empty(),
                format!("{w}px: the Share button carries its word in the bar (\"{text}\")"),
            );
        }
        close_page(&mut page);
    }

    // 5 - live language switch
    println!("\nthe 🌐 menu switches the language without a reload");
    {
        let mut page = fresh(&browser, &shell, 1440, 900, false, false)?;
        page.evaluate("window.__marker='still-here'")?;
        let did = match (|| -> io::Result<()> {
            click_sel(&mut page, ".dx-lang-trig")?;
            click_sel(&mut page, ".dx-lang-menu [data-lang=\"ja\"]")?;
            thread::sleep(Duration::from_millis(300));
            Ok(())
        })() {
            Ok(()) => Value::Bool(true),
            Err(error) => Value::String(format!(
                "ERR {}",
                error.to_string().lines().next().unwrap_or("")
            )),
        };
        check(
            &mut results,
            did.as_bool() == Some(true),
            format!("🌐 is in the bar and offers 日本語 ({})", js_display(&did)),
        );
        let r = page.evaluate(
            r#"({marker:window.__marker,save:document.querySelector('.dx-save-lab')?.textContent,formula:document.querySelector('[data-act="formula"] span')?.textContent})"#,
        )?;
        check(
            &mut results,
            r["marker"].as_str() == Some("still-here"),
            "no reload happened (a reload of a file:// page would drop unsaved work)",
        );
        check(
            &mut results,
            r["save"].as_str() == Some("保存") && r["formula"].as_str() == Some("数式"),
            format!(
                "the bar is Japanese at once — Save \"{}\", Formula \"{}\"",
                r["save"].as_str().unwrap_or(""),
                r["formula"].as_str().unwrap_or("")
            ),
        );
        page.evaluate("localStorage.removeItem('bento-lang')")?;
        close_page(&mut page);
    }

    // 6 - Start from scratch
    println!("\nStart from scratch…");
    {
        let mut page = fresh(&browser, &shell, 1440, 900, false, true)?;
        let before = page
            .evaluate("document.querySelectorAll('.dx-tab').length")?
            .as_u64()
            .unwrap_or(0);
        let did = match (|| -> io::Result<()> {
            click_sel(&mut page, ".dxs-caret")?;
            click_has_text(&mut page, ".dxs-item", "Start from scratch…")?;
            thread::sleep(Duration::from_millis(300));
            Ok(())
        })() {
            Ok(()) => Value::Bool(true),
            Err(error) => Value::String(format!(
                "ERR {}",
                error.to_string().lines().next().unwrap_or("")
            )),
        };
        let after = page.evaluate(
            r#"({tabs:document.querySelectorAll('.dx-tab').length,cells:[...document.querySelectorAll('.dg-row .dg-cell[data-ci]')].filter((c)=>c.textContent.trim()).length})"#,
        )?;
        check(
            &mut results,
            did.as_bool() == Some(true)
                && before > 1
                && after["tabs"].as_u64() == Some(1)
                && after["cells"].as_u64() == Some(0),
            format!(
                "one blank sheet is left (tabs {before} → {}, filled cells {})",
                after["tabs"],
                after["cells"]
            ),
        );
        press(&mut page, "Control+z")?;
        thread::sleep(Duration::from_millis(300));
        let back = page
            .evaluate("document.querySelectorAll('.dx-tab').length")?
            .as_u64()
            .unwrap_or(0);
        check(
            &mut results,
            back == before,
            format!("⌘Z brings the whole workbook back ({back} tabs)"),
        );
        close_page(&mut page);
    }

    // 7 - phone widths
    println!("\nphone widths");
    for w in [320u32, 360, 390] {
        let mut page = fresh(&browser, &shell, w, 780, true, false)?;
        let m = page.evaluate("({sw:document.documentElement.scrollWidth,iw:innerWidth})")?;
        let sw = m["sw"].as_u64().unwrap_or(0);
        let iw = m["iw"].as_u64().unwrap_or(0);
        check(
            &mut results,
            sw <= u64::from(w) && iw <= u64::from(w),
            format!(
                "{w}px: the document never scrolls sideways (scrollWidth {sw}, layout viewport {iw}, device {w})"
            ),
        );
        let more = Value::Bool(tap_sel(&mut page, ".dx-more-trig")?);
        if more.as_bool() == Some(true) {
            thread::sleep(Duration::from_millis(200));
        }
        check(
            &mut results,
            more.as_bool() == Some(true),
            format!("{w}px: ⋯ is reachable ({})", js_display(&more)),
        );
        let items = page.evaluate(
            r#"(()=>{const menu=document.querySelector('.dx-more-menu');const r=menu?.getBoundingClientRect();
              if(!menu||!r.width||getComputedStyle(menu).display==='none')return null;
              return {text:menu.textContent,inside:r.left>=0&&r.right<=innerWidth+0.5,share:!!menu.querySelector('.dx-share'),lang:!!menu.querySelector('.dx-lang-trig')}})()"#,
        )?;
        check(
            &mut results,
            items.is_object() && items["inside"].as_bool() == Some(true),
            format!("{w}px: ⋯ opens on screen"),
        );
        let items_text = items["text"].as_str().unwrap_or("");
        check(
            &mut results,
            items.is_object()
                && items_text.contains("About")
                && items_text.contains("Settings")
                && items["lang"].as_bool() == Some(true)
                && items_text.to_ascii_lowercase().contains("shortcuts")
                && items["share"].as_bool() == Some(true),
            format!("{w}px: ⋯ carries About, Settings, Language, Help and Share"),
        );
        if w == 390 {
            let _ = tap_sel(&mut page, ".dx-more-menu .dx-share");
            thread::sleep(Duration::from_millis(200));
            let st = page.evaluate(
                r#"({more:document.querySelector('.dx-more-dd')?.classList.contains('open'),pop:(document.querySelector('.dx-share-pop')?.getBoundingClientRect().height??0)>40})"#,
            )?;
            check(
                &mut results,
                st["more"].as_bool() == Some(true) && st["pop"].as_bool() == Some(true),
                format!(
                    "Share opens INSIDE ⋯ without closing it (⋯ open {}, popover shown {})",
                    st["more"], st["pop"]
                ),
            );
            let _ = mouse_event(&mut page, "mouseMoved", 200.0, 600.0, "none", 0, 0, 0);
            mouse_event(&mut page, "mousePressed", 200.0, 600.0, "left", 1, 1, 0)?;
            mouse_event(&mut page, "mouseReleased", 200.0, 600.0, "left", 0, 1, 0)?;
            let panel = match (|| -> io::Result<Value> {
                if !tap_sel(&mut page, ".dx-format-btn")? {
                    return Ok(Value::String("ERR missing format button".into()));
                }
                thread::sleep(Duration::from_millis(300));
                let x = page.evaluate(
                    r#"(()=>{const b=document.querySelector('.dp-panel .dx-panel-close');if(!b)return null;const r=b.getBoundingClientRect();
                      return {shown:r.width>20&&r.right<=innerWidth&&r.top>=0,shut:document.querySelector('.dp-panel.dp-right').classList.contains('dp-shut')}})()"#,
                )?;
                if !x.is_object() {
                    return Ok(Value::String("no close button".into()));
                }
                if x["shut"].as_bool() == Some(true) {
                    return Ok(Value::String("Format did not open the panel".into()));
                }
                if x["shown"].as_bool() != Some(true) {
                    return Ok(Value::String("the close button is not on screen".into()));
                }
                let _ = tap_sel(&mut page, ".dp-panel .dx-panel-close");
                thread::sleep(Duration::from_millis(300));
                let shut = page.evaluate(
                    "document.querySelector('.dp-panel.dp-right').classList.contains('dp-shut')",
                )?;
                if shut.as_bool() == Some(true) {
                    Ok(Value::Bool(true))
                } else {
                    Ok(Value::String("still open".into()))
                }
            })() {
                Ok(value) => value,
                Err(error) => Value::String(format!(
                    "ERR {}",
                    error.to_string().lines().next().unwrap_or("")
                )),
            };
            check(
                &mut results,
                panel.as_bool() == Some(true),
                format!(
                    "the properties panel opens from Format and has a ✕ that closes it ({})",
                    js_display(&panel)
                ),
            );
        }
        let errors = exceptions(&mut page);
        check(
            &mut results,
            errors.is_empty(),
            format!(
                "{w}px: no page errors{}",
                errors.first().map(|e| format!(": {e}")).unwrap_or_default()
            ),
        );
        close_page(&mut page);
    }

    // 8 - one accent, and Comment
    println!("\none accent, and Comment is a tool");
    {
        let mut page = fresh(&browser, &shell, 1440, 900, false, false)?;
        let c = page.evaluate(
            r#"(()=>{const d=document.createElement('div');document.body.append(d);const res=(v)=>{d.style.color=`var(${v})`;return getComputedStyle(d).color};const out={cmt:res('--cmt'),accent:res('--accent')};d.remove();return out})()"#,
        )?;
        check(
            &mut results,
            c["cmt"].as_str() == c["accent"].as_str(),
            format!(
                "comments wear the accent, not a second colour ({} vs {})",
                c["cmt"].as_str().unwrap_or(""),
                c["accent"].as_str().unwrap_or("")
            ),
        );
        let did = match (|| -> io::Result<bool> {
            click_nth(&mut page, ".dg-row .dg-cell", 3)?;
            click_sel(&mut page, "[data-act=\"comment\"]")?;
            thread::sleep(Duration::from_millis(200));
            Ok(page
                .evaluate("!!document.querySelector('.dxc-pop textarea')")?
                .as_bool()
                == Some(true))
        })() {
            Ok(true) => Value::Bool(true),
            Ok(false) => Value::Bool(false),
            Err(error) => Value::String(format!(
                "ERR {}",
                error.to_string().lines().next().unwrap_or("")
            )),
        };
        check(
            &mut results,
            did.as_bool() == Some(true),
            format!(
                "the Comment tool in the bar opens the composer ({})",
                js_display(&did)
            ),
        );
        close_page(&mut page);
    }

    let _ = fs::remove_dir_all(&dir);
    let passed = results.iter().filter(|(ok, _)| *ok).count();
    println!();
    println!("{passed}/{} checks passed", results.len());
    if machine {
        println!(
            "{}",
            json!({"command":"test-dash-chrome-browser","passed":passed,"checks":results.len(),"failures":results.len()-passed})
        );
    }
    if passed != results.len() {
        return Err(invalid("dash chrome checks failed"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_dash_chrome_pins_the_complete_original() {
        let source = fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../scripts/test-dash-chrome-browser.mjs"
        ))
        .unwrap();
        let normalized = source.replace("\r\n", "\n");
        assert_eq!(format!("{:x}", Sha256::digest(normalized.as_bytes())), PIN);
        assert!(handles("test-dash-chrome-browser"));
        assert!(!handles("test-dash-chrome-browser-extra"));
    }
}
