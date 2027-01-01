// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The Bento authors
//! Native counterpart of the one-letter tools and path-bar packaged editor rig.
//! The original wrapper is pinned; the packaged slides editor is driven over
//! CDP with real pointer and keyboard input, without Playwright, Node or a
//! JavaScript host process.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::Path,
    thread,
    time::{Duration, Instant},
};

const SOURCE: &str = "scripts/test-slides-insert-tools-browser.mjs";
const PIN: &str = "bc9f476b310d2e61eb1188aee38e348f7a8df3eba345680d7665983673ed1d0c";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}

fn normalized_hash(path: &Path) -> io::Result<String> {
    let source = fs::read_to_string(path)?;
    Ok(format!(
        "{:x}",
        Sha256::digest(source.replace("\r\n", "\n").as_bytes())
    ))
}

fn approve(root: &Path) -> io::Result<String> {
    if normalized_hash(&root.join(SOURCE))? != PIN {
        return Err(invalid(
            "slides insert-tools original source changed; review its complete body before updating the pin",
        ));
    }
    let shell = root.join(SHELL).canonicalize().map_err(|_| {
        invalid("slides packaged shell is missing; build it with bentoo build --app slides")
    })?;
    reqwest::Url::from_file_path(&shell)
        .map(|url| url.to_string())
        .map_err(|_| invalid("cannot form local shell URL"))
}

fn check(results: &mut Vec<(bool, String)>, condition: bool, message: impl Into<String>) {
    let message = message.into();
    println!("  {}    {}", if condition { "ok" } else { "FAIL" }, message);
    results.push((condition, message));
}

fn sleep(millis: u64) {
    thread::sleep(Duration::from_millis(millis));
}

fn js(template: &str, args: &[(&str, Value)]) -> String {
    let mut out = template.to_string();
    for (name, value) in args {
        out = out.replace(&format!("@@{name}@@"), &value.to_string());
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn mouse(
    page: &mut Page,
    kind: &str,
    x: f64,
    y: f64,
    button: &str,
    buttons: i32,
    modifiers: u32,
    click_count: i32,
) -> io::Result<()> {
    page.command(
        "Input.dispatchMouseEvent",
        json!({
            "type":kind,"x":x,"y":y,"button":button,"buttons":buttons,
            "clickCount":click_count,"pointerType":"mouse","modifiers":modifiers
        }),
    )?;
    Ok(())
}

fn click_at(page: &mut Page, x: f64, y: f64) -> io::Result<()> {
    click_at_mods(page, x, y, 0, "left", 1)
}

fn click_at_mods(
    page: &mut Page,
    x: f64,
    y: f64,
    modifiers: u32,
    button: &str,
    buttons: i32,
) -> io::Result<()> {
    mouse(page, "mouseMoved", x, y, "none", 0, modifiers, 1)?;
    mouse(page, "mousePressed", x, y, button, buttons, modifiers, 1)?;
    mouse(page, "mouseReleased", x, y, button, 0, modifiers, 1)?;
    Ok(())
}

fn center(page: &mut Page, expression: &str) -> io::Result<Option<(f64, f64)>> {
    let value = page.evaluate(&format!(
        "(()=>{{const e={expression};if(!e)return null;e.scrollIntoView({{block:'center',inline:'nearest'}});const r=e.getBoundingClientRect();if(!r.width||!r.height)return null;return {{x:r.x+r.width/2,y:r.y+r.height/2}}}})()"
    ))?;
    Ok(match (value["x"].as_f64(), value["y"].as_f64()) {
        (Some(x), Some(y)) => Some((x, y)),
        _ => None,
    })
}

fn click_expr(page: &mut Page, expression: &str, millis: u64) -> io::Result<()> {
    let until = Instant::now() + Duration::from_millis(millis);
    loop {
        if let Some((x, y)) = center(page, expression)? {
            return click_at(page, x, y);
        }
        if Instant::now() >= until {
            return Err(invalid(format!("missing element {expression}")));
        }
        sleep(50);
    }
}

fn click_selector(page: &mut Page, selector: &str) -> io::Result<()> {
    click_expr(
        page,
        &format!("document.querySelector({})", json!(selector)),
        4000,
    )
}

fn box_of(page: &mut Page, expression: &str) -> io::Result<Option<(f64, f64, f64, f64)>> {
    let value = page.evaluate(&format!(
        "(()=>{{const e={expression};if(!e)return null;const r=e.getBoundingClientRect();return {{x:r.x,y:r.y,w:r.width,h:r.height}}}})()"
    ))?;
    Ok(
        match (
            value["x"].as_f64(),
            value["y"].as_f64(),
            value["w"].as_f64(),
            value["h"].as_f64(),
        ) {
            (Some(x), Some(y), Some(w), Some(h)) => Some((x, y, w, h)),
            _ => None,
        },
    )
}

fn key_event(
    page: &mut Page,
    kind: &str,
    name: &str,
    code: &str,
    vk: u32,
    modifiers: u32,
) -> io::Result<()> {
    page.command(
        "Input.dispatchKeyEvent",
        json!({
            "type":kind,"key":name,"code":code,
            "windowsVirtualKeyCode":vk,"nativeVirtualKeyCode":vk,"modifiers":modifiers
        }),
    )?;
    Ok(())
}

fn raw_key(page: &mut Page, name: &str, code: &str, vk: u32, modifiers: u32) -> io::Result<()> {
    key_event(page, "rawKeyDown", name, code, vk, modifiers)?;
    key_event(page, "keyUp", name, code, vk, 0)?;
    Ok(())
}

fn enter(page: &mut Page) -> io::Result<()> {
    page.command(
        "Input.dispatchKeyEvent",
        json!({
            "type":"keyDown","key":"Enter","code":"Enter",
            "windowsVirtualKeyCode":13,"nativeVirtualKeyCode":13,"modifiers":0,
            "text":"\r","unmodifiedText":"\r"
        }),
    )?;
    page.command(
        "Input.dispatchKeyEvent",
        json!({
            "type":"keyUp","key":"Enter","code":"Enter",
            "windowsVirtualKeyCode":13,"nativeVirtualKeyCode":13,"modifiers":0
        }),
    )?;
    Ok(())
}

fn escape(page: &mut Page) -> io::Result<()> {
    raw_key(page, "Escape", "Escape", 27, 0)
}

fn type_text(page: &mut Page, text: &str) -> io::Result<()> {
    page.command("Input.insertText", json!({"text": text}))?;
    Ok(())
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
                .unwrap_or("page error")
                .split('\n')
                .next()
                .unwrap_or("page error")
                .to_string()
        })
        .collect()
}

fn boot(browser: &Browser, shell_url: &str, width: i64, height: i64) -> io::Result<Page> {
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command("Page.bringToFront", json!({}))?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":width,"height":height,"deviceScaleFactor":1,"mobile":false}),
    )?;
    page.set_mock_routes(vec![])?;
    let nav = page.command("Page.navigate", json!({"url": shell_url}))?;
    if !nav["errorText"].is_null() {
        return Err(invalid(format!("navigation failed: {}", nav["errorText"])));
    }
    page.wait("!!window.bento?.doc && !!document.querySelector('.ed-stage-scale [data-el-id]')")?;
    Ok(page)
}

fn load(page: &mut Page, elements: Value) -> io::Result<()> {
    page.evaluate(&js(
        r#"((els)=>{const d=JSON.parse(JSON.stringify(window.bento.doc));d.slides=[{id:'s1',background:'#ffffff',notes:'',transition:'none',elements:els}];window.bento.loadDoc(JSON.stringify(d));return true})(@@els@@)"#,
        &[("els", elements)],
    ))?;
    Ok(())
}

fn els(page: &mut Page) -> io::Result<Vec<Value>> {
    let value = page.evaluate("JSON.parse(JSON.stringify(window.bento.doc.slides[0].elements))")?;
    Ok(value.as_array().cloned().unwrap_or_default())
}

fn deselect(page: &mut Page) -> io::Result<()> {
    escape(page)?;
    sleep(120);
    Ok(())
}

fn stage(page: &mut Page) -> io::Result<(f64, f64, f64, f64)> {
    box_of(
        page,
        "document.querySelector('.ed-stage-scale')",
    )?
    .ok_or_else(|| invalid("missing stage"))
}

fn slide_at(page: &mut Page, fx: f64, fy: f64) -> io::Result<(f64, f64)> {
    let (x, y, w, h) = stage(page)?;
    Ok((x + w * fx, y + h * fy))
}

fn armed(page: &mut Page) -> io::Result<bool> {
    let value = page.evaluate(
        "[...document.querySelectorAll('.ed-stage-scale > div')].some((d)=>d.style.cursor==='crosshair')",
    )?;
    Ok(value == json!(true))
}

fn numbers(text: &str) -> Vec<f64> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for ch in text.chars() {
        if ch.is_ascii_digit() || ch == '.' || (ch == '-' && cur.is_empty()) {
            cur.push(ch);
        } else {
            if ch == '-' && !cur.is_empty() {
                if let Ok(value) = cur.parse::<f64>() {
                    out.push(value);
                }
                cur.clear();
                cur.push('-');
                continue;
            }
            if !cur.is_empty() {
                if let Ok(value) = cur.parse::<f64>() {
                    out.push(value);
                }
                cur.clear();
            }
        }
    }
    if !cur.is_empty() {
        if let Ok(value) = cur.parse::<f64>() {
            out.push(value);
        }
    }
    out
}

fn num(value: &Value) -> f64 {
    value.as_f64().unwrap_or(f64::NAN)
}

fn elem_field<'a>(value: &'a Value, key: &str) -> &'a Value {
    value.get(key).unwrap_or(&Value::Null)
}

fn path_bar(page: &mut Page) -> io::Result<bool> {
    let value = page.evaluate(
        "(()=>{const b=document.querySelector('.ed-topbar .ed-pathbar');return !!b&&!b.hidden&&b.getBoundingClientRect().width>0})()",
    )?;
    Ok(value == json!(true))
}

fn pressed(page: &mut Page) -> io::Result<Value> {
    page.evaluate(
        "(()=>Object.fromEntries([...document.querySelectorAll('.ed-pathbar [data-node]')].map((b)=>[b.dataset.node,b.getAttribute('aria-pressed')==='true'])))()",
    )
}

fn path_d(page: &mut Page) -> io::Result<String> {
    let all = els(page)?;
    let tri = all
        .iter()
        .find(|e| e["id"] == json!("tri"))
        .ok_or_else(|| invalid("missing tri element"))?;
    Ok(tri["d"].as_str().unwrap_or("").to_string())
}

fn click_element(page: &mut Page, id: &str, fx: f64, fy: f64) -> io::Result<()> {
    let expression = format!(
        "document.querySelector({})",
        json!(format!(".ed-stage-scale [data-el-id=\"{id}\"]"))
    );
    let (x, y, w, h) = box_of(page, &expression)?.ok_or_else(|| invalid(format!("missing {id}")))?;
    click_at(page, x + w * fx, y + h * fy)?;
    sleep(250);
    Ok(())
}

pub fn handles(command: &str) -> bool {
    command == "test-slides-insert-tools-browser"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(io::Error::other(format!("unexpected argument: {other}"))),
        }
    }
    let shell_url = approve(root)?;
    let mut results: Vec<(bool, String)> = Vec::new();
    let browser = Browser::launch()?;
    let mut errors: Vec<String> = Vec::new();
    let outcome = (|| -> io::Result<()> {
        let mut page = boot(&browser, &shell_url, 1600, 1000)?;

        println!("\nthe tools on the bar\n");
        let tools = page.evaluate(
            r#"(()=>[...document.querySelectorAll('.ed-topbar .ed-insert [data-cmd]')].map((b)=>({cmd:b.dataset.cmd,key:b.querySelector('.ed-tool-key')?.textContent??'',title:b.title})))()"#,
        )?;
        let tools_vec: Vec<Value> = tools.as_array().cloned().unwrap_or_default();
        for (cmd, key) in [
            ("tool-select", "V"),
            ("tool-frame", "F"),
            ("insert-text", "T"),
            ("comment", "C"),
        ] {
            let found = tools_vec.iter().find(|t| t["cmd"] == json!(cmd));
            let badge = found
                .and_then(|t| t["key"].as_str())
                .unwrap_or("missing")
                .to_string();
            check(
                &mut results,
                badge == key,
                format!("{cmd} carries the badge {key} ({badge})"),
            );
            let title = found
                .and_then(|t| t["title"].as_str())
                .unwrap_or("")
                .to_string();
            check(
                &mut results,
                title.ends_with(&format!("({key})")),
                format!("{cmd}'s tooltip names {key}"),
            );
        }
        for cmd in ["insert-image", "insert-table", "insert-chart", "insert-code"] {
            check(
                &mut results,
                tools_vec.iter().any(|t| t["cmd"] == json!(cmd)),
                format!("{cmd} is a command button"),
            );
        }
        let shape_keys = page.evaluate(
            r#"(()=>Object.fromEntries([...document.querySelectorAll('.ed-topbar .ed-menu [data-cmd^="tool-"]')].map((b)=>[b.dataset.cmd,b.querySelector('.ed-tool-key')?.textContent])))()"#,
        )?;
        check(
            &mut results,
            shape_keys["tool-rect"] == json!("R")
                && shape_keys["tool-ellipse"] == json!("O")
                && shape_keys["tool-line"] == json!("L")
                && shape_keys["tool-pen"] == json!("P"),
            format!("the Shape menu badges R O L P ({shape_keys})"),
        );

        println!("\nthe letters at a normal window width\n");
        {
            let mut q = boot(&browser, &shell_url, 1280, 800)?;
            sleep(300);
            let look = |q: &mut Page| -> io::Result<Value> {
                q.evaluate(
                    r#"(()=>{const bar=document.querySelector('.ed-topbar');const out={compact:bar.classList.contains('ed-bar-compact'),fold:bar.classList.contains('ed-bar-fold'),overflow:bar.scrollWidth-bar.clientWidth,keys:{}};for(const b of document.querySelectorAll('.ed-topbar [data-cmd] ')){const k=b.querySelector(':scope > .ed-tool-key');if(!k)continue;const kr=k.getBoundingClientRect(),br=b.getBoundingClientRect(),ir=b.querySelector('svg')?.getBoundingClientRect();const cs=getComputedStyle(k);const seen=kr.width>0&&kr.height>0&&cs.display!=='none'&&cs.visibility!=='hidden'&&Number(cs.opacity)>0;const inside=kr.left>=br.left-0.5&&kr.right<=br.right+0.5&&kr.top>=br.top-0.5&&kr.bottom<=br.bottom+0.5;const clear=!ir||b.closest('.ed-menu')||kr.left>=ir.right-0.5||kr.top>=ir.bottom-0.5;out.keys[k.textContent]=seen&&inside&&clear&&br.width>0}return out})()"#,
                )
            };
            let keys_json = |at: &Value| -> String {
                at["keys"]
                    .as_object()
                    .map(|m| {
                        Value::Object(
                            m.iter()
                                .map(|(k, v)| (k.clone(), v.clone()))
                                .collect::<serde_json::Map<String, Value>>(),
                        )
                        .to_string()
                    })
                    .unwrap_or_else(|| "{}".to_string())
            };
            let keys_has = |at: &Value, wanted: &[&str]| -> bool {
                wanted
                    .iter()
                    .all(|key| at["keys"].get(*key) == Some(&json!(true)))
            };
            let mut at = look(&mut q)?;
            let compact = at["compact"] == json!(true);
            let fold = at["fold"] == json!(true);
            let overflow = at["overflow"].as_i64().unwrap_or(999);
            check(
                &mut results,
                compact && !fold && overflow <= 1,
                format!(
                    "at 1280 the bar is icon-only and does not overflow (compact {compact}, overflow {overflow})"
                ),
            );
            check(
                &mut results,
                keys_has(&at, &["V", "S", "F", "T"]),
                format!(
                    "V S F T show their keys on their buttons, clear of the icon ({})",
                    keys_json(&at)
                ),
            );
            click_selector(&mut q, ".ed-topbar .ed-shape-trigger")?;
            sleep(200);
            at = look(&mut q)?;
            check(
                &mut results,
                keys_has(&at, &["R", "O", "L", "P"]),
                format!(
                    "the Shape menu rows show R O L P ({})",
                    keys_json(&at)
                ),
            );
            errors.extend(exceptions(&mut q));
            let _ = q.command("Page.close", json!({}));
        }
        page.command("Page.bringToFront", json!({}))?;

        println!("\nthe letters\n");
        load(&mut page, json!([]))?;
        sleep(300);
        {
            let (x, y, _, _) = box_of(&mut page, "document.querySelector('.ed-scroll')")?
                .ok_or_else(|| invalid("missing scroll"))?;
            click_at(&mut page, x + 20.0, y + 20.0)?;
        }
        deselect(&mut page)?;
        for (key, code, vk, what) in [
            ("r", "KeyR", 82, "a rectangle"),
            ("o", "KeyO", 79, "an ellipse"),
            ("f", "KeyF", 70, "an auto-layout frame"),
        ] {
            let before = els(&mut page)?.len();
            deselect(&mut page)?;
            raw_key(&mut page, key, code, vk, 0)?;
            sleep(150);
            let (x, y) = slide_at(&mut page, 0.3 + 0.1 * before as f64, 0.5)?;
            click_at(&mut page, x, y)?;
            sleep(250);
            let after = els(&mut page)?;
            let last = after.last().cloned().unwrap_or(Value::Null);
            let matches = after.len() == before + 1
                && match key {
                    "r" => {
                        last["type"] == json!("shape")
                            && last["shape"] == json!("rect")
                            && last.get("layout").is_none_or(|v| v.is_null())
                    }
                    "o" => last["type"] == json!("shape") && last["shape"] == json!("ellipse"),
                    _ => {
                        last["type"] == json!("shape")
                            && last["shape"] == json!("rect")
                            && last.pointer("/layout/dir") == Some(&json!("row"))
                    }
                };
            check(
                &mut results,
                matches,
                format!("{} then a click puts down {what}", key.to_uppercase()),
            );
        }
        deselect(&mut page)?;
        let before_t = els(&mut page)?.len();
        raw_key(&mut page, "t", "KeyT", 84, 0)?;
        sleep(150);
        {
            let (x, y) = slide_at(&mut page, 0.5, 0.2)?;
            click_at(&mut page, x, y)?;
        }
        sleep(300);
        let after_t = els(&mut page)?;
        check(
            &mut results,
            after_t.len() == before_t + 1
                && after_t.last().is_some_and(|e| e["type"] == json!("text")),
            "T then a click puts down a text box",
        );
        escape(&mut page)?;
        escape(&mut page)?;
        sleep(150);
        raw_key(&mut page, "l", "KeyL", 76, 0)?;
        sleep(150);
        check(&mut results, armed(&mut page)?, "L arms the line tool");
        raw_key(&mut page, "v", "KeyV", 86, 0)?;
        sleep(150);
        check(&mut results, !armed(&mut page)?, "V puts it down");
        raw_key(&mut page, "p", "KeyP", 80, 0)?;
        sleep(150);
        check(&mut results, armed(&mut page)?, "P arms the pen");
        raw_key(&mut page, "v", "KeyV", 86, 0)?;
        sleep(150);
        let n0 = els(&mut page)?.len();
        click_selector(&mut page, ".ed-topbar .ed-title")?;
        raw_key(&mut page, "End", "End", 35, 0)?;
        type_text(&mut page, "rot")?;
        sleep(150);
        check(
            &mut results,
            els(&mut page)?.len() == n0,
            "letters typed into the title insert nothing",
        );
        escape(&mut page)?;

        println!("\nthe pen\n");
        let pen_shape;
        {
            load(&mut page, json!([]))?;
            sleep(300);
            let (x, y, _, _) = box_of(&mut page, "document.querySelector('.ed-scroll')")?
                .ok_or_else(|| invalid("missing scroll"))?;
            click_at(&mut page, x + 20.0, y + 20.0)?;
            let (sx, sy, sw, sh) = stage(&mut page)?;
            let at = |fx: f64, fy: f64| -> (f64, f64) { (sx + sw * fx, sy + sh * fy) };
            deselect(&mut page)?;
            raw_key(&mut page, "p", "KeyP", 80, 0)?;
            sleep(150);
            click_at(&mut page, at(0.2, 0.6).0, at(0.2, 0.6).1)?;
            let p1 = at(0.4, 0.3);
            let p2 = at(0.45, 0.3);
            let p3 = at(0.5, 0.3);
            mouse(&mut page, "mouseMoved", p1.0, p1.1, "none", 0, 0, 1)?;
            mouse(&mut page, "mousePressed", p1.0, p1.1, "left", 1, 0, 1)?;
            for step in 1..=4 {
                let t = f64::from(step) / 4.0;
                mouse(
                    &mut page,
                    "mouseMoved",
                    p1.0 + (p2.0 - p1.0) * t,
                    p1.1 + (p2.1 - p1.1) * t,
                    "none",
                    1,
                    0,
                    1,
                )?;
            }
            for step in 1..=4 {
                let t = f64::from(step) / 4.0;
                mouse(
                    &mut page,
                    "mouseMoved",
                    p2.0 + (p3.0 - p2.0) * t,
                    p2.1 + (p3.1 - p2.1) * t,
                    "none",
                    1,
                    0,
                    1,
                )?;
            }
            mouse(&mut page, "mouseReleased", p3.0, p3.1, "left", 0, 0, 1)?;
            let c = at(0.6, 0.6);
            let a = at(0.2, 0.6);
            click_at(&mut page, c.0, c.1)?;
            click_at(&mut page, a.0, a.1)?;
            sleep(300);
            let all = els(&mut page)?;
            let shape = all.last().cloned().unwrap_or(Value::Null);
            let d = shape["d"].as_str().unwrap_or("").to_string();
            let closed = d.trim_end().ends_with('Z');
            let path_box_w = num(elem_field(&shape["pathBox"], "0"))
                .max(num(&shape["pathBox"][2]));
            let _ = path_box_w;
            let path_box_2 = num(&shape["pathBox"][2]);
            check(
                &mut results,
                all.len() == 1
                    && shape["shape"] == json!("path")
                    && closed
                    && path_box_2 == num(&shape["w"]),
                format!("clicking the first point closes the pen's path into a filled shape ({d})"),
            );
            let n = numbers(&d);
            let b = [n[6], n[7]];
            let bin = [n[4], n[5]];
            let bout = [n[8], n[9]];
            check(
                &mut results,
                (bin[0] + bout[0] - 2.0 * b[0]).abs() < 0.05
                    && (bin[1] + bout[1] - 2.0 * b[1]).abs() < 0.05
                    && (bout[0] - b[0]).abs() > 10.0,
                format!(
                    "a click-drag places a smooth point with symmetric handles (in {bin:?}, out {bout:?}, at {b:?})"
                ),
            );
            check(
                &mut results,
                !armed(&mut page)?,
                "the pen puts itself down when the shape is done",
            );
            pen_shape = shape;

            load(&mut page, json!([]))?;
            sleep(300);
            deselect(&mut page)?;
            raw_key(&mut page, "p", "KeyP", 80, 0)?;
            sleep(150);
            click_at(&mut page, at(0.2, 0.6).0, at(0.2, 0.6).1)?;
            let q1 = at(0.4, 0.3);
            let q2 = at(0.5, 0.3);
            let q3 = at(0.5, 0.5);
            mouse(&mut page, "mouseMoved", q1.0, q1.1, "none", 0, 0, 1)?;
            mouse(&mut page, "mousePressed", q1.0, q1.1, "left", 1, 0, 1)?;
            for step in 1..=4 {
                let t = f64::from(step) / 4.0;
                mouse(
                    &mut page,
                    "mouseMoved",
                    q1.0 + (q2.0 - q1.0) * t,
                    q1.1 + (q2.1 - q1.1) * t,
                    "none",
                    1,
                    0,
                    1,
                )?;
            }
            key_event(&mut page, "rawKeyDown", "Alt", "AltLeft", 18, 1)?;
            for step in 1..=4 {
                let t = f64::from(step) / 4.0;
                mouse(
                    &mut page,
                    "mouseMoved",
                    q2.0 + (q3.0 - q2.0) * t,
                    q2.1 + (q3.1 - q2.1) * t,
                    "none",
                    1,
                    1,
                    1,
                )?;
            }
            key_event(&mut page, "keyUp", "Alt", "AltLeft", 18, 0)?;
            mouse(&mut page, "mouseReleased", q3.0, q3.1, "left", 0, 1, 1)?;
            click_at(&mut page, at(0.6, 0.6).0, at(0.6, 0.6).1)?;
            escape(&mut page)?;
            sleep(300);
            let all = els(&mut page)?;
            let open = all.last().cloned().unwrap_or(Value::Null);
            let d = open["d"].as_str().unwrap_or("").to_string();
            let m = numbers(&d);
            let b2 = [m[6], m[7]];
            let in2 = [m[4], m[5]];
            let out2 = [m[8], m[9]];
            let stroke_width = num(&open["strokeWidth"]);
            check(
                &mut results,
                all.len() == 1
                    && !d.contains('Z')
                    && open["fill"] == json!("transparent")
                    && stroke_width > 0.0,
                format!("Esc finishes an open path, drawn as a stroke ({d})"),
            );
            check(
                &mut results,
                (in2[0] + out2[0] - 2.0 * b2[0]).abs() > 1.0
                    || (in2[1] + out2[1] - 2.0 * b2[1]).abs() > 1.0,
                format!("Alt while dragging breaks the handles (in {in2:?}, out {out2:?})"),
            );

            load(&mut page, json!([]))?;
            sleep(300);
            deselect(&mut page)?;
            raw_key(&mut page, "p", "KeyP", 80, 0)?;
            sleep(150);
            for (fx, fy) in [(0.2, 0.2), (0.4, 0.2), (0.4, 0.4)] {
                let pt = at(fx, fy);
                click_at(&mut page, pt.0, pt.1)?;
            }
            raw_key(&mut page, "Backspace", "Backspace", 8, 0)?;
            enter(&mut page)?;
            sleep(300);
            let all = els(&mut page)?;
            let first = all.first().cloned().unwrap_or(Value::Null);
            let d = first["d"].as_str().unwrap_or("").to_string();
            check(
                &mut results,
                all.len() == 1
                    && !d.contains('Z')
                    && d.matches('C').count() == 1,
                format!("Backspace takes the last point back, Enter finishes the two left as an open path ({d})"),
            );

            load(&mut page, json!([pen_shape.clone()]))?;
            sleep(300);
            page.evaluate(&js(
                "((id)=>{window.bento.select?.([id]);return true})(@@id@@)",
                &[("id", pen_shape["id"].clone())],
            ))?;
            let selected = page.evaluate("window.bento.selection.length")?;
            if selected == json!(0) {
                let id = pen_shape["id"].as_str().unwrap_or("");
                let expression = format!(
                    "document.querySelector({})",
                    json!(format!(".ed-stage-scale [data-el-id=\"{id}\"]"))
                );
                let (x, y, w, h) =
                    box_of(&mut page, &expression)?.ok_or_else(|| invalid("missing pen shape node"))?;
                click_at(&mut page, x + w / 2.0, y + h * 0.7)?;
            }
            sleep(300);
            let anchors = page.evaluate("document.querySelectorAll('.ed-bz-anchor').length")?;
            check(
                &mut results,
                anchors == json!(3),
                format!("the curve editor opens the pen's shape with its three anchors ({anchors})"),
            );
            escape(&mut page)?;
        }

        println!("\nthe path bar\n");
        let tri = json!({
            "id":"tri","type":"shape","shape":"path","x":300,"y":200,"w":400,"h":300,
            "rotation":0,"opacity":1,"fill":"#5E7699","stroke":"#000000","strokeWidth":2,
            "radius":0,"d":"M 0 300 L 200 0 L 400 300 Z","pathBox":[0,0,400,300]
        });
        let box_el = json!({
            "id":"box","type":"shape","shape":"rect","x":900,"y":200,"w":100,"h":100,
            "rotation":0,"opacity":1,"fill":"#5E7699","stroke":"#000000","strokeWidth":2,
            "radius":0
        });
        load(&mut page, json!([tri, box_el]))?;
        sleep(400);
        click_element(&mut page, "box", 0.5, 0.6)?;
        check(
            &mut results,
            !path_bar(&mut page)?,
            "a rectangle: no path bar",
        );
        click_element(&mut page, "tri", 0.5, 0.6)?;
        check(
            &mut results,
            path_bar(&mut page)?,
            "one path shape: the path bar is there",
        );
        check(
            &mut results,
            pressed(&mut page)?["close"] == json!(true),
            "Close path shows pressed on a closed polygon",
        );
        let d0 = path_d(&mut page)?;
        click_selector(&mut page, ".ed-pathbar [data-node=\"smooth\"]")?;
        sleep(300);
        let d1 = path_d(&mut page)?;
        check(
            &mut results,
            d1 != d0 && d1.contains('C'),
            format!(
                "Smooth turns the polygon into a curve ({}…)",
                d1.chars().take(40).collect::<String>()
            ),
        );
        let handles = page.evaluate("document.querySelectorAll('.ed-bezedit circle').length")?;
        check(
            &mut results,
            handles.as_u64().is_some_and(|count| count > 3),
            format!("the curve editor took over, handles shown ({handles})"),
        );
        raw_key(&mut page, "z", "KeyZ", 90, 2)?;
        sleep(250);
        check(
            &mut results,
            path_d(&mut page)? == d0,
            "⌘Z restores the polygon",
        );
        raw_key(&mut page, "Z", "KeyZ", 90, 10)?;
        sleep(300);
        click_element(&mut page, "tri", 0.5, 0.6)?;
        {
            let (x, y, w, h) = box_of(
                &mut page,
                &format!(
                    "document.querySelector({})",
                    json!(".ed-bezedit .ed-bz-anchor[data-idx=\"0\"]")
                ),
            )?
            .ok_or_else(|| invalid("missing first anchor"))?;
            click_at(&mut page, x + w / 2.0, y + h / 2.0)?;
        }
        sleep(200);
        let pressed_now = pressed(&mut page)?;
        let marked = page.evaluate("document.querySelectorAll('.ed-bz-sel').length")?;
        check(
            &mut results,
            pressed_now["smooth"] == json!(true),
            format!("the pressed anchor shows Smooth ({pressed_now}, {marked} marked)"),
        );
        click_selector(&mut page, ".ed-pathbar [data-node=\"corner\"]")?;
        sleep(300);
        check(
            &mut results,
            pressed(&mut page)?["corner"] == json!(true),
            "Corner on that anchor: it shows Corner",
        );
        let sharp = page.evaluate("document.querySelectorAll('.ed-bezedit rect.ed-bz-anchor').length")?;
        check(
            &mut results,
            sharp == json!(1),
            format!("exactly one anchor is a corner now ({sharp})"),
        );
        click_selector(&mut page, ".ed-pathbar [data-node=\"symmetric\"]")?;
        sleep(300);
        check(
            &mut results,
            pressed(&mut page)?["symmetric"] == json!(true),
            "Symmetric on that anchor: it shows Symmetric",
        );
        click_selector(&mut page, ".ed-pathbar [data-node=\"close\"]")?;
        sleep(300);
        check(
            &mut results,
            !path_d(&mut page)?.contains('Z') && pressed(&mut page)?["close"] == json!(false),
            "Close path opens it (no Z)",
        );
        click_selector(&mut page, ".ed-pathbar [data-node=\"close\"]")?;
        sleep(300);
        check(
            &mut results,
            path_d(&mut page)?.contains('Z') && pressed(&mut page)?["close"] == json!(true),
            "…and again closes it",
        );

        println!("\na path shape drags like any other\n");
        {
            let mut curve = tri.clone();
            curve["id"] = json!("cur");
            curve["x"] = json!(800);
            curve["d"] = json!("M 0 300 C 0 100 400 100 400 300 L 200 300 Z");
            load(&mut page, json!([tri.clone(), curve]))?;
            sleep(400);
            let to_c = |page: &mut Page, x: f64, y: f64| -> io::Result<(f64, f64)> {
                let value = page.evaluate(&js(
                    "(([x,y])=>{const r=document.querySelector('.ed-stage-scale').getBoundingClientRect();const k=r.width/window.bento.doc.size.width;return [r.left+x*k,r.top+y*k]})(@@args@@)",
                    &[("args", json!([x, y]))],
                ))?;
                Ok((num(&value[0]), num(&value[1])))
            };
            let y_of = |page: &mut Page, id: &str| -> io::Result<f64> {
                let value = page.evaluate(&js(
                    r#"((id)=>{const r=document.querySelector('.ed-stage-scale').getBoundingClientRect(),k=r.width/window.bento.doc.size.width;return Math.round((document.querySelector(`.ed-stage-scale [data-el-id="${id}"] path`).getBoundingClientRect().top-r.top)/k)})(@@id@@)"#,
                    &[("id", json!(id))],
                ))?;
                Ok(num(&value))
            };
            let pull = |page: &mut Page, x: f64, y: f64, dy: f64| -> io::Result<()> {
                let a = to_c(page, x, y)?;
                let b = to_c(page, x, y + dy)?;
                mouse(page, "mouseMoved", a.0, a.1, "none", 0, 0, 1)?;
                mouse(page, "mousePressed", a.0, a.1, "left", 1, 0, 1)?;
                for i in 1..=10 {
                    let t = f64::from(i) / 10.0;
                    mouse(page, "mouseMoved", a.0, a.1 + (b.1 - a.1) * t, "none", 1, 0, 1)?;
                    sleep(16);
                }
                mouse(page, "mouseReleased", b.0, b.1, "left", 0, 0, 1)?;
                sleep(300);
                Ok(())
            };
            for (id, x) in [("tri", 500.0), ("cur", 1000.0)] {
                deselect(&mut page)?;
                let y0 = y_of(&mut page, id)?;
                pull(&mut page, x, 420.0, 60.0)?;
                let y1 = y_of(&mut page, id)?;
                check(
                    &mut results,
                    (y1 - y0 - 60.0).abs() < 3.0,
                    format!("{id}: pressed unselected inside its fill and dragged, it moves in the same gesture (top {y0} → {y1})"),
                );
                pull(&mut page, x, 480.0, 60.0)?;
                let y2 = y_of(&mut page, id)?;
                check(
                    &mut results,
                    (y2 - y1 - 60.0).abs() < 3.0,
                    format!("{id}: selected, a drag inside its fill moves it again (top {y1} → {y2})"),
                );
            }
            load(&mut page, json!([tri, box_el]))?;
            sleep(400);
        }

        println!("\ncommand names on the chrome\n");
        let named = page.evaluate(
            r#"['undo','redo','help','export-pdf','save'].filter((c)=>!document.querySelector(`.ed-topbar [data-cmd="${c}"]`))"#,
        )?;
        check(
            &mut results,
            named.as_array().is_some_and(|items| items.is_empty()),
            format!("undo, redo, help, PDF and Save carry data-cmd ({named})"),
        );
        {
            let (x, y, _, _) = box_of(&mut page, "document.querySelector('.ed-stage-scale [data-el-id=\"box\"]')")?
                .ok_or_else(|| invalid("missing box node"))?;
            click_at_mods(&mut page, x + 50.0, y + 50.0, 0, "right", 2)?;
        }
        sleep(200);
        let menu_cmds = page.evaluate(
            r#"(()=>[...document.querySelectorAll('.ed-ctxmenu [data-cmd]')].map((x)=>x.dataset.cmd+'='+(x.querySelector('kbd')?.textContent??'')))()"#,
        )?;
        let cmds: Vec<String> = menu_cmds
            .as_array()
            .map(|items| {
                items
                    .iter()
                    .map(|v| v.as_str().unwrap_or("").to_string())
                    .collect()
            })
            .unwrap_or_default();
        check(
            &mut results,
            ["duplicate", "auto-layout", "delete"]
                .iter()
                .all(|cmd| cmds.iter().any(|m| m.starts_with(&format!("{cmd}=")))),
            format!("the element menu's rows name their commands ({})", cmds.join(" ")),
        );
        check(
            &mut results,
            cmds.iter()
                .find(|m| m.starts_with("auto-layout="))
                .is_some_and(|m| m.ends_with("⇧A")),
            "and show the command list's keys",
        );
        escape(&mut page)?;

        println!("\nthe ? sheet\n");
        click_selector(&mut page, ".ed-topbar [data-cmd=\"help\"]")?;
        sleep(200);
        let tool_rows = page.evaluate(
            r#"(()=>{const out=[];let tools=false;for(const el of document.querySelectorAll('.ed-keys-list > *')){if(el.classList.contains('ed-keys-group'))tools=el.textContent==='Tools';else if(tools)for(const ks of el.querySelectorAll('.ed-keys-keys'))out.push([...ks.querySelectorAll('kbd')].map((k)=>k.textContent).join(''))}return out.length?out:null})()"#,
        )?;
        let rows: Option<Vec<String>> = tool_rows.as_array().map(|items| {
            items
                .iter()
                .map(|v| v.as_str().unwrap_or("").to_string())
                .collect()
        });
        check(
            &mut results,
            rows.as_ref().is_some_and(|list| {
                ["V", "F", "R", "O", "L", "P", "T"]
                    .iter()
                    .all(|key| list.iter().any(|item| item == key))
            }),
            format!(
                "the Tools group lists the letters ({})",
                rows.as_ref()
                    .map(|list| list.join(" "))
                    .unwrap_or_else(|| "null".to_string())
            ),
        );
        errors.extend(exceptions(&mut page));
        check(
            &mut results,
            errors.is_empty(),
            if errors.is_empty() {
                "no page errors".to_string()
            } else {
                format!("no page errors: {}", errors.join(" | "))
            },
        );
        let _ = page.command("Page.close", json!({}));
        Ok(())
    })();
    drop(browser);
    outcome?;

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let total = results.len();
    let failed = total - passed;
    if machine {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "command":"test-slides-insert-tools-browser",
                "original_source_sha256":PIN,
                "checks":total,
                "passed":passed,
                "failed":failed
            }))
            .map_err(invalid)?
        );
    }
    println!("\n{passed}/{total} checks passed");
    if failed > 0 {
        return Err(invalid(format!(
            "{failed} slides insert-tools browser checks failed"
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_slides_insert_tools_pins_the_complete_original() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(handles("test-slides-insert-tools-browser"));
        assert!(!handles("test-slides-ux-canvas-browser"));
        assert_eq!(normalized_hash(&root.join(SOURCE)).unwrap(), PIN);
    }
}
