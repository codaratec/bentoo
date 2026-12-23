// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged dash cell-entry and formula-bar rig.
//! The original wrapper is pinned; real typing, percent/currency/date parsing,
//! the formula bar and refusal feedback are exercised over CDP.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path, thread, time::Duration};

const SOURCE: &str = "scripts/test-dash-entryparse-browser.mjs";
const PIN: &str = "a2c8952c493f7b2c1660f1cf750e781effc143ec417601045b37d812f643c33a";
const SHELL: &str = "dash/dist-single/Bento_Dash.bento.html";
const BOOT: &str = "!!window.bento?.doc && !!document.querySelector('.dg-cell')";
const CELL: &str = ".dg-row[data-row=\"{row}\"] .dg-cell:not(.dg-gutter)";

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
        return Err(invalid("dash entryparse original source changed; review its complete body before updating the pin"));
    }
    let shell = root.join(SHELL).canonicalize().map_err(|_| {
        invalid("dash packaged shell is missing; build it with bentoo build --app dash")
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

fn center_js(page: &mut Page, expression: &str) -> io::Result<(f64, f64)> {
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
    Ok(())
}

fn click_js(page: &mut Page, expression: &str) -> io::Result<()> {
    let (x, y) = center_js(page, expression)?;
    click_at(page, x, y)
}

fn key(
    page: &mut Page,
    key_name: &str,
    code: &str,
    number: u32,
    text: Option<&str>,
) -> io::Result<()> {
    for kind in ["keyDown", "keyUp"] {
        let mut params = json!({
            "type":kind,"key":key_name,"code":code,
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

fn cell_expression(row: usize, col: usize) -> String {
    let selector = CELL.replace("{row}", &row.to_string());
    format!("document.querySelectorAll({})[{}]", json!(selector), col)
}

fn text_at(page: &mut Page, row: usize, col: usize) -> io::Result<String> {
    let text = page.evaluate(&format!(
        "({})?.textContent?.trim() ?? ''",
        cell_expression(row, col)
    ))?;
    Ok(text.as_str().unwrap_or("").to_string())
}

fn stored(page: &mut Page, key: &str) -> io::Result<Value> {
    page.evaluate(&format!(
        "window.bento.doc.sheets.find((x)=>x.name==='Scratch').cells[{}] ?? null",
        json!(key)
    ))
}

fn type_down(page: &mut Page, row: usize, col: usize, list: &[&str]) -> io::Result<()> {
    click_js(page, &cell_expression(row, col))?;
    for text in list {
        type_text(page, text)?;
        key(page, "Enter", "Enter", 13, Some("\r"))?;
    }
    thread::sleep(Duration::from_millis(250));
    Ok(())
}

fn fx_value(page: &mut Page) -> io::Result<String> {
    let value = page.evaluate("document.querySelector('.dx-fx-input')?.value ?? ''")?;
    Ok(value.as_str().unwrap_or("").to_string())
}

fn fill_fx(page: &mut Page, text: &str) -> io::Result<()> {
    click_js(page, "document.querySelector('.dx-fx-input')")?;
    for kind in ["rawKeyDown", "keyUp"] {
        page.command(
            "Input.dispatchKeyEvent",
            json!({
                "type":kind,"key":"a","code":"KeyA","windowsVirtualKeyCode":65,
                "nativeVirtualKeyCode":65,"modifiers":if kind == "rawKeyDown" { 2 } else { 0 }
            }),
        )?;
    }
    page.command("Input.insertText", json!({"text":text}))?;
    Ok(())
}

pub fn handles(command: &str) -> bool {
    command == "test-dash-entryparse-browser"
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
    let url = reqwest::Url::from_file_path(root.join(SHELL))
        .map_err(|_| invalid("invalid packaged shell path"))?
        .to_string();
    let browser = Browser::launch()?;
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Page.bringToFront", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1440,"height":900,"deviceScaleFactor":1,"mobile":false}),
    )?;
    page.command("Emulation.setLocaleOverride", json!({"locale":"en-US"}))?;
    page.set_mock_routes(vec![
        ("http://".into(), 200, "image/png".into(), Vec::new()),
        ("https://".into(), 200, "image/png".into(), Vec::new()),
    ])?;
    page.command("Page.navigate", json!({"url":url}))?;
    page.wait(BOOT)?;
    let mut results = Vec::new();

    // ---- the review's 2.8 shot, exactly: Pipeline F1, a Percent column showing 100%
    click_js(
        &mut page,
        "[...document.querySelectorAll('.dx-tab')].find((e)=>e.textContent.includes('Pipeline'))",
    )?;
    thread::sleep(Duration::from_millis(200));
    click_js(&mut page, "[...document.querySelectorAll('.dg-cell[data-col]')].find((e)=>e.textContent.includes('100%'))")?;
    let fx = fx_value(&mut page)?;
    check(&mut results, fx == "100%", format!("the formula bar over Pipeline's Probability 100% reads \"100%\", not \"1\" (got \"{fx}\")"));

    click_js(
        &mut page,
        "[...document.querySelectorAll('.dx-tab')].find((e)=>e.textContent.includes('Scratch'))",
    )?;
    thread::sleep(Duration::from_millis(300));

    // ---- the review's keystrokes, G13 down
    type_down(
        &mut page,
        12,
        6,
        &[
            "10",
            "$5",
            "15%",
            "=SUM(G13:G15)",
            "=G13+G14",
            "=COUNT(G13:G15)",
            "=G13*G15",
        ],
    )?;
    let mut shown = Vec::new();
    for r in 12..19 {
        shown.push(text_at(&mut page, r, 6)?);
    }
    check(
        &mut results,
        shown[1] == "$5" && shown[2] == "15%",
        format!(
            "$5 and 15% display as typed (\"{}\", \"{}\")",
            shown[1], shown[2]
        ),
    );
    let g15 = stored(&mut page, "G15")?;
    let g14 = stored(&mut page, "G14")?;
    check(
        &mut results,
        g15 == json!({"v":0.15,"format":"0%"}),
        format!("15% is STORED as 0.15 with a percent format ({g15})"),
    );
    check(
        &mut results,
        g14 == json!({"v":5,"format":"$#,##0"}),
        format!("$5 is stored as 5 with a currency format that keeps the $ ({g14})"),
    );
    check(
        &mut results,
        shown[3] == "15.15",
        format!(
            "=SUM(G13:G15) shows 15.15 — the review measured 30 (got \"{}\")",
            shown[3]
        ),
    );
    check(
        &mut results,
        shown[4] == "15",
        format!("=G13+G14 shows 15 (got \"{}\")", shown[4]),
    );
    check(
        &mut results,
        shown[5] == "3",
        format!("=COUNT(G13:G15) shows 3 (got \"{}\")", shown[5]),
    );
    check(
        &mut results,
        shown[6] == "1.5" || shown[6] == "1.50",
        format!(
            "=G13*G15 shows 1.5 — the review measured 150 (got \"{}\")",
            shown[6]
        ),
    );

    // ---- dates
    type_down(&mut page, 12, 7, &["2026-03-04", "Mar 4 2026", "3/4/2026"])?;
    let h13 = stored(&mut page, "H13")?;
    let h14 = stored(&mut page, "H14")?;
    let h15 = stored(&mut page, "H15")?;
    check(
        &mut results,
        h13["v"] == "2026-03-04" && h13["format"] == "yyyy-mm-dd",
        format!("ISO 2026-03-04 is a date ({h13})"),
    );
    check(
        &mut results,
        h14["v"] == "2026-03-04" && h14["format"] == "yyyy-mm-dd",
        format!("\"Mar 4 2026\" is the same date ({h14})"),
    );
    check(
        &mut results,
        h15 == json!({"v":"3/4/2026"}),
        format!("\"3/4/2026\" is still refused as a date and kept as text ({h15})"),
    );

    // ---- the formula bar shows the ENTERED form (2.8)
    click_js(&mut page, &cell_expression(12, 8))?;
    type_text(&mut page, "1")?;
    key(&mut page, "Enter", "Enter", 13, Some("\r"))?;
    click_js(&mut page, &cell_expression(12, 8))?;
    let fmt = "[...document.querySelectorAll('.dp-panel select')].find((e)=>!!e.querySelector('option[value=\"percent\"]'))";
    page.evaluate(&format!("(()=>{{const s={fmt};if(!s)return false;s.value='percent';s.dispatchEvent(new Event('input',{{bubbles:true}}));s.dispatchEvent(new Event('change',{{bubbles:true}}));return true}})()"))?;
    thread::sleep(Duration::from_millis(150));
    let i13 = stored(&mut page, "I13")?;
    check(
        &mut results,
        text_at(&mut page, 12, 8)? == "100%" && i13["v"] == 1,
        format!(
            "the cell holds 1 and reads 100% ({}, {})",
            text_at(&mut page, 12, 8)?,
            i13
        ),
    );
    click_js(&mut page, &cell_expression(13, 8))?;
    click_js(&mut page, &cell_expression(12, 8))?;
    check(
        &mut results,
        fx_value(&mut page)? == "100%",
        format!(
            "the formula bar over it reads \"100%\", not 1 (got \"{}\")",
            fx_value(&mut page)?
        ),
    );
    click_js(&mut page, &cell_expression(14, 6))?;
    check(
        &mut results,
        fx_value(&mut page)? == "15%",
        format!(
            "the formula bar over G15 reads \"15%\", not 0.15 (got \"{}\")",
            fx_value(&mut page)?
        ),
    );
    click_js(&mut page, &cell_expression(13, 6))?;
    check(
        &mut results,
        fx_value(&mut page)? == "$5",
        format!("…over G14 reads \"$5\" (got \"{}\")", fx_value(&mut page)?),
    );
    click_js(&mut page, &cell_expression(13, 7))?;
    check(
        &mut results,
        fx_value(&mut page)? == "2026-03-04",
        format!(
            "…over H14 reads the date \"2026-03-04\" (got \"{}\")",
            fx_value(&mut page)?
        ),
    );

    // ---- a malformed formula in the CELL (3.4)
    click_js(&mut page, &cell_expression(19, 6))?;
    type_text(&mut page, "=A11+")?;
    key(&mut page, "Enter", "Enter", 13, Some("\r"))?;
    thread::sleep(Duration::from_millis(150));
    let editing = page.evaluate("(()=>{const e=document.querySelector('.dg-cell.dg-editing');return e?{n:document.querySelectorAll('.dg-cell.dg-editing').length,text:e.textContent}:{n:0,text:''}})()")?;
    check(
        &mut results,
        editing["n"] == 1 && editing["text"] == "=A11+",
        "Enter on =A11+ leaves the editor OPEN with the text in it",
    );
    check(
        &mut results,
        stored(&mut page, "G20")?.is_null(),
        "and commits nothing",
    );
    let tip = page.evaluate("(()=>{const t=document.querySelector('.dg-refuse-tip');if(!t)return null;const r=t.getBoundingClientRect();return {text:t.textContent,y:r.y,h:r.height}})()")?;
    check(
        &mut results,
        tip["y"].as_f64().unwrap_or(-1.0) > 0.0
            && tip["y"].as_f64().unwrap_or(0.0) + tip["h"].as_f64().unwrap_or(0.0) < 900.0,
        format!(
            "the reason is visible under the cell: \"{}\"",
            tip["text"].as_str().unwrap_or("NO MESSAGE")
        ),
    );
    key(&mut page, "Escape", "Escape", 27, None)?;
    thread::sleep(Duration::from_millis(100));
    let cancelled = page.evaluate("document.querySelectorAll('.dg-cell.dg-editing').length===0 && document.querySelectorAll('.dg-refuse-tip').length===0")? == true;
    check(
        &mut results,
        cancelled && stored(&mut page, "G20")?.is_null(),
        "Escape cancels: editor closed, message gone, nothing written",
    );

    // ---- …and in the formula bar
    click_js(&mut page, &cell_expression(19, 6))?;
    fill_fx(&mut page, "=SUM(")?;
    key(&mut page, "Enter", "Enter", 13, Some("\r"))?;
    thread::sleep(Duration::from_millis(100));
    let fx_refused = page.evaluate("!!document.querySelector('.dx-fx-tip')")? == true;
    check(
        &mut results,
        stored(&mut page, "G20")?.is_null() && fx_refused,
        "the formula bar refuses =SUM( too, with the reason shown",
    );
    key(&mut page, "Escape", "Escape", 27, None)?;
    check(&mut results, page.evaluate("document.querySelectorAll('.dx-fx-tip').length===0 && document.querySelector('.dx-fx-input').value===''")? == true,
        "Escape in the bar puts the cell's own contents back");
    fill_fx(&mut page, "=SUM(G13:G15)")?;
    key(&mut page, "Enter", "Enter", 13, Some("\r"))?;
    thread::sleep(Duration::from_millis(150));
    let g20 = stored(&mut page, "G20")?;
    check(
        &mut results,
        g20["f"] == "=SUM(G13:G15)" && text_at(&mut page, 19, 6)? == "15.15",
        "a formula that parses lands from the bar as before",
    );
    let errors = exceptions(&mut page);
    let egress = page.take_mock_log();
    check(
        &mut results,
        errors.is_empty() && egress.is_empty(),
        format!("no page errors or network egress ({})", errors.join(" | ")),
    );
    page.command("Page.close", json!({}))?;

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let total = results.len();
    if machine {
        println!(
            "{}",
            json!({"command":"test-dash-entryparse-browser","passed":passed,"checks":total,"failures":total-passed})
        );
    }
    println!("\n{passed}/{total} checks passed");
    if passed != total {
        return Err(invalid(format!("{} checks failed", total - passed)));
    }
    Ok(())
}
