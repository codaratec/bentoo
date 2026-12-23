// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged dash Rust-pivot UI rig.
//! The original wrapper is pinned; real pivot creation, aggregation, drill,
//! undo/redo and offline save/reopen drive the one own Rust WASM module.
use crate::browser::{Browser, Page};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::{Path, PathBuf},
    thread,
    time::Duration,
};

const SOURCE: &str = "scripts/test-dash-rust-pivot-browser.mjs";
const PIN: &str = "fb0268837416814b6eadafca0e4374258919dd2ce447d1f6cf050019ac4ad2ea";
const SHELL: &str = "dash/dist-single/bentoo_dash.bento.html";
const BOOT: &str = "!!window.bento?.pivotRuntime && !!document.querySelector('.dg-cell')";
const CSV: &str = "Region,Quarter,Amount,Owner,Stage\nNorth,Q1,1,A,Open\nSouth,Q2,2,B,Open\nNorth,Q1,3,A,Lost\nNorth,Q2,4,C,Open\nSouth,Q1,5,B,Lost\nEast,Q2,6,D,Open\nEast,Q1,7,D,Open\nSouth,Q2,8,A,Open";
const INIT: &str = "window.__pivotModules=[];WebAssembly.Module=new Proxy(WebAssembly.Module,{construct(target,args){window.__pivotModules.push(args[0].byteLength);return Reflect.construct(target,args)}})";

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
        return Err(invalid("dash Rust pivot original source changed; review its complete body before updating the pin"));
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

fn click(page: &mut Page, expression: &str) -> io::Result<()> {
    let (x, y) = center(page, expression)?;
    click_at(page, x, y)
}

fn select(page: &mut Page, expression: &str, value: &str) -> io::Result<()> {
    let ok = page.evaluate(&format!(
        "(()=>{{const s={};if(!s)return false;s.value={};s.dispatchEvent(new Event('input',{{bubbles:true}}));s.dispatchEvent(new Event('change',{{bubbles:true}}));return true}})()",
        expression, json!(value)
    ))? == true;
    if !ok {
        return Err(invalid(format!("missing select: {expression}")));
    }
    thread::sleep(Duration::from_millis(100));
    Ok(())
}

fn grand(page: &mut Page) -> io::Result<String> {
    let value = page.evaluate(
        "[...document.querySelectorAll('.dxp-r.dxp-grand td')].at(-1)?.textContent ?? ''",
    )?;
    Ok(value.as_str().unwrap_or("").to_string())
}

fn wait_grand(page: &mut Page, expected: &str) -> io::Result<()> {
    page.wait(&format!(
        "[...document.querySelectorAll('.dxp-r.dxp-grand td')].at(-1)?.textContent==={}",
        json!(expected)
    ))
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
    Ok(page)
}

pub fn handles(command: &str) -> bool {
    command == "test-dash-rust-pivot-browser"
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
        std::env::temp_dir().join(format!("bentoo-dash-rust-pivot-{}", std::process::id()));
    fs::create_dir_all(&dir)?;
    let browser = Browser::launch()?;
    let mut results = Vec::new();
    let mut errors = Vec::new();

    let mut page = open(&browser, root.join(SHELL).as_path())?;
    page.wait(BOOT)?;
    let id = page.evaluate("window.bento.doc.docId")?;
    page.evaluate(&format!(
        "window.bento.importCsv({},'Rust pivot.csv');true",
        json!(CSV)
    ))?;
    page.wait("window.bento.doc.sheets.some((s)=>s.name==='Rust pivot')&&document.querySelectorAll('.dg-row[data-rid]').length===8")?;
    let before = page.evaluate("({source:JSON.stringify(window.bento.doc.sheets.find((s)=>s.name==='Rust pivot')),stats:window.bento.pivotRuntime(),modules:window.__pivotModules})")?;

    click(&mut page, "document.querySelector('[data-act=\"pivot\"]')")?;
    page.wait("!!document.querySelector('.dx-pivotview')&&!document.querySelector('.dx-pivotview').hidden&&!!document.querySelector('.dxp-r.dxp-grand')")?;
    let first = grand(&mut page)?;
    check(
        &mut results,
        first == "36",
        format!("the default pivot grand total is 36 (got \"{first}\")"),
    );

    select(
        &mut page,
        "document.querySelectorAll('.dpf-well[data-area=\"values\"] .dpf-agg')[0]",
        "avg",
    )?;
    page.wait("window.bento.doc.sheets.find((s)=>s.kind==='pivot').pivot.values[0].fn==='avg'")?;
    wait_grand(&mut page, "4.50")?;
    check(
        &mut results,
        grand(&mut page)? == "4.50",
        "average aggregation paints 4.50",
    );

    click(&mut page, "document.querySelector('[data-act=\"undo\"]')")?;
    page.wait("window.bento.doc.sheets.find((s)=>s.kind==='pivot').pivot.values[0].fn==='sum'")?;
    wait_grand(&mut page, "36")?;
    check(
        &mut results,
        grand(&mut page)? == "36",
        "undo restores the sum grand total 36",
    );
    click(&mut page, "document.querySelector('[data-act=\"redo\"]')")?;
    page.wait("window.bento.doc.sheets.find((s)=>s.kind==='pivot').pivot.values[0].fn==='avg'")?;
    check(
        &mut results,
        grand(&mut page)? == "4.50",
        "redo restores the average grand total 4.50",
    );

    let owner = page.evaluate("window.bento.doc.sheets.find((s)=>s.name==='Rust pivot').columns.find((c)=>c.name==='Owner').id")?
        .as_str().unwrap_or("").to_string();
    select(
        &mut page,
        "document.querySelector('.dpf-well[data-area=\"values\"] .dpf-add')",
        &owner,
    )?;
    select(
        &mut page,
        "document.querySelectorAll('.dpf-well[data-area=\"values\"] .dpf-agg')[1]",
        "countDistinct",
    )?;
    page.wait(
        "window.bento.doc.sheets.find((s)=>s.kind==='pivot').pivot.values[1].fn==='countDistinct'",
    )?;
    wait_grand(&mut page, "4")?;
    check(
        &mut results,
        grand(&mut page)? == "4",
        "the distinct owner count paints 4",
    );

    let prior_drill = page
        .evaluate("JSON.stringify(window.bento.doc)")?
        .as_str()
        .unwrap_or("")
        .to_string();
    let prior_calls = page
        .evaluate("window.bento.pivotRuntime().rustCalls")?
        .as_u64()
        .unwrap_or(0);
    click(
        &mut page,
        "[...document.querySelectorAll('.dxp-r.dxp-grand td')].at(-1)",
    )?;
    page.wait("!!document.querySelector('.dxp-drawer:not([hidden])')")?;
    let drill_rows = page
        .evaluate("document.querySelectorAll('.dxp-drill tbody tr').length")?
        .as_u64()
        .unwrap_or(0);
    let unchanged = page
        .evaluate("JSON.stringify(window.bento.doc)")?
        .as_str()
        .unwrap_or("")
        == prior_drill;
    let calls = page
        .evaluate("window.bento.pivotRuntime().rustCalls")?
        .as_u64()
        .unwrap_or(0);
    check(
        &mut results,
        drill_rows == 8,
        format!("the drill drawer lists all 8 source rows ({drill_rows})"),
    );
    check(&mut results, unchanged, "drill is read-only");
    check(
        &mut results,
        calls > prior_calls,
        format!("actual drill dispatched to Rust ({prior_calls} → {calls})"),
    );

    let after = page.evaluate("(()=>({source:JSON.stringify(window.bento.doc.sheets.find((s)=>s.name==='Rust pivot')),stats:window.bento.pivotRuntime(),id:window.bento.doc.docId,modules:window.__pivotModules,backend:window.bentoo.runtime.backend}))()")?;
    let modules = after["modules"].as_array().cloned().unwrap_or_default();
    check(
        &mut results,
        after["source"] == before["source"] && after["id"] == id && after["backend"] == "rust-wasm",
        "source sheet, identity and Rust WASM backend are unchanged",
    );
    check(
        &mut results,
        after["stats"]["rustCalls"].as_u64().unwrap_or(0)
            >= before["stats"]["rustCalls"].as_u64().unwrap_or(0) + 7
            && after["stats"]["compatibilityCalls"] == 0
            && modules.len() == 1
            && json!(modules) == before["modules"],
        "at least 7 Rust calls, zero compatibility calls and one own WASM module",
    );
    let html = page
        .evaluate("window.bento.serialize()")?
        .as_str()
        .unwrap_or("")
        .to_string();
    let saved = dir.join("saved.bento.html");
    fs::write(&saved, &html)?;
    errors.extend(exceptions(&mut page));
    let _ = page.take_mock_log();
    page.command("Page.close", json!({}))?;

    let mut reopened = open(&browser, &saved)?;
    reopened.wait("!!window.bento?.doc&&!!document.querySelector('.dg-cell')")?;
    let pivot_id = reopened
        .evaluate("window.bento.doc.sheets.find((s)=>s.kind==='pivot').id")?
        .as_str()
        .unwrap_or("")
        .to_string();
    click(
        &mut reopened,
        &format!("document.querySelector('.dx-tab[data-sheet=\"{pivot_id}\"]')"),
    )?;
    reopened.wait("!!document.querySelector('.dx-pivotview')&&!document.querySelector('.dx-pivotview').hidden&&!!document.querySelector('.dxp-r.dxp-grand')")?;
    let reopened_grand = grand(&mut reopened)?;
    check(
        &mut results,
        reopened_grand == "4",
        format!("the saved pivot reopens with grand total 4 (got \"{reopened_grand}\")"),
    );
    let saved_state = reopened.evaluate("(()=>({spec:window.bento.doc.sheets.find((s)=>s.kind==='pivot').pivot,id:window.bento.doc.docId,stats:window.bento.pivotRuntime(),modules:window.__pivotModules}))()")?;
    check(
        &mut results,
        saved_state["id"] == id
            && saved_state["spec"]["values"][0]["fn"] == "avg"
            && saved_state["spec"]["values"][1]["fn"] == "countDistinct"
            && saved_state["stats"]["rustCalls"].as_u64().unwrap_or(0) > 0
            && saved_state["stats"]["compatibilityCalls"] == 0
            && saved_state["modules"] == after["modules"],
        "the reopened pivot keeps its spec, identity, Rust runtime and one own WASM module",
    );
    errors.extend(exceptions(&mut reopened));
    let egress = reopened.take_mock_log();
    check(
        &mut results,
        errors.is_empty() && egress.is_empty(),
        format!("no page errors or network egress ({})", errors.join("; ")),
    );
    reopened.command("Page.close", json!({}))?;

    let _ = fs::remove_dir_all(&dir);
    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let total = results.len();
    if machine {
        println!(
            "{}",
            json!({"command":"test-dash-rust-pivot-browser","passed":passed,"checks":total,"failures":total-passed})
        );
    }
    println!("\n{passed}/{total} checks passed");
    if passed != total {
        return Err(invalid(format!("{} checks failed", total - passed)));
    }
    Ok(())
}
