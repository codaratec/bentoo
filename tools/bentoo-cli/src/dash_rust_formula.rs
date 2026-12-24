// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native counterpart of the packaged dash Rust-formula browser rig.
//! Trusted cell entry, currency/percent parsing, aggregates, undo/redo, one
//! own WASM module and offline save/reopen are driven over Chrome DevTools
//! Protocol without Node, Playwright or a JavaScript host process.
use crate::browser::{Browser, Page};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::{Path, PathBuf},
    thread,
    time::Duration,
};

const SOURCE: &str = "scripts/test-dash-rust-formula-browser.mjs";
const ORACLE: &str = "scripts/test-dash-rust-formula.ts";
const PIN: &str = "62245341b3aedfef6d12adc20d300ab9dddeeb69258f21b67bda40d5c098f775";
const ORACLE_PIN: &str = "3bc520a24f8645bb878aaffb7ff9a4ecb39f50aee05c7f7a62036c5d44a20891";
const SHELL: &str = "dash/dist-single/bentoo_dash.bento.html";
const RUNTIME: &str = "dash/src/runtime-bytes.generated.ts";
const BOOT: &str = "!!window.bento?.formulaRuntime && !!document.querySelector('.dg-cell')";
const INIT: &str = "window.__formulaModules=[];WebAssembly.Module=new Proxy(WebAssembly.Module,{construct(target,args){window.__formulaModules.push(args[0].byteLength);return Reflect.construct(target,args)}})";

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}

fn approve(root: &Path) -> io::Result<(PathBuf, usize, String)> {
    for (path, pin, name) in [
        (SOURCE, PIN, "dash Rust formula wrapper"),
        (ORACLE, ORACLE_PIN, "dash Rust formula TypeScript oracle"),
    ] {
        let source = fs::read_to_string(root.join(path))?;
        let got = format!(
            "{:x}",
            Sha256::digest(source.replace("\r\n", "\n").as_bytes())
        );
        if got != pin {
            return Err(invalid(format!(
                "{name} changed; review its complete body before updating the pin"
            )));
        }
    }
    let shell = root.join(SHELL).canonicalize().map_err(|_| {
        invalid("dash packaged shell is missing; build it with bentoo build --app dash")
    })?;
    let source = fs::read_to_string(root.join(RUNTIME))?;
    let constant = |name: &str| -> io::Result<String> {
        source
            .split_once(&format!("export const {name} = '"))
            .and_then(|(_, s)| s.split_once('\''))
            .map(|(s, _)| s.to_string())
            .ok_or_else(|| invalid(format!("missing runtime constant {name}")))
    };
    let len = STANDARD
        .decode(constant("WASM_BASE64")?)
        .map_err(invalid)?
        .len();
    Ok((shell, len, constant("WASM_SHA256")?))
}

fn check(results: &mut Vec<(bool, String)>, condition: bool, message: impl Into<String>) {
    let message = message.into();
    println!("  {}    {}", if condition { "ok" } else { "FAIL" }, message);
    results.push((condition, message));
}

fn eq(
    results: &mut Vec<(bool, String)>,
    got: impl Into<Value>,
    want: impl Into<Value>,
    message: impl Into<String>,
) {
    let got = got.into();
    let want = want.into();
    let message = message.into();
    let ok = got == want;
    let note = if ok {
        message
    } else {
        format!("{message} (got {got}, want {want})")
    };
    check(results, ok, note);
}

fn center(page: &mut Page, expression: &str) -> io::Result<(f64, f64)> {
    let value = page.evaluate(&format!(
        "(()=>{{const el={expression};if(!el)return null;el.scrollIntoView({{block:'center',inline:'nearest'}});const r=el.getBoundingClientRect();return {{x:r.x+r.width/2,y:r.y+r.height/2}}}})()"
    ))?;
    let (Some(x), Some(y)) = (value["x"].as_f64(), value["y"].as_f64()) else {
        return Err(invalid(format!("missing dash control: {expression}")));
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
    thread::sleep(Duration::from_millis(80));
    Ok(())
}

fn click_js(page: &mut Page, expression: &str) -> io::Result<()> {
    let (x, y) = center(page, expression)?;
    click_at(page, x, y)
}

fn type_text(page: &mut Page, text: &str) -> io::Result<()> {
    for character in text.chars() {
        let value = character.to_string();
        let (key_name, code, number) = match character {
            'a'..='z' => (
                value.clone(),
                format!("Key{}", character.to_ascii_uppercase()),
                u32::from(character) - u32::from('a') + 65,
            ),
            'A'..='Z' => (
                value.clone(),
                format!("Key{character}"),
                u32::from(character) - u32::from('A') + 65,
            ),
            '0'..='9' => (
                value.clone(),
                format!("Digit{character}"),
                u32::from(character),
            ),
            ' ' => (" ".into(), "Space".into(), 32),
            '=' => ("=".into(), "Equal".into(), 187),
            '+' => ("+".into(), "Equal".into(), 187),
            '-' => ("-".into(), "Minus".into(), 189),
            ':' => (":".into(), "Semicolon".into(), 186),
            ',' => (",".into(), "Comma".into(), 188),
            '.' => (".".into(), "Period".into(), 190),
            '/' => ("/".into(), "Slash".into(), 191),
            '(' => ("(".into(), "Digit9".into(), 57),
            ')' => (")".into(), "Digit0".into(), 48),
            '$' => ("$".into(), "Digit4".into(), 52),
            '%' => ("%".into(), "Digit5".into(), 53),
            '"' => ("\"".into(), "Quote".into(), 222),
            '\'' => ("'".into(), "Quote".into(), 222),
            '*' => ("*".into(), "Digit8".into(), 56),
            other => return Err(invalid(format!("unsupported rig character: {other:?}"))),
        };
        let modifiers = if character.is_ascii_uppercase()
            || matches!(character, ':' | '(' | ')' | '"' | '+' | '*' | '$' | '%')
        {
            8
        } else {
            0
        };
        for kind in ["keyDown", "keyUp"] {
            let mut params = json!({
                "type":kind,"key":key_name,"code":code,
                "windowsVirtualKeyCode":number,"nativeVirtualKeyCode":number,
                "modifiers":if kind == "keyUp" { 0 } else { modifiers }
            });
            if kind == "keyDown" {
                params["text"] = json!(value);
                params["unmodifiedText"] = json!(value);
            }
            page.command("Input.dispatchKeyEvent", params)?;
        }
    }
    Ok(())
}

fn press(
    page: &mut Page,
    key: &str,
    code: &str,
    number: u32,
    modifiers: u32,
    text: Option<&str>,
) -> io::Result<()> {
    for kind in ["keyDown", "keyUp"] {
        let mut params = json!({
            "type":kind,"key":key,"code":code,
            "windowsVirtualKeyCode":number,"nativeVirtualKeyCode":number,
            "modifiers":if kind == "keyUp" { 0 } else { modifiers }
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

fn exceptions(page: &mut Page) -> Vec<String> {
    page.take_events()
        .into_iter()
        .filter(|event| event["method"] == "Runtime.exceptionThrown")
        .map(|event| event["params"]["exceptionDetails"].to_string())
        .collect()
}

fn url(path: &Path) -> io::Result<String> {
    reqwest::Url::from_file_path(path.canonicalize()?)
        .map(|u| u.to_string())
        .map_err(|_| invalid("cannot form local dash shell URL"))
}

fn open(page: &mut Page, path: &Path) -> io::Result<()> {
    page.command("Page.navigate", json!({"url":url(path)?}))?;
    page.wait(BOOT)
}

fn cell_text(page: &mut Page, row: usize, col: usize) -> io::Result<String> {
    let value = page.evaluate(&format!(
        "document.querySelectorAll('.dg-row[data-row=\"{row}\"] .dg-cell:not(.dg-gutter)')[{col}]?.textContent?.trim() ?? ''"
    ))?;
    Ok(value.as_str().unwrap_or("").to_string())
}

fn scratch_tab(page: &mut Page) -> io::Result<()> {
    click_js(
        page,
        "[...document.querySelectorAll('.dx-tab')].find(e=>e.textContent.includes('Scratch'))",
    )
}

pub fn handles(command: &str) -> bool {
    command == "test-dash-rust-formula-browser"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(invalid(format!("unexpected argument: {other}"))),
        }
    }
    let (shell, wasm_len, wasm_sha) = approve(root)?;
    let browser = Browser::launch()?;
    let mut page = browser.page()?;
    page.set_accept_dialogs(true);
    page.command("Page.enable", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command("Network.enable", json!({}))?;
    page.command("Emulation.setLocaleOverride", json!({"locale":"en-US"}))?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1440,"height":1000,"deviceScaleFactor":1,"mobile":false}),
    )?;
    page.command(
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source":INIT}),
    )?;
    page.set_mock_routes(vec![])?;
    let mut results = vec![];

    open(&mut page, &shell)?;
    let initial = page.evaluate("({id:window.bento.doc.docId,stats:window.bento.formulaRuntime(),modules:window.__formulaModules,runtime:window.bentoo.runtime})")?;
    eq(
        &mut results,
        initial["runtime"]["backend"].clone(),
        "rust-wasm",
        "dash uses the Rust WASM backend",
    );
    eq(
        &mut results,
        initial["runtime"]["wasmSha256"].clone(),
        wasm_sha,
        "dash embeds its own current WASM module",
    );
    eq(
        &mut results,
        initial["modules"].clone(),
        json!([wasm_len]),
        "dash compiles exactly one own module",
    );

    scratch_tab(&mut page)?;
    let (x, y) = center(
        &mut page,
        "document.querySelectorAll('.dg-row[data-row=\"12\"] .dg-cell:not(.dg-gutter)')[6]",
    )?;
    click_at(&mut page, x, y)?;
    for text in [
        "10",
        "$5",
        "15%",
        "=SUM(G13:G15)",
        "=G13+G14",
        "=COUNT(G13:G15)",
        "=G13*G15",
    ] {
        type_text(&mut page, text)?;
        press(&mut page, "Enter", "Enter", 13, 0, Some("\r"))?;
    }
    page.wait("[...document.querySelectorAll('.dg-row[data-row=\"15\"] .dg-cell:not(.dg-gutter)')][6]?.textContent?.trim()==='15.15'")?;
    eq(
        &mut results,
        cell_text(&mut page, 15, 6)?,
        "15.15",
        "currency + percent sum renders 15.15",
    );
    eq(
        &mut results,
        cell_text(&mut page, 16, 6)?,
        "15",
        "=G13+G14 evaluates to 15",
    );
    eq(
        &mut results,
        cell_text(&mut page, 17, 6)?,
        "3",
        "=COUNT(G13:G15) evaluates to 3",
    );
    check(
        &mut results,
        ["1.50", "1.5"].contains(&cell_text(&mut page, 18, 6)?.as_str()),
        "=G13*G15 evaluates to 1.50",
    );

    let modifier = if page.evaluate("/Mac|iPhone|iPad/.test(navigator.platform)")? == true {
        4
    } else {
        2
    };
    press(&mut page, "z", "KeyZ", 90, modifier, None)?;
    page.wait("!window.bento.doc.sheets.find(s=>s.name==='Scratch').cells.G19?.f")?;
    check(&mut results, true, "one Undo removes the last formula");
    press(&mut page, "z", "KeyZ", 90, modifier | 8, None)?;
    page.wait("window.bento.doc.sheets.find(s=>s.name==='Scratch').cells.G19?.f==='=G13*G15'")?;
    check(&mut results, true, "one Redo restores the last formula");
    let after = page.evaluate("window.bento.formulaRuntime()")?;
    check(
        &mut results,
        after["rustCalls"].as_u64().unwrap_or(0)
            > initial["stats"]["rustCalls"].as_u64().unwrap_or(0) + 7,
        "trusted formula edits increase actual Rust WASM calls",
    );
    eq(
        &mut results,
        after["compatibilityCalls"].clone(),
        0,
        "ordinary UI formulas stay native",
    );

    let cache = root.join("scripts/.cache/formula-ui");
    fs::create_dir_all(&cache)?;
    let saved = cache.join("saved.bento.html");
    fs::write(
        &saved,
        page.evaluate("window.bentoo.serialize()")?
            .as_str()
            .unwrap_or(""),
    )?;
    let shot = page.command(
        "Page.captureScreenshot",
        json!({"format":"png","captureBeyondViewport":true}),
    )?;
    let png = STANDARD
        .decode(
            shot["data"]
                .as_str()
                .ok_or_else(|| invalid("grid screenshot has no data"))?,
        )
        .map_err(invalid)?;
    fs::write(cache.join("grid.png"), png)?;

    let mut reopened = browser.page()?;
    reopened.set_accept_dialogs(true);
    reopened.command("Page.enable", json!({}))?;
    reopened.command("Runtime.enable", json!({}))?;
    reopened.command("Network.enable", json!({}))?;
    reopened.command("Emulation.setLocaleOverride", json!({"locale":"en-US"}))?;
    reopened.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1440,"height":1000,"deviceScaleFactor":1,"mobile":false}),
    )?;
    reopened.command(
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source":INIT}),
    )?;
    reopened.set_mock_routes(vec![])?;
    open(&mut reopened, &saved)?;
    scratch_tab(&mut reopened)?;
    eq(
        &mut results,
        cell_text(&mut reopened, 15, 6)?,
        "15.15",
        "the saved file reopens with the computed cell",
    );
    let loaded = reopened.evaluate("({id:window.bento.doc.docId,stats:window.bento.formulaRuntime(),modules:window.__formulaModules})")?;
    eq(
        &mut results,
        loaded["id"].clone(),
        initial["id"].clone(),
        "the saved file keeps document identity",
    );
    check(
        &mut results,
        loaded["stats"]["rustCalls"].as_u64().unwrap_or(0) > 1,
        "the reopened sheet keeps using Rust formulas",
    );
    eq(
        &mut results,
        loaded["stats"]["compatibilityCalls"].clone(),
        0,
        "the reopened sheet has no compatibility calls",
    );
    eq(
        &mut results,
        loaded["modules"].clone(),
        initial["modules"].clone(),
        "the reopened sheet compiles the same single own WASM",
    );
    let errs = [exceptions(&mut page), exceptions(&mut reopened)].concat();
    let note = if errs.is_empty() {
        String::new()
    } else {
        format!(": {}", errs.join(" | "))
    };
    check(
        &mut results,
        errs.is_empty(),
        format!("no page errors{note}"),
    );
    page.command("Page.close", json!({}))?;
    reopened.command("Page.close", json!({}))?;

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let total = results.len();
    if machine {
        println!(
            "{}",
            json!({"command":"test-dash-rust-formula-browser","passed":passed,"checks":total,"failures":total-passed})
        );
    }
    println!("\n{passed}/{total} checks passed");
    if passed != total {
        return Err(invalid(format!("{} checks failed", total - passed)));
    }
    Ok(())
}
