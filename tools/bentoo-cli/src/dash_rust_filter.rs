// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged dash Rust-filter UI rig.
//! The original wrapper is pinned; real checkbox, search, rank and multi-key
//! sort interactions drive the Rust WASM filter with one own module.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path, thread, time::Duration};

const SOURCE: &str = "scripts/test-dash-rust-filter-browser.mjs";
const PIN: &str = "091a116f380be0f9c3de0f61a4f785d999327deb093393c8379844ce6e0d240b";
const SHELL: &str = "dash/dist-single/bentoo_dash.bento.html";
const BOOT: &str = "!!window.bento?.filterRuntime && !!document.querySelector('.dg-cell')";
const CSV: &str = "Region,Amount,Stage\nNorth,9,Open\nSouth,10,Open\nNorth,10,Won\nNorth,100,Open\nEast,2,Lost\nSouth,100,Open\n,5,Open\nWest,,Open";
const INIT: &str = "window.__filterModules=[];WebAssembly.Module=new Proxy(WebAssembly.Module,{construct(target,args){window.__filterModules.push(args[0].byteLength);return Reflect.construct(target,args)}})";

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
        return Err(invalid("dash Rust filter original source changed; review its complete body before updating the pin"));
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
    thread::sleep(Duration::from_millis(100));
    Ok(())
}

fn click(page: &mut Page, selector: &str) -> io::Result<()> {
    let (x, y) = center(
        page,
        &format!("document.querySelector({})", json!(selector)),
    )?;
    click_at(page, x, y)
}

fn click_js(page: &mut Page, expression: &str) -> io::Result<()> {
    let (x, y) = center(page, expression)?;
    click_at(page, x, y)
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

fn fill(page: &mut Page, selector: &str, text: &str) -> io::Result<()> {
    click(page, selector)?;
    press(page, "a", "KeyA", 65, 2, None)?;
    page.command("Input.insertText", json!({"text":text}))?;
    thread::sleep(Duration::from_millis(60));
    Ok(())
}

fn select(page: &mut Page, selector: &str, value: &str) -> io::Result<()> {
    let ok = page.evaluate(&format!(
        "(()=>{{const s=document.querySelector({});if(!s)return false;s.value={};s.dispatchEvent(new Event('input',{{bubbles:true}}));s.dispatchEvent(new Event('change',{{bubbles:true}}));return true}})()",
        json!(selector), json!(value)
    ))? == true;
    if !ok {
        return Err(invalid(format!("missing select {selector}")));
    }
    thread::sleep(Duration::from_millis(100));
    Ok(())
}

fn rows(page: &mut Page, columns: &Value) -> io::Result<Value> {
    page.evaluate(&format!(
        "((cols)=>[...document.querySelectorAll('.dg-row[data-rid]')].map((row)=>['Region','Amount','Stage'].map((name)=>row.querySelector(`.dg-cell[data-col=\"${{CSS.escape(cols[name])}}\"]`)?.textContent.trim()??'')))({})",
        json!(columns)
    ))
}

fn shown(page: &mut Page) -> io::Result<Value> {
    page.evaluate(
        "[...document.querySelectorAll('.dfx-list .dfx-item span')].map((e)=>e.textContent)",
    )
}

fn menu(page: &mut Page, col: &str) -> io::Result<()> {
    click(page, &format!(".dg-filter[data-filter=\"{col}\"]"))?;
    page.wait("!!document.querySelector('.dfx-list')")?;
    Ok(())
}

fn close_menu(page: &mut Page) -> io::Result<()> {
    press(page, "Escape", "Escape", 27, 0, None)?;
    page.wait("!document.querySelector('.dfx')")?;
    Ok(())
}

pub fn handles(command: &str) -> bool {
    command == "test-dash-rust-filter-browser"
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
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source":INIT}),
    )?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1440,"height":1000,"deviceScaleFactor":1,"mobile":false}),
    )?;
    page.command("Emulation.setLocaleOverride", json!({"locale":"en-US"}))?;
    page.set_mock_routes(vec![
        ("http://".into(), 200, "image/png".into(), Vec::new()),
        ("https://".into(), 200, "image/png".into(), Vec::new()),
    ])?;
    page.command("Page.navigate", json!({"url":url}))?;
    page.wait(BOOT)?;
    let mut results = Vec::new();

    let id = page.evaluate("window.bento.doc.docId")?;
    page.evaluate(&format!(
        "window.bento.importCsv({},'Rust filter.csv');true",
        json!(CSV)
    ))?;
    page.wait("window.bento.doc.sheets.some((s)=>s.name==='Rust filter')&&document.querySelectorAll('.dg-row[data-rid]').length===8")?;
    let prior_title = page
        .evaluate("document.querySelector('.dx-title').value")?
        .as_str()
        .unwrap_or("")
        .to_string();
    fill(&mut page, ".dx-title", "Rust filter proof")?;
    press(&mut page, "Tab", "Tab", 9, 0, None)?;
    page.wait("window.bento.doc.title==='Rust filter proof'")?;

    let initial = page.evaluate("(()=>{const s=window.bento.doc.sheets.find((s)=>s.name==='Rust filter');return {json:JSON.stringify(window.bento.doc),sheetId:s.id,columns:Object.fromEntries(s.columns.map((c)=>[c.name,c.id])),stats:window.bento.filterRuntime(),modules:window.__filterModules,backend:window.bentoo.runtime.backend}})()")?;
    let modules = initial["modules"].as_array().cloned().unwrap_or_default();
    check(
        &mut results,
        initial["backend"] == "rust-wasm"
            && modules.len() == 1
            && modules[0].as_u64().unwrap_or(0) > 100_000,
        format!(
            "the offline editor boots its own Rust WASM backend ({:?})",
            initial["modules"]
        ),
    );

    let columns = initial["columns"]
        .as_object()
        .ok_or_else(|| invalid("missing filter columns"))?;
    let region = columns["Region"].as_str().unwrap_or("").to_string();
    let amount = columns["Amount"].as_str().unwrap_or("").to_string();
    let stage = columns["Stage"].as_str().unwrap_or("").to_string();

    menu(&mut page, &region)?;
    check(
        &mut results,
        shown(&mut page)? == json!(["East", "North", "South", "West", "(Blanks)"]),
        "Region's value list is sorted with blanks last",
    );
    fill(&mut page, ".dfx-q", "nor")?;
    page.wait("document.querySelectorAll('.dfx-list .dfx-item').length===1")?;
    check(
        &mut results,
        shown(&mut page)? == json!(["North"]),
        "the filter search narrows to North",
    );
    fill(&mut page, ".dfx-q", "")?;
    page.wait("document.querySelectorAll('.dfx-list .dfx-item').length===5")?;
    click(&mut page, ".dfx-all input")?;
    click_js(&mut page, "[...document.querySelectorAll('.dfx-list .dfx-item')].find((e)=>e.querySelector('span')?.textContent==='North')?.querySelector('input')")?;
    page.wait("document.querySelectorAll('.dg-row[data-rid]').length===3")?;
    check(
        &mut results,
        true,
        "checking North alone filters the grid to its three rows",
    );
    close_menu(&mut page)?;

    menu(&mut page, &amount)?;
    select(&mut page, ".dfx-op", "topN")?;
    fill(&mut page, ".dfx-a", "2")?;
    click(&mut page, ".dfx button[data-a=\"apply\"]")?;
    page.wait("document.querySelectorAll('.dg-row[data-rid]').length===2")?;
    check(
        &mut results,
        true,
        "Amount's top-2 rank filter narrows the North rows to two",
    );
    close_menu(&mut page)?;

    menu(&mut page, &region)?;
    check(
        &mut results,
        shown(&mut page)? == json!(["North", "South"]),
        "a list uses the other columns' rank filter and ignores its own filter",
    );
    click(&mut page, ".dfx button[data-a=\"clear\"]")?;
    page.wait("document.querySelectorAll('.dg-row[data-rid]').length===8")?;
    check(
        &mut results,
        true,
        "clearing the filter restores all eight rows",
    );
    menu(&mut page, &stage)?;
    click(&mut page, ".dfx button[data-a=\"asc\"]")?;
    close_menu(&mut page)?;
    menu(&mut page, &amount)?;
    click(&mut page, ".dfx button[data-a=\"desc\"]")?;
    close_menu(&mut page)?;

    let got_rows = rows(&mut page, &initial["columns"])?;
    let want_rows = json!([
        ["East", "2", "Lost"],
        ["North", "100", "Open"],
        ["South", "100", "Open"],
        ["South", "10", "Open"],
        ["North", "9", "Open"],
        ["", "5", "Open"],
        ["West", "", "Open"],
        ["North", "10", "Won"]
    ]);
    check(
        &mut results,
        got_rows == want_rows,
        format!("multi-key ordering paints the expected rows ({got_rows})"),
    );

    let after = page.evaluate("(()=>({json:JSON.stringify(window.bentoo.doc),id:window.bentoo.doc.docId,stats:window.bentoo.filterRuntime(),modules:window.__filterModules}))()")?;
    let calls = after["stats"]["rustCalls"].as_u64().unwrap_or(0);
    let initial_calls = initial["stats"]["rustCalls"].as_u64().unwrap_or(0);
    check(
        &mut results,
        after["json"] == initial["json"],
        "filtering and sorting never mutate the document",
    );
    check(
        &mut results,
        after["id"] == id,
        "the document identity is unchanged",
    );
    check(
        &mut results,
        calls > initial_calls + 20,
        format!(
            "the Rust filter ran {} calls ({} before)",
            calls, initial_calls
        ),
    );
    check(
        &mut results,
        after["stats"]["compatibilityCalls"] == 0 && after["modules"] == initial["modules"],
        "no compatibility calls and no second WASM module",
    );

    // Store deliberately puts a one-press explanation barrier after a view
    // action. That existing guard must remain, without adding a data checkpoint.
    click(&mut page, "[data-act=\"undo\"]")?;
    check(
        &mut results,
        page.evaluate("JSON.stringify(window.bentoo.doc)")? == initial["json"],
        "the first undo is the existing view-action barrier, leaving the document intact",
    );
    click(&mut page, "[data-act=\"undo\"]")?;
    page.wait(&format!("window.bento.doc.title==={}", json!(prior_title)))?;
    check(&mut results, true, "the next undo restores the prior title");
    click(&mut page, "[data-act=\"redo\"]")?;
    page.wait("window.bento.doc.title==='Rust filter proof'")?;
    check(
        &mut results,
        page.evaluate("window.bento.doc.docId")? == id,
        "redo restores the title without changing identity",
    );
    let errors = exceptions(&mut page);
    let egress = page.take_mock_log();
    check(
        &mut results,
        errors.is_empty() && egress.is_empty(),
        format!("no page errors or network egress ({})", errors.join("; ")),
    );
    page.command("Page.close", json!({}))?;

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let total = results.len();
    if machine {
        println!(
            "{}",
            json!({"command":"test-dash-rust-filter-browser","passed":passed,"checks":total,"failures":total-passed})
        );
    }
    println!("\n{passed}/{total} checks passed");
    if passed != total {
        return Err(invalid(format!("{} checks failed", total - passed)));
    }
    Ok(())
}
