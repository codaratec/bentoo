// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides drag-copy browser rig. The
//! original wrapper is pinned; every assertion is driven through the real
//! editor with trusted Chrome/CDP mouse and key events, without Playwright or
//! a JavaScript host process.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path, thread, time::Duration};

const SOURCE: &str = "scripts/test-slides-drag-copy-browser.mjs";
const PIN: &str = "806f0f3c2a4ba1906984a66104f8b485b7ae6cc396f976c2637b53ecb82f35fa";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
const SHIFT: u32 = 8;
const CTRL: u32 = 2;
const ALT: u32 = 1;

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
            "slides drag-copy original source changed; review its complete body before updating the pin",
        ));
    }
    let shell = root.join(SHELL).canonicalize().map_err(|_| {
        invalid(
            "slides packaged shell is missing; build it with bentoo build --app slides --single before running this rig",
        )
    })?;
    let shell_hash = format!("{:x}", Sha256::digest(fs::read(&shell)?));
    Ok((shell.to_string_lossy().into_owned(), shell_hash))
}

fn arrive(browser: &Browser, shell: &str) -> io::Result<Page> {
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1440,"height":900,"deviceScaleFactor":1,"mobile":false}),
    )?;
    page.command(
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source":"try{localStorage.setItem('bento-slideshow-started','1')}catch(e){}"}),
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
    page.wait("!!window.bento?.doc && !!document.querySelector('.ed-stage-scale')")?;
    if page.evaluate("(()=>{window.__bentoPageErrors=[];window.addEventListener('error',e=>window.__bentoPageErrors.push(String(e.message)));return true})()")? != true {
        return Err(invalid("drag-copy rig could not install its page-error audit"));
    }
    Ok(page)
}

fn load(page: &mut Page) -> io::Result<()> {
    let expression = "(()=>{const d=JSON.parse(JSON.stringify(window.bento.doc));const r=(id,x,y,w,h,extra={})=>({id,type:'shape',shape:'rect',x,y,w,h,rotation:0,opacity:1,fill:'#4b8cf5',stroke:'transparent',strokeWidth:0,radius:0,...extra});d.slides=[{id:'s',background:'#fff',transition:'none',notes:'',elements:[r('back',100,400,500,300,{fill:'#dddddd'}),r('front',200,450,120,120,{fill:'#ff6b6b'}),r('g1',800,100,150,150,{groupId:'g',groupName:'Pair'}),r('g2',1000,100,150,150,{groupId:'g',groupName:'Pair'}),r('solo',800,500,200,150,{fill:'#7bd389'})]}];window.bento.loadDoc(JSON.stringify(d));return true})()";
    if page.evaluate(expression)? != true {
        return Err(invalid("slides drag-copy rig could not load its document"));
    }
    thread::sleep(Duration::from_millis(400));
    Ok(())
}

fn platform_modifier(page: &mut Page) -> io::Result<u32> {
    if page.evaluate("/Mac|iPhone|iPad/.test(navigator.platform)")? == true {
        Ok(4)
    } else {
        Ok(CTRL)
    }
}

fn center(page: &mut Page, id: &str) -> io::Result<(f64, f64)> {
    let value = page.evaluate(&format!(
        "(()=>{{const b=document.querySelector('.ed-stage-scale [data-el-id=\"{id}\"]').getBoundingClientRect();return {{x:b.left+b.width/2,y:b.top+b.height/2}}}})()"
    ))?;
    let (Some(x), Some(y)) = (value["x"].as_f64(), value["y"].as_f64()) else {
        return Err(invalid(format!("{id} has no box")));
    };
    Ok((x, y))
}

fn mouse_event(
    page: &mut Page,
    kind: &str,
    x: f64,
    y: f64,
    buttons: u32,
    modifiers: u32,
) -> io::Result<()> {
    page.command(
        "Input.dispatchMouseEvent",
        json!({"type":kind,"x":x,"y":y,
               "button":if kind == "mouseMoved" || kind == "mouseWheel" { "none" } else { "left" },
               "buttons":buttons,"modifiers":modifiers,"clickCount":1}),
    )?;
    Ok(())
}

fn mouse_move(page: &mut Page, x: f64, y: f64, modifiers: u32) -> io::Result<()> {
    mouse_event(page, "mouseMoved", x, y, 0, modifiers)
}

fn mouse_click(page: &mut Page, x: f64, y: f64, modifiers: u32) -> io::Result<()> {
    mouse_move(page, x, y, modifiers)?;
    mouse_event(page, "mousePressed", x, y, 1, modifiers)?;
    mouse_event(page, "mouseReleased", x, y, 0, modifiers)
}

fn wheel(page: &mut Page, x: f64, y: f64, modifiers: u32) -> io::Result<()> {
    page.command(
        "Input.dispatchMouseEvent",
        json!({"type":"mouseWheel","x":x,"y":y,"deltaX":0,"deltaY":120,
               "button":"none","buttons":0,"modifiers":modifiers,"clickCount":1}),
    )?;
    Ok(())
}

fn key(
    page: &mut Page,
    kind: &str,
    name: &str,
    code: &str,
    number: u32,
    modifiers: u32,
) -> io::Result<()> {
    page.command(
        "Input.dispatchKeyEvent",
        json!({"type":kind,"key":name,"code":code,
               "windowsVirtualKeyCode":number,"nativeVirtualKeyCode":number,
               "modifiers":modifiers}),
    )?;
    Ok(())
}

fn modifier_down(page: &mut Page, modifier: u32) -> io::Result<()> {
    match modifier {
        CTRL => key(page, "rawKeyDown", "Control", "ControlLeft", 17, CTRL),
        ALT => key(page, "rawKeyDown", "Alt", "AltLeft", 18, ALT),
        SHIFT => key(page, "rawKeyDown", "Shift", "ShiftLeft", 16, SHIFT),
        4 => key(page, "rawKeyDown", "Meta", "MetaLeft", 91, 4),
        other => Err(invalid(format!("unsupported modifier {other}"))),
    }
}

fn modifier_up(page: &mut Page, modifier: u32) -> io::Result<()> {
    match modifier {
        CTRL => key(page, "keyUp", "Control", "ControlLeft", 17, 0),
        ALT => key(page, "keyUp", "Alt", "AltLeft", 18, 0),
        SHIFT => key(page, "keyUp", "Shift", "ShiftLeft", 16, 0),
        4 => key(page, "keyUp", "Meta", "MetaLeft", 91, 0),
        other => Err(invalid(format!("unsupported modifier {other}"))),
    }
}

fn press_escape(page: &mut Page, modifiers: u32) -> io::Result<()> {
    key(page, "rawKeyDown", "Escape", "Escape", 27, modifiers)?;
    key(page, "keyUp", "Escape", "Escape", 27, 0)
}

fn press_undo(page: &mut Page, modifier: u32) -> io::Result<()> {
    key(page, "rawKeyDown", "z", "KeyZ", 90, modifier)?;
    key(page, "keyUp", "z", "KeyZ", 90, 0)
}

fn hover(page: &mut Page) -> io::Result<String> {
    let value = page.evaluate("document.querySelector('.ed-hover-box')?.dataset.ids ?? ''")?;
    Ok(value.as_str().unwrap_or_default().to_string())
}

fn hover_group(page: &mut Page) -> io::Result<String> {
    let mut ids: Vec<String> = hover(page)?
        .split_whitespace()
        .map(str::to_string)
        .collect();
    ids.sort();
    Ok(ids.join(","))
}

fn start_sampling(page: &mut Page) -> io::Result<()> {
    let from = page.evaluate(
        "(()=>{const n=document.querySelector('.ed-stage-scale [data-el-id=\"solo\"]');return {left:n.style.left,top:n.style.top}})()",
    )?;
    let left = json!(from["left"]);
    let top = json!(from["top"]);
    let expression = format!(
        "(([l,t])=>{{window.__empty=0;window.__frames=0;window.__sampling=true;const tick=()=>{{if(!window.__sampling)return;window.__frames++;const here=[...document.querySelectorAll('.ed-stage-scale .bento-el')].some(n=>n.style.left===l&&n.style.top===t&&n.offsetParent&&getComputedStyle(n).visibility!=='hidden'&&(n.dataset.elId==='solo'||n.classList.contains('ed-copy-ghost')));if(!here)window.__empty++;requestAnimationFrame(tick)}};requestAnimationFrame(tick);return true}})([{left},{top}])"
    );
    if page.evaluate(&expression)? != true {
        return Err(invalid("could not install the drag frame sampler"));
    }
    Ok(())
}

fn green_positions(page: &mut Page) -> io::Result<Vec<String>> {
    let value = page.evaluate(
        "window.bento.doc.slides[0].elements.filter(e=>e.fill==='#7bd389').map(e=>`${e.x},${e.y}`)",
    )?;
    Ok(value
        .as_array()
        .map(|rows| {
            rows.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default())
}

fn check(results: &mut Vec<(bool, String)>, condition: bool, message: String) {
    println!("  {}    {}", if condition { "ok" } else { "FAIL" }, message);
    results.push((condition, message));
}

fn run_scenarios(page: &mut Page) -> io::Result<Vec<(bool, String)>> {
    let mut results = Vec::new();
    let mut events = Vec::new();
    events.extend(page.take_events());
    let error_mark = events.len();
    let modifier = platform_modifier(page)?;
    load(page)?;

    let g1 = center(page, "g1")?;
    mouse_move(page, g1.0 - 10.0, g1.1 - 10.0, 0)?;
    mouse_move(page, g1.0, g1.1, 0)?;
    thread::sleep(Duration::from_millis(120));
    check(
        &mut results,
        hover_group(page)? == "g1,g2",
        format!("no key: the whole group ({})", hover(page)?),
    );
    modifier_down(page, modifier)?;
    thread::sleep(Duration::from_millis(120));
    check(
        &mut results,
        hover(page)? == "g1",
        format!("⌘ held, pointer still: the exact member ({})", hover(page)?),
    );
    modifier_up(page, modifier)?;
    thread::sleep(Duration::from_millis(120));
    check(
        &mut results,
        hover_group(page)? == "g1,g2",
        "released: back to the group".into(),
    );

    let front = center(page, "front")?;
    mouse_move(page, front.0, front.1, 0)?;
    thread::sleep(Duration::from_millis(100));
    mouse_click(page, front.0, front.1, 0)?;
    thread::sleep(Duration::from_millis(250));
    check(
        &mut results,
        hover(page)?.is_empty(),
        "nothing is outlined over what is selected".into(),
    );
    modifier_down(page, ALT)?;
    mouse_move(page, front.0 + 1.0, front.1 + 1.0, ALT)?;
    thread::sleep(Duration::from_millis(120));
    check(
        &mut results,
        hover(page)? == "back",
        format!(
            "Alt held over the selection: the next one down the dig ({})",
            hover(page)?
        ),
    );
    modifier_up(page, ALT)?;
    thread::sleep(Duration::from_millis(100));

    let solo = center(page, "solo")?;
    mouse_click(page, solo.0, solo.1, 0)?;
    thread::sleep(Duration::from_millis(250));
    start_sampling(page)?;
    modifier_down(page, modifier)?;
    mouse_move(page, solo.0, solo.1, modifier)?;
    mouse_event(page, "mousePressed", solo.0, solo.1, 1, modifier)?;
    for i in 1..=12 {
        mouse_move(
            page,
            solo.0 - i as f64 * 25.0,
            solo.1 + i as f64 * 8.0,
            modifier,
        )?;
        thread::sleep(Duration::from_millis(16));
    }
    wheel(page, solo.0 - 300.0, solo.1 + 96.0, modifier)?;
    thread::sleep(Duration::from_millis(80));
    for i in 13..=18 {
        mouse_move(
            page,
            solo.0 - i as f64 * 25.0,
            solo.1 + i as f64 * 8.0,
            modifier,
        )?;
        thread::sleep(Duration::from_millis(16));
    }
    let mid = page.evaluate("({empty:window.__empty,frames:window.__frames})")?;
    mouse_event(
        page,
        "mouseReleased",
        solo.0 - 450.0,
        solo.1 + 144.0,
        0,
        modifier,
    )?;
    modifier_up(page, modifier)?;
    thread::sleep(Duration::from_millis(300));
    page.evaluate("window.__sampling=false")?;
    let empty = mid["empty"].as_u64().unwrap_or_default();
    let frames = mid["frames"].as_u64().unwrap_or_default();
    check(
        &mut results,
        frames > 10 && empty == 0,
        format!(
            "the original's spot is drawn in every frame of the drag ({empty} empty of {frames})"
        ),
    );
    let after = green_positions(page)?;
    check(
        &mut results,
        after.len() == 2 && after.iter().any(|pos| pos == "800,500"),
        format!(
            "the drop leaves the original where it was and a copy ({})",
            after.join(" | ")
        ),
    );
    let ghosts = page.evaluate("document.querySelectorAll('.ed-copy-ghost').length")?;
    check(
        &mut results,
        ghosts == json!(0),
        "no stand-in is left behind".into(),
    );
    press_undo(page, modifier)?;
    thread::sleep(Duration::from_millis(250));
    let undone = green_positions(page)?;
    check(
        &mut results,
        undone.len() == 1,
        "one undo removes the copy".into(),
    );

    let solo2 = center(page, "solo")?;
    mouse_click(page, solo2.0, solo2.1, 0)?;
    thread::sleep(Duration::from_millis(250));
    modifier_down(page, modifier)?;
    mouse_move(page, solo2.0, solo2.1, modifier)?;
    mouse_event(page, "mousePressed", solo2.0, solo2.1, 1, modifier)?;
    for i in 1..=8 {
        mouse_move(
            page,
            solo2.0 + i as f64 * 20.0,
            solo2.1 + i as f64 * 10.0,
            modifier,
        )?;
        thread::sleep(Duration::from_millis(16));
    }
    press_escape(page, modifier)?;
    thread::sleep(Duration::from_millis(100));
    mouse_event(
        page,
        "mouseReleased",
        solo2.0 + 160.0,
        solo2.1 + 80.0,
        0,
        modifier,
    )?;
    modifier_up(page, modifier)?;
    thread::sleep(Duration::from_millis(300));
    let cancel = green_positions(page)?;
    check(
        &mut results,
        cancel.len() == 1 && cancel[0] == "800,500",
        format!(
            "no copy, the original where it was ({})",
            cancel.join(" | ")
        ),
    );
    check(
        &mut results,
        page.evaluate(
            "(()=>{const n=document.querySelector('.ed-stage-scale [data-el-id=\"solo\"]');return n.style.left==='800px'&&n.style.top==='500px'})()",
        )? == true,
        "and drawn back in place".into(),
    );

    events.extend(page.take_events());
    let mut errors: Vec<String> = events[error_mark..]
        .iter()
        .filter(|event| event["method"] == "Runtime.exceptionThrown")
        .map(|event| event["params"]["exceptionDetails"].to_string())
        .collect();
    let page_errors = page.evaluate("window.__bentoPageErrors || []")?;
    if let Some(rows) = page_errors.as_array() {
        errors.extend(rows.iter().filter_map(Value::as_str).map(str::to_string));
    }
    check(
        &mut results,
        errors.is_empty(),
        format!(
            "no page errors{}",
            if errors.is_empty() {
                String::new()
            } else {
                format!(": {}", errors.join(" | "))
            }
        ),
    );
    Ok(results)
}

pub fn handles(command: &str) -> bool {
    command == "test-slides-drag-copy-browser"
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
    let mut page = arrive(&browser, &shell)?;
    let results = run_scenarios(&mut page)?;
    page.command("Page.close", json!({}))?;
    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let failed = results.len() - passed;
    if machine {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "command":"test-slides-drag-copy-browser",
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
            "{failed} slides drag-copy browser checks failed"
        )));
    }
    println!("slides drag copy: hover outlines the pick and a copy-drag keeps the source drawn");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_drag_copy_pins_the_complete_original() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(handles("test-slides-drag-copy-browser"));
        assert!(!handles("test-slides-stacks-browser"));
        assert_eq!(normalized_hash(&root.join(SOURCE)).unwrap(), PIN);
    }
}
