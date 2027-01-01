// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The Bento authors
//! Native counterpart of the polished packaged-slides browser rig.
//! The original wrapper is pinned; the packaged editor is driven over CDP with
//! real pointer and keyboard events, without Playwright, Node or a JavaScript
//! host process.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::Path,
    thread,
    time::{Duration, Instant},
};

const SOURCE: &str = "scripts/test-slides-polish3-browser.mjs";
const PIN: &str = "6b1a3f1b45143f32f2a2f6c127557f241472e89d48a382ba4d4953fcc6629998";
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
            "slides polish3 original source changed; review its complete body before updating the pin",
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

fn raw_key(
    page: &mut Page,
    name: &str,
    code: &str,
    vk: u32,
    modifiers: u32,
) -> io::Result<()> {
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

fn boot(shell_url: &str, locale: &str, width: u32) -> io::Result<(Browser, Page)> {
    let browser = Browser::launch()?;
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command("Page.bringToFront", json!({}))?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":width,"height":900,"deviceScaleFactor":1,"mobile":false}),
    )?;
    page.command("Emulation.setLocaleOverride", json!({"locale": locale}))?;
    page.command(
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source":"try{localStorage.setItem('bento-slideshow-started','1');localStorage.setItem('bento-panel-tab','\"format\"')}catch(e){}"}),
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

fn load(page: &mut Page, els: &Value, more: &Value) -> io::Result<()> {
    page.evaluate(&format!(
        "(([els, more]) => {{ const d = JSON.parse(JSON.stringify(window.bento.doc)); d.slides = [{{ id: 's1', background: '#ffffff', transition: 'none', notes: '', elements: els }}, ...more]; window.bento.loadDoc(JSON.stringify(d)); return true }})([{}, {}])",
        els, more
    ))?;
    sleep(400);
    Ok(())
}

fn els(page: &mut Page, index: usize) -> io::Result<Vec<Value>> {
    let value = page.evaluate(&format!(
        "JSON.parse(JSON.stringify(window.bento.doc.slides[{index}].elements))"
    ))?;
    Ok(value.as_array().cloned().unwrap_or_default())
}

fn el(page: &mut Page, id: &str, index: usize) -> io::Result<Option<Value>> {
    Ok(els(page, index)?
        .into_iter()
        .find(|element| element["id"] == json!(id)))
}

fn node_box(page: &mut Page, id: &str) -> io::Result<Option<Value>> {
    let value = page.evaluate(&format!(
        "(()=>{{const n=[...document.querySelectorAll('.ed-stage-scale [data-el-id=\"{id}\"]')][0];if(!n)return null;const r=n.getBoundingClientRect();return {{x:r.x,y:r.y,width:r.width,height:r.height}}}})()"
    ))?;
    if value.is_null() {
        Ok(None)
    } else {
        Ok(Some(value))
    }
}

fn pick(page: &mut Page, id: &str, add: bool) -> io::Result<()> {
    page.evaluate(&format!(
        "(()=>{{document.querySelector({})?.dispatchEvent(new MouseEvent('click',{{bubbles:true,shiftKey:{add}}}));return true}})()",
        json!(format!(".ed-layer[data-id=\"{id}\"]"))
    ))?;
    sleep(250);
    Ok(())
}

fn flow(page: &mut Page) -> io::Result<String> {
    let value = page.evaluate(
        "(()=>{const els=JSON.parse(JSON.stringify(window.bento.doc.slides[0].elements));return els.filter(e=>e.parentId==='row').sort((m,n)=>m.x-n.x).map(e=>e.id).join('')})()",
    )?;
    Ok(value.as_str().unwrap_or("").to_string())
}

fn click_tab(page: &mut Page, index: usize) -> io::Result<()> {
    click_expr(
        page,
        &format!("document.querySelectorAll('.ed-props .ed-tabs [role=tab]')[{index}]"),
        4000,
    )?;
    sleep(200);
    Ok(())
}

fn drag_press_move(
    page: &mut Page,
    from: (f64, f64),
    to: (f64, f64),
    substeps: usize,
) -> io::Result<()> {
    let mut prev = from;
    for step in 1..=12 {
        let t = step as f64 / 12.0;
        let target = (from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t);
        for sub in 1..=substeps {
            let s = sub as f64 / substeps as f64;
            let x = prev.0 + (target.0 - prev.0) * s;
            let y = prev.1 + (target.1 - prev.1) * s;
            mouse(page, "mouseMoved", x, y, "none", 1)?;
        }
        prev = target;
        sleep(16);
    }
    Ok(())
}

fn rect(id: &str, x: f64, y: f64, w: f64, h: f64, extra: Value) -> Value {
    let mut value = json!({
        "id":id,"type":"shape","shape":"rect","x":x,"y":y,"w":w,"h":h,
        "rotation":0,"opacity":1,"fill":"#dddddd","stroke":"transparent",
        "strokeWidth":0,"radius":0
    });
    if let (Some(object), Some(extra)) = (value.as_object_mut(), extra.as_object()) {
        for (key, item) in extra {
            object.insert(key.clone(), item.clone());
        }
    }
    value
}

fn text(id: &str, x: f64, y: f64, html: &str, extra: Value) -> Value {
    let mut value = json!({
        "id":id,"type":"text","x":x,"y":y,"w":160,"h":40,
        "rotation":0,"opacity":1,"html":html,"fontSize":20,
        "fontFamily":"Inter","fontWeight":400,"color":"#111111",
        "align":"left","valign":"top","lineHeight":1.2
    });
    if let (Some(object), Some(extra)) = (value.as_object_mut(), extra.as_object()) {
        for (key, item) in extra {
            object.insert(key.clone(), item.clone());
        }
    }
    value
}

fn row_deck() -> Value {
    json!([
        rect("row", 100.0, 280.0, 700.0, 190.0, json!({"fill":"#f4f4f4","layout":{"dir":"row","gap":20,"pad":[20,20,20,20],"hug":true}})),
        rect("a", 120.0, 300.0, 200.0, 150.0, json!({"parentId":"row"})),
        rect("b", 340.0, 300.0, 200.0, 150.0, json!({"parentId":"row"})),
        rect("c", 560.0, 300.0, 200.0, 150.0, json!({"parentId":"row"}))
    ])
}

fn first_line(error: &io::Error) -> String {
    error.to_string().lines().next().unwrap_or("error").to_string()
}

fn section1(page: &mut Page, results: &mut Vec<(bool, String)>) -> io::Result<()> {
    load(page, &row_deck(), &json!([]))?;
    pick(page, "a", false)?;
    let a = node_box(page, "a")?
        .ok_or_else(|| invalid("missing node a"))?;
    let c = node_box(page, "c")?
        .ok_or_else(|| invalid("missing node c"))?;
    let ax = a["x"].as_f64().unwrap_or(0.0);
    let ay = a["y"].as_f64().unwrap_or(0.0);
    let aw = a["width"].as_f64().unwrap_or(0.0);
    let ah = a["height"].as_f64().unwrap_or(0.0);
    let cx = c["x"].as_f64().unwrap_or(0.0);
    let cw = c["width"].as_f64().unwrap_or(0.0);
    let start = (ax + aw / 2.0, ay + ah / 2.0);
    let tx = cx + cw * 0.8;
    mouse(page, "mouseMoved", start.0, start.1, "none", 0)?;
    mouse(page, "mousePressed", start.0, start.1, "left", 1)?;
    sleep(80);
    drag_press_move(page, start, (tx, start.1), 2)?;
    let bar = page.evaluate(
        "(()=>{const b=document.querySelector('.ed-stage-scale .ed-slot-bar');return b?{slot:b.dataset.slot,w:b.getBoundingClientRect().width}:null})()",
    )?;
    let bar_ok = bar["slot"] == json!("2")
        && bar["w"].as_f64().is_some_and(|w| (2.0..=4.0).contains(&w));
    check(
        results,
        bar_ok,
        format!("dragging a child past its last sibling shows a ~3px insertion bar at the last slot ({bar})"),
    );
    mouse(page, "mouseReleased", tx, start.1, "left", 1)?;
    sleep(400);
    let order = flow(page)?;
    let bar_gone = page.evaluate("!!document.querySelector('.ed-slot-bar')")? == false;
    check(
        results,
        order == "bca" && bar_gone,
        format!("the drop puts it in that slot, and the bar goes ({order})"),
    );
    page.evaluate("window.bento.undo()")?;
    sleep(250);
    let undone = flow(page)?;
    check(results, undone == "abc", "one undo puts the order back");
    pick(page, "b", false)?;
    raw_key(page, "ArrowRight", "ArrowRight", 39, 0)?;
    sleep(250);
    let moved = flow(page)?;
    check(
        results,
        moved == "acb",
        format!("→ moves the selected child one slot along the row ({moved})"),
    );
    pick(page, "a", false)?;
    let a2 = node_box(page, "a")?
        .ok_or_else(|| invalid("missing node a"))?;
    let a2x = a2["x"].as_f64().unwrap_or(0.0) + a2["width"].as_f64().unwrap_or(0.0) / 2.0;
    let a2y = a2["y"].as_f64().unwrap_or(0.0) + a2["height"].as_f64().unwrap_or(0.0) / 2.0;
    mouse(page, "mouseMoved", a2x, a2y, "none", 0)?;
    mouse(page, "mousePressed", a2x, a2y, "left", 1)?;
    sleep(80);
    drag_press_move(page, (a2x, a2y), (a2x, a2y + 300.0), 2)?;
    let no_slot = page.evaluate("!!document.querySelector('.ed-slot-bar')")? == false;
    check(results, no_slot, "past the frame's edge there is no slot to show");
    mouse(page, "mouseReleased", a2x, a2y + 300.0, "left", 1)?;
    sleep(400);
    let a_after = el(page, "a", 0)?;
    let outside = a_after
        .as_ref()
        .is_none_or(|value| value["parentId"].is_null());
    let left_flow = flow(page)?;
    check(
        results,
        outside && left_flow == "cb",
        "dropped outside, the child leaves the frame",
    );
    Ok(())
}

fn section2(page: &mut Page, results: &mut Vec<(bool, String)>) -> io::Result<()> {
    load(
        page,
        &json!([
            rect("p", 200.0, 200.0, 200.0, 120.0, json!({})),
            rect("q", 224.0, 224.0, 200.0, 120.0, json!({}))
        ]),
        &json!([]),
    )?;
    pick(page, "p", false)?;
    pick(page, "q", true)?;
    raw_key(page, "A", "KeyA", 65, 8)?;
    sleep(300);
    let gap = page.evaluate(
        "(()=>{const f=window.bento.doc.slides[0].elements.find((e)=>e.layout);return f?.layout?.gap})()",
    )?;
    check(
        results,
        gap == json!(16),
        format!("the new frame's gap is 16, not the overlap's 0 ({gap})"),
    );
    Ok(())
}

fn section3(page: &mut Page, results: &mut Vec<(bool, String)>) -> io::Result<()> {
    load(page, &row_deck(), &json!([]))?;
    pick(page, "a", false)?;
    pick(page, "b", true)?;
    let note = page.evaluate(
        "(()=>{const n=document.querySelector('.ed-props .ed-frame-placed');return n?.offsetParent?n.textContent:''})()",
    )?;
    let note = note.as_str().unwrap_or("").to_string();
    let links = page.evaluate(
        "document.querySelectorAll('.ed-props .ed-frame-placed .ed-link-btn').length",
    )?;
    check(
        results,
        note.to_lowercase().contains("frame") && links == json!(1),
        format!(
            "they say the frame places them, with a way to it (\"{}\"…)",
            note.chars().take(40).collect::<String>()
        ),
    );
    let align = page.evaluate(
        "document.querySelectorAll('.ed-props .ed-toolbar .ed-tool[aria-label=\"Align left\"]').length",
    )?;
    check(
        results,
        align == json!(0),
        "and offer no align tools that would do nothing",
    );
    Ok(())
}

fn section4(page: &mut Page, results: &mut Vec<(bool, String)>) -> io::Result<()> {
    load(
        page,
        &json!([rect("m", 100.0, 100.0, 200.0, 150.0, json!({}))]),
        &json!([{"id":"s2","background":"#ffffff","transition":"fade","notes":"","elements":[rect("m", 600.0, 300.0, 200.0, 150.0, json!({}))]}]),
    )?;
    page.evaluate(
        "window.bento.goTo?.(1) ?? document.querySelectorAll('.ed-thumb')[1]?.dispatchEvent(new MouseEvent('click', { bubbles: true }))",
    )?;
    sleep(300);
    pick(page, "m", false)?;
    raw_key(page, "k", "KeyK", 75, 3)?;
    sleep(300);
    let geo = page.evaluate(
        "(()=>{const t=document.querySelector('.ed-toast')?.getBoundingClientRect();const ctrl=[...document.querySelectorAll('button')].filter((b)=>/Slideshow|Zoom|%/.test(b.textContent+(b.getAttribute('aria-label')??'')+(b.title??''))&&b.offsetParent).map((b)=>b.getBoundingClientRect());const hit=t&&ctrl.some((c)=>t.left<c.right&&c.left<t.right&&t.top<c.bottom&&c.top<t.bottom);const canvas=document.querySelector('.ed-scroll').getBoundingClientRect();return t?{hit,topHalf:t.top<canvas.top+canvas.height/2}:null})()",
    )?;
    check(
        results,
        geo.is_object() && geo["hit"] == json!(false) && geo["topHalf"] == json!(true),
        format!("a toast docks at the top of the canvas, clear of Slideshow and zoom ({geo})"),
    );
    page.evaluate(
        "(()=>{const t=document.createElement('div');t.className='ed-toast show';t.dataset.kind='morph';t.textContent='offer';document.querySelector('.ed-toast')?.remove();document.body.appendChild(t);return true})()",
    )?;
    page.evaluate("(()=>{document.activeElement?.blur();return true})()")?;
    for _ in 0..3 {
        escape(page)?;
    }
    sleep(200);
    click_tab(page, 1)?;
    click_expr(
        page,
        "([...document.querySelectorAll('.ed-props [data-value=\"morph\"]')].find((e)=>e.offsetParent&&e.getBoundingClientRect().width>0))",
        4000,
    )?;
    sleep(300);
    let morph_toasts =
        page.evaluate("document.querySelectorAll('.ed-toast[data-kind=\"morph\"]').length")?;
    check(
        results,
        morph_toasts == json!(0),
        "once the slide uses Morph, the morph offer is gone",
    );
    page.evaluate(
        "(()=>{const t=document.createElement('div');t.className='ed-toast show';t.textContent='x';document.body.appendChild(t);return true})()",
    )?;
    raw_key(page, "F5", "F5", 116, 8)?;
    sleep(500);
    let toasts = page.evaluate("document.querySelectorAll('.ed-toast').length")?;
    check(
        results,
        toasts == json!(0),
        "presenting clears any toast: none is drawn over the show",
    );
    for _ in 0..4 {
        if page.evaluate("document.querySelectorAll('.bento-present-overlay').length")? == json!(0) {
            break;
        }
        escape(page)?;
        sleep(400);
    }
    Ok(())
}

fn section5(page: &mut Page, results: &mut Vec<(bool, String)>) -> io::Result<()> {
    let mut deck = row_deck().as_array().cloned().unwrap_or_default();
    deck.push(rect("z", 900.0, 600.0, 100.0, 100.0, json!({})));
    load(page, &json!(deck), &json!([]))?;
    let stage = page.evaluate(
        "(()=>{const e=document.querySelector('.ed-stage-scale');if(!e)return null;const r=e.getBoundingClientRect();return {x:r.x,y:r.y}})()",
    )?;
    if let (Some(x), Some(y)) = (stage["x"].as_f64(), stage["y"].as_f64()) {
        let _ = click_at(page, x + 5.0, y + 5.0);
    }
    raw_key(page, "a", "KeyA", 65, 2)?;
    sleep(250);
    let selection = page.evaluate("window.bento.selection")?;
    let mut selected: Vec<String> = selection
        .as_array()
        .map(|array| {
            array
                .iter()
                .map(|item| item.as_str().unwrap_or("").to_string())
                .collect()
        })
        .unwrap_or_default();
    selected.sort();
    check(
        results,
        selected == vec!["row".to_string(), "z".to_string()],
        format!(
            "⌘A selects the top-level elements — the frame, not its children ({selection})"
        ),
    );
    raw_key(page, "k", "KeyK", 75, 2)?;
    sleep(250);
    type_text(page, "select all")?;
    sleep(150);
    let offered =
        page.evaluate("document.querySelectorAll('.ed-cmdk-list [data-cmd=\"select-all\"]').length")?;
    check(results, offered == json!(1), "⌘K offers Select all");
    escape(page)?;
    sleep(150);
    pick(page, "z", false)?;
    click_tab(page, 0)?;
    fill_expr(
        page,
        "([...document.querySelectorAll('.ed-props input[aria-label=\"W\"], .ed-props input[aria-label=\"Width\"]')][0])",
        "150",
    )?;
    enter(page)?;
    sleep(250);
    let focus_out = page.evaluate("!document.activeElement?.closest('.ed-props')")? == true;
    let width = el(page, "z", 0)?
        .map(|value| value["w"].as_f64().unwrap_or(-1.0))
        .unwrap_or(-1.0);
    check(
        results,
        width == 150.0 && focus_out,
        "Enter commits the width and hands the keyboard back to the canvas",
    );
    let n0 = page.evaluate("window.bento.doc.slides[0].elements.length")?;
    raw_key(page, "d", "KeyD", 68, 2)?;
    sleep(250);
    let n1 = page.evaluate("window.bento.doc.slides[0].elements.length")?;
    let n0 = n0.as_u64().unwrap_or(0);
    check(
        results,
        n1 == json!(n0 + 1),
        "…so ⌘D right after duplicates",
    );
    Ok(())
}

fn locale_deck() -> Value {
    json!([
        rect("row", 100.0, 280.0, 700.0, 190.0, json!({"layout":{"dir":"row","gap":20,"pad":[20,20,20,20],"hug":true}})),
        rect("card", 120.0, 300.0, 300.0, 150.0, json!({"parentId":"row","layout":{"dir":"col","gap":8,"pad":[12,12,12,12],"hug":true}})),
        text("t", 132.0, 312.0, "Revenue grew", json!({"parentId":"card","fx":{"loop":{"type":"dash-march"}}})),
        rect("loose", 900.0, 500.0, 200.0, 100.0, json!({"fx":{"enter":"fade"},"link":"s1"})),
    ])
}

fn locale_more() -> Value {
    json!([{
        "id":"s2","background":"#ffffff","transition":"morph","notes":"",
        "elements":[rect("loose", 600.0, 300.0, 200.0, 100.0, json!({}))]
    }])
}

fn section_fit(shell_url: &str, locale: &str, results: &mut Vec<(bool, String)>) -> io::Result<()> {
    let (browser, mut page) = boot(shell_url, locale, 1280)?;
    load(&mut page, &locale_deck(), &locale_more())?;
    let mut cut: Vec<String> = Vec::new();
    let mut wrapped: Vec<String> = Vec::new();
    for id in ["row", "card", "t", "loose"] {
        pick(&mut page, id, false)?;
        for tab_index in [0usize, 1, 2] {
            click_tab(&mut page, tab_index)?;
            let found = page.evaluate(
                "(()=>({cut:[...document.querySelectorAll('.ed-props .ed-seg-text button')].filter((b)=>b.offsetParent&&b.scrollWidth>b.clientWidth+1).map((b)=>b.textContent),wrapped:[...document.querySelectorAll('.ed-props .ed-row > span:first-child')].filter((s)=>s.offsetParent&&!s.parentElement.classList.contains('ed-row-stack')&&s.offsetHeight>(parseFloat(getComputedStyle(s).lineHeight)||14)+1).map((s)=>s.textContent)}))()",
            )?;
            if let Some(items) = found["cut"].as_array() {
                cut.extend(items.iter().map(|item| item.as_str().unwrap_or("").to_string()));
            }
            if let Some(items) = found["wrapped"].as_array() {
                wrapped.extend(items.iter().map(|item| item.as_str().unwrap_or("").to_string()));
            }
        }
    }
    check(
        results,
        cut.is_empty(),
        if cut.is_empty() {
            format!("[{locale}] no segmented control cuts a word")
        } else {
            format!("[{locale}] no segmented control cuts a word: {}", unique(&cut).join(", "))
        },
    );
    check(
        results,
        wrapped.is_empty(),
        if wrapped.is_empty() {
            format!("[{locale}] no caption beside its control wraps")
        } else {
            format!("[{locale}] no caption beside its control wraps: {}", unique(&wrapped).join(", "))
        },
    );
    if locale == "en-US" {
        pick(&mut page, "loose", false)?;
        page.evaluate(
            "document.querySelectorAll('.ed-thumb')[1]?.dispatchEvent(new MouseEvent('click', { bubbles: true }))",
        )?;
        sleep(300);
        pick(&mut page, "loose", false)?;
        click_tab(&mut page, 1)?;
        let chip = page.evaluate(
            "(()=>{const b=document.querySelector('.ed-props .ed-morph-pick-btn');return b?{h:b.getBoundingClientRect().height,svg:!!b.querySelector('svg'),one:!!b.querySelector('.ed-morph-pick-txt')}:null})()",
        )?;
        check(
            results,
            chip["svg"] == json!(true)
                && chip["one"] == json!(true)
                && chip["h"].as_f64().is_some_and(|height| height <= 28.0),
            format!("Morph with is a one-line chip with a chevron ({chip})"),
        );
    }
    page.command("Page.close", json!({}))?;
    drop(browser);
    Ok(())
}

fn unique(items: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for item in items {
        if !out.contains(item) {
            out.push(item.clone());
        }
    }
    out
}

fn section_names(shell_url: &str, results: &mut Vec<(bool, String)>) -> io::Result<()> {
    let (browser, mut page) = boot(shell_url, "en-US", 1440)?;
    load(
        &mut page,
        &json!([
            rect("row", 100.0, 280.0, 700.0, 190.0, json!({"layout":{"dir":"row","gap":20,"pad":[20,20,20,20],"hug":true}})),
            rect("card", 120.0, 300.0, 300.0, 150.0, json!({"parentId":"row","layout":{"dir":"col","gap":8,"pad":[12,12,12,12],"hug":true}})),
            text("t", 132.0, 312.0, "Revenue", json!({"parentId":"card"})),
        ]),
        &json!([]),
    )?;
    let labels = page.evaluate(
        "Object.fromEntries([...document.querySelectorAll('.ed-layer')].map((r)=>[r.dataset.id,r.querySelector('.ed-layer-label')?.textContent]))",
    )?;
    check(
        results,
        labels["row"] == json!("Row") && labels["card"] == json!("Card · Revenue"),
        format!(
            "Layers name the row by its direction and the card by its text ({} / {})",
            labels["row"].as_str().unwrap_or("undefined"),
            labels["card"].as_str().unwrap_or("undefined")
        ),
    );
    pick(&mut page, "row", false)?;
    let header = page.evaluate("document.querySelector('.ed-props')?.textContent ?? ''")?;
    check(
        results,
        header.as_str().unwrap_or("").contains("Row"),
        "and so does the inspector header",
    );
    load(
        &mut page,
        &json!([rect("k", 200.0, 200.0, 200.0, 100.0, json!({}))]),
        &json!([]),
    )?;
    pick(&mut page, "k", false)?;
    raw_key(&mut page, "k", "KeyK", 75, 3)?;
    sleep(300);
    let toast = page.evaluate("document.querySelector('.ed-toast')?.textContent ?? ''")?;
    let toast = toast.as_str().unwrap_or("").to_string();
    page.evaluate(
        "document.querySelector('.ed-layer[data-id=\"k\"]')?.dispatchEvent(new MouseEvent('click', { bubbles: true }))",
    )?;
    sleep(300);
    let head = page.evaluate("document.querySelector('.ed-props .ed-comp-name')?.textContent ?? ''")?;
    let head = head.as_str().unwrap_or("").to_string();
    check(
        results,
        !head.is_empty() && toast.contains(&head),
        format!(
            "the toast and the header name the component alike (\"{head}\" in \"{}\"…)",
            toast.chars().take(40).collect::<String>()
        ),
    );
    click_selector(&mut page, ".ed-props .ed-comp-name")?;
    sleep(150);
    let field = page.evaluate("document.querySelectorAll('.ed-props .ed-comp-name-field').length")?;
    check(
        results,
        field == json!(1),
        "a click on the name makes it a field",
    );
    fill_expr(&mut page, "document.querySelector('.ed-props .ed-comp-name-field')", "Stat card")?;
    enter(&mut page)?;
    sleep(300);
    let after = page.evaluate(
        "(()=>({field:document.querySelectorAll('.ed-props .ed-comp-name-field').length,name:document.querySelector('.ed-props .ed-comp-name')?.textContent ?? null}))()",
    )?;
    check(
        results,
        after["field"] == json!(0) && after["name"] == json!("Stat card"),
        format!("Enter renames it and it reads as text again ({after})"),
    );
    let errors = exceptions(&mut page);
    page.command("Page.close", json!({}))?;
    drop(browser);
    if !errors.is_empty() {
        return Err(invalid(format!("page errors: {}", errors.join(" | "))));
    }
    Ok(())
}

pub fn handles(command: &str) -> bool {
    command == "test-slides-polish3-browser"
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

    let (browser, mut page) = boot(&shell_url, "en-US", 1440)?;

    println!("\n1. reorder inside an auto-layout frame\n");
    if let Err(error) = section1(&mut page, &mut results) {
        check(&mut results, false, format!("threw: {}", first_line(&error)));
    }
    println!("\n2. ⇧A on overlapping copies\n");
    if let Err(error) = section2(&mut page, &mut results) {
        check(&mut results, false, format!("threw: {}", first_line(&error)));
    }
    println!("\n3. several frame children selected\n");
    if let Err(error) = section3(&mut page, &mut results) {
        check(&mut results, false, format!("threw: {}", first_line(&error)));
    }
    println!("\n4. toasts stay off the controls; the morph offer goes when answered\n");
    if let Err(error) = section4(&mut page, &mut results) {
        check(&mut results, false, format!("threw: {}", first_line(&error)));
    }
    println!("\n5. Select all, and Enter hands the keys back\n");
    if let Err(error) = section5(&mut page, &mut results) {
        check(&mut results, false, format!("threw: {}", first_line(&error)));
    }
    let errors = exceptions(&mut page);
    page.command("Page.close", json!({}))?;
    drop(browser);
    check(
        &mut results,
        errors.is_empty(),
        if errors.is_empty() {
            "no page errors".to_string()
        } else {
            format!("no page errors: {}", errors.join(" | "))
        },
    );

    println!("\n6, 7, 10. nothing cut, nothing wrapped (en, de, pt at 1280)\n");
    for locale in ["en-US", "de-DE", "pt-BR"] {
        if let Err(error) = section_fit(&shell_url, locale, &mut results) {
            check(&mut results, false, format!("threw: {}", first_line(&error)));
        }
    }

    println!("\n8, 9. names that tell levels and components apart\n");
    if let Err(error) = section_names(&shell_url, &mut results) {
        check(&mut results, false, format!("threw: {}", first_line(&error)));
    }

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let total = results.len();
    let failed = total - passed;
    if machine {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "command":"test-slides-polish3-browser",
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
            "{failed} slides polish3 browser checks failed"
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_polish3_pins_the_complete_original() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(handles("test-slides-polish3-browser"));
        assert!(!handles("test-slides-ux-craft-browser"));
        assert_eq!(normalized_hash(&root.join(SOURCE)).unwrap(), PIN);
    }
}
