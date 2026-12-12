// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides fill/stroke stacks browser rig.
//! The original wrapper is pinned; every assertion is driven through the real
//! editor with trusted Chrome/CDP mouse and key events, without Playwright or
//! a JavaScript host process.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::Path,
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const SOURCE: &str = "scripts/test-slides-stacks-browser.mjs";
const PIN: &str = "de203c26060fe82d699367b1264dafca966253172c9c1986b9f56706b5555b68";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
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
            "slides stacks original source changed; review its complete body before updating the pin",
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
        json!({"width":1600,"height":1000,"deviceScaleFactor":1,"mobile":false}),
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
    page.wait("!!window.bento?.doc && !!document.querySelector('.ed-stage-scale [data-el-id]')")?;
    if page.evaluate("(()=>{window.__bentoPageErrors=[];window.addEventListener('error',e=>window.__bentoPageErrors.push(String(e.message)));return true})()")? != true {
        return Err(invalid("stacks rig could not install its page-error audit"));
    }
    Ok(page)
}

fn load(page: &mut Page) -> io::Result<()> {
    let expression = "(()=>{const d=JSON.parse(JSON.stringify(window.bento.doc));const shape=(id,x,y,w,h,extra={})=>({id,type:'shape',shape:'rect',x,y,w,h,rotation:0,opacity:1,fill:'#5E7699',stroke:'transparent',strokeWidth:0,radius:0,...extra});d.slides=[{id:'s1',background:'#ffffff',notes:'',transition:'none',elements:[shape('one',100,100,300,200),shape('stk',500,100,300,200,{fills:[{color:'#ff0000'},{color:'#00ff00',hidden:true},{color:'#0000ff'}],strokes:[{color:'#111111',width:10},{color:'#222222',width:4,align:'outside'}]})]}];window.bento.loadDoc(JSON.stringify(d));return true})()";
    if page.evaluate(expression)? != true {
        return Err(invalid("slides stacks rig could not load its document"));
    }
    thread::sleep(Duration::from_millis(500));
    Ok(())
}

fn expression(selector: &str) -> String {
    serde_json::to_string(selector).unwrap_or_default()
}

fn center(page: &mut Page, selector: &str) -> io::Result<(f64, f64)> {
    let selector = expression(selector);
    let value = page.evaluate(&format!(
        "((s)=>{{const e=document.querySelector(s);if(!e)return null;const r=e.getBoundingClientRect();return {{x:r.x+r.width/2,y:r.y+r.height/2}}}})({selector})"
    ))?;
    let (Some(x), Some(y)) = (value["x"].as_f64(), value["y"].as_f64()) else {
        return Err(invalid(format!("{selector} has no visible box")));
    };
    Ok((x, y))
}

fn nth_center(
    page: &mut Page,
    base: &str,
    n: usize,
    child: Option<&str>,
) -> io::Result<(f64, f64)> {
    let base = expression(base);
    let child = expression(child.unwrap_or(""));
    let value = page.evaluate(&format!(
        "(([s,n,c])=>{{const row=document.querySelectorAll(s)[n];const e=c?row?.querySelector(c):row;if(!e)return null;const r=e.getBoundingClientRect();return {{x:r.x+r.width/2,y:r.y+r.height/2}}}})([{base},{n},{child}])"
    ))?;
    let (Some(x), Some(y)) = (value["x"].as_f64(), value["y"].as_f64()) else {
        return Err(invalid(format!("{base}[{n}] {child} has no visible box")));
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
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(invalid)?
        .as_secs_f64();
    page.command(
        "Input.dispatchMouseEvent",
        json!({"type":kind,"x":x,"y":y,
               "button":if kind == "mouseMoved" { "none" } else { "left" },
               "buttons":buttons,"modifiers":modifiers,"clickCount":1,
               "pointerType":"mouse","timestamp":timestamp}),
    )?;
    Ok(())
}

fn mouse_click(page: &mut Page, x: f64, y: f64, modifiers: u32) -> io::Result<()> {
    mouse_event(page, "mouseMoved", x, y, 0, modifiers)?;
    mouse_event(page, "mousePressed", x, y, 1, modifiers)?;
    mouse_event(page, "mouseReleased", x, y, 0, modifiers)?;
    Ok(())
}

fn click_selector(page: &mut Page, selector: &str) -> io::Result<()> {
    let (x, y) = center(page, selector)?;
    mouse_click(page, x, y, 0)
}

fn click_nth(page: &mut Page, base: &str, n: usize, child: &str) -> io::Result<()> {
    let (x, y) = nth_center(page, base, n, Some(child))?;
    mouse_click(page, x, y, 0)
}

fn focus_nth(page: &mut Page, base: &str, n: usize, child: &str) -> io::Result<()> {
    let base = expression(base);
    let child = expression(child);
    page.evaluate(&format!(
        "(([s,n,c])=>{{const row=document.querySelectorAll(s)[n];const e=row?.querySelector(c);if(!e)return false;e.focus();return true}})([{base},{n},{child}])"
    ))?;
    Ok(())
}

fn press(page: &mut Page, key: &str, code: &str, number: u32, modifiers: u32) -> io::Result<()> {
    for kind in ["rawKeyDown", "keyUp"] {
        page.command(
            "Input.dispatchKeyEvent",
            json!({"type":kind,"key":key,"code":code,
                   "windowsVirtualKeyCode":number,"nativeVirtualKeyCode":number,
                   "modifiers":if kind == "rawKeyDown" { modifiers } else { 0 }}),
        )?;
    }
    Ok(())
}

fn platform_modifier(page: &mut Page) -> io::Result<u32> {
    if page.evaluate("/Mac|iPhone|iPad/.test(navigator.platform)")? == true {
        Ok(4)
    } else {
        Ok(2)
    }
}

fn fill_input(page: &mut Page, selector: &str, text: &str) -> io::Result<()> {
    let (x, y) = center(page, selector)?;
    mouse_click(page, x, y, 0)?;
    let modifier = platform_modifier(page)?;
    press(page, "a", "KeyA", 65, modifier)?;
    page.command("Input.insertText", json!({"text":text}))?;
    Ok(())
}

fn drag(page: &mut Page, from: (f64, f64), to: (f64, f64), payload: &str) -> io::Result<()> {
    // Chromium does not start a native HTML5 drag from CDP mouse events in
    // this headless build. Playwright handles the same case by intercepting
    // drags and replaying DragData; here the payload is taken from the row's
    // own `data-layer` (the value its dragstart handler would have written),
    // so the editor's drop handler sees the same application/x-bento-layer
    // token it sees under Playwright.
    let data = json!({
        "items":[{"mimeType":"application/x-bento-layer","data":payload}],
        "files":[],
        "dragOperationsMask":7
    });
    page.command("Input.setInterceptDrags", json!({"enabled":true}))?;
    mouse_event(page, "mouseMoved", from.0, from.1, 0, 0)?;
    mouse_event(page, "mousePressed", from.0, from.1, 1, 0)?;
    for kind in ["dragEnter", "dragOver"] {
        page.command(
            "Input.dispatchDragEvent",
            json!({"type":kind,"x":to.0,"y":to.1,"data":data,"modifiers":0}),
        )?;
    }
    thread::sleep(Duration::from_millis(50));
    page.command(
        "Input.dispatchDragEvent",
        json!({"type":"drop","x":to.0,"y":to.1,"data":data,"modifiers":0}),
    )?;
    mouse_event(page, "mouseReleased", to.0, to.1, 0, 0)?;
    page.command("Input.setInterceptDrags", json!({"enabled":false}))?;
    Ok(())
}

fn element(page: &mut Page, id: &str) -> io::Result<Value> {
    page.evaluate(&format!(
        "window.bento.doc.slides[0].elements.find(e=>e.id==='{id}')"
    ))
}

fn select(page: &mut Page, id: &str) -> io::Result<()> {
    press(page, "Escape", "Escape", 27, 0)?;
    thread::sleep(Duration::from_millis(80));
    let selector = format!(".ed-stage-scale [data-el-id=\"{id}\"]");
    let (x, y) = center(page, &selector)?;
    mouse_click(page, x, y, 0)?;
    thread::sleep(Duration::from_millis(250));
    Ok(())
}

fn undo(page: &mut Page, modifier: u32) -> io::Result<()> {
    press(page, "z", "KeyZ", 90, modifier)?;
    thread::sleep(Duration::from_millis(250));
    Ok(())
}

fn text_of(page: &mut Page, expression: &str) -> io::Result<String> {
    let value = page.evaluate(expression)?;
    Ok(value.as_str().unwrap_or_default().to_string())
}

fn count(page: &mut Page, selector: &str) -> io::Result<usize> {
    let selector = expression(selector);
    let value = page.evaluate(&format!("document.querySelectorAll({selector}).length"))?;
    Ok(value.as_u64().unwrap_or_default() as usize)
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

    let value = page.evaluate(
        r#"[...document.querySelectorAll('.ed-stage-scale [data-el-id="stk"] [data-layer]')].map(n=>`${n.getAttribute('data-layer')}:${n.getAttribute('fill')}:${n.getAttribute('stroke')??''}`)"#,
    )?;
    let drawn: Vec<String> = value
        .as_array()
        .map(|rows| {
            rows.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    let mut tags = Vec::new();
    for row in &drawn {
        let tag = row.split(':').next().unwrap_or_default().to_string();
        if !tags.contains(&tag) {
            tags.push(tag);
        }
    }
    check(
        &mut results,
        tags == ["fill0", "fill2", "stroke0", "stroke1"],
        format!(
            "visible layers drawn bottom first, fills under strokes, the hidden one not at all ({})",
            tags.join(" ")
        ),
    );
    check(
        &mut results,
        drawn.iter().any(|row| row.starts_with("fill2:#0000ff"))
            && drawn.iter().any(|row| row.starts_with("fill0:#ff0000")),
        "each fill layer paints its own colour".into(),
    );
    let mirrored = element(page, "stk")?;
    check(
        &mut results,
        mirrored["fill"] == json!("#0000ff")
            && mirrored["stroke"] == json!("#222222")
            && mirrored["strokeWidth"] == json!(4)
            && mirrored["strokeAlign"] == json!("outside"),
        "boot mirrors the top layers into the plain keys".into(),
    );

    select(page, "one")?;
    click_selector(
        page,
        ".ed-props .ed-section[data-key=\"Fill\"] .ed-sec-act:not(.ed-sec-cat)",
    )?;
    let mut one = element(page, "one")?;
    check(
        &mut results,
        one["fills"][0]["color"] == json!("#5E7699") && one["fill"] == one["fills"][1]["color"],
        "one fill became a stack of two, the new one on top and mirrored".into(),
    );
    check(
        &mut results,
        count(page, ".ed-props .ed-paintlayer")? == 2,
        "the Fill section lists two layer rows".into(),
    );
    undo(page, modifier)?;
    one = element(page, "one")?;
    check(
        &mut results,
        one["fills"].is_null() && one["fill"] == json!("#5E7699"),
        "one undo puts the single fill back".into(),
    );

    select(page, "stk")?;
    let rows = ".ed-props .ed-paintlayer";
    click_nth(page, rows, 0, ".ed-paint-eye")?;
    let mut stk = element(page, "stk")?;
    check(
        &mut results,
        stk["fills"][2]["hidden"] == json!(true) && stk["fill"] == json!("#ff0000"),
        "the eye hides the top layer; the fallback falls to the next visible one".into(),
    );
    undo(page, modifier)?;
    stk = element(page, "stk")?;
    check(
        &mut results,
        stk["fills"][2]["hidden"].is_null() && stk["fill"] == json!("#0000ff"),
        "one undo shows it again".into(),
    );

    focus_nth(page, rows, 0, ".ed-paint-eye")?;
    press(page, "ArrowDown", "ArrowDown", 40, ALT)?;
    stk = element(page, "stk")?;
    let colors: Vec<String> = stk["fills"]
        .as_array()
        .map(|fills| {
            fills
                .iter()
                .filter_map(|f| f["color"].as_str())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    check(
        &mut results,
        colors == ["#ff0000", "#0000ff", "#00ff00"],
        "move down swaps the layer with the one beneath".into(),
    );
    undo(page, modifier)?;

    click_nth(page, rows, 0, ".ed-paint-remove")?;
    thread::sleep(Duration::from_millis(100));
    click_nth(page, rows, 0, ".ed-paint-remove")?;
    stk = element(page, "stk")?;
    check(
        &mut results,
        stk["fills"].is_null() && stk["fill"] == json!("#ff0000"),
        "removing down to one layer folds the stack back into `fill`".into(),
    );
    undo(page, modifier)?;
    stk = element(page, "stk")?;
    check(
        &mut results,
        stk["fills"]
            .as_array()
            .is_some_and(|fills| fills.len() == 2),
        "one undo per removal".into(),
    );
    undo(page, modifier)?;

    select(page, "one")?;
    click_selector(
        page,
        ".ed-props .ed-section[data-key=\"Fill\"] .ed-sec-act:not(.ed-sec-cat)",
    )?;
    let hex_selector = ".ed-props .ed-paintlayer .ed-color-hex";
    fill_input(page, hex_selector, "654321")?;
    press(page, "Enter", "Enter", 13, 0)?;
    thread::sleep(Duration::from_millis(150));
    let kept =
        page.evaluate("!!document.activeElement?.classList.contains('ed-color-hex')")? == true;
    fill_input(page, hex_selector, "123456")?;
    thread::sleep(Duration::from_millis(100));
    let grip = nth_center(page, rows, 0, Some(".ed-paintlayer-grip"))?;
    let below = nth_center(page, rows, 1, None)?;
    let layer = text_of(
        page,
        &format!(
            "document.querySelectorAll({})[0]?.dataset.layer ?? ''",
            expression(rows)
        ),
    )?;
    let split = layer
        .find(|c: char| c.is_ascii_digit())
        .unwrap_or(layer.len());
    let payload = format!("{}:{}", &layer[..split], &layer[split..]);
    drag(page, grip, below, &payload)?;
    thread::sleep(Duration::from_millis(250));
    one = element(page, "one")?;
    let order: String = one["fills"]
        .as_array()
        .map(|fills| {
            fills
                .iter()
                .filter_map(|f| f["color"].as_str())
                .collect::<Vec<_>>()
                .join(" | ")
        })
        .unwrap_or_default();
    check(
        &mut results,
        (order.starts_with("rgba(18, 52, 86") || order.starts_with("#123456"))
            && order.ends_with("#5E7699"),
        format!("the ⠿ drag reorders right after a hex was typed ({order})"),
    );
    check(
        &mut results,
        !kept,
        "Enter in a hex hands the keyboard back, as a number field does".into(),
    );

    select(page, "one")?;
    let stroke_add = ".ed-props .ed-section[data-key=\"Stroke\"] .ed-sec-act:not(.ed-sec-cat)";
    click_selector(page, stroke_add)?;
    click_selector(page, stroke_add)?;
    one = element(page, "one")?;
    check(
        &mut results,
        one["strokes"].as_array().is_some_and(|s| s.len() == 2)
            && one["strokeWidth"] == one["strokes"][1]["width"],
        "\"Add stroke layer\" stacks a second stroke, mirrored".into(),
    );
    let stroke_remove =
        ".ed-props .ed-section[data-key=\"Stroke\"] + .ed-section-body .ed-paint-remove";
    check(
        &mut results,
        count(
            page,
            ".ed-stage-scale [data-el-id=\"one\"] [data-layer^=\"stroke\"]",
        )? >= 2,
        "both stroke layers are drawn".into(),
    );
    click_selector(page, stroke_remove)?;
    click_selector(page, stroke_remove)?;
    one = element(page, "one")?;
    check(
        &mut results,
        one["strokes"].is_null() && one["strokeWidth"] == json!(0),
        "each stroke row's − removes it, down to no stroke".into(),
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
    command == "test-slides-stacks-browser"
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
                "command":"test-slides-stacks-browser",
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
            "{failed} slides stacks browser checks failed"
        )));
    }
    println!("slides stacks: fill and stroke layers render, edit and undo as one history");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_stacks_pins_the_complete_original() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(handles("test-slides-stacks-browser"));
        assert!(!handles("test-slides-hints-browser"));
        assert_eq!(normalized_hash(&root.join(SOURCE)).unwrap(), PIN);
    }
}
