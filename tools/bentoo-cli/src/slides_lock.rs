// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides element-lock browser rig.
//! The original wrapper is pinned; trusted mouse/keyboard input, marquee and
//! modifier-hold clicks come from Rust/CDP with no Playwright or JS host.
use crate::browser::{Browser, Page};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path, thread, time::Duration};

const SOURCE: &str = "scripts/test-slides-lock-browser.mjs";
const PIN: &str = "0851bfc1f3f52452760c1b950020ee202b5964126a31f6523116c4d3a916f757";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
const INIT: &str =
    "(()=>{try{localStorage.setItem('bento-slideshow-started','1')}catch{};return true})()";
const BOOT: &str =
    "!!window.bento?.doc && document.querySelectorAll('.ed-sidebar .ed-thumb').length > 1";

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
            "slides lock original source changed; review its complete body before updating the pin",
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

fn click_xy(page: &mut Page, x: f64, y: f64, modifiers: u32) -> io::Result<()> {
    mouse(page, "mouseMoved", x, y, 0, modifiers)?;
    mouse(page, "mousePressed", x, y, 1, modifiers)?;
    mouse(page, "mouseReleased", x, y, 0, modifiers)?;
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

fn hold_alt(page: &mut Page, down: bool) -> io::Result<()> {
    page.command(
        "Input.dispatchKeyEvent",
        json!({
            "type":if down { "rawKeyDown" } else { "keyUp" },
            "key":"Alt","code":"AltLeft","windowsVirtualKeyCode":18,
            "nativeVirtualKeyCode":18,"modifiers":if down { 1 } else { 0 }
        }),
    )?;
    Ok(())
}

fn at(page: &mut Page, sx: f64, sy: f64) -> io::Result<(f64, f64)> {
    let point = page.evaluate(&format!(
        "(()=>{{const r=document.querySelector('.ed-stage-scale').getBoundingClientRect();const k=r.width/window.bento.doc.size.width;return {{x:r.left+{}*k,y:r.top+{}*k}}}})()",
        sx, sy
    ))?;
    Ok((
        point["x"].as_f64().unwrap_or(0.0),
        point["y"].as_f64().unwrap_or(0.0),
    ))
}

fn selected(page: &mut Page) -> io::Result<Vec<String>> {
    let value = page.evaluate(
        "(()=>[...document.querySelectorAll('.ed-layer.sel')].map((n)=>n.dataset.id).sort())()",
    )?;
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

fn load(page: &mut Page, locked: bool) -> io::Result<()> {
    page.evaluate(&format!(
        "(()=>{{const d=JSON.parse(JSON.stringify(window.bento.doc));const make=(id,x,y,w,h,extra={{}})=>({{id,type:'shape',shape:'rect',x,y,w,h,fill:'#88aadd',stroke:'none',strokeWidth:0,radius:0,...extra}});d.slides=[{{id:'lk-s1',background:'#ffffff',elements:[make('bg',0,0,1280,720,{}),make('a',100,100,200,100),make('b',400,100,200,100)]}}];return !!window.bento.loadDoc(JSON.stringify(d))}})()",
        if locked { "{locked:true}" } else { "{}" }
    ))?;
    thread::sleep(Duration::from_millis(600));
    Ok(())
}

fn open_layers(page: &mut Page) -> io::Result<()> {
    page.evaluate(
        "(()=>{const list=document.querySelector('.ed-layers');const body=list?.closest('.ed-section-body, .ed-acc-body');if(!list||list.offsetParent!==null)return;const head=list.closest('.ed-section')?.querySelector('.ed-section-title, h3, h4')||list.parentElement?.previousElementSibling;head?.click();return true})()",
    )?;
    Ok(())
}

fn marquee(page: &mut Page) -> io::Result<()> {
    let (ax, ay) = at(page, 60.0, 60.0)?;
    let (bx, by) = at(page, 700.0, 260.0)?;
    mouse(page, "mouseMoved", ax, ay, 0, 0)?;
    mouse(page, "mousePressed", ax, ay, 1, 0)?;
    for i in 1..=5 {
        let t = f64::from(i) / 5.0;
        mouse(
            page,
            "mouseMoved",
            ax + (bx - ax) * t,
            ay + (by - ay) * t,
            1,
            0,
        )?;
        thread::sleep(Duration::from_millis(16));
    }
    mouse(page, "mouseReleased", bx, by, 0, 0)?;
    thread::sleep(Duration::from_millis(300));
    Ok(())
}

fn ids(page: &mut Page) -> io::Result<String> {
    Ok(page
        .evaluate("window.bento.doc.slides[0].elements.map((e)=>e.id).join(',')")?
        .as_str()
        .unwrap_or("")
        .to_string())
}

pub fn handles(command: &str) -> bool {
    command == "test-slides-lock-browser"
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
    thread::sleep(Duration::from_millis(500));
    page.take_events();

    println!("\ncontrol: an unlocked backdrop swallows the marquee\n");
    load(&mut page, false)?;
    open_layers(&mut page)?;
    marquee(&mut page)?;
    let s = selected(&mut page)?;
    check(
        &mut results,
        !(s.contains(&"a".to_string()) && s.contains(&"b".to_string())),
        format!("unlocked backdrop: marquee does NOT select both items (got {s:?})"),
    );
    let control_errors = exceptions(&mut page).len();

    println!("\nlocked backdrop\n");
    load(&mut page, true)?;
    open_layers(&mut page)?;
    check(
        &mut results,
        page.evaluate(
            "!!document.querySelector('.ed-stage-scale .bento-el[data-locked][data-el-id=\"bg\"]')",
        )? == true,
        "the canvas marks the locked node",
    );
    check(
        &mut results,
        page.evaluate("!document.querySelector('.ed-sidebar [data-locked]')")? == true,
        "thumbnails never carry the editor-only lock attribute",
    );
    marquee(&mut page)?;
    let s = selected(&mut page)?;
    check(
        &mut results,
        s == ["a", "b"],
        format!("marquee over the backdrop selects exactly a and b (got {s:?})"),
    );
    press(&mut page, "Escape", "Escape", 27, 0, None)?;
    let (cx, cy) = at(&mut page, 900.0, 500.0)?;
    click_xy(&mut page, cx, cy, 0)?;
    thread::sleep(Duration::from_millis(250));
    let s = selected(&mut page)?;
    check(
        &mut results,
        s.is_empty(),
        format!("a click on the locked backdrop selects nothing (got {s:?})"),
    );

    println!("\nreaching a locked element\n");
    page.evaluate(
        "(()=>{document.querySelector('.ed-layer[data-id=\"bg\"]')?.click();return true})()",
    )?;
    thread::sleep(Duration::from_millis(300));
    let s = selected(&mut page)?;
    check(&mut results, s == ["bg"], "its Layers row selects it");
    check(
        &mut results,
        page.evaluate("!!document.querySelector('.ed-layer[data-id=\"bg\"] .ed-layer-lock')")?
            == true,
        "the Layers row shows a padlock",
    );
    check(
        &mut results,
        page.evaluate(
            "!!document.querySelector('.ed-stage-scale .bento-lock-sel[data-el-id=\"bg\"]')",
        )? == true,
        "selected, it shows the lock marker",
    );
    check(
        &mut results,
        page.evaluate("(()=>{const box=document.querySelector('.moveable-control-box');return !box||box.offsetParent===null||getComputedStyle(box).display==='none'||!box.querySelector('.moveable-control:not([style*=\"display: none\"])')})()")? == true,
        "selected, it has no Moveable handles",
    );
    press(&mut page, "ArrowRight", "ArrowRight", 39, 0, None)?;
    thread::sleep(Duration::from_millis(200));
    check(
        &mut results,
        page.evaluate("window.bento.doc.slides[0].elements.find((e)=>e.id==='bg').x === 0")?
            == true,
        "an arrow key does not move it",
    );
    press(&mut page, "Escape", "Escape", 27, 0, None)?;
    hold_alt(&mut page, true)?;
    click_xy(&mut page, cx, cy, 1)?;
    hold_alt(&mut page, false)?;
    thread::sleep(Duration::from_millis(250));
    let s = selected(&mut page)?;
    check(
        &mut results,
        s == ["bg"],
        "Alt-click reaches the locked element",
    );

    println!("\n⌘L\n");
    press(&mut page, "l", "KeyL", 76, 2, Some("l"))?;
    thread::sleep(Duration::from_millis(300));
    check(
        &mut results,
        page.evaluate("!('locked' in window.bento.doc.slides[0].elements.find((e)=>e.id==='bg'))")?
            == true,
        "⌘L on a locked selection unlocks it and deletes the key",
    );
    check(
        &mut results,
        page.evaluate("!document.querySelector('.ed-stage-scale .bento-el[data-locked]')")? == true,
        "the canvas node loses its mark",
    );
    press(&mut page, "l", "KeyL", 76, 2, Some("l"))?;
    thread::sleep(Duration::from_millis(300));
    check(
        &mut results,
        page.evaluate(
            "window.bento.doc.slides[0].elements.find((e)=>e.id==='bg').locked === true",
        )? == true,
        "⌘L again locks it",
    );
    press(&mut page, "Escape", "Escape", 27, 0, None)?;
    thread::sleep(Duration::from_millis(200));
    page.evaluate("(()=>{window.__lPrevented=null;window.addEventListener('keydown',(e)=>{if(e.key.toLowerCase()==='l')window.__lPrevented=e.defaultPrevented});return true})()")?;
    press(&mut page, "l", "KeyL", 76, 2, Some("l"))?;
    thread::sleep(Duration::from_millis(200));
    check(
        &mut results,
        page.evaluate("window.__lPrevented")? == false,
        "⌘L with nothing selected is left to the browser (not preventDefault-ed)",
    );
    check(
        &mut results,
        page.evaluate(
            "window.bento.doc.slides[0].elements.find((e)=>e.id==='bg').locked === true",
        )? == true,
        "...and changes nothing",
    );
    page.evaluate(
        "(()=>{document.querySelector('.ed-layer[data-id=\"a\"]')?.click();return true})()",
    )?;
    thread::sleep(Duration::from_millis(200));
    press(&mut page, "l", "KeyL", 76, 2, Some("l"))?;
    thread::sleep(Duration::from_millis(250));
    check(
        &mut results,
        page.evaluate("window.__lPrevented")? == true,
        "⌘L with a selection is handled (preventDefault-ed)",
    );
    check(
        &mut results,
        page.evaluate("window.bento.doc.slides[0].elements.find((e)=>e.id==='a').locked === true")?
            == true,
        "...and locks it",
    );

    println!("\nDelete and Cut leave locked elements alone\n");
    load(&mut page, true)?;
    page.evaluate(
        "(()=>{document.querySelector('.ed-layer[data-id=\"bg\"]')?.click();return true})()",
    )?;
    thread::sleep(Duration::from_millis(250));
    press(&mut page, "Delete", "Delete", 46, 0, None)?;
    thread::sleep(Duration::from_millis(250));
    check(
        &mut results,
        ids(&mut page)? == "bg,a,b",
        "Delete on a locked-only selection deletes nothing",
    );
    press(&mut page, "Backspace", "Backspace", 8, 0, None)?;
    thread::sleep(Duration::from_millis(250));
    check(
        &mut results,
        ids(&mut page)? == "bg,a,b",
        "Backspace on a locked-only selection deletes nothing",
    );
    page.evaluate("(()=>{document.querySelector('.ed-layer[data-id=\"bg\"]')?.click();document.querySelector('.ed-layer[data-id=\"a\"]')?.dispatchEvent(new MouseEvent('click',{bubbles:true,shiftKey:true}));return true})()")?;
    thread::sleep(Duration::from_millis(250));
    let s = selected(&mut page)?;
    check(
        &mut results,
        s == ["a", "bg"],
        "a mixed selection of a locked and an unlocked element",
    );
    press(&mut page, "Delete", "Delete", 46, 0, None)?;
    thread::sleep(Duration::from_millis(250));
    check(
        &mut results,
        ids(&mut page)? == "bg,b",
        format!(
            "Delete on a mixed selection removes only the unlocked one (got {})",
            ids(&mut page)?
        ),
    );
    let s = selected(&mut page)?;
    check(
        &mut results,
        s == ["bg"],
        "the locked element stays selected",
    );
    let clicked = page.evaluate(
        "(()=>{const b=[...document.querySelectorAll('.ed-context button')].find((b)=>b.getAttribute('aria-label')?.startsWith('Delete'));b?.click();return !!b})()",
    )? == true;
    check(
        &mut results,
        clicked,
        "the panel has a Delete button to press",
    );
    thread::sleep(Duration::from_millis(250));
    check(
        &mut results,
        ids(&mut page)? == "bg,b",
        "the panel Delete button leaves a locked element too",
    );
    press(&mut page, "l", "KeyL", 76, 2, Some("l"))?;
    thread::sleep(Duration::from_millis(250));
    press(&mut page, "Delete", "Delete", 46, 0, None)?;
    thread::sleep(Duration::from_millis(250));
    check(
        &mut results,
        ids(&mut page)? == "b",
        "after unlocking, Delete removes it",
    );

    let errs = exceptions(&mut page);
    check(
        &mut results,
        errs.len() == control_errors,
        format!(
            "no page errors once the backdrop is locked{}",
            if errs.len() > control_errors {
                format!(": {}", errs[control_errors..].join(" | "))
            } else {
                String::new()
            }
        ),
    );

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let total = results.len();
    if machine {
        println!(
            "{}",
            json!({"command":"test-slides-lock-browser","passed":passed,"checks":total,"failures":total-passed})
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
