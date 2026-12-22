// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides laser-pointer release rig.
//! The original wrapper is pinned; every key and pointer event comes from
//! Rust/CDP, without Playwright or a JavaScript host process.
use crate::browser::{Browser, Page};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path, thread, time::Duration};

const SOURCE: &str = "scripts/test-slides-laser-release-browser.mjs";
const PIN: &str = "b5886309552cf32c1a9119bcfd7319a34f85b1293a30e7c21bbe8c935f3378a5";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
const LIT: &str = "[...document.querySelectorAll('.bento-laser-trail-segment.core')].filter((s)=>+(s.getAttribute('opacity')??0)>0.01).length";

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
            "slides laser-release original source changed; review its complete body before updating the pin",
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
        json!({"width":1280,"height":800,"deviceScaleFactor":1,"mobile":false}),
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
    Ok(page)
}

fn key_event(
    page: &mut Page,
    kind: &str,
    key: &str,
    code: &str,
    number: u32,
    text: Option<&str>,
) -> io::Result<()> {
    let mut params = json!({
        "type":kind,
        "key":key,
        "code":code,
        "windowsVirtualKeyCode":number,
        "nativeVirtualKeyCode":number,
        "modifiers":0
    });
    if let Some(value) = text {
        params["text"] = json!(value);
        params["unmodifiedText"] = json!(value);
    }
    page.command("Input.dispatchKeyEvent", params)?;
    Ok(())
}

fn press_function(page: &mut Page, key: &str, code: &str, number: u32) -> io::Result<()> {
    key_event(page, "rawKeyDown", key, code, number, None)?;
    key_event(page, "keyUp", key, code, number, None)
}

fn press_letter(page: &mut Page, key: &str, code: &str, number: u32) -> io::Result<()> {
    key_event(page, "keyDown", key, code, number, Some(key))?;
    key_event(page, "keyUp", key, code, number, None)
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

#[derive(Clone, Copy)]
struct Box {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

fn present_box(page: &mut Page) -> io::Result<Box> {
    let value = page.evaluate(
        "(()=>{const b=document.querySelector('.bento-present-overlay section.present .bento-slide').getBoundingClientRect();return {x:b.x,y:b.y,w:b.width,h:b.height}})()",
    )?;
    Ok(Box {
        x: value["x"]
            .as_f64()
            .ok_or_else(|| invalid("slide has no x"))?,
        y: value["y"]
            .as_f64()
            .ok_or_else(|| invalid("slide has no y"))?,
        w: value["w"]
            .as_f64()
            .ok_or_else(|| invalid("slide has no w"))?,
        h: value["h"]
            .as_f64()
            .ok_or_else(|| invalid("slide has no h"))?,
    })
}

fn sweep(page: &mut Page, b: Box, y: f64) -> io::Result<()> {
    let start_x = b.x + b.w * 0.2;
    let end_x = b.x + b.w * 0.7;
    let end_y = y + 40.0;
    mouse_event(page, "mouseMoved", start_x, y, 0)?;
    mouse_event(page, "mousePressed", start_x, y, 1)?;
    for step in 1..=25 {
        let t = step as f64 / 25.0;
        mouse_event(
            page,
            "mouseMoved",
            start_x + (end_x - start_x) * t,
            y + (end_y - y) * t,
            1,
        )?;
    }
    Ok(())
}

fn lit(page: &mut Page) -> io::Result<usize> {
    Ok(page.evaluate(LIT)?.as_u64().unwrap_or(0) as usize)
}

fn dot(page: &mut Page) -> io::Result<(bool, f64)> {
    let value = page.evaluate(
        "(()=>{const d=document.querySelector('.bento-laser-dot:not(.bento-remote)');return {visible:d.classList.contains('visible'),opacity:+getComputedStyle(d).opacity}})()",
    )?;
    Ok((
        value["visible"].as_bool().unwrap_or(false),
        value["opacity"].as_f64().unwrap_or(0.0),
    ))
}

fn check(results: &mut Vec<(bool, String)>, condition: bool, message: String) {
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

fn run_scenarios(page: &mut Page) -> io::Result<Vec<(bool, String)>> {
    let mut results = Vec::new();
    press_function(page, "F5", "F5", 116)?;
    page.wait("!!document.querySelector('.bento-present-overlay .reveal .slides > section')")?;
    thread::sleep(Duration::from_millis(600));
    press_letter(page, "l", "KeyL", 76)?;
    thread::sleep(Duration::from_millis(200));
    let b = present_box(page)?;

    // 1. drawing
    sweep(page, b, b.y + b.h * 0.4)?;
    let drawing = lit(page)?;
    let drawing_dot = dot(page)?;
    check(
        &mut results,
        drawing > 3 && drawing_dot.0,
        format!("while drawing, the dot and the trail show ({drawing} lit segments)"),
    );

    // 2. release
    mouse_event(
        page,
        "mouseReleased",
        b.x + b.w * 0.7,
        b.y + b.h * 0.4 + 40.0,
        0,
    )?;
    thread::sleep(Duration::from_millis(60));
    let after = lit(page)?;
    check(
        &mut results,
        after > 0,
        format!("just after letting go, the trail is still there, fading ({after} lit segments)"),
    );
    let d = dot(page)?;
    check(
        &mut results,
        !d.0 && d.1 > 0.0,
        format!("and the dot is fading, not gone (opacity {:.2})", d.1),
    );

    // 3. runs out
    thread::sleep(Duration::from_millis(1100));
    let runout = lit(page)?;
    check(
        &mut results,
        runout == 0,
        format!("within its lifetime the trail is gone ({runout} lit)"),
    );

    // 4. a new stroke right after a release starts clean
    sweep(page, b, b.y + b.h * 0.4)?;
    mouse_event(
        page,
        "mouseReleased",
        b.x + b.w * 0.7,
        b.y + b.h * 0.4 + 40.0,
        0,
    )?;
    thread::sleep(Duration::from_millis(30));
    let second_x = b.x + b.w * 0.5;
    let second_y = b.y + b.h * 0.8;
    mouse_event(page, "mouseMoved", second_x, second_y, 0)?;
    mouse_event(page, "mousePressed", second_x, second_y, 1)?;
    let first_point = lit(page)?;
    let top_y = b.y + b.h * 0.5;
    let joined = page.evaluate(
        &format!(
            "[...document.querySelectorAll('.bento-laser-trail-segment.core')].filter((s)=>+(s.getAttribute('opacity')??0)>0.01).some((s)=>{{const b=s.getBBox();return b.y < {top_y} && b.y + b.height > {top_y} + 60}})"
        ),
    )? == true;
    check(
        &mut results,
        first_point == 0 && !joined,
        format!(
            "a new stroke does not join the one still fading ({first_point} segments at press, joined: {joined})"
        ),
    );
    mouse_event(page, "mouseReleased", second_x, second_y, 0)?;

    // 5. leaving the slide clears at once
    sweep(page, b, b.y + b.h * 0.3)?;
    mouse_event(page, "mouseMoved", b.x + b.w + 60.0, b.y - 30.0, 1)?;
    mouse_event(page, "mouseMoved", b.x + b.w + 60.0, b.y - 30.0, 1)?;
    mouse_event(page, "mouseMoved", b.x + b.w + 60.0, b.y - 30.0, 1)?;
    thread::sleep(Duration::from_millis(40));
    let left = lit(page)?;
    check(
        &mut results,
        left == 0,
        format!("leaving the slide still clears at once ({left} lit)"),
    );
    mouse_event(page, "mouseReleased", b.x + b.w + 60.0, b.y - 30.0, 0)?;

    let found = errors(page);
    check(
        &mut results,
        found.is_empty(),
        if found.is_empty() {
            "no page errors".to_string()
        } else {
            format!("no page errors: {}", found.join(" | "))
        },
    );
    Ok(results)
}

pub fn handles(command: &str) -> bool {
    command == "test-slides-laser-release-browser"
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
                "command":"test-slides-laser-release-browser",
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
            "{failed} slides laser-release browser checks failed"
        )));
    }
    println!(
        "slides laser pointer: fades after release, runs out, starts clean and clears on leave"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_laser_release_pins_the_complete_original() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(handles("test-slides-laser-release-browser"));
        assert!(!handles("test-slides-copy-browser"));
        assert_eq!(normalized_hash(&root.join(SOURCE)).unwrap(), PIN);
        assert!(LIT.contains("bento-laser-trail-segment.core"));
    }
}
