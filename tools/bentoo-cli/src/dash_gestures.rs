// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native counterpart of the packaged dash grid-gesture rig.
//! The original wrapper is pinned; header selection, sorting, rename, add a
//! column, copy marks, point mode on spreadsheets and datasets, and Escape on
//! panels are driven with trusted pointer and keyboard input in Chrome.
use crate::browser::{Browser, Page};
use regex::Regex;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::Path,
    thread,
    time::{Duration, Instant},
};

const SOURCE: &str = "scripts/test-dash-gestures-browser.mjs";
const PIN: &str = "ab9e6310f7ef591d979719895677cd27d0ba5952f068e86e94fc1faf8c4e32d2";
const SHELL: &str = "dash/dist-single/Bento_Dash.bento.html";
const BOOT: &str = ".dg-h[data-col]";
const MOD: &str = "Control";

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}

fn approve(root: &Path) -> io::Result<String> {
    let source = fs::read_to_string(root.join(SOURCE))?;
    let pin = format!(
        "{:x}",
        Sha256::digest(source.replace("\r\n", "\n").as_bytes())
    );
    if pin != PIN {
        return Err(invalid(
            "dash gestures original source changed; review its complete body before updating the pin",
        ));
    }
    let shell = root.join(SHELL).canonicalize().map_err(|_| {
        invalid("dash packaged shell is missing; build it with bentoo build --app dash")
    })?;
    Ok(reqwest::Url::from_file_path(&shell)
        .map_err(|_| invalid("invalid packaged shell path"))?
        .to_string())
}

fn check(results: &mut Vec<(bool, String)>, condition: bool, message: impl Into<String>) {
    let message = message.into();
    println!("  {}    {}", if condition { "ok" } else { "FAIL" }, message);
    results.push((condition, message));
}

fn json_text(value: &Value) -> String {
    serde_json::to_string(value).unwrap_or_default()
}

fn drain_errors(page: &mut Page, errors: &mut Vec<String>) {
    for event in page.take_events() {
        if event["method"] == "Runtime.exceptionThrown" {
            let details = &event["params"]["exceptionDetails"];
            errors.push(
                details["exception"]["description"]
                    .as_str()
                    .or_else(|| details["text"].as_str())
                    .unwrap_or("exception")
                    .to_string(),
            );
        }
    }
}

fn modifier(name: &str) -> Option<(&'static str, &'static str, u32, u32)> {
    match name {
        "Shift" => Some(("Shift", "ShiftLeft", 16, 8)),
        "Control" => Some(("Control", "ControlLeft", 17, 2)),
        "Meta" => Some(("Meta", "MetaLeft", 91, 4)),
        "Alt" => Some(("Alt", "AltLeft", 18, 1)),
        _ => None,
    }
}

fn key_event(
    page: &mut Page,
    kind: &str,
    key: &str,
    code: &str,
    vk: u32,
    modifiers: u32,
) -> io::Result<()> {
    page.command(
        "Input.dispatchKeyEvent",
        json!({"type":kind,"key":key,"code":code,"windowsVirtualKeyCode":vk,"nativeVirtualKeyCode":vk,"modifiers":modifiers}),
    )?;
    Ok(())
}

fn hold_modifiers(page: &mut Page, names: &[&str]) -> io::Result<u32> {
    let mut mask = 0u32;
    for name in names {
        let (key, code, vk, bit) =
            modifier(name).ok_or_else(|| invalid(format!("unknown modifier {name}")))?;
        mask |= bit;
        key_event(page, "rawKeyDown", key, code, vk, mask)?;
    }
    Ok(mask)
}

fn release_modifiers(page: &mut Page, names: &[&str], mut mask: u32) {
    for name in names.iter().rev() {
        if let Some((key, code, vk, bit)) = modifier(name) {
            mask &= !bit;
            let _ = key_event(page, "keyUp", key, code, vk, mask);
        }
    }
}

fn char_key(character: char) -> io::Result<(String, String, u32, u32)> {
    let value = character.to_string();
    Ok(match character {
        'a'..='z' => (
            value,
            format!("Key{}", character.to_ascii_uppercase()),
            u32::from(character) - u32::from('a') + 65,
            0,
        ),
        'A'..='Z' => (
            value,
            format!("Key{character}"),
            u32::from(character) - u32::from('A') + 65,
            8,
        ),
        '0'..='9' => (value, format!("Digit{character}"), u32::from(character), 0),
        ' ' => (" ".into(), "Space".into(), 32, 0),
        '=' => ("=".into(), "Equal".into(), 187, 0),
        '+' => ("+".into(), "Equal".into(), 187, 8),
        '-' => ("-".into(), "Minus".into(), 189, 0),
        ':' => (":".into(), "Semicolon".into(), 186, 8),
        ',' => (",".into(), "Comma".into(), 188, 0),
        '.' => (".".into(), "Period".into(), 190, 0),
        '/' => ("/".into(), "Slash".into(), 191, 0),
        '(' => ("(".into(), "Digit9".into(), 57, 8),
        ')' => (")".into(), "Digit0".into(), 48, 8),
        '$' => ("$".into(), "Digit4".into(), 52, 8),
        '%' => ("%".into(), "Digit5".into(), 53, 8),
        '"' => ("\"".into(), "Quote".into(), 222, 8),
        '\'' => ("'".into(), "Quote".into(), 222, 0),
        '*' => ("*".into(), "Digit8".into(), 56, 8),
        other => return Err(invalid(format!("unsupported rig character: {other:?}"))),
    })
}

fn type_text(page: &mut Page, text: &str) -> io::Result<()> {
    for character in text.chars() {
        let (key, code, vk, modifiers) = char_key(character)?;
        let text = character.to_string();
        page.command(
            "Input.dispatchKeyEvent",
            json!({
                "type":"keyDown","key":key,"code":code,
                "windowsVirtualKeyCode":vk,"nativeVirtualKeyCode":vk,"modifiers":modifiers,
                "text":text,"unmodifiedText":text
            }),
        )?;
        page.command(
            "Input.dispatchKeyEvent",
            json!({
                "type":"keyUp","key":key,"code":code,
                "windowsVirtualKeyCode":vk,"nativeVirtualKeyCode":vk,"modifiers":0
            }),
        )?;
    }
    Ok(())
}

fn named_key(name: &str) -> Option<(&'static str, &'static str, u32)> {
    match name {
        "Enter" => Some(("Enter", "Enter", 13)),
        "Escape" => Some(("Escape", "Escape", 27)),
        "ArrowDown" => Some(("ArrowDown", "ArrowDown", 40)),
        "ArrowRight" => Some(("ArrowRight", "ArrowRight", 39)),
        "ArrowLeft" => Some(("ArrowLeft", "ArrowLeft", 37)),
        "ArrowUp" => Some(("ArrowUp", "ArrowUp", 38)),
        "Tab" => Some(("Tab", "Tab", 9)),
        _ => None,
    }
}

fn press(page: &mut Page, combo: &str) -> io::Result<()> {
    let parts: Vec<&str> = combo.split('+').collect();
    let (main, mods) = parts.split_last().unwrap();
    let mods: Vec<&str> = mods
        .iter()
        .map(|m| if *m == "ControlOrMeta" { MOD } else { *m })
        .collect();
    let mask = hold_modifiers(page, &mods)?;
    if let Some((key, code, vk)) = named_key(main) {
        key_event(page, "rawKeyDown", key, code, vk, mask)?;
        key_event(page, "keyUp", key, code, vk, mask)?;
    } else {
        let character = main
            .chars()
            .next()
            .ok_or_else(|| invalid("empty key"))?;
        let (key, code, vk, char_mods) = char_key(character)?;
        let full = mask | char_mods;
        key_event(page, "keyDown", &key, &code, vk, full)?;
        key_event(page, "keyUp", &key, &code, vk, full)?;
    }
    release_modifiers(page, &mods, mask);
    Ok(())
}

fn point_of(page: &mut Page, selector: &str) -> io::Result<Option<(f64, f64)>> {
    let point = page.evaluate(&format!(
        "(()=>{{const e=document.querySelector({s});if(!e)return null;const r=e.getBoundingClientRect();if(!r.width||!r.height)return null;e.scrollIntoView({{block:'nearest',inline:'nearest'}});const q=e.getBoundingClientRect();return {{x:q.x+q.width/2,y:q.y+q.height/2}}}})()",
        s = json!(selector)
    ))?;
    if let (Some(x), Some(y)) = (point["x"].as_f64(), point["y"].as_f64()) {
        Ok(Some((x, y)))
    } else {
        Ok(None)
    }
}

fn center(page: &mut Page, selector: &str) -> io::Result<(f64, f64)> {
    point_of(page, selector)?
        .ok_or_else(|| invalid(format!("no box for {selector}")))
}

#[allow(clippy::too_many_arguments)]
fn mouse_event(
    page: &mut Page,
    kind: &str,
    x: f64,
    y: f64,
    button: &str,
    buttons: i32,
    click_count: i32,
    modifiers: u32,
) -> io::Result<()> {
    page.command(
        "Input.dispatchMouseEvent",
        json!({"type":kind,"x":x,"y":y,"button":button,"buttons":buttons,"clickCount":click_count,"modifiers":modifiers,"pointerType":"mouse"}),
    )?;
    Ok(())
}

fn click(
    page: &mut Page,
    selector: &str,
    button: &str,
    click_count: i32,
    modifiers: &[&str],
) -> io::Result<()> {
    let (x, y) = center(page, selector)?;
    let mask = hold_modifiers(page, modifiers)?;
    mouse_event(page, "mouseMoved", x, y, "none", 0, 0, mask)?;
    let pressed = if button == "right" { 2 } else { 1 };
    for n in 1..=click_count {
        let count = if click_count > 1 { n } else { 1 };
        mouse_event(page, "mousePressed", x, y, button, pressed, count, mask)?;
        mouse_event(page, "mouseReleased", x, y, button, 0, count, mask)?;
    }
    release_modifiers(page, modifiers, mask);
    thread::sleep(Duration::from_millis(60));
    Ok(())
}

fn dblclick(page: &mut Page, selector: &str) -> io::Result<()> {
    let (x, y) = center(page, selector)?;
    mouse_event(page, "mouseMoved", x, y, "none", 0, 0, 0)?;
    mouse_event(page, "mousePressed", x, y, "left", 1, 1, 0)?;
    mouse_event(page, "mouseReleased", x, y, "left", 0, 1, 0)?;
    mouse_event(page, "mousePressed", x, y, "left", 1, 2, 0)?;
    mouse_event(page, "mouseReleased", x, y, "left", 0, 2, 0)?;
    thread::sleep(Duration::from_millis(80));
    Ok(())
}

fn drag(page: &mut Page, from: (f64, f64), to: (f64, f64), steps: u32) -> io::Result<()> {
    mouse_event(page, "mouseMoved", from.0, from.1, "none", 0, 0, 0)?;
    mouse_event(page, "mousePressed", from.0, from.1, "left", 1, 1, 0)?;
    for step in 1..=steps {
        let t = f64::from(step) / f64::from(steps);
        let x = from.0 + (to.0 - from.0) * t;
        let y = from.1 + (to.1 - from.1) * t;
        mouse_event(page, "mouseMoved", x, y, "left", 1, 0, 0)?;
    }
    mouse_event(page, "mouseReleased", to.0, to.1, "left", 0, 1, 0)?;
    Ok(())
}

fn cell_sel(row: usize, col: usize) -> String {
    format!(".dg-sizer .dg-row[data-row=\"{row}\"] .dg-cell[data-ci=\"{col}\"]")
}

fn wait_selector(page: &mut Page, selector: &str) -> io::Result<()> {
    let until = Instant::now() + Duration::from_secs(10);
    loop {
        if page.evaluate(&format!(
            "!!document.querySelector({})",
            json!(selector)
        ))? == true
        {
            return Ok(());
        }
        if Instant::now() >= until {
            return Err(invalid(format!("timed out waiting for {selector}")));
        }
        thread::sleep(Duration::from_millis(60));
    }
}

fn fresh(browser: &Browser, shell: &str) -> io::Result<Page> {
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Page.bringToFront", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    let _ = page.command(
        "Browser.grantPermissions",
        json!({"permissions":["clipboardReadWrite","clipboardSanitizedWrite"]}),
    );
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1440,"height":900,"deviceScaleFactor":1,"mobile":false,"screenWidth":1440,"screenHeight":900}),
    )?;
    page.command("Page.navigate", json!({"url":shell}))?;
    wait_selector(&mut page, BOOT)?;
    thread::sleep(Duration::from_millis(300));
    Ok(page)
}

fn close_page(page: &mut Page, errors: &mut Vec<String>) {
    drain_errors(page, errors);
    let _ = page.command("Page.close", json!({}));
}

fn has(page: &mut Page, selector: &str) -> io::Result<bool> {
    Ok(page
        .evaluate(&format!("document.querySelector({})!==null", json!(selector)))?
        .as_bool()
        == Some(true))
}

fn text_at(page: &mut Page, selector: &str) -> io::Result<String> {
    let value = page.evaluate(&format!(
        "document.querySelector({})?.textContent ?? null",
        json!(selector)
    ))?;
    Ok(value.as_str().unwrap_or("").to_string())
}

fn sorted(page: &mut Page) -> io::Result<Vec<String>> {
    let value = page.evaluate(
        "[...document.querySelectorAll('.dg-h[data-col]')].map((e)=>e.getAttribute('aria-sort'))",
    )?;
    Ok(value
        .as_array()
        .into_iter()
        .flatten()
        .map(|v| v.as_str().unwrap_or("none").to_string())
        .collect())
}

fn on_cols(page: &mut Page) -> io::Result<Vec<i64>> {
    let value = page.evaluate(
        "[...document.querySelectorAll('.dg-h.dg-h-on')].map((e)=>Number(e.dataset.ci))",
    )?;
    Ok(value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| v.as_i64())
        .collect())
}

fn col_of(page: &mut Page, name: &str) -> io::Result<String> {
    Ok(page
        .evaluate(&format!(
            "window.bento.doc.sheets[0].columns.find((c)=>c.name==={})?.id ?? ''",
            json!(name)
        ))?
        .as_str()
        .unwrap_or("")
        .to_string())
}

fn editor_text(page: &mut Page) -> io::Result<Option<String>> {
    let value = page.evaluate("document.querySelector('.dg-editing')?.textContent ?? null")?;
    Ok(value.as_str().map(str::to_string))
}

fn sel_rows(page: &mut Page, ci: usize) -> io::Result<usize> {
    Ok(page
        .evaluate(&format!(
            "[...document.querySelectorAll('.dg-sizer .dg-row[data-rid] .dg-cell[data-ci=\"{ci}\"]')].filter((e)=>e.classList.contains('dg-sel')).length"
        ))?
        .as_u64()
        .unwrap_or(0) as usize)
}

fn data_rows(page: &mut Page) -> io::Result<usize> {
    Ok(page
        .evaluate("document.querySelectorAll('.dg-sizer .dg-row[data-rid]').length")?
        .as_u64()
        .unwrap_or(0) as usize)
}

fn cursor_text(page: &mut Page) -> io::Result<Option<String>> {
    let value = page.evaluate("document.querySelector('.dg-sizer .dg-cursor')?.textContent ?? null")?;
    Ok(value.as_str().map(str::to_string))
}

fn names(page: &mut Page) -> io::Result<Vec<String>> {
    let value = page.evaluate("window.bento.doc.sheets[0].columns.map((c)=>c.name)")?;
    Ok(value
        .as_array()
        .into_iter()
        .flatten()
        .map(|v| v.as_str().unwrap_or("").to_string())
        .collect())
}

fn box_of(page: &mut Page, selector: &str) -> io::Result<Option<Value>> {
    let value = page.evaluate(&format!(
        "(()=>{{const e=document.querySelector({s});if(!e)return null;const r=e.getBoundingClientRect();return {{x:r.x,y:r.y,width:r.width,height:r.height}}}})()",
        s = json!(selector)
    ))?;
    Ok(value.is_object().then_some(value))
}

pub fn handles(command: &str) -> bool {
    command == "test-dash-gestures-browser"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(invalid(format!("unexpected argument: {other}"))),
        }
    }
    let shell = approve(root)?;
    let browser = Browser::launch()?;
    let mut results = vec![];
    let mut errors: Vec<String> = vec![];

    // 1 - header click selects, never sorts
    println!("header click");
    {
        let mut page = fresh(&browser, &shell)?;
        let rows = data_rows(&mut page)?;
        check(
            &mut results,
            sorted(&mut page)?.iter().all(|s| s == "none"),
            "control: nothing is sorted at boot",
        );
        click(&mut page, ".dg-h[data-ci=\"1\"] .dg-name", "left", 1, &[])?;
        check(
            &mut results,
            sorted(&mut page)?.iter().all(|s| s == "none"),
            "clicking the Owner name does not sort",
        );
        let a11y = page
            .evaluate("document.querySelector('.dg-a11y')?.textContent ?? ''")?
            .as_str()
            .unwrap_or("")
            .to_string();
        check(
            &mut results,
            !a11y.contains("Sorted"),
            "the view status says nothing about a sort",
        );
        let cols = on_cols(&mut page)?;
        check(
            &mut results,
            cols == vec![1],
            format!("the click selects column B (lit: {})", json_text(&json!(cols))),
        );
        check(
            &mut results,
            sel_rows(&mut page, 1)? == rows,
            format!("every row of column B is selected ({}/{rows})", sel_rows(&mut page, 1)?),
        );
        click(
            &mut page,
            ".dg-h[data-ci=\"2\"] .dg-letter",
            "left",
            1,
            &["Shift"],
        )?;
        let cols = on_cols(&mut page)?;
        check(
            &mut results,
            cols == vec![1, 2],
            format!("shift-click extends to B:C ({})", json_text(&json!(cols))),
        );
        click(&mut page, ".dg-h[data-ci=\"4\"]", "left", 1, &[MOD])?;
        let lit = on_cols(&mut page)?;
        check(
            &mut results,
            lit.contains(&4) && lit.contains(&1) && !lit.contains(&3),
            format!(
                "⌘-click adds column E without D ({})",
                json_text(&json!(lit))
            ),
        );
        check(
            &mut results,
            sel_rows(&mut page, 4)? == rows && sel_rows(&mut page, 3)? == 0,
            "E is wholly selected, D not at all",
        );
        click(&mut page, ".dg-h[data-ci=\"2\"] .dg-name", "right", 1, &[])?;
        check(
            &mut results,
            has(&mut page, ".dx-pop")?,
            "control: right-click opened the column menu",
        );
        check(
            &mut results,
            sorted(&mut page)?.iter().all(|s| s == "none"),
            "right-click does not sort",
        );
        press(&mut page, "Escape")?;
        dblclick(&mut page, ".dg-h[data-ci=\"1\"] .dg-name")?;
        check(
            &mut results,
            sorted(&mut page)?.iter().all(|s| s == "none"),
            "double-click does not sort",
        );
        check(
            &mut results,
            has(&mut page, ".dg-h .dg-rename")?,
            "double-click opens an in-place name field",
        );
        press(&mut page, "Control+a")?;
        type_text(&mut page, "Seller")?;
        press(&mut page, "Enter")?;
        thread::sleep(Duration::from_millis(80));
        let cols = names(&mut page)?;
        check(
            &mut results,
            cols.get(1).map(String::as_str) == Some("Seller"),
            format!("Enter commits the new name ({})", cols.get(1).cloned().unwrap_or_default()),
        );
        check(
            &mut results,
            text_at(&mut page, ".dg-h[data-ci=\"1\"] .dg-name")?.trim() == "Seller",
            "the header shows it",
        );
        page.evaluate("window.bento.undo()")?;
        thread::sleep(Duration::from_millis(60));
        check(
            &mut results,
            names(&mut page)?.get(1).map(String::as_str) == Some("Owner"),
            "ONE undo puts the old name back",
        );
        dblclick(&mut page, ".dg-h[data-ci=\"1\"] .dg-name")?;
        type_text(&mut page, "Nope")?;
        press(&mut page, "Escape")?;
        thread::sleep(Duration::from_millis(60));
        check(
            &mut results,
            names(&mut page)?.get(1).map(String::as_str) == Some("Owner")
                && !has(&mut page, ".dg-rename")?,
            "Escape cancels the rename",
        );
        click(&mut page, ".dx-tab[data-sheet=\"sheet-scratch\"]", "left", 1, &[])?;
        wait_selector(&mut page, ".dg-canvas .dg-h.dg-ch")?;
        click(&mut page, ".dg-ch[data-ci=\"2\"]", "left", 1, &[])?;
        let cols = on_cols(&mut page)?;
        check(
            &mut results,
            cols == vec![2],
            format!("spreadsheet: clicking C selects column C ({})", json_text(&json!(cols))),
        );
        click(&mut page, ".dg-ch[data-ci=\"4\"]", "left", 1, &["Shift"])?;
        let cols = on_cols(&mut page)?;
        check(
            &mut results,
            cols == vec![2, 3, 4],
            format!(
                "spreadsheet: shift-click extends to C:E ({})",
                json_text(&json!(cols))
            ),
        );
        close_page(&mut page, &mut errors);
    }

    // 2 - sorting from the menu and selection following the row
    println!("sort from the menu");
    {
        let mut page = fresh(&browser, &shell)?;
        click(&mut page, &cell_sel(3, 3), "left", 1, &[])?;
        let before = cursor_text(&mut page)?.unwrap_or_default();
        let owner_id = col_of(&mut page, "Owner")?;
        click(
            &mut page,
            &format!(".dg-filter[data-filter=\"{owner_id}\"]"),
            "left",
            1,
            &[],
        )?;
        click(&mut page, ".dx-pop button[data-a=\"asc\"]", "left", 1, &[])?;
        press(&mut page, "Escape")?;
        thread::sleep(Duration::from_millis(80));
        let sorts = sorted(&mut page)?;
        check(
            &mut results,
            sorts.get(1).map(String::as_str) == Some("ascending"),
            "Sort A → Z in the ▾ menu sorts the column",
        );
        let at3 = text_at(&mut page, &cell_sel(3, 3))?;
        check(
            &mut results,
            at3 != before,
            format!("control: the sort moved a different record onto row 4 ({at3} ≠ {before})"),
        );
        let cursor = cursor_text(&mut page)?.unwrap_or_default();
        check(
            &mut results,
            cursor == before,
            format!("the selected cell followed its row ({cursor} = {before})"),
        );
        click(&mut page, ".dg-h[data-ci=\"0\"]", "left", 1, &[])?;
        let value_id = col_of(&mut page, "Value")?;
        click(
            &mut page,
            &format!(".dg-filter[data-filter=\"{value_id}\"]"),
            "left",
            1,
            &[],
        )?;
        click(&mut page, ".dx-pop button[data-a=\"desc\"]", "left", 1, &[])?;
        press(&mut page, "Escape")?;
        thread::sleep(Duration::from_millis(80));
        let cols = on_cols(&mut page)?;
        check(
            &mut results,
            cols == vec![0] && sel_rows(&mut page, 0)? == data_rows(&mut page)?,
            "a selected column stays selected through a sort",
        );
        close_page(&mut page, &mut errors);
    }

    // 3 - add a column with its type; the type chip is readable
    println!("add column + type chip");
    {
        let mut page = fresh(&browser, &shell)?;
        let chip = page.evaluate(
            r#"[...document.querySelectorAll('.dg-h[data-col]')].map((h)=>{
              const t=h.querySelector('.dg-type');const l=h.querySelector('.dg-letter');
              const a=t.getBoundingClientRect();const b=l.getBoundingClientRect();const s=getComputedStyle(t);
              return {size:parseFloat(s.fontSize),op:parseFloat(s.opacity),gap:a.left-b.right,clipped:t.scrollWidth>t.clientWidth+0.5,text:t.textContent}})"#,
        )?;
        let chip = chip.as_array().cloned().unwrap_or_default();
        check(
            &mut results,
            chip.len() == 7,
            "control: seven type chips measured",
        );
        let sizes: Vec<String> = {
            let mut set: Vec<i64> = chip
                .iter()
                .filter_map(|c| c["size"].as_f64().map(|v| v.round() as i64))
                .collect();
            set.sort_unstable();
            set.dedup();
            set.into_iter().map(|v| v.to_string()).collect()
        };
        check(
            &mut results,
            chip.iter().all(|c| c["size"].as_f64().unwrap_or(0.0) >= 11.0),
            format!("every type chip is at least 11px ({})", sizes.join(",")),
        );
        check(
            &mut results,
            chip.iter().all(|c| c["op"].as_f64().unwrap_or(0.0) >= 0.99),
            "at full opacity",
        );
        let min_gap = chip
            .iter()
            .filter_map(|c| c["gap"].as_f64())
            .fold(f64::INFINITY, f64::min);
        check(
            &mut results,
            chip.iter().all(|c| c["gap"].as_f64().unwrap_or(-1.0) >= 4.0),
            format!("none comes within 4px of its letter (min {min_gap:.1})"),
        );
        let clipped: Vec<String> = chip
            .iter()
            .filter(|c| c["clipped"].as_bool() == Some(true))
            .map(|c| c["text"].as_str().unwrap_or("").to_string())
            .collect();
        check(
            &mut results,
            clipped.is_empty(),
            format!(
                "none is truncated in English ({})",
                if clipped.is_empty() {
                    "none".into()
                } else {
                    clipped.join(", ")
                }
            ),
        );
        click(&mut page, ".dg-add-col", "left", 1, &[])?;
        wait_selector(&mut page, ".dx-ask")?;
        let has_select = has(&mut page, ".dx-ask select")?;
        check(
            &mut results,
            has_select,
            "the New column dialog has a type picker",
        );
        if has_select {
            let opts = page.evaluate(
                "[...document.querySelectorAll('.dx-ask select option')].map((o)=>o.value)",
            )?;
            let opts: Vec<String> = opts
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect();
            check(
                &mut results,
                opts.len() == 7 && opts.iter().any(|o| o == "money") && opts.iter().any(|o| o == "date"),
                format!("it offers every column type ({})", opts.join(",")),
            );
            page.evaluate(
                r#"(()=>{const i=document.querySelector('.dx-ask input.dx-ask-in');const set=Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set;set.call(i,'Budget');i.dispatchEvent(new Event('input',{bubbles:true}));return true})()"#,
            )?;
            page.evaluate(
                r#"(()=>{const s=document.querySelector('.dx-ask select');s.value='money';s.dispatchEvent(new Event('change',{bubbles:true}));return true})()"#,
            )?;
            click(&mut page, ".dx-ask-go", "left", 1, &[])?;
            thread::sleep(Duration::from_millis(80));
            let col = page.evaluate("window.bento.doc.sheets[0].columns.at(-1)")?;
            check(
                &mut results,
                col["name"].as_str() == Some("Budget") && col["type"].as_str() == Some("money"),
                format!(
                    "the new column is created with the chosen type ({}:{})",
                    col["name"].as_str().unwrap_or(""),
                    col["type"].as_str().unwrap_or("")
                ),
            );
        }
        close_page(&mut page, &mut errors);
    }

    // 4 - copy marks
    println!("copy marks");
    {
        let mut page = fresh(&browser, &shell)?;
        click(&mut page, &cell_sel(1, 0), "left", 1, &[])?;
        click(&mut page, &cell_sel(2, 1), "left", 1, &["Shift"])?;
        check(
            &mut results,
            !has(&mut page, ".dg-ants")?,
            "control: no ants before copying",
        );
        press(&mut page, "Control+c")?;
        thread::sleep(Duration::from_millis(60));
        let ants = has(&mut page, ".dg-ants")?;
        check(&mut results, ants, "⌘C draws the marching ants");
        if ants {
            let a = box_of(&mut page, ".dg-ants")?
                .ok_or_else(|| invalid("missing .dg-ants box"))?;
            let o = box_of(&mut page, ".dg-outline")?
                .ok_or_else(|| invalid("missing .dg-outline box"))?;
            let close = |key: &str, tol: f64| {
                (a[key].as_f64().unwrap_or(0.0) - o[key].as_f64().unwrap_or(0.0)).abs() <= tol
            };
            check(
                &mut results,
                close("x", 2.0) && close("width", 3.0) && close("height", 3.0),
                format!(
                    "over exactly the copied range ({}×{} vs {}×{})",
                    a["width"].as_f64().unwrap_or(0.0).round(),
                    a["height"].as_f64().unwrap_or(0.0).round(),
                    o["width"].as_f64().unwrap_or(0.0).round(),
                    o["height"].as_f64().unwrap_or(0.0).round()
                ),
            );
        }
        click(&mut page, &cell_sel(5, 2), "left", 1, &[])?;
        check(
            &mut results,
            has(&mut page, ".dg-ants")?,
            "moving the selection keeps them",
        );
        press(&mut page, "Escape")?;
        check(
            &mut results,
            !has(&mut page, ".dg-ants")?,
            "Escape clears them",
        );
        click(&mut page, &cell_sel(1, 0), "left", 1, &[])?;
        press(&mut page, "Control+c")?;
        click(&mut page, &cell_sel(6, 1), "left", 1, &[])?;
        type_text(&mut page, "Late")?;
        press(&mut page, "Enter")?;
        thread::sleep(Duration::from_millis(60));
        check(
            &mut results,
            text_at(&mut page, &cell_sel(6, 1))? == "Late",
            "control: the edit was written",
        );
        check(
            &mut results,
            !has(&mut page, ".dg-ants")?,
            "the next edit clears them",
        );
        click(&mut page, &cell_sel(1, 0), "left", 1, &[])?;
        press(&mut page, "Control+c")?;
        check(
            &mut results,
            has(&mut page, ".dg-ants")?,
            "control: copied again",
        );
        click(&mut page, &cell_sel(7, 2), "left", 1, &[])?;
        page.evaluate(
            r#"(()=>{const dt=new DataTransfer();dt.setData('text/plain','South');(document.activeElement??document.body).dispatchEvent(new ClipboardEvent('paste',{clipboardData:dt,bubbles:true}));return true})()"#,
        )?;
        thread::sleep(Duration::from_millis(60));
        let pasted = text_at(&mut page, &cell_sel(7, 2))?;
        check(
            &mut results,
            pasted.starts_with("South"),
            format!("control: the paste landed ({pasted})"),
        );
        check(
            &mut results,
            !has(&mut page, ".dg-ants")?,
            "a paste clears them",
        );
        click(&mut page, &cell_sel(2, 0), "left", 1, &[])?;
        press(&mut page, "Control+x")?;
        thread::sleep(Duration::from_millis(60));
        check(
            &mut results,
            has(&mut page, ".dg-ants")?,
            "⌘X draws them too (after the cut has cleared the cell)",
        );
        close_page(&mut page, &mut errors);
    }

    // 5 - point mode
    println!("point mode");
    {
        let mut page = fresh(&browser, &shell)?;
        click(&mut page, ".dx-tab[data-sheet=\"sheet-scratch\"]", "left", 1, &[])?;
        wait_selector(&mut page, ".dg-canvas .dg-sizer .dg-row")?;
        click(&mut page, &cell_sel(2, 2), "left", 1, &[])?;
        for n in ["1", "2", "3"] {
            type_text(&mut page, n)?;
            press(&mut page, "Enter")?;
            thread::sleep(Duration::from_millis(30));
        }
        let scratch = |page: &mut Page| -> io::Result<Value> {
            page.evaluate("window.bento.doc.sheets.find((s)=>s.id==='sheet-scratch').cells")
        };
        click(&mut page, &cell_sel(0, 0), "left", 1, &[])?;
        type_text(&mut page, "=SUM(")?;
        click(&mut page, &cell_sel(2, 2), "left", 1, &[])?;
        check(
            &mut results,
            editor_text(&mut page)?.as_deref() == Some("=SUM(C3"),
            format!(
                "clicking C3 inserts its address ({})",
                editor_text(&mut page)?.unwrap_or_default()
            ),
        );
        check(
            &mut results,
            has(&mut page, ".dg-point")?,
            "and highlights it",
        );
        click(&mut page, &cell_sel(4, 2), "left", 1, &["Shift"])?;
        check(
            &mut results,
            editor_text(&mut page)?.as_deref() == Some("=SUM(C3:C5"),
            format!(
                "shift-click makes it a range ({})",
                editor_text(&mut page)?.unwrap_or_default()
            ),
        );
        if has(&mut page, ".dg-point")? {
            let h = box_of(&mut page, ".dg-point")?
                .ok_or_else(|| invalid("missing .dg-point box"))?;
            let top = box_of(&mut page, &cell_sel(2, 2))?
                .ok_or_else(|| invalid("missing C3 box"))?;
            let ok = (h["y"].as_f64().unwrap_or(0.0) - top["y"].as_f64().unwrap_or(0.0)).abs() <= 3.0
                && h["height"].as_f64().unwrap_or(0.0) >= top["height"].as_f64().unwrap_or(0.0) * 3.0 - 4.0;
            check(
                &mut results,
                ok,
                format!(
                    "the highlight covers C3:C5 ({:.0}px tall)",
                    h["height"].as_f64().unwrap_or(0.0)
                ),
            );
        }
        type_text(&mut page, ")")?;
        press(&mut page, "Enter")?;
        thread::sleep(Duration::from_millis(80));
        let cells = scratch(&mut page)?;
        let committed = cells["0,0"]["f"].as_str() == Some("=SUM(C3:C5)")
            || cells
                .as_object()
                .into_iter()
                .flatten()
                .any(|(_, cell)| cell["f"].as_str() == Some("=SUM(C3:C5)"));
        check(&mut results, committed, "Enter commits =SUM(C3:C5)");
        let six = text_at(&mut page, &cell_sel(0, 0))?;
        check(
            &mut results,
            six == "6",
            format!("which computes 6 ({six})"),
        );
        click(&mut page, &cell_sel(0, 1), "left", 1, &[])?;
        type_text(&mut page, "=")?;
        press(&mut page, "ArrowDown")?;
        check(
            &mut results,
            editor_text(&mut page)?.as_deref() == Some("=B2"),
            format!(
                "an arrow points at the cell below ({})",
                editor_text(&mut page)?.unwrap_or_default()
            ),
        );
        press(&mut page, "ArrowRight")?;
        check(
            &mut results,
            editor_text(&mut page)?.as_deref() == Some("=C2"),
            format!(
                "a second arrow MOVES the reference rather than adding one ({})",
                editor_text(&mut page)?.unwrap_or_default()
            ),
        );
        press(&mut page, "Shift+ArrowDown")?;
        press(&mut page, "Shift+ArrowDown")?;
        check(
            &mut results,
            editor_text(&mut page)?.as_deref() == Some("=C2:C4"),
            format!(
                "shift+arrow extends it ({})",
                editor_text(&mut page)?.unwrap_or_default()
            ),
        );
        type_text(&mut page, "*2")?;
        press(&mut page, "ArrowLeft")?;
        check(
            &mut results,
            editor_text(&mut page)?.as_deref() == Some("=C2:C4*2"),
            format!(
                "after an operand an arrow is just the caret again ({})",
                editor_text(&mut page)?.unwrap_or_default()
            ),
        );
        press(&mut page, "Escape")?;
        click(&mut page, &cell_sel(1, 4), "left", 1, &[])?;
        type_text(&mut page, "=")?;
        let a = center(&mut page, &cell_sel(2, 2))?;
        let b = center(&mut page, &cell_sel(4, 3))?;
        drag(&mut page, a, b, 6)?;
        check(
            &mut results,
            editor_text(&mut page)?.as_deref() == Some("=C3:D5"),
            format!(
                "a drag points at a range ({})",
                editor_text(&mut page)?.unwrap_or_default()
            ),
        );
        press(&mut page, "Escape")?;
        click(&mut page, &cell_sel(6, 0), "left", 1, &[])?;
        type_text(&mut page, "=C3")?;
        click(&mut page, &cell_sel(8, 3), "left", 1, &[])?;
        check(
            &mut results,
            editor_text(&mut page)?.is_none(),
            "control: after an operand, a click commits the edit",
        );
        let cells = scratch(&mut page)?;
        let wrote = cells
            .as_object()
            .into_iter()
            .flatten()
            .any(|(_, cell)| cell["f"].as_str() == Some("=C3"));
        check(&mut results, wrote, "control: and =C3 was written");
        click(&mut page, &cell_sel(7, 0), "left", 1, &[])?;
        type_text(&mut page, "=")?;
        click(&mut page, ".dx-tab[data-sheet=\"sheet-pipeline\"]", "left", 1, &[])?;
        let active = page
            .evaluate("document.querySelector('.dx-tab.active')?.dataset.sheet ?? null")?;
        check(
            &mut results,
            active.as_str() == Some("sheet-scratch"),
            "clicking the Pipeline tab does not leave the sheet",
        );
        check(
            &mut results,
            editor_text(&mut page)?.as_deref() == Some("=Pipeline!A1"),
            format!(
                "it inserts Pipeline!A1 ({})",
                editor_text(&mut page)?.unwrap_or_default()
            ),
        );
        for _ in 0..3 {
            press(&mut page, "ArrowRight")?;
        }
        press(&mut page, "ArrowDown")?;
        check(
            &mut results,
            editor_text(&mut page)?.as_deref() == Some("=Pipeline!D2"),
            format!(
                "arrows walk the other sheet ({})",
                editor_text(&mut page)?.unwrap_or_default()
            ),
        );
        press(&mut page, "Enter")?;
        thread::sleep(Duration::from_millis(80));
        let value = text_at(&mut page, &cell_sel(7, 0))?;
        let money = Regex::new(r"8,?200").map_err(invalid)?;
        check(
            &mut results,
            money.is_match(&value),
            format!("=Pipeline!D2 computes £8,200's value ({value})"),
        );
        close_page(&mut page, &mut errors);
    }

    println!("point mode on a dataset");
    {
        let mut page = fresh(&browser, &shell)?;
        let stage = col_of(&mut page, "Stage")?;
        let over = |page: &mut Page| -> io::Result<Vec<String>> {
            let value = page.evaluate(&format!(
                "Object.entries(window.bento.doc.sheets[0].cells ?? {{}}).filter(([k,v])=>k.startsWith({})&&v?.f).map(([,v])=>v.f)",
                json!(format!("{stage}:"))
            ))?;
            Ok(value
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect())
        };
        click(&mut page, &cell_sel(0, 2), "left", 1, &[])?;
        type_text(&mut page, "=")?;
        click(&mut page, &cell_sel(1, 3), "left", 1, &[])?;
        check(
            &mut results,
            editor_text(&mut page)?.as_deref() == Some("=D2"),
            format!(
                "a dataset cell points too ({})",
                editor_text(&mut page)?.unwrap_or_default()
            ),
        );
        press(&mut page, "Enter")?;
        thread::sleep(Duration::from_millis(80));
        check(
            &mut results,
            over(&mut page)?.iter().any(|f| f == "=D2"),
            "Enter writes the per-cell formula =D2",
        );
        let value_id = col_of(&mut page, "Value")?;
        click(
            &mut page,
            &format!(".dg-filter[data-filter=\"{value_id}\"]"),
            "left",
            1,
            &[],
        )?;
        click(&mut page, ".dx-pop button[data-a=\"desc\"]", "left", 1, &[])?;
        press(&mut page, "Escape")?;
        thread::sleep(Duration::from_millis(80));
        let top = text_at(&mut page, &cell_sel(0, 3))?;
        let money = Regex::new(r"22,750").map_err(invalid)?;
        check(
            &mut results,
            money.is_match(&top),
            "control: £22,750 is on top after the sort",
        );
        click(&mut page, &cell_sel(2, 2), "left", 1, &[])?;
        type_text(&mut page, "=")?;
        click(&mut page, &cell_sel(0, 3), "left", 1, &[])?;
        check(
            &mut results,
            editor_text(&mut page)?.as_deref() == Some("=D6"),
            format!(
                "pointing in a sorted view writes the FILE's row ({})",
                editor_text(&mut page)?.unwrap_or_default()
            ),
        );
        press(&mut page, "Escape")?;
        close_page(&mut page, &mut errors);
    }

    // 6 - Escape closes Story, not a pivot sheet
    println!("Escape closes panels");
    {
        let mut page = fresh(&browser, &shell)?;
        click(&mut page, &cell_sel(1, 1), "left", 1, &[])?;
        click(&mut page, "[data-act=\"story\"]", "left", 1, &[])?;
        check(
            &mut results,
            has(&mut page, ".ds-editor")?,
            "control: the Story panel opened",
        );
        press(&mut page, "Control+c")?;
        press(&mut page, "Escape")?;
        check(
            &mut results,
            !has(&mut page, ".dg-ants")? && has(&mut page, ".ds-editor")?,
            "one Escape closes one thing: the copy marks first",
        );
        press(&mut page, "Escape")?;
        check(
            &mut results,
            !has(&mut page, ".ds-editor")?,
            "Escape closes the Story panel",
        );
        if has(&mut page, ".ds-editor")? {
            let _ = click(&mut page, ".ds-editor", "left", 1, &[]);
        }
        let pivot_up = |page: &mut Page| -> io::Result<bool> {
            Ok(page
                .evaluate(
                    r#"(()=>{const el=document.querySelector('.dx-pivotview');if(!el)return false;const r=el.getBoundingClientRect();return r.width>0&&r.height>0&&getComputedStyle(el).display!=='none'})()"#,
                )?
                .as_bool()
                == Some(true))
        };
        click(&mut page, "[data-act=\"pivot\"]", "left", 1, &[])?;
        thread::sleep(Duration::from_millis(150));
        click(&mut page, ".dx-tab:not(.active)", "left", 1, &[])?;
        thread::sleep(Duration::from_millis(150));
        let tab = page.evaluate(
            r#"(()=>{const t=[...document.querySelectorAll('.dx-tab')].find((e)=>/pivot/i.test(e.textContent));if(!t)return null;const r=t.getBoundingClientRect();return {x:r.x+r.width/2,y:r.y+r.height/2}})()"#,
        )?;
        let (tx, ty) = (
            tab["x"].as_f64().ok_or_else(|| invalid("missing pivot tab"))?,
            tab["y"].as_f64().ok_or_else(|| invalid("missing pivot tab"))?,
        );
        mouse_event(&mut page, "mouseMoved", tx, ty, "none", 0, 0, 0)?;
        mouse_event(&mut page, "mousePressed", tx, ty, "left", 1, 1, 0)?;
        mouse_event(&mut page, "mouseReleased", tx, ty, "left", 0, 1, 0)?;
        thread::sleep(Duration::from_millis(150));
        let pivot_was = pivot_up(&mut page)?;
        drain_errors(&mut page, &mut errors);
        let errors_before = errors.len();
        press(&mut page, "Escape")?;
        thread::sleep(Duration::from_millis(60));
        drain_errors(&mut page, &mut errors);
        check(
            &mut results,
            pivot_was && pivot_up(&mut page)? && errors.len() == errors_before,
            format!(
                "Escape does not leave a pivot sheet, and throws nothing (control: opened from its tab, the pivot was shown: {pivot_was})"
            ),
        );
        close_page(&mut page, &mut errors);
    }

    check(
        &mut results,
        errors.is_empty(),
        format!(
            "no page errors ({})",
            if errors.is_empty() {
                "none".into()
            } else {
                errors.join(" | ")
            }
        ),
    );

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    println!();
    println!("{passed}/{} checks passed", results.len());
    if machine {
        println!(
            "{}",
            json!({"command":"test-dash-gestures-browser","passed":passed,"checks":results.len(),"failures":results.len()-passed})
        );
    }
    if passed != results.len() {
        return Err(invalid("dash gestures checks failed"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_dash_gestures_pins_the_complete_original() {
        let source = fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../scripts/test-dash-gestures-browser.mjs"
        ))
        .unwrap();
        let normalized = source.replace("\r\n", "\n");
        assert_eq!(format!("{:x}", Sha256::digest(normalized.as_bytes())), PIN);
        assert!(handles("test-dash-gestures-browser"));
        assert!(!handles("test-dash-gestures-browser-extra"));
    }
}
