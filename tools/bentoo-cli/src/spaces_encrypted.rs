// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged spaces encrypted-round-trip rig.
//! The original wrapper is pinned; a password-protected space is created
//! through the real UI, reopened, unlocked and checked against a refused file.
use crate::browser::{Browser, Page};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::{Path, PathBuf},
    thread,
    time::Duration,
};

const SOURCE: &str = "scripts/test-spaces-encrypted-browser.mjs";
const PIN: &str = "e49dfe945716c5fbfd985d5a60ae60155333736027cb9ac3c183bde772681474";
const SHELL: &str = "spaces/dist-single/Bento_Spaces.bento.html";
const OPEN: &str = "<script type=\"application/bento+json\" id=\"bento-doc\">";
const CLOSE: &str = concat!("</scr", "ipt>");
const PASS: &str = "correct horse battery staple";

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}

fn approve(root: &Path) -> io::Result<()> {
    let source = fs::read_to_string(root.join(SOURCE))?;
    let pin = format!(
        "{:x}",
        Sha256::digest(source.replace("\r\n", "\n").as_bytes())
    );
    if pin != PIN {
        return Err(invalid("spaces encrypted original source changed; review its complete body before updating the pin"));
    }
    let shell = root.join(SHELL).canonicalize().map_err(|_| {
        invalid("spaces packaged shell is missing; build it with bentoo build --app spaces")
    })?;
    let _ =
        reqwest::Url::from_file_path(&shell).map_err(|_| invalid("invalid packaged shell path"))?;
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

fn open(browser: &Browser, path: &Path) -> io::Result<Page> {
    let url = reqwest::Url::from_file_path(path)
        .map_err(|_| invalid("invalid packaged shell path"))?
        .to_string();
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Page.bringToFront", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1280,"height":900,"deviceScaleFactor":1,"mobile":false}),
    )?;
    page.set_mock_routes(vec![
        ("http://".into(), 200, "image/png".into(), Vec::new()),
        ("https://".into(), 200, "image/png".into(), Vec::new()),
    ])?;
    page.command("Page.navigate", json!({"url":url}))?;
    Ok(page)
}

fn center(page: &mut Page, expression: &str) -> io::Result<(f64, f64)> {
    let point = page.evaluate(&format!(
        "(()=>{{const e={};if(!e)return null;e.scrollIntoView({{block:'nearest',inline:'nearest'}});const r=e.getBoundingClientRect();return {{x:r.x+r.width/2,y:r.y+r.height/2}}}})()",
        expression
    ))?;
    let (Some(x), Some(y)) = (point["x"].as_f64(), point["y"].as_f64()) else {
        return Err(invalid(format!("missing element: {expression}")));
    };
    Ok((x, y))
}

fn click_at(page: &mut Page, x: f64, y: f64) -> io::Result<()> {
    for kind in ["mouseMoved", "mousePressed", "mouseReleased"] {
        page.command(
            "Input.dispatchMouseEvent",
            json!({
                "type":kind,"x":x,"y":y,"modifiers":0,
                "button":if kind == "mouseMoved" { "none" } else { "left" },
                "buttons":if kind == "mousePressed" { 1 } else { 0 },
                "clickCount":1,"pointerType":"mouse"
            }),
        )?;
    }
    thread::sleep(Duration::from_millis(120));
    Ok(())
}

fn click(page: &mut Page, expression: &str) -> io::Result<()> {
    let (x, y) = center(page, expression)?;
    click_at(page, x, y)
}

fn press(
    page: &mut Page,
    key: &str,
    code: &str,
    number: u32,
    text: Option<&str>,
) -> io::Result<()> {
    for kind in ["keyDown", "keyUp"] {
        let mut params = json!({
            "type":kind,"key":key,"code":code,
            "windowsVirtualKeyCode":number,"nativeVirtualKeyCode":number,"modifiers":0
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

fn fill(page: &mut Page, expression: &str, text: &str) -> io::Result<()> {
    click(page, expression)?;
    page.command(
        "Input.dispatchKeyEvent",
        json!({
            "type":"rawKeyDown","key":"a","code":"KeyA","windowsVirtualKeyCode":65,
            "nativeVirtualKeyCode":65,"modifiers":2
        }),
    )?;
    page.command(
        "Input.dispatchKeyEvent",
        json!({
            "type":"keyUp","key":"a","code":"KeyA","windowsVirtualKeyCode":65,
            "nativeVirtualKeyCode":65,"modifiers":0
        }),
    )?;
    page.command("Input.insertText", json!({"text":text}))?;
    thread::sleep(Duration::from_millis(80));
    Ok(())
}

fn replace_block(html: &str, block: &str) -> io::Result<String> {
    let at = html
        .find(OPEN)
        .ok_or_else(|| invalid("no #bento-doc in shell"))?
        + OPEN.len();
    let end = html[at..]
        .find(CLOSE)
        .ok_or_else(|| invalid("no closing bento-doc script tag"))?
        + at;
    Ok(format!("{}{}{}", &html[..at], block, &html[end..]))
}

pub fn handles(command: &str) -> bool {
    command == "test-spaces-encrypted-browser"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(io::Error::other(format!("unexpected argument: {other}"))),
        }
    }
    approve(root)?;
    let dir: PathBuf =
        std::env::temp_dir().join(format!("bentoo-spaces-encrypted-{}", std::process::id()));
    fs::create_dir_all(&dir)?;
    let shell = root.join(SHELL);
    let browser = Browser::launch()?;
    let mut results = Vec::new();
    let title = format!("Locked away {}", std::process::id());

    let mut page = open(&browser, &shell)?;
    page.wait("!!window.bento?.doc")?;
    fill(&mut page, "document.querySelector('.sp-doctitle')", &title)?;
    press(&mut page, "Tab", "Tab", 9, None)?;
    click(&mut page, "document.querySelector('.sp-savemenu')")?;
    click(&mut page, "[...document.querySelectorAll('button, [role=button]')].find((e)=>e.getAttribute('aria-label')===\"Encrypt with password…\")")?;
    fill(
        &mut page,
        "document.querySelectorAll('input[type=password]')[0]",
        PASS,
    )?;
    fill(
        &mut page,
        "document.querySelectorAll('input[type=password]')[1]",
        PASS,
    )?;
    press(&mut page, "Enter", "Enter", 13, Some("\r"))?;
    page.wait("document.querySelectorAll('input[type=password]').length===0")?;
    let html = page
        .evaluate("window.bento.serializeAuto()")?
        .as_str()
        .unwrap_or("")
        .to_string();
    let errors = exceptions(&mut page);
    let at = html
        .find(OPEN)
        .ok_or_else(|| invalid("saved file has no #bento-doc"))?
        + OPEN.len();
    let end = html[at..]
        .find(CLOSE)
        .ok_or_else(|| invalid("saved file has no closing bento-doc"))?
        + at;
    let block = &html[at..end];
    check(
        &mut results,
        block.contains("bento/enc") && !block.contains(&title),
        "the saved document block is an encrypted envelope (no plaintext title inside it)",
    );
    let locked = dir.join("locked.bento.html");
    fs::write(&locked, &html)?;
    page.command("Page.close", json!({}))?;

    println!("\nopen it fresh");
    let mut page = open(&browser, &locked)?;
    let _ = page.wait("!!document.querySelector('.sp-gate')");
    thread::sleep(Duration::from_millis(1500));
    let state = page.evaluate("({gates:document.querySelectorAll('.sp-gate').length,failure:/could not start/i.test(document.body.innerText),bento:window.bento?{locked:window.bento.locked===true,doc:!!window.bento.doc}:null,focusedGate:!!document.activeElement?.closest?.('.sp-gate')})")?;
    check(
        &mut results,
        state["gates"] == 1,
        format!("exactly ONE password gate ({})", state["gates"]),
    );
    check(
        &mut results,
        state["failure"] == false,
        "no \"could not start\" failure card",
    );
    check(
        &mut results,
        state["bento"]["locked"] == true && state["bento"]["doc"] == false,
        "window.bento says locked, with no document yet",
    );
    check(
        &mut results,
        state["focusedGate"] == true,
        "the password field has focus",
    );

    println!("\nunlock");
    fill(
        &mut page,
        "document.querySelector('.sp-gate input[type=password]')",
        "wrong",
    )?;
    press(&mut page, "Enter", "Enter", 13, Some("\r"))?;
    thread::sleep(Duration::from_millis(800));
    let still = page
        .evaluate("document.querySelectorAll('.sp-gate').length===1 && !window.bento?.doc")?
        == true;
    check(
        &mut results,
        still,
        "a wrong password keeps the gate and opens nothing",
    );
    fill(
        &mut page,
        "document.querySelector('.sp-gate input[type=password]')",
        PASS,
    )?;
    press(&mut page, "Enter", "Enter", 13, Some("\r"))?;
    page.wait("!!window.bento?.doc")?;
    let after = page.evaluate("({title:window.bento.doc.title,locked:!!window.bento.locked,gates:document.querySelectorAll('.sp-gate').length,failure:/could not start/i.test(document.body.innerText)})")?;
    check(
        &mut results,
        after["title"] == title,
        "the right password opens the space that was saved",
    );
    check(
        &mut results,
        after["locked"] == false && after["gates"] == 0 && after["failure"] == false,
        "unlocked: the real window.bento replaces the stub; no gate or failure card left",
    );
    let errs2 = exceptions(&mut page);
    let _ = page.take_mock_log();
    check(
        &mut results,
        errors.is_empty() && errs2.is_empty(),
        format!(
            "no runtime errors ({})",
            errors
                .iter()
                .chain(errs2.iter())
                .cloned()
                .collect::<Vec<_>>()
                .join(" | ")
        ),
    );
    page.command("Page.close", json!({}))?;

    println!("\na file spaces REFUSES opens to one explanation, not the loader's");
    let broken = replace_block(
        &html,
        "{\"format\":\"bento/spaces\",\"version\":1,\"pages\":\"not a list\"}",
    )?;
    let bad = dir.join("refused.bento.html");
    fs::write(&bad, broken)?;
    let mut page = open(&browser, &bad)?;
    let _ = page.wait("!!document.querySelector('.sp-gate')");
    thread::sleep(Duration::from_millis(1500));
    let ref_us = page.evaluate("({gates:document.querySelectorAll('.sp-gate').length,failure:/could not start/i.test(document.body.innerText),refused:window.bento?.refused===true && !window.bento?.doc})")?;
    check(
        &mut results,
        ref_us["gates"] == 1,
        format!(
            "a refused file shows exactly ONE \"could not be opened\" card ({})",
            ref_us["gates"]
        ),
    );
    check(
        &mut results,
        ref_us["failure"] == false && ref_us["refused"] == true,
        "no loader failure card over it; window.bento says refused",
    );
    page.command("Page.close", json!({}))?;

    let _ = fs::remove_dir_all(&dir);
    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let total = results.len();
    if machine {
        println!(
            "{}",
            json!({"command":"test-spaces-encrypted-browser","passed":passed,"checks":total,"failures":total-passed})
        );
    }
    println!("\n{passed}/{total} checks passed");
    if passed != total {
        return Err(invalid(format!("{} checks failed", total - passed)));
    }
    Ok(())
}
