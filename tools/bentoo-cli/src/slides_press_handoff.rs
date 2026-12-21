// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides Selecto -> Moveable handoff rig.
//! The original wrapper is pinned; every mouse event comes from Rust/CDP,
//! without Playwright or a JavaScript host process.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path, thread, time::Duration};

const SOURCE: &str = "scripts/test-slides-press-handoff-browser.mjs";
const PIN: &str = "47e193a961dba42d2b21b8a186c38f13aa5723786c31014244a6fed116196812";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
const LOAD: &str = r#"(()=>{const d=JSON.parse(JSON.stringify(window.bento.doc));const mk=(id,x,y,w,h)=>({id,type:'shape',shape:'rect',x,y,w,h,fill:'#88aadd',stroke:'none',strokeWidth:0,radius:0});d.slides=[{id:'ph-s1',background:'#ffffff',elements:[mk('bg',0,0,1280,720),mk('a',100,100,200,100)]}];window.bento.loadDoc(JSON.stringify(d));return true})()"#;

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
            "slides press-handoff original source changed; review its complete body before updating the pin",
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
        json!({"width":1440,"height":1000,"deviceScaleFactor":1,"mobile":false}),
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
    page.wait(
        "!!window.bento?.doc && document.querySelectorAll('.ed-sidebar .ed-thumb').length > 1",
    )?;
    page.take_events();
    Ok(page)
}

fn load(page: &mut Page) -> io::Result<()> {
    page.evaluate(LOAD)?;
    thread::sleep(Duration::from_millis(600));
    page.take_events();
    Ok(())
}

fn number(value: &Value, field: &str) -> io::Result<f64> {
    value[field]
        .as_f64()
        .ok_or_else(|| invalid(format!("stage geometry has no {field}")))
}

#[derive(Clone, Copy)]
struct Geometry {
    left: f64,
    top: f64,
    k: f64,
}

fn geometry(page: &mut Page) -> io::Result<Geometry> {
    let value = page.evaluate(
        "(()=>{const r=document.querySelector('.ed-stage-scale').getBoundingClientRect();return {left:r.left,top:r.top,k:r.width/window.bento.doc.size.width}})()",
    )?;
    Ok(Geometry {
        left: number(&value, "left")?,
        top: number(&value, "top")?,
        k: number(&value, "k")?,
    })
}

fn position(page: &mut Page, id: &str) -> io::Result<(f64, f64)> {
    let expression = format!(
        "(()=>{{const e=window.bento.doc.slides[0].elements.find(x=>x.id==={id});return e?[e.x,e.y]:null}})()",
        id = json!(id)
    );
    let value = page.evaluate(&expression)?;
    let pair = value
        .as_array()
        .ok_or_else(|| invalid(format!("element {id} has no position")))?;
    let x = pair
        .first()
        .and_then(Value::as_f64)
        .ok_or_else(|| invalid(format!("element {id} has no x")))?;
    let y = pair
        .get(1)
        .and_then(Value::as_f64)
        .ok_or_else(|| invalid(format!("element {id} has no y")))?;
    Ok((x, y))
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

fn mouse_move(page: &mut Page, x: f64, y: f64, buttons: u32) -> io::Result<()> {
    mouse_event(page, "mouseMoved", x, y, buttons)
}

fn move_steps(
    page: &mut Page,
    from: (f64, f64),
    to: (f64, f64),
    steps: usize,
    buttons: u32,
) -> io::Result<()> {
    for step in 1..=steps {
        let t = step as f64 / steps as f64;
        mouse_move(
            page,
            from.0 + (to.0 - from.0) * t,
            from.1 + (to.1 - from.1) * t,
            buttons,
        )?;
    }
    Ok(())
}

fn drag_from(page: &mut Page, sx: f64, sy: f64, dx: f64, dy: f64) -> io::Result<()> {
    let g = geometry(page)?;
    let x = g.left + sx * g.k;
    let y = g.top + sy * g.k;
    let mid = (x + (dx * g.k) / 2.0, y + (dy * g.k) / 2.0);
    let end = (x + dx * g.k, y + dy * g.k);
    mouse_move(page, x, y, 0)?;
    mouse_event(page, "mousePressed", x, y, 1)?;
    move_steps(page, (x, y), mid, 4, 1)?;
    move_steps(page, mid, end, 4, 1)?;
    mouse_event(page, "mouseReleased", end.0, end.1, 0)?;
    thread::sleep(Duration::from_millis(400));
    Ok(())
}

fn plain_click(page: &mut Page, sx: f64, sy: f64) -> io::Result<()> {
    let g = geometry(page)?;
    let x = g.left + sx * g.k;
    let y = g.top + sy * g.k;
    mouse_move(page, x, y, 0)?;
    mouse_event(page, "mousePressed", x, y, 1)?;
    mouse_event(page, "mouseReleased", x, y, 0)?;
    thread::sleep(Duration::from_millis(500));
    move_steps(page, (x, y), (x + 100.0 * g.k, y + 50.0 * g.k), 4, 0)?;
    thread::sleep(Duration::from_millis(300));
    Ok(())
}

fn drain_errors(page: &mut Page) -> Vec<String> {
    page.take_events()
        .into_iter()
        .filter(|event| event["method"] == "Runtime.exceptionThrown")
        .map(|event| event["params"]["exceptionDetails"].to_string())
        .collect()
}

fn error_message(label: &str, errors: &[String]) -> String {
    if errors.is_empty() {
        label.into()
    } else {
        format!(
            "{label} ({}{})",
            errors.len(),
            errors
                .first()
                .map(|error| format!(": {error}"))
                .unwrap_or_default()
        )
    }
}

fn display(value: f64) -> String {
    if (value - value.round()).abs() < 0.001 {
        format!("{}", value.round() as i64)
    } else {
        format!("{value:.2}")
    }
}

fn check(results: &mut Vec<(bool, String)>, condition: bool, message: String) {
    println!("  {}    {}", if condition { "ok" } else { "FAIL" }, message);
    results.push((condition, message));
}

fn run_scenarios(page: &mut Page) -> io::Result<Vec<(bool, String)>> {
    let mut results = Vec::new();

    println!("\npress on the backdrop and drag\n");
    load(page)?;
    drag_from(page, 700.0, 400.0, 100.0, 60.0)?;
    let errors = drain_errors(page);
    check(
        &mut results,
        errors.is_empty(),
        error_message("no page errors", &errors),
    );
    let (x, y) = position(page, "bg")?;
    check(
        &mut results,
        (x - 100.0).abs() < 3.0 && (y - 60.0).abs() < 3.0,
        format!(
            "the backdrop followed the pointer (now {}, {})",
            display(x),
            display(y)
        ),
    );

    println!("\na plain click selects without moving\n");
    load(page)?;
    plain_click(page, 700.0, 400.0)?;
    let (x, y) = position(page, "bg")?;
    check(
        &mut results,
        x == 0.0 && y == 0.0,
        format!(
            "the click left the backdrop in place ({}, {})",
            display(x),
            display(y)
        ),
    );
    let errors = drain_errors(page);
    check(
        &mut results,
        errors.is_empty(),
        error_message("no page errors", &errors),
    );

    println!("\npress on a small element and drag\n");
    load(page)?;
    drag_from(page, 150.0, 130.0, 200.0, 150.0)?;
    let errors = drain_errors(page);
    check(
        &mut results,
        errors.is_empty(),
        error_message("no page errors", &errors),
    );
    let (x, y) = position(page, "a")?;
    check(
        &mut results,
        (x - 300.0).abs() < 3.0 && (y - 250.0).abs() < 3.0,
        format!(
            "the element followed the pointer (now {}, {})",
            display(x),
            display(y)
        ),
    );
    Ok(results)
}

pub fn handles(command: &str) -> bool {
    command == "test-slides-press-handoff-browser"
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
                "command":"test-slides-press-handoff-browser",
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
            "{failed} slides press-handoff browser checks failed"
        )));
    }
    println!("slides Selecto -> Moveable handoff: press-drag moves the pressed shape and a click only selects");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_press_handoff_pins_the_complete_original() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(handles("test-slides-press-handoff-browser"));
        assert!(!handles("test-slides-drag-copy-browser"));
        assert_eq!(normalized_hash(&root.join(SOURCE)).unwrap(), PIN);
        assert!(LOAD.contains("window.bento.loadDoc"));
    }
}
