// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native counterpart of bento/draw's quick headless load browser rig.
//! The original wrapper is pinned; the packaged shell is driven over CDP and
//! its saved file is checked by the native splice-contract gate, without Node,
//! Playwright or a JavaScript host process.
use crate::browser::{Browser, Page};
use regex::Regex;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

const SOURCE: &str = "scripts/test-draw-boot-browser.mjs";
const PIN: &str = "49bf552da3250a4815715a8cfb7bb90e22d4e607a3f4f90d71008dc575779e76";
const SHELL: &str = "draw/dist-single/Bento_Draw.bento.html";
const STARTER: [&str; 21] = [
    "frame", "start", "check", "stock", "pay", "receipt", "orders", "sorry", "done", "e1", "e2",
    "e3", "e4", "e5", "e6", "e7", "n1", "n2", "n3", "n4", "title",
];
const VIEWPORT: (u32, u32) = (1440, 900);
const CONSOLE_WRAP: &str = "window.__consoleErrors=[];(()=>{const ce=console.error.bind(console);console.error=function(...a){try{window.__consoleErrors.push(a.map(String).join(' '))}catch(e){}return ce(...a)}})()";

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

fn approve(root: &Path) -> io::Result<PathBuf> {
    if normalized_hash(&root.join(SOURCE))? != PIN {
        return Err(invalid(
            "draw boot original source changed; review its complete body before updating the pin",
        ));
    }
    root.join(SHELL).canonicalize().map_err(|_| {
        invalid("draw packaged shell is missing; build it with bentoo build --app draw")
    })
}

fn check(results: &mut Vec<(bool, String)>, condition: bool, message: impl Into<String>) {
    let message = message.into();
    println!("  {}    {}", if condition { "ok" } else { "FAIL" }, message);
    results.push((condition, message));
}

#[derive(Default)]
struct Telemetry {
    requests: Vec<String>,
    errors: Vec<String>,
    console: Vec<String>,
}

fn value_text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => "undefined".to_string(),
        other => other.to_string(),
    }
}

fn number_text(value: &Value) -> String {
    match value.as_f64() {
        Some(number) if number.fract() == 0.0 && number.abs() < 1e15 => {
            format!("{}", number as i64)
        }
        Some(number) => format!("{number}"),
        None => value_text(value),
    }
}

fn collect(page: &mut Page, telemetry: &mut Telemetry) -> io::Result<()> {
    let fulfilled = page.take_mock_log();
    for event in page.take_events() {
        match event["method"].as_str() {
            Some("Runtime.exceptionThrown") => {
                let details = &event["params"]["exceptionDetails"];
                let message = details["exception"]["description"]
                    .as_str()
                    .or_else(|| details["text"].as_str())
                    .unwrap_or("page error")
                    .split('\n')
                    .next()
                    .unwrap_or("page error")
                    .to_string();
                telemetry.errors.push(message);
            }
            Some("Fetch.requestPaused") => {
                if let Some(url) = event["params"]["request"]["url"].as_str() {
                    if (url.starts_with("http://") || url.starts_with("https://"))
                        && !fulfilled.contains(&url.to_string())
                    {
                        telemetry.requests.push(url.to_string());
                    }
                }
            }
            _ => {}
        }
    }
    if let Some(array) = page
        .evaluate("window.__consoleErrors ? window.__consoleErrors.splice(0) : []")?
        .as_array()
        .cloned()
    {
        for item in array {
            telemetry
                .console
                .push(item.as_str().unwrap_or("").to_string());
        }
    }
    if let Some(array) = page
        .evaluate(
            "window.__nativeBlockedWebSockets ? window.__nativeBlockedWebSockets.splice(0) : []",
        )?
        .as_array()
        .cloned()
    {
        for item in array {
            telemetry
                .requests
                .push(format!("socket {}", item.as_str().unwrap_or("")));
        }
    }
    Ok(())
}

fn open_page(browser: &Browser, url: &str) -> io::Result<Page> {
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":VIEWPORT.0,"height":VIEWPORT.1,"deviceScaleFactor":1,"mobile":false}),
    )?;
    page.command(
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source":CONSOLE_WRAP}),
    )?;
    page.set_mock_routes(vec![])?;
    let nav = page.command("Page.navigate", json!({"url": url}))?;
    if !nav["errorText"].is_null() {
        return Err(invalid(format!("navigation failed: {}", nav["errorText"])));
    }
    Ok(page)
}

fn wait_until(page: &mut Page, expression: &str, millis: u64) -> io::Result<bool> {
    let until = Instant::now() + Duration::from_millis(millis);
    loop {
        if page.evaluate(expression)? == true {
            return Ok(true);
        }
        if Instant::now() >= until {
            return Ok(false);
        }
        thread::sleep(Duration::from_millis(50));
    }
}

fn frames(page: &mut Page) -> io::Result<()> {
    page.evaluate("new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(() => r())))")?;
    Ok(())
}

fn content(page: &mut Page) -> io::Result<Value> {
    page.evaluate("(()=>{const d=JSON.parse(window.bento.serialize());delete d.modified;return d})()")
}

fn rect_of(page: &mut Page, id: &str) -> io::Result<Option<Value>> {
    let value = page.evaluate(&format!(
        "(()=>{{const n=[...document.querySelectorAll('.d-world .d-item')].find((x)=>x.dataset.id==={});if(!n)return null;const r=n.getBoundingClientRect();return {{x:r.x,y:r.y,w:r.width,h:r.height}}}})()",
        json!(id)
    ))?;
    Ok(if value.is_null() { None } else { Some(value) })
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

fn click_xy(page: &mut Page, x: f64, y: f64) -> io::Result<()> {
    mouse(page, "mouseMoved", x, y, "none", 0)?;
    mouse(page, "mousePressed", x, y, "left", 1)?;
    mouse(page, "mouseReleased", x, y, "left", 0)?;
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

fn click_expression(page: &mut Page, expression: &str, millis: u64) -> io::Result<()> {
    let until = Instant::now() + Duration::from_millis(millis);
    loop {
        if let Some((x, y)) = center(page, expression)? {
            return click_xy(page, x, y);
        }
        if Instant::now() >= until {
            return Err(invalid(format!("missing element {expression}")));
        }
        thread::sleep(Duration::from_millis(50));
    }
}

fn click_selector(page: &mut Page, selector: &str) -> io::Result<()> {
    click_expression(
        page,
        &format!("document.querySelector({})", json!(selector)),
        2000,
    )
}

fn fill_label(page: &mut Page, label: &str, value: &str) -> io::Result<()> {
    let expression = format!(
        "document.querySelector({})",
        json!(format!("input[aria-label=\"{label}\"]"))
    );
    let until = Instant::now() + Duration::from_secs(3);
    loop {
        let found = page.evaluate(&format!(
            "(()=>{{const e={expression};if(!e)return false;e.focus();return true}})()"
        ))? == true;
        if found {
            break;
        }
        if Instant::now() >= until {
            return Err(invalid(format!("missing input {label}")));
        }
        thread::sleep(Duration::from_millis(50));
    }
    page.command("Input.insertText", json!({"text": value}))?;
    Ok(())
}

fn press_key(
    page: &mut Page,
    key: &str,
    code: &str,
    number: u32,
    modifiers: u32,
) -> io::Result<()> {
    for kind in ["rawKeyDown", "keyUp"] {
        page.command(
            "Input.dispatchKeyEvent",
            json!({
                "type":kind,"key":key,"code":code,
                "windowsVirtualKeyCode":number,"nativeVirtualKeyCode":number,
                "modifiers":if kind == "keyUp" { 0 } else { modifiers }
            }),
        )?;
    }
    Ok(())
}

fn utf16_len(text: &str) -> usize {
    text.encode_utf16().count()
}

struct Scratch {
    path: PathBuf,
}

impl Scratch {
    fn new() -> io::Result<Self> {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(invalid)?
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "bento-draw-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&path)?;
        Ok(Self { path })
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn count_previews(html: &str) -> usize {
    Regex::new(r"<div data-bento-preview")
        .map(|re| re.find_iter(html).count())
        .unwrap_or(0)
}

pub fn handles(command: &str) -> bool {
    command == "test-draw-boot-browser"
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
    let scratch = Scratch::new()?;
    let browser = Browser::launch()?;
    let mut results: Vec<(bool, String)> = Vec::new();
    let mut telemetry = Telemetry::default();

    let shell_url = reqwest::Url::from_file_path(&shell)
        .map_err(|_| invalid("cannot form local shell URL"))?
        .to_string();
    let mut page = open_page(&browser, &shell_url)?;

    // 1. boot
    page.wait("!!window.bento?.doc")?;
    frames(&mut page)?;
    collect(&mut page, &mut telemetry)?;
    let loader = page.evaluate("window.bento.loader ?? null")?;
    let path = loader.get("path").and_then(Value::as_str).unwrap_or("");
    let tried = serde_json::to_string(&loader.get("tried").cloned().unwrap_or(Value::Null))
        .map_err(invalid)?;
    check(
        &mut results,
        path == "inline" && telemetry.errors.is_empty() && telemetry.console.is_empty(),
        format!(
            "the boot takes the loader's inline path with no page error and no console error (path {path}; tried {tried}; errors {}; console {})",
            json!(telemetry.errors),
            json!(telemetry.console)
        ),
    );

    // 3. the starter drawing is on screen
    let mounted: Vec<String> = page
        .evaluate("[...document.querySelectorAll('.d-world .d-item[data-id]')].map((n) => n.dataset.id)")?
        .as_array()
        .map(|array| {
            array
                .iter()
                .filter_map(|item| item.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default();
    let missing: Vec<&str> = STARTER
        .iter()
        .filter(|id| !mounted.iter().any(|mounted_id| mounted_id == **id))
        .copied()
        .collect();
    check(
        &mut results,
        missing.is_empty() && mounted.len() == STARTER.len(),
        format!(
            "every starter item has a mounted node ({} of {}; missing {})",
            mounted.len(),
            STARTER.len(),
            json!(missing)
        ),
    );
    let check_text: String = page
        .evaluate("[...document.querySelectorAll('.d-item')].find((n) => n.dataset.id === 'check')?.textContent ?? ''")?
        .as_str()
        .unwrap_or("")
        .to_string();
    let check_rect = rect_of(&mut page, "check")?;
    let check_valid = Regex::new(r"Validate\s*cart")
        .map(|re| re.is_match(&check_text))
        .unwrap_or(false)
        && check_rect
            .as_ref()
            .is_some_and(|r| r["w"].as_f64().unwrap_or(0.0) > 20.0 && r["h"].as_f64().unwrap_or(0.0) > 10.0);
    check(
        &mut results,
        check_valid,
        format!(
            "the node for 'check' holds \"Validate cart\" and has a size ({}; {})",
            json!(check_text),
            json!(check_rect)
        ),
    );

    // 4. the scripting surface
    let surface = page.evaluate(
        "(()=>({format:window.bento.format,docId:window.bento.doc.docId,doc:JSON.parse(JSON.stringify(window.bento.doc)),back:JSON.parse(window.bento.serialize()),text:window.bento.describe()}))()",
    )?;
    let format = surface["format"].as_str().unwrap_or("");
    let doc_id_valid = surface["docId"]
        .as_str()
        .is_some_and(|id| !id.is_empty());
    check(
        &mut results,
        format == "bento/draw" && doc_id_valid,
        format!(
            "window.bento names its format and a docId ({}; {})",
            value_text(&surface["format"]),
            json!(surface["docId"])
        ),
    );
    let shape_count = surface["doc"]["pages"][0]["shapes"]
        .as_array()
        .map(|array| array.len())
        .unwrap_or(0);
    check(
        &mut results,
        surface["doc"] == surface["back"] && shape_count == STARTER.len(),
        format!(
            "serialize() parses back to the open drawing ({shape_count} items)"
        ),
    );
    let text = surface["text"].as_str().unwrap_or("");
    let text_head: String = {
        let utf16: Vec<u16> = text.encode_utf16().take(90).collect();
        String::from_utf16_lossy(&utf16)
    };
    check(
        &mut results,
        text.contains("Validate cart") && text.contains("connects to"),
        format!(
            "describe() tells the drawing as text ({}…)",
            json!(text_head)
        ),
    );

    // 5. the round trip that makes it a Bento file
    let html1 = page.evaluate("window.bento.file()")?;
    let html1 = html1.as_str().unwrap_or("").to_string();
    let saved = content(&mut page)?;
    let file1 = scratch.path.join("saved.bento.html");
    fs::write(&file1, &html1)?;
    let gate = crate::shell_gate::gate_file(root, &file1);
    let (gate_ok, gate_code, gate_out) = match gate {
        Ok(_) => (true, 0, String::new()),
        Err(error) => {
            let mut out = error.message.trim().to_string();
            if utf16_len(&out) > 300 {
                let mut cut = String::new();
                for ch in out.chars() {
                    if utf16_len(&cut) + ch.len_utf16() > 300 {
                        break;
                    }
                    cut.push(ch);
                }
                out = cut;
            }
            (false, error.exit_code, out)
        }
    };
    check(
        &mut results,
        gate_ok,
        format!("the splice-contract gate passes on the SAVED file (exit {gate_code} {gate_out})"),
    );
    let before = telemetry.errors.len();
    let file_url = reqwest::Url::from_file_path(&file1)
        .map_err(|_| invalid("cannot form saved deck URL"))?
        .to_string();
    let mut reopened_page = open_page(&browser, &file_url)?;
    if !wait_until(
        &mut reopened_page,
        "!!(window.bento?.doc || window.bento?.refused || window.bento?.locked)",
        15_000,
    )? {
        return Err(invalid(
            "saved drawing did not expose doc, refused or locked",
        ));
    }
    let reopened = reopened_page.evaluate(
        "window.bento.doc ? (()=>{const d=JSON.parse(window.bento.serialize());delete d.modified;return d})() : null",
    )?;
    collect(&mut reopened_page, &mut telemetry)?;
    let reopened_ok = !reopened.is_null()
        && reopened["docId"] == surface["docId"]
        && reopened == saved;
    let reopened_count = reopened["pages"][0]["shapes"]
        .as_array()
        .map(|array| array.len())
        .unwrap_or(0);
    check(
        &mut results,
        reopened_ok,
        format!(
            "the saved file opens as the same drawing, same docId ({}; {reopened_count} items)",
            value_text(&reopened["docId"])
        ),
    );
    let new_errors = telemetry
        .errors
        .get(before..)
        .map(|slice| slice.to_vec())
        .unwrap_or_default();
    check(
        &mut results,
        telemetry.errors.len() == before,
        format!("no page error on reopen ({})", json!(new_errors)),
    );
    let html2 = if reopened.is_null() {
        String::new()
    } else {
        reopened_page
            .evaluate("window.bento.file()")?
            .as_str()
            .unwrap_or("")
            .to_string()
    };
    collect(&mut reopened_page, &mut telemetry)?;
    let len1 = utf16_len(&html1);
    let len2 = utf16_len(&html2);
    let grown = len2 as i64 - len1 as i64;
    check(
        &mut results,
        len2 > 0 && grown <= 200,
        format!(
            "a second save has not grown: {len1} then {len2} bytes ({} {grown})",
            if grown >= 0 { "+" } else { "" }
        ),
    );
    reopened_page.command("Page.close", json!({}))?;

    // 6. a drag is real
    page.command("Page.bringToFront", json!({}))?;
    let z = page
        .evaluate("window.bento.canvas.cam.z")?
        .as_f64()
        .unwrap_or(1.0);
    let pay0 = rect_of(&mut page, "pay")?
        .ok_or_else(|| invalid("the 'pay' shape has no node to drag"))?;
    let e50 = rect_of(&mut page, "e5")?.unwrap_or(Value::Null);
    let model0 = content(&mut page)?;
    let at_x = pay0["x"].as_f64().unwrap_or(0.0) + pay0["w"].as_f64().unwrap_or(0.0) / 2.0;
    let at_y = pay0["y"].as_f64().unwrap_or(0.0) + pay0["h"].as_f64().unwrap_or(0.0) / 2.0;
    mouse(&mut page, "mouseMoved", at_x, at_y, "none", 0)?;
    mouse(&mut page, "mousePressed", at_x, at_y, "left", 1)?;
    for i in 1..=5 {
        let step = f64::from(i);
        mouse(
            &mut page,
            "mouseMoved",
            at_x + 16.0 * step,
            at_y + 8.0 * step,
            "none",
            1,
        )?;
    }
    mouse(
        &mut page,
        "mouseReleased",
        at_x + 80.0,
        at_y + 40.0,
        "left",
        0,
    )?;
    frames(&mut page)?;
    let pay1 = rect_of(&mut page, "pay")?
        .ok_or_else(|| invalid("the 'pay' shape lost its node after the drag"))?;
    let e51 = rect_of(&mut page, "e5")?.unwrap_or(Value::Null);
    let moved = page.evaluate(
        "(()=>{const it=window.bento.doc.pages[0].shapes.find((x)=>x.id==='pay');return {x:it.x,y:it.y,depth:window.bento.store.undoDepth}})()",
    )?;
    let dx = pay1["x"].as_f64().unwrap_or(0.0) - pay0["x"].as_f64().unwrap_or(0.0);
    let dy = pay1["y"].as_f64().unwrap_or(0.0) - pay0["y"].as_f64().unwrap_or(0.0);
    let slack = 8.0 * z + 1.0;
    check(
        &mut results,
        (dx - 80.0).abs() <= slack && (dy - 40.0).abs() <= slack,
        format!(
            "the node moved on screen by about (+80, +40): measured ({dx:.1}, {dy:.1}) at zoom {z:.2}"
        ),
    );
    let mx = moved["x"].as_f64().unwrap_or(0.0);
    let my = moved["y"].as_f64().unwrap_or(0.0);
    check(
        &mut results,
        mx != 344.0
            && my != 328.0
            && ((mx - 344.0) * z - dx).abs() < 1.0
            && ((my - 328.0) * z - dy).abs() < 1.0,
        format!(
            "the model moved with it (x 344 → {}, y 328 → {})",
            number_text(&moved["x"]),
            number_text(&moved["y"])
        ),
    );
    check(
        &mut results,
        e50 != e51,
        format!(
            "the glued connector followed (e5 {} → {})",
            serde_json::to_string(&e50).map_err(invalid)?,
            serde_json::to_string(&e51).map_err(invalid)?
        ),
    );
    check(
        &mut results,
        moved["depth"].as_f64() == Some(1.0),
        format!(
            "the whole drag is one undo step (undoDepth {})",
            number_text(&moved["depth"])
        ),
    );
    // Meta+z
    press_key(&mut page, "z", "KeyZ", 90, 4)?;
    frames(&mut page)?;
    let after_meta = content(&mut page)?;
    let pay_meta = rect_of(&mut page, "pay")?.unwrap_or(Value::Null);
    let meta_x = pay_meta["x"].as_f64().unwrap_or(f64::NAN);
    let meta_y = pay_meta["y"].as_f64().unwrap_or(f64::NAN);
    check(
        &mut results,
        after_meta == model0
            && (meta_x - pay0["x"].as_f64().unwrap_or(0.0)).abs() < 0.5
            && (meta_y - pay0["y"].as_f64().unwrap_or(0.0)).abs() < 0.5,
        format!("Meta+Z puts the model and the node back exactly (node at {meta_x:.1}, {meta_y:.1})"),
    );
    // Shift+Meta+z then Control+z
    press_key(&mut page, "z", "KeyZ", 90, 12)?;
    let redone = page.evaluate(
        "window.bento.doc.pages[0].shapes.find((x) => x.id === 'pay').x",
    )?;
    press_key(&mut page, "z", "KeyZ", 90, 2)?;
    let after_ctrl = content(&mut page)?;
    check(
        &mut results,
        redone.as_f64() == moved["x"].as_f64() && after_ctrl == model0,
        format!(
            "redo brings the move back (x {}) and Control+Z undoes it again",
            number_text(&redone)
        ),
    );
    collect(&mut page, &mut telemetry)?;

    // 7. the still for thumbnails
    let words = ["Validate cart", "Order placed", "Send receipt"];
    let still_re = Regex::new(r"(?s)<div data-bento-preview.*?<script data-bento-preview")
        .map_err(invalid)?;
    let tag_re = Regex::new(r"<[^>]*>").map_err(invalid)?;
    let space_re = Regex::new(r"\s+").map_err(invalid)?;
    let plain_re = Regex::new(r"Validate cart|Validate.*cart").map_err(invalid)?;
    let still = |html: &str| -> String {
        still_re
            .find(html)
            .map(|found| found.as_str().to_string())
            .unwrap_or_default()
    };
    let plain = space_re
        .replace_all(&tag_re.replace_all(&still(&html1), " "), " ")
        .to_string();
    let previews1 = count_previews(&html1);
    let previews2 = count_previews(&html2);
    check(
        &mut results,
        previews1 == 1 && previews2 == 1 && plain_re.is_match(&plain),
        format!("every save carries one still of the page ({previews1}, then {previews2})"),
    );
    let still0 = html1.find("<div data-bento-preview");
    let remover = html1.find("<script data-bento-preview");
    let app = html1.find("<div id=\"app\"");
    check(
        &mut results,
        matches!((still0, remover, app), (Some(a), Some(b), Some(c)) if a > 0 && a < b && b < c),
        format!(
            "it and the script that deletes it come before the app, so no reader sees it and no save copies it (at {},{})",
            still0.map(|v| v as i64).unwrap_or(-1),
            remover.map(|v| v as i64).unwrap_or(-1)
        ),
    );
    let kept = scratch.path.join("kept.bento.html");
    let preview_script = Regex::new(r"(?s)<script data-bento-preview.*?</script>").map_err(invalid)?;
    fs::write(&kept, preview_script.replace_all(&html1, "").as_ref())?;
    let kept_url = reqwest::Url::from_file_path(&kept)
        .map_err(|_| invalid("cannot form kept drawing URL"))?
        .to_string();
    let mut kept_page = open_page(&browser, &kept_url)?;
    if !wait_until(&mut kept_page, "!!window.bento?.doc", 15_000)? {
        return Err(invalid("kept drawing did not boot"));
    }
    let had = kept_page
        .evaluate(
            "(()=>{const hosts=[...document.querySelectorAll('[data-bento-preview]')];for(const h of hosts)h.remove();return hosts.length})()",
        )?
        .as_u64()
        .unwrap_or(0);
    let before7 = kept_page
        .evaluate("window.bento.file()")?
        .as_str()
        .unwrap_or("")
        .to_string();
    click_selector(&mut kept_page, "button.bkm-trigger[aria-label=\"More\"]")?;
    click_expression(
        &mut kept_page,
        "[...document.querySelectorAll('[role=menuitem]')].find((n) => ((n.getAttribute('aria-label') || n.textContent || '')).includes('Protect with a password'))",
        3000,
    )?;
    fill_label(&mut kept_page, "New password", "correct horse 42")?;
    fill_label(&mut kept_page, "Repeat the password", "correct horse 42")?;
    click_expression(
        &mut kept_page,
        "[...document.querySelectorAll('button')].find((n) => n.textContent.trim() === 'Set password')",
        3000,
    )?;
    let _ = wait_until(
        &mut kept_page,
        "!document.querySelector('[role=\"dialog\"]')",
        3000,
    )?;
    let sealed = kept_page
        .evaluate("window.bento.file()")?
        .as_str()
        .unwrap_or("")
        .to_string();
    let told: Vec<&str> = words
        .iter()
        .filter(|word| sealed.contains(**word))
        .copied()
        .collect();
    check(
        &mut results,
        had == 1 && count_previews(&before7) == 1,
        format!(
            "control: the old still was there, and an unprotected save replaces it ({had}, {})",
            count_previews(&before7)
        ),
    );
    let sealed_re = Regex::new(r#""format":\s*"bento/enc""#).map_err(invalid)?;
    check(
        &mut results,
        sealed_re.is_match(&sealed)
            && !sealed.contains("data-bento-preview=\"1\"")
            && told.is_empty(),
        format!(
            "a drawing that is given a password loses its old still and gets no new one ({} stills; words found {})",
            count_previews(&sealed),
            json!(told)
        ),
    );
    collect(&mut kept_page, &mut telemetry)?;
    kept_page.command("Page.close", json!({}))?;

    // 2. nothing left the page, through all of the above
    check(
        &mut results,
        telemetry.requests.is_empty(),
        format!(
            "no network request of any kind left the page ({}: {})",
            telemetry.requests.len(),
            json!(telemetry.requests.iter().take(5).collect::<Vec<_>>())
        ),
    );
    check(
        &mut results,
        telemetry.errors.is_empty() && telemetry.console.is_empty(),
        format!(
            "no page error and no console error by the end ({}; {})",
            json!(telemetry.errors),
            json!(telemetry.console)
        ),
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
                "command":"test-draw-boot-browser",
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
        return Err(invalid(format!("{failed} draw boot browser checks failed")));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_draw_boot_pins_the_complete_original() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(handles("test-draw-boot-browser"));
        assert!(!handles("test-slides-ux-craft-browser"));
        assert_eq!(normalized_hash(&root.join(SOURCE)).unwrap(), PIN);
    }
}
