// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides canvas-HUD browser rig.
//! The original wrapper is pinned; modifier hints, transform pill, morph
//! pairing, padlock and eye come from Rust/CDP with no Playwright or JS host.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path, thread, time::Duration};

const SOURCE: &str = "scripts/test-slides-hud-browser.mjs";
const PIN: &str = "a9a712526f5b40cb594295e81cd90d1a608fc07cf2cb28a788ed2cd0a7ec8240";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
const INIT: &str = "(()=>{try{localStorage.setItem('bento-side-view','layers');localStorage.setItem('bento-slideshow-started','1')}catch{};return true})()";
const BOOT: &str =
    "!!window.bento?.doc && !!document.querySelector('.ed-stage-scale [data-el-id]')";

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
            "slides hud original source changed; review its complete body before updating the pin",
        ));
    }
    let shell = root.join(SHELL).canonicalize().map_err(|_| {
        invalid("slides packaged shell is missing; build it with bentoo build --app slides")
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
        .map(|event| event["params"]["exceptionDetails"].to_string())
        .collect()
}

fn mouse(
    page: &mut Page,
    kind: &str,
    x: f64,
    y: f64,
    buttons: i32,
    modifiers: u32,
) -> io::Result<()> {
    page.command(
        "Input.dispatchMouseEvent",
        json!({
            "type":kind,"x":x,"y":y,"modifiers":modifiers,
            "button":if kind == "mouseMoved" { "none" } else { "left" },
            "buttons":buttons,"clickCount":1,"pointerType":"mouse"
        }),
    )?;
    Ok(())
}

fn press(
    page: &mut Page,
    name: &str,
    code: &str,
    vk: u32,
    modifiers: u32,
    text: Option<&str>,
) -> io::Result<()> {
    for kind in ["keyDown", "keyUp"] {
        let mut params = json!({
            "type":kind,"key":name,"code":code,
            "windowsVirtualKeyCode":vk,"nativeVirtualKeyCode":vk,
            "modifiers":if kind == "keyDown" { modifiers } else { 0 }
        });
        if kind == "keyDown" {
            if let Some(value) = text {
                params["text"] = json!(value);
                params["unmodifiedText"] = json!(value);
            }
        }
        page.command("Input.dispatchKeyEvent", params)?;
    }
    Ok(())
}

fn hold(page: &mut Page, key: &str, code: &str, vk: u32, mask: u32, down: bool) -> io::Result<()> {
    page.command(
        "Input.dispatchKeyEvent",
        json!({
            "type":if down { "rawKeyDown" } else { "keyUp" },
            "key":key,"code":code,"windowsVirtualKeyCode":vk,
            "nativeVirtualKeyCode":vk,"modifiers":if down { mask } else { 0 }
        }),
    )?;
    Ok(())
}

fn box_of(page: &mut Page, selector: &str) -> io::Result<(f64, f64, f64, f64)> {
    let point = page.evaluate(&format!(
        "(()=>{{const e=document.querySelector({});if(!e)return null;const r=e.getBoundingClientRect();return {{x:r.x,y:r.y,w:r.width,h:r.height}}}})()",
        json!(selector)
    ))?;
    let (Some(x), Some(y), Some(w), Some(h)) = (
        point["x"].as_f64(),
        point["y"].as_f64(),
        point["w"].as_f64(),
        point["h"].as_f64(),
    ) else {
        return Err(invalid(format!("no bounding box for {selector}")));
    };
    Ok((x, y, w, h))
}

fn click_selector(page: &mut Page, selector: &str) -> io::Result<()> {
    let (x, y, w, h) = box_of(page, selector)?;
    let cx = x + w / 2.0;
    let cy = y + h / 2.0;
    mouse(page, "mouseMoved", cx, cy, 0, 0)?;
    mouse(page, "mousePressed", cx, cy, 1, 0)?;
    mouse(page, "mouseReleased", cx, cy, 0, 0)?;
    Ok(())
}

fn hover_click(page: &mut Page, row: &str, button: &str) -> io::Result<()> {
    let (rx, ry, rw, rh) = box_of(page, row)?;
    mouse(page, "mouseMoved", rx + rw / 2.0, ry + rh / 2.0, 0, 0)?;
    thread::sleep(Duration::from_millis(80));
    let selector = format!("{row} {button}");
    if let Ok((x, y, w, h)) = box_of(page, &selector) {
        if w > 0.0 && h > 0.0 {
            let cx = x + w / 2.0;
            let cy = y + h / 2.0;
            mouse(page, "mouseMoved", cx, cy, 0, 0)?;
            mouse(page, "mousePressed", cx, cy, 1, 0)?;
            mouse(page, "mouseReleased", cx, cy, 0, 0)?;
            return Ok(());
        }
    }
    page.evaluate(&format!(
        "(()=>{{document.querySelector({})?.click();return true}})()",
        json!(selector)
    ))?;
    Ok(())
}

fn hint(page: &mut Page) -> io::Result<String> {
    Ok(page
        .evaluate("(()=>{const h=document.querySelector('.ed-modhint');return h&&!h.hidden?h.textContent:''})()")?
        .as_str()
        .unwrap_or("")
        .to_string())
}

fn pill(page: &mut Page) -> io::Result<String> {
    Ok(page
        .evaluate("(()=>{const h=document.querySelector('.ed-hud');return h&&!h.hidden?h.textContent:''})()")?
        .as_str()
        .unwrap_or("")
        .to_string())
}

fn sel(page: &mut Page) -> io::Result<String> {
    Ok(page
        .evaluate("window.bento.selection.slice().sort().join(',')")?
        .as_str()
        .unwrap_or("")
        .to_string())
}

fn el(page: &mut Page, id: &str) -> io::Result<Value> {
    page.evaluate(&format!(
        "window.bento.doc.slides[0].elements.find((e)=>e.id==={})",
        json!(id)
    ))
}

fn centre(page: &mut Page, id: &str) -> io::Result<(f64, f64)> {
    let (x, y, w, h) = box_of(page, &format!(".ed-stage-scale [data-el-id=\"{id}\"]"))?;
    Ok((x + w / 2.0, y + h / 2.0))
}

pub fn handles(command: &str) -> bool {
    command == "test-slides-hud-browser"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(io::Error::other(format!("unexpected argument: {other}"))),
        }
    }
    let shell = approve(root)?;
    let browser = Browser::launch()?;
    let mut results = Vec::new();
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Page.bringToFront", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command(
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source":INIT}),
    )?;
    page.command(
        "Fetch.enable",
        json!({"patterns":[
            {"urlPattern":"http://*","requestStage":"Request"},
            {"urlPattern":"https://*","requestStage":"Request"}
        ]}),
    )?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1440,"height":1000,"deviceScaleFactor":1,"mobile":false}),
    )?;
    page.command("Page.navigate", json!({"url":shell}))?;
    page.wait(BOOT)?;
    page.evaluate(
        r##"(()=>{
            const box=(id,x,y,extra={})=>({id,type:'shape',shape:'rect',x,y,w:160,h:100,rotation:0,opacity:1,fill:'#5E7699',...extra});
            const d=JSON.parse(JSON.stringify(window.bento.doc));
            d.slides=[
                {id:'s1',background:'#ffffff',notes:'',transition:'fade',elements:[box('a',100,100)]},
                {id:'s2',background:'#ffffff',notes:'',transition:'morph',elements:[
                    box('back',40,40,{w:1100,h:600,fill:'#eeeeee'}),
                    box('a',700,300),box('b',300,400)]}
            ];
            return !!window.bento.loadDoc(JSON.stringify(d));
        })()"##,
    )?;
    thread::sleep(Duration::from_millis(400));
    page.take_events();

    println!("\nthe modifier line\n");
    let (cx, cy) = centre(&mut page, "a")?;
    mouse(&mut page, "mouseMoved", cx, cy + 200.0, 0, 0)?;
    mouse(&mut page, "mouseMoved", cx, cy + 220.0, 0, 0)?;
    let h = hint(&mut page)?;
    check(
        &mut results,
        h.is_empty(),
        "nothing is shown with no key held",
    );
    hold(&mut page, "Alt", "AltLeft", 18, 1, true)?;
    mouse(&mut page, "mouseMoved", cx, cy + 221.0, 0, 1)?;
    let h = hint(&mut page)?;
    check(
        &mut results,
        h.starts_with("Alt:"),
        format!("Alt shows what Alt does ({h})"),
    );
    hold(&mut page, "Alt", "AltLeft", 18, 1, false)?;
    mouse(&mut page, "mouseMoved", cx, cy + 222.0, 0, 0)?;
    check(
        &mut results,
        hint(&mut page)?.is_empty(),
        "releasing it takes the line away",
    );
    hold(&mut page, "Shift", "ShiftLeft", 16, 8, true)?;
    mouse(&mut page, "mouseMoved", cx, cy + 223.0, 0, 8)?;
    let h = hint(&mut page)?;
    check(
        &mut results,
        h.starts_with("Shift:") && h.contains("axis"),
        "Shift shows what Shift does",
    );
    hold(&mut page, "Shift", "ShiftLeft", 16, 8, false)?;
    hold(&mut page, "Control", "ControlLeft", 17, 2, true)?;
    mouse(&mut page, "mouseMoved", cx, cy + 224.0, 0, 2)?;
    let h = hint(&mut page)?;
    check(
        &mut results,
        h.contains("duplicates"),
        "⌘/Ctrl shows what it does",
    );
    hold(&mut page, "Control", "ControlLeft", 17, 2, false)?;
    mouse(&mut page, "mouseMoved", 5.0, 500.0, 0, 0)?;
    hold(&mut page, "Alt", "AltLeft", 18, 1, true)?;
    mouse(&mut page, "mouseMoved", 6.0, 500.0, 0, 1)?;
    check(
        &mut results,
        hint(&mut page)?.is_empty(),
        "off the canvas, a held key shows nothing",
    );
    hold(&mut page, "Alt", "AltLeft", 18, 1, false)?;

    println!("\nthe transform pill\n");
    mouse(&mut page, "mouseMoved", cx, cy, 0, 0)?;
    mouse(&mut page, "mousePressed", cx, cy, 1, 0)?;
    mouse(&mut page, "mouseReleased", cx, cy, 0, 0)?;
    thread::sleep(Duration::from_millis(200));
    check(
        &mut results,
        sel(&mut page)? == "a",
        "the element is selected",
    );
    mouse(&mut page, "mouseMoved", cx, cy, 0, 0)?;
    mouse(&mut page, "mousePressed", cx, cy, 1, 0)?;
    for i in 1..=4 {
        let t = f64::from(i) / 4.0;
        mouse(&mut page, "mouseMoved", cx + 30.0 * t, cy + 10.0 * t, 1, 0)?;
        thread::sleep(Duration::from_millis(16));
    }
    for i in 1..=4 {
        let t = f64::from(i) / 4.0;
        mouse(
            &mut page,
            "mouseMoved",
            cx + 30.0 + 30.0 * t,
            cy + 10.0 + 10.0 * t,
            1,
            0,
        )?;
        thread::sleep(Duration::from_millis(16));
    }
    let p = pill(&mut page)?;
    let re = regex::Regex::new(r"^X \d+(\.\d)?\s+Y \d+(\.\d)?$").map_err(invalid)?;
    check(
        &mut results,
        re.is_match(&p),
        format!("a drag shows X and Y beside the pointer ({p})"),
    );
    mouse(&mut page, "mouseReleased", cx + 60.0, cy + 20.0, 0, 0)?;
    thread::sleep(Duration::from_millis(150));
    check(
        &mut results,
        page.evaluate("document.querySelector('.ed-hud')?.hidden")? == true,
        "and the pill goes when the drag ends",
    );
    let moved = el(&mut page, "a")?;
    check(
        &mut results,
        moved["x"].as_f64().unwrap_or(0.0) > 100.0,
        format!("the drag moved the element (x {})", moved["x"]),
    );
    press(&mut page, "z", "KeyZ", 90, 2, Some("z"))?;
    thread::sleep(Duration::from_millis(200));

    println!("\nmorph pairing\n");
    press(&mut page, "Escape", "Escape", 27, 0, None)?;
    press(&mut page, "PageDown", "PageDown", 34, 0, None)?;
    thread::sleep(Duration::from_millis(300));
    let badges = page.evaluate(
        "(()=>[...document.querySelectorAll('.ed-side-layers .ed-layer[data-id]')].filter((r)=>r.querySelector('.ed-layer-morph')).map((r)=>r.dataset.id))()",
    )?;
    check(
        &mut results,
        badges == json!(["a"]),
        format!("only the paired element has the ↔ badge ({badges})"),
    );
    let layer = |id: &str| format!(".ed-side-layers .ed-layer[data-id=\"{id}\"]");
    click_selector(&mut page, &layer("a"))?;
    thread::sleep(Duration::from_millis(200));
    let ghost = page.evaluate(
        "(()=>{const g=document.querySelector('.ed-stage-scale .ed-morph-ghost');const r=g?.querySelector('rect');return g?{x:+r.getAttribute('x'),y:+r.getAttribute('y'),path:!!g.querySelector('path')}:null})()",
    )?;
    check(
        &mut results,
        ghost["x"] == 100 && ghost["y"] == 100 && ghost["path"] == true,
        format!("selected, it shows a dashed ghost at its old frame and the curve ({ghost})"),
    );
    click_selector(&mut page, &layer("b"))?;
    thread::sleep(Duration::from_millis(200));
    check(
        &mut results,
        page.evaluate("!document.querySelector('.ed-stage-scale .ed-morph-ghost')")? == true,
        "an unpaired element shows none",
    );
    click_selector(&mut page, &layer("a"))?;
    thread::sleep(Duration::from_millis(200));
    let tabs = page.evaluate(
        "(()=>[...document.querySelectorAll('.ed-props .ed-tabs [role=tab]')].findIndex((t)=>/^Animate$/i.test(t.textContent.trim())))()",
    )?.as_i64().unwrap_or(-1);
    if tabs < 0 {
        return Err(invalid("no Animate tab"));
    }
    page.evaluate(&format!(
        "document.querySelectorAll('.ed-props .ed-tabs [role=tab]')[{}].click()",
        tabs
    ))?;
    thread::sleep(Duration::from_millis(200));
    check(
        &mut results,
        page.evaluate("document.querySelectorAll('.ed-props .ed-morph-preview').length")? == 1,
        "the Morph section offers a Preview",
    );
    let before = page.evaluate("JSON.stringify(window.bento.doc)")?;
    let set_range = |page: &mut Page, value: &str, event: &str| -> io::Result<()> {
        page.evaluate(&format!(
            "(()=>{{const r=document.querySelector('.ed-props .ed-morph-preview');r.value={};r.dispatchEvent(new Event('input'));if({})r.dispatchEvent(new Event({}));return true}})()",
            json!(value),
            json!(event),
            json!(event)
        ))?;
        Ok(())
    };
    set_range(&mut page, "0", "noop")?;
    let (at0_x, _) = centre(&mut page, "a")?;
    let at1_model = page.evaluate("window.bento.doc.slides[1].elements.find((x)=>x.id==='a').x")?;
    set_range(&mut page, "100", "noop")?;
    let (at100_x, _) = centre(&mut page, "a")?;
    check(
        &mut results,
        at0_x < at100_x - 100.0,
        format!(
            "at 0% the element stands at its old frame, at 100% at its own ({} → {})",
            at0_x.round(),
            at100_x.round()
        ),
    );
    set_range(&mut page, "40", "pointerup")?;
    thread::sleep(Duration::from_millis(150));
    check(
        &mut results,
        (centre(&mut page, "a")?.0 - at100_x).abs() > 1.0,
        "letting go keeps the preview where it was released",
    );
    page.evaluate(
        "document.querySelector('.ed-props .ed-morph-preview')?.dispatchEvent(new Event('blur'))",
    )?;
    thread::sleep(Duration::from_millis(150));
    check(
        &mut results,
        (centre(&mut page, "a")?.0 - at100_x).abs() < 1.0,
        "moving on from the scrubber puts the canvas back",
    );
    check(
        &mut results,
        page.evaluate("JSON.stringify(window.bento.doc)")? == before && at1_model == 700,
        "the document never changed",
    );

    println!("\nthe padlock\n");
    press(&mut page, "PageUp", "PageUp", 33, 0, None)?;
    thread::sleep(Duration::from_millis(150));
    page.evaluate(
        r##"(()=>{
            const box=(id,x,y,extra={})=>({id,type:'shape',shape:'rect',x,y,w:160,h:100,rotation:0,opacity:1,fill:'#5E7699',...extra});
            const d=JSON.parse(JSON.stringify(window.bento.doc));
            d.slides=[{id:'s1',background:'#ffffff',notes:'',transition:'fade',elements:[
                box('back',40,40,{w:1100,h:600,fill:'#eeeeee'}),box('top',300,200)]}];
            return !!window.bento.loadDoc(JSON.stringify(d));
        })()"##,
    )?;
    thread::sleep(Duration::from_millis(400));
    let row_of = |id: &str| format!(".ed-side-layers .ed-layer[data-id=\"{id}\"]");
    hover_click(&mut page, &row_of("top"), ".ed-layer-locked")?;
    thread::sleep(Duration::from_millis(200));
    check(
        &mut results,
        el(&mut page, "top")?["locked"] == true,
        "the padlock sets locked",
    );
    check(
        &mut results,
        page.evaluate("document.querySelector('.ed-stage-scale [data-el-id=\"top\"]')?.dataset.locked === '1'")? == true,
        "the canvas marks it",
    );
    press(&mut page, "Escape", "Escape", 27, 0, None)?;
    let (tx, ty) = centre(&mut page, "top")?;
    mouse(&mut page, "mouseMoved", tx, ty, 0, 0)?;
    mouse(&mut page, "mousePressed", tx, ty, 1, 0)?;
    mouse(&mut page, "mouseReleased", tx, ty, 0, 0)?;
    thread::sleep(Duration::from_millis(200));
    let s = sel(&mut page)?;
    check(
        &mut results,
        s == "back",
        format!("a click on it passes through to what is beneath ({s})"),
    );
    check(
        &mut results,
        page.evaluate(&format!(
            "document.querySelectorAll({}).length",
            json!(row_of("top"))
        ))? == 1,
        "it stays listed",
    );
    check(
        &mut results,
        page.evaluate(&format!(
            "!!document.querySelector({})",
            json!(format!("{} .ed-layer-locked.on", row_of("top")))
        ))? == true,
        "its padlock stays shown while on",
    );
    press(&mut page, "z", "KeyZ", 90, 2, Some("z"))?;
    thread::sleep(Duration::from_millis(200));
    check(
        &mut results,
        el(&mut page, "top")?["locked"] != true,
        "one undo unlocks it",
    );

    println!("\nthe eye\n");
    hover_click(&mut page, &row_of("top"), ".ed-layer-hidden")?;
    thread::sleep(Duration::from_millis(250));
    check(
        &mut results,
        el(&mut page, "top")?["hidden"] == true,
        "the eye sets hidden",
    );
    check(
        &mut results,
        page.evaluate("document.querySelectorAll('.ed-stage-scale [data-el-id=\"top\"]').length")?
            == 0,
        "the canvas no longer draws it",
    );
    check(
        &mut results,
        page.evaluate("document.querySelectorAll('.ed-thumb [data-el-id=\"top\"]').length")? == 0,
        "nor does the thumbnail",
    );
    check(
        &mut results,
        page.evaluate(&format!(
            "document.querySelector({})?.className.includes('is-hidden')",
            json!(row_of("top"))
        ))? == true,
        "its row dims",
    );
    hover_click(&mut page, &row_of("top"), ".ed-layer-hidden")?;
    thread::sleep(Duration::from_millis(250));
    check(
        &mut results,
        el(&mut page, "top")?["hidden"] != true
            && page.evaluate(
                "document.querySelectorAll('.ed-stage-scale [data-el-id=\"top\"]').length",
            )? == 1,
        "the eye again shows it",
    );
    press(&mut page, "z", "KeyZ", 90, 2, Some("z"))?;
    thread::sleep(Duration::from_millis(250));
    check(
        &mut results,
        el(&mut page, "top")?["hidden"] == true,
        "undo steps back one toggle",
    );
    press(&mut page, "z", "KeyZ", 90, 2, Some("z"))?;
    thread::sleep(Duration::from_millis(250));
    check(
        &mut results,
        el(&mut page, "top")?["hidden"] != true,
        "and another",
    );

    let errs = exceptions(&mut page);
    check(
        &mut results,
        errs.is_empty(),
        format!(
            "no page errors{}",
            if errs.is_empty() {
                String::new()
            } else {
                format!(": {}", errs.join(" | "))
            }
        ),
    );

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let total = results.len();
    if machine {
        println!(
            "{}",
            json!({"command":"test-slides-hud-browser","passed":passed,"checks":total,"failures":total-passed})
        );
    } else {
        println!("\n{passed}/{total} checks passed");
    }
    if passed != total {
        let failed = total - passed;
        return Err(invalid(format!("{failed} checks failed")));
    }
    Ok(())
}
