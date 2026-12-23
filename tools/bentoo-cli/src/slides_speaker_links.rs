// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides speaker-view link-safety rig.
//! The original wrapper is pinned; popup attachment, anchor clicks and the
//! offline request audit come from Rust/CDP with no Playwright or JS host.
use crate::browser::{Browser, Page};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path, thread, time::Duration};

const SOURCE: &str = "scripts/test-slides-speaker-links-browser.mjs";
const PIN: &str = "496b7dee13368e0a668acbfd06c924fdf49b879e0058d6c4aec2c653c7c0963c";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
const BOOT: &str = "!!window.bento?.doc && !!document.querySelector('.ed-stage-scale')";
const LINK_ORIGIN: &str = "https://example.org/";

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
            "slides speaker-links original source changed; review its complete body before updating the pin",
        ));
    }
    let shell = root.join(SHELL).canonicalize().map_err(|_| {
        invalid("slides packaged shell is missing; build it with bentoo build --app slides")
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

fn exceptions(page: &mut Page) -> Vec<String> {
    page.take_events()
        .into_iter()
        .filter(|event| event["method"] == "Runtime.exceptionThrown")
        .map(|event| event["params"]["exceptionDetails"].to_string())
        .collect()
}

fn mouse(page: &mut Page, kind: &str, x: f64, y: f64, buttons: u32) -> io::Result<()> {
    page.command(
        "Input.dispatchMouseEvent",
        json!({"type":kind,"x":x,"y":y,"button":"left","buttons":buttons,"clickCount":1}),
    )?;
    Ok(())
}

fn click_selector(page: &mut Page, selector: &str) -> io::Result<bool> {
    let point = page.evaluate(&format!(
        "(()=>{{const e=document.querySelector({});if(!e)return null;const r=e.getBoundingClientRect();return {{x:r.x+r.width/2,y:r.y+r.height/2}}}})()",
        json!(selector)
    ))?;
    let Some(x) = point["x"].as_f64() else {
        return Ok(false);
    };
    let y = point["y"].as_f64().unwrap_or(0.0);
    mouse(page, "mouseMoved", x, y, 0)?;
    mouse(page, "mousePressed", x, y, 1)?;
    mouse(page, "mouseReleased", x, y, 0)?;
    Ok(true)
}

fn click_menu_text(page: &mut Page, selector: &str, text: &str) -> io::Result<bool> {
    let point = page.evaluate(&format!(
        "(()=>{{const e=[...document.querySelectorAll({})].find((x)=>x.textContent.trim()==={});if(!e)return null;const r=e.getBoundingClientRect();return {{x:r.x+r.width/2,y:r.y+r.height/2}}}})()",
        json!(selector),
        json!(text)
    ))?;
    let Some(x) = point["x"].as_f64() else {
        return Ok(false);
    };
    let y = point["y"].as_f64().unwrap_or(0.0);
    mouse(page, "mouseMoved", x, y, 0)?;
    mouse(page, "mousePressed", x, y, 1)?;
    mouse(page, "mouseReleased", x, y, 0)?;
    Ok(true)
}

fn block_http(page: &mut Page) -> io::Result<()> {
    page.command(
        "Fetch.enable",
        json!({"patterns":[
            {"urlPattern":"http://*","requestStage":"Request"},
            {"urlPattern":"https://*","requestStage":"Request"}
        ]}),
    )?;
    Ok(())
}

fn link_hits(page: &mut Page) -> usize {
    page.take_events()
        .into_iter()
        .filter(|event| {
            event["method"] == "Fetch.requestPaused"
                && event["params"]["request"]["url"]
                    .as_str()
                    .is_some_and(|url| url.starts_with(LINK_ORIGIN))
        })
        .count()
}

fn click_anchors(page: &mut Page) -> io::Result<()> {
    page.evaluate(
        "(()=>{document.querySelectorAll('a[href]').forEach((a)=>a.click());return true})()",
    )?;
    Ok(())
}

pub fn handles(command: &str) -> bool {
    command == "test-slides-speaker-links-browser"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(io::Error::other(format!("unexpected argument: {other}"))),
        }
    }
    let shell = approve(root)?;
    let browser = Browser::launch()?;
    let mut results = Vec::new();
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Page.bringToFront", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1440,"height":1000,"deviceScaleFactor":1,"mobile":false}),
    )?;
    block_http(&mut page)?;
    page.command("Page.navigate", json!({"url":shell}))?;
    page.wait(BOOT)?;
    let main_id = page.target_id()?;
    let loaded = page.evaluate(
        r##"(()=>{
            const link=(n)=>`<a href="https://example.org/${n}">https://example.org/${n}</a>`;
            const d=JSON.parse(JSON.stringify(window.bento.doc));
            const slide=(id,html)=>({id,background:'#ffffff',elements:[
                {id:'t'+id,type:'text',x:120,y:60,w:800,h:100,rotation:0,opacity:1,
                 html,fontSize:28,color:'#1E2A3A',align:'left'}]});
            d.slides=[slide('s1',link(1)),slide('s2',link(2))];
            return !!window.bento.loadDoc(JSON.stringify(d));
        })()"##,
    )?;
    if loaded != true {
        return Err(invalid("could not load the two-link deck"));
    }
    thread::sleep(Duration::from_millis(400));
    page.take_events();

    // Open speaker view in a popup through the real present menu.
    if !click_selector(&mut page, ".ed-present-pill .ed-pill-caret")? {
        return Err(invalid("missing .ed-present-pill .ed-pill-caret"));
    }
    thread::sleep(Duration::from_millis(100));
    if !click_menu_text(
        &mut page,
        ".ed-present-pill .ed-menu *",
        "Open speaker view",
    )? {
        return Err(invalid("missing Open speaker view menu item"));
    }
    // openSpeakerWindow calls window.open('', ...) — the popup starts at about:blank.
    let mut speaker = browser.wait_for_popup("", &main_id, 15)?;
    block_http(&mut speaker)?;

    // Put the main tab into presenting mode so the speaker previews advance.
    if !click_selector(&mut page, ".ed-present-pill .ed-pill-caret")? {
        return Err(invalid(
            "missing .ed-present-pill .ed-pill-caret on the second click",
        ));
    }
    thread::sleep(Duration::from_millis(100));
    if !click_menu_text(
        &mut page,
        ".ed-present-pill .ed-menu *",
        "Present in this tab",
    )? {
        return Err(invalid("missing Present in this tab menu item"));
    }
    speaker.wait("!!document.querySelector('.sv-btn[data-nav]')")?;
    thread::sleep(Duration::from_millis(1500));
    let start = speaker.evaluate("location.href")?;
    speaker.take_events();
    page.take_events();

    let anchors = speaker
        .evaluate("[...document.querySelectorAll('a[href]')].map((a)=>a.getAttribute('href'))")?;
    let anchor_count = anchors.as_array().map_or(0, Vec::len);
    check(
        &mut results,
        anchor_count >= 2,
        format!("the popup's previews hold real anchors ({anchor_count})"),
    );
    click_anchors(&mut speaker)?;
    // The grid view has its own anchors.
    speaker.evaluate(
        "(()=>{document.querySelector('.sv-btn[data-nav=\"grid\"]')?.click();return true})()",
    )?;
    thread::sleep(Duration::from_millis(500));
    click_anchors(&mut speaker)?;
    thread::sleep(Duration::from_millis(600));
    let end = speaker.evaluate("location.href")?;
    let hits = link_hits(&mut speaker) + link_hits(&mut page);
    let errs = exceptions(&mut speaker)
        .into_iter()
        .chain(exceptions(&mut page))
        .collect::<Vec<_>>();
    check(
        &mut results,
        end == start && hits == 0,
        format!("no click navigates the popup, nothing is requested ({hits} requests)"),
    );
    check(
        &mut results,
        errs.is_empty(),
        format!("no page errors {}", errs.join("; ")),
    );

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let total = results.len();
    if machine {
        println!(
            "{}",
            json!({"command":"test-slides-speaker-links-browser","passed":passed,"checks":total,"failures":total-passed})
        );
    } else {
        println!("\n{passed}/{total} checks");
    }
    if passed != total {
        let failed = total - passed;
        return Err(invalid(format!("{failed} checks failed")));
    }
    Ok(())
}
