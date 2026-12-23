// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged dash dates-and-times rig.
//! The original wrapper is pinned; real typing, paste, formula evaluation and
//! the cell format panel are exercised in New York locale over CDP.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path, thread, time::Duration};

const SOURCE: &str = "scripts/test-dash-dates-browser.mjs";
const PIN: &str = "832acab61dac4028c3aee74ff2ee0f2f0c5ed6a6a9923fd10945a099f6003386";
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
        return Err(invalid(
            "dash dates original source changed; review its complete body before updating the pin",
        ));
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
            '"' => ("\"".into(), "Quote".into(), 222),
            '*' => ("*".into(), "Digit8".into(), 56),
            '\'' => ("'".into(), "Quote".into(), 222),
            other => return Err(invalid(format!("unsupported rig character: {other:?}"))),
        };
        let modifiers = if character.is_ascii_uppercase()
            || matches!(character, ':' | '(' | ')' | '"' | '+' | '*')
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

fn cell_center(page: &mut Page, row: usize, col: usize) -> io::Result<(f64, f64)> {
    center_js(page, &cell_expression(row, col))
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
    let (x, y) = cell_center(page, row, col)?;
    click_at(page, x, y)?;
    for text in list {
        type_text(page, text)?;
        key(page, "Enter", "Enter", 13, Some("\r"))?;
    }
    thread::sleep(Duration::from_millis(250));
    Ok(())
}

pub fn handles(command: &str) -> bool {
    command == "test-dash-dates-browser"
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
    page.command("Emulation.setLocaleOverride", json!({"locale":"en-GB"}))?;
    page.command(
        "Emulation.setTimezoneOverride",
        json!({"timezoneId":"America/New_York"}),
    )?;
    page.set_mock_routes(vec![
        ("http://".into(), 200, "image/png".into(), Vec::new()),
        ("https://".into(), 200, "image/png".into(), Vec::new()),
    ])?;
    page.command("Page.navigate", json!({"url":url}))?;
    page.wait(BOOT)?;
    let mut results = Vec::new();

    click_js(
        &mut page,
        "[...document.querySelectorAll('.dx-tab')].find((e)=>e.textContent.includes('Scratch'))",
    )?;
    thread::sleep(Duration::from_millis(300));

    // ---- entry, column F from row 13
    type_down(
        &mut page,
        12,
        5,
        &[
            "2026-03-04",
            "2026-03-31",
            "2026-03-04 22:30",
            "9:05",
            "2:30 PM",
            "3/4/2026",
        ],
    )?;
    let f13 = stored(&mut page, "F13")?;
    let f15 = stored(&mut page, "F15")?;
    let f16 = stored(&mut page, "F16")?;
    let f17 = stored(&mut page, "F17")?;
    let f18 = stored(&mut page, "F18")?;
    check(
        &mut results,
        f13 == json!({"v":"2026-03-04","format":"yyyy-mm-dd"}),
        format!("2026-03-04 is a date ({f13})"),
    );
    check(
        &mut results,
        f15 == json!({"v":"2026-03-04 22:30","format":"yyyy-mm-dd hh:mm"}),
        format!("2026-03-04 22:30 is a date and time ({f15})"),
    );
    check(
        &mut results,
        f16 == json!({"v":"09:05","format":"hh:mm"}),
        format!("9:05 is a time ({f16})"),
    );
    check(
        &mut results,
        f17 == json!({"v":"14:30","format":"hh:mm"}),
        format!("2:30 PM is 14:30 ({f17})"),
    );
    check(
        &mut results,
        f18 == json!({"v":"3/4/2026"}),
        format!("3/4/2026 is still refused and kept as text ({f18})"),
    );
    let t14 = text_at(&mut page, 14, 5)?;
    let t15 = text_at(&mut page, 15, 5)?;
    check(
        &mut results,
        t14 == "2026-03-04 22:30" && t15 == "09:05",
        format!("they paint as typed, canonical ({t14}, {t15})"),
    );

    // ---- a paste goes through the same reader
    let (x, y) = cell_center(&mut page, 12, 8)?;
    click_at(&mut page, x, y)?;
    page.evaluate("(()=>{const dt=new DataTransfer();dt.setData('text/plain','Mar 4 2026\\t14:30\\n2026-03-04T09:05\\t3/4/2026');const ev=new ClipboardEvent('paste',{clipboardData:dt,bubbles:true,cancelable:true});(document.activeElement??document).dispatchEvent(ev);return true})()")?;
    thread::sleep(Duration::from_millis(250));
    let pasted = [
        stored(&mut page, "I13")?,
        stored(&mut page, "J13")?,
        stored(&mut page, "I14")?,
        stored(&mut page, "J14")?,
    ];
    check(
        &mut results,
        pasted[0] == json!({"v":"2026-03-04","format":"yyyy-mm-dd"})
            && pasted[1] == json!({"v":"14:30","format":"hh:mm"})
            && pasted[2] == json!({"v":"2026-03-04 09:05","format":"yyyy-mm-dd hh:mm"})
            && pasted[3] == json!({"v":"3/4/2026"}),
        format!(
            "a pasted block stores the same values typing does ({})",
            json!(pasted)
        ),
    );

    // ---- formulas over them, column G
    let formulas = [
        ("=F13+1", "2026-03-05"),
        ("=F14-F13", "27"),
        ("=DATE(2026,3,4)+1", "2026-03-05"),
        ("=TEXT(F13,\"dd mmm yyyy\")", "04 Mar 2026"),
        ("=TEXT(F15,\"h:mm AM/PM\")", "10:30 PM"),
        ("=(F17-F16)*24*60", "325"),
        ("=WEEKDAY(F13)", "4"),
        ("=EOMONTH(F13,0)", "2026-03-31"),
        ("=EDATE(\"2026-01-31\",1)", "2026-02-28"),
        ("=DATEDIF(F13,F14,\"D\")", "27"),
        ("=NETWORKDAYS(F13,F14)", "20"),
        ("=MAX(F13:F14)", "2026-03-31"),
    ];
    let inputs: Vec<&str> = formulas.iter().map(|(f, _)| *f).collect();
    type_down(&mut page, 12, 6, &inputs)?;
    for (index, (formula, want)) in formulas.iter().enumerate() {
        let got = text_at(&mut page, 12 + index, 6)?;
        check(
            &mut results,
            got == *want,
            format!("{formula} paints {want} (got \"{got}\")"),
        );
    }

    // ---- NOW() and TODAY(): the document's frozen instant on New York's clock
    type_down(&mut page, 25, 6, &["=NOW()", "=TODAY()"])?;
    let modified = page
        .evaluate("window.bento.doc.modified")?
        .as_str()
        .unwrap_or("")
        .to_string();
    let local = page.evaluate(&format!("(()=>{{const d=new Date({});const p=(n)=>String(n).padStart(2,'0');return `${{d.getFullYear()}}-${{p(d.getMonth()+1)}}-${{p(d.getDate())}} ${{p(d.getHours())}}:${{p(d.getMinutes())}}`}})()", json!(modified)))?
        .as_str().unwrap_or("").to_string();
    let now = text_at(&mut page, 25, 6)?;
    let today = text_at(&mut page, 26, 6)?;
    check(&mut results, !now.contains('T') && !now.contains('Z') && now.starts_with(&local),
        format!("NOW() paints the local wall clock \"{now}\" for instant {modified} (expected {local}…), never the raw UTC string"));
    check(
        &mut results,
        today == local[..10],
        format!("TODAY() paints the local date {today}"),
    );

    // ---- the format panel: Date and time, and a pattern of the author's own
    let (x, y) = cell_center(&mut page, 12, 5)?;
    click_at(&mut page, x, y)?;
    let fmt_select = "[...document.querySelectorAll('.dp-panel select')].find((e)=>!!e.querySelector('option[value=\"datetime\"]'))";
    let count = page.evaluate("[...document.querySelectorAll('.dp-panel select')].filter((e)=>!!e.querySelector('option[value=\"datetime\"]')).length")?.as_u64().unwrap_or(0);
    check(
        &mut results,
        count == 1,
        "the cell panel offers a Date and time format",
    );
    let label = page
        .evaluate(&format!(
            "{fmt_select}?.querySelector('option[value=\"datetime\"]')?.textContent ?? ''"
        ))?
        .as_str()
        .unwrap_or("")
        .to_string();
    check(
        &mut results,
        label == "Date and time",
        format!("labelled \"Date and time\" (got \"{label}\")"),
    );
    page.evaluate(&format!("(()=>{{const s={fmt_select};if(!s)return false;s.value='datetime';s.dispatchEvent(new Event('input',{{bubbles:true}}));s.dispatchEvent(new Event('change',{{bubbles:true}}));return true}})()"))?;
    thread::sleep(Duration::from_millis(200));
    let painted = text_at(&mut page, 12, 5)?;
    check(
        &mut results,
        painted == "2026-03-04 00:00",
        format!("a date under Date and time paints midnight (got \"{painted}\")"),
    );
    page.evaluate("(()=>{const s=window.bento.doc.sheets.find((x)=>x.name==='Scratch');window.bento.commit({op:'setCanvasCells',sheet:s.id,cells:{F13:{v:'2026-03-04',format:'dddd d mmmm yyyy'}}});return true})()")?;
    thread::sleep(Duration::from_millis(200));
    let custom = text_at(&mut page, 12, 5)?;
    check(
        &mut results,
        custom == "Wednesday 4 March 2026",
        format!("an author's own pattern paints, in the viewer's words (got \"{custom}\")"),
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
            json!({"command":"test-dash-dates-browser","passed":passed,"checks":total,"failures":total-passed})
        );
    }
    println!("\n{passed}/{total} checks passed");
    if passed != total {
        return Err(invalid(format!("{} checks failed", total - passed)));
    }
    Ok(())
}
