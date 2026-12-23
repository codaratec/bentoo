// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides chart-tooltip rig.
//! The original wrapper is pinned; each hostile chart colour is hovered in a
//! real show and the swatch, tooltip structure and egress are checked over CDP.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::{Path, PathBuf},
    thread,
    time::Duration,
};

const SOURCE: &str = "scripts/test-chart-tooltip-browser.mjs";
const PIN: &str = "80193dafb7c72299cc5f0389907502d5eff83e0cce03d28a7fdecb086ff984f1";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
const BOOT: &str =
    "[...document.querySelectorAll('svg')].some((s)=>s.getBoundingClientRect().width>600)";
const OPEN: &str = "<script type=\"application/bento+json\" id=\"bento-doc\">";
const CLOSE: &str = concat!("</scr", "ipt>");
const DECK: &str = "https://deck.test/";
const ROWS: &[(&str, &str, &str)] = &[
    ("a plain colour", "#ff0000", "background:#ff0000"),
    (
        "a colour with a closing quote and markup",
        "\"><img src=x onerror=\"window.__rowMark=1\">",
        "background:transparent",
    ),
    (
        "a colour with a closing quote and an attribute",
        "red\" onmouseover=\"window.__rowMark=1",
        "background:transparent",
    ),
    (
        "a colour followed by another declaration",
        "red;background:url(https://example.invalid/r.png)",
        "background:transparent",
    ),
    (
        "a colour written as a function that loads",
        "url(r.png)",
        "background:transparent",
    ),
];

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
        return Err(invalid("slides chart-tooltip original source changed; review its complete body before updating the pin"));
    }
    let shell = root.join(SHELL).canonicalize().map_err(|_| {
        invalid("slides packaged shell is missing; build it with bentoo build --app slides")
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

fn mouse(page: &mut Page, x: f64, y: f64) -> io::Result<()> {
    page.command(
        "Input.dispatchMouseEvent",
        json!({"type":"mouseMoved","x":x,"y":y,"modifiers":0,"button":"none","buttons":0,"clickCount":0,"pointerType":"mouse"}),
    )?;
    Ok(())
}

fn open_case(browser: &Browser, dir: &Path, name: &str, doc: &Value) -> io::Result<Page> {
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
    let url = format!("{DECK}row-{name}.html");
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Page.bringToFront", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command("Page.addScriptToEvaluateOnNewDocument", json!({"source":"(()=>{try{localStorage.setItem('bento-slideshow-started','1');localStorage.setItem('bento-offline','on')}catch{};return true})()"}))?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1280,"height":800,"deviceScaleFactor":1,"mobile":false}),
    )?;
    page.set_mock_routes(vec![
        (url.clone(), 200, "text/html".into(), spliced.into_bytes()),
        ("http://".into(), 200, "image/png".into(), Vec::new()),
        ("https://".into(), 200, "image/png".into(), Vec::new()),
    ])?;
    page.command("Page.navigate", json!({"url":url}))?;
    page.wait(BOOT)?;
    Ok(page)
}

pub fn handles(command: &str) -> bool {
    command == "test-chart-tooltip-browser"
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
        std::env::temp_dir().join(format!("bentoo-chart-tooltip-{}", std::process::id()));
    fs::create_dir_all(&dir)?;
    fs::copy(root.join(SHELL), dir.join("shell.html"))?;
    let browser = Browser::launch()?;
    let mut results = Vec::new();

    for (index, (what, color, want)) in ROWS.iter().enumerate() {
        let doc = json!({
            "format":"bento/slides","version":1,"title":"chart","docId":"rig-chart-tooltip","readonly":true,
            "size":{"width":1280,"height":720},
            "theme":{"background":"#ffffff","color":"#111111","accent":"#ff9e8a","fontFamily":"sans-serif"},
            "slides":[{"id":"s1","background":"#ffffff","elements":[{
                "id":"c1","type":"chart","x":40,"y":40,"w":1200,"h":640,"rotation":0,"opacity":1,"preset":"bar",
                "option":{"tooltip":{"trigger":"axis"},"xAxis":{"type":"category","data":["a","b","c"]},"yAxis":{"type":"value"},
                          "series":[{"name":"S","type":"bar","data":[3,5,4],"itemStyle":{"color":color}}]}
            }]}]
        });
        let mut page = open_case(&browser, &dir, &index.to_string(), &doc)?;
        let box_ = page.evaluate("(()=>{const r=[...document.querySelectorAll('svg')].map((s)=>s.getBoundingClientRect()).find((b)=>b.width>600&&b.height>300);return r?{x:r.x,y:r.y,w:r.width,h:r.height}:null})()")?;
        let (Some(bx), Some(by), Some(bw), Some(bh)) = (
            box_["x"].as_f64(),
            box_["y"].as_f64(),
            box_["w"].as_f64(),
            box_["h"].as_f64(),
        ) else {
            return Err(invalid(format!("{what}: missing chart svg")));
        };
        let mut tip: Option<Value> = None;
        'search: for fi in 3..=8 {
            let fy = fi as f64 / 10.0;
            for xi in 3..=18 {
                let fx = xi as f64 / 20.0;
                mouse(&mut page, bx + bw * fx, by + bh * fy)?;
                let found = page.evaluate("(()=>{const t=[...document.querySelectorAll('div')].find((d)=>d.style.zIndex==='10000'&&d.style.display==='block');return t?{kids:[...t.querySelectorAll('*')].map((e)=>e.tagName+':'+[...e.attributes].map((a)=>a.name).join(',')),style:t.querySelector('span')?.getAttribute('style')??''}:null})()")?;
                if !found.is_null() {
                    tip = Some(found);
                    break 'search;
                }
            }
        }
        thread::sleep(Duration::from_millis(300));
        let _ = page.evaluate("true")?;
        let marked = page.evaluate("window.__rowMark === 1")? == true;
        let errors = exceptions(&mut page);
        let egress = page.take_mock_log();
        page.command("Page.close", json!({}))?;

        check(
            &mut results,
            tip.is_some(),
            format!("{what}: the tooltip appears on hover"),
        );
        let style = tip.as_ref().and_then(|t| t["style"].as_str()).unwrap_or("");
        check(
            &mut results,
            tip.is_some() && style.contains(want),
            format!("{what}: the swatch reads {want}"),
        );
        let kids = tip
            .as_ref()
            .and_then(|t| t["kids"].as_array())
            .map(|a| {
                a.iter()
                    .map(|v| v.as_str().unwrap_or(""))
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .unwrap_or_default();
        check(
            &mut results,
            tip.is_some() && kids == "B: BR: SPAN:style B:",
            format!("{what}: the tooltip holds only its title, swatch and value ({kids})"),
        );
        check(
            &mut results,
            !marked && errors.is_empty(),
            format!("{what}: nothing else ran"),
        );
        check(
            &mut results,
            !egress.iter().any(|u| u.contains("example.invalid")),
            format!("{what}: nothing was fetched for the swatch"),
        );
    }

    let _ = fs::remove_dir_all(&dir);
    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let total = results.len();
    if machine {
        println!(
            "{}",
            json!({"command":"test-chart-tooltip-browser","passed":passed,"checks":total,"failures":total-passed})
        );
    }
    println!("\n{passed}/{total} checks passed");
    if passed != total {
        return Err(invalid(format!("{} checks failed", total - passed)));
    }
    Ok(())
}
