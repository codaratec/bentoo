// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides select-tool browser rig.
//! The original wrapper is pinned; every key and pointer event comes from
//! Rust/CDP, without Playwright or a JavaScript host process.
use crate::browser::{Browser, Page};
use regex::Regex;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path, thread, time::Duration};

const SOURCE: &str = "scripts/test-slides-select-tool-browser.mjs";
const PIN: &str = "61551139cd8c7b32663e0914ea92da2d0a58a278e5c03d13a50df419f22049ea";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
const CTRL: u32 = 2;
const SHIFT: u32 = 8;
const LOAD: &str = r#"(()=>{const rect=(id,x,y,w,h)=>({id,type:'shape',shape:'rect',x,y,w,h,rotation:0,opacity:1,fill:'#e74c3c',stroke:'transparent',strokeWidth:0,radius:0});const d=JSON.parse(JSON.stringify(window.bento.doc));d.slides=[{id:'s1',background:'#ffffff',transition:'none',notes:'',elements:[rect('bg',0,0,1280,720),rect('a',200,200,160,100),rect('b',420,200,160,100),rect('c',640,200,160,100)]}];window.bento.loadDoc(JSON.stringify(d));return true})()"#;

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

fn approve(root: &Path) -> io::Result<(String, String)> {
    let source_hash = normalized_hash(&root.join(SOURCE))?;
    if source_hash != PIN {
        return Err(invalid(
            "slides select-tool original source changed; review its complete body before updating the pin",
        ));
    }
    let shell = root.join(SHELL).canonicalize().map_err(|_| {
        invalid(
            "slides packaged shell is missing; build it with bentoo build --app slides before running this rig",
        )
    })?;
    let shell_hash = format!("{:x}", Sha256::digest(fs::read(&shell)?));
    Ok((shell.to_string_lossy().into_owned(), shell_hash))
}

fn arrive(browser: &Browser, shell: &str) -> io::Result<Page> {
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1440,"height":900,"deviceScaleFactor":1,"mobile":false}),
    )?;
    page.command(
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source":"try{localStorage.setItem('bento-slideshow-started','1')}catch(e){}"}),
    )?;
    page.command(
        "Fetch.enable",
        json!({"patterns":[
            {"urlPattern":"http://*","requestStage":"Request"},
            {"urlPattern":"https://*","requestStage":"Request"}
        ]}),
    )?;
    let url =
        reqwest::Url::from_file_path(shell).map_err(|_| invalid("invalid packaged shell path"))?;
    page.command("Page.navigate", json!({"url":url.as_str()}))?;
    page.wait("!!window.bento?.doc && !!document.querySelector('.ed-stage-scale')")?;
    Ok(page)
}

fn key_event(
    page: &mut Page,
    kind: &str,
    key: &str,
    code: &str,
    number: u32,
    modifiers: u32,
    text: Option<&str>,
) -> io::Result<()> {
    let mut params = json!({
        "type":kind,
        "key":key,
        "code":code,
        "windowsVirtualKeyCode":number,
        "nativeVirtualKeyCode":number,
        "modifiers":modifiers
    });
    if let Some(value) = text {
        params["text"] = json!(value);
        params["unmodifiedText"] = json!(value);
    }
    page.command("Input.dispatchKeyEvent", params)?;
    Ok(())
}

fn press(
    page: &mut Page,
    key: &str,
    code: &str,
    number: u32,
    modifiers: u32,
    text: Option<&str>,
) -> io::Result<()> {
    let down = if text.is_some() {
        "keyDown"
    } else {
        "rawKeyDown"
    };
    key_event(page, down, key, code, number, modifiers, text)?;
    key_event(page, "keyUp", key, code, number, 0, None)
}

fn type_text(page: &mut Page, text: &str) -> io::Result<()> {
    for character in text.chars() {
        let value = character.to_string();
        let (key, code, number) = match character {
            'a'..='z' => (
                value.clone(),
                format!("Key{}", character.to_ascii_uppercase()),
                u32::from(character) - u32::from('a') + 65,
            ),
            ' ' => (" ".into(), "Space".into(), 32),
            other => return Err(invalid(format!("unsupported rig character: {other:?}"))),
        };
        press(page, &key, &code, number, 0, Some(&value))?;
    }
    Ok(())
}

fn mouse_event(page: &mut Page, kind: &str, x: f64, y: f64, buttons: u32) -> io::Result<()> {
    page.command(
        "Input.dispatchMouseEvent",
        json!({
            "type":kind,
            "x":x,
            "y":y,
            "button":if kind == "mouseMoved" { "none" } else { "left" },
            "buttons":buttons,
            "clickCount":1,
            "pointerType":"mouse"
        }),
    )?;
    Ok(())
}

fn at(page: &mut Page, x: f64, y: f64) -> io::Result<(f64, f64)> {
    let expression = format!(
        "(()=>{{const r=document.querySelector('.ed-stage-scale').getBoundingClientRect();const k=r.width/window.bento.doc.size.width;return [r.left+{x}*k,r.top+{y}*k]}})()"
    );
    let value = page.evaluate(&expression)?;
    let pair = value
        .as_array()
        .ok_or_else(|| invalid("stage point has no pair"))?;
    Ok((
        pair[0].as_f64().ok_or_else(|| invalid("point has no x"))?,
        pair[1].as_f64().ok_or_else(|| invalid("point has no y"))?,
    ))
}

fn drag(page: &mut Page, x0: f64, y0: f64, x1: f64, y1: f64, shift: bool) -> io::Result<()> {
    let (a, b) = at(page, x0, y0)?;
    let (c, d) = at(page, x1, y1)?;
    if shift {
        key_event(page, "rawKeyDown", "Shift", "ShiftLeft", 16, SHIFT, None)?;
    }
    mouse_event(page, "mouseMoved", a, b, 0)?;
    mouse_event(page, "mousePressed", a, b, 1)?;
    for step in 1..=4 {
        let t = step as f64 / 4.0;
        mouse_event(
            page,
            "mouseMoved",
            a + ((a + c) / 2.0 - a) * t,
            b + ((b + d) / 2.0 - b) * t,
            1,
        )?;
    }
    for step in 1..=6 {
        let t = step as f64 / 6.0;
        mouse_event(
            page,
            "mouseMoved",
            (a + c) / 2.0 + (c - (a + c) / 2.0) * t,
            (b + d) / 2.0 + (d - (b + d) / 2.0) * t,
            1,
        )?;
    }
    mouse_event(page, "mouseReleased", c, d, 0)?;
    if shift {
        key_event(page, "keyUp", "Shift", "ShiftLeft", 16, 0, None)?;
    }
    thread::sleep(Duration::from_millis(350));
    Ok(())
}

fn click_at(page: &mut Page, x: f64, y: f64) -> io::Result<()> {
    let (a, b) = at(page, x, y)?;
    mouse_event(page, "mouseMoved", a, b, 0)?;
    mouse_event(page, "mousePressed", a, b, 1)?;
    mouse_event(page, "mouseReleased", a, b, 0)?;
    thread::sleep(Duration::from_millis(300));
    Ok(())
}

fn pressed(page: &mut Page) -> io::Result<String> {
    let value = page.evaluate(
        "[...document.querySelectorAll('.ed-topbar [aria-pressed=\"true\"]')].map((b)=>b.dataset.cmd||b.className)",
    )?;
    Ok(serde_json::to_string(&value).unwrap_or_default())
}

fn pos(page: &mut Page, id: &str) -> io::Result<String> {
    let expression = format!(
        "(()=>{{const e=window.bento.doc.slides[0].elements.find((x)=>x.id==={id});return `${{e.x}},${{e.y}}`}})()",
        id = json!(id)
    );
    Ok(page.evaluate(&expression)?.as_str().unwrap_or("").into())
}

fn positions(page: &mut Page, ids: &[&str]) -> io::Result<String> {
    let mut out = Vec::new();
    for id in ids {
        out.push(pos(page, id)?);
    }
    Ok(out.join(" "))
}

fn selection(page: &mut Page) -> io::Result<Vec<String>> {
    let value = page.evaluate("window.bento.selection")?;
    Ok(value
        .as_array()
        .unwrap_or(&Vec::new())
        .iter()
        .filter_map(|v| v.as_str().map(str::to_string))
        .collect())
}

fn selection_sorted(page: &mut Page) -> io::Result<String> {
    let mut list = selection(page)?;
    list.sort();
    Ok(list.join(","))
}

fn check(results: &mut Vec<(bool, String)>, condition: bool, message: impl Into<String>) {
    let message = message.into();
    println!("  {}    {}", if condition { "ok" } else { "FAIL" }, message);
    results.push((condition, message));
}

fn errors(page: &mut Page) -> Vec<String> {
    page.take_events()
        .into_iter()
        .filter(|event| event["method"] == "Runtime.exceptionThrown")
        .map(|event| event["params"]["exceptionDetails"].to_string())
        .collect()
}

fn run_scenarios(page: &mut Page) -> io::Result<Vec<(bool, String)>> {
    let mut results = Vec::new();
    page.evaluate(LOAD)?;
    thread::sleep(Duration::from_millis(400));
    let ids = ["bg", "a", "b", "c"];
    let rest = "[\"tool-select\"]";

    // one tool pressed at a time
    let p0 = pressed(page)?;
    check(
        &mut results,
        p0 == rest,
        format!("V (Move) is pressed at rest ({p0})"),
    );
    press(page, "r", "KeyR", 82, 0, Some("r"))?;
    thread::sleep(Duration::from_millis(200));
    let pr = pressed(page)?;
    check(
        &mut results,
        pr.contains("tool-rect") && !pr.contains("tool-select"),
        format!("R arms and is pressed; V lets go ({pr})"),
    );
    press(page, "Escape", "Escape", 27, 0, None)?;
    thread::sleep(Duration::from_millis(200));
    let pe = pressed(page)?;
    check(
        &mut results,
        pe == rest,
        format!("Esc stands R down and V is pressed again ({pe})"),
    );

    // S: select only
    press(page, "s", "KeyS", 83, 0, Some("s"))?;
    thread::sleep(Duration::from_millis(200));
    let ps = pressed(page)?;
    check(
        &mut results,
        ps == "[\"tool-marquee\"]",
        format!("S presses the Select-only tool ({ps})"),
    );
    let before = positions(page, &ids)?;
    drag(page, 190.0, 190.0, 600.0, 320.0, false)?;
    let after = positions(page, &ids)?;
    check(
        &mut results,
        after == before,
        format!("a drag that starts on an element moves nothing ({before} → {after})"),
    );
    let s1 = selection_sorted(page)?;
    check(
        &mut results,
        s1 == "a,b",
        format!("…and selects what the box holds ({s1})"),
    );
    click_at(page, 700.0, 250.0)?;
    let sc = selection(page)?.join(",");
    check(
        &mut results,
        sc == "c",
        format!("a click selects the element under the pointer ({sc})"),
    );
    drag(page, 190.0, 190.0, 380.0, 320.0, true)?;
    let s2 = selection_sorted(page)?;
    check(
        &mut results,
        s2 == "a,c",
        format!("Shift-drag adds to the selection ({s2})"),
    );
    let stays = pressed(page)?;
    check(
        &mut results,
        stays == "[\"tool-marquee\"]",
        "the tool stays on across selections",
    );
    check(
        &mut results,
        positions(page, &["a", "b", "c"])?
            == before.split(' ').skip(1).collect::<Vec<_>>().join(" "),
        "still nothing moved",
    );
    press(page, "Escape", "Escape", 27, 0, None)?;
    thread::sleep(Duration::from_millis(150));
    let esc1 = selection(page)?.is_empty() && pressed(page)? == "[\"tool-marquee\"]";
    check(
        &mut results,
        esc1,
        "Esc first lets go of the selection, the tool stays",
    );
    press(page, "Escape", "Escape", 27, 0, None)?;
    thread::sleep(Duration::from_millis(150));
    let esc2 = pressed(page)?;
    check(
        &mut results,
        esc2 == rest,
        "a second Esc returns to Move (V)",
    );

    // ⌘K and the button
    press(page, "k", "KeyK", 75, CTRL, Some("k"))?;
    thread::sleep(Duration::from_millis(250));
    type_text(page, "select only")?;
    thread::sleep(Duration::from_millis(200));
    press(page, "Enter", "Enter", 13, 0, Some("\r"))?;
    thread::sleep(Duration::from_millis(250));
    let pk = pressed(page)?;
    check(
        &mut results,
        pk == "[\"tool-marquee\"]",
        "⌘K \"select only\" turns it on",
    );
    let btn = page.evaluate(
        "(()=>{const b=document.querySelector('.ed-topbar [data-cmd=\"tool-marquee\"]');return {label:b.getAttribute('aria-label')??'',title:b.title??'',icon:!!b.querySelector('svg')}})()",
    )?;
    let title = format!(
        "{}{}",
        btn["title"].as_str().unwrap_or(""),
        btn["label"].as_str().unwrap_or("")
    );
    let mark = Regex::new(r"S\b|\(S\)").unwrap();
    check(
        &mut results,
        btn["icon"].as_bool().unwrap_or(false) && mark.is_match(&title),
        format!("the topbar button carries its icon and its key ({title})"),
    );
    let click_tool =
        "(()=>{document.querySelector('.ed-topbar [data-cmd=\"tool-select\"]').click();return true})()";
    page.evaluate(click_tool)?;
    thread::sleep(Duration::from_millis(200));
    let pv = pressed(page)?;
    check(&mut results, pv == rest, "clicking Move goes back to V");

    // V: empty space marquees, an element moves
    let drop_bg = "(()=>{const d=JSON.parse(JSON.stringify(window.bento.doc));d.slides[0].elements=d.slides[0].elements.filter((e)=>e.id!=='bg');window.bento.loadDoc(JSON.stringify(d));return true})()";
    page.evaluate(drop_bg)?;
    thread::sleep(Duration::from_millis(400));
    let v0 = positions(page, &["a", "b"])?;
    drag(page, 150.0, 150.0, 600.0, 330.0, false)?;
    let vsel = selection_sorted(page)?;
    check(
        &mut results,
        positions(page, &["a", "b"])? == v0 && vsel == "a,b",
        format!("a drag from empty space marquees and moves nothing ({vsel})"),
    );
    click_at(page, 1000.0, 600.0)?;
    drag(page, 280.0, 250.0, 330.0, 300.0, false)?;
    let moved = pos(page, "a")?;
    check(
        &mut results,
        moved != "200,200",
        format!("a drag on an element moves it (a at {moved})"),
    );
    let found = errors(page);
    check(
        &mut results,
        found.is_empty(),
        if found.is_empty() {
            "no page errors".to_string()
        } else {
            format!("no page errors: {}", found.join(" | "))
        },
    );
    Ok(results)
}

pub fn handles(command: &str) -> bool {
    command == "test-slides-select-tool-browser"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(invalid(format!("unexpected argument: {other}"))),
        }
    }
    let (shell, shell_hash) = approve(root)?;
    let browser = Browser::launch()?;
    let mut page = arrive(&browser, &shell)?;
    let results = run_scenarios(&mut page)?;
    page.command("Page.close", json!({}))?;
    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let failed = results.len() - passed;
    if machine {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "command":"test-slides-select-tool-browser",
                "shell":shell,
                "shell_sha256":shell_hash,
                "original_source_sha256":PIN,
                "checks":results.len(),
                "passed":passed,
                "failed":failed
            }))
            .map_err(invalid)?
        );
    }
    println!("\n{passed}/{} checks passed", results.len());
    if failed > 0 {
        return Err(invalid(format!(
            "{failed} slides select-tool browser checks failed"
        )));
    }
    println!("slides tools: one pressed at a time, Select-only marquees without moving, V moves");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_select_tool_pins_the_complete_original() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(handles("test-slides-select-tool-browser"));
        assert!(!handles("test-slides-laser-release-browser"));
        assert_eq!(normalized_hash(&root.join(SOURCE)).unwrap(), PIN);
        assert!(!LOAD.contains("tool-marquee"));
        assert!(LOAD.contains("window.bento.loadDoc"));
    }
}
