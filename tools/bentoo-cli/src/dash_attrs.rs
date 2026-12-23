// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged dash grid-attribute rig.
//! The original wrapper is pinned; hostile column width, id and row-id values
//! are driven live, from a file and under a frozen policy, then hovered in CDP.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::{Path, PathBuf},
    thread,
    time::Duration,
};

const SOURCE: &str = "scripts/test-dash-attrs-browser.mjs";
const PIN: &str = "3725b4c666ab9f86fba2174c3324da688f00ae12dd443d097589eb28b585af2c";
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
        return Err(invalid(
            "dash attrs original source changed; review its complete body before updating the pin",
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

fn init_page(page: &mut Page, url: &str, boot: &str, body: Vec<u8>) -> io::Result<()> {
    page.command("Page.enable", json!({}))?;
    page.command("Page.bringToFront", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command("Page.addScriptToEvaluateOnNewDocument", json!({"source":"(()=>{try{localStorage.setItem('bento-offline','on')}catch{};return true})()"}))?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1440,"height":900,"deviceScaleFactor":1,"mobile":false}),
    )?;
    page.set_mock_routes(vec![
        (url.to_string(), 200, "text/html".into(), body),
        ("http://".into(), 200, "image/png".into(), Vec::new()),
        ("https://".into(), 200, "image/png".into(), Vec::new()),
    ])?;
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

fn sheet_with(v: &Value) -> Value {
    let id = v["id"].as_str().unwrap_or("");
    let rid = v["rid"].clone();
    let w = v["w"].clone();
    json!({
        "id":"zq-sheet","name":"Probe","kind":"table","steps":[],
        "frozen":{"rows":0,"cols":2},
        "rids":[[rid,3]],
        "columns":[
            {"id":id,"name":"Amount","type":"number","w":w},
            {"id":"other","name":"Other","type":"number","w":120},
            {"id":format!("{id}-spare"),"name":"Spare","type":"number","w":w}
        ],
        "data":{
            id:{"enc":"raw","v":[4111,4222,4333]},
            "other":{"enc":"raw","v":[1,2,3]},
            format!("{id}-spare"):{"enc":"raw","v":[5,6,7]}
        },
        "totals":{id:"sum","other":"sum"}
    })
}

struct Case {
    width: i64,
    text: String,
    boxes: Vec<Value>,
    handlers: u64,
    ran: u64,
    fetched: Vec<String>,
    errors: Vec<String>,
}

fn run_case(
    browser: &Browser,
    dir: &Path,
    starter: &Value,
    shell_url: &str,
    how: &str,
    v: &Value,
) -> io::Result<Case> {
    let sheet = sheet_with(v);
    let tag = if v["w"].is_number() { "good" } else { "bad" };
    let mut url = shell_url.to_string();
    let mut body = fs::read(dir.join("shell.html"))?;
    if how != "live" {
        let mut doc = starter.clone();
        if let Some(obj) = doc.as_object_mut() {
            obj.remove("collab");
            obj.insert("docId".into(), json!(format!("zq-{how}-{tag}")));
            if how == "frozen" {
                obj.insert("policy".into(), json!("a-later-policy"));
            }
            let sheets = obj
                .get_mut("sheets")
                .and_then(|s| s.as_array_mut())
                .ok_or_else(|| invalid("missing sheets"))?;
            sheets.push(sheet.clone());
        }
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
        url = format!("{DECK}{how}-{tag}.bento.html");
        body = spliced.into_bytes();
    }
    let mut page = browser.page()?;
    init_page(&mut page, &url, BOOT, body)?;
    if how == "live" {
        page.evaluate(&format!(
            "window.bento.commit({{op:'setSheet',id:'zq-sheet',sheet:{}}});true",
            json!(sheet)
        ))?;
    }
    click_text(&mut page, ".dx-tab", "Probe")?;
    thread::sleep(Duration::from_millis(400));
    let seen = page.evaluate(
        "(()=>{const head=[...document.querySelectorAll('.dg-h[data-col]')];const amount=head.find((h)=>h.textContent.includes('Amount'));return {width:amount?Math.round(amount.getBoundingClientRect().width):-1,text:document.querySelector('.dg-table')?.textContent??'',boxes:[...document.querySelectorAll('.dg-table .dg-cell, .dg-table [data-grip], .dg-table [data-filter], .dg-table [data-retype]')].slice(0,80).map((e)=>{const r=e.getBoundingClientRect();return {x:r.x+r.width/2,y:r.y+r.height/2}}).filter((p)=>p.x>0&&p.y>0&&p.x<1440&&p.y<900),handlers:[...document.querySelectorAll('*')].filter((e)=>[...e.attributes].some((a)=>/^on/i.test(a.name))).length}})()",
    )?;
    let boxes = seen["boxes"].as_array().cloned().unwrap_or_default();
    for b in &boxes {
        if let (Some(x), Some(y)) = (b["x"].as_f64(), b["y"].as_f64()) {
            mouse(&mut page, x, y)?;
            thread::sleep(Duration::from_millis(8));
        }
    }
    let ran = page.evaluate("window.__zqRan ?? 0")?.as_u64().unwrap_or(0);
    let errors = exceptions(&mut page);
    let fetched = remote(&page.take_mock_log());
    page.command("Page.close", json!({}))?;
    Ok(Case {
        width: seen["width"].as_i64().unwrap_or(-1),
        text: seen["text"].as_str().unwrap_or("").to_string(),
        boxes,
        handlers: seen["handlers"].as_u64().unwrap_or(0),
        ran,
        fetched,
        errors,
    })
}

pub fn handles(command: &str) -> bool {
    command == "test-dash-attrs-browser"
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
        std::env::temp_dir().join(format!("bentoo-dash-attrs-{}", std::process::id()));
    fs::create_dir_all(&dir)?;
    fs::copy(root.join(SHELL), dir.join("shell.html"))?;
    let shell_url = format!("{DECK}starter.bento.html");
    let browser = Browser::launch()?;
    let mut results = Vec::new();

    let mut starter_page = browser.page()?;
    init_page(
        &mut starter_page,
        &shell_url,
        BOOT,
        fs::read(root.join(SHELL))?,
    )?;
    let starter = starter_page.evaluate("JSON.stringify(window.bento.doc)")?;
    let starter: Value = serde_json::from_str(starter.as_str().unwrap_or("{}")).map_err(invalid)?;
    let _ = starter_page.take_mock_log();
    starter_page.command("Page.close", json!({}))?;

    let good = json!({"id":"amount","w":180,"rid":7});
    let bad = json!({"id":format!("x\" onmouseover=\"{MARK}\" y=\""),"w":format!("1px\" onmouseover=\"{MARK}\" y=\""),"rid":format!("7\" onmouseover=\"{MARK}\" y=\"")});
    for how in ["live", "file", "frozen"] {
        let ctrl = run_case(&browser, &dir, &starter, &shell_url, how, &good)?;
        check(
            &mut results,
            ctrl.width == 180,
            format!(
                "{how} control: the column is as wide as the file says ({}px)",
                ctrl.width
            ),
        );
        check(
            &mut results,
            ctrl.text.contains("4,222") || ctrl.text.contains("4222"),
            format!("{how} control: its values are on screen"),
        );
        check(
            &mut results,
            ctrl.handlers == 0 && ctrl.ran == 0,
            format!("{how} control: no handler, nothing runs"),
        );

        let r = run_case(&browser, &dir, &starter, &shell_url, how, &bad)?;
        check(
            &mut results,
            r.boxes.len() > 5,
            format!(
                "{how}: the grid painted and was hovered ({} targets)",
                r.boxes.len()
            ),
        );
        check(
            &mut results,
            r.handlers == 0,
            format!(
                "{how}: no element carries an event-handler attribute ({})",
                r.handlers
            ),
        );
        check(
            &mut results,
            r.ran == 0,
            format!("{how}: hovering every cell runs nothing ({})", r.ran),
        );
        check(
            &mut results,
            r.fetched.is_empty(),
            format!(
                "{how}: nothing reached the network ({})",
                r.fetched.join(", ")
            ),
        );
        check(
            &mut results,
            r.width == 130,
            format!(
                "{how}: a width that is not a number draws at the default ({}px)",
                r.width
            ),
        );
        if how == "file" {
            check(
                &mut results,
                r.text.contains("4,222") || r.text.contains("4222"),
                format!("{how}: the column's values are still on screen"),
            );
        }
        check(
            &mut results,
            r.errors.is_empty(),
            format!(
                "{how}: no page errors ({})",
                r.errors
                    .iter()
                    .take(2)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join("; ")
            ),
        );
    }

    let _ = fs::remove_dir_all(&dir);
    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let total = results.len();
    if machine {
        println!(
            "{}",
            json!({"command":"test-dash-attrs-browser","passed":passed,"checks":total,"failures":total-passed})
        );
    }
    println!("\n{passed}/{total} checks passed");
    if passed != total {
        return Err(invalid(format!("{} checks failed", total - passed)));
    }
    Ok(())
}
