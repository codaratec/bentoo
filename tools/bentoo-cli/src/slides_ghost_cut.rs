// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides Ghost Cut browser rig.
//! The original wrapper is pinned; real key modifiers, mouse clicks, marquee,
//! clipboard capture and paste come from Rust/CDP, without Playwright or a JS host.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path, thread, time::Duration};

const SOURCE: &str = "scripts/test-slides-ghost-cut-browser.mjs";
const PIN: &str = "c0822524f96c505358b2e9b7c6a27d9a4743ae06d7baa3b18aca7e0bd3c46858";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
const INIT: &str = "(()=>{window.__clips=[];const clip=navigator.clipboard??{};Object.defineProperty(navigator,'clipboard',{configurable:true,value:Object.assign(Object.create(Object.getPrototypeOf(clip)??Object.prototype),clip,{writeText:(t)=>{window.__clips.push(String(t));return Promise.resolve()}})})})()";
const BOOT: &str =
    "!!window.bento?.doc && !!document.querySelector('.ed-stage-scale [data-el-id]')";
const STATE: &str =
    "window.bento.doc.slides.map((s)=>s.elements.map((e)=>`${e.id}@${e.x},${e.y}`))";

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
            "slides ghost-cut original source changed; review its complete body before updating the pin",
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

fn key(page: &mut Page, key: &str, code: &str, number: u32, modifiers: u32) -> io::Result<()> {
    for kind in ["keyDown", "keyUp"] {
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

fn mouse(
    page: &mut Page,
    kind: &str,
    x: f64,
    y: f64,
    buttons: i32,
    click_count: i32,
    modifiers: u32,
) -> io::Result<()> {
    page.command(
        "Input.dispatchMouseEvent",
        json!({
            "type":kind,"x":x,"y":y,"modifiers":modifiers,
            "button":if kind == "mouseMoved" { "none" } else { "left" },
            "buttons":buttons,"clickCount":click_count,"pointerType":"mouse"
        }),
    )?;
    Ok(())
}

fn click_xy(page: &mut Page, x: f64, y: f64, modifiers: u32) -> io::Result<()> {
    mouse(page, "mouseMoved", x, y, 0, 1, modifiers)?;
    mouse(page, "mousePressed", x, y, 1, 1, modifiers)?;
    mouse(page, "mouseReleased", x, y, 0, 1, modifiers)?;
    thread::sleep(Duration::from_millis(150));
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

fn click_el(page: &mut Page, id: &str, shift: bool) -> io::Result<()> {
    let (x, y, w, h) = box_of(page, &format!(".ed-stage-scale [data-el-id=\"{id}\"]"))?;
    if shift {
        page.command(
            "Input.dispatchKeyEvent",
            json!({"type":"rawKeyDown","key":"Shift","code":"ShiftLeft",
                   "windowsVirtualKeyCode":16,"nativeVirtualKeyCode":16,"modifiers":8}),
        )?;
    }
    click_xy(page, x + w / 2.0, y + h / 2.0, if shift { 8 } else { 0 })?;
    if shift {
        page.command(
            "Input.dispatchKeyEvent",
            json!({"type":"keyUp","key":"Shift","code":"ShiftLeft",
                   "windowsVirtualKeyCode":16,"nativeVirtualKeyCode":16,"modifiers":0}),
        )?;
    }
    Ok(())
}

fn state(page: &mut Page) -> io::Result<Value> {
    page.evaluate(STATE)
}

fn selected(page: &mut Page) -> io::Result<Vec<String>> {
    let value = page.evaluate("window.bento.selection")?;
    Ok(value
        .as_array()
        .map(|array| {
            array
                .iter()
                .filter_map(|v| v.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default())
}

fn ghost_cut(page: &mut Page) -> io::Result<()> {
    key(page, "X", "KeyX", 88, 10)?; // Ctrl+Shift+X
    thread::sleep(Duration::from_millis(200));
    Ok(())
}

fn is_ghost(page: &mut Page, id: &str) -> io::Result<Value> {
    page.evaluate(&format!(
        "(()=>{{const n=document.querySelector('.ed-stage-scale [data-el-id=\"{}\"]');return {{cls:!!n?.classList.contains('bento-el-ghost-cut'),filter:n?getComputedStyle(n).filter:''}}}})()",
        id
    ))
}

fn paste(page: &mut Page) -> io::Result<&'static str> {
    let before = state(page)?;
    key(page, "v", "KeyV", 86, 2)?; // Ctrl+V
    thread::sleep(Duration::from_millis(250));
    if state(page)? != before {
        return Ok("keyboard");
    }
    page.evaluate(
        "(()=>{document.dispatchEvent(new ClipboardEvent('paste',{bubbles:true,clipboardData:new DataTransfer()}));return true})()",
    )?;
    thread::sleep(Duration::from_millis(250));
    Ok("event")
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
    command == "test-slides-ghost-cut-browser"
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
    let deck = json!({"slides":[
        {"id":"s1","background":"#ffffff","elements":[
            {"id":"plain","type":"shape","shape":"rect","x":160,"y":200,"w":160,"h":120,"rotation":0,"opacity":1,"fill":"#5E7699"},
            {"id":"shadowed","type":"shape","shape":"rect","x":520,"y":200,"w":160,"h":120,"rotation":0,"opacity":1,"fill":"#5E7699",
             "shadow":{"x":0,"y":6,"blur":12,"color":"rgba(0,0,0,.4)"}}
        ]},
        {"id":"s2","background":"#ffffff","elements":[
            {"id":"plain","type":"shape","shape":"rect","x":900,"y":200,"w":160,"h":120,"rotation":0,"opacity":1,"fill":"#5E7699"}
        ]},
        {"id":"s3","background":"#ffffff","elements":[]}
    ]});
    let loaded = page.evaluate(&format!(
        "(()=>{{const d=JSON.parse(JSON.stringify(window.bento.doc));d.slides={};window.bento.loadDoc(JSON.stringify(d));return true}})()",
        json!(deck["slides"])
    ))?;
    if loaded != true {
        return Err(invalid("ghost-cut rig could not load its deck"));
    }
    thread::sleep(Duration::from_millis(400));

    println!("\n⇧⌘X fades and copies\n");
    click_el(&mut page, "plain", false)?;
    click_el(&mut page, "shadowed", true)?;
    page.evaluate("window.__clips.length=0")?;
    let before = state(&mut page)?;
    ghost_cut(&mut page)?;
    let gp = is_ghost(&mut page, "plain")?;
    let gs = is_ghost(&mut page, "shadowed")?;
    check(
        &mut results,
        gp["cls"] == true && gs["cls"] == true,
        "both selected elements are ghosts",
    );
    let filter = gs["filter"].as_str().unwrap_or("");
    check(
        &mut results,
        gp["filter"]
            .as_str()
            .unwrap_or("")
            .contains("opacity(0.35)")
            && filter.contains("opacity(0.35)"),
        format!("faded by CSS — the shadowed one too ({filter})"),
    );
    let clip = page
        .evaluate("window.__clips.at(-1)??''")?
        .as_str()
        .unwrap_or("")
        .to_string();
    check(
        &mut results,
        clip.contains("\"__bento\":\"clip\"")
            && clip.contains("\"plain\"")
            && clip.contains("\"shadowed\""),
        "and copied to the system clipboard as a Bento payload",
    );
    check(
        &mut results,
        state(&mut page)? == before,
        "nothing in the deck changed yet",
    );

    println!("\na ghost cannot be selected\n");
    let sel = selected(&mut page)?;
    check(&mut results, sel.is_empty(), "cutting clears the selection");
    click_el(&mut page, "plain", false)?;
    let sel = selected(&mut page)?;
    check(
        &mut results,
        !sel.iter().any(|id| id == "plain"),
        "clicking a ghost does not select it",
    );
    let through = page.evaluate(
        "(()=>{const n=document.querySelector('.ed-stage-scale [data-el-id=\"plain\"]');const r=n.getBoundingClientRect();const hit=document.elementFromPoint(r.left+r.width/2,r.top+r.height/2);return !n.contains(hit)})()",
    )?;
    check(
        &mut results,
        through == true,
        "the pointer passes through a ghost",
    );
    let (sx, sy, sw, sh) = box_of(&mut page, ".ed-stage-scale")?;
    mouse(&mut page, "mouseMoved", sx + 4.0, sy + 4.0, 0, 1, 0)?;
    mouse(&mut page, "mousePressed", sx + 4.0, sy + 4.0, 1, 1, 0)?;
    for step in 1..=8 {
        let t = step as f64 / 8.0;
        mouse(
            &mut page,
            "mouseMoved",
            sx + 4.0 + (sw - 8.0) * t,
            sy + 4.0 + (sh - 8.0) * t,
            1,
            1,
            0,
        )?;
    }
    mouse(
        &mut page,
        "mouseReleased",
        sx + sw - 4.0,
        sy + sh - 4.0,
        0,
        1,
        0,
    )?;
    thread::sleep(Duration::from_millis(200));
    let after_marquee = selected(&mut page)?;
    check(
        &mut results,
        !after_marquee
            .iter()
            .any(|id| id == "plain" || id == "shadowed"),
        "a marquee across the whole slide picks up no ghost",
    );

    println!("\nEsc puts it back\n");
    key(&mut page, "Escape", "Escape", 27, 0)?;
    thread::sleep(Duration::from_millis(200));
    let ge = is_ghost(&mut page, "plain")?;
    check(
        &mut results,
        ge["cls"] != true
            && !ge["filter"]
                .as_str()
                .unwrap_or("")
                .contains("opacity(0.35)"),
        "the fade is gone",
    );
    check(
        &mut results,
        state(&mut page)? == before,
        "and the deck is exactly as it was",
    );

    println!("\npaste moves it, in one undo step\n");
    click_el(&mut page, "plain", false)?;
    ghost_cut(&mut page)?;
    let (sx, sy, _, _) = box_of(&mut page, ".ed-stage-scale")?;
    let scale = page.evaluate(
        "document.querySelector('.ed-stage-scale').getBoundingClientRect().width/window.bento.doc.size.width",
    )?
    .as_f64()
    .unwrap_or(1.0);
    mouse(
        &mut page,
        "mouseMoved",
        sx + 700.0 * scale,
        sy + 450.0 * scale,
        0,
        1,
        0,
    )?;
    let how = paste(&mut page)?;
    let moved = state(&mut page)?;
    let s1 = moved[0].as_array().cloned().unwrap_or_default();
    let plain_count = s1
        .iter()
        .filter(|v| v.as_str().unwrap_or("").starts_with("plain@"))
        .count();
    check(
        &mut results,
        plain_count == 1,
        format!(
            "still one \"plain\" on the slide ({})",
            s1.iter()
                .filter_map(|v| v.as_str())
                .collect::<Vec<_>>()
                .join(" ")
        ),
    );
    let pos = s1
        .iter()
        .filter_map(|v| v.as_str())
        .find(|v| v.starts_with("plain@"))
        .and_then(|v| v.split_once('@'))
        .map(|(_, coords)| {
            coords
                .split(',')
                .filter_map(|n| n.parse::<f64>().ok())
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    check(
        &mut results,
        pos.len() == 2 && (pos[0] - 700.0).abs() <= 2.0 && (pos[1] - 450.0).abs() <= 2.0,
        format!("moved to the pointer ({pos:?}) [{how} paste]"),
    );
    check(
        &mut results,
        is_ghost(&mut page, "plain")?["cls"] != true,
        "and is no longer a ghost",
    );
    key(&mut page, "Escape", "Escape", 27, 0)?;
    key(&mut page, "z", "KeyZ", 90, 2)?;
    thread::sleep(Duration::from_millis(250));
    check(
        &mut results,
        state(&mut page)? == before,
        "one ⌘Z puts it back where it was",
    );

    println!("\npaste on another slide\n");
    let thumb = |page: &mut Page, index: usize| -> io::Result<()> {
        let selector = format!(".ed-sidebar .ed-thumb[data-index=\"{index}\"]");
        let (x, y, w, h) = box_of(page, &selector)?;
        click_xy(page, x + w / 2.0, y + h / 2.0, 0)?;
        thread::sleep(Duration::from_millis(250));
        Ok(())
    };
    click_el(&mut page, "plain", false)?;
    ghost_cut(&mut page)?;
    thumb(&mut page, 2)?;
    mouse(
        &mut page,
        "mouseMoved",
        sx + 100.0 * scale,
        sy + 100.0 * scale,
        0,
        1,
        0,
    )?;
    paste(&mut page)?;
    let x = state(&mut page)?;
    let left_s1 = x[0].as_array().map(|a| {
        a.iter()
            .any(|v| v.as_str().unwrap_or("").starts_with("plain@"))
    }) != Some(true);
    let landed_s3 = x[2].as_array().map(|a| {
        a.iter()
            .any(|v| v.as_str().unwrap_or("").starts_with("plain@"))
    }) == Some(true);
    check(
        &mut results,
        left_s1 && landed_s3,
        format!(
            "it leaves slide 1 and lands on slide 3, keeping its id ({})",
            x[2].as_array()
                .map(|a| a
                    .iter()
                    .filter_map(|v| v.as_str())
                    .collect::<Vec<_>>()
                    .join(" "))
                .unwrap_or_default()
        ),
    );
    key(&mut page, "Escape", "Escape", 27, 0)?;
    key(&mut page, "z", "KeyZ", 90, 2)?;
    thread::sleep(Duration::from_millis(250));
    thumb(&mut page, 0)?;
    click_el(&mut page, "plain", false)?;
    ghost_cut(&mut page)?;
    thumb(&mut page, 1)?;
    mouse(
        &mut page,
        "mouseMoved",
        sx + 100.0 * scale,
        sy + 100.0 * scale,
        0,
        1,
        0,
    )?;
    paste(&mut page)?;
    let x = state(&mut page)?;
    let ids2: Vec<String> = x[1]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str())
                .map(|s| s.split('@').next().unwrap_or("").to_string())
                .collect()
        })
        .unwrap_or_default();
    check(
        &mut results,
        ids2.len() == 2
            && ids2.iter().collect::<std::collections::BTreeSet<_>>().len() == 2
            && ids2.iter().any(|id| id == "plain"),
        format!(
            "onto a slide that already has its id: two elements, two ids ({})",
            ids2.join(", ")
        ),
    );
    let found = exceptions(&mut page);
    check(
        &mut results,
        found.is_empty(),
        if found.is_empty() {
            "no page errors".to_string()
        } else {
            format!("no page errors: {}", found.join("; "))
        },
    );
    page.command("Page.close", json!({}))?;

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let failed = results.len() - passed;
    if machine {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "command":"test-slides-ghost-cut-browser",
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
            "{failed} slides ghost-cut browser checks failed"
        )));
    }
    println!("slides Ghost Cut: fade, clipboard, marquee immunity, Esc restore and move-on-paste");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_ghost_cut_pins_the_complete_original() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(handles("test-slides-ghost-cut-browser"));
        assert!(!handles("test-slides-booleans-browser"));
        assert_eq!(normalized_hash(&root.join(SOURCE)).unwrap(), PIN);
        assert!(INIT.contains("__clips"));
    }
}
