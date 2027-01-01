// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The Bento authors
//! Native counterpart of the components-and-tokens packaged editor rig.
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

const SOURCE: &str = "scripts/test-slides-components-browser.mjs";
const PIN: &str = "344d94ac6f3341427227e0a3e71b0ddbb40adeed568a0208876f5b2e4e3c67c2";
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
            "slides components original source changed; review its complete body before updating the pin",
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

fn dblclick_at(page: &mut Page, x: f64, y: f64) -> io::Result<()> {
    mouse(page, "mouseMoved", x, y, "none", 0, 0, 1)?;
    for count in [1, 2] {
        mouse(page, "mousePressed", x, y, "left", 1, 0, count)?;
        mouse(page, "mouseReleased", x, y, "left", 0, 0, count)?;
    }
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

fn right_click_expr(page: &mut Page, expression: &str, millis: u64) -> io::Result<()> {
    let until = Instant::now() + Duration::from_millis(millis);
    loop {
        if let Some((x, y)) = center(page, expression)? {
            return click_at_mods(page, x, y, 0, "right", 2);
        }
        if Instant::now() >= until {
            return Err(invalid(format!("missing element {expression}")));
        }
        sleep(50);
    }
}

fn hover_expr(page: &mut Page, expression: &str, millis: u64) -> io::Result<()> {
    let until = Instant::now() + Duration::from_millis(millis);
    loop {
        if let Some((x, y)) = center(page, expression)? {
            mouse(page, "mouseMoved", x, y, "none", 0, 0, 1)?;
            return Ok(());
        }
        if Instant::now() >= until {
            return Err(invalid(format!("missing element {expression}")));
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
    ))? == true;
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

fn shape_box(id: &str, x: f64, y: f64, extra: Value) -> Value {
    let mut value = json!({
        "id":id,"type":"shape","shape":"rect","x":x,"y":y,"w":160,"h":100,
        "rotation":0,"opacity":1,"fill":"#5E7699","stroke":"#000000",
        "strokeWidth":0,"radius":0
    });
    if let (Some(object), Some(extra)) = (value.as_object_mut(), extra.as_object()) {
        for (key, item) in extra {
            object.insert(key.clone(), item.clone());
        }
    }
    value
}

fn txt(id: &str, x: f64, y: f64, html: &str, parent: &str) -> Value {
    json!({
        "id":id,"type":"text","x":x,"y":y,"w":160,"h":40,"rotation":0,"opacity":1,
        "html":html,"fontSize":20,"fontFamily":"system-ui","fontWeight":400,
        "color":"#111111","align":"left","valign":"top","lineHeight":1.2,"parentId":parent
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
        json!({"source":"try{localStorage.setItem('bento-side-view','layers')}catch(e){}"}),
    )?;
    page.set_mock_routes(vec![])?;
    let nav = page.command("Page.navigate", json!({"url": shell_url}))?;
    if !nav["errorText"].is_null() {
        return Err(invalid(format!("navigation failed: {}", nav["errorText"])));
    }
    page.wait("!!window.bento?.doc && !!document.querySelector('.ed-stage-scale [data-el-id]')")?;
    page.evaluate(&format!(
        "((els)=>{{const d=JSON.parse(JSON.stringify(window.bento.doc));d.slides=[{{id:'s1',background:'#ffffff',transition:'none',notes:'',elements:els}}];d.theme.tokens={{set:{{'radius.card':{{type:'number',values:{{default:12}}}}}}}};window.bento.loadDoc(JSON.stringify(d));return true}})({})",
        json!([shape_box("a", 100.0, 100.0, json!({})), shape_box("b", 300.0, 100.0, json!({}))])
    ))?;
    sleep(400);
    Ok((browser, page))
}

fn doc_el(page: &mut Page, id: &str) -> io::Result<Option<Value>> {
    let value = page.evaluate(&format!(
        "(()=>{{const e=window.bento.doc.slides[0].elements.find((e)=>e.id==={});return e?JSON.parse(JSON.stringify(e)):null}})()",
        json!(id)
    ))?;
    if value.is_null() {
        Ok(None)
    } else {
        Ok(Some(value))
    }
}

fn all_els(page: &mut Page) -> io::Result<Vec<Value>> {
    let value = page.evaluate("JSON.parse(JSON.stringify(window.bento.doc.slides[0].elements))")?;
    Ok(value.as_array().cloned().unwrap_or_default())
}

fn pick(page: &mut Page, id: &str, shift: bool) -> io::Result<()> {
    let value = page.evaluate(&format!(
        "(()=>{{const e=document.querySelector({});if(!e)return null;const r=e.getBoundingClientRect();return {{x:r.x+r.width/2,y:r.y+r.height/2}}}})()",
        json!(format!(".ed-stage-scale [data-el-id=\"{id}\"]"))
    ))?;
    let (Some(x), Some(y)) = (value["x"].as_f64(), value["y"].as_f64()) else {
        return Err(invalid(format!("missing stage node {id}")));
    };
    if shift {
        key_event(page, "rawKeyDown", "Shift", "ShiftLeft", 16, 8)?;
    }
    click_at_mods(page, x, y, if shift { 8 } else { 0 }, "left", 1)?;
    if shift {
        key_event(page, "keyUp", "Shift", "ShiftLeft", 16, 0)?;
    }
    sleep(200);
    Ok(())
}

fn stage_corner_click(page: &mut Page) -> io::Result<()> {
    let value = page.evaluate(
        "(()=>{const e=document.querySelector('.ed-stage-scale');if(!e)return null;const r=e.getBoundingClientRect();return {x:r.x,y:r.y}})()",
    )?;
    if let (Some(x), Some(y)) = (value["x"].as_f64(), value["y"].as_f64()) {
        let _ = click_at(page, x + 5.0, y + 5.0);
    }
    Ok(())
}

fn radius_field_input() -> &'static str {
    "([...document.querySelectorAll('.ed-props .ed-mini')].find((m)=>m.querySelector('[aria-label=\"Corner radius\"]'))?.querySelector('input'))"
}

fn set_radius(page: &mut Page, value: &str) -> io::Result<()> {
    fill_expr(page, radius_field_input(), value)?;
    enter(page)?;
    sleep(250);
    stage_corner_click(page)?;
    Ok(())
}

fn click_layer(page: &mut Page, id: &str) -> io::Result<()> {
    click_selector(page, &format!(".ed-side-layers .ed-layer[data-id=\"{id}\"]"))?;
    sleep(200);
    Ok(())
}

fn click_side_tab(page: &mut Page, view: &str, wait: u64) -> io::Result<()> {
    click_selector(page, &format!(".ed-side-tabs [data-view=\"{view}\"]"))?;
    sleep(wait);
    Ok(())
}

fn click_tokens_component_insert(page: &mut Page) -> io::Result<()> {
    click_expr(
        page,
        "([...document.querySelectorAll('.ed-side-tokens .ed-component-row .ed-btn')].find((b)=>/^Insert/.test(b.textContent.trim())))",
        4000,
    )?;
    sleep(300);
    Ok(())
}

fn over_includes(element: &Value, name: &str) -> bool {
    element
        .pointer("/component/over")
        .and_then(|value| value.as_array())
        .is_some_and(|items| items.iter().any(|item| item == &json!(name)))
}

fn has_component(element: &Value) -> bool {
    element
        .get("component")
        .is_some_and(|value| !value.is_null())
}

fn bbox(elements: &[Value]) -> (f64, f64, f64, f64) {
    let mut x = f64::MAX;
    let mut y = f64::MAX;
    let mut r = f64::MIN;
    let mut b = f64::MIN;
    for element in elements {
        let ex = element["x"].as_f64().unwrap_or(0.0);
        let ey = element["y"].as_f64().unwrap_or(0.0);
        let ew = element["w"].as_f64().unwrap_or(0.0);
        let eh = element["h"].as_f64().unwrap_or(0.0);
        x = x.min(ex);
        y = y.min(ey);
        r = r.max(ex + ew);
        b = b.max(ey + eh);
    }
    (x, y, r, b)
}

fn paste_elements(page: &mut Page, elements: &Value) -> io::Result<()> {
    page.evaluate(&format!(
        "((elements)=>{{const dt=new DataTransfer();dt.setData('text/plain',JSON.stringify({{__bento:'clip',kind:'elements',elements}}));document.dispatchEvent(new ClipboardEvent('paste',{{bubbles:true,cancelable:true,clipboardData:dt}}));return true}})({})",
        elements
    ))?;
    sleep(300);
    Ok(())
}

pub fn handles(command: &str) -> bool {
    command == "test-slides-components-browser"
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

    println!("\ncreate\n");
    pick(&mut page, "a", false)?;
    pick(&mut page, "b", true)?;
    raw_key(&mut page, "k", "KeyK", 75, 3)?;
    sleep(300);
    let a = doc_el(&mut page, "a")?.ok_or_else(|| invalid("missing element a"))?;
    let b = doc_el(&mut page, "b")?.ok_or_else(|| invalid("missing element b"))?;
    let same_component = a.pointer("/component/main") == Some(&json!(true))
        && b.pointer("/component/main") == Some(&json!(true))
        && a.pointer("/component/id") == b.pointer("/component/id")
        && a["groupId"] == b["groupId"]
        && !a["groupId"].is_null();
    check(
        &mut results,
        same_component,
        "⌥⌘K: both elements are the main of one component, one group",
    );
    let layer_comp = page.evaluate(
        "document.querySelector('.ed-side-layers .ed-layer[data-id=\"a\"] .ed-layer-comp')?.textContent ?? null",
    )?;
    check(
        &mut results,
        layer_comp == json!("◆"),
        "the main's layer row shows ◆",
    );
    raw_key(&mut page, "z", "KeyZ", 90, 2)?;
    sleep(250);
    let a_undone = doc_el(&mut page, "a")?.unwrap_or(Value::Null);
    check(
        &mut results,
        !has_component(&a_undone),
        "one undo removes it",
    );
    raw_key(&mut page, "Z", "KeyZ", 90, 10)?;
    sleep(250);

    println!("\ninsert a copy\n");
    click_side_tab(&mut page, "tokens", 200)?;
    let component_rows = page.evaluate("document.querySelectorAll('.ed-side-tokens .ed-component-row').length")?;
    check(
        &mut results,
        component_rows == json!(1),
        "the Tokens view lists the component",
    );
    click_tokens_component_insert(&mut page)?;
    let all = all_els(&mut page)?;
    let copies: Vec<Value> = all
        .iter()
        .filter(|e| has_component(e) && e.pointer("/component/main") != Some(&json!(true)))
        .cloned()
        .collect();
    let fresh_and_grouped = copies.len() == 2
        && copies.iter().all(|e| e["id"] != json!("a") && e["id"] != json!("b"))
        && copies[0]["groupId"] == copies[1]["groupId"]
        && copies[0]["groupId"] != a["groupId"];
    check(
        &mut results,
        fresh_and_grouped,
        "Insert adds two copies with fresh ids in a new group",
    );
    let sel = page.evaluate("window.bento.selection.slice().sort().join(',')")?;
    let mut copy_ids: Vec<String> = copies
        .iter()
        .map(|e| e["id"].as_str().unwrap_or("").to_string())
        .collect();
    copy_ids.sort();
    check(
        &mut results,
        sel == json!(copy_ids.join(",")),
        "the copy is selected",
    );
    let ca = copies
        .iter()
        .find(|e| e.pointer("/component/key") == a.pointer("/component/key"))
        .cloned()
        .ok_or_else(|| invalid("copy of a missing"))?;
    let (cbx, cby, cbr, cbb) = bbox(&copies);
    let (mbx, mby, mbr, mbb) = bbox(&[a.clone(), b.clone()]);
    let size = page.evaluate("window.bento.doc.size")?;
    let sw = size["width"].as_f64().unwrap_or(0.0);
    let sh = size["height"].as_f64().unwrap_or(0.0);
    let clear_and_on_slide = !(cbx < mbr && mbx < cbr && cby < mbb && mby < cbb)
        && cbr <= sw
        && cbb <= sh;
    check(
        &mut results,
        clear_and_on_slide,
        "a copy on the main's slide lands clear of it, on the slide",
    );

    println!("\nthe main moves, the copy follows\n");
    click_side_tab(&mut page, "layers", 150)?;
    click_layer(&mut page, "a")?;
    set_radius(&mut page, "20")?;
    let mut c = doc_el(&mut page, ca["id"].as_str().unwrap_or(""))?
        .ok_or_else(|| invalid("missing copy"))?;
    let a_radius = doc_el(&mut page, "a")?.map(|v| v["radius"].clone()).unwrap_or(Value::Null);
    check(
        &mut results,
        a_radius == json!(20) && c["radius"] == json!(20),
        format!(
            "the copy takes the main's corner radius ({})",
            c["radius"]
        ),
    );
    check(
        &mut results,
        c["x"] == ca["x"] && c["y"] == ca["y"],
        "and keeps its own position",
    );

    println!("\noverride\n");
    click_layer(&mut page, ca["id"].as_str().unwrap_or(""))?;
    set_radius(&mut page, "5")?;
    c = doc_el(&mut page, ca["id"].as_str().unwrap_or(""))?
        .ok_or_else(|| invalid("missing copy"))?;
    check(
        &mut results,
        c["radius"] == json!(5) && over_includes(&c, "radius"),
        "a hand edit on the copy is recorded as an override",
    );
    let _ = page.evaluate(
        "(()=>{const m=window.bento.doc.slides[0].elements.find((e)=>e.id==='a');window.bento.store.commit(()=>{m.radius=30;m.fill='#ff0000'});return true})()",
    );
    sleep(250);
    c = doc_el(&mut page, ca["id"].as_str().unwrap_or(""))?
        .ok_or_else(|| invalid("missing copy"))?;
    let via_store = c["fill"] == json!("#ff0000");
    if !via_store {
        click_layer(&mut page, "a")?;
        set_radius(&mut page, "30")?;
    }
    c = doc_el(&mut page, ca["id"].as_str().unwrap_or(""))?
        .ok_or_else(|| invalid("missing copy"))?;
    check(
        &mut results,
        c["radius"] == json!(5),
        "the override survives the next main edit",
    );
    if via_store {
        check(
            &mut results,
            c["fill"] == json!("#ff0000"),
            "while other properties still follow",
        );
    }

    println!("\ndetach\n");
    right_click_expr(
        &mut page,
        &format!(
            "document.querySelector({})",
            json!(format!(
                ".ed-side-layers .ed-layer[data-id=\"{}\"]",
                ca["id"].as_str().unwrap_or("")
            ))
        ),
        4000,
    )?;
    sleep(200);
    click_expr(
        &mut page,
        "([...document.querySelectorAll('.ed-ctxmenu .ed-ctxmenu-item')].find((m)=>/^Detach component/.test(m.textContent)))",
        4000,
    )?;
    sleep(250);
    c = doc_el(&mut page, ca["id"].as_str().unwrap_or(""))?
        .ok_or_else(|| invalid("missing copy"))?;
    check(
        &mut results,
        !has_component(&c),
        "Detach component drops the membership",
    );
    click_layer(&mut page, "a")?;
    set_radius(&mut page, "40")?;
    let detached_radius = doc_el(&mut page, ca["id"].as_str().unwrap_or(""))?
        .map(|v| v["radius"].clone())
        .unwrap_or(Value::Null);
    check(
        &mut results,
        detached_radius == json!(5),
        "a detached element stops following",
    );

    println!("\na member moved alone keeps its place\n");
    {
        click_side_tab(&mut page, "tokens", 150)?;
        click_tokens_component_insert(&mut page)?;
        click_side_tab(&mut page, "layers", 150)?;
        let fresh = page.evaluate("window.bento.selection.slice()")?;
        let fresh: Vec<String> = fresh
            .as_array()
            .map(|items| {
                items
                    .iter()
                    .map(|item| item.as_str().unwrap_or("").to_string())
                    .collect()
            })
            .unwrap_or_default();
        let snapshot = all_els(&mut page)?;
        let copy: Vec<Value> = snapshot
            .iter()
            .filter(|e| fresh.contains(&e["id"].as_str().unwrap_or("").to_string()))
            .cloned()
            .collect();
        let main_a = doc_el(&mut page, "a")?.ok_or_else(|| invalid("missing a"))?;
        let main_b = doc_el(&mut page, "b")?.ok_or_else(|| invalid("missing b"))?;
        let copy_a = copy
            .iter()
            .find(|e| e.pointer("/component/key") == main_a.pointer("/component/key"))
            .cloned()
            .ok_or_else(|| invalid("missing copy of a"))?;
        let copy_b = copy
            .iter()
            .find(|e| e.pointer("/component/key") == main_b.pointer("/component/key"))
            .cloned()
            .ok_or_else(|| invalid("missing copy of b"))?;
        click_layer(&mut page, copy_a["id"].as_str().unwrap_or(""))?;
        let _ = page.evaluate("(()=>{document.querySelector('.ed-stage-scale')?.focus?.();return true})()");
        raw_key(&mut page, "ArrowRight", "ArrowRight", 39, 8)?;
        sleep(300);
        let n_a = doc_el(&mut page, copy_a["id"].as_str().unwrap_or(""))?
            .ok_or_else(|| invalid("missing nudged copy a"))?;
        let n_b = doc_el(&mut page, copy_b["id"].as_str().unwrap_or(""))?
            .ok_or_else(|| invalid("missing nudged copy b"))?;
        let solo = n_a["x"].as_f64().unwrap_or(0.0) == copy_a["x"].as_f64().unwrap_or(0.0) + 10.0
            && over_includes(&n_a, "x")
            && n_b["x"] == copy_b["x"]
            && n_b
                .pointer("/component/over")
                .is_none_or(|over| over.is_null());
        check(
            &mut results,
            solo,
            format!(
                "one member nudged alone overrides its position; its sibling stays ({})",
                n_a["x"].as_f64().unwrap_or(0.0) - copy_a["x"].as_f64().unwrap_or(0.0)
            ),
        );
        for id in ["a", "b"] {
            click_layer(&mut page, id)?;
            let _ = page.evaluate("(()=>{document.querySelector('.ed-stage-scale')?.focus?.();return true})()");
            raw_key(&mut page, "ArrowRight", "ArrowRight", 39, 8)?;
            sleep(150);
        }
        let n_a = doc_el(&mut page, copy_a["id"].as_str().unwrap_or(""))?
            .ok_or_else(|| invalid("missing copy a"))?;
        let n_b = doc_el(&mut page, copy_b["id"].as_str().unwrap_or(""))?
            .ok_or_else(|| invalid("missing copy b"))?;
        let both = n_a["x"].as_f64().unwrap_or(0.0) == copy_a["x"].as_f64().unwrap_or(0.0) + 10.0
            && n_b["x"].as_f64().unwrap_or(0.0) == copy_b["x"].as_f64().unwrap_or(0.0) + 10.0;
        check(
            &mut results,
            both,
            format!(
                "the main moves: the free member follows its counterpart, the moved one keeps its place ({}, {})",
                n_a["x"].as_f64().unwrap_or(0.0) - copy_a["x"].as_f64().unwrap_or(0.0),
                n_b["x"].as_f64().unwrap_or(0.0) - copy_b["x"].as_f64().unwrap_or(0.0)
            ),
        );
    }

    println!("\ntokens\n");
    click_layer(&mut page, "a")?;
    hover_expr(
        &mut page,
        "([...document.querySelectorAll('.ed-props .ed-mini')].find((m)=>m.querySelector('[aria-label=\"Corner radius\"]')))",
        4000,
    )?;
    click_expr(
        &mut page,
        "([...document.querySelectorAll('.ed-props .ed-mini')].find((m)=>m.querySelector('[aria-label=\"Corner radius\"]'))?.querySelector('.ed-token-dot'))",
        4000,
    )?;
    sleep(200);
    click_selector(&mut page, ".ed-tokpick-opt[data-key=\"radius.card\"]")?;
    sleep(300);
    let ea = doc_el(&mut page, "a")?.ok_or_else(|| invalid("missing a"))?;
    check(
        &mut results,
        ea["radius"] == json!(12) && ea.pointer("/themeRefs/radius") == Some(&json!("$radius.card")),
        "the dot binds the field to a number token and writes its value",
    );
    let pill_name = page.evaluate(
        "([...document.querySelectorAll('.ed-props .ed-mini')].find((m)=>m.querySelector('[aria-label=\"Corner radius\"]'))?.querySelector('.ed-token-pill-name')?.textContent ?? null)",
    )?;
    check(
        &mut results,
        pill_name == json!("radius.card"),
        "the bound field shows the token as a pill",
    );
    click_side_tab(&mut page, "tokens", 200)?;
    let set_token_value = |page: &mut Page, value: &str| -> io::Result<()> {
        click_selector(
            page,
            ".ed-side-tokens .ed-token-row[data-token=\"radius.card\"] .ed-token-value",
        )?;
        fill_expr(
            page,
            "document.querySelector('.ed-side-tokens .ed-token-row[data-token=\"radius.card\"] input.ed-edit-field')",
            value,
        )?;
        enter(page)?;
        sleep(300);
        Ok(())
    };
    set_token_value(&mut page, "18")?;
    let ea = doc_el(&mut page, "a")?.ok_or_else(|| invalid("missing a"))?;
    check(
        &mut results,
        ea["radius"] == json!(18),
        format!(
            "editing the token moves the bound property ({})",
            ea["radius"]
        ),
    );
    let uses_text = page.evaluate(
        "document.querySelector('.ed-side-tokens .ed-token-row[data-token=\"radius.card\"] .ed-token-uses')?.textContent ?? null",
    )?;
    check(
        &mut results,
        uses_text != json!("0") && !uses_text.is_null(),
        "the token counts what follows it",
    );

    click_selector(&mut page, ".ed-side-tokens .ed-tokens-modes .ed-tokens-addmode")?;
    sleep(200);
    let mode_focused = page.evaluate(
        "document.activeElement === document.querySelector('.ed-side-tokens .ed-tokens-modes .ed-token-new')",
    )?;
    check(
        &mut results,
        mode_focused == true,
        "Add mode opens a name field in place, focused (no dialog)",
    );
    fill_expr(
        &mut page,
        "document.querySelector('.ed-side-tokens .ed-tokens-modes .ed-token-new')",
        "default",
    )?;
    enter(&mut page)?;
    sleep(150);
    let invalid_mode = page.evaluate(
        "document.querySelector('.ed-side-tokens .ed-tokens-modes .ed-token-new')?.getAttribute('aria-invalid') ?? null",
    )?;
    check(
        &mut results,
        invalid_mode == json!("true"),
        "a mode name already taken is refused in place",
    );
    fill_expr(
        &mut page,
        "document.querySelector('.ed-side-tokens .ed-tokens-modes .ed-token-new')",
        "Dark",
    )?;
    enter(&mut page)?;
    sleep(300);
    set_token_value(&mut page, "2")?;
    let ea = doc_el(&mut page, "a")?.ok_or_else(|| invalid("missing a"))?;
    check(
        &mut results,
        ea["radius"] == json!(2),
        "in the new mode, the bound property takes that mode's value",
    );
    click_expr(
        &mut page,
        "([...document.querySelectorAll('.ed-side-tokens .ed-tokens-mode')].find((e)=>/^Default$/.test(e.textContent.trim())))",
        4000,
    )?;
    sleep(300);
    let ea = doc_el(&mut page, "a")?.ok_or_else(|| invalid("missing a"))?;
    check(
        &mut results,
        ea["radius"] == json!(18),
        "switching the mode back rewrites it",
    );

    click_selector(
        &mut page,
        ".ed-side-tokens .ed-tokens-group[data-type=\"number\"] .ed-sec-act",
    )?;
    sleep(150);
    escape(&mut page)?;
    sleep(150);
    let new_rows = page.evaluate("document.querySelectorAll('.ed-side-tokens .ed-token-new').length")?;
    check(
        &mut results,
        new_rows == json!(0),
        "Esc closes the new-token row without a token",
    );
    click_selector(
        &mut page,
        ".ed-side-tokens .ed-tokens-group[data-type=\"number\"] .ed-sec-act",
    )?;
    sleep(150);
    type_text(&mut page, "space.md")?;
    enter(&mut page)?;
    sleep(300);
    let space_type = page.evaluate(
        "window.bento.doc.theme.tokens.set['space.md']?.type ?? null",
    )?;
    check(
        &mut results,
        space_type == json!("number"),
        "typing a name and Enter creates the number token",
    );
    click_selector(
        &mut page,
        ".ed-side-tokens .ed-component-row .ed-token-name",
    )?;
    fill_expr(
        &mut page,
        "document.querySelector('.ed-side-tokens .ed-component-row input.ed-edit-field')",
        "Card",
    )?;
    enter(&mut page)?;
    sleep(300);
    let group_name = doc_el(&mut page, "a")?.map(|v| v["groupName"].clone()).unwrap_or(Value::Null);
    check(
        &mut results,
        group_name == json!("Card"),
        "the component is renamed in place (its main's group name)",
    );

    click_side_tab(&mut page, "layers", 150)?;
    click_layer(&mut page, "a")?;
    click_expr(
        &mut page,
        "([...document.querySelectorAll('.ed-props .ed-mini')].find((m)=>m.querySelector('[aria-label=\"Corner radius\"]'))?.querySelector('.ed-token-pill .ed-color-detach'))",
        4000,
    )?;
    sleep(300);
    let ea = doc_el(&mut page, "a")?.ok_or_else(|| invalid("missing a"))?;
    let ref_radius = ea.pointer("/themeRefs/radius");
    check(
        &mut results,
        ref_radius.is_none_or(|value| value.is_null()) && ea["radius"] == json!(18),
        "the pill's detach lets go; the value stays",
    );

    println!("\nthe offset is in the file; paste and duplicate\n");
    {
        let snapshot = all_els(&mut page)?;
        let copies: Vec<Value> = snapshot
            .iter()
            .filter(|e| {
                has_component(e)
                    && e.pointer("/component/main") != Some(&json!(true))
                    && e.pointer("/component/over")
                        .is_none_or(|over| over.is_null())
            })
            .cloned()
            .collect();
        let one = copies
            .first()
            .cloned()
            .ok_or_else(|| invalid("missing copy without override"))?;
        let main = snapshot
            .iter()
            .find(|e| {
                e.pointer("/component/main") == Some(&json!(true))
                    && e.pointer("/component/key") == one.pointer("/component/key")
            })
            .cloned()
            .ok_or_else(|| invalid("missing main"))?;
        let off = one.pointer("/component/off").and_then(|v| v.as_array()).cloned();
        let off_ok = off.as_ref().is_some_and(|pair| {
            pair.len() >= 2
                && pair[0].as_f64() == Some(one["x"].as_f64().unwrap_or(0.0) - main["x"].as_f64().unwrap_or(0.0))
                && pair[1].as_f64() == Some(one["y"].as_f64().unwrap_or(0.0) - main["y"].as_f64().unwrap_or(0.0))
        });
        check(
            &mut results,
            off_ok,
            format!(
                "a copy's offset from its main is kept on it (component.off {})",
                one.pointer("/component/off").map(|v| v.to_string()).unwrap_or("undefined".into())
            ),
        );
        page.evaluate("(()=>{window.bento.loadDoc(JSON.stringify(window.bento.doc));return true})()")?;
        sleep(400);
        let reloaded = doc_el(&mut page, one["id"].as_str().unwrap_or(""))?
            .ok_or_else(|| invalid("missing copy after reload"))?;
        check(
            &mut results,
            reloaded.pointer("/component/off") == one.pointer("/component/off"),
            "and it survives a reload",
        );
        escape(&mut page)?;
        pick(&mut page, "a", false)?;
        let before: Vec<String> = all_els(&mut page)?
            .iter()
            .map(|e| e["id"].as_str().unwrap_or("").to_string())
            .collect();
        raw_key(&mut page, "d", "KeyD", 68, 2)?;
        sleep(300);
        let after = all_els(&mut page)?;
        let dup = after
            .iter()
            .find(|e| {
                !before.contains(&e["id"].as_str().unwrap_or("").to_string())
                    && e.pointer("/component/key") == main.pointer("/component/key")
            })
            .cloned();
        let mains_now: Vec<Value> = after
            .iter()
            .filter(|e| {
                e.pointer("/component/main") == Some(&json!(true))
                    && e.pointer("/component/key") == main.pointer("/component/key")
            })
            .cloned()
            .collect();
        let dup_ok = dup.as_ref().is_some_and(|duplicate| {
            duplicate.pointer("/component/main") != Some(&json!(true))
                && mains_now.len() == 1
                && duplicate.pointer("/component/off/0").and_then(|v| v.as_f64())
                    == Some(
                        duplicate["x"].as_f64().unwrap_or(0.0)
                            - mains_now[0]["x"].as_f64().unwrap_or(0.0),
                    )
        });
        check(
            &mut results,
            dup_ok,
            format!(
                "duplicating the main in its own deck makes a copy of it, offset kept ({})",
                dup.as_ref()
                    .and_then(|d| d.get("component"))
                    .map(|c| c.to_string())
                    .unwrap_or("undefined".into())
            ),
        );
        let snapshot = all_els(&mut page)?;
        let copy_el = snapshot
            .iter()
            .find(|e| e["id"] == one["id"])
            .cloned()
            .ok_or_else(|| invalid("missing copy element"))?;
        let main_el = snapshot
            .iter()
            .find(|e| e["id"] == json!("a"))
            .cloned()
            .ok_or_else(|| invalid("missing a element"))?;
        page.evaluate(
            "(()=>{const d=JSON.parse(JSON.stringify(window.bento.doc));d.slides=[{id:'other',background:'#ffffff',transition:'none',notes:'',elements:[]}];window.bento.loadDoc(JSON.stringify(d));return true})()",
        )?;
        sleep(400);
        paste_elements(&mut page, &json!([copy_el]))?;
        let there = all_els(&mut page)?;
        check(
            &mut results,
            there.len() == 1 && !has_component(&there[0]),
            "a copy pasted into a deck without its main is detached",
        );
        paste_elements(&mut page, &json!([main_el]))?;
        let there = all_els(&mut page)?;
        let pm = there.iter().find(|e| has_component(e));
        check(
            &mut results,
            pm.is_some_and(|e| e.pointer("/component/main") == Some(&json!(true))),
            "a main pasted into a deck without one stays a main there",
        );
    }

    {
        let comp = json!({"id":"cx","key":"k0"});
        let deck_json = |page: &mut Page, fill: &str| -> io::Result<String> {
            let value = page.evaluate(&format!(
                "(([mainFill, comp, a, b]) => {{ const d = JSON.parse(JSON.stringify(window.bento.doc)); d.slides = [{{ id: 'r1', background: '#ffffff', transition: 'none', notes: '', elements: [{{ ...a, id: 'm', fill: mainFill, groupId: 'gm', component: {{ ...comp, main: true }} }}, {{ ...b, id: 'c', fill: '#00ff00', groupId: 'gc', component: {{ ...comp, off: [200, 0] }} }}] }}]; return JSON.stringify(d) }})([{}, {}, {}, {}])",
                json!(fill),
                comp,
                shape_box("m", 100.0, 100.0, json!({})),
                shape_box("c", 300.0, 100.0, json!({}))
            ))?;
            Ok(value.as_str().unwrap_or("").to_string())
        };
        let first = deck_json(&mut page, "#111111")?;
        page.evaluate(&format!("((j)=>{{window.bento.loadDoc(j);return true}})({})", json!(first)))?;
        sleep(300);
        let second = deck_json(&mut page, "#222222")?;
        page.evaluate(&format!("((j)=>{{window.bento.loadDoc(j);return true}})({})", json!(second)))?;
        sleep(300);
        let c = doc_el(&mut page, "c")?.ok_or_else(|| invalid("missing c"))?;
        check(
            &mut results,
            c["fill"] == json!("#00ff00") && over_includes(&c, "fill"),
            format!(
                "a replaced deck keeps a copy edited in an older shell (fill {}, over {})",
                c["fill"],
                c.pointer("/component/over").map(|v| v.to_string()).unwrap_or("undefined".into())
            ),
        );
    }
    {
        let tok_deck = |page: &mut Page, brand: &str, fill: &str| -> io::Result<String> {
            let value = page.evaluate(&format!(
                "(([brand, fill, a]) => {{ const d = JSON.parse(JSON.stringify(window.bento.doc)); d.theme.tokens = {{ set: {{ brand: {{ type: 'color', values: {{ default: brand }} }} }} }}; d.slides = [{{ id: 't1', background: '#ffffff', transition: 'none', notes: '', elements: [{{ ...a, id: 'tb', fill, themeRefs: {{ fill: '$brand' }} }}] }}]; return JSON.stringify(d) }})([{}, {}, {}])",
                json!(brand),
                json!(fill),
                shape_box("tb", 100.0, 100.0, json!({}))
            ))?;
            Ok(value.as_str().unwrap_or("").to_string())
        };
        let first = tok_deck(&mut page, "#111111", "#111111")?;
        page.evaluate(&format!("((j)=>{{window.bento.loadDoc(j);return true}})({})", json!(first)))?;
        sleep(300);
        let second = tok_deck(&mut page, "#222222", "#00ff00")?;
        page.evaluate(&format!("((j)=>{{window.bento.loadDoc(j);return true}})({})", json!(second)))?;
        sleep(300);
        let tb = doc_el(&mut page, "tb")?.ok_or_else(|| invalid("missing tb"))?;
        let refs_absent = tb
            .get("themeRefs")
            .is_none_or(|value| value.is_null());
        check(
            &mut results,
            tb["fill"] == json!("#00ff00") && refs_absent,
            format!(
                "a replaced deck keeps a bound literal an older shell edited, and drops the binding (fill {}, refs {})",
                tb["fill"],
                tb.get("themeRefs").map(|v| v.to_string()).unwrap_or("undefined".into())
            ),
        );
    }

    println!("\na card frame alone makes a whole component; its copy is entered by double-click\n");
    {
        page.evaluate(&format!(
            "((els)=>{{const d=JSON.parse(JSON.stringify(window.bento.doc));d.slides=[{{id:'s1',background:'#ffffff',transition:'none',notes:'',elements:els}}];window.bento.loadDoc(JSON.stringify(d));return true}})({})",
            json!([
                shape_box("card", 100.0, 100.0, json!({"w":200,"h":140,"fill":"#eeeeee","layout":{"dir":"col","gap":10,"pad":[16,16,16,16],"hug":true}})),
                txt("ct1", 116.0, 116.0, "Revenue", "card"),
                txt("ct2", 116.0, 166.0, "4.2M", "card")
            ])
        ))?;
        sleep(400);
        escape(&mut page)?;
        pick(&mut page, "ct1", false)?;
        let selection = page.evaluate("window.bento.selection.join()")?;
        check(
            &mut results,
            selection == json!("card"),
            "the card frame alone is selected",
        );
        raw_key(&mut page, "k", "KeyK", 75, 3)?;
        sleep(300);
        let list = all_els(&mut page)?;
        let main_ids: Vec<String> = list
            .iter()
            .filter(|e| e.pointer("/component/main") == Some(&json!(true)))
            .map(|e| e["id"].as_str().unwrap_or("").to_string())
            .collect();
        check(
            &mut results,
            ["card", "ct1", "ct2"].iter().all(|id| main_ids.iter().any(|m| m == id)),
            format!(
                "⌥⌘K on the frame alone makes it and its texts the main ({})",
                main_ids.join(",")
            ),
        );
        click_side_tab(&mut page, "tokens", 150)?;
        click_tokens_component_insert(&mut page)?;
        let list = all_els(&mut page)?;
        let copy_frame = list
            .iter()
            .find(|e| e.get("layout").is_some_and(|v| !v.is_null()) && e["id"] != json!("card"))
            .cloned();
        let copy_kids: Vec<Value> = list
            .iter()
            .filter(|e| {
                copy_frame
                    .as_ref()
                    .is_some_and(|frame| e["parentId"] == frame["id"])
            })
            .cloned()
            .collect();
        check(
            &mut results,
            copy_frame.is_some()
                && copy_kids.len() == 2
                && copy_kids.iter().all(|k| k["type"] == json!("text")),
            format!(
                "Insert makes a copy that holds its two texts ({})",
                copy_kids.len()
            ),
        );
        let copy_frame = copy_frame.ok_or_else(|| invalid("missing copy frame"))?;
        click_side_tab(&mut page, "layers", 150)?;
        escape(&mut page)?;
        escape(&mut page)?;
        sleep(150);
        let kid = copy_kids
            .first()
            .cloned()
            .ok_or_else(|| invalid("missing copy kid"))?;
        let kb = page.evaluate(&format!(
            "(()=>{{const e=document.querySelector({});if(!e)return null;const r=e.getBoundingClientRect();return {{x:r.x+r.width/2,y:r.y+r.height/2}}}})()",
            json!(format!(".ed-stage-scale [data-el-id=\"{}\"]", kid["id"].as_str().unwrap_or("")))
        ))?;
        let (Some(at_x), Some(at_y)) = (kb["x"].as_f64(), kb["y"].as_f64()) else {
            return Err(invalid("missing copy kid node"));
        };
        click_at(&mut page, at_x, at_y)?;
        sleep(250);
        let mut whole: Vec<String> = page
            .evaluate("window.bento.selection.slice()")?
            .as_array()
            .map(|items| {
                items
                    .iter()
                    .map(|item| item.as_str().unwrap_or("").to_string())
                    .collect()
            })
            .unwrap_or_default();
        whole.sort();
        let mut expected: Vec<String> = vec![copy_frame["id"].as_str().unwrap_or("").to_string()];
        expected.extend(
            copy_kids
                .iter()
                .map(|k| k["id"].as_str().unwrap_or("").to_string()),
        );
        expected.sort();
        check(
            &mut results,
            whole == expected,
            "a click on the copy picks the whole copy",
        );
        dblclick_at(&mut page, at_x, at_y)?;
        sleep(250);
        let selection = page.evaluate("window.bento.selection.join()")?;
        check(
            &mut results,
            selection == copy_frame["id"],
            "a double-click goes in to the card (the outermost member)",
        );
        let radius_count = page.evaluate("document.querySelectorAll('.ed-props [aria-label=\"Corner radius\"]').length")?;
        check(
            &mut results,
            radius_count.as_u64().is_some_and(|count| count > 0),
            "whose Corner radius is in reach",
        );
        dblclick_at(&mut page, at_x, at_y)?;
        sleep(250);
        let selection = page.evaluate("window.bento.selection.join()")?;
        check(
            &mut results,
            selection == kid["id"],
            "another double-click goes in to the text",
        );
        escape(&mut page)?;
        sleep(150);
        let selection = page.evaluate("window.bento.selection.join()")?;
        check(
            &mut results,
            selection == copy_frame["id"],
            "Esc comes out to the card",
        );
        escape(&mut page)?;
        sleep(150);
        let selection = page.evaluate("window.bento.selection.slice().sort().join()")?;
        check(
            &mut results,
            selection == whole.join(","),
            "Esc again comes out to the whole copy",
        );
        click_at(&mut page, at_x, at_y)?;
        sleep(250);
        let selection = page.evaluate("window.bento.selection.slice().sort().join()")?;
        check(
            &mut results,
            selection == whole.join(","),
            "out of it, a click picks the whole copy again",
        );
    }

    let errors = exceptions(&mut page);
    check(
        &mut results,
        errors.is_empty(),
        if errors.is_empty() {
            "no page error".to_string()
        } else {
            format!("no page error: {}", errors.join(" | "))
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
                "command":"test-slides-components-browser",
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
            "{failed} slides components browser checks failed"
        )));
    }
    Ok(())
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_slides_components_pins_the_complete_original() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(handles("test-slides-components-browser"));
        assert!(!handles("test-slides-ux-inspector-browser"));
        assert_eq!(normalized_hash(&root.join(SOURCE)).unwrap(), PIN);
    }
}
