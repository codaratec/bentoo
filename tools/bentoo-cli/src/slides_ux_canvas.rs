// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The Bento authors
//! Native counterpart of the UX-audit canvas packaged editor rig.
//! The original wrapper is pinned; the packaged slides editor is driven over
//! CDP with real pointer and keyboard input, without Playwright, Node or a
//! JavaScript host process.
use crate::browser::{Browser, Page};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::Path,
    thread,
    time::Duration,
};

const SOURCE: &str = "scripts/test-slides-ux-canvas-browser.mjs";
const PIN: &str = "5dff706917a17355b306ccacab227cc9e70f0f8fc4f49cb616c99bd29348a8b0";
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
            "slides ux-canvas original source changed; review its complete body before updating the pin",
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

fn dblclick_at(page: &mut Page, x: f64, y: f64) -> io::Result<()> {
    mouse(page, "mouseMoved", x, y, "none", 0, 0, 1)?;
    for count in [1, 2] {
        mouse(page, "mousePressed", x, y, "left", 1, 0, count)?;
        mouse(page, "mouseReleased", x, y, "left", 0, 0, count)?;
    }
    Ok(())
}

fn drag(
    page: &mut Page,
    from: (f64, f64),
    to: (f64, f64),
    steps: u32,
    modifiers: u32,
) -> io::Result<()> {
    mouse(page, "mouseMoved", from.0, from.1, "none", 0, modifiers, 1)?;
    mouse(page, "mousePressed", from.0, from.1, "left", 1, modifiers, 1)?;
    for step in 1..=steps {
        let t = f64::from(step) / f64::from(steps);
        mouse(
            page,
            "mouseMoved",
            from.0 + (to.0 - from.0) * t,
            from.1 + (to.1 - from.1) * t,
            "none",
            1,
            modifiers,
            1,
        )?;
        sleep(16);
    }
    mouse(page, "mouseReleased", to.0, to.1, "left", 0, modifiers, 1)?;
    sleep(300);
    Ok(())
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

fn chord(page: &mut Page, modifiers: u32, name: &str, code: &str, vk: u32) -> io::Result<()> {
    let mods = [
        ("Control", "ControlLeft", 17u32, 2u32),
        ("Meta", "MetaLeft", 91, 4),
        ("Shift", "ShiftLeft", 16, 8),
    ];
    let mut active = 0u32;
    let mut pressed: Vec<(&str, &str, u32, u32)> = Vec::new();
    for (n, c, v, bit) in mods {
        if modifiers & bit != 0 {
            active |= bit;
            key_event(page, "rawKeyDown", n, c, v, active)?;
            pressed.push((n, c, v, bit));
        }
    }
    key_event(page, "rawKeyDown", name, code, vk, modifiers)?;
    key_event(page, "keyUp", name, code, vk, modifiers)?;
    while let Some((n, c, v, bit)) = pressed.pop() {
        active &= !bit;
        key_event(page, "keyUp", n, c, v, active)?;
    }
    Ok(())
}

fn key_info(ch: char) -> Option<(String, String, u32)> {
    if ch.is_ascii_lowercase() {
        let upper = ch.to_ascii_uppercase();
        return Some((
            ch.to_string(),
            format!("Key{upper}"),
            upper as u32,
        ));
    }
    if ch.is_ascii_uppercase() {
        return Some((ch.to_string(), format!("Key{ch}"), ch as u32));
    }
    if ch.is_ascii_digit() {
        return Some((ch.to_string(), format!("Digit{ch}"), ch as u32));
    }
    match ch {
        ' ' => Some((" ".into(), "Space".into(), 32)),
        '[' => Some(("[".into(), "BracketLeft".into(), 219)),
        '-' => Some(("-".into(), "Minus".into(), 189)),
        _ => None,
    }
}

fn char_key(page: &mut Page, ch: char) -> io::Result<()> {
    let (key, code, vk) =
        key_info(ch).ok_or_else(|| invalid(format!("no key mapping for {ch:?}")))?;
    let text = ch.to_string();
    page.command(
        "Input.dispatchKeyEvent",
        json!({
            "type":"keyDown","key":key,"code":code,
            "windowsVirtualKeyCode":vk,"nativeVirtualKeyCode":vk,"modifiers":0,
            "text":text,"unmodifiedText":text
        }),
    )?;
    page.command(
        "Input.dispatchKeyEvent",
        json!({
            "type":"keyUp","key":key,"code":code,
            "windowsVirtualKeyCode":vk,"nativeVirtualKeyCode":vk,"modifiers":0
        }),
    )?;
    Ok(())
}

fn type_string(page: &mut Page, text: &str) -> io::Result<()> {
    for ch in text.chars() {
        char_key(page, ch)?;
    }
    Ok(())
}

fn escape(page: &mut Page) -> io::Result<()> {
    raw_key(page, "Escape", "Escape", 27, 0)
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

fn rect_value(id: &str, x: f64, y: f64, w: f64, h: f64, extra: Value) -> Value {
    let mut value = json!({
        "id":id,"type":"shape","shape":"rect","x":x,"y":y,"w":w,"h":h,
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

fn text_value(id: &str, x: f64, y: f64, w: f64, h: f64, html: &str, extra: Value) -> Value {
    let mut value = json!({
        "id":id,"type":"text","x":x,"y":y,"w":w,"h":h,"rotation":0,"opacity":1,
        "html":html,"fontSize":32,"fontFamily":"system-ui","fontWeight":400,
        "color":"#111111","align":"left","valign":"top","lineHeight":1.2
    });
    if let (Some(object), Some(extra)) = (value.as_object_mut(), extra.as_object()) {
        for (key, item) in extra {
            object.insert(key.clone(), item.clone());
        }
    }
    value
}

fn frame_value(
    id: &str,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    layout: Value,
) -> Value {
    let mut layout_map = Map::new();
    layout_map.insert("dir".into(), json!("row"));
    layout_map.insert("gap".into(), json!(20));
    layout_map.insert("pad".into(), json!([10, 10, 10, 10]));
    if let Some(extra) = layout.as_object() {
        for (key, item) in extra {
            layout_map.insert(key.clone(), item.clone());
        }
    }
    rect_value(
        id,
        x,
        y,
        w,
        h,
        json!({"fill":"#eeeeee","layout":Value::Object(layout_map)}),
    )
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
        json!({"source":"try{localStorage.setItem('bento-slideshow-started','1')}catch(e){}\ntry{localStorage.setItem('bento-notes-open','1')}catch(e){}\nwindow.__clips=[];const clip=navigator.clipboard??{};Object.defineProperty(navigator,'clipboard',{configurable:true,value:Object.assign(Object.create(Object.getPrototypeOf(clip)??Object.prototype),clip,{writeText:(t)=>{window.__clips.push(String(t));return Promise.resolve()},readText:()=>Promise.resolve(window.__clips.at(-1)??'')})});"}),
    )?;
    page.set_mock_routes(vec![])?;
    let nav = page.command("Page.navigate", json!({"url": shell_url}))?;
    if !nav["errorText"].is_null() {
        return Err(invalid(format!("navigation failed: {}", nav["errorText"])));
    }
    page.wait("!!window.bento?.doc && !!document.querySelector('.ed-props .ed-tabs')")?;
    Ok((browser, page))
}

fn load(page: &mut Page, elements: Value, more: Value) -> io::Result<()> {
    page.evaluate(&js(
        r#"(([els,more])=>{const d=JSON.parse(JSON.stringify(window.bento.doc));d.slides=[{id:'s1',background:'#ffffff',transition:'none',notes:'',elements:els},...more];window.bento.loadDoc(JSON.stringify(d));return true})(@@args@@)"#,
        &[("args", json!([elements, more]))],
    ))?;
    sleep(350);
    Ok(())
}

fn els(page: &mut Page, slide: usize) -> io::Result<Vec<Value>> {
    let value = page.evaluate(&format!(
        "JSON.parse(JSON.stringify(window.bento.doc.slides[{slide}].elements))"
    ))?;
    Ok(value.as_array().cloned().unwrap_or_default())
}

fn el(page: &mut Page, id: &str) -> io::Result<Value> {
    let all = els(page, 0)?;
    Ok(all
        .into_iter()
        .find(|e| e["id"] == json!(id))
        .unwrap_or(Value::Null))
}

fn selection(page: &mut Page) -> io::Result<Vec<String>> {
    let value = page.evaluate("window.bento.selection")?;
    Ok(value
        .as_array()
        .map(|items| {
            items
                .iter()
                .map(|v| v.as_str().unwrap_or("").to_string())
                .collect()
        })
        .unwrap_or_default())
}

fn node_box(page: &mut Page, id: &str) -> io::Result<(f64, f64, f64, f64)> {
    let expression = format!("document.querySelector({})", json!(format!(".ed-stage-scale [data-el-id=\"{id}\"]")));
    box_of(page, &expression)?.ok_or_else(|| invalid(format!("missing node {id}")))
}

fn centre(page: &mut Page, id: &str, dx: f64, dy: f64) -> io::Result<(f64, f64)> {
    let (x, y, w, h) = node_box(page, id)?;
    Ok((x + w / 2.0 + dx, y + h / 2.0 + dy))
}

fn deselect(page: &mut Page) -> io::Result<()> {
    page.evaluate("document.activeElement?.blur()")?;
    for _ in 0..3 {
        escape(page)?;
    }
    sleep(150);
    Ok(())
}

fn pick(page: &mut Page, id: &str, add: bool) -> io::Result<()> {
    page.evaluate(&js(
        r#"(([id,add])=>document.querySelector(`.ed-layer[data-id="${id}"]`)?.dispatchEvent(new MouseEvent('click',{bubbles:true,shiftKey:add})))(@@args@@)"#,
        &[("args", json!([id, add]))],
    ))?;
    sleep(200);
    Ok(())
}

fn paste(page: &mut Page) -> io::Result<()> {
    page.evaluate(
        "(()=>{const dt=new DataTransfer();dt.setData('text/plain',window.__clips.at(-1)??'');document.dispatchEvent(new ClipboardEvent('paste',{clipboardData:dt,bubbles:true}));return true})()",
    )?;
    sleep(300);
    Ok(())
}

fn to_client(page: &mut Page, x: f64, y: f64) -> io::Result<(f64, f64)> {
    let value = page.evaluate(&js(
        "(([x,y])=>{const r=document.querySelector('.ed-stage-scale').getBoundingClientRect();const k=r.width/window.bento.doc.size.width;return [r.left+x*k,r.top+y*k]})(@@args@@)",
        &[("args", json!([x, y]))],
    ))?;
    Ok((
        value[0].as_f64().unwrap_or(f64::NAN),
        value[1].as_f64().unwrap_or(f64::NAN),
    ))
}

fn num(value: &Value) -> f64 {
    value.as_f64().unwrap_or(f64::NAN)
}

fn kids_of<'a>(all: &'a [Value], fid: &str) -> Vec<&'a Value> {
    all.iter()
        .filter(|e| e["parentId"] == json!(fid) && !e["parentId"].is_null())
        .collect()
}

fn card() -> Vec<Value> {
    vec![
        frame_value("f", 100.0, 100.0, 400.0, 120.0, json!({})),
        rect_value("c1", 110.0, 110.0, 100.0, 100.0, json!({"parentId":"f"})),
        text_value("c2", 230.0, 110.0, 200.0, 60.0, "Card", json!({"parentId":"f"})),
    ]
}

fn inner_box(all: &[Value], fid: &str) -> Option<(f64, f64, f64, f64)> {
    let frame = all.iter().find(|e| e["id"] == json!(fid))?;
    let pad: Vec<f64> = frame["layout"]["pad"]
        .as_array()
        .map(|items| items.iter().map(num).collect())
        .unwrap_or_default();
    if pad.len() < 4 {
        return None;
    }
    let (t, r, b, l) = (pad[0], pad[1], pad[2], pad[3]);
    let (x, y, w, h) = (
        num(&frame["x"]),
        num(&frame["y"]),
        num(&frame["w"]),
        num(&frame["h"]),
    );
    Some((x + l, y + t, x + w - r, y + h - b))
}

fn fits(all: &[Value], fid: &str, across: bool) -> bool {
    let Some((x0, y0, x1, y1)) = inner_box(all, fid) else {
        return false;
    };
    kids_of(all, fid).iter().all(|k| {
        let kx = num(&k["x"]);
        let ky = num(&k["y"]);
        let kw = num(&k["w"]);
        let kh = num(&k["h"]);
        kx >= x0 - 0.5 && kx + kw <= x1 + 0.5 && (across || (ky >= y0 - 0.5 && ky + kh <= y1 + 0.5))
    })
}

fn card_in(id: &str, x: f64) -> Vec<Value> {
    let tid = format!("{id}t");
    vec![
        frame_value(id, x, 100.0, 200.0, 160.0, json!({"dir":"col"})),
        text_value(&tid, x + 10.0, 110.0, 180.0, 50.0, &id.to_uppercase(), json!({"parentId":id})),
    ]
}

fn row_of() -> Vec<Value> {
    let mut out = vec![frame_value(
        "row",
        100.0,
        100.0,
        700.0,
        160.0,
        json!({"gap":30,"pad":[0,0,0,0],"hug":true}),
    )];
    for (id, x) in [("k1", 100.0), ("k2", 330.0), ("k3", 560.0)] {
        let mut parts = card_in(id, x);
        let mut first = parts.remove(0);
        first["parentId"] = json!("row");
        out.push(first);
        out.extend(parts);
    }
    out
}

pub fn handles(command: &str) -> bool {
    command == "test-slides-ux-canvas-browser"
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
    let mut errors: Vec<String> = Vec::new();

    println!("\n1. press-and-drag an unselected element\n");
    {
        let (browser, mut page) = boot(&shell_url)?;
        load(
            &mut page,
            json!([
                rect_value("a", 200.0, 200.0, 200.0, 150.0, json!({})),
                rect_value("b", 700.0, 200.0, 200.0, 150.0, json!({"fill":"#0000ff"}))
            ]),
            json!([]),
        )?;
        deselect(&mut page)?;
        errors.extend(exceptions(&mut page));
        let e0 = errors.len();
        let from = centre(&mut page, "a", 0.0, 0.0)?;
        drag(&mut page, from, (from.0 + 120.0, from.1 + 60.0), 12, 0)?;
        let a1 = el(&mut page, "a")?;
        check(
            &mut results,
            num(&a1["x"]) > 250.0 && num(&a1["y"]) > 220.0,
            format!(
                "the element moved with the first press (x {}, y {})",
                a1["x"], a1["y"]
            ),
        );
        errors.extend(exceptions(&mut page));
        check(
            &mut results,
            errors.len() == e0,
            format!(
                "nothing threw while dragging ({})",
                errors.get(e0).cloned().unwrap_or_else(|| "none".into())
            ),
        );
        deselect(&mut page)?;
        let from_b = centre(&mut page, "b", 0.0, 0.0)?;
        click_at(&mut page, from_b.0, from_b.1)?;
        sleep(300);
        check(
            &mut results,
            el(&mut page, "b")?["x"] == json!(700),
            "a plain click still only selects (no stuck drag)",
        );

        println!("\n2. typing at a selected text box\n");
        load(
            &mut page,
            json!([text_value("t", 200.0, 100.0, 600.0, 80.0, "", json!({"placeholder":"Click to add title"}))]),
            json!([]),
        )?;
        deselect(&mut page)?;
        {
            let at = centre(&mut page, "t", 0.0, 0.0)?;
            click_at(&mut page, at.0, at.1)?;
        }
        sleep(250);
        check(
            &mut results,
            selection(&mut page)?.join(",") == "t",
            "one click selects the placeholder",
        );
        type_string(&mut page, "Revenue")?;
        escape(&mut page)?;
        sleep(250);
        let after2 = els(&mut page, 0)?;
        check(
            &mut results,
            after2.len() == 1,
            format!("no rectangle was inserted ({} elements)", after2.len()),
        );
        check(
            &mut results,
            after2
                .first()
                .and_then(|e| e["html"].as_str())
                .is_some_and(|html| html.contains("Revenue")),
            format!(
                "the words went into the box ({})",
                after2.first().map(|e| e["html"].to_string()).unwrap_or_default()
            ),
        );
        load(
            &mut page,
            json!([text_value("t", 200.0, 100.0, 600.0, 80.0, "Hello", json!({}))]),
            json!([]),
        )?;
        deselect(&mut page)?;
        {
            let at = centre(&mut page, "t", 0.0, 0.0)?;
            click_at(&mut page, at.0, at.1)?;
        }
        sleep(250);
        chord(&mut page, 8, "A", "KeyA", 65)?;
        sleep(300);
        check(
            &mut results,
            els(&mut page, 0)?
                .iter()
                .any(|e| e.get("layout").is_some_and(|v| !v.is_null())),
            "⇧A on a selected text box still wraps it in a frame",
        );
        load(
            &mut page,
            json!([text_value("t", 200.0, 100.0, 600.0, 80.0, "Hello", json!({}))]),
            json!([]),
        )?;
        deselect(&mut page)?;
        {
            let at = centre(&mut page, "t", 0.0, 0.0)?;
            click_at(&mut page, at.0, at.1)?;
        }
        sleep(250);
        let left_open = |page: &mut Page| -> io::Result<bool> {
            let value = page.evaluate(
                "(()=>{const s=document.querySelector('.ed-sidebar');return !!s&&s.getBoundingClientRect().width>0})()",
            )?;
            Ok(value == json!(true))
        };
        let was_open = left_open(&mut page)?;
        raw_key(&mut page, "[", "BracketLeft", 219, 0)?;
        sleep(300);
        let now_open = left_open(&mut page)?;
        let first_html = els(&mut page, 0)?
            .first()
            .and_then(|e| e["html"].as_str())
            .unwrap_or("")
            .to_string();
        check(
            &mut results,
            now_open != was_open && first_html == "Hello",
            "[ on a selected text box toggles the slide list, and types no bracket",
        );
        raw_key(&mut page, "[", "BracketLeft", 219, 0)?;
        sleep(300);

        println!("\n3. a frame is one unit\n");
        load(&mut page, json!(card()), json!([]))?;
        deselect(&mut page)?;
        pick(&mut page, "f", false)?;
        chord(&mut page, 4, "d", "KeyD", 68)?;
        sleep(300);
        let all = els(&mut page, 0)?;
        let dup = all
            .iter()
            .find(|e| e.get("layout").is_some_and(|v| !v.is_null()) && e["id"] != json!("f"))
            .cloned();
        let dup_kids = dup
            .as_ref()
            .map(|d| kids_of(&all, d["id"].as_str().unwrap_or("")).len())
            .unwrap_or(0);
        check(
            &mut results,
            dup.is_some() && dup_kids == 2,
            format!("⌘D on a frame copies its two children into the copy ({dup_kids})"),
        );
        check(
            &mut results,
            kids_of(&all, "f").len() == 2,
            "the original keeps its own two",
        );
        let dup_id = dup.map(|d| d["id"].as_str().unwrap_or("").to_string()).unwrap_or_default();
        check(
            &mut results,
            selection(&mut page)?.join(",") == dup_id,
            "the copy of the frame is what is selected",
        );
        load(&mut page, json!(card()), json!([]))?;
        deselect(&mut page)?;
        pick(&mut page, "f", false)?;
        chord(&mut page, 4, "c", "KeyC", 67)?;
        sleep(150);
        paste(&mut page)?;
        let all = els(&mut page, 0)?;
        let pasted = all
            .iter()
            .find(|e| e.get("layout").is_some_and(|v| !v.is_null()) && e["id"] != json!("f"))
            .cloned();
        let pasted_kids = pasted
            .as_ref()
            .map(|p| kids_of(&all, p["id"].as_str().unwrap_or("")).len())
            .unwrap_or(0);
        check(
            &mut results,
            pasted.is_some() && pasted_kids == 2,
            format!("⌘C ⌘V of a frame pastes its children inside the pasted frame ({pasted_kids})"),
        );
        load(&mut page, json!(card()), json!([]))?;
        deselect(&mut page)?;
        pick(&mut page, "f", false)?;
        {
            let (cx, cy, cw, ch) = node_box(&mut page, "c2")?;
            let (_fx, fy, _fw, fh) = node_box(&mut page, "f")?;
            let gx = cx + cw / 2.0;
            let gy = (cy + ch + fy + fh) / 2.0 - 4.0;
            key_event(&mut page, "rawKeyDown", "Meta", "MetaLeft", 91, 4)?;
            drag(&mut page, (gx, gy), (gx, gy + 200.0), 12, 4)?;
            key_event(&mut page, "keyUp", "Meta", "MetaLeft", 91, 0)?;
        }
        let all = els(&mut page, 0)?;
        let frames: Vec<&Value> = all
            .iter()
            .filter(|e| e.get("layout").is_some_and(|v| !v.is_null()))
            .collect();
        let frame_kids: Vec<String> = frames
            .iter()
            .map(|f| kids_of(&all, f["id"].as_str().unwrap_or("")).len().to_string())
            .collect();
        check(
            &mut results,
            frames.len() == 2 && frames.iter().all(|f| kids_of(&all, f["id"].as_str().unwrap_or("")).len() == 2),
            format!(
                "⌘-drag a frame: the copy left behind holds its own children ({})",
                frame_kids.join("/")
            ),
        );
        load(&mut page, json!(card()), json!([]))?;
        deselect(&mut page)?;
        pick(&mut page, "f", false)?;
        raw_key(&mut page, "Backspace", "Backspace", 8, 0)?;
        sleep(250);
        let left = els(&mut page, 0)?.len();
        check(
            &mut results,
            left == 0,
            format!("Delete on a frame takes its contents too ({left} left)"),
        );
        chord(&mut page, 4, "z", "KeyZ", 90)?;
        sleep(250);
        check(
            &mut results,
            els(&mut page, 0)?.len() == 3,
            "one ⌘Z brings the frame and its contents back",
        );
        load(
            &mut page,
            json!(card()),
            json!([{"id":"s2","background":"#fff","transition":"none","notes":"","elements":[]}]),
        )?;
        page.evaluate(
            "(()=>{document.querySelector('.ed-sidebar .ed-thumb')?.dispatchEvent(new MouseEvent('contextmenu',{bubbles:true,clientX:50,clientY:120}));return true})()",
        )?;
        sleep(200);
        page.evaluate(
            r#"(()=>{const row=[...document.querySelectorAll('.ed-ctxmenu button, .ed-ctxmenu [role=menuitem]')].find((b)=>/^Duplicate/.test(b.textContent.trim()));if(row){row.click();return true}return false})()"#,
        )?;
        sleep(300);
        let s1 = els(&mut page, 1)?;
        check(
            &mut results,
            s1.len() == 3 && kids_of(&s1, "f").len() == 2,
            format!(
                "a duplicated slide's frame still holds its children ({} elements)",
                s1.len()
            ),
        );

        println!("\n4. selection: outermost first, double-click in, Esc out\n");
        load(&mut page, json!(card()), json!([]))?;
        deselect(&mut page)?;
        {
            let at = centre(&mut page, "c1", 0.0, 0.0)?;
            click_at(&mut page, at.0, at.1)?;
        }
        sleep(250);
        check(
            &mut results,
            selection(&mut page)?.join(",") == "f",
            format!(
                "a click on a card's child picks the card ({})",
                selection(&mut page)?.join(",")
            ),
        );
        {
            let at = centre(&mut page, "c1", 0.0, 0.0)?;
            dblclick_at(&mut page, at.0, at.1)?;
        }
        sleep(250);
        check(
            &mut results,
            selection(&mut page)?.join(",") == "c1",
            format!(
                "a double-click goes in to the child ({})",
                selection(&mut page)?.join(",")
            ),
        );
        {
            let at = centre(&mut page, "c2", 0.0, 0.0)?;
            click_at(&mut page, at.0, at.1)?;
        }
        sleep(250);
        check(
            &mut results,
            selection(&mut page)?.join(",") == "c2",
            format!(
                "inside, a click picks a sibling ({})",
                selection(&mut page)?.join(",")
            ),
        );
        escape(&mut page)?;
        sleep(200);
        check(
            &mut results,
            selection(&mut page)?.join(",") == "f",
            format!(
                "Esc steps out to the frame ({})",
                selection(&mut page)?.join(",")
            ),
        );
        escape(&mut page)?;
        sleep(200);
        check(
            &mut results,
            selection(&mut page)?.is_empty(),
            "a second Esc deselects",
        );
        let fx0 = num(&el(&mut page, "f")?["x"]);
        let from_c2 = centre(&mut page, "c2", 0.0, 0.0)?;
        drag(&mut page, from_c2, (from_c2.0 + 100.0, from_c2.1), 12, 0)?;
        let all = els(&mut page, 0)?;
        let f_x = num(&all.iter().find(|e| e["id"] == json!("f")).unwrap_or(&Value::Null)["x"]);
        let c1_parent = all
            .iter()
            .find(|e| e["id"] == json!("c1"))
            .map(|e| e["parentId"].clone())
            .unwrap_or(Value::Null);
        check(
            &mut results,
            f_x > fx0 + 40.0 && c1_parent == json!("f"),
            format!("press-and-drag on a child moves the whole card (frame x {fx0} → {f_x})"),
        );
        {
            let mut row_cards = vec![frame_value(
                "row",
                100.0,
                100.0,
                700.0,
                160.0,
                json!({"gap":30,"pad":[0,0,0,0],"hug":true}),
            )];
            for (id, x) in [("k1", 100.0), ("k2", 330.0), ("k3", 560.0)] {
                let mut parts = card_in(id, x);
                let mut first = parts.remove(0);
                first["parentId"] = json!("row");
                row_cards.push(first);
                row_cards.extend(parts);
            }
            load(&mut page, json!(row_cards), json!([]))?;
            deselect(&mut page)?;
            {
                let at = centre(&mut page, "k2t", 0.0, 0.0)?;
                dblclick_at(&mut page, at.0, at.1)?;
            }
            sleep(250);
            check(
                &mut results,
                selection(&mut page)?.join(",") == "k2",
                format!(
                    "a double-click enters the row to the card ({})",
                    selection(&mut page)?.join(",")
                ),
            );
            let from = centre(&mut page, "k2t", 0.0, 0.0)?;
            let to = to_client(&mut page, 400.0, 560.0)?;
            drag(&mut page, from, to, 12, 0)?;
            let all = els(&mut page, 0)?;
            let k2 = all.iter().find(|e| e["id"] == json!("k2")).cloned().unwrap_or(Value::Null);
            let k2t_parent = all
                .iter()
                .find(|e| e["id"] == json!("k2t"))
                .map(|e| e["parentId"].clone())
                .unwrap_or(Value::Null);
            check(
                &mut results,
                k2.get("parentId").is_none_or(Value::is_null)
                    && num(&k2["y"]) > 300.0
                    && k2t_parent == json!("k2"),
                format!(
                    "pressed by its text and dragged past the row's edge, the card comes out (parent {}, y {})",
                    k2.get("parentId").map(|v| v.to_string()).unwrap_or("none".into()),
                    k2["y"]
                ),
            );
            let mut loose = row_of();
            for (k4, y) in card_in("k4", 300.0).into_iter().zip([450.0, 460.0]) {
                let mut e = k4;
                e["y"] = json!(y);
                loose.push(e);
            }
            load(&mut page, json!(loose), json!([]))?;
            deselect(&mut page)?;
            let from = centre(&mut page, "k4t", 0.0, 0.0)?;
            let over = to_client(&mut page, 450.0, 180.0)?;
            mouse(&mut page, "mouseMoved", from.0, from.1, "none", 0, 0, 1)?;
            mouse(&mut page, "mousePressed", from.0, from.1, "left", 1, 0, 1)?;
            key_event(&mut page, "rawKeyDown", "Meta", "MetaLeft", 91, 4)?;
            for i in 1..=12 {
                let t = f64::from(i) / 12.0;
                mouse(
                    &mut page,
                    "mouseMoved",
                    from.0 + (over.0 - from.0) * t,
                    from.1 + (over.1 - from.1) * t,
                    "none",
                    1,
                    4,
                    1,
                )?;
                sleep(16);
            }
            mouse(&mut page, "mouseReleased", over.0, over.1, "left", 0, 4, 1)?;
            key_event(&mut page, "keyUp", "Meta", "MetaLeft", 91, 0)?;
            sleep(300);
            let all = els(&mut page, 0)?;
            let k4 = all.iter().find(|e| e["id"] == json!("k4")).cloned().unwrap_or(Value::Null);
            let k4_free = k4.get("parentId").is_none_or(Value::is_null);
            check(
                &mut results,
                k4_free && num(&k4["y"]) < 300.0 && all.len() == 9,
                format!(
                    "⌘ held: the card moves over the row and stays out (y {}, {} elements)",
                    k4["y"],
                    all.len()
                ),
            );
            check(
                &mut results,
                selection(&mut page)?.join(",") == "k4",
                "the card is still selected",
            );
            let again = centre(&mut page, "k4t", 0.0, 0.0)?;
            let k4_x = num(&k4["x"]);
            drag(&mut page, again, (again.0 + 160.0, again.1 + 220.0), 12, 0)?;
            let moved_x = num(&el(&mut page, "k4")?["x"]);
            check(
                &mut results,
                moved_x > k4_x + 60.0,
                format!("the next plain drag, by its text again, moves it (x {k4_x} → {moved_x})"),
            );
        }
        load(&mut page, json!(card()), json!([]))?;
        deselect(&mut page)?;
        {
            let (fx, fy, fw, fh) = node_box(&mut page, "f")?;
            drag(
                &mut page,
                (fx - 30.0, fy - 30.0),
                (fx + fw + 30.0, fy + fh + 30.0),
                12,
                0,
            )?;
            check(
                &mut results,
                selection(&mut page)?.join(",") == "f",
                format!(
                    "a marquee over a card picks the card, not its contents ({})",
                    selection(&mut page)?.join(",")
                ),
            );
        }
        load(&mut page, json!(card()), json!([]))?;
        deselect(&mut page)?;
        pick(&mut page, "f", false)?;
        pick(&mut page, "c1", true)?;
        chord(&mut page, 8, "A", "KeyA", 65)?;
        sleep(300);
        let all = els(&mut page, 0)?;
        let outer = all
            .iter()
            .find(|e| e.get("layout").is_some_and(|v| !v.is_null()) && e["id"] != json!("f"))
            .cloned();
        let outer_id = outer
            .as_ref()
            .map(|e| e["id"].as_str().unwrap_or("").to_string())
            .unwrap_or_default();
        let f_parent = all
            .iter()
            .find(|e| e["id"] == json!("f"))
            .map(|e| e["parentId"].clone())
            .unwrap_or(Value::Null);
        let c1_parent = all
            .iter()
            .find(|e| e["id"] == json!("c1"))
            .map(|e| e["parentId"].clone())
            .unwrap_or(Value::Null);
        check(
            &mut results,
            outer.is_some() && f_parent == json!(outer_id) && c1_parent == json!("f"),
            "⇧A over a card and its own child wraps the card and leaves the child in it",
        );
        load(
            &mut page,
            json!([
                rect_value("r1", 100.0, 300.0, 100.0, 100.0, json!({})),
                rect_value("r2", 260.0, 300.0, 100.0, 100.0, json!({})),
                rect_value("r3", 420.0, 300.0, 100.0, 100.0, json!({}))
            ]),
            json!([]),
        )?;
        deselect(&mut page)?;
        pick(&mut page, "r1", false)?;
        pick(&mut page, "r2", true)?;
        pick(&mut page, "r3", true)?;
        chord(&mut page, 8, "A", "KeyA", 65)?;
        sleep(300);
        let row = els(&mut page, 0)?
            .into_iter()
            .find(|e| e.get("layout").is_some_and(|v| !v.is_null()))
            .unwrap_or(Value::Null);
        check(
            &mut results,
            row.pointer("/layout/dir") == Some(&json!("row"))
                && row.pointer("/layout/gap") == Some(&json!(60)),
            format!(
                "⇧A keeps the spacing the elements had ({} gap {}, expected row 60)",
                row.pointer("/layout/dir").map(|v| v.to_string()).unwrap_or("undefined".into()),
                row.pointer("/layout/gap").map(|v| v.to_string()).unwrap_or("undefined".into())
            ),
        );

        println!("\n5. the tools draw\n");
        load(&mut page, json!([]), json!([]))?;
        deselect(&mut page)?;
        raw_key(&mut page, "r", "KeyR", 82, 0)?;
        sleep(150);
        check(
            &mut results,
            els(&mut page, 0)?.is_empty(),
            "R arms the rectangle tool; nothing lands until the slide is pressed",
        );
        {
            let a = to_client(&mut page, 200.0, 150.0)?;
            let b = to_client(&mut page, 500.0, 350.0)?;
            drag(&mut page, a, b, 12, 0)?;
        }
        let drawn = els(&mut page, 0)?.first().cloned().unwrap_or(Value::Null);
        check(
            &mut results,
            drawn["type"] == json!("shape")
                && (num(&drawn["w"]) - 300.0).abs() < 6.0
                && (num(&drawn["h"]) - 200.0).abs() < 6.0
                && (num(&drawn["x"]) - 200.0).abs() < 6.0,
            format!(
                "a drag draws it at the dragged size ({},{},{},{})",
                drawn["x"], drawn["y"], drawn["w"], drawn["h"]
            ),
        );
        deselect(&mut page)?;
        raw_key(&mut page, "o", "KeyO", 79, 0)?;
        sleep(150);
        {
            let at = to_client(&mut page, 800.0, 300.0)?;
            click_at(&mut page, at.0, at.1)?;
        }
        sleep(300);
        let ellipse = els(&mut page, 0)?
            .into_iter()
            .find(|e| e["shape"] == json!("ellipse"))
            .unwrap_or(Value::Null);
        check(
            &mut results,
            !ellipse.is_null()
                && (num(&ellipse["x"]) + num(&ellipse["w"]) / 2.0 - 800.0).abs() < 6.0
                && (num(&ellipse["y"]) + num(&ellipse["h"]) / 2.0 - 300.0).abs() < 6.0,
            format!(
                "a click drops the default centred on the click ({},{})",
                num(&ellipse["x"]) + num(&ellipse["w"]) / 2.0,
                num(&ellipse["y"]) + num(&ellipse["h"]) / 2.0
            ),
        );
        deselect(&mut page)?;
        raw_key(&mut page, "r", "KeyR", 82, 0)?;
        sleep(100);
        escape(&mut page)?;
        sleep(100);
        {
            let at = to_client(&mut page, 600.0, 600.0)?;
            click_at(&mut page, at.0, at.1)?;
        }
        sleep(200);
        check(
            &mut results,
            els(&mut page, 0)?.len() == 2,
            "Esc stands an armed tool down",
        );
        {
            let fb = card().remove(0);
            let fx = num(&fb["x"]);
            let fy = num(&fb["y"]);
            let fw = num(&fb["w"]);
            let fh = num(&fb["h"]);
            load(&mut page, json!(card()), json!([]))?;
            deselect(&mut page)?;
            pick(&mut page, "f", false)?;
            raw_key(&mut page, "t", "KeyT", 84, 0)?;
            sleep(150);
            {
                let at = to_client(&mut page, fx + fw - 20.0, fy + fh / 2.0)?;
                click_at(&mut page, at.0, at.1)?;
            }
            sleep(300);
            escape(&mut page)?;
            sleep(150);
            let all = els(&mut page, 0)?;
            let last = all.last().cloned().unwrap_or(Value::Null);
            check(
                &mut results,
                all.len() == 4 && last["type"] == json!("text") && last["parentId"] == json!("f"),
                "T with an auto-layout frame selected, then a click in it, puts the text inside it",
            );
            let inner = inner_box(&all, "f").unwrap_or((0.0, 0.0, 0.0, 0.0));
            let kid_text: Vec<String> = kids_of(&all, "f")
                .iter()
                .map(|k| {
                    format!(
                        "{} {}+{} {}+{}",
                        k["id"], k["x"], k["w"], k["y"], k["h"]
                    )
                })
                .collect();
            check(
                &mut results,
                fits(&all, "f", true),
                format!(
                    "…its width held to the room the fixed row has left: nothing passes the frame's edge ({}; inner to {})",
                    kid_text.join(", "),
                    inner.2
                ),
            );
            load(&mut page, json!(card()), json!([]))?;
            deselect(&mut page)?;
            pick(&mut page, "f", false)?;
            raw_key(&mut page, "r", "KeyR", 82, 0)?;
            sleep(150);
            {
                let at = to_client(&mut page, fx + fw - 20.0, fy + fh / 2.0)?;
                click_at(&mut page, at.0, at.1)?;
            }
            sleep(300);
            let all = els(&mut page, 0)?;
            let r1 = all.last().cloned().unwrap_or(Value::Null);
            check(
                &mut results,
                r1["parentId"] == json!("f") && fits(&all, "f", false) && num(&r1["h"]) <= 100.0,
                format!(
                    "R + a click in a fixed card: the default rectangle is clamped to its inner box ({}×{})",
                    r1["w"], r1["h"]
                ),
            );
            load(
                &mut page,
                json!([
                    frame_value("c", 100.0, 100.0, 300.0, 300.0, json!({"dir":"col","gap":10})),
                    rect_value("ck", 110.0, 110.0, 280.0, 200.0, json!({"parentId":"c"}))
                ]),
                json!([]),
            )?;
            deselect(&mut page)?;
            pick(&mut page, "c", false)?;
            raw_key(&mut page, "o", "KeyO", 79, 0)?;
            sleep(150);
            {
                let at = to_client(&mut page, 250.0, 360.0)?;
                click_at(&mut page, at.0, at.1)?;
            }
            sleep(300);
            let all = els(&mut page, 0)?;
            let o1 = all.last().cloned().unwrap_or(Value::Null);
            let ck_y = all
                .iter()
                .find(|e| e["id"] == json!("ck"))
                .map(|e| e["y"].clone())
                .unwrap_or(Value::Null);
            check(
                &mut results,
                o1["parentId"] == json!("c")
                    && o1["w"] == json!(280)
                    && o1["h"] == json!(70)
                    && fits(&all, "c", false)
                    && ck_y == json!(110),
                format!(
                    "O + a click in a fixed column: the default is held to the free height and the inner width ({}×{})",
                    o1["w"], o1["h"]
                ),
            );
            load(
                &mut page,
                json!([frame_value("w", 100.0, 100.0, 900.0, 300.0, json!({}))]),
                json!([]),
            )?;
            deselect(&mut page)?;
            pick(&mut page, "w", false)?;
            raw_key(&mut page, "r", "KeyR", 82, 0)?;
            sleep(150);
            {
                let a = to_client(&mut page, 300.0, 150.0)?;
                let b = to_client(&mut page, 380.0, 210.0)?;
                drag(&mut page, a, b, 12, 0)?;
            }
            let all = els(&mut page, 0)?;
            let r2 = all.last().cloned().unwrap_or(Value::Null);
            check(
                &mut results,
                r2["parentId"] == json!("w")
                    && (num(&r2["w"]) - 80.0).abs() < 4.0
                    && (num(&r2["h"]) - 60.0).abs() < 4.0,
                format!(
                    "R + a drag in the selected frame draws the child at the dragged size ({}×{})",
                    r2["w"], r2["h"]
                ),
            );
            load(
                &mut page,
                json!([frame_value("h", 100.0, 100.0, 120.0, 80.0, json!({"hug":true}))]),
                json!([]),
            )?;
            deselect(&mut page)?;
            pick(&mut page, "h", false)?;
            raw_key(&mut page, "r", "KeyR", 82, 0)?;
            sleep(150);
            {
                let at = to_client(&mut page, 150.0, 130.0)?;
                click_at(&mut page, at.0, at.1)?;
            }
            sleep(300);
            let all = els(&mut page, 0)?;
            let r3 = all.last().cloned().unwrap_or(Value::Null);
            check(
                &mut results,
                r3["parentId"] == json!("h")
                    && r3["w"] == json!(300)
                    && r3["h"] == json!(200)
                    && all.first().map(|f| f["w"] == json!(320)).unwrap_or(false),
                format!(
                    "R + a click in a hugging frame: the stock default, and the frame grows round it ({}×{}, frame {})",
                    r3["w"],
                    r3["h"],
                    all.first().map(|f| f["w"].to_string()).unwrap_or_default()
                ),
            );
            load(
                &mut page,
                json!([frame_value("o", 100.0, 100.0, 300.0, 200.0, json!({}))]),
                json!([]),
            )?;
            deselect(&mut page)?;
            pick(&mut page, "o", false)?;
            raw_key(&mut page, "r", "KeyR", 82, 0)?;
            sleep(150);
            {
                let at = to_client(&mut page, 900.0, 500.0)?;
                click_at(&mut page, at.0, at.1)?;
            }
            sleep(300);
            let all = els(&mut page, 0)?;
            let r4 = all.last().cloned().unwrap_or(Value::Null);
            check(
                &mut results,
                !r4.is_null()
                    && r4.get("parentId").is_none_or(Value::is_null)
                    && (num(&r4["x"]) + num(&r4["w"]) / 2.0 - 900.0).abs() < 6.0,
                format!(
                    "a click outside the selected frame places on the slide as usual ({})",
                    r4.get("parentId").map(|v| v.to_string()).unwrap_or("top level".into())
                ),
            );
        }
        load(&mut page, json!([]), json!([]))?;
        deselect(&mut page)?;
        raw_key(&mut page, "f", "KeyF", 70, 0)?;
        sleep(100);
        {
            let at = to_client(&mut page, 400.0, 300.0)?;
            click_at(&mut page, at.0, at.1)?;
        }
        sleep(300);
        let fr = els(&mut page, 0)?.first().cloned().unwrap_or(Value::Null);
        check(
            &mut results,
            fr.get("layout").is_some_and(|v| !v.is_null()),
            "F then a click puts down a frame",
        );
        let context_name = page.evaluate(
            "document.querySelector('.ed-props .ed-context-name')?.textContent?.trim() ?? ''",
        )?;
        let context_name = context_name.as_str().unwrap_or("").to_string();
        check(
            &mut results,
            context_name == "Frame",
            format!("the inspector calls it a Frame ({context_name})"),
        );
        let layer_labels = page.evaluate(
            "(()=>[...document.querySelectorAll('.ed-layer .ed-layer-label')].map((x)=>x.textContent))()",
        )?;
        check(
            &mut results,
            layer_labels
                .as_array()
                .is_some_and(|items| items.iter().any(|v| v == &json!("Frame"))),
            "so does Layers",
        );

        println!("\n6. Layers rows can be told apart\n");
        load(
            &mut page,
            json!([
                rect_value("k1", 100.0, 100.0, 100.0, 100.0, json!({})),
                rect_value("k2", 300.0, 100.0, 100.0, 100.0, json!({"fill":"#00ff00"})),
                rect_value("k3", 500.0, 100.0, 100.0, 100.0, json!({"fill":"#0000ff"})),
                text_value("k4", 100.0, 400.0, 600.0, 80.0, "Quarterly revenue", json!({}))
            ]),
            json!([]),
        )?;
        let labels = page.evaluate(
            "(()=>[...document.querySelectorAll('.ed-layer .ed-layer-label')].map((x)=>x.textContent))()",
        )?;
        let labels_vec: Vec<String> = labels
            .as_array()
            .map(|items| {
                items
                    .iter()
                    .map(|v| v.as_str().unwrap_or("").to_string())
                    .collect()
            })
            .unwrap_or_default();
        let unique: std::collections::BTreeSet<&String> = labels_vec.iter().collect();
        check(
            &mut results,
            unique.len() == labels_vec.len(),
            format!("every row reads differently ({})", labels_vec.join(" · ")),
        );
        check(
            &mut results,
            labels_vec
                .iter()
                .any(|label| label.contains("Quarterly revenue")),
            "a text row shows its words",
        );

        println!("\n7. chrome: a narrow topbar, and toasts clear of the notes\n");
        deselect(&mut page)?;
        chord(&mut page, 4, "c", "KeyC", 67)?;
        sleep(400);
        let clash = page.evaluate(
            "(()=>{const t=document.querySelector('.ed-toast')?.getBoundingClientRect(),n=document.querySelector('.ed-notespane')?.getBoundingClientRect();return !t||!n?'missing':t.bottom>n.top+1?`toast ${Math.round(t.top)}–${Math.round(t.bottom)} over notes from ${Math.round(n.top)}`:''})()",
        )?;
        let clash = clash.as_str().unwrap_or("").to_string();
        check(
            &mut results,
            clash.is_empty(),
            format!(
                "a toast sits above the speaker-notes pane ({})",
                if clash.is_empty() { "clear" } else { &clash }
            ),
        );
        page.command(
            "Emulation.setDeviceMetricsOverride",
            json!({"width":768,"height":900,"deviceScaleFactor":1,"mobile":false}),
        )?;
        sleep(500);
        let overlaps = page.evaluate(
            r#"(()=>{const bs=[...document.querySelectorAll('.ed-topbar button')].filter((b)=>!b.closest('.ed-menu')).map((b)=>[b.dataset.cmd||b.getAttribute('aria-label')||'',b.getBoundingClientRect()]).filter(([,r])=>r.width>0);const out=[];for(let i=0;i<bs.length;i++)for(let j=i+1;j<bs.length;j++){const [a,r]=bs[i],[b,q]=bs[j];if(r.left<q.right-1&&q.left<r.right-1&&r.top<q.bottom-1&&q.top<r.bottom-1)out.push(`${a}×${b}`)}return out})()"#,
        )?;
        let overlaps_vec: Vec<String> = overlaps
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
            overlaps_vec.is_empty(),
            format!(
                "at 768px no topbar button sits on another ({})",
                if overlaps_vec.is_empty() {
                    "none".to_string()
                } else {
                    overlaps_vec.join(", ")
                }
            ),
        );
        errors.extend(exceptions(&mut page));
        let _ = page.command("Page.close", json!({}));
        drop(browser);
    }

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let total = results.len();
    let failed = total - passed;
    if machine {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "command":"test-slides-ux-canvas-browser",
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
            "{failed} slides ux-canvas browser checks failed"
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_slides_ux_canvas_pins_the_complete_original() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(handles("test-slides-ux-canvas-browser"));
        assert!(!handles("test-slides-notes-pane-browser"));
        assert_eq!(normalized_hash(&root.join(SOURCE)).unwrap(), PIN);
    }
}
