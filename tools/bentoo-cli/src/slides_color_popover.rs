// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides colour-popover browser rig.
//! The original wrapper is pinned; swatch clicks, drags, typed values,
//! theme links, gradient handles and undo/redo come from Rust/CDP.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path, thread, time::Duration};

const SOURCE: &str = "scripts/test-slides-color-popover-browser.mjs";
const PIN: &str = "e926b55e3b241745c5d7d473a70abcea1c1c8b55d1881392f7ff99519fa6c508";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
const BOOT: &str = "!!window.bento?.doc && !!document.querySelector('.ed-props .ed-tabs')";
const INIT: &str =
    "(()=>{try{localStorage.setItem('bento-slideshow-started','1')}catch{};return true})()";
const SWATCH: &str =
    ".ed-props .ed-section[data-key=\"Fill\"] + .ed-section-body input[type=color]";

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
            "slides color-popover original source changed; review its complete body before updating the pin",
        ));
    }
    let shell = root.join(SHELL).canonicalize().map_err(|_| {
        invalid(
            "slides packaged shell is missing; build it with bentoo build --app slides before running this rig",
        )
    })?;
    let shell_hash = format!("{:x}", Sha256::digest(fs::read(&shell)?));
    let url = reqwest::Url::from_file_path(&shell)
        .map(|url| url.to_string())
        .map_err(|_| invalid("invalid packaged shell path"))?;
    Ok((url, shell_hash))
}

fn key(page: &mut Page, name: &str, code: &str, vk: u32, text: Option<&str>) -> io::Result<()> {
    for kind in ["keyDown", "keyUp"] {
        let mut params = json!({
            "type":kind,"key":name,"code":code,
            "windowsVirtualKeyCode":vk,"nativeVirtualKeyCode":vk,"modifiers":0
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

fn mouse(
    page: &mut Page,
    kind: &str,
    x: f64,
    y: f64,
    buttons: i32,
    click_count: i32,
) -> io::Result<()> {
    page.command(
        "Input.dispatchMouseEvent",
        json!({
            "type":kind,"x":x,"y":y,"modifiers":0,
            "button":if kind == "mouseMoved" { "none" } else { "left" },
            "buttons":buttons,"clickCount":click_count,"pointerType":"mouse"
        }),
    )?;
    Ok(())
}

fn click_xy(page: &mut Page, x: f64, y: f64) -> io::Result<()> {
    mouse(page, "mouseMoved", x, y, 0, 1)?;
    mouse(page, "mousePressed", x, y, 1, 1)?;
    mouse(page, "mouseReleased", x, y, 0, 1)?;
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

fn click_selector(page: &mut Page, selector: &str) -> io::Result<bool> {
    let Ok((x, y, w, h)) = box_of(page, selector) else {
        return Ok(false);
    };
    click_xy(page, x + w / 2.0, y + h / 2.0)?;
    Ok(true)
}

fn drag(page: &mut Page, from: (f64, f64), to: (f64, f64), steps: i32) -> io::Result<()> {
    mouse(page, "mouseMoved", from.0, from.1, 0, 1)?;
    mouse(page, "mousePressed", from.0, from.1, 1, 1)?;
    for i in 1..=steps {
        let t = f64::from(i) / f64::from(steps);
        mouse(
            page,
            "mouseMoved",
            from.0 + (to.0 - from.0) * t,
            from.1 + (to.1 - from.1) * t,
            1,
            1,
        )?;
    }
    mouse(page, "mouseReleased", to.0, to.1, 0, 1)?;
    Ok(())
}

fn fill(page: &mut Page, selector: &str, value: &str, enter: bool) -> io::Result<()> {
    let expression = format!(
        "(()=>{{const e=document.querySelector({});if(!e)return false;e.focus();e.value={};e.dispatchEvent(new Event('input',{{bubbles:true}}));e.dispatchEvent(new Event('change',{{bubbles:true}}));return true}})()",
        json!(selector),
        json!(value)
    );
    if page.evaluate(&expression)? != true {
        return Err(invalid(format!("missing input {selector}")));
    }
    if enter {
        key(page, "Enter", "Enter", 13, Some("\r"))?;
        thread::sleep(Duration::from_millis(250));
    }
    Ok(())
}

fn select_option(page: &mut Page, selector: &str, value: &str) -> io::Result<()> {
    let expression = format!(
        "(()=>{{const e=document.querySelector({});if(!e)return false;e.value={};e.dispatchEvent(new Event('change',{{bubbles:true}}));e.dispatchEvent(new Event('input',{{bubbles:true}}));return true}})()",
        json!(selector),
        json!(value)
    );
    if page.evaluate(&expression)? != true {
        return Err(invalid(format!("missing select {selector}")));
    }
    thread::sleep(Duration::from_millis(50));
    Ok(())
}

fn el(page: &mut Page, id: &str) -> io::Result<Value> {
    page.evaluate(&format!(
        "JSON.parse(JSON.stringify(window.bento.doc.slides[0].elements.find((e)=>e.id==={})))",
        json!(id)
    ))
}

fn fill_of(page: &mut Page, id: &str) -> io::Result<String> {
    Ok(el(page, id)?["fill"].as_str().unwrap_or("").to_string())
}

fn select(page: &mut Page, id: &str) -> io::Result<()> {
    page.evaluate(&format!(
        "document.querySelector('.ed-layer[data-id=\"{}\"]')?.click()",
        id
    ))?;
    thread::sleep(Duration::from_millis(200));
    Ok(())
}

fn open_pop(page: &mut Page) -> io::Result<()> {
    let (x, y, w, h) = box_of(page, SWATCH)?;
    click_xy(page, x + w / 2.0, y + h / 2.0)?;
    thread::sleep(Duration::from_millis(150));
    Ok(())
}

fn pop_count(page: &mut Page) -> io::Result<i64> {
    Ok(page
        .evaluate("document.querySelectorAll('.ed-cpop').length")?
        .as_i64()
        .unwrap_or(-1))
}

fn undo(page: &mut Page) -> io::Result<()> {
    page.evaluate("window.bento.undo()")?;
    thread::sleep(Duration::from_millis(200));
    Ok(())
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

pub fn handles(command: &str) -> bool {
    command == "test-slides-color-popover-browser"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(io::Error::other(format!("unexpected argument: {other}"))),
        }
    }
    let (shell_url, shell_hash) = approve(root)?;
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
    page.command("Page.navigate", json!({"url":shell_url}))?;
    page.wait(BOOT)?;
    let els = json!([
        {"id":"r","type":"shape","shape":"rect","x":100,"y":100,"w":200,"h":100,
         "rotation":0,"opacity":1,"fill":"#ff0000","stroke":"transparent","strokeWidth":0,"radius":0},
        {"id":"q","type":"shape","shape":"rect","x":400,"y":100,"w":200,"h":100,
         "rotation":0,"opacity":1,"fill":"#123456","stroke":"transparent","strokeWidth":0,"radius":0}
    ]);
    let loaded = page.evaluate(&format!(
        "(()=>{{const d=JSON.parse(JSON.stringify(window.bento.doc));d.theme.accent='#F7A600';d.slides=[{{id:'s1',background:'#ffffff',elements:{}}}];return !!window.bento.loadDoc(JSON.stringify(d))}})()",
        json!(els)
    ))?;
    if loaded != true {
        return Err(invalid("color-popover rig could not load its deck"));
    }
    thread::sleep(Duration::from_millis(300));

    println!("\n1. opens ours, never the browser's\n");
    select(&mut page, "r")?;
    let native = page.evaluate(&format!(
        "(()=>{{const c=document.querySelector({});return new Promise((res)=>{{c.addEventListener('click',(e)=>setTimeout(()=>res(e.defaultPrevented)),{{once:true}});c.click()}})}})()",
        json!(SWATCH)
    ))?;
    check(
        &mut results,
        native == true,
        "the swatch click is cancelled: the native picker never opens",
    );
    check(
        &mut results,
        pop_count(&mut page)? == 1,
        "the popover is open",
    );
    let has = page.evaluate(
        "!!document.querySelector('.ed-cpop .ed-cpop-sv') && !!document.querySelector('.ed-cpop .ed-cpop-hue') && !!document.querySelector('.ed-cpop .ed-cpop-alpha') && !!document.querySelector('.ed-cpop .ed-cpop-text')",
    )?;
    check(
        &mut results,
        has == true,
        "it has the square, hue, opacity and value",
    );
    let pw = page
        .evaluate("document.querySelector('.ed-cpop').offsetWidth")?
        .as_f64()
        .unwrap_or(-1.0);
    check(
        &mut results,
        (pw - 248.0).abs() < 0.5,
        format!("it is 248px wide ({pw})"),
    );
    let swatches = page
        .evaluate("document.querySelectorAll('.ed-cpop .ed-cpop-swatch').length")?
        .as_i64()
        .unwrap_or(0);
    check(
        &mut results,
        swatches >= 2,
        "it offers swatches (theme, and this slide)",
    );

    println!("\n2. a drag previews, closing commits once\n");
    let (sx, sy, sw, sh) = box_of(&mut page, ".ed-cpop .ed-cpop-sv")?;
    let from = (sx + sw * 0.5, sy + sh * 0.5);
    let to = (sx + sw * 0.2, sy + sh * 0.2);
    mouse(&mut page, "mouseMoved", from.0, from.1, 0, 1)?;
    mouse(&mut page, "mousePressed", from.0, from.1, 1, 1)?;
    for i in 1..=5 {
        let t = f64::from(i) / 5.0;
        mouse(
            &mut page,
            "mouseMoved",
            from.0 + (to.0 - from.0) * t,
            from.1 + (to.1 - from.1) * t,
            1,
            1,
        )?;
    }
    let live = el(&mut page, "r")?["fill"]
        .as_str()
        .unwrap_or("")
        .to_string();
    mouse(&mut page, "mouseReleased", to.0, to.1, 0, 1)?;
    check(
        &mut results,
        live != "#ff0000",
        format!("the fill previews while dragging ({live})"),
    );
    click_xy(&mut page, 1300.0, 900.0)?;
    thread::sleep(Duration::from_millis(250));
    check(
        &mut results,
        pop_count(&mut page)? == 0,
        "a click outside closes it",
    );
    let committed = el(&mut page, "r")?["fill"]
        .as_str()
        .unwrap_or("")
        .to_string();
    check(
        &mut results,
        committed == live,
        format!("and keeps the colour ({committed})"),
    );
    undo(&mut page)?;
    check(
        &mut results,
        el(&mut page, "r")?["fill"] == "#ff0000",
        "one undo takes the whole pick back",
    );

    println!("\n3. typed values\n");
    select(&mut page, "r")?;
    open_pop(&mut page)?;
    fill(&mut page, ".ed-cpop .ed-cpop-text", "00ff88", true)?;
    let hex = fill_of(&mut page, "r")?;
    check(
        &mut results,
        hex == "#00ff88",
        format!("a typed hex is the colour ({hex})"),
    );
    check(
        &mut results,
        pop_count(&mut page)? == 0,
        "Enter closes the popover",
    );
    open_pop(&mut page)?;
    select_option(&mut page, ".ed-cpop select", "rgb")?;
    let rgb_text = page
        .evaluate("document.querySelector('.ed-cpop .ed-cpop-text').value")?
        .as_str()
        .unwrap_or("")
        .to_string();
    check(
        &mut results,
        rgb_text == "0, 255, 136",
        format!("the RGB model reads r, g, b ({rgb_text})"),
    );
    fill(&mut page, ".ed-cpop .ed-cpop-text", "10, 20, 30", true)?;
    let rgb_fill = fill_of(&mut page, "r")?;
    check(
        &mut results,
        rgb_fill == "#0a141e",
        format!("and takes it ({rgb_fill})"),
    );
    open_pop(&mut page)?;
    select_option(&mut page, ".ed-cpop select", "hex")?;
    fill(&mut page, ".ed-cpop .ed-cpop-text", "rebeccapurple", true)?;
    let named = fill_of(&mut page, "r")?;
    check(
        &mut results,
        named == "#663399",
        format!("a CSS name is understood ({named})"),
    );

    println!("\n4. a theme swatch links the slot\n");
    fill(
        &mut page,
        ".ed-props .ed-section[data-key=\"Fill\"] + .ed-section-body .ed-color-alpha input",
        "50",
        true,
    )?;
    page.evaluate("document.activeElement?.blur()")?;
    thread::sleep(Duration::from_millis(200));
    open_pop(&mut page)?;
    let clicked = click_selector(&mut page, ".ed-cpop .ed-cpop-swatch[title=\"Accent 1\"]")?;
    if !clicked {
        return Err(invalid("Accent 1 swatch is missing"));
    }
    thread::sleep(Duration::from_millis(250));
    let linked = el(&mut page, "r")?;
    check(
        &mut results,
        linked["themeRefs"]["fill"] == "accent1 /a" && linked["fill"] == "rgba(247, 166, 0, 0.5)",
        format!(
            "Accent 1 is linked with the 50% kept ({}, {})",
            linked["fill"], linked["themeRefs"]
        ),
    );
    check(
        &mut results,
        pop_count(&mut page)? == 0,
        "and the popover closed",
    );

    println!("\n5. Esc closes and keeps what it shows; one undo takes it back\n");
    select(&mut page, "q")?;
    let stack0 = page.evaluate("JSON.stringify(window.bento.doc)")?;
    open_pop(&mut page)?;
    fill(&mut page, ".ed-cpop .ed-cpop-hue", "200", false)?;
    thread::sleep(Duration::from_millis(100));
    let preview = fill_of(&mut page, "q")?;
    check(
        &mut results,
        preview != "#123456",
        format!("the hue slider previews ({preview})"),
    );
    key(&mut page, "Escape", "Escape", 27, None)?;
    thread::sleep(Duration::from_millis(250));
    let kept = fill_of(&mut page, "q")?;
    check(
        &mut results,
        kept != "#123456" && pop_count(&mut page)? == 0,
        format!("Esc closes the popover and keeps the previewed colour ({kept})"),
    );
    let focused = page.evaluate(&format!(
        "document.activeElement?.matches({})",
        json!(SWATCH)
    ))?;
    check(&mut results, focused == true, "focus is back on the swatch");
    undo(&mut page)?;
    check(
        &mut results,
        el(&mut page, "q")?["fill"] == "#123456"
            && page.evaluate("JSON.stringify(window.bento.doc)")? == stack0,
        "ONE undo restores the colour and the document exactly",
    );
    undo(&mut page)?;
    check(
        &mut results,
        el(&mut page, "r")?["themeRefs"]["fill"].is_null(),
        "the undo after it is the edit before — the pick was one step",
    );

    println!("\n6. the see-through swatch\n");
    page.evaluate("window.bento.redo()")?;
    thread::sleep(Duration::from_millis(200));
    select(&mut page, "r")?;
    let r_see = page.evaluate(&format!(
        "document.querySelector({})?.classList.contains('ed-see-through')",
        json!(SWATCH)
    ))?;
    check(
        &mut results,
        r_see == true,
        "a 50% fill marks its swatch see-through",
    );
    select(&mut page, "q")?;
    let q_see = page.evaluate(&format!(
        "document.querySelector({})?.classList.contains('ed-see-through')",
        json!(SWATCH)
    ))?;
    check(&mut results, q_see != true, "an opaque one does not");

    println!("\n7. switched to a gradient, Esc hands focus to what took the swatch's place\n");
    open_pop(&mut page)?;
    let radial = click_selector(&mut page, ".ed-cpop .ed-cpop-kinds [data-kind=\"radial\"]");
    if !radial? {
        return Err(invalid("radial gradient control is missing"));
    }
    thread::sleep(Duration::from_millis(150));
    key(&mut page, "Escape", "Escape", 27, None)?;
    thread::sleep(Duration::from_millis(250));
    let on = page
        .evaluate("document.activeElement?.className ?? ''")?
        .as_str()
        .unwrap_or("")
        .to_string();
    let handle = page
        .evaluate("document.querySelectorAll('.ed-stage-scale .ed-grad-layer').length")?
        .as_i64()
        .unwrap_or(0);
    check(
        &mut results,
        on.contains("ed-gradchip") && handle == 1,
        format!(
            "focus is on the gradient chip and the canvas handle stays (focus: {}, handles: {handle})",
            if on.is_empty() { "body" } else { &on }
        ),
    );

    println!("\n8. the canvas handle works with the popover open\n");
    let chip = click_selector(&mut page, ".ed-props .ed-gradchip");
    if !chip? {
        return Err(invalid("gradient chip is missing"));
    }
    thread::sleep(Duration::from_millis(150));
    let g0 = page.evaluate(
        "JSON.stringify(window.bento.doc.slides[0].elements.find((e)=>e.id==='q').fillGradient)",
    )?;
    let (kx, ky, kw, kh) = box_of(&mut page, ".ed-stage-scale .ed-grad-knob")?;
    drag(
        &mut page,
        (kx + kw / 2.0, ky + kh / 2.0),
        (kx + 40.0, ky + 30.0),
        6,
    )?;
    thread::sleep(Duration::from_millis(200));
    let g1 = page.evaluate(
        "JSON.stringify(window.bento.doc.slides[0].elements.find((e)=>e.id==='q').fillGradient)",
    )?;
    let open = pop_count(&mut page)?;
    check(
        &mut results,
        open == 1 && g1 != g0,
        format!(
            "a handle drag keeps the popover open and moves the gradient (open: {open}, moved: {})",
            g1 != g0
        ),
    );
    key(&mut page, "Escape", "Escape", 27, None)?;
    thread::sleep(Duration::from_millis(200));
    let found = exceptions(&mut page);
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
                "command":"test-slides-color-popover-browser",
                "shell":shell_url,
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
            "{failed} slides color-popover browser checks failed"
        )));
    }
    println!("slides colour popover: live preview, one undo, typed values, theme links and gradient handles");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_color_popover_pins_the_complete_original() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(handles("test-slides-color-popover-browser"));
        assert!(!handles("test-slides-swatch-egress-browser"));
        assert_eq!(normalized_hash(&root.join(SOURCE)).unwrap(), PIN);
        assert!(SWATCH.contains("ed-section[data-key=\"Fill\"]"));
    }
}
