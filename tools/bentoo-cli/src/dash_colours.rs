// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged dash conditional-colours rig.
//! The original wrapper is pinned; real colour controls and hostile values
//! are hovered in the grid and checked for paint, handlers and egress over CDP.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::{Path, PathBuf},
    thread,
    time::Duration,
};

const SOURCE: &str = "scripts/test-dash-colours-browser.mjs";
const PIN: &str = "42fd68b360d9fa6614aeb7266068afec79cd9eb8a7193c2aa79635d707f48fa2";
const SHELL: &str = "dash/dist-single/Bento_Dash.bento.html";
const BOOT: &str = "!!window.bento?.doc && !!document.querySelector('.dg-cell')";
const OPEN: &str = "<script type=\"application/bento+json\" id=\"bento-doc\">";
const CLOSE: &str = concat!("</scr", "ipt>");
const DECK: &str = "https://deck.test/";
const MARK: &str = "window.__zqRan=(window.__zqRan||0)+1";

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
        return Err(invalid("dash colours original source changed; review its complete body before updating the pin"));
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

fn init_page(page: &mut Page, url: &str, boot: &str, body: Option<Vec<u8>>) -> io::Result<()> {
    page.command("Page.enable", json!({}))?;
    page.command("Page.bringToFront", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command("Page.addScriptToEvaluateOnNewDocument", json!({"source":"(()=>{try{localStorage.setItem('bento-offline','on')}catch{};return true})()"}))?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1440,"height":900,"deviceScaleFactor":1,"mobile":false}),
    )?;
    let mut routes = Vec::new();
    if let Some(body) = body {
        routes.push((url.to_string(), 200, "text/html".into(), body));
    }
    routes.push(("http://".into(), 200, "image/png".into(), Vec::new()));
    routes.push(("https://".into(), 200, "image/png".into(), Vec::new()));
    page.set_mock_routes(routes)?;
    page.command("Page.navigate", json!({"url":url}))?;
    page.wait(boot)?;
    Ok(())
}

fn remote(entries: &[String]) -> Vec<String> {
    entries
        .iter()
        .filter(|u| !u.starts_with(DECK))
        .cloned()
        .collect()
}

fn mouse(page: &mut Page, x: f64, y: f64) -> io::Result<()> {
    page.command(
        "Input.dispatchMouseEvent",
        json!({"type":"mouseMoved","x":x,"y":y,"modifiers":0,"button":"none","buttons":0,"clickCount":0,"pointerType":"mouse"}),
    )?;
    Ok(())
}

fn click_text(page: &mut Page, selector: &str, text: &str) -> io::Result<()> {
    let point = page.evaluate(&format!(
        "(()=>{{const e=[...document.querySelectorAll({})].find((x)=>x.textContent.includes({}));if(!e)return null;const r=e.getBoundingClientRect();return {{x:r.x+r.width/2,y:r.y+r.height/2}}}})()",
        json!(selector), json!(text)
    ))?;
    let (Some(x), Some(y)) = (point["x"].as_f64(), point["y"].as_f64()) else {
        return Err(invalid(format!("missing text {text} in {selector}")));
    };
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
    thread::sleep(Duration::from_millis(150));
    Ok(())
}

struct Case {
    cells: Vec<Value>,
    handlers: u64,
    ran: u64,
    fetched: Vec<String>,
    errors: Vec<String>,
}

#[allow(clippy::too_many_arguments)]
fn open(
    browser: &Browser,
    dir: &Path,
    name: &str,
    starter: &Value,
    si: usize,
    col_id: &str,
    sheet_name: &str,
    colour: &str,
) -> io::Result<Case> {
    let mut doc = starter.clone();
    if let Some(obj) = doc.as_object_mut() {
        obj.remove("collab");
        obj.insert("docId".into(), json!(format!("zq-colours-{name}")));
    }
    let sheets = doc["sheets"]
        .as_array_mut()
        .ok_or_else(|| invalid("missing sheets"))?;
    let condfmt = sheets[si]
        .as_object_mut()
        .ok_or_else(|| invalid("missing sheet"))?
        .entry("condfmt")
        .or_insert_with(|| json!({}));
    condfmt[col_id] = json!([
        {"kind":"colorScale","colors":[colour,"#00ff00"]},
        {"kind":"cellValue","op":"notBlank","style":{"color":colour}},
        {"kind":"dataBar","color":colour}
    ]);
    let shell_html = fs::read_to_string(dir.join("shell.html"))?;
    let at = shell_html
        .find(OPEN)
        .ok_or_else(|| invalid("no #bento-doc in shell"))?
        + OPEN.len();
    let end = shell_html[at..]
        .find(CLOSE)
        .ok_or_else(|| invalid("no closing bento-doc script tag"))?
        + at;
    let spliced = format!(
        "{}\n{}\n{}{}",
        &shell_html[..at],
        doc.to_string().replace('<', "\\u003c"),
        CLOSE,
        &shell_html[end + CLOSE.len()..]
    );
    if spliced == shell_html {
        return Err(invalid("splice failed"));
    }
    let url = format!("{DECK}{name}.bento.html");
    let mut page = browser.page()?;
    init_page(&mut page, &url, BOOT, Some(spliced.into_bytes()))?;
    click_text(&mut page, ".dx-tab", sheet_name)?;
    thread::sleep(Duration::from_millis(400));
    let cells = page.evaluate(&format!(
        "(()=>{{const sel=`.dg-row[data-rid] .dg-cell[data-col=\"${{CSS.escape({})}}\"]`;return [...document.querySelectorAll(sel)].slice(0,15).map((e)=>{{const r=e.getBoundingClientRect(),bar=e.querySelector('.dg-bar');return {{x:r.x+r.width/2,y:r.y+r.height/2,bg:getComputedStyle(e).backgroundColor,fg:getComputedStyle(e).color,bar:bar?getComputedStyle(bar).backgroundColor:null,barW:bar?bar.getBoundingClientRect().width:0}}}})}})()",
        json!(col_id)
    ))?;
    let cells = cells.as_array().cloned().unwrap_or_default();
    let handlers = page.evaluate("[...document.querySelectorAll('*')].filter((e)=>[...e.attributes].some((a)=>/^on/i.test(a.name))).length")?.as_u64().unwrap_or(0);
    for c in &cells {
        if let (Some(x), Some(y)) = (c["x"].as_f64(), c["y"].as_f64()) {
            mouse(&mut page, x, y)?;
            thread::sleep(Duration::from_millis(20));
        }
    }
    for c in &cells {
        if let (Some(x), Some(y)) = (c["x"].as_f64(), c["y"].as_f64()) {
            mouse(&mut page, x - 30.0, y)?;
            thread::sleep(Duration::from_millis(10));
        }
    }
    let ran = page.evaluate("window.__zqRan ?? 0")?.as_u64().unwrap_or(0);
    let errors = exceptions(&mut page);
    let fetched = remote(&page.take_mock_log());
    page.command("Page.close", json!({}))?;
    Ok(Case {
        cells,
        handlers,
        ran,
        fetched,
        errors,
    })
}

pub fn handles(command: &str) -> bool {
    command == "test-dash-colours-browser"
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
        std::env::temp_dir().join(format!("bentoo-dash-colours-{}", std::process::id()));
    fs::create_dir_all(&dir)?;
    fs::copy(root.join(SHELL), dir.join("shell.html"))?;
    let browser = Browser::launch()?;
    let mut results = Vec::new();

    let shell_url = format!("{DECK}starter.bento.html");
    let mut starter_page = browser.page()?;
    init_page(
        &mut starter_page,
        &shell_url,
        BOOT,
        Some(fs::read(root.join(SHELL))?),
    )?;
    let starter = starter_page.evaluate("JSON.stringify(window.bento.doc)")?;
    let starter: Value = serde_json::from_str(starter.as_str().unwrap_or("{}")).map_err(invalid)?;
    let errors = exceptions(&mut starter_page);
    let _ = starter_page.take_mock_log();
    starter_page.command("Page.close", json!({}))?;

    let sheets = starter["sheets"].as_array().cloned().unwrap_or_default();
    let si = sheets.iter().position(|s| {
        s["kind"] == "table"
            && s["columns"].as_array().is_some_and(|cs| {
                cs.iter().any(|c| {
                    ["number", "money", "int", "percent"]
                        .contains(&c["type"].as_str().unwrap_or(""))
                })
            })
    });
    check(
        &mut results,
        si.is_some() && errors.is_empty(),
        "the starter workbook has a table with a number column",
    );
    let si = si.ok_or_else(|| invalid("no table with a number column"))?;
    let sheet_name = sheets[si]["name"].as_str().unwrap_or("").to_string();
    let col_id = sheets[si]["columns"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| ["number", "money", "int", "percent"].contains(&c["type"].as_str().unwrap_or("")))
        .and_then(|c| c["id"].as_str())
        .unwrap_or("")
        .to_string();

    let ctrl = open(
        &browser,
        &dir,
        "control",
        &starter,
        si,
        &col_id,
        &sheet_name,
        "#ff0000",
    )?;
    let bg_list = ctrl
        .cells
        .iter()
        .map(|c| c["bg"].to_string())
        .collect::<Vec<_>>()
        .join(" | ");
    check(
        &mut results,
        ctrl.cells.len() >= 3,
        format!(
            "control: the formatted column is on screen ({} cells)",
            ctrl.cells.len()
        ),
    );
    check(
        &mut results,
        ctrl.cells.iter().any(|c| c["bg"] == "rgb(255, 0, 0)"),
        format!("control: the colour scale paints its red stop ({bg_list})"),
    );
    check(
        &mut results,
        ctrl.cells.iter().all(|c| c["fg"] == "rgb(255, 0, 0)"),
        "control: the cell-value rule paints the text red",
    );
    check(
        &mut results,
        ctrl.cells
            .iter()
            .any(|c| c["bar"] == "rgb(255, 0, 0)" && c["barW"].as_f64().unwrap_or(0.0) > 0.0),
        "control: the data bars draw red",
    );
    check(
        &mut results,
        ctrl.errors.is_empty(),
        format!("control: no page errors ({})", ctrl.errors.join("; ")),
    );

    let hostile = [
        ("quote", format!("x\" onmouseover=\"{MARK}")),
        ("quote-hex", format!("#f00\" onmouseover=\"{MARK}\" x=\"")),
        ("single", format!("x' onmouseover='{MARK}")),
        ("fetch", "red;background:url(https://h.t/zq-fetch)".into()),
        ("img", format!("red\"><img src=x onerror=\"{MARK}\">")),
    ];
    for (name, colour) in hostile {
        let r = open(
            &browser,
            &dir,
            name,
            &starter,
            si,
            &col_id,
            &sheet_name,
            &colour,
        )?;
        check(
            &mut results,
            r.cells.len() == ctrl.cells.len(),
            format!("{name}: the column still paints ({} cells)", r.cells.len()),
        );
        check(
            &mut results,
            r.handlers == 0,
            format!(
                "{name}: no element carries an event-handler attribute ({})",
                r.handlers
            ),
        );
        check(
            &mut results,
            r.ran == 0,
            format!("{name}: hovering every cell runs nothing ({})", r.ran),
        );
        check(
            &mut results,
            r.fetched.is_empty(),
            format!("{name}: nothing is fetched ({})", r.fetched.join(", ")),
        );
        check(
            &mut results,
            r.cells
                .iter()
                .any(|c| c["barW"].as_f64().unwrap_or(0.0) > 0.0),
            format!("{name}: the data bars still draw, in the default colour"),
        );
        check(
            &mut results,
            r.cells.iter().any(|c| c["bg"] == "rgb(0, 255, 0)"),
            format!("{name}: the colour scale's good stop still paints"),
        );
        check(
            &mut results,
            r.errors.is_empty(),
            format!("{name}: no page errors ({})", r.errors.join("; ")),
        );
    }

    let _ = fs::remove_dir_all(&dir);
    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let total = results.len();
    if machine {
        println!(
            "{}",
            json!({"command":"test-dash-colours-browser","passed":passed,"checks":total,"failures":total-passed})
        );
    }
    println!("\n{passed}/{total} checks passed");
    if passed != total {
        return Err(invalid(format!("{} checks failed", total - passed)));
    }
    Ok(())
}
