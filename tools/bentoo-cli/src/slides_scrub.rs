// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides numeric-label scrub browser rig.
//! The original wrapper is pinned; every drag, key and mid-drag read comes from
//! Rust/CDP, without Playwright or a JavaScript host process.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path, thread, time::Duration};

const SOURCE: &str = "scripts/test-slides-scrub-browser.mjs";
const PIN: &str = "b9a5c4c304dedc37e551e95e3fb1a92028e7f9f45840dbe3115fd2b321c32a8d";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
const REFUSE_LOCK: &str = "Element.prototype.requestPointerLock=function(){return Promise.reject(new Error('rig: pointer lock refused'))}";
const BOOT: &str =
    "!!window.bento?.doc && !!document.querySelector('.ed-stage-scale [data-el-id]')";
const MINI: &str = "(l)=>{const n=[...document.querySelectorAll('.ed-props .ed-mini > span')].find((s)=>s.textContent.trim()===l);if(!n)return null;const r=n.getBoundingClientRect();return {x:r.x+r.width/2,y:r.y+r.height/2,count:1}}";
const COUNT: &str = "(s)=>document.querySelectorAll(s).length";
const CENTER: &str = "(s)=>{const n=document.querySelector(s);if(!n)return null;const r=n.getBoundingClientRect();return {x:r.x+r.width/2,y:r.y+r.height/2}}";
const SHIFT: u32 = 8;
const CTRL: u32 = 2;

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

fn approve(root: &Path) -> io::Result<(String, String)> {
    let source_hash = normalized_hash(&root.join(SOURCE))?;
    if source_hash != PIN {
        return Err(invalid(
            "slides scrub original source changed; review its complete body before updating the pin",
        ));
    }
    let shell = root.join(SHELL).canonicalize().map_err(|_| {
        invalid(
            "slides packaged shell is missing; build it with bentoo build --app slides before running this rig",
        )
    })?;
    let shell_hash = format!("{:x}", Sha256::digest(fs::read(&shell)?));
    Ok((shell.to_string_lossy().into_owned(), shell_hash))
}

fn arrive(browser: &Browser, shell: &str) -> io::Result<Page> {
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Page.bringToFront", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command(
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source":REFUSE_LOCK}),
    )?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1440,"height":1000,"deviceScaleFactor":1,"mobile":false}),
    )?;
    page.command(
        "Fetch.enable",
        json!({"patterns":[
            {"urlPattern":"http://*","requestStage":"Request"},
            {"urlPattern":"https://*","requestStage":"Request"}
        ]}),
    )?;
    let url =
        reqwest::Url::from_file_path(shell).map_err(|_| invalid("invalid packaged shell path"))?;
    page.command("Page.navigate", json!({"url":url.as_str()}))?;
    page.wait(BOOT)?;
    let load = r#"(()=>{const d=JSON.parse(JSON.stringify(window.bento.doc));d.slides=[{id:'s1',background:'#ffffff',elements:[{id:'box',type:'shape',shape:'rect',x:200,y:200,w:200,h:120,rotation:0,opacity:1,fill:'#5E7699'},{id:'txt',type:'text',x:600,y:200,w:400,h:100,rotation:0,opacity:1,html:'Hello',fontSize:32,color:'#1E2A3A',textStroke:{width:2,color:'#000000'}}]}];return !!window.bento.loadDoc(JSON.stringify(d))})()"#;
    if page.evaluate(load)? != true {
        return Err(invalid("could not load the scrub fixture document"));
    }
    thread::sleep(Duration::from_millis(400));
    Ok(page)
}

fn mouse(
    page: &mut Page,
    kind: &str,
    x: f64,
    y: f64,
    buttons: u32,
    modifiers: u32,
) -> io::Result<()> {
    page.command(
        "Input.dispatchMouseEvent",
        json!({
            "type":kind,"x":x,"y":y,
            "button":if kind == "mouseMoved" { "none" } else { "left" },
            "buttons":buttons,"clickCount":1,"modifiers":modifiers,"pointerType":"mouse"
        }),
    )?;
    Ok(())
}

fn key(
    page: &mut Page,
    kind: &str,
    name: &str,
    code: &str,
    vk: u32,
    modifiers: u32,
) -> io::Result<()> {
    page.command(
        "Input.dispatchKeyEvent",
        json!({"type":kind,"key":name,"code":code,
               "windowsVirtualKeyCode":vk,"nativeVirtualKeyCode":vk,"modifiers":modifiers}),
    )?;
    Ok(())
}

fn press(page: &mut Page, name: &str, code: &str, vk: u32, modifiers: u32) -> io::Result<()> {
    key(page, "rawKeyDown", name, code, vk, modifiers)?;
    key(page, "keyUp", name, code, vk, 0)
}

fn type_text(page: &mut Page, text: &str) -> io::Result<()> {
    for ch in text.chars() {
        page.command(
            "Input.dispatchKeyEvent",
            json!({"type":"char","key":ch.to_string(),"text":ch.to_string(),"unmodifiedText":ch.to_string()}),
        )?;
    }
    Ok(())
}

fn call(page: &mut Page, function: &str, arg: Value) -> io::Result<Value> {
    page.evaluate(&format!("({function})({})", arg))
}

fn point(page: &mut Page, function: &str, arg: Value) -> io::Result<(f64, f64)> {
    let value = call(page, function, arg)?;
    Ok((
        value["x"].as_f64().unwrap_or(0.0),
        value["y"].as_f64().unwrap_or(0.0),
    ))
}

fn element(page: &mut Page, id: &str) -> io::Result<Value> {
    page.evaluate(&format!(
        "(()=>{{const e=window.bento.doc.slides[0].elements.find((e)=>e.id==={});return {{x:e.x,w:e.w,fontSize:e.fontSize,opacity:e.opacity}}}})()",
        json!(id)
    ))
}

fn select(page: &mut Page, id: &str) -> io::Result<()> {
    let (x, y) = point(
        page,
        CENTER,
        json!(format!(".ed-stage-scale [data-el-id=\"{id}\"]")),
    )?;
    mouse(page, "mouseMoved", x, y, 0, 0)?;
    mouse(page, "mousePressed", x, y, 1, 0)?;
    mouse(page, "mouseReleased", x, y, 0, 0)?;
    thread::sleep(Duration::from_millis(250));
    Ok(())
}

fn mini_point(page: &mut Page, label: &str) -> io::Result<(f64, f64)> {
    point(page, MINI, json!(label))
}

fn mark(page: &mut Page, find: &str) -> io::Result<Option<(f64, f64)>> {
    let value = page.evaluate(&format!(
        "(()=>{{const n={};if(!n)return null;window.__scrubNode=n;const r=n.getBoundingClientRect();return {{x:r.x+r.width/2,y:r.y+r.height/2}}}})()",
        find
    ))?;
    Ok(value["x"]
        .as_f64()
        .map(|x| (x, value["y"].as_f64().unwrap_or(0.0))))
}

fn drag(
    page: &mut Page,
    start: (f64, f64),
    dx: f64,
    shift: bool,
    mid_probe: &str,
) -> io::Result<(Value, bool)> {
    let (x, y) = start;
    let modifiers = if shift { SHIFT } else { 0 };
    if shift {
        key(page, "rawKeyDown", "Shift", "ShiftLeft", 16, SHIFT)?;
    }
    mouse(page, "mouseMoved", x, y, 0, modifiers)?;
    mouse(page, "mousePressed", x, y, 1, modifiers)?;
    for step in 1..=5 {
        mouse(
            page,
            "mouseMoved",
            x + dx / 2.0 * step as f64 / 5.0,
            y,
            1,
            modifiers,
        )?;
    }
    let mid = page.evaluate(mid_probe)?;
    let alive = page.evaluate("window.__scrubNode?.isConnected === true")? == true;
    for step in 1..=5 {
        mouse(
            page,
            "mouseMoved",
            x + dx / 2.0 + dx / 2.0 * step as f64 / 5.0,
            y,
            1,
            modifiers,
        )?;
    }
    mouse(page, "mouseReleased", x + dx, y, 0, modifiers)?;
    if shift {
        key(page, "keyUp", "Shift", "ShiftLeft", 16, 0)?;
    }
    thread::sleep(Duration::from_millis(250));
    Ok((mid, alive))
}

fn check(results: &mut Vec<(bool, String)>, condition: bool, message: impl Into<String>) {
    let message = message.into();
    println!("  {}    {}", if condition { "ok" } else { "FAIL" }, message);
    results.push((condition, message));
}

fn errors(page: &mut Page) -> Vec<String> {
    page.take_events()
        .into_iter()
        .filter(|event| event["method"] == "Runtime.exceptionThrown")
        .map(|event| event["params"]["exceptionDetails"].to_string())
        .collect()
}

pub fn handles(command: &str) -> bool {
    command == "test-slides-scrub-browser"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(invalid(format!("unexpected argument: {other}"))),
        }
    }
    let (shell, shell_hash) = approve(root)?;
    let browser = Browser::launch()?;
    let mut results = Vec::new();
    let mut page = arrive(&browser, &shell)?;
    let mid_x_probe = "window.bento.doc.slides[0].elements.find((e)=>e.id==='box').x";
    let opacity_input = ".ed-props .ed-layer-block input[aria-label=\"Opacity\"]";

    // 1–2. X label scrub: live, 1 unit per 2px, same node, one undo step.
    select(&mut page, "box")?;
    let x_label = mini_point(&mut page, "X")?;
    let marked = mark(
        &mut page,
        "[...document.querySelectorAll('.ed-props .ed-mini > span')].find((s)=>s.textContent.trim()==='X')",
    )?;
    let (mid_x, alive) = drag(
        &mut page,
        marked.unwrap_or(x_label),
        40.0,
        false,
        mid_x_probe,
    )?;
    let x = element(&mut page, "box")?["x"].as_f64().unwrap_or(0.0);
    check(
        &mut results,
        mid_x.as_f64().is_some_and(|v| v > 200.0 && v < 220.0),
        format!("the element moves while the label is dragged (x mid-drag: {mid_x})"),
    );
    check(
        &mut results,
        x == 220.0,
        format!("40px of drag is +20 (x: {x})"),
    );
    check(
        &mut results,
        alive,
        "the label under the pointer is the same node mid-drag (no rebuild under the pointer)",
    );
    let active_input = page.evaluate("document.activeElement?.tagName === 'INPUT'")? == true;
    check(
        &mut results,
        !active_input,
        "the field lets go of focus on release, so ⌘Z reaches the editor",
    );
    press(&mut page, "z", "KeyZ", 90, CTRL)?;
    thread::sleep(Duration::from_millis(250));
    let undone = element(&mut page, "box")?["x"].as_f64().unwrap_or(0.0);
    check(
        &mut results,
        undone == 200.0,
        "one undo puts the whole drag back",
    );

    // 3. Shift ×10.
    select(&mut page, "box")?;
    let w_label = mini_point(&mut page, "W")?;
    drag(&mut page, w_label, 20.0, true, mid_x_probe)?;
    let width = element(&mut page, "box")?["w"].as_f64().unwrap_or(0.0);
    check(
        &mut results,
        width == 300.0,
        format!("Shift scrubs ×10 (w: {width})"),
    );

    // 4. A still press is a label click; typing still sets the value.
    select(&mut page, "box")?;
    let (x_label, y_label) = mini_point(&mut page, "X")?;
    mouse(&mut page, "mouseMoved", x_label, y_label, 0, 0)?;
    mouse(&mut page, "mousePressed", x_label, y_label, 1, 0)?;
    mouse(&mut page, "mouseReleased", x_label, y_label, 0, 0)?;
    let focused = page.evaluate(
        "document.activeElement?.closest('.ed-mini')?.textContent?.trim().startsWith('X') === true",
    )? == true;
    check(&mut results, focused, "a still press focuses the field");
    press(&mut page, "a", "KeyA", 65, CTRL)?;
    type_text(&mut page, "333")?;
    press(&mut page, "Enter", "Enter", 13, 0)?;
    thread::sleep(Duration::from_millis(250));
    let typed = element(&mut page, "box")?["x"].as_f64().unwrap_or(0.0);
    check(&mut results, typed == 333.0, "typing still sets the value");

    // 5. Font size field inside the text panel.
    select(&mut page, "txt")?;
    let pt = mini_point(&mut page, "pt")?;
    let size_found = page.evaluate(
        "[...document.querySelectorAll('.ed-props .ed-mini > span')].filter((s)=>s.textContent.trim()==='pt').length",
    )?;
    check(
        &mut results,
        size_found == json!(1),
        "the text panel has its size field",
    );
    let before = element(&mut page, "txt")?["fontSize"]
        .as_f64()
        .unwrap_or(0.0);
    drag(&mut page, pt, 20.0, false, "true")?;
    let after = element(&mut page, "txt")?["fontSize"]
        .as_f64()
        .unwrap_or(0.0);
    check(
        &mut results,
        after > before,
        format!("the Size label scrubs the font size ({before} → {after}px)"),
    );

    // 6. A unit chip with no label of its own.
    let chip_sel =
        ".ed-props .ed-section[data-key=\"Stroke\"] + .ed-section-body .ed-color-alpha .ed-unit";
    let chip_count = call(&mut page, COUNT, json!(chip_sel))?;
    check(
        &mut results,
        chip_count == json!(1),
        "the outline colour has a % chip",
    );
    if let Some(chip) = mark(
        &mut page,
        &format!("document.querySelector({})", json!(chip_sel)),
    )? {
        drag(&mut page, chip, -40.0, false, "true")?;
    }
    let stroke = page
        .evaluate("window.bento.doc.slides[0].elements.find((e)=>e.id==='txt').textStroke.color")?;
    check(
        &mut results,
        stroke == json!("rgba(0, 0, 0, 0.8)"),
        format!("dragging the % chip 40px left takes 20% off ({stroke})"),
    );

    // 7. Mid-drag limits and instant reversal.
    select(&mut page, "box")?;
    let opacity_span =
        ".ed-props .ed-layer-block .ed-mini:has(input[aria-label=\"Opacity\"]) > span";
    let (hb_x, hb_y) = point(&mut page, CENTER, json!(opacity_span))?;
    // CDP clamps mouse coordinates to the 1440px viewport, so the far-right
    // overshoot is the viewport edge (enough to hold past 100) and the 40px
    // reversal stays inside the viewport.
    let far = 1439.0;
    let left = hb_x - 1200.0;
    mouse(&mut page, "mouseMoved", hb_x, hb_y, 0, 0)?;
    mouse(&mut page, "mousePressed", hb_x, hb_y, 1, 0)?;
    for step in 1..=30 {
        mouse(
            &mut page,
            "mouseMoved",
            hb_x + (far - hb_x) * step as f64 / 30.0,
            hb_y,
            1,
            0,
        )?;
    }
    let held = page
        .evaluate(&format!(
            "+(document.querySelector({})?.value)",
            json!(opacity_input)
        ))?
        .as_f64()
        .unwrap_or(-1.0);
    check(
        &mut results,
        held == 100.0,
        format!("held far past the end, the field reads 100, not more ({held})"),
    );
    for step in 1..=8 {
        mouse(
            &mut page,
            "mouseMoved",
            far - 40.0 * step as f64 / 8.0,
            hb_y,
            1,
            0,
        )?;
    }
    let back = page
        .evaluate(&format!(
            "+(document.querySelector({})?.value)",
            json!(opacity_input)
        ))?
        .as_f64()
        .unwrap_or(-1.0);
    check(
        &mut results,
        (75.0..100.0).contains(&back),
        format!("turning back 40px takes the value down at once ({back})"),
    );
    for step in 1..=40 {
        mouse(
            &mut page,
            "mouseMoved",
            far - 40.0 + (left - far + 40.0) * step as f64 / 40.0,
            hb_y,
            1,
            0,
        )?;
    }
    let low = page
        .evaluate(&format!(
            "+(document.querySelector({})?.value)",
            json!(opacity_input)
        ))?
        .as_f64()
        .unwrap_or(-1.0);
    check(
        &mut results,
        low == 0.0,
        format!("and far left it stops at 0 ({low})"),
    );
    mouse(&mut page, "mouseReleased", left, hb_y, 0, 0)?;
    thread::sleep(Duration::from_millis(250));
    let opacity = element(&mut page, "box")?["opacity"]
        .as_f64()
        .unwrap_or(-1.0);
    check(
        &mut results,
        opacity == 0.0,
        format!("the model agrees ({opacity})"),
    );
    let w_label = mini_point(&mut page, "W")?;
    drag(&mut page, w_label, -2000.0, false, mid_x_probe)?;
    let min_width = element(&mut page, "box")?["w"].as_f64().unwrap_or(-1.0);
    check(
        &mut results,
        min_width == 1.0,
        format!("a width never goes under 1 ({min_width})"),
    );

    let found = errors(&mut page);
    check(
        &mut results,
        found.is_empty(),
        if found.is_empty() {
            "no page errors".to_string()
        } else {
            format!("no page errors: {}", found.join(" | "))
        },
    );
    page.command("Page.close", json!({}))?;

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let failed = results.len() - passed;
    if machine {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "command":"test-slides-scrub-browser",
                "shell":shell,
                "shell_sha256":shell_hash,
                "original_source_sha256":PIN,
                "checks":results.len(),
                "passed":passed,
                "failed":failed
            }))
            .map_err(invalid)?
        );
    }
    println!("\n{passed}/{} checks passed", results.len());
    if failed > 0 {
        return Err(invalid(format!(
            "{failed} slides scrub browser checks failed"
        )));
    }
    println!(
        "slides scrub: live label drags, Shift ×10, click-to-type, unit chips and mid-drag limits"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_scrub_pins_the_complete_original() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(handles("test-slides-scrub-browser"));
        assert!(!handles("test-slides-font-lifecycle-browser"));
        assert_eq!(normalized_hash(&root.join(SOURCE)).unwrap(), PIN);
        assert!(REFUSE_LOCK.contains("requestPointerLock"));
    }
}
