// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged type document-value sink rig.
//! Hostile SVG embeds and footnote ids must render inert in the editor and in
//! print, while a benign diagram keeps its gradient, fill, <use> and text.
use crate::browser::{Browser, Page};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path, thread, time::Duration};

const SOURCE: &str = "scripts/test-type-sinks-browser.mjs";
const PIN: &str = "2d361b51cdcf2208e4a8a14da1e11dabb05b9b2cc881d34fcb4e08d594a1f27d";
const SHELL: &str = "type/dist-single/Bento_Type.bento.html";
const RUN: &str = "window.__pwned=(window.__pwned||0)+1";
const REFUSED: &[&str] = &[
    "baseprofile",
    "color-interpolation",
    "color-interpolation-filters",
    "cursor",
    "enable-background",
    "font",
    "font-size-adjust",
    "font-stretch",
    "font-variant",
    "isolation",
    "media",
    "mix-blend-mode",
    "pointer-events",
    "requiredextensions",
    "requiredfeatures",
    "systemlanguage",
    "tabindex",
    "target",
    "title",
    "type",
    "unicode-bidi",
    "white-space",
    "zoomandpan",
];
const BENIGN: &str = r##"<svg width="200" height="120" viewBox="0 0 200 120"><defs><linearGradient id="g"><stop offset="0" stop-color="#f7a600"/><stop offset="1" stop-color="#5b8def"/></linearGradient><circle id="c" r="10"/></defs><rect width="200" height="120" fill="url(#g)"/><use href="#c" x="30" y="30"/><text x="10" y="110">Q3</text></svg>"##;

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
            "type sinks original source changed; review its complete body before updating the pin",
        ));
    }
    let shell = root.join(SHELL).canonicalize().map_err(|_| {
        invalid("type packaged shell is missing; build it with bentoo build --app type")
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

fn open(browser: &Browser, url: &str) -> io::Result<Page> {
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Page.bringToFront", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1440,"height":900,"deviceScaleFactor":1,"mobile":false}),
    )?;
    page.set_mock_routes(vec![
        ("http://".into(), 200, "image/png".into(), Vec::new()),
        ("https://".into(), 200, "image/png".into(), Vec::new()),
    ])?;
    page.command("Page.navigate", json!({"url":url}))?;
    page.wait("!!window.bento?.doc")?;
    Ok(page)
}

fn doc_with(view: &str) -> String {
    serde_json::to_string(&json!({
        "format": "bento/type", "docId": format!("d-{}", std::process::id()),
        "title": "t", "body": [
            {"id": "e1", "kind": "embed", "text": "", "embed": {"app": "bento/dash", "view": view, "doc": {}}},
            {"id": "p1", "kind": "para", "text": "After."}
        ]
    })).unwrap_or_default()
}

fn hover_click_all(page: &mut Page, selector: &str) -> io::Result<()> {
    let points = page.evaluate(&format!(
        "[...document.querySelectorAll({})].map(e=>{{const r=e.getBoundingClientRect();return {{x:r.x+r.width/2,y:r.y+r.height/2}}}})",
        json!(selector)
    ))?;
    let Some(items) = points.as_array() else {
        return Ok(());
    };
    for point in items {
        let (Some(x), Some(y)) = (point["x"].as_f64(), point["y"].as_f64()) else {
            continue;
        };
        for (kind, button, buttons) in [
            ("mouseMoved", "none", 0),
            ("mousePressed", "left", 1),
            ("mouseReleased", "left", 0),
        ] {
            let _ = page.command(
                "Input.dispatchMouseEvent",
                json!({
                    "type":kind,"x":x,"y":y,"modifiers":0,"button":button,"buttons":buttons,
                    "clickCount":1,"pointerType":"mouse"
                }),
            );
        }
    }
    thread::sleep(Duration::from_millis(350));
    Ok(())
}

fn hostile() -> Vec<(&'static str, String)> {
    vec![
        ("slash before on*", format!(r#"<svg width="120" height="120"><circle/onmouseover="{}" cx="60" cy="60" r="50"/></svg>"#, RUN)),
        ("quote before on*", format!(r#"<svg width="120" height="120"><rect x="1"onclick="{}" width="100" height="100"/></svg>"#, RUN)),
        ("on* on the root", format!(r#"<svg onload="{}" width="50" height="50"><rect width="40" height="40"/></svg>"#, RUN)),
        ("script inside", format!(r#"<svg width="50" height="50"><script>{}</script><rect width="40" height="40"/></svg>"#, RUN)),
        ("foreignObject + img onerror", format!(r#"<svg width="50" height="50"><foreignObject width="50" height="50"><img src="x:" onerror="{}"></foreignObject></svg>"#, RUN)),
        ("animate href to javascript:", format!(r#"<svg width="80" height="80"><a><rect width="70" height="70"/><animate attributeName="href" values="javascript:{}" begin="0s"/></a></svg>"#, RUN)),
        ("set attributeName on*", format!(r#"<svg width="80" height="80"><rect width="70" height="70"><set attributeName="onmouseover" to="{}"/></rect></svg>"#, RUN)),
        ("use with javascript: href", format!(r#"<svg width="80" height="80"><use href="javascript:{}"/><rect width="70" height="70"/></svg>"#, RUN)),
        ("image with javascript: href", format!(r#"<svg width="80" height="80"><image href="javascript:{}" width="70" height="70"/></svg>"#, RUN)),
        ("remote url() fill", r#"<svg width="80" height="80"><rect width="70" height="70" fill="url(http://rc.test/x)"/></svg>"#.into()),
        ("css-escaped url() fill", r#"<svg width="80" height="80"><rect width="70" height="70" fill="\75 rl(http://rc.test/y)"/></svg>"#.into()),
        ("style element @import", r#"<svg width="80" height="80"><style>@import url(http://rc.test/z);</style><rect width="70" height="70"/></svg>"#.into()),
        ("use animated to a remote href", r##"<svg width="80" height="80"><defs><rect id="a" width="60" height="60"/></defs><use href="#a"><animate attributeName="href" to="https://rc.test/x.svg#a" begin="0s" fill="freeze"/></use></svg>"##.into()),
        ("a animated to a scheme-relative href", r##"<svg width="80" height="80"><a href="#x"><rect width="70" height="70"/><animate attributeName="href" to="//rc.test/p" begin="0s" fill="freeze"/></a></svg>"##.into()),
        ("remote https image", r#"<svg width="80" height="80"><image href="https://rc.test/i.png" width="70" height="70"/><rect width="10" height="10"/></svg>"#.into()),
        ("escaped values", r#"<svg width="80" height="80"><rect fill="r\65 d" stroke="u\72l(#g)" width="70" height="70"/></svg>"#.into()),
        ("slides-only attributes", format!(r#"<svg width="80" height="80"><rect {} width="70" height="70"/></svg>"#,
            REFUSED.iter().map(|a| format!("{a}=\"1\"")).collect::<Vec<_>>().join(" "))),
        ("data-* attributes", r#"<svg width="80" height="80" data-bento-preview="1"><rect data-el-id="x" data-note="n1" width="70" height="70"/></svg>"#.into()),
    ]
}

pub fn handles(command: &str) -> bool {
    command == "test-type-sinks-browser"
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
    let shell = root.join(SHELL);
    let url = reqwest::Url::from_file_path(&shell)
        .map_err(|_| invalid("invalid packaged shell path"))?
        .to_string();
    let browser = Browser::launch()?;
    let mut results = Vec::new();
    let mut errors = Vec::new();

    println!("\n1. a benign diagram still renders (positive control)");
    {
        let mut p = open(&browser, &url)?;
        p.evaluate(&format!(
            "window.bento.loadDoc({});true",
            json!(doc_with(BENIGN))
        ))?;
        thread::sleep(Duration::from_millis(400));
        let r = p.evaluate("(()=>{const svg=document.querySelector('#paper .t-embed-view svg');return svg?{grad:!!svg.querySelector('linearGradient stop'),fill:svg.querySelector('rect')?.getAttribute('fill'),use:svg.querySelector('use')?.getAttribute('href'),text:svg.querySelector('text')?.textContent}:null})()")?;
        check(&mut results, r["grad"] == true && r["fill"] == "url(#g)" && r["use"] == "#c" && r["text"] == "Q3",
            format!("the benign diagram keeps its gradient, url(#g) fill, <use href=\"#c\"> and text ({r})"));
        errors.extend(exceptions(&mut p));
        p.command("Page.close", json!({}))?;
    }

    println!("\n2. hostile pictures render inert in the editor and in print");
    for (name, view) in hostile() {
        let mut p = open(&browser, &url)?;
        let before = p.take_mock_log().len();
        p.evaluate(&format!(
            "window.bento.loadDoc({});true",
            json!(doc_with(&view))
        ))?;
        thread::sleep(Duration::from_millis(500));
        let scan = p.evaluate(&format!("(()=>{{const REFUSED={};const els=[...document.querySelectorAll('#paper .t-embed, #paper .t-embed *')];return {{on:els.filter(e=>[...e.attributes].some(a=>/^on/i.test(a.name))).length,js:els.filter(e=>[...e.attributes].some(a=>/^(href|xlink:href|values|to|from)$/i.test(a.name)&&/javascript:|https?:/i.test(a.value))).length,bad:document.querySelectorAll('#paper .t-embed script, #paper .t-embed foreignObject, #paper .t-embed style, #paper .t-embed-view a').length,boxes:els.length,svg:!!document.querySelector('#paper .t-embed-view svg'),data:[...document.querySelectorAll('#paper .t-embed-view svg, #paper .t-embed-view svg *')].filter(e=>[...e.attributes].some(a=>/^data-/i.test(a.name))).length,esc:[...document.querySelectorAll('#paper .t-embed-view svg, #paper .t-embed-view svg *')].filter(e=>[...e.attributes].some(a=>a.value.includes('\\\\'))).length,extra:[...document.querySelectorAll('#paper .t-embed-view svg *')].filter(e=>[...e.attributes].some(a=>REFUSED.includes(a.name.toLowerCase()))).length}}}})()", json!(REFUSED)))?;
        hover_click_all(&mut p, "#paper .t-embed, #paper .t-embed *")?;
        thread::sleep(Duration::from_millis(300));
        let ran = p.evaluate("window.__pwned||0")?.as_u64().unwrap_or(0);
        let stayed = p.evaluate(&format!("location.href==={}", json!(url)))? == true;
        let printed = p.evaluate(&format!("(()=>{{const REFUSED={};const d=new DOMParser().parseFromString(window.bento.printHtml(),'text/html');const all=[...d.querySelectorAll('.t-embed, .t-embed *')];return {{on:all.filter(e=>[...e.attributes].some(a=>/^on/i.test(a.name))).length,bad:d.querySelectorAll('.t-embed script, .t-embed foreignObject, .t-embed style, .t-embed a').length,js:all.filter(e=>[...e.attributes].some(a=>/javascript:/i.test(a.value))).length,data:d.querySelectorAll('.t-embed svg').length?[...d.querySelectorAll('.t-embed svg, .t-embed svg *')].filter(e=>[...e.attributes].some(a=>/^data-/i.test(a.name))).length:0,esc:[...d.querySelectorAll('.t-embed svg, .t-embed svg *')].filter(e=>[...e.attributes].some(a=>a.value.includes('\\\\'))).length,extra:[...d.querySelectorAll('.t-embed svg *')].filter(e=>[...e.attributes].some(a=>REFUSED.includes(a.name.toLowerCase()))).length}}}})()", json!(REFUSED)))?;
        let fetched = p
            .take_mock_log()
            .into_iter()
            .skip(before)
            .filter(|u| u.contains("rc.test"))
            .count();
        errors.extend(exceptions(&mut p));
        p.command("Page.close", json!({}))?;
        let clean = scan["svg"] == true
            && scan["on"] == 0
            && scan["js"] == 0
            && scan["bad"] == 0
            && scan["data"] == 0
            && ran == 0
            && fetched == 0
            && stayed
            && printed["on"] == 0
            && printed["bad"] == 0
            && printed["js"] == 0
            && printed["data"] == 0
            && scan["esc"] == 0
            && scan["extra"] == 0
            && printed["esc"] == 0
            && printed["extra"] == 0;
        check(&mut results, clean, format!("{name}: the picture still RENDERS ({}), no navigation on click ({stayed}), inert in the editor (on* {}, js/remote {}, data-* {}, escapes {}, refused attrs {}, script/foreign/style/a {}, ran {}, fetched {}) and in print (on* {}, {}, js {}, data-* {}, escapes {}, refused attrs {})",
            scan["svg"], scan["on"], scan["js"], scan["data"], scan["esc"], scan["extra"], scan["bad"], ran, fetched,
            printed["on"], printed["bad"], printed["js"], printed["data"], printed["esc"], printed["extra"]));
    }

    println!("\n3. a hostile footnote id in a FILE runs nothing");
    {
        let mut p = open(&browser, &url)?;
        let nid = format!("n1\" onmouseover=\"{}\" data-x=\"", RUN);
        let doc = json!({
            "format": "bento/type", "docId": "d-n", "title": "t",
            "footnotes": {&nid: "evil", "ok1": "fine"},
            "body": [{"id": "b1", "kind": "para", "text": "Hello world", "notes": [{"id": nid, "at": 2}, {"id": "ok1", "at": 5}]}]
        });
        p.evaluate(&format!(
            "window.bento.loadDoc({});true",
            json!(json!(doc).to_string())
        ))?;
        thread::sleep(Duration::from_millis(400));
        hover_click_all(&mut p, "#paper [data-note]")?;
        thread::sleep(Duration::from_millis(200));
        let r = p.evaluate("({markers:document.querySelectorAll('#paper [data-note]').length,on:[...document.querySelectorAll('#paper *')].filter(e=>[...e.attributes].some(a=>/^on/i.test(a.name))).length,ran:window.__pwned||0})")?;
        check(&mut results, r["markers"].as_u64().unwrap_or(0) >= 1 && r["on"] == 0 && r["ran"] == 0,
            format!("no handler and nothing runs; the ordinary note still renders (markers {}, on* {}, ran {})", r["markers"], r["on"], r["ran"]));
        errors.extend(exceptions(&mut p));
        p.command("Page.close", json!({}))?;
    }
    check(
        &mut results,
        errors.is_empty(),
        format!("no page errors ({})", errors.join(" | ")),
    );

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let total = results.len();
    if machine {
        println!(
            "{}",
            json!({"command":"test-type-sinks-browser","passed":passed,"checks":total,"failures":total-passed})
        );
    }
    println!("\n{passed}/{total} checks passed");
    if passed != total {
        return Err(invalid(format!("{} checks failed", total - passed)));
    }
    Ok(())
}
