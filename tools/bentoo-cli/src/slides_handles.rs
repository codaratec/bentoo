// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides selection-handles browser rig.
//! The original wrapper is pinned; every zoom, pick and drag comes from
//! Rust/CDP, without Playwright or a JavaScript host process.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path, thread, time::Duration};

const SOURCE: &str = "scripts/test-slides-handles-browser.mjs";
const PIN: &str = "864287d288f55a1b981a46ff25fba5ed113ece264d86a583d84264b3f174df13";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
const LOAD: &str = r#"(()=>{const d=JSON.parse(JSON.stringify(window.bento.doc));const r=(id,x,y,w,h)=>({id,type:'shape',shape:'ellipse',x,y,w,h,rotation:0,opacity:1,fill:'#4b8cf5',stroke:'transparent',strokeWidth:0,radius:0});d.slides=[{id:'s',background:'#fff',transition:'none',notes:'',elements:[r('tiny',100,100,30,30),r('small',300,100,90,90),r('big',600,100,500,300),r('line',100,500,400,30)]}];window.bento.loadDoc(JSON.stringify(d));return true})()"#;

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
            "slides handles original source changed; review its complete body before updating the pin",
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
    page.command("Runtime.enable", json!({}))?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1440,"height":900,"deviceScaleFactor":1,"mobile":false}),
    )?;
    page.command(
        "Fetch.enable",
        json!({"patterns":[
            {"urlPattern":"http://*","requestStage":"Request"},
            {"urlPattern":"https://*","requestStage":"Request"}
        ]}),
    )?;
    page.command(
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source":"try{localStorage.setItem('bento-slideshow-started','1')}catch(e){}"}),
    )?;
    let url =
        reqwest::Url::from_file_path(shell).map_err(|_| invalid("invalid packaged shell path"))?;
    page.command("Page.navigate", json!({"url":url.as_str()}))?;
    page.wait("!!window.bento?.doc && !!document.querySelector('.ed-stage-scale')")?;
    page.evaluate(LOAD)?;
    thread::sleep(Duration::from_millis(400));
    Ok(page)
}

fn point(page: &mut Page, expression: &str) -> io::Result<(f64, f64)> {
    let value = page.evaluate(expression)?;
    let x = value["x"]
        .as_f64()
        .ok_or_else(|| invalid("point has no x"))?;
    let y = value["y"]
        .as_f64()
        .ok_or_else(|| invalid("point has no y"))?;
    Ok((x, y))
}

fn mouse_event(page: &mut Page, kind: &str, x: f64, y: f64, buttons: u32) -> io::Result<()> {
    page.command(
        "Input.dispatchMouseEvent",
        json!({
            "type":kind,
            "x":x,
            "y":y,
            "button":if kind == "mouseMoved" { "none" } else { "left" },
            "buttons":buttons,
            "clickCount":1,
            "pointerType":"mouse"
        }),
    )?;
    Ok(())
}

fn click_point(page: &mut Page, (x, y): (f64, f64)) -> io::Result<()> {
    mouse_event(page, "mouseMoved", x, y, 0)?;
    mouse_event(page, "mousePressed", x, y, 1)?;
    mouse_event(page, "mouseReleased", x, y, 0)?;
    Ok(())
}

fn key_event(
    page: &mut Page,
    kind: &str,
    key: &str,
    code: &str,
    number: u32,
    modifiers: u32,
) -> io::Result<()> {
    page.command(
        "Input.dispatchKeyEvent",
        json!({
            "type":kind,
            "key":key,
            "code":code,
            "windowsVirtualKeyCode":number,
            "nativeVirtualKeyCode":number,
            "modifiers":modifiers
        }),
    )?;
    Ok(())
}

fn zoom_out(page: &mut Page) -> io::Result<()> {
    key_event(page, "rawKeyDown", "Control", "ControlLeft", 17, 0)?;
    for _ in 0..6 {
        key_event(page, "rawKeyDown", "-", "Minus", 189, 2)?;
        key_event(page, "keyUp", "-", "Minus", 189, 2)?;
        thread::sleep(Duration::from_millis(120));
    }
    key_event(page, "keyUp", "Control", "ControlLeft", 17, 0)
}

#[derive(Default)]
struct Handles {
    n: usize,
    size: usize,
    rot: usize,
}

fn field(value: &Value, name: &str) -> usize {
    value[name].as_u64().unwrap_or(0) as usize
}

fn read_handles(page: &mut Page) -> io::Result<Handles> {
    let value = page.evaluate(
        "(()=>{const box=document.querySelector('.moveable-control-box');const shown=[...(box?.querySelectorAll('.moveable-control.moveable-direction')??[])].filter(c=>getComputedStyle(c).display!=='none'&&c.getBoundingClientRect().width>0);const rot=[...(box?.querySelectorAll('.moveable-rotation')??[])].filter(c=>getComputedStyle(c).display!=='none'&&c.getBoundingClientRect().height>0);return {n:shown.length,size:shown.length?Math.round(shown[0].getBoundingClientRect().width):0,rot:rot.length}})()",
    )?;
    Ok(Handles {
        n: field(&value, "n"),
        size: field(&value, "size"),
        rot: field(&value, "rot"),
    })
}

fn pick(page: &mut Page, id: &str) -> io::Result<()> {
    let expression = format!(
        "(()=>{{document.querySelector(`.ed-layer[data-id=\"{id}\"]`)?.dispatchEvent(new MouseEvent('click',{{bubbles:true}}));return true}})()",
        id = id
    );
    page.evaluate(&expression)?;
    thread::sleep(Duration::from_millis(300));
    Ok(())
}

fn screen(page: &mut Page, id: &str) -> io::Result<usize> {
    let expression = format!(
        "(()=>{{const r=document.querySelector('.ed-stage-scale [data-el-id=\"{id}\"]').getBoundingClientRect();return Math.round(Math.min(r.width,r.height))}})()",
        id = id
    );
    Ok(page.evaluate(&expression)?.as_u64().unwrap_or(0) as usize)
}

fn drag_big(page: &mut Page) -> io::Result<()> {
    let at = point(
        page,
        "(()=>{const r=document.querySelector('.ed-stage-scale [data-el-id=\"big\"]').getBoundingClientRect();return {x:r.x+r.width/2,y:r.y+r.height/2}})()",
    )?;
    mouse_event(page, "mouseMoved", at.0, at.1, 0)?;
    mouse_event(page, "mousePressed", at.0, at.1, 1)?;
    for step in 1..=16 {
        mouse_event(
            page,
            "mouseMoved",
            at.0 + (step * 5) as f64,
            at.1 + (step * 2) as f64,
            1,
        )?;
    }
    mouse_event(page, "mouseReleased", at.0 + 80.0, at.1 + 32.0, 0)?;
    thread::sleep(Duration::from_millis(500));
    Ok(())
}

fn drain_errors(page: &mut Page) -> Vec<String> {
    page.take_events()
        .into_iter()
        .filter(|event| event["method"] == "Runtime.exceptionThrown")
        .map(|event| event["params"]["exceptionDetails"].to_string())
        .collect()
}

fn check(results: &mut Vec<(bool, String)>, condition: bool, message: String) {
    println!("  {}    {}", if condition { "ok" } else { "FAIL" }, message);
    results.push((condition, message));
}

fn run_scenarios(page: &mut Page) -> io::Result<Vec<(bool, String)>> {
    let mut results = Vec::new();

    let stage = point(
        page,
        "(()=>{const r=document.querySelector('.ed-stage-scale').getBoundingClientRect();return {x:r.x,y:r.y}})()",
    )?;
    click_point(page, (stage.0 + 5.0, stage.1 + 5.0))?;
    zoom_out(page)?;

    pick(page, "big")?;
    let h = read_handles(page)?;
    check(
        &mut results,
        h.n == 8 && h.size == 8 && h.rot == 1,
        format!(
            "a large selection gets all eight 8px handles and the rotation stem ({} × {}px)",
            h.n, h.size
        ),
    );

    drag_big(page)?;
    let h = read_handles(page)?;
    check(
        &mut results,
        h.n == 8 && h.rot == 1,
        format!(
            "after a mouse drag the selection keeps all eight handles and the stem ({}, stem {})",
            h.n, h.rot
        ),
    );

    pick(page, "small")?;
    let sw = screen(page, "small")?;
    let h = read_handles(page)?;
    let small_expected = if sw < 64 { 4 } else { 8 };
    check(
        &mut results,
        h.n == small_expected,
        format!(
            "a {sw}px-on-screen selection gets {} ({})",
            if sw < 64 {
                "its four corners"
            } else {
                "all eight"
            },
            h.n
        ),
    );

    pick(page, "tiny")?;
    let tw = screen(page, "tiny")?;
    let h = read_handles(page)?;
    let tiny_ok = if tw < 24 {
        h.n == 0 && h.rot == 0
    } else {
        h.n <= 4
    };
    check(
        &mut results,
        tiny_ok,
        format!(
            "a {tw}px-on-screen selection is not buried under handles ({} handles, stem {})",
            h.n, h.rot
        ),
    );
    check(
        &mut results,
        h.size == 0 || h.size == 8,
        format!("handles stay 8px on screen ({})", h.size),
    );

    pick(page, "line")?;
    let h = read_handles(page)?;
    check(
        &mut results,
        h.n == 4 && h.rot == 1,
        format!(
            "a wide, short selection (a line of text) keeps its four corners and the stem ({}, stem {})",
            h.n, h.rot
        ),
    );

    let errors = drain_errors(page);
    check(
        &mut results,
        errors.is_empty(),
        if errors.is_empty() {
            "no page errors".into()
        } else {
            format!("no page errors: {}", errors.join(" | "))
        },
    );
    Ok(results)
}

pub fn handles(command: &str) -> bool {
    command == "test-slides-handles-browser"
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
                "command":"test-slides-handles-browser",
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
            "{failed} slides handles browser checks failed"
        )));
    }
    println!("slides inspector: selection handles stay 8px and never bury small elements");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_handles_pins_the_complete_original() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(handles("test-slides-handles-browser"));
        assert!(!handles("test-slides-segmented-browser"));
        assert_eq!(normalized_hash(&root.join(SOURCE)).unwrap(), PIN);
        assert!(!LOAD.contains("bento-slideshow-started"));
        assert!(LOAD.contains("ellipse"));
    }
}
