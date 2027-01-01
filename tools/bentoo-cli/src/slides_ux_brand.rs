// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The Bento authors
//! Native counterpart of the on-brand tokens and components browser rig.
//! The original wrapper is pinned; the packaged slides editor is driven over
//! CDP, without Playwright, Node or a JavaScript host process.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::Path,
    thread,
    time::{Duration, Instant},
};

const SOURCE: &str = "scripts/test-slides-ux-brand-browser.mjs";
const PIN: &str = "a1cf293e093a4104c7142a447ccd89715c0e8b921589b6660c6d5eb9596b548c";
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
            "slides ux brand original source changed; review its complete body before updating the pin",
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

fn mouse(
    page: &mut Page,
    kind: &str,
    x: f64,
    y: f64,
    button: &str,
    buttons: i32,
) -> io::Result<()> {
    page.command(
        "Input.dispatchMouseEvent",
        json!({
            "type":kind,"x":x,"y":y,"button":button,"buttons":buttons,
            "clickCount":1,"pointerType":"mouse"
        }),
    )?;
    Ok(())
}

fn click_at(page: &mut Page, x: f64, y: f64) -> io::Result<()> {
    mouse(page, "mouseMoved", x, y, "none", 0)?;
    mouse(page, "mousePressed", x, y, "left", 1)?;
    mouse(page, "mouseReleased", x, y, "left", 1)?;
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

fn click_if_present(page: &mut Page, expression: &str, millis: u64) -> bool {
    let until = Instant::now() + Duration::from_millis(millis);
    loop {
        if let Ok(Some((x, y))) = center(page, expression) {
            if click_at(page, x, y).is_ok() {
                return true;
            }
        }
        if Instant::now() >= until {
            return false;
        }
        sleep(50);
    }
}



fn try_fill(page: &mut Page, selector: &str, value: &str, millis: u64) -> bool {
    let expression = format!(
        "(()=>{{const e=document.querySelector({});if(!e)return false;const r=e.getBoundingClientRect();if(!r.width||!r.height)return false;e.scrollIntoView({{block:'center',inline:'nearest'}});e.focus();e.select?.();return true}})()",
        json!(selector)
    );
    let until = Instant::now() + Duration::from_millis(millis);
    loop {
        if let Ok(found) = page.evaluate(&expression) {
            if found == true {
                return type_text(page, value).is_ok();
            }
        }
        if Instant::now() >= until {
            return false;
        }
        sleep(50);
    }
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

fn char_key(
    page: &mut Page,
    name: &str,
    code: &str,
    vk: u32,
    modifiers: u32,
    text: &str,
) -> io::Result<()> {
    page.command(
        "Input.dispatchKeyEvent",
        json!({
            "type":"keyDown","key":name,"code":code,
            "windowsVirtualKeyCode":vk,"nativeVirtualKeyCode":vk,"modifiers":modifiers,
            "text":text,"unmodifiedText":text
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
    char_key(page, "Enter", "Enter", 13, 0, "\r")
}

fn escape(page: &mut Page) -> io::Result<()> {
    raw_key(page, "Escape", "Escape", 27, 0)
}

fn type_text(page: &mut Page, text: &str) -> io::Result<()> {
    page.command("Input.insertText", json!({"text": text}))?;
    Ok(())
}

#[derive(Default)]
struct Events {
    errors: Vec<String>,
    dialogs: usize,
}

fn drain(page: &mut Page, events: &mut Events) {
    for event in page.take_events() {
        match event["method"].as_str() {
            Some("Runtime.exceptionThrown") => {
                let details = &event["params"]["exceptionDetails"];
                events.errors.push(
                    details["exception"]["description"]
                        .as_str()
                        .or_else(|| details["text"].as_str())
                        .unwrap_or("page error")
                        .split('\n')
                        .next()
                        .unwrap_or("page error")
                        .to_string(),
                );
            }
            Some("Page.javascriptDialogOpening") => events.dialogs += 1,
            _ => {}
        }
    }
}

fn shape(id: &str, x: f64, extra: Value) -> Value {
    let mut value = json!({
        "id":id,"type":"shape","shape":"rect","x":x,"y":100,"w":200,"h":120,
        "rotation":0,"opacity":1,"fill":"#123456","stroke":"transparent",
        "strokeWidth":0,"radius":0
    });
    if let (Some(object), Some(extra)) = (value.as_object_mut(), extra.as_object()) {
        for (key, item) in extra {
            object.insert(key.clone(), item.clone());
        }
    }
    value
}

fn text(id: &str, x: f64, html: &str) -> Value {
    json!({
        "id":id,"type":"text","x":x,"y":300,"w":200,"h":60,"rotation":0,"opacity":1,
        "html":html,"fontSize":24,"fontFamily":"Inter","fontWeight":400,
        "color":"#111111","align":"left","valign":"top","lineHeight":1.2
    })
}

fn slides_fixture() -> Value {
    json!([
        {"id":"s1","background":"#ffffff","transition":"none","notes":"","elements":[
            shape("a", 100.0, json!({})),
            shape("b", 400.0, json!({"fill":"#ff0000"})),
            text("t1", 700.0, "Hello")
        ]},
        {"id":"s2","background":"#123456","transition":"none","notes":"","elements":[
            shape("c", 100.0, json!({}))
        ]}
    ])
}

fn tokens_fixture() -> Value {
    json!({
        "modes":["default","Dark"],"mode":"default",
        "set":{
            "color.brand":{"type":"color","values":{"default":"#ff9900","Dark":"#3355ff"}},
            "space.md":{"type":"number","values":{"default":16,"Dark":16}}
        }
    })
}

fn boot(shell_url: &str) -> io::Result<(Browser, Page)> {
    let browser = Browser::launch()?;
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command("Page.bringToFront", json!({}))?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1440,"height":1000,"deviceScaleFactor":1,"mobile":false}),
    )?;
    page.command(
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source":"try{localStorage.setItem('bento-slideshow-started','1');localStorage.setItem('bento-side-view','tokens')}catch(e){}"}),
    )?;
    page.set_accept_dialogs(true);
    page.set_mock_routes(vec![])?;
    let nav = page.command("Page.navigate", json!({"url": shell_url}))?;
    if !nav["errorText"].is_null() {
        return Err(invalid(format!("navigation failed: {}", nav["errorText"])));
    }
    page.wait("!!window.bento?.doc && !!document.querySelector('.ed-props .ed-tabs')")?;
    Ok((browser, page))
}

fn load(page: &mut Page, tokens: &Value, slides: &Value) -> io::Result<()> {
    page.evaluate(&format!(
        "(([slides, tokens]) => {{ const d = JSON.parse(JSON.stringify(window.bento.doc)); d.slides = slides; d.theme.tokens = tokens; window.bento.loadDoc(JSON.stringify(d)); return true }})([{}, {}])",
        slides, tokens
    ))?;
    Ok(())
}

fn doc(page: &mut Page) -> io::Result<Value> {
    page.evaluate("JSON.parse(JSON.stringify(window.bento.doc))")
}

fn el(page: &mut Page, id: &str) -> io::Result<Option<Value>> {
    let d = doc(page)?;
    Ok(d["slides"]
        .as_array()
        .map(|slides| {
            slides
                .iter()
                .flat_map(|slide| {
                    slide["elements"]
                        .as_array()
                        .cloned()
                        .unwrap_or_default()
                })
                .find(|element| element["id"] == json!(id))
        })
        .unwrap_or(None))
}

fn select(page: &mut Page, id: &str, add: bool) -> io::Result<()> {
    page.evaluate(&format!(
        "(()=>{{document.querySelector({})?.dispatchEvent(new MouseEvent('click',{{bubbles:true,shiftKey:{add}}}));return true}})()",
        json!(format!(".ed-layer[data-id=\"{id}\"]"))
    ))?;
    sleep(200);
    Ok(())
}

fn side_view(page: &mut Page, view: &str) -> io::Result<()> {
    page.evaluate(&format!(
        "(()=>{{document.querySelector({})?.click();return true}})()",
        json!(format!(".ed-side-tabs [data-view=\"{view}\"]"))
    ))?;
    Ok(())
}

fn go_slide(page: &mut Page, index: usize) -> io::Result<()> {
    side_view(page, "slides")?;
    page.evaluate(&format!(
        "(()=>{{document.querySelectorAll('.ed-sidebar .ed-thumb')[{index}]?.click();return true}})()"
    ))?;
    sleep(150);
    Ok(())
}

fn current(page: &mut Page) -> io::Result<i64> {
    let value = page.evaluate(
        "([...document.querySelectorAll('.ed-sidebar .ed-thumb')].findIndex((n)=>n.classList.contains('active')))",
    )?;
    Ok(value.as_i64().unwrap_or(-1))
}

fn selection(page: &mut Page) -> io::Result<String> {
    let value = page.evaluate("window.bento.selection.slice().sort().join()")?;
    Ok(value.as_str().unwrap_or("").to_string())
}

fn toast(page: &mut Page) -> io::Result<String> {
    let value = page.evaluate("document.querySelector('.ed-toast')?.textContent ?? ''")?;
    Ok(value.as_str().unwrap_or("").to_string())
}

fn palette(page: &mut Page, query: &str) -> io::Result<String> {
    page.evaluate("(()=>{document.activeElement?.blur();return true})()")?;
    raw_key(page, "k", "KeyK", 75, 4)?;
    sleep(150);
    type_text(page, query)?;
    sleep(150);
    let rows = page.evaluate(
        "[...document.querySelectorAll('.ed-cmdk-overlay [role=\"option\"], .ed-cmdk-overlay li')].map((x)=>x.textContent)",
    )?;
    escape(page)?;
    sleep(100);
    Ok(rows
        .as_array()
        .map(|items| {
            items
                .iter()
                .map(|item| item.as_str().unwrap_or("").to_string())
                .collect::<Vec<_>>()
                .join(" | ")
        })
        .unwrap_or_default())
}

fn get_pointer(value: &Value, pointer: &str) -> Option<Value> {
    value.pointer(pointer).cloned()
}

fn truthy(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => false,
        Some(Value::Bool(flag)) => *flag,
        Some(Value::String(text)) => !text.is_empty(),
        Some(Value::Number(number)) => number.as_f64().is_some_and(|n| n != 0.0),
        Some(Value::Array(items)) => !items.is_empty(),
        Some(Value::Object(map)) => !map.is_empty(),
    }
}

pub fn handles(command: &str) -> bool {
    command == "test-slides-ux-brand-browser"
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
    let (browser, mut page) = boot(&shell_url)?;
    let mut events = Events::default();

    load(&mut page, &tokens_fixture(), &slides_fixture())?;
    sleep(400);
    side_view(&mut page, "tokens")?;
    sleep(150);

    println!("\n1. token rows stay readable\n");
    let name_w = page.evaluate(
        "document.querySelector('.ed-tokens [data-token=\"space.md\"] .ed-token-name')?.getBoundingClientRect().width ?? 0",
    )?;
    check(
        &mut results,
        name_w.as_f64().is_some_and(|width| width >= 80.0),
        format!(
            "a number token's name keeps ≥80px at the default panel width ({}px)",
            name_w.as_f64().unwrap_or(0.0).round()
        ),
    );
    let color_w = page.evaluate(
        "document.querySelector('.ed-tokens [data-token=\"color.brand\"] .ed-token-name')?.getBoundingClientRect().width ?? 0",
    )?;
    check(
        &mut results,
        color_w.as_f64().is_some_and(|width| width >= 80.0),
        format!(
            "a colour token's name too ({}px)",
            color_w.as_f64().unwrap_or(0.0).round()
        ),
    );
    let color_input = page.evaluate(
        "document.querySelector('.ed-tokens [data-token=\"color.brand\"] input[type=\"color\"]') === null",
    )?;
    check(
        &mut results,
        color_input == true,
        "a colour token's value is not the browser's colour input",
    );
    let _ = click_if_present(
        &mut page,
        "document.querySelector('.ed-tokens [data-token=\"color.brand\"] .ed-token-swatch')",
        1500,
    );
    sleep(150);
    let popover = page.evaluate("document.querySelector('.ed-cpop') !== null")?;
    check(
        &mut results,
        popover == true,
        "…it opens the app's colour popover",
    );
    escape(&mut page)?;
    sleep(100);

    let _ = click_if_present(
        &mut page,
        "document.querySelector('.ed-tokens-group[data-type=\"number\"] .ed-sec-act')",
        1500,
    );
    type_text(&mut page, "Brand Primary!")?;
    enter(&mut page)?;
    sleep(120);
    let why = page.evaluate(
        "(()=>{const i=document.querySelector('.ed-tokens .ed-token-new');const d=i?.getAttribute('aria-describedby');return {invalid:i?.getAttribute('aria-invalid'),note:d?document.getElementById(d)?.textContent:''}})()",
    )?;
    let why_note = why["note"].as_str().unwrap_or("").to_string();
    check(
        &mut results,
        why["invalid"] == json!("true") && why_note.to_lowercase().contains("letter"),
        format!("a refused name says why (\"{why_note}\")"),
    );
    raw_key(&mut page, "a", "KeyA", 65, 4)?;
    type_text(&mut page, "space.md")?;
    enter(&mut page)?;
    sleep(120);
    let dupe = page.evaluate(
        "(()=>{const i=document.querySelector('.ed-tokens .ed-token-new');const d=i?.getAttribute('aria-describedby');return d?document.getElementById(d)?.textContent:''})()",
    )?;
    let dupe = dupe.as_str().unwrap_or("").to_string();
    check(
        &mut results,
        dupe.to_lowercase().contains("already"),
        format!("a taken name says so (\"{dupe}\")"),
    );
    raw_key(&mut page, "a", "KeyA", 65, 4)?;
    type_text(&mut page, "space.lg")?;
    enter(&mut page)?;
    sleep(200);
    let focus_in = page.evaluate(
        "document.activeElement?.closest('[data-token]')?.getAttribute('data-token') ?? null",
    )?;
    check(
        &mut results,
        focus_in == json!("space.lg"),
        format!(
            "focus lands on the new row ({})",
            focus_in.as_str().unwrap_or("null")
        ),
    );

    println!("\n2. tokens can be found\n");
    select(&mut page, "a", false)?;
    check(
        &mut results,
        palette(&mut page, "token")?.contains("New color token"),
        "⌘K \"token\" lists New color token",
    );
    check(
        &mut results,
        palette(&mut page, "mode")?.contains("Switch mode"),
        "⌘K \"mode\" lists Switch mode",
    );
    check(
        &mut results,
        palette(&mut page, "component")?.contains("Show tokens and components"),
        "⌘K \"component\" finds the Tokens view (Show tokens and components)",
    );
    raw_key(&mut page, "?", "Slash", 191, 8)?;
    sleep(200);
    let keys_hint = page.evaluate(
        "[...document.querySelectorAll('.ed-keys-row .ed-keys-hint')].some((k)=>k.textContent.includes('Tokens view'))",
    )?;
    check(
        &mut results,
        keys_hint == true,
        "the ? dialog points to the Tokens view",
    );
    escape(&mut page)?;
    sleep(100);
    select(&mut page, "a", false)?;
    let dot_on_focus = page.evaluate(
        "(()=>{const f=document.querySelector('.ed-props .ed-has-token input');f?.focus();const dot=f?.parentElement?.querySelector('.ed-token-dot');return dot?getComputedStyle(dot).opacity:'none'})()",
    )?;
    check(
        &mut results,
        dot_on_focus == json!("1"),
        format!(
            "a bindable field's dot shows while the field has focus (opacity {})",
            dot_on_focus.as_str().unwrap_or("none")
        ),
    );
    page.evaluate("(()=>{document.activeElement?.blur();return true})()")?;

    println!("\n3. feedback\n");
    load(
        &mut page,
        &tokens_fixture(),
        &json!([
            {"id":"s1","background":"#ffffff","transition":"none","notes":"","elements":[
                shape("a", 100.0, json!({"fill":"#ff9900","themeRefs":{"fill":"$color.brand"}})),
                shape("b", 400.0, json!({"fill":"#ff0000"})),
                text("t1", 700.0, "Hello")
            ]},
            {"id":"s2","background":"#123456","transition":"none","notes":"","elements":[
                shape("c", 100.0, json!({"fill":"#ff9900","themeRefs":{"fill":"$color.brand"}}))
            ]}
        ]),
    )?;
    sleep(300);
    side_view(&mut page, "tokens")?;
    sleep(100);
    let uses_tag = page.evaluate(
        "(()=>{const u=document.querySelector('.ed-tokens [data-token=\"color.brand\"] .ed-token-uses');return u?u.tagName:null})()",
    )?;
    check(
        &mut results,
        uses_tag == json!("BUTTON"),
        "the uses count is a button",
    );
    if uses_tag == json!("BUTTON") {
        let _ = click_if_present(
            &mut page,
            "document.querySelector('.ed-tokens [data-token=\"color.brand\"] .ed-token-uses')",
            1500,
        );
        sleep(200);
        let first = (current(&mut page)?, selection(&mut page)?);
        let _ = click_if_present(
            &mut page,
            "document.querySelector('.ed-tokens [data-token=\"color.brand\"] .ed-token-uses')",
            1500,
        );
        sleep(200);
        let second = (current(&mut page)?, selection(&mut page)?);
        check(
            &mut results,
            first.1 == "a" && second.1 == "c" && second.0 == 1,
            format!(
                "…it walks the uses across slides ({:?} → {:?})",
                (first.0, first.1),
                (second.0, second.1)
            ),
        );
    }
    let _ = click_if_present(
        &mut page,
        "([...document.querySelectorAll('.ed-tokens-mode')].find((e)=>/^Dark$/.test(e.textContent.trim())))",
        1500,
    );
    sleep(250);
    let dark_toast = toast(&mut page)?;
    check(
        &mut results,
        dark_toast.contains("2 properties changed"),
        format!("a mode switch says what it changed (\"{dark_toast}\")"),
    );
    check(
        &mut results,
        dark_toast.contains("didn’t follow"),
        "…and what it did not (the hard-coded colours on those slides)",
    );
    let _ = click_if_present(
        &mut page,
        "([...document.querySelectorAll('.ed-tokens-mode')].find((e)=>/^Default$/.test(e.textContent.trim())))",
        1500,
    );
    sleep(200);
    go_slide(&mut page, 0)?;
    select(&mut page, "a", false)?;
    side_view(&mut page, "tokens")?;
    sleep(100);
    let _ = click_if_present(
        &mut page,
        "document.querySelector('.ed-tokens [data-token=\"color.brand\"] .ed-token-swatch')",
        1500,
    );
    sleep(150);
    let _ = try_fill(&mut page, ".ed-cpop .ed-cpop-text", "#00aa44", 1500);
    enter(&mut page)?;
    sleep(300);
    let panel_hex = page.evaluate(
        "document.querySelector('.ed-props .ed-colorref input[type=\"color\"]')?.value ?? null",
    )?;
    let a_fill = el(&mut page, "a")?
        .map(|value| value["fill"].as_str().unwrap_or("").to_lowercase())
        .unwrap_or_default();
    check(
        &mut results,
        a_fill == "#00aa44" && panel_hex == json!("#00aa44"),
        format!(
            "the inspector's bound swatch shows the token's new value at once ({})",
            panel_hex.as_str().unwrap_or("null")
        ),
    );

    println!("\n4. one brand system\n");
    side_view(&mut page, "tokens")?;
    sleep(100);
    let builtins = page.evaluate(
        "[...document.querySelectorAll('.ed-tokens [data-type=\"color\"] .ed-token-builtin')].map((x)=>[x.querySelector('.ed-token-name')?.textContent??'', !!x.querySelector('.ed-token-del')])",
    )?;
    let builtin_items = builtins.as_array().cloned().unwrap_or_default();
    let builtin_names: Vec<String> = builtin_items
        .iter()
        .map(|item| item[0].as_str().unwrap_or("").to_string())
        .collect();
    let builtins_ok = builtin_items.len() >= 3
        && builtin_names.iter().any(|name| name == "Accent 1")
        && builtin_items.iter().all(|item| item[1] == json!(false));
    check(
        &mut results,
        builtins_ok,
        format!(
            "the theme colours lead the Colors group as undeletable tokens ({})",
            builtin_names.join(", ")
        ),
    );
    let acc_exists = page.evaluate(
        "document.querySelector('.ed-tokens .ed-token-builtin[data-slot=\"accent1\"] .ed-token-swatch') !== null",
    )?;
    if acc_exists == true {
        let _ = click_if_present(
            &mut page,
            "document.querySelector('.ed-tokens .ed-token-builtin[data-slot=\"accent1\"] .ed-token-swatch')",
            1500,
        );
        sleep(150);
        let _ = try_fill(&mut page, ".ed-cpop .ed-cpop-text", "#aa00aa", 1500);
        enter(&mut page)?;
        sleep(250);
    }
    let accent = doc(&mut page)?
        .pointer("/theme/accent")
        .and_then(|value| value.as_str())
        .unwrap_or("")
        .to_lowercase();
    check(
        &mut results,
        accent == "#aa00aa",
        "editing a built-in writes the palette (theme.accent)",
    );
    go_slide(&mut page, 0)?;
    page.evaluate("(()=>{document.activeElement?.blur();return true})()")?;
    escape(&mut page)?;
    sleep(200);
    let link_exists = page.evaluate("document.querySelector('.ed-props .ed-theme-tokens') !== null")?;
    if link_exists == true {
        let _ = click_if_present(
            &mut page,
            "document.querySelector('.ed-props .ed-theme-tokens')",
            1500,
        );
        sleep(150);
    }
    let selected_view = page.evaluate(
        "document.querySelector('.ed-side-tabs [aria-selected=\"true\"]')?.dataset.view ?? null",
    )?;
    check(
        &mut results,
        link_exists == true && selected_view == json!("tokens"),
        "the Theme section opens Tokens",
    );
    select(&mut page, "a", false)?;
    let words = page.evaluate(
        "(()=>({open:document.querySelector('.ed-props .ed-section[data-key=\"Fill\"] .ed-sec-cat')?.title,detach:document.querySelector('.ed-props .ed-color-detach')?.title}))()",
    )?;
    check(
        &mut results,
        words["open"] == json!("Colors & tokens") && words["detach"] == json!("Detach from token"),
        format!(
            "one vocabulary ({} · {})",
            words["open"].as_str().unwrap_or("undefined"),
            words["detach"].as_str().unwrap_or("undefined")
        ),
    );

    println!("\n5. adoption\n");
    load(&mut page, &json!({"set":{}}), &slides_fixture())?;
    sleep(300);
    select(&mut page, "a", false)?;
    let _ = click_if_present(
        &mut page,
        "document.querySelector('.ed-props .ed-section[data-key=\"Fill\"] .ed-sec-cat')",
        1500,
    );
    sleep(100);
    let _ = click_if_present(
        &mut page,
        "([...document.querySelectorAll('.ed-tokpick-act')].find((e)=>e.textContent.includes('Make a token from this color')))",
        1500,
    );
    sleep(250);
    let d5 = doc(&mut page)?;
    let bound = [
        get_pointer(&d5, "/slides/0/elements/0/themeRefs/fill"),
        get_pointer(&d5, "/slides/1/elements/0/themeRefs/fill"),
        get_pointer(&d5, "/slides/1/themeRefs/background"),
    ];
    let brand_token = get_pointer(&d5, "/theme/tokens/set/color.brand");
    check(
        &mut results,
        truthy(brand_token.as_ref())
            && bound
                .iter()
                .all(|item| item.as_ref() == Some(&json!("$color.brand"))),
        format!(
            "one click binds every literal use in the deck ({} · {} · {})",
            bound[0].as_ref().map(|v| v.to_string()).unwrap_or("undefined".into()),
            bound[1].as_ref().map(|v| v.to_string()).unwrap_or("undefined".into()),
            bound[2].as_ref().map(|v| v.to_string()).unwrap_or("undefined".into())
        ),
    );
    let uses_toast = toast(&mut page)?;
    check(
        &mut results,
        uses_toast.contains("3 uses"),
        format!("…and says how many (\"{uses_toast}\")"),
    );
    page.evaluate("(()=>{document.activeElement?.blur();return true})()")?;
    raw_key(&mut page, "z", "KeyZ", 90, 4)?;
    sleep(250);
    let undone = doc(&mut page)?;
    let brand_after = get_pointer(&undone, "/theme/tokens/set/color.brand");
    let refs_after = get_pointer(&undone, "/slides/1/elements/0/themeRefs");
    check(
        &mut results,
        !truthy(brand_after.as_ref()) && !truthy(refs_after.as_ref()),
        "…in one undo step",
    );
    go_slide(&mut page, 0)?;
    sleep(150);
    page.evaluate(
        "(()=>{window.bento.loadDoc(JSON.stringify((()=>{const d=window.bento.doc;d.slides[0].elements.push({...d.slides[0].elements[0],id:'a2',x:900});return d})()));return true})()",
    )?;
    sleep(300);
    select(&mut page, "a", false)?;
    let _ = click_if_present(
        &mut page,
        "document.querySelector('.ed-props .ed-section[data-key=\"Fill\"] .ed-sec-cat')",
        1500,
    );
    sleep(100);
    let _ = click_if_present(
        &mut page,
        "([...document.querySelectorAll('.ed-tokpick-act')].find((e)=>e.textContent.includes('Select all with this color')))",
        1500,
    );
    sleep(200);
    let selected_all = selection(&mut page)?;
    check(
        &mut results,
        selected_all == "a,a2",
        "Select all with this color selects every use on the slide",
    );

    println!("\n6. components\n");
    load(&mut page, &json!({"set":{}}), &slides_fixture())?;
    sleep(300);
    select(&mut page, "a", false)?;
    select(&mut page, "t1", true)?;
    raw_key(&mut page, "k", "KeyK", 75, 5)?;
    sleep(300);
    let component_toast = toast(&mut page)?;
    check(
        &mut results,
        component_toast.contains("Component 1"),
        format!("⌥⌘K says so (\"{component_toast}\")"),
    );
    let pointed = page.evaluate(
        "(()=>{return document.querySelector('.ed-side-tabs [aria-selected=\"true\"]')?.dataset.view === 'tokens' && !!document.querySelector('.ed-component-row.ed-flash')})()",
    )?;
    check(
        &mut results,
        pointed == true,
        "…and points at it in Tokens, where it is named",
    );
    raw_key(&mut page, "z", "KeyZ", 90, 4)?;
    sleep(250);
    let a_after_undo = el(&mut page, "a")?;
    let component_gone = match a_after_undo.as_ref().and_then(|value| value.get("component")) {
        None | Some(Value::Null) => true,
        Some(value) => !truthy(Some(value)),
    };
    check(
        &mut results,
        component_gone,
        "…and ⌘Z still undoes the make",
    );
    raw_key(&mut page, "Z", "KeyZ", 90, 12)?;
    sleep(250);
    escape(&mut page)?;
    page.evaluate("(()=>{document.activeElement?.blur();return true})()")?;
    go_slide(&mut page, 1)?;
    sleep(200);
    side_view(&mut page, "tokens")?;
    sleep(100);
    let _ = click_if_present(
        &mut page,
        "document.querySelector('.ed-components .ed-component-row .ed-btn')",
        1500,
    );
    sleep(250);
    let copies = page.evaluate(
        "(()=>{const d=window.bento.doc;const els=d.slides[1].elements;const copy=els.filter((e)=>e.component&&!e.component.main);const over=copy.some((c)=>els.filter((e)=>!e.component).some((o)=>c.x<o.x+o.w&&o.x<c.x+c.w&&c.y<o.y+o.h&&o.y<c.y+c.h));return {copy:copy.map((c)=>({id:c.id,type:c.type})),over}})()",
    )?;
    let copy_items = copies["copy"].as_array().cloned().unwrap_or_default();
    let copy_ids: Vec<String> = copy_items
        .iter()
        .map(|item| item["id"].as_str().unwrap_or("").to_string())
        .collect();
    let mut sorted_ids = copy_ids.clone();
    sorted_ids.sort();
    let sel6 = selection(&mut page)?;
    let over = copies["over"] == json!(true);
    check(
        &mut results,
        copy_items.len() == 2 && sel6 == sorted_ids.join(",") && !over,
        format!("Insert puts the copy on free space and selects it (overlap {over})"),
    );
    let head = page.evaluate("document.querySelector('.ed-props .ed-comp-title')?.textContent ?? ''")?;
    let head = head.as_str().unwrap_or("").to_string();
    check(
        &mut results,
        head.contains("◇") && head.to_lowercase().contains("copy"),
        format!("a copy's inspector says what it is (\"{head}\")"),
    );
    let _ = click_if_present(
        &mut page,
        "([...document.querySelectorAll('.ed-props .ed-comp-acts .ed-btn')].find((e)=>e.textContent.includes('Go to main')))",
        1500,
    );
    sleep(250);
    check(
        &mut results,
        current(&mut page)? == 0 && selection(&mut page)? == "a,t1",
        "Go to main selects the main on its slide",
    );
    let copy_shape = copy_items
        .iter()
        .find(|item| item["type"] == json!("shape"))
        .and_then(|item| item["id"].as_str().map(|id| id.to_string()))
        .ok_or_else(|| invalid("copy shape id missing"))?;
    page.evaluate(&format!(
        "((id)=>{{const d=JSON.parse(JSON.stringify(window.bento.doc));d.slides[1].elements.find((e)=>e.id===id).fill='#00ff00';window.bento.loadDoc(JSON.stringify(d));return true}})({})",
        json!(copy_shape)
    ))?;
    sleep(200);
    go_slide(&mut page, 1)?;
    side_view(&mut page, "layers")?;
    sleep(100);
    select(&mut page, &copy_shape, false)?;
    let _ = click_if_present(
        &mut page,
        "([...document.querySelectorAll('.ed-props .ed-comp-acts .ed-btn')].find((e)=>e.textContent.includes('Reset overrides')))",
        1500,
    );
    sleep(250);
    let restored = el(&mut page, &copy_shape)?
        .map(|value| value["fill"].as_str().unwrap_or("").to_string())
        .unwrap_or_default();
    check(
        &mut results,
        restored == "#123456",
        "Reset overrides brings the copy back to its main",
    );
    go_slide(&mut page, 0)?;
    sleep(200);
    select(&mut page, "a", false)?;
    let part = page.evaluate(
        "[...document.querySelectorAll('.ed-props .ed-comp-acts .ed-btn')].map((b)=>b.textContent).join()",
    )?;
    check(
        &mut results,
        part.as_str().unwrap_or("").contains("Remove from component"),
        format!(
            "detaching part of a main reads \"Remove from component\" ({})",
            part.as_str().unwrap_or("")
        ),
    );
    select(&mut page, "a", false)?;
    select(&mut page, "t1", true)?;
    drain(&mut page, &mut events);
    events.dialogs = 0;
    raw_key(&mut page, "Backspace", "Backspace", 8, 0)?;
    sleep(300);
    drain(&mut page, &mut events);
    let d7 = doc(&mut page)?;
    check(
        &mut results,
        events.dialogs == 1,
        "deleting a main with copies asks first",
    );
    let mains_after = d7["slides"][1]["elements"]
        .as_array()
        .map(|elements| {
            elements
                .iter()
                .filter(|element| element.pointer("/component/main") == Some(&json!(true)))
                .count()
        })
        .unwrap_or(0);
    check(
        &mut results,
        mains_after == 2,
        "…and the copy becomes the new main",
    );
    drain(&mut page, &mut events);
    check(
        &mut results,
        events.errors.is_empty(),
        if events.errors.is_empty() {
            "no page errors".to_string()
        } else {
            format!(
                "no page errors: {}",
                events.errors.iter().take(3).cloned().collect::<Vec<_>>().join(" / ")
            )
        },
    );
    page.command("Page.close", json!({}))?;
    drop(browser);

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let total = results.len();
    let failed = total - passed;
    if machine {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "command":"test-slides-ux-brand-browser",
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
            "{failed} slides ux brand browser checks failed"
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_ux_brand_pins_the_complete_original() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(handles("test-slides-ux-brand-browser"));
        assert!(!handles("test-slides-ux-morph-browser"));
        assert_eq!(normalized_hash(&root.join(SOURCE)).unwrap(), PIN);
    }
}
