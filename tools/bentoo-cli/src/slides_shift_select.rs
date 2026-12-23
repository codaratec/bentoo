// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides shift-select browser rig.
//! The original wrapper is pinned; every click, drag, tap and key comes from
//! Rust/CDP, without Playwright or a JavaScript host process.
use crate::browser::{Browser, Page};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path, thread, time::Duration};

const SOURCE: &str = "scripts/test-slides-shift-select-browser.mjs";
const PIN: &str = "a9b710c6241520b1ccc82df8ac3453fe32b9b8ba628af60bcbd71fcd1bd6b5bd";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
const SHIFT: u32 = 8;
const LOAD_MAIN: &str = r#"(()=>{const d=JSON.parse(JSON.stringify(window.bento.doc));const box=(id,x,y,extra={})=>({id,type:'shape',shape:'rect',x,y,w:160,h:100,rotation:0,opacity:1,fill:'#5E7699',...extra});d.slides=[{id:'s1',background:'#ffffff',elements:[box('a',100,120),box('b',560,120),box('c',1020,120),box('l',100,440),box('g1',470,440,{groupId:'g'}),box('g2',650,440,{groupId:'g'}),box('r',1020,440)]}];window.bento.loadDoc(JSON.stringify(d));return true})()"#;
const LOAD_TOUCH: &str = r#"(()=>{const d=JSON.parse(JSON.stringify(window.bento.doc));const box=(id,x)=>({id,type:'shape',shape:'rect',x,y:120,w:160,h:100,rotation:0,opacity:1,fill:'#5E7699'});d.slides=[{id:'s1',background:'#ffffff',elements:[box('a',100),box('b',560),box('c',1020)]}];window.bento.loadDoc(JSON.stringify(d));return true})()"#;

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
            "slides shift-select original source changed; review its complete body before updating the pin",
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

fn arrive(browser: &Browser, shell: &str, touch: bool) -> io::Result<Page> {
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Page.bringToFront", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1440,"height":1000,"deviceScaleFactor":1,"mobile":false}),
    )?;
    if touch {
        page.command(
            "Emulation.setTouchEmulationEnabled",
            json!({"enabled":true,"maxTouchPoints":1}),
        )?;
    }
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
    page.wait("!!window.bento?.doc && !!document.querySelector('.ed-stage-scale [data-el-id]')")?;
    page.evaluate(if touch { LOAD_TOUCH } else { LOAD_MAIN })?;
    thread::sleep(Duration::from_millis(400));
    Ok(page)
}

fn key(
    page: &mut Page,
    kind: &str,
    name: &str,
    code: &str,
    vk: u32,
    modifiers: u32,
) -> io::Result<()> {
    page.command(
        "Input.dispatchKeyEvent",
        json!({"type":kind,"key":name,"code":code,
               "windowsVirtualKeyCode":vk,"nativeVirtualKeyCode":vk,"modifiers":modifiers}),
    )?;
    Ok(())
}

fn shift_down(page: &mut Page) -> io::Result<()> {
    key(page, "rawKeyDown", "Shift", "ShiftLeft", 16, SHIFT)
}

fn shift_up(page: &mut Page) -> io::Result<()> {
    key(page, "keyUp", "Shift", "ShiftLeft", 16, 0)
}

fn mouse(
    page: &mut Page,
    kind: &str,
    x: f64,
    y: f64,
    buttons: u32,
    modifiers: u32,
) -> io::Result<()> {
    page.command(
        "Input.dispatchMouseEvent",
        json!({
            "type":kind,
            "x":x,
            "y":y,
            "button":if kind == "mouseMoved" { "none" } else { "left" },
            "buttons":buttons,
            "modifiers":modifiers,
            "clickCount":1,
            "pointerType":"mouse"
        }),
    )?;
    Ok(())
}

fn centre(page: &mut Page, id: &str) -> io::Result<(f64, f64)> {
    let expression = format!(
        "(()=>{{const b=document.querySelector('.ed-stage-scale [data-el-id=\"{id}\"]')?.getBoundingClientRect();if(!b)return null;return {{x:b.x+b.width/2,y:b.y+b.height/2}}}})()"
    );
    let value = page.evaluate(&expression)?;
    let x = value["x"]
        .as_f64()
        .ok_or_else(|| invalid("element has no x"))?;
    let y = value["y"]
        .as_f64()
        .ok_or_else(|| invalid("element has no y"))?;
    Ok((x, y))
}

fn click(page: &mut Page, id: &str, shift: bool) -> io::Result<()> {
    let (x, y) = centre(page, id)?;
    let modifier = if shift { SHIFT } else { 0 };
    if shift {
        shift_down(page)?;
    }
    mouse(page, "mouseMoved", x, y, 0, modifier)?;
    mouse(page, "mousePressed", x, y, 1, modifier)?;
    mouse(page, "mouseReleased", x, y, 0, modifier)?;
    if shift {
        shift_up(page)?;
    }
    thread::sleep(Duration::from_millis(200));
    Ok(())
}

fn escape(page: &mut Page) -> io::Result<()> {
    key(page, "rawKeyDown", "Escape", "Escape", 27, 0)?;
    key(page, "keyUp", "Escape", "Escape", 27, 0)?;
    thread::sleep(Duration::from_millis(150));
    Ok(())
}

fn selected(page: &mut Page) -> io::Result<String> {
    let value = page.evaluate("window.bento.selection.slice().sort().join(',')")?;
    Ok(value.as_str().unwrap_or_default().to_string())
}

fn frame(page: &mut Page, id: &str) -> io::Result<(i64, i64)> {
    let quoted = json!(id).to_string();
    let expression = format!(
        "(()=>{{const e=window.bento.doc.slides[0].elements.find((e)=>e.id==={quoted});return e?{{x:e.x,y:e.y}}:null}})()"
    );
    let value = page.evaluate(&expression)?;
    Ok((
        value["x"].as_i64().unwrap_or_default(),
        value["y"].as_i64().unwrap_or_default(),
    ))
}

fn touch_press(page: &mut Page, id: &str, tap: bool) -> io::Result<()> {
    let (x, y) = centre(page, id)?;
    shift_down(page)?;
    if tap {
        page.command(
            "Input.dispatchTouchEvent",
            json!({"type":"touchStart","modifiers":SHIFT,"touchPoints":[{"x":x,"y":y,"id":0,"radiusX":1,"radiusY":1,"force":1}]}),
        )?;
        thread::sleep(Duration::from_millis(30));
        page.command(
            "Input.dispatchTouchEvent",
            json!({"type":"touchEnd","modifiers":SHIFT,"touchPoints":[]}),
        )?;
    } else {
        mouse(page, "mouseMoved", x, y, 0, SHIFT)?;
        mouse(page, "mousePressed", x, y, 1, SHIFT)?;
        mouse(page, "mouseReleased", x, y, 0, SHIFT)?;
    }
    shift_up(page)?;
    thread::sleep(Duration::from_millis(250));
    Ok(())
}

fn errors(page: &mut Page) -> Vec<String> {
    page.take_events()
        .into_iter()
        .filter(|event| event["method"] == "Runtime.exceptionThrown")
        .map(|event| event["params"]["exceptionDetails"].to_string())
        .collect()
}

fn check(results: &mut Vec<(bool, String)>, condition: bool, message: impl Into<String>) {
    let message = message.into();
    println!("  {}    {}", if condition { "ok" } else { "FAIL" }, message);
    results.push((condition, message));
}

fn run_scenarios(main: &mut Page, touch: &mut Page) -> io::Result<Vec<(bool, String)>> {
    let mut results = Vec::new();

    println!("\nshift-click inside the selection's box\n");
    click(main, "a", false)?;
    click(main, "c", true)?;
    let sel = selected(main)?;
    check(
        &mut results,
        sel == "a,c",
        format!("Shift-click outside the selection adds ({sel})"),
    );
    let (bx, by) = centre(main, "b")?;
    let covered = main.evaluate(&format!(
        "!!document.elementFromPoint({bx},{by})?.closest('.moveable-control-box')"
    ))?;
    check(
        &mut results,
        covered.as_bool().unwrap_or(false),
        "the precondition holds: the middle box is under the group area",
    );
    click(main, "b", true)?;
    let sel = selected(main)?;
    check(
        &mut results,
        sel == "a,b,c",
        format!("Shift-click inside the selection box adds the element there ({sel})"),
    );
    click(main, "a", true)?;
    let sel = selected(main)?;
    check(
        &mut results,
        sel == "b,c",
        format!("Shift-click on a selected element takes it out ({sel})"),
    );

    println!("\ngroups come and go whole\n");
    escape(main)?;
    click(main, "l", false)?;
    click(main, "r", true)?;
    click(main, "g1", true)?;
    let sel = selected(main)?;
    check(
        &mut results,
        sel == "g1,g2,l,r",
        format!("a grouped element inside the box comes in with its group ({sel})"),
    );
    click(main, "g2", true)?;
    let sel = selected(main)?;
    check(
        &mut results,
        sel == "l,r",
        format!("and goes out with its group ({sel})"),
    );

    println!("\nShift-drag on the selection\n");
    escape(main)?;
    click(main, "a", false)?;
    click(main, "c", true)?;
    click(main, "b", true)?;
    let before = frame(main, "b")?;
    let (px, py) = centre(main, "b")?;
    shift_down(main)?;
    mouse(main, "mouseMoved", px, py, 0, SHIFT)?;
    mouse(main, "mousePressed", px, py, 1, SHIFT)?;
    for step in 1..=8 {
        let x = px + 60.0 * step as f64 / 8.0;
        let y = py + 12.0 * step as f64 / 8.0;
        mouse(main, "mouseMoved", x, y, 1, SHIFT)?;
    }
    mouse(main, "mouseReleased", px + 60.0, py + 12.0, 0, SHIFT)?;
    shift_up(main)?;
    thread::sleep(Duration::from_millis(250));
    let after = frame(main, "b")?;
    check(
        &mut results,
        after.0 != before.0 && after.1 == before.1,
        format!(
            "Shift-drag moves the selection on one axis ({},{}) -> ({},{})",
            before.0, before.1, after.0, after.1
        ),
    );
    let sel = selected(main)?;
    check(
        &mut results,
        sel == "a,b,c",
        format!("and leaves the selection as it was ({sel})"),
    );

    println!("\nShift-tap, on a touch screen\n");
    touch_press(touch, "a", false)?;
    touch_press(touch, "c", false)?;
    let sel = selected(touch)?;
    check(
        &mut results,
        sel == "a,c",
        format!("touch: precondition, a and c selected ({sel})"),
    );
    touch_press(touch, "b", true)?;
    let sel = selected(touch)?;
    check(
        &mut results,
        sel == "a,b,c",
        format!("touch: Shift-tap inside the selection box adds the element there ({sel})"),
    );

    let mut found = errors(main);
    found.extend(errors(touch));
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
    command == "test-slides-shift-select-browser"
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
    let mut main = arrive(&browser, &shell, false)?;
    let mut touch = arrive(&browser, &shell, true)?;
    let results = run_scenarios(&mut main, &mut touch)?;
    touch.command("Page.close", json!({}))?;
    main.command("Page.close", json!({}))?;
    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let failed = results.len() - passed;
    if machine {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "command":"test-slides-shift-select-browser",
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
            "{failed} slides shift-select browser checks failed"
        )));
    }
    println!(
        "slides shift-click selection: inside-box toggle, groups, axis-locked drag and touch tap"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_shift_select_pins_the_complete_original() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(handles("test-slides-shift-select-browser"));
        assert!(!handles("test-slides-copy-slides-browser"));
        assert_eq!(normalized_hash(&root.join(SOURCE)).unwrap(), PIN);
        assert!(LOAD_MAIN.contains("groupId"));
        assert!(LOAD_TOUCH.contains("box('a',100)"));
    }
}
