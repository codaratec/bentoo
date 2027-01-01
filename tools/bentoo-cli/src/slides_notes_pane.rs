// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The Bento authors
//! Native counterpart of the speaker-notes pane packaged editor rig.
//! The original wrapper is pinned; the packaged slides editor is driven over
//! CDP with real pointer and keyboard input, without Playwright, Node or a
//! JavaScript host process.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::Path,
    thread,
    time::{Duration, Instant},
};

const SOURCE: &str = "scripts/test-slides-notes-pane-browser.mjs";
const PIN: &str = "ca923d6faa53b6ae29ce34afd4ecc5832f0925f03d84a298e73f4879cde834a4";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}

fn normalized_hash(path: &Path) -> io::Result<String> {
    let source = fs::read_to_string(path)?;
    Ok(format!(
        "{:x}",
        Sha256::digest(source.replace("\r\n", "\n").as_bytes())
    ))
}

fn approve(root: &Path) -> io::Result<String> {
    if normalized_hash(&root.join(SOURCE))? != PIN {
        return Err(invalid(
            "slides notes-pane original source changed; review its complete body before updating the pin",
        ));
    }
    let shell = root.join(SHELL).canonicalize().map_err(|_| {
        invalid("slides packaged shell is missing; build it with bentoo build --app slides")
    })?;
    reqwest::Url::from_file_path(&shell)
        .map(|url| url.to_string())
        .map_err(|_| invalid("cannot form local shell URL"))
}

fn check(results: &mut Vec<(bool, String)>, condition: bool, message: impl Into<String>) {
    let message = message.into();
    println!("  {}    {}", if condition { "ok" } else { "FAIL" }, message);
    results.push((condition, message));
}

fn sleep(millis: u64) {
    thread::sleep(Duration::from_millis(millis));
}

fn js(template: &str, args: &[(&str, Value)]) -> String {
    let mut out = template.to_string();
    for (name, value) in args {
        out = out.replace(&format!("@@{name}@@"), &value.to_string());
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn mouse(
    page: &mut Page,
    kind: &str,
    x: f64,
    y: f64,
    button: &str,
    buttons: i32,
    modifiers: u32,
    click_count: i32,
) -> io::Result<()> {
    page.command(
        "Input.dispatchMouseEvent",
        json!({
            "type":kind,"x":x,"y":y,"button":button,"buttons":buttons,
            "clickCount":click_count,"pointerType":"mouse","modifiers":modifiers
        }),
    )?;
    Ok(())
}

fn click_at(page: &mut Page, x: f64, y: f64) -> io::Result<()> {
    mouse(page, "mouseMoved", x, y, "none", 0, 0, 1)?;
    mouse(page, "mousePressed", x, y, "left", 1, 0, 1)?;
    mouse(page, "mouseReleased", x, y, "left", 0, 0, 1)?;
    Ok(())
}

fn dblclick_at(page: &mut Page, x: f64, y: f64) -> io::Result<()> {
    mouse(page, "mouseMoved", x, y, "none", 0, 0, 1)?;
    for count in [1, 2] {
        mouse(page, "mousePressed", x, y, "left", 1, 0, count)?;
        mouse(page, "mouseReleased", x, y, "left", 0, 0, count)?;
    }
    Ok(())
}

fn drag(
    page: &mut Page,
    from: (f64, f64),
    to: (f64, f64),
    steps: u32,
) -> io::Result<()> {
    mouse(page, "mouseMoved", from.0, from.1, "none", 0, 0, 1)?;
    mouse(page, "mousePressed", from.0, from.1, "left", 1, 0, 1)?;
    for step in 1..=steps {
        let t = f64::from(step) / f64::from(steps);
        mouse(
            page,
            "mouseMoved",
            from.0 + (to.0 - from.0) * t,
            from.1 + (to.1 - from.1) * t,
            "left",
            1,
            0,
            1,
        )?;
    }
    mouse(page, "mouseReleased", to.0, to.1, "left", 0, 0, 1)?;
    Ok(())
}

fn center(page: &mut Page, expression: &str) -> io::Result<Option<(f64, f64)>> {
    let value = page.evaluate(&format!(
        "(()=>{{const e={expression};if(!e)return null;e.scrollIntoView({{block:'center',inline:'nearest'}});const r=e.getBoundingClientRect();if(!r.width||!r.height)return null;return {{x:r.x+r.width/2,y:r.y+r.height/2}}}})()"
    ))?;
    Ok(match (value["x"].as_f64(), value["y"].as_f64()) {
        (Some(x), Some(y)) => Some((x, y)),
        _ => None,
    })
}

fn click_expr(page: &mut Page, expression: &str, millis: u64) -> io::Result<()> {
    let until = Instant::now() + Duration::from_millis(millis);
    loop {
        if let Some((x, y)) = center(page, expression)? {
            return click_at(page, x, y);
        }
        if Instant::now() >= until {
            return Err(invalid(format!("missing element {expression}")));
        }
        sleep(50);
    }
}

fn click_selector(page: &mut Page, selector: &str) -> io::Result<()> {
    click_expr(
        page,
        &format!("document.querySelector({})", json!(selector)),
        4000,
    )
}

fn box_of(page: &mut Page, expression: &str) -> io::Result<Option<(f64, f64, f64, f64)>> {
    let value = page.evaluate(&format!(
        "(()=>{{const e={expression};if(!e)return null;const r=e.getBoundingClientRect();return {{x:r.x,y:r.y,w:r.width,h:r.height}}}})()"
    ))?;
    Ok(
        match (
            value["x"].as_f64(),
            value["y"].as_f64(),
            value["w"].as_f64(),
            value["h"].as_f64(),
        ) {
            (Some(x), Some(y), Some(w), Some(h)) => Some((x, y, w, h)),
            _ => None,
        },
    )
}

fn raw_key(page: &mut Page, name: &str, code: &str, vk: u32, modifiers: u32) -> io::Result<()> {
    page.command(
        "Input.dispatchKeyEvent",
        json!({
            "type":"rawKeyDown","key":name,"code":code,
            "windowsVirtualKeyCode":vk,"nativeVirtualKeyCode":vk,"modifiers":modifiers
        }),
    )?;
    page.command(
        "Input.dispatchKeyEvent",
        json!({
            "type":"keyUp","key":name,"code":code,
            "windowsVirtualKeyCode":vk,"nativeVirtualKeyCode":vk,"modifiers":0
        }),
    )?;
    Ok(())
}

fn enter(page: &mut Page) -> io::Result<()> {
    page.command(
        "Input.dispatchKeyEvent",
        json!({
            "type":"keyDown","key":"Enter","code":"Enter",
            "windowsVirtualKeyCode":13,"nativeVirtualKeyCode":13,"modifiers":0,
            "text":"\r","unmodifiedText":"\r"
        }),
    )?;
    page.command(
        "Input.dispatchKeyEvent",
        json!({
            "type":"keyUp","key":"Enter","code":"Enter",
            "windowsVirtualKeyCode":13,"nativeVirtualKeyCode":13,"modifiers":0
        }),
    )?;
    Ok(())
}

fn escape(page: &mut Page) -> io::Result<()> {
    raw_key(page, "Escape", "Escape", 27, 0)
}

fn type_text(page: &mut Page, text: &str) -> io::Result<()> {
    page.command("Input.insertText", json!({"text": text}))?;
    Ok(())
}

fn exceptions(page: &mut Page) -> Vec<String> {
    page.take_events()
        .into_iter()
        .filter(|event| event["method"] == "Runtime.exceptionThrown")
        .map(|event| {
            let details = &event["params"]["exceptionDetails"];
            details["exception"]["description"]
                .as_str()
                .or_else(|| details["text"].as_str())
                .unwrap_or("page error")
                .split('\n')
                .next()
                .unwrap_or("page error")
                .to_string()
        })
        .collect()
}

fn fresh(shell_url: &str, w: i64, h: i64) -> io::Result<(Browser, Page)> {
    let browser = Browser::launch()?;
    let mut page = browser.page()?;
    // Playwright lets a reload proceed past the editor's beforeunload guard;
    // the dialog is answered so the navigation is not cancelled.
    page.set_accept_dialogs(true);
    page.command("Page.enable", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command("Page.bringToFront", json!({}))?;
    let mobile = w < 700;
    page.command("Emulation.setLocaleOverride", json!({"locale":"en-US"}))?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":w,"height":h,"deviceScaleFactor":1,"mobile":mobile,"screenWidth":w,"screenHeight":h}),
    )?;
    if mobile {
        page.command(
            "Emulation.setTouchEmulationEnabled",
            json!({"enabled":true,"maxTouchPoints":1}),
        )?;
    }
    page.set_mock_routes(vec![])?;
    let nav = page.command("Page.navigate", json!({"url": shell_url}))?;
    if !nav["errorText"].is_null() {
        return Err(invalid(format!("navigation failed: {}", nav["errorText"])));
    }
    page.wait("!!window.bento?.doc && !!document.querySelector('.ed-notes-btn')")?;
    sleep(500);
    Ok((browser, page))
}

const GEOM_JS: &str = r#"(()=>{const r=(s)=>{const e=document.querySelector(s);if(!e)return null;const b=e.getBoundingClientRect();return {left:b.left,right:b.right,top:b.top,bottom:b.bottom,width:b.width,height:b.height}};const btn=document.querySelector('.ed-notes-btn'),t=r('.ed-notes-btn'),row=document.querySelector('.ed-corner-br');const hit=document.elementsFromPoint(t.left+t.width/2,t.top+t.height/2)[0];const clash=['.ed-present-pill','.ed-zoombar'].map((s)=>[s,r(s)]).filter(([,q])=>q&&t.left<q.right&&q.left<t.right&&t.top<q.bottom&&q.top<t.bottom).map(([s])=>s);return {pane:r('.ed-notespane').height,canvas:r('.ed-centre > .ed-canvas-wrap').height,centre:r('.ed-centre'),wrap:r('.ed-canvas-wrap'),row:r('.ed-corner-br'),btn:t,pill:r('.ed-present-pill'),zoom:r('.ed-zoombar'),onTop:btn.contains(hit),clash,first:row.firstElementChild===btn,shown:getComputedStyle(btn).visibility==='visible',expanded:btn.getAttribute('aria-expanded'),tag:btn.tagName,name:btn.getAttribute('aria-label'),controls:!!btn.getAttribute('aria-controls')&&btn.getAttribute('aria-controls')===document.querySelector('.ed-notespane').id,dot:getComputedStyle(btn,'::after').content!=='none',says:document.getElementById(btn.getAttribute('aria-describedby'))?.textContent,title:btn.title,tight:row.classList.contains('ed-corner-tight'),word:r('.ed-pill-main > span').width,showName:document.querySelector('.ed-pill-main').textContent}})()"#;

fn geom(page: &mut Page) -> io::Result<Value> {
    page.evaluate(GEOM_JS)
}

fn nv(value: &Value, field: &str) -> f64 {
    value[field].as_f64().unwrap_or(f64::NAN)
}

fn gn(value: &Value, group: &str, field: &str) -> f64 {
    value[group][field].as_f64().unwrap_or(f64::NAN)
}

fn sv(value: &Value, field: &str) -> String {
    value[field].as_str().unwrap_or("").to_string()
}

fn visible_selector(page: &mut Page, selector: &str) -> io::Result<bool> {
    let value = page.evaluate(&format!(
        "(()=>{{const e=document.querySelector({});if(!e)return false;const r=e.getBoundingClientRect();const s=getComputedStyle(e);return r.width>0&&r.height>0&&s.visibility!=='hidden'&&s.display!=='none'}})()",
        json!(selector)
    ))?;
    Ok(value == json!(true))
}

fn area_height(page: &mut Page) -> io::Result<f64> {
    Ok(box_of(page, "document.querySelector('.ed-notespane-text')")?
        .map(|(_, _, _, h)| h)
        .unwrap_or(f64::NAN))
}

fn pane_height(page: &mut Page) -> io::Result<f64> {
    Ok(page
        .evaluate("document.querySelector('.ed-notespane')?.getBoundingClientRect().height ?? -1")?
        .as_f64()
        .unwrap_or(f64::NAN))
}

fn wait_for(page: &mut Page, expression: &str) -> io::Result<()> {
    page.wait(expression)
}

pub fn handles(command: &str) -> bool {
    command == "test-slides-notes-pane-browser"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(io::Error::other(format!("unexpected argument: {other}"))),
        }
    }
    let shell_url = approve(root)?;
    let mut results: Vec<(bool, String)> = Vec::new();
    let mut errors: Vec<String> = Vec::new();

    println!("\n0. folded by default, the toggle in the bottom-end cluster\n");
    for (w, h) in [(1440i64, 900i64), (390, 844)] {
        let (browser, mut q) = fresh(&shell_url, w, h)?;
        let g = geom(&mut q)?;
        check(
            &mut results,
            nv(&g, "pane") == 0.0,
            format!(
                "{w}px: with no saved choice the pane starts folded, at zero height ({}px)",
                nv(&g, "pane")
            ),
        );
        check(
            &mut results,
            (nv(&g, "canvas") - gn(&g, "centre", "height")).abs() < 1.0,
            format!(
                "{w}px: and the canvas takes all of it ({} of {}px)",
                nv(&g, "canvas"),
                gn(&g, "centre", "height")
            ),
        );
        check(
            &mut results,
            g["shown"] == json!(true)
                && g["onTop"] == json!(true)
                && sv(&g, "tag") == "BUTTON"
                && sv(&g, "name") == "Speaker notes"
                && sv(&g, "expanded") == "false"
                && g["controls"] == json!(true),
            format!(
                "{w}px: a \"Speaker notes\" toggle button is on top at its own centre, and names the pane it controls ({}, expanded={}, on top {})",
                sv(&g, "name"),
                sv(&g, "expanded"),
                g["onTop"]
            ),
        );
        check(
            &mut results,
            g["first"] == json!(true)
                && (gn(&g, "btn", "top") - gn(&g, "pill", "top")).abs() < 1.0
                && (gn(&g, "btn", "bottom") - gn(&g, "zoom", "bottom")).abs() < 1.0
                && (gn(&g, "pill", "left") - gn(&g, "btn", "right") - 10.0).abs() < 1.0,
            format!(
                "{w}px: at the head of the bottom-end cluster, on the pills' line, 10px before Slideshow ({}px; tops {} / {})",
                (gn(&g, "pill", "left") - gn(&g, "btn", "right")).round(),
                gn(&g, "btn", "top"),
                gn(&g, "pill", "top")
            ),
        );
        check(
            &mut results,
            gn(&g, "wrap", "right") - gn(&g, "row", "right") < 40.0
                && gn(&g, "wrap", "bottom") - gn(&g, "row", "bottom") < 40.0,
            format!(
                "{w}px: the cluster is the canvas's bottom-end corner ({}px in, {}px up)",
                (gn(&g, "wrap", "right") - gn(&g, "row", "right")).round(),
                (gn(&g, "wrap", "bottom") - gn(&g, "row", "bottom")).round()
            ),
        );
        let clash: Vec<String> = g["clash"]
            .as_array()
            .map(|items| {
                items
                    .iter()
                    .map(|v| v.as_str().unwrap_or("").to_string())
                    .collect()
            })
            .unwrap_or_default();
        check(
            &mut results,
            clash.is_empty()
                && gn(&g, "row", "left") >= gn(&g, "wrap", "left")
                && gn(&g, "row", "right") <= gn(&g, "wrap", "right"),
            format!(
                "{w}px: clear of the Slideshow and zoom pills, the whole row inside the canvas ({}; row {}–{} in {}–{})",
                if clash.is_empty() {
                    "clear".to_string()
                } else {
                    clash.join(", ")
                },
                gn(&g, "row", "left").round(),
                gn(&g, "row", "right").round(),
                gn(&g, "wrap", "left").round(),
                gn(&g, "wrap", "right").round()
            ),
        );
        check(
            &mut results,
            g["tight"] == json!(false) && nv(&g, "word") > 20.0,
            format!(
                "{w}px: with room for the row, Slideshow keeps its word ({:.1}px)",
                nv(&g, "word")
            ),
        );
        let sizes = [
            gn(&g, "btn", "height"),
            gn(&g, "pill", "height"),
            gn(&g, "zoom", "height"),
        ];
        // The toggle, zoom bar and buttons are fixed 32px. The Slideshow pill
        // is content-sized: its 13px line box is 19px under Windows Segoe UI
        // (31px + 2px pill border = 33px) against 18px on the macOS system
        // font, so it is held within 1.5px of the 32px circle.
        check(
            &mut results,
            (sizes[0] - 32.0).abs() < 0.5
                && (sizes[2] - 32.0).abs() < 0.5
                && (sizes[1] - sizes[0]).abs() < 1.5
                && (gn(&g, "btn", "width") - 32.0).abs() < 0.5,
            format!(
                "{w}px: the toggle is a circle as tall as the Slideshow and zoom pills ({}×{}px)",
                gn(&g, "btn", "width"),
                sizes
                    .iter()
                    .map(|x| format!("{x}"))
                    .collect::<Vec<_>>()
                    .join(" / ")
            ),
        );
        check(
            &mut results,
            g["dot"] == json!(true)
                && sv(&g, "says") == "This slide has notes"
                && sv(&g, "title") == "Show speaker notes · This slide has notes",
            format!(
                "{w}px: its dot says the slide has notes, and so do its description and its tooltip (dot {}, \"{}\", \"{}\")",
                g["dot"],
                sv(&g, "says"),
                sv(&g, "title")
            ),
        );
        if w < 700 {
            let taps = q.evaluate(
                r#"(()=>{const t=document.querySelector('.ed-notes-btn'),r=t.getBoundingClientRect(),x=r.left+r.width/2,y=r.top+r.height/2;const pill=document.querySelector('.ed-present-pill'),pr=pill.getBoundingClientRect();const top=(x,y)=>document.elementsFromPoint(x,y)[0];return {above:t.contains(top(x,r.top-5.5)),below:t.contains(top(x,r.bottom+5.5)),before:t.contains(top(r.left-5.5,y)),after:t.contains(top(r.right+5.5,y)),span:Math.round(r.height+12),beyond:t.contains(top(x,r.top-7.5))||t.contains(top(r.left-7.5,y)),pillEdge:pill.contains(top(pr.left+1,y))&&pill.contains(top(pr.left+8,pr.top+3))&&pill.contains(top(pr.left+8,pr.bottom-3))}})()"#,
            )?;
            let all = ["above", "below", "before", "after"]
                .iter()
                .all(|key| taps[*key] == json!(true));
            check(
                &mut results,
                all && taps["beyond"] == json!(false),
                format!(
                    "{w}px: a {}px tap area (5.5px beyond each edge of the circle still hits it, 7.5px does not)",
                    taps["span"]
                ),
            );
            check(
                &mut results,
                taps["pillEdge"] == json!(true),
                format!("{w}px: and the Slideshow pill beside it keeps its own edge"),
            );
        }
        click_selector(&mut q, ".ed-notes-btn")?;
        sleep(400);
        let o = geom(&mut q)?;
        let ah = area_height(&mut q)?;
        check(
            &mut results,
            (ah - 84.0).abs() < 2.0
                && nv(&o, "pane") > 84.0
                && (nv(&g, "canvas") - nv(&o, "canvas") - nv(&o, "pane")).abs() < 1.0,
            format!(
                "{w}px: the toggle opens the pane at the saved height (text {ah}px, pane {}px, canvas {} → {})",
                nv(&o, "pane"),
                nv(&g, "canvas"),
                nv(&o, "canvas")
            ),
        );
        check(
            &mut results,
            o["shown"] == json!(true)
                && o["onTop"] == json!(true)
                && sv(&o, "expanded") == "true"
                && (gn(&o, "btn", "left") - gn(&g, "btn", "left")).abs() < 0.5
                && ((gn(&o, "wrap", "bottom") - gn(&o, "btn", "bottom"))
                    - (gn(&g, "wrap", "bottom") - gn(&g, "btn", "bottom")))
                .abs()
                    < 0.5,
            format!(
                "{w}px: and stays where it was in its corner, now pressed (expanded={}, x {} → {})",
                sv(&o, "expanded"),
                gn(&g, "btn", "left"),
                gn(&o, "btn", "left")
            ),
        );
        check(
            &mut results,
            o["dot"] == json!(false)
                && sv(&o, "title") == "Hide speaker notes · This slide has notes",
            format!(
                "{w}px: open, the notes are on screen and the dot steps aside (\"{}\")",
                sv(&o, "title")
            ),
        );
        q.evaluate("(window.__preReload=1)===1")?;
        q.command("Page.reload", json!({}))?;
        wait_for(
            &mut q,
            "!window.__preReload && !!window.bento?.doc && !!document.querySelector('.ed-notes-btn')",
        )?;
        sleep(300);
        let r = geom(&mut q)?;
        check(
            &mut results,
            nv(&r, "pane") > 84.0,
            format!("{w}px: open holds across a reload"),
        );
        click_selector(&mut q, ".ed-notes-btn")?;
        sleep(400);
        let f = geom(&mut q)?;
        check(
            &mut results,
            nv(&f, "pane") == 0.0
                && sv(&f, "expanded") == "false"
                && f["onTop"] == json!(true),
            format!(
                "{w}px: the same toggle folds it again (pane {}px, expanded={})",
                nv(&f, "pane"),
                sv(&f, "expanded")
            ),
        );
        errors.extend(exceptions(&mut q));
        let _ = q.command("Page.close", json!({}));
        drop(browser);
    }

    {
        let (browser, mut q) = fresh(&shell_url, 320, 568)?;
        let g = geom(&mut q)?;
        let clash: Vec<String> = g["clash"]
            .as_array()
            .map(|items| {
                items
                    .iter()
                    .map(|v| v.as_str().unwrap_or("").to_string())
                    .collect()
            })
            .unwrap_or_default();
        check(
            &mut results,
            gn(&g, "row", "left") >= gn(&g, "wrap", "left")
                && gn(&g, "row", "right") <= gn(&g, "wrap", "right")
                && clash.is_empty()
                && g["onTop"] == json!(true),
            format!(
                "320px: the whole row fits inside the canvas (row {}–{} in {}–{})",
                gn(&g, "row", "left").round(),
                gn(&g, "row", "right").round(),
                gn(&g, "wrap", "left").round(),
                gn(&g, "wrap", "right").round()
            ),
        );
        check(
            &mut results,
            g["tight"] == json!(true)
                && nv(&g, "word") <= 1.0
                && sv(&g, "showName") == "Slideshow",
            format!(
                "320px: Slideshow drops its visible word and keeps its name ({:.0}px wide, \"{}\")",
                nv(&g, "word"),
                sv(&g, "showName")
            ),
        );
        check(
            &mut results,
            (gn(&g, "btn", "top") - gn(&g, "pill", "top")).abs() < 1.0
                && (gn(&g, "btn", "height") - gn(&g, "pill", "height")).abs() < 0.5,
            format!(
                "320px: on one line (tops {} / {})",
                gn(&g, "btn", "top"),
                gn(&g, "pill", "top")
            ),
        );
        q.command(
            "Emulation.setDeviceMetricsOverride",
            json!({"width":390,"height":844,"deviceScaleFactor":1,"mobile":true,"screenWidth":390,"screenHeight":844}),
        )?;
        sleep(300);
        let back = geom(&mut q)?;
        check(
            &mut results,
            back["tight"] == json!(false) && nv(&back, "word") > 20.0,
            format!(
                "and at 390px the word is back ({:.1}px)",
                nv(&back, "word")
            ),
        );
        errors.extend(exceptions(&mut q));
        let _ = q.command("Page.close", json!({}));
        drop(browser);
    }

    {
        let (browser, mut q) = fresh(&shell_url, 1440, 900)?;
        let mid = q.evaluate(
            "new Promise((res)=>{document.querySelector('.ed-notes-btn').click();setTimeout(()=>res(document.querySelector('.ed-notespane').getBoundingClientRect().height),80)})",
        )?;
        let mid = mid.as_f64().unwrap_or(f64::NAN);
        check(
            &mut results,
            mid > 2.0 && mid < 120.0,
            format!("the fold animates (pane {mid:.1}px at 80ms)"),
        );
        sleep(400);
        click_selector(&mut q, ".ed-notespane-head")?;
        sleep(400);
        let folded = pane_height(&mut q)?;
        check(
            &mut results,
            folded == 0.0,
            "the header folds it back to nothing",
        );
        q.command(
            "Emulation.setEmulatedMedia",
            json!({"media":"screen","features":[{"name":"prefers-reduced-motion","value":"reduce"}]}),
        )?;
        let snap = q.evaluate(
            "new Promise((res)=>{document.querySelector('.ed-notes-btn').click();requestAnimationFrame(()=>res(document.querySelector('.ed-notespane').getBoundingClientRect().height))})",
        )?;
        let snap = snap.as_f64().unwrap_or(f64::NAN);
        check(
            &mut results,
            snap > 100.0,
            format!("under reduced motion it opens at once ({snap}px on the next frame)"),
        );
        click_selector(&mut q, ".ed-notes-toggle")?;
        sleep(100);
        q.evaluate("(()=>{document.querySelector('.ed-pill-main')?.focus();return true})()")?;
        raw_key(&mut q, "Tab", "Tab", 9, 8)?;
        let ring = q.evaluate(
            "(()=>{const b=document.querySelector('.ed-notes-btn'),cs=getComputedStyle(b);return {on:document.activeElement===b&&b.matches(':focus-visible'),w:cs.outlineWidth,style:cs.outlineStyle}})()",
        )?;
        let width = ring["w"]
            .as_str()
            .unwrap_or("0")
            .trim_end_matches("px")
            .parse::<f64>()
            .unwrap_or(0.0);
        check(
            &mut results,
            ring["on"] == json!(true) && ring["style"] == json!("solid") && width >= 2.0,
            format!(
                "Shift+Tab from Slideshow lands on the toggle, with a focus ring ({} {})",
                ring["w"], ring["style"]
            ),
        );
        enter(&mut q)?;
        sleep(100);
        let caret_in_notes = q.evaluate(
            "!!document.activeElement?.classList.contains('ed-notespane-text')",
        )?;
        check(
            &mut results,
            caret_in_notes == json!(true),
            "Enter on the toggle opens the notes with the caret in them",
        );
        q.evaluate("(()=>{document.querySelector('.ed-pill-main')?.focus();return true})()")?;
        raw_key(&mut q, "Tab", "Tab", 9, 8)?;
        enter(&mut q)?;
        sleep(100);
        let focus_stays = q.evaluate(
            "!!document.activeElement?.classList.contains('ed-notes-btn') && document.querySelector('.ed-notespane').classList.contains('closed')",
        )?;
        check(
            &mut results,
            focus_stays == json!(true),
            "Enter on it again folds them, and the focus stays on the toggle",
        );
        errors.extend(exceptions(&mut q));
        let _ = q.command("Page.close", json!({}));
        drop(browser);
    }

    println!("\nthe notes pane in the editor\n");
    let (browser, mut page) = fresh(&shell_url, 1440, 1000)?;
    let outcome = (|| -> io::Result<()> {
        let box_el = json!({
            "id":"box","type":"shape","shape":"rect","x":200,"y":200,"w":300,"h":200,
            "rotation":0,"opacity":1,"fill":"#5E7699"
        });
        page.evaluate(&js(
            r#"((slides)=>{const d=JSON.parse(JSON.stringify(window.bento.doc));d.slides=slides;window.bento.loadDoc(JSON.stringify(d));return true})(@@slides@@)"#,
            &[("slides", json!([
                {"id":"s1","background":"#ffffff","notes":"First slide notes","elements":[box_el]},
                {"id":"s2","background":"#ffffff","notes":"Second slide notes","elements":[]}
            ]))],
        ))?;
        sleep(400);
        click_selector(&mut page, ".ed-notes-btn")?;
        sleep(400);

        let notes = |page: &mut Page, i: usize| -> io::Result<String> {
            let value = page.evaluate(&format!("window.bento.doc.slides[{i}].notes ?? ''"))?;
            Ok(value.as_str().unwrap_or("").to_string())
        };
        let area_value = |page: &mut Page| -> io::Result<String> {
            let value = page.evaluate("document.querySelector('.ed-notespane-text')?.value ?? ''")?;
            Ok(value.as_str().unwrap_or("").to_string())
        };
        let thumb = |page: &mut Page, i: usize, wait: u64| -> io::Result<()> {
            click_expr(
                page,
                &format!("document.querySelectorAll('.ed-sidebar .ed-thumb')[{i}]"),
                4000,
            )?;
            sleep(wait);
            Ok(())
        };

        println!("\n1. on screen with an element selected; not in the inspector\n");
        let (bx, by, bw, bh) = box_of(
            &mut page,
            "document.querySelector('.ed-stage-scale [data-el-id=\"box\"]')",
        )?
        .ok_or_else(|| invalid("missing box"))?;
        click_at(&mut page, bx + bw / 2.0, by + bh / 2.0)?;
        sleep(250);
        let selected = page.evaluate("window.bento.selection.length")?;
        check(
            &mut results,
            selected == json!(1),
            "an element is selected",
        );
        let visible = visible_selector(&mut page, ".ed-notespane-text")?;
        let value = area_value(&mut page)?;
        check(
            &mut results,
            visible && value == "First slide notes",
            "its slide's notes are on screen",
        );
        escape(&mut page)?;
        sleep(250);
        let textareas = page.evaluate("document.querySelectorAll('.ed-props textarea').length")?;
        check(
            &mut results,
            textareas == json!(0),
            "and the inspector no longer carries a notes field",
        );
        click_at(&mut page, bx + bw / 2.0, by + bh / 2.0)?;
        sleep(250);
        click_selector(&mut page, ".ed-notes-btn")?;
        sleep(350);
        let selected = page.evaluate("window.bento.selection.length")?;
        check(
            &mut results,
            selected == json!(1) && !visible_selector(&mut page, ".ed-notespane-text")?,
            "folding from the toggle leaves the selection alone",
        );
        click_selector(&mut page, ".ed-notes-btn")?;
        sleep(350);
        let selected = page.evaluate("window.bento.selection.length")?;
        check(
            &mut results,
            selected == json!(1) && visible_selector(&mut page, ".ed-notespane-text")?,
            "and so does opening",
        );
        escape(&mut page)?;
        sleep(250);

        println!("\n2. the pane follows the current slide\n");
        thumb(&mut page, 1, 250)?;
        check(
            &mut results,
            area_value(&mut page)? == "Second slide notes",
            "the pane follows the current slide",
        );

        println!("\n3. typing, one undo\n");
        click_selector(&mut page, ".ed-notespane-text")?;
        raw_key(&mut page, "End", "End", 35, 0)?;
        type_text(&mut page, " — added")?;
        {
            let (sx, sy, _, _) = box_of(&mut page, "document.querySelector('.ed-stage')")?
                .ok_or_else(|| invalid("missing stage"))?;
            click_at(&mut page, sx + 5.0, sy + 5.0)?;
        }
        sleep(250);
        let n1 = notes(&mut page, 1)?;
        check(
            &mut results,
            n1 == "Second slide notes — added",
            "typing writes the slide's notes",
        );
        raw_key(&mut page, "z", "KeyZ", 90, 2)?;
        sleep(250);
        let n1 = notes(&mut page, 1)?;
        check(
            &mut results,
            n1 == "Second slide notes",
            "one undo takes the whole burst back",
        );
        check(
            &mut results,
            area_value(&mut page)? == "Second slide notes",
            "and the pane shows it",
        );

        println!("\n4. switching slides with the caret in the field\n");
        click_selector(&mut page, ".ed-notespane-text")?;
        raw_key(&mut page, "End", "End", 35, 0)?;
        type_text(&mut page, " X")?;
        thumb(&mut page, 0, 300)?;
        check(
            &mut results,
            notes(&mut page, 1)? == "Second slide notes X",
            "the text stays on the slide it was typed into",
        );
        check(
            &mut results,
            notes(&mut page, 0)? == "First slide notes",
            "and does not land on the next one",
        );
        check(
            &mut results,
            area_value(&mut page)? == "First slide notes",
            "once the caret leaves, the pane shows the new slide",
        );

        println!("\n5. edges, the field, the grip\n");
        let geo = page.evaluate(
            r#"(()=>{const r=(s)=>{const b=document.querySelector(s).getBoundingClientRect();return {left:b.left,right:b.right,top:b.top,bottom:b.bottom,width:b.width,height:b.height}};const pane=r('.ed-notespane'),side=r('.ed-sidebar'),props=r('.ed-props'),a=document.querySelector('.ed-notespane-text'),cs=getComputedStyle(a);return {left:pane.left-side.right,right:props.left-pane.right,resize:cs.resize,border:cs.borderTopWidth,bg:cs.backgroundColor}})()"#,
        )?;
        check(
            &mut results,
            nv(&geo, "left").abs() < 1.0 && nv(&geo, "right").abs() < 1.0,
            format!(
                "the pane meets both side panels (gaps {:.1} / {:.1}px)",
                nv(&geo, "left"),
                nv(&geo, "right")
            ),
        );
        check(
            &mut results,
            sv(&geo, "resize") == "none"
                && sv(&geo, "border") == "1px"
                && sv(&geo, "bg") != "rgba(0, 0, 0, 0)",
            format!(
                "the text box is a field, with no resize corner ({}, {}, {})",
                sv(&geo, "resize"),
                sv(&geo, "border"),
                sv(&geo, "bg")
            ),
        );
        let h0 = area_height(&mut page)?;
        {
            let (gx, gy, _w, gh) = box_of(&mut page, "document.querySelector('.ed-notes-grip')")?
                .ok_or_else(|| invalid("missing grip"))?;
            drag(
                &mut page,
                (gx + 40.0, gy + gh / 2.0),
                (gx + 40.0, gy - 80.0),
                8,
            )?;
        }
        sleep(150);
        let h1 = area_height(&mut page)?;
        check(
            &mut results,
            h1 > h0 + 60.0,
            format!("dragging the pane's top edge up makes the notes taller ({h0} → {h1}px)"),
        );
        page.evaluate("(window.__preReload=1)===1")?;
        page.command("Page.reload", json!({}))?;
        wait_for(
            &mut page,
            "!window.__preReload && !!window.bento?.doc && !!document.querySelector('.ed-notespane-text')",
        )?;
        sleep(200);
        let hr = area_height(&mut page)?;
        check(
            &mut results,
            (hr - h1).abs() < 2.0,
            format!("the height holds across a reload ({h1} → {hr})"),
        );
        {
            let (gx, gy, _, _) = box_of(&mut page, "document.querySelector('.ed-notes-grip')")?
                .ok_or_else(|| invalid("missing grip"))?;
            dblclick_at(&mut page, gx + 20.0, gy + 3.0)?;
        }
        sleep(150);
        let reset = area_height(&mut page)?;
        check(
            &mut results,
            (reset - h0).abs() < 2.0,
            "a double-click on the edge resets it",
        );
        click_selector(&mut page, ".ed-notes-toggle")?;
        sleep(350);
        check(
            &mut results,
            !visible_selector(&mut page, ".ed-notespane-text")?,
            "the chevron folds the pane",
        );
        check(
            &mut results,
            !visible_selector(&mut page, ".ed-notes-toggle")?,
            "and goes with it, folded (the toggle reopens)",
        );
        page.evaluate(&js(
            r#"((slides)=>{const d=JSON.parse(JSON.stringify(window.bento.doc));d.slides=slides;window.bento.loadDoc(JSON.stringify(d));return true})(@@slides@@)"#,
            &[("slides", json!([
                {"id":"n1","background":"#ffffff","notes":"Has notes","elements":[]},
                {"id":"n2","background":"#ffffff","notes":"  ","elements":[]},
                {"id":"n3","background":"#ffffff","elements":[]}
            ]))],
        ))?;
        sleep(300);
        let dot = |page: &mut Page| -> io::Result<Value> {
            page.evaluate(
                "(()=>{const b=document.querySelector('.ed-notes-btn');return {drawn:getComputedStyle(b,'::after').content!=='none',says:document.getElementById(b.getAttribute('aria-describedby')).textContent,title:b.title}})()",
            )
        };
        let d1 = dot(&mut page)?;
        check(
            &mut results,
            d1["drawn"] == json!(true) && sv(&d1, "says") == "This slide has notes",
            format!(
                "folded on a slide with notes, the toggle carries the dot (\"{}\")",
                sv(&d1, "says")
            ),
        );
        thumb(&mut page, 1, 250)?;
        let d2 = dot(&mut page)?;
        check(
            &mut results,
            d2["drawn"] == json!(false)
                && sv(&d2, "says").is_empty()
                && sv(&d2, "title") == "Show speaker notes",
            format!(
                "on a slide whose notes are blank there is no dot, and nothing claims one (\"{}\")",
                sv(&d2, "title")
            ),
        );
        thumb(&mut page, 2, 250)?;
        check(
            &mut results,
            dot(&mut page)?["drawn"] == json!(false),
            "nor on a slide that has no notes field at all",
        );
        thumb(&mut page, 0, 250)?;
        check(
            &mut results,
            dot(&mut page)?["drawn"] == json!(true),
            "back on the first slide the dot is back",
        );
        thumb(&mut page, 2, 250)?;
        click_selector(&mut page, ".ed-notes-btn")?;
        sleep(350);
        check(
            &mut results,
            visible_selector(&mut page, ".ed-notespane-text")?,
            "and the toggle opens it again",
        );
        click_selector(&mut page, ".ed-notespane-text")?;
        type_text(&mut page, "now it has")?;
        click_selector(&mut page, ".ed-notes-btn")?;
        sleep(350);
        let d3 = dot(&mut page)?;
        let n2 = notes(&mut page, 2)?;
        check(
            &mut results,
            d3["drawn"] == json!(true)
                && sv(&d3, "says") == "This slide has notes"
                && n2 == "now it has",
            format!(
                "typing notes into it earns the dot once folded (\"{}\")",
                sv(&d3, "title")
            ),
        );
        click_selector(&mut page, ".ed-notes-btn")?;
        sleep(350);
        thumb(&mut page, 0, 250)?;

        println!("\n6. fold, reload\n");
        click_selector(&mut page, ".ed-notespane-head")?;
        sleep(350);
        check(
            &mut results,
            !visible_selector(&mut page, ".ed-notespane-text")?,
            "the header folds the pane",
        );
        page.evaluate("(window.__preReload=1)===1")?;
        page.command("Page.reload", json!({}))?;
        wait_for(
            &mut page,
            "!window.__preReload && !!window.bento?.doc && !!document.querySelector('.ed-notes-btn')",
        )?;
        sleep(200);
        check(
            &mut results,
            !visible_selector(&mut page, ".ed-notespane-text")?,
            "folded holds across a reload",
        );
        check(
            &mut results,
            pane_height(&mut page)? == 0.0,
            "at zero height",
        );
        let expanded = page.evaluate(
            "document.querySelector('.ed-notespane-head')?.getAttribute('aria-expanded')",
        )?;
        check(
            &mut results,
            expanded == json!("false"),
            "and says so to a screen reader",
        );
        Ok(())
    })();
    let outcome = match outcome {
        Ok(()) => Ok(()),
        Err(error) => Err(error),
    };
    if outcome.is_ok() {
        errors.extend(exceptions(&mut page));
        check(
            &mut results,
            errors.is_empty(),
            if errors.is_empty() {
                "no page errors".to_string()
            } else {
                format!("no page errors: {}", errors.join(" | "))
            },
        );
    }
    let _ = page.command("Page.close", json!({}));
    drop(browser);
    outcome?;

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let total = results.len();
    let failed = total - passed;
    if machine {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "command":"test-slides-notes-pane-browser",
                "original_source_sha256":PIN,
                "checks":total,
                "passed":passed,
                "failed":failed
            }))
            .map_err(invalid)?
        );
    }
    println!("\n{passed}/{total} checks passed");
    if failed > 0 {
        return Err(invalid(format!(
            "{failed} slides notes-pane browser checks failed"
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_slides_notes_pane_pins_the_complete_original() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(handles("test-slides-notes-pane-browser"));
        assert!(!handles("test-slides-insert-tools-browser"));
        assert_eq!(normalized_hash(&root.join(SOURCE)).unwrap(), PIN);
    }
}
