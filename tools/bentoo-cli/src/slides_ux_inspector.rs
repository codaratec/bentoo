// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The Bento authors
//! Native counterpart of the inspector-behaviour packaged editor rig.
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

const SOURCE: &str = "scripts/test-slides-ux-inspector-browser.mjs";
const PIN: &str = "9dfcb1318343730382053e5e81d06415532eb4b1cad90e716af02c61e46b0600";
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
            "slides inspector original source changed; review its complete body before updating the pin",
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

fn raw_key(page: &mut Page, name: &str, code: &str, vk: u32, modifiers: u32) -> io::Result<()> {
    page.command(
        "Input.dispatchKeyEvent",
        json!({
            "type":"rawKeyDown","key":name,"code":code,
            "windowsVirtualKeyCode":vk,"nativeVirtualKeyCode":vk,"modifiers":modifiers
        }),
    )?;
    page.command(
        "Input.dispatchKeyEvent",
        json!({
            "type":"keyUp","key":name,"code":code,
            "windowsVirtualKeyCode":vk,"nativeVirtualKeyCode":vk,"modifiers":0
        }),
    )?;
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

fn fill_expr(page: &mut Page, expression: &str, text: &str) -> io::Result<()> {
    let focused = page.evaluate(&format!(
        "(()=>{{const e={expression};if(!e)return false;e.scrollIntoView({{block:'center',inline:'nearest'}});e.focus();e.select?.();return true}})()"
    ))? == json!(true);
    if !focused {
        return Err(invalid(format!("missing input {expression}")));
    }
    type_text(page, text)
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

fn shape(id: &str, x: f64, extra: Value) -> Value {
    let mut value = json!({
        "id":id,"type":"shape","shape":"rect","x":x,"y":100,"w":200,"h":100,
        "rotation":0,"opacity":1,"fill":"#ff0000","stroke":"transparent",
        "strokeWidth":0,"radius":0
    });
    if let (Some(object), Some(extra)) = (value.as_object_mut(), extra.as_object()) {
        for (key, item) in extra {
            object.insert(key.clone(), item.clone());
        }
    }
    value
}

fn open(shell_url: &str, locale: &str, width: i64, els: Value) -> io::Result<(Browser, Page)> {
    let browser = Browser::launch()?;
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command("Page.bringToFront", json!({}))?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":width,"height":1000,"deviceScaleFactor":1,"mobile":false}),
    )?;
    let _ = page.command("Emulation.setLocaleOverride", json!({"locale": locale}));
    page.command(
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source":"try{localStorage.setItem('bento-slideshow-started','1');localStorage.setItem('bento-panel-tab','\"format\"')}catch(e){}"}),
    )?;
    page.set_mock_routes(vec![])?;
    let nav = page.command("Page.navigate", json!({"url": shell_url}))?;
    if !nav["errorText"].is_null() {
        return Err(invalid(format!("navigation failed: {}", nav["errorText"])));
    }
    page.wait("!!window.bento?.doc && !!document.querySelector('.ed-props .ed-tabs')")?;
    page.evaluate(&format!(
        "((els)=>{{const d=JSON.parse(JSON.stringify(window.bento.doc));d.slides=[{{id:'s1',background:'#ffffff',transition:'none',notes:'',elements:els}}];window.bento.loadDoc(JSON.stringify(d));return true}})({})",
        els
    ))?;
    sleep(300);
    Ok((browser, page))
}

fn close(browser: Browser, page: &mut Page) {
    let _ = page.command("Page.close", json!({}));
    drop(browser);
}

fn with_page(
    results: &mut Vec<(bool, String)>,
    shell_url: &str,
    locale: &str,
    width: i64,
    els: Value,
    body: impl FnOnce(&mut Page, &mut Vec<(bool, String)>) -> io::Result<()>,
) -> io::Result<()> {
    let (browser, mut page) = open(shell_url, locale, width, els)?;
    let outcome = body(&mut page, results);
    let _ = page.command("Page.close", json!({}));
    drop(browser);
    outcome
}

fn guarded(
    results: &mut Vec<(bool, String)>,
    body: impl FnOnce(&mut Vec<(bool, String)>) -> io::Result<()>,
) {
    if let Err(error) = body(results) {
        let text = error.to_string();
        let first = text.split('\n').next().unwrap_or("error").to_string();
        check(results, false, format!("threw: {first}"));
    }
}

fn select(page: &mut Page, ids: &[&str]) -> io::Result<()> {
    page.evaluate(&js(
        r#"((ids)=>{ids.forEach((id,i)=>document.querySelector(`.ed-layer[data-id="${id}"]`)?.dispatchEvent(new MouseEvent('click',{bubbles:true,shiftKey:i>0})));return true})(@@ids@@)"#,
        &[("ids", json!(ids))],
    ))?;
    sleep(250);
    Ok(())
}

fn el(page: &mut Page, id: &str) -> io::Result<Value> {
    page.evaluate(&js(
        "JSON.parse(JSON.stringify(window.bento.doc.slides[0].elements.find((e)=>e.id===@@id@@) ?? null))",
        &[("id", json!(id))],
    ))
}

fn undo(page: &mut Page) -> io::Result<()> {
    page.evaluate("window.bento.undo()")?;
    sleep(200);
    Ok(())
}

fn tools_clear(page: &mut Page) -> io::Result<Value> {
    page.evaluate(
        r#"(()=>{const host=document.querySelector('.ed-props').getBoundingClientRect();const tools=[...document.querySelectorAll('.ed-props .ed-layer-block .ed-toolbar .ed-tool')];const bad=tools.filter((b)=>{const r=b.getBoundingClientRect();const hit=document.elementFromPoint(r.left+r.width/2,r.top+r.height/2);return r.left<host.left||r.right>host.right||!(hit===b||b.contains(hit))});return {n:tools.length,bad:bad.map((b)=>b.getAttribute('aria-label'))}})()"#,
    )
}

fn field_expr(label: &str) -> String {
    format!(
        "([...document.querySelectorAll('.ed-props .ed-layer-block .ed-mini')].find((m)=>[...m.querySelectorAll(':scope > span')].some((s)=>s.textContent.trim()==={}))?.querySelector('input'))",
        json!(label)
    )
}

fn field_eval(page: &mut Page, label: &str, prop: &str) -> io::Result<Value> {
    page.evaluate(&format!("(({})?.{prop})", field_expr(label)))
}

fn field_value(page: &mut Page, label: &str) -> io::Result<String> {
    let value = page.evaluate(&format!("(({})?.value ?? '')", field_expr(label)))?;
    Ok(value.as_str().unwrap_or("").to_string())
}

fn field_attr(page: &mut Page, label: &str, attr: &str) -> io::Result<String> {
    let value = page.evaluate(&format!(
        "(({})?.getAttribute({}) ?? '')",
        field_expr(label),
        json!(attr)
    ))?;
    Ok(value.as_str().unwrap_or("").to_string())
}

fn visible_selector(page: &mut Page, selector: &str) -> io::Result<bool> {
    let value = page.evaluate(&format!(
        "(()=>{{const e=document.querySelector({});if(!e)return false;const r=e.getBoundingClientRect();const s=getComputedStyle(e);return r.width>0&&r.height>0&&s.visibility!=='hidden'&&s.display!=='none'}})()",
        json!(selector)
    ))?;
    Ok(value == json!(true))
}

fn ends_zero_alpha(color: &str) -> bool {
    let trimmed = color.trim_end();
    let Some(inner) = trimmed.strip_suffix(')') else {
        return false;
    };
    let Some(last) = inner.rsplit(',').next() else {
        return false;
    };
    last.trim()
        .parse::<f64>()
        .is_ok_and(|value| value == 0.0)
}

fn alpha(color: &str) -> f64 {
    if let Some(rest) = color.strip_prefix("rgba(") {
        if let Some(inner) = rest.strip_suffix(')') {
            if let Some(value) = inner.rsplit(',').next() {
                if let Ok(parsed) = value.trim().parse::<f64>() {
                    return parsed;
                }
            }
        }
    }
    if let Some(hex) = color.strip_prefix('#') {
        if hex.len() == 8 && hex.chars().all(|c| c.is_ascii_hexdigit()) {
            return i64::from_str_radix(&hex[6..], 16).unwrap_or(255) as f64 / 255.0;
        }
    }
    1.0
}

fn truthy(value: Option<&Value>) -> bool {
    match value {
        None => false,
        Some(Value::Null) => false,
        Some(Value::Bool(flag)) => *flag,
        Some(Value::String(text)) => !text.is_empty(),
        Some(Value::Number(number)) => number.as_f64().is_some_and(|n| n != 0.0),
        Some(_) => true,
    }
}

pub fn handles(command: &str) -> bool {
    command == "test-slides-ux-inspector-browser"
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

    println!("\n1. the arrange toolbars\n");
    for (locale, width) in [("en-US", 1440i64), ("en-US", 1280), ("de-DE", 1280), ("pt-BR", 1280)] {
        let (browser, mut page) = open(
            &shell_url,
            locale,
            width,
            json!([
                shape("a", 100.0, json!({})),
                shape("b", 500.0, json!({})),
                shape("c", 900.0, json!({"fill":"#00ff00"}))
            ]),
        )?;
        for ids in [vec!["a"], vec!["a", "b"], vec!["a", "b", "c"]] {
            select(&mut page, &ids)?;
            let r = tools_clear(&mut page)?;
            let n = r["n"].as_u64().unwrap_or(0);
            let bad: Vec<String> = r["bad"]
                .as_array()
                .map(|items| {
                    items
                        .iter()
                        .map(|v| v.as_str().unwrap_or("?").to_string())
                        .collect()
                })
                .unwrap_or_default();
            check(
                &mut results,
                n > 0 && bad.is_empty(),
                format!(
                    "[{locale} {width}] {} selected: all {n} tools clickable{}",
                    ids.len(),
                    if bad.is_empty() {
                        String::new()
                    } else {
                        format!(" — covered or out: {}", bad.join(", "))
                    }
                ),
            );
        }
        close(browser, &mut page);
    }

    println!("\n1b. arrange keys and a turned element\n");
    guarded(&mut results, |results| {
        with_page(
            results,
            &shell_url,
            "en-US",
            1440,
            json!([
                shape("a", 100.0, json!({})),
                shape("b", 500.0, json!({"y":300})),
                shape("c", 1000.0, json!({"y":500})),
                shape("r", 600.0, json!({"y":700,"rotation":90}))
            ]),
            |page, results| {
                select(page, &["a", "b", "c"])?;
                mouse(page, "mouseMoved", 700.0, 950.0, "none", 0, 0, 1)?;
                raw_key(page, "a", "KeyA", 65, 1)?;
                sleep(200);
                let bx = el(page, "b")?["x"].as_f64().unwrap_or(f64::NAN);
                let cx = el(page, "c")?["x"].as_f64().unwrap_or(f64::NAN);
                check(
                    results,
                    bx == 100.0 && cx == 100.0,
                    format!("⌥A aligns the selection left (b {bx}, c {cx})"),
                );
                undo(page)?;
                raw_key(page, "h", "KeyH", 72, 3)?;
                sleep(200);
                let bx = el(page, "b")?["x"].as_f64().unwrap_or(f64::NAN);
                check(
                    results,
                    (bx - 550.0).abs() < 0.5,
                    format!("⌃⌥H spaces them evenly across (b at {bx}, expected 550)"),
                );
                undo(page)?;
                let tip = page.evaluate(
                    r#"document.querySelector('.ed-props .ed-toolbar .ed-tool[aria-label="Align left"]')?.getAttribute('title') ?? ''"#,
                )?;
                let tip = tip.as_str().unwrap_or("").to_string();
                check(
                    results,
                    tip.contains("⌥A"),
                    format!("the Align left tooltip names its key ({tip})"),
                );
                select(page, &["a", "r"])?;
                click_selector(
                    page,
                    r#".ed-props .ed-toolbar .ed-tool[aria-label="Align left"]"#,
                )?;
                sleep(200);
                let r = el(page, "r")?;
                let rx = r["x"].as_f64().unwrap_or(f64::NAN);
                let rw = r["w"].as_f64().unwrap_or(0.0);
                let rh = r["h"].as_f64().unwrap_or(0.0);
                let edge = rx + rw / 2.0 - rh / 2.0;
                check(
                    results,
                    (edge - 100.0).abs() < 0.5,
                    format!("a turned element aligns by the box it covers (left edge {edge})"),
                );
                let active = page.evaluate("document.activeElement?.getAttribute('aria-label')")?;
                check(
                    results,
                    active == json!("Align left"),
                    "7. focus stays on the toolbar button after its action rebuilt the panel",
                );
                Ok(())
            },
        )
    });

    println!("\n2. several shapes: Fill, Stroke, Shadow\n");
    guarded(&mut results, |results| {
        with_page(
            results,
            &shell_url,
            "en-US",
            1440,
            json!([
                shape("a", 100.0, json!({})),
                shape("b", 500.0, json!({"fill":"#0000ff"})),
                shape("c", 900.0, json!({}))
            ]),
            |page, results| {
                select(page, &["a", "b", "c"])?;
                let counts = page.evaluate(
                    r#"(()=>{const fill=document.querySelector('.ed-props .ed-section[data-key="Fill"] + .ed-section-body');return {fill:fill?1:0,stroke:document.querySelectorAll('.ed-props .ed-section[data-key="Stroke"]').length,shadow:document.querySelectorAll('.ed-props .ed-section[data-key="Shadow"]').length}})()"#,
                )?;
                check(
                    results,
                    counts["fill"] == json!(1)
                        && counts["stroke"] == json!(1)
                        && counts["shadow"] == json!(1),
                    "a three-shape selection shows Fill, Stroke and Shadow",
                );
                let hex_state = page.evaluate(
                    r#"(()=>{const fill=document.querySelector('.ed-props .ed-section[data-key="Fill"] + .ed-section-body');const hex=fill?.querySelector('.ed-color-hex');return {n:hex?1:0,v:hex?.value??null,p:hex?.getAttribute('placeholder')??null}})()"#,
                )?;
                check(
                    results,
                    hex_state["n"] == json!(1)
                        && hex_state["v"] == json!("")
                        && hex_state["p"] == json!("Mixed"),
                    "fills they disagree on read Mixed",
                );
                let hex_sel = r#"document.querySelector('.ed-props .ed-section[data-key="Fill"] + .ed-section-body .ed-color-hex')"#;
                fill_expr(page, hex_sel, "00ff00")?;
                enter(page)?;
                sleep(250);
                let good = page.evaluate(
                    r#"(()=>{const f=(id)=>window.bento.doc.slides[0].elements.find((e)=>e.id===id)?.fill;return ['a','b','c'].every((id)=>{const v=f(id);return v==='rgba(0, 255, 0, 1)'||v==='#00ff00'})})()"#,
                )?;
                let b_fill = el(page, "b")?["fill"].clone();
                check(
                    results,
                    good == json!(true),
                    format!("one typed colour sets all three ({b_fill})"),
                );
                undo(page)?;
                check(
                    results,
                    el(page, "a")?["fill"] == json!("#ff0000")
                        && el(page, "b")?["fill"] == json!("#0000ff"),
                    "one undo takes all three back",
                );
                page.evaluate("document.activeElement?.blur()")?;
                click_selector(
                    page,
                    r#".ed-props .ed-section[data-key="Shadow"] .ed-sec-act"#,
                )?;
                sleep(250);
                let shadows = page.evaluate(
                    r#"(()=>['a','b','c'].every((id)=>!!window.bento.doc.slides[0].elements.find((e)=>e.id===id)?.shadow))()"#,
                )?;
                check(
                    results,
                    shadows == json!(true),
                    "+ on Shadow gives all three a shadow",
                );
                let focus = page.evaluate(
                    r#"!!document.activeElement?.closest('.ed-props .ed-section[data-key="Shadow"] + .ed-section-body, .ed-props .ed-section[data-key="Shadow"]')"#,
                )?;
                check(
                    results,
                    focus == json!(true),
                    "7. after + Add shadow, focus is in the Shadow section, not on <body>",
                );
                Ok(())
            },
        )
    });

    println!("\n3. a frame and its children\n");
    guarded(&mut results, |results| {
        let frame = shape(
            "F",
            100.0,
            json!({"w":432,"h":132,"fill":"#eeeeee","layout":{"dir":"row","gap":16,"pad":[16,16,16,16],"hug":true}}),
        );
        let inner = shape(
            "G",
            116.0,
            json!({"y":116,"w":200,"h":100,"fill":"#dddddd","parentId":"F","layout":{"dir":"col","gap":8,"pad":[8,8,8,8],"hug":true}}),
        );
        let leaf = shape("k", 332.0, json!({"y":116,"parentId":"F"}));
        with_page(
            results,
            &shell_url,
            "en-US",
            1440,
            json!([frame, inner, leaf, shape("z", 1000.0, json!({"y":500}))]),
            |page, results| {
                sleep(300);
                select(page, &["k"])?;
                let align = page.evaluate(
                    r#"document.querySelectorAll('.ed-props .ed-toolbar[aria-label="Align"], .ed-props .ed-toolbar .ed-tool[aria-label="Align left"]').length"#,
                )?;
                check(
                    results,
                    align == json!(0),
                    "a frame's child offers no align",
                );
                check(
                    results,
                    field_eval(page, "X", "readOnly")? == json!(true),
                    "its X is read-only (the frame places it)",
                );
                select(page, &["G"])?;
                let resizing = page.evaluate(
                    r#"(()=>{const rows=[...document.querySelectorAll('.ed-props .ed-row:has([data-axis])')];const first=rows[0];return {n:rows.length,hug:document.querySelectorAll('.ed-props .ed-row:has([data-axis]) [data-value="hug"]').length,under:!!first?.parentElement?.classList.contains('ed-layer-block')&&!document.querySelector('.ed-props .ed-section[data-key="Resizing"]')}})()"#,
                )?;
                check(
                    results,
                    resizing["n"] == json!(2)
                        && resizing["hug"] == json!(2)
                        && resizing["under"] == json!(true),
                    "a nested frame shows its sizing right under W/H, with Hug on both axes",
                );
                let fill_disabled = page.evaluate(
                    r#"(()=>{const fw=document.querySelector('.ed-props .ed-row:has([data-axis]) [data-value="fill"]');return !!fw&&fw.disabled})()"#,
                )?;
                check(
                    results,
                    fill_disabled == json!(true),
                    "Fill is refused where the parent hugs",
                );
                let tips = page.evaluate(
                    r#"(()=>[...document.querySelectorAll('.ed-props .ed-row:has([data-axis])')].map((r)=>r.title))()"#,
                )?;
                let tips_vec: Vec<String> = tips
                    .as_array()
                    .map(|items| {
                        items
                            .iter()
                            .map(|v| v.as_str().unwrap_or("").to_string())
                            .collect()
                    })
                    .unwrap_or_default();
                check(
                    results,
                    tips_vec.len() == 2
                        && tips_vec.iter().all(|t| {
                            let lower = t.to_lowercase();
                            lower.contains("frame") && !lower.contains("slide")
                        }),
                    format!("the sizing rows' hints are about the frame ({})", tips_vec.join(" | ")),
                );
                let labels = page.evaluate(
                    r#"(()=>[...document.querySelectorAll('.ed-props .ed-tabs [role=tab]')].map((t)=>t.getAttribute('aria-label')||t.textContent.trim()))()"#,
                )?;
                let labels = labels.as_array().cloned().unwrap_or_default();
                let mut shown: Vec<String> = Vec::new();
                for (index, label) in labels.iter().enumerate() {
                    click_expr(
                        page,
                        &format!("document.querySelectorAll('.ed-props .ed-tabs [role=tab]')[{index}]"),
                        4000,
                    )?;
                    sleep(100);
                    let visible = page.evaluate(
                        r#"[...document.querySelectorAll('.ed-props .ed-row:has([data-axis])')].filter((r)=>r.offsetParent).length"#,
                    )?;
                    shown.push(format!("{}:{}", label.as_str().unwrap_or(""), visible));
                }
                click_expr(
                    page,
                    "document.querySelectorAll('.ed-props .ed-tabs [role=tab]')[0]",
                    4000,
                )?;
                sleep(100);
                check(
                    results,
                    shown.join(",") == "Format:2,Animate:0,Interact:0",
                    format!("the sizing rows show on Format only ({})", shown.join(", ")),
                );
                let auto_count = page.evaluate(
                    r#"document.querySelectorAll('.ed-props .ed-section[data-key="Auto layout"]').length"#,
                )?;
                check(
                    results,
                    auto_count == json!(1),
                    "…and its own Auto layout below",
                );
                select(page, &["F"])?;
                let before = el(page, "F")?["w"].as_f64().unwrap_or(f64::NAN);
                fill_expr(
                    page,
                    r#"document.querySelector('.ed-props .ed-section[data-key="Auto layout"] + .ed-section-body input[aria-label="Gap"]')"#,
                    "40",
                )?;
                enter(page)?;
                page.evaluate("document.activeElement?.blur()")?;
                sleep(300);
                let w_text = field_value(page, "W")?;
                let fw = el(page, "F")?["w"].as_f64().unwrap_or(f64::NAN);
                let w_num = w_text.trim().parse::<f64>().unwrap_or(f64::NAN);
                check(
                    results,
                    fw == before + 24.0 && w_num == fw,
                    format!("W follows the layout at once (field {w_text}, frame {before} → {fw})"),
                );
                Ok(())
            },
        )
    });

    println!("\n4. number fields\n");
    guarded(&mut results, |results| {
        with_page(
            results,
            &shell_url,
            "en-US",
            1440,
            json!([shape("a", 100.0, json!({}))]),
            |page, results| {
                select(page, &["a"])?;
                fill_expr(page, &field_expr("X"), "abc")?;
                enter(page)?;
                sleep(150);
                let why = page.evaluate("document.querySelector('.ed-num-why')?.textContent ?? ''")?;
                let why = why.as_str().unwrap_or("").to_string();
                let x_val = field_value(page, "X")?;
                let invalid = field_attr(page, "X", "aria-invalid")?;
                check(
                    results,
                    x_val == "100"
                        && why.contains("isn\u{2019}t a number")
                        && invalid == "true",
                    format!("\"abc\" is refused, with a reason ({why})"),
                );
                fill_expr(page, &field_expr("X"), "999")?;
                escape(page)?;
                sleep(150);
                let left = page.evaluate("!document.activeElement?.closest('.ed-props')")?;
                check(
                    results,
                    el(page, "a")?["x"] == json!(100) && left == json!(true),
                    "Esc puts the value back and leaves the field",
                );
                fill_expr(page, &field_expr("X"), "300")?;
                enter(page)?;
                sleep(250);
                check(
                    results,
                    el(page, "a")?["x"] == json!(300),
                    "Enter commits",
                );
                fill_expr(page, &field_expr("X"), "77")?;
                raw_key(page, "z", "KeyZ", 90, 4)?;
                sleep(250);
                let ax = el(page, "a")?["x"].clone();
                check(
                    results,
                    ax == json!(100),
                    format!("⌘Z in the field is the document's undo (x {ax})"),
                );
                fill_expr(page, &field_expr("W"), "1,000")?;
                enter(page)?;
                sleep(250);
                let aw = el(page, "a")?["w"].clone();
                check(
                    results,
                    aw == json!(1000),
                    format!("\"1,000\" is a thousand in English ({aw})"),
                );
                Ok(())
            },
        )
    });

    println!("\n5. the colour popover and row\n");
    guarded(&mut results, |results| {
        with_page(
            results,
            &shell_url,
            "en-US",
            1440,
            json!([
                shape("a", 100.0, json!({"fill":"rgba(255, 0, 0, 0)"})),
                shape("g", 500.0, json!({"fillGradient":{"angle":90,"stops":[{"at":0,"color":"#ff0000"},{"at":1,"color":"#0000ff"}]}}))
            ]),
            |page, results| {
                select(page, &["g"])?;
                let segs = page.evaluate(
                    r#"document.querySelectorAll('.ed-props .ed-seg[aria-label="Fill style"]').length"#,
                )?;
                check(
                    results,
                    segs == json!(0),
                    "the fill row carries no second Solid | Linear | Radial",
                );
                select(page, &["a"])?;
                let body = page.evaluate(
                    r#"(()=>{const body=document.querySelector('.ed-props .ed-section[data-key="Fill"] + .ed-section-body');const hex=body?.querySelector('.ed-color-hex');const sw=body?.querySelector('input[type=color]');return {p:hex?.getAttribute('placeholder')??null,v:hex?.value??null,name:!!sw?.getAttribute('aria-label')}})()"#,
                )?;
                check(
                    results,
                    body["p"] == json!("None") && body["v"] == json!(""),
                    "a transparent fill reads None",
                );
                check(
                    results,
                    body["name"] == json!(true),
                    "the swatch has an accessible name",
                );
                click_selector(
                    page,
                    r#".ed-props .ed-section[data-key="Fill"] .ed-sec-cat"#,
                )?;
                click_selector(page, ".ed-tokpick-opt")?;
                sleep(250);
                let a = el(page, "a")?;
                let f = a["fill"].as_str().unwrap_or("").to_string();
                let bound = truthy(a.pointer("/themeRefs/fill"));
                check(
                    results,
                    !ends_zero_alpha(&f) && bound,
                    format!("a theme colour picked onto a 0% fill is opaque ({f})"),
                );
                Ok(())
            },
        )
    });
    guarded(&mut results, |results| {
        let clear = |id: &str, x: f64| {
            shape(
                id,
                x,
                json!({"fill":"transparent","layout":{"dir":"row","gap":16,"pad":[16,16,16,16]}}),
            )
        };
        with_page(
            results,
            &shell_url,
            "en-US",
            1440,
            json!([
                clear("a", 100.0),
                clear("b", 500.0),
                clear("c", 900.0),
                shape("z", 100.0, json!({"y":400,"fill":"rgba(255, 0, 0, 0)"}))
            ]),
            |page, results| {
                let hex_sel = r#"document.querySelector('.ed-props .ed-section[data-key="Fill"] + .ed-section-body .ed-color-hex')"#;
                let fills = |page: &mut Page| -> io::Result<Vec<String>> {
                    let mut out = Vec::new();
                    for id in ["a", "b", "c"] {
                        out.push(el(page, id)?["fill"].as_str().unwrap_or("").to_string());
                    }
                    Ok(out)
                };
                select(page, &["a", "b", "c"])?;
                fill_expr(page, hex_sel, "0000ff")?;
                enter(page)?;
                sleep(250);
                let b_fill = el(page, "b")?["fill"].clone();
                check(
                    results,
                    fills(page)?.iter().all(|color| alpha(color) == 1.0),
                    format!("several frames with no fill: one typed hex comes in at 100% on all ({b_fill})"),
                );
                undo(page)?;
                select(page, &["a", "b", "c"])?;
                fill_expr(page, hex_sel, "0000ff80")?;
                enter(page)?;
                sleep(250);
                let b_fill = el(page, "b")?["fill"].clone();
                check(
                    results,
                    fills(page)?.iter().all(|color| (alpha(color) - 0.5).abs() < 0.01),
                    format!("…unless the typing carries its own alpha ({b_fill})"),
                );
                undo(page)?;
                select(page, &["z"])?;
                fill_expr(page, hex_sel, "00ff00")?;
                enter(page)?;
                sleep(250);
                let zf = el(page, "z")?["fill"].as_str().unwrap_or("").to_string();
                check(
                    results,
                    alpha(&zf) == 0.0,
                    format!("a fill set to 0% keeps its 0% when a hex is typed ({zf})"),
                );
                Ok(())
            },
        )
    });

    println!("\n6. a paint layer row\n");
    guarded(&mut results, |results| {
        let st = shape(
            "s",
            100.0,
            json!({"fills":[{"color":"#ff0000"},{"color":"#00ff00","blend":"multiply"}],"fill":"#00ff00"}),
        );
        with_page(
            results,
            &shell_url,
            "en-US",
            1024,
            json!([st]),
            |page, results| {
                select(page, &["s"])?;
                let fit = page.evaluate(
                    r#"(()=>{const r=document.querySelector('.ed-props .ed-paintlayer');if(!r)return false;const host=document.querySelector('.ed-props').getBoundingClientRect();const hex=r.querySelector('.ed-color-hex')?.getBoundingClientRect();return [...r.querySelectorAll('*')].every((n)=>{const b=n.getBoundingClientRect();return !b.width||(b.left>=host.left-0.5&&b.right<=host.right+0.5)})&&(hex?.width??0)>=40})()"#,
                )?;
                check(
                    results,
                    fit == json!(true),
                    "at 1024 wide the row stays in the panel and the hex has room",
                );
                let row_state = page.evaluate(
                    r#"(()=>{const r=document.querySelector('.ed-props .ed-paintlayer');if(!r)return {eye:0,remove:0,blend:true};const blend=document.querySelector('.ed-props .ed-layer-blend');const b=blend?.getBoundingClientRect();return {eye:r.querySelectorAll('.ed-paint-eye').length,remove:r.querySelectorAll('.ed-paint-remove').length,blend:!!blend&&b.width>0&&b.height>0&&getComputedStyle(blend).visibility!=='hidden'}})()"#,
                )?;
                check(
                    results,
                    row_state["eye"] == json!(1)
                        && row_state["remove"] == json!(1)
                        && row_state["blend"] == json!(false),
                    "the row is Figma's paint · 👁 · −, its blend kept out of the way",
                );
                let rect = page.evaluate(
                    r#"(()=>{const r=document.querySelector('.ed-props .ed-paintlayer');if(!r)return null;const b=r.getBoundingClientRect();return {x:b.x,y:b.y}})()"#,
                )?;
                let rx = rect["x"].as_f64().unwrap_or(0.0) + 4.0;
                let ry = rect["y"].as_f64().unwrap_or(0.0) + 13.0;
                mouse(page, "mouseMoved", rx, ry, "none", 0, 0, 1)?;
                mouse(page, "mousePressed", rx, ry, "right", 2, 0, 1)?;
                mouse(page, "mouseReleased", rx, ry, "right", 0, 0, 1)?;
                sleep(150);
                check(
                    results,
                    visible_selector(page, ".ed-props .ed-layer-blend")?,
                    "a right-click on the row shows the blend",
                );
                Ok(())
            },
        )
    });
    guarded(&mut results, |results| {
        let st = shape(
            "s",
            100.0,
            json!({"fills":[{"color":"#ff0000"},{"color":"#00ff00","blend":"multiply"}],"fill":"#00ff00"}),
        );
        with_page(
            results,
            &shell_url,
            "en-US",
            1440,
            json!([st, shape("t", 500.0, json!({}))]),
            |page, results| {
                select(page, &["s", "t"])?;
                let note = page.evaluate(
                    r#"(()=>{const e=document.querySelector('.ed-props .ed-section[data-key="Fill"] + .ed-section-body .ed-fill-differ');if(!e)return null;const r=e.getBoundingClientRect();return {visible:r.width>0&&r.height>0&&getComputedStyle(e).visibility!=='hidden',text:e.textContent,shared:document.querySelectorAll('.ed-props [data-shared="fill"]').length}})()"#,
                )?;
                check(
                    results,
                    note["visible"] == json!(true)
                        && note["text"] == json!("Each has its own fill layers — select one to edit")
                        && note["shared"] == json!(0),
                    "differing fill stacks: the Fill header stays, with \"Each has its own fill layers — select one to edit\" and no shared field",
                );
                Ok(())
            },
        )
    });

    println!("\n7. keyboard\n");
    guarded(&mut results, |results| {
        let frame = shape(
            "F",
            100.0,
            json!({"w":432,"h":132,"layout":{"dir":"row","gap":16,"pad":[16,16,16,16]}}),
        );
        with_page(
            results,
            &shell_url,
            "en-US",
            1440,
            json!([frame]),
            |page, results| {
                select(page, &["F"])?;
                page.evaluate(
                    r#"(()=>{document.querySelector('.ed-props .ed-section[data-key="Auto layout"]')?.focus();return true})()"#,
                )?;
                let head = page.evaluate(
                    r#"(()=>{const h=document.querySelector('.ed-props .ed-section[data-key="Auto layout"]');return {on:document.activeElement===h,expanded:h?.getAttribute('aria-expanded')}})()"#,
                )?;
                check(
                    results,
                    head["on"] == json!(true) && head["expanded"] == json!("true"),
                    "a section header takes focus and says it is open",
                );
                enter(page)?;
                sleep(250);
                let expanded = page.evaluate(
                    r#"document.querySelector('.ed-props .ed-section[data-key="Auto layout"]')?.getAttribute('aria-expanded')"#,
                )?;
                check(results, expanded == json!("false"), "Enter folds it");
                enter(page)?;
                sleep(250);
                let cells = page.evaluate(
                    r#"(()=>{const bs=[...document.querySelectorAll('.ed-props .ed-align-matrix button')];return {n:bs.length,tab:bs.filter((b)=>b.tabIndex===0).length}})()"#,
                )?;
                check(
                    results,
                    cells["n"] == json!(9) && cells["tab"] == json!(1),
                    "the alignment box is one tab stop",
                );
                page.evaluate(
                    r#"(()=>{document.querySelector('.ed-props .ed-align-matrix button')?.focus();return true})()"#,
                )?;
                raw_key(page, "ArrowDown", "ArrowDown", 40, 0)?;
                sleep(250);
                let active = page.evaluate("document.activeElement?.getAttribute('aria-label')")?;
                check(
                    results,
                    active == json!("Left"),
                    format!("↓ moves a whole row (now {})", active.as_str().unwrap_or("null")),
                );
                let errors = exceptions(page);
                check(
                    results,
                    errors.is_empty(),
                    if errors.is_empty() {
                        "no page errors".to_string()
                    } else {
                        format!("no page errors: {}", errors.join(" | "))
                    },
                );
                Ok(())
            },
        )
    });
    guarded(&mut results, |results| {
        with_page(
            results,
            &shell_url,
            "en-US",
            1440,
            json!([shape("c", 100.0, json!({}))]),
            |page, results| {
                select(page, &["c"])?;
                click_selector(
                    page,
                    r#".ed-props .ed-section[data-key="Fill"] button[aria-label="Add fill layer"]"#,
                )?;
                sleep(250);
                let on_plus = page.evaluate("document.activeElement?.getAttribute('aria-label')")?;
                raw_key(page, "ArrowRight", "ArrowRight", 39, 0)?;
                sleep(250);
                let x1 = el(page, "c")?["x"].as_f64().unwrap_or(f64::NAN);
                check(
                    results,
                    on_plus == json!("Add fill layer") && x1 == 101.0,
                    format!(
                        "→ on a section's + (focus on \"{}\") still nudges the card (x {x1})",
                        on_plus.as_str().unwrap_or("null")
                    ),
                );
                click_selector(
                    page,
                    r#".ed-props .ed-section[data-key="Shadow"] button[aria-label="Add shadow"]"#,
                )?;
                sleep(250);
                let shadow0 = el(page, "c")?["shadow"].clone();
                raw_key(page, "ArrowRight", "ArrowRight", 39, 0)?;
                sleep(250);
                let c = el(page, "c")?;
                let shadow_changed = c["shadow"] != shadow0;
                let in_props = page.evaluate("!!document.activeElement?.closest('.ed-props')")?;
                check(
                    results,
                    c["x"].as_f64() == Some(x1) && shadow_changed && in_props == json!(true),
                    "→ on a new shadow's chip moves to the next preset and leaves the card where it is",
                );
                Ok(())
            },
        )
    });

    println!("\n8. the Stroke line\n");
    for (locale, width) in [("en-US", 1280i64), ("en-US", 1440), ("de-DE", 1280), ("de-DE", 1440)] {
        guarded(&mut results, |results| {
            with_page(
                results,
                &shell_url,
                locale,
                width,
                json!([shape("s", 100.0, json!({"stroke":"#000000","strokeWidth":2}))]),
                |page, results| {
                    select(page, &["s"])?;
                    let gap = page.evaluate(
                        r#"(()=>{const seg=document.querySelector('.ed-props .ed-stroke-line > .ed-seg')?.getBoundingClientRect();const weight=document.querySelector('.ed-props .ed-stroke-line > :last-child')?.getBoundingClientRect();const whole=[...document.querySelectorAll('.ed-props .ed-stroke-line > .ed-seg button')].every((b)=>b.getBoundingClientRect().width>=b.querySelector('svg').getBoundingClientRect().width+4);return seg&&weight&&whole?weight.left-seg.right:null})()"#,
                    )?;
                    let gap_num = gap.as_f64();
                    check(
                        results,
                        matches!(gap_num, Some(value) if value >= 0.0),
                        format!(
                            "{locale} at {width}: Position ends before Weight begins, its glyphs whole (gap {:.1}px)",
                            gap_num.unwrap_or(f64::NAN)
                        ),
                    );
                    Ok(())
                },
            )
        });
    }

    println!("\n9. the ⠿ on a gradient fill\n");
    guarded(&mut results, |results| {
        let grad = shape(
            "g",
            100.0,
            json!({"fillGradient":{"angle":90,"stops":[{"at":0,"color":"#ff0000"},{"at":1,"color":"#0000ff"}]}}),
        );
        with_page(
            results,
            &shell_url,
            "en-US",
            1440,
            json!([grad, shape("s", 400.0, json!({}))]),
            |page, results| {
                select(page, &["g"])?;
                let g = page.evaluate(
                    r#"(()=>{const c=document.querySelector('.ed-props .ed-section[data-key="Fill"] .ed-sec-cat');return {off:!!c?.disabled,tip:c?.getAttribute('title')??''}})()"#,
                )?;
                select(page, &["s"])?;
                let solid = page.evaluate(
                    r#"(()=>{const c=document.querySelector('.ed-props .ed-section[data-key="Fill"] .ed-sec-cat');return !!c&&!c.disabled})()"#,
                )?;
                let tip = g["tip"].as_str().unwrap_or("");
                check(
                    results,
                    g["off"] == json!(true)
                        && tip.to_lowercase().contains("gradient")
                        && solid == json!(true),
                    format!("a gradient fill's ⠿ is off and says why; a solid fill's works ({tip})"),
                );
                Ok(())
            },
        )
    });

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let total = results.len();
    let failed = total - passed;
    if machine {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "command":"test-slides-ux-inspector-browser",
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
            "{failed} slides inspector browser checks failed"
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_slides_ux_inspector_pins_the_complete_original() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(handles("test-slides-ux-inspector-browser"));
        assert!(!handles("test-slides-components-browser"));
        assert_eq!(normalized_hash(&root.join(SOURCE)).unwrap(), PIN);
    }
}
