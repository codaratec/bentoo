// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides hints browser rig. The original
//! wrapper is pinned; every assertion is driven through the real editor with
//! trusted Chrome/CDP mouse and key events, without Playwright or a JavaScript
//! host process.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path, thread, time::Duration};

const SOURCE: &str = "scripts/test-slides-hints-browser.mjs";
const PIN: &str = "25560c47c29121f04916f46775c29b1980302bd8cade48230c3c4fb1d2b8063a";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
const SHIFT: u32 = 8;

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
            "slides hints original source changed; review its complete body before updating the pin",
        ));
    }
    let shell = root.join(SHELL).canonicalize().map_err(|_| {
        invalid(
            "slides packaged shell is missing; build it with bentoo build --app slides --single before running this rig",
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
        "Fetch.enable",
        json!({"patterns":[
            {"urlPattern":"http://*","requestStage":"Request"},
            {"urlPattern":"https://*","requestStage":"Request"}
        ]}),
    )?;
    let url =
        reqwest::Url::from_file_path(shell).map_err(|_| invalid("invalid packaged shell path"))?;
    page.command("Page.navigate", json!({"url":url.as_str()}))?;
    page.wait("!!window.bento?.doc && !!document.querySelector('.ed-topbar')")?;
    if page.evaluate("(()=>{window.__bentoPageErrors=[];window.addEventListener('error',e=>window.__bentoPageErrors.push(String(e.message)));return true})()")? != true {
        return Err(invalid("hints rig could not install its page-error audit"));
    }
    thread::sleep(Duration::from_millis(400));
    Ok(page)
}

fn expression(selector: &str) -> String {
    serde_json::to_string(selector)
        .map_err(invalid)
        .unwrap_or_default()
}

fn center(page: &mut Page, selector: &str) -> io::Result<(f64, f64)> {
    let selector = expression(selector);
    let value = page.evaluate(&format!(
        "((s)=>{{const e=document.querySelector(s);if(!e)return null;const r=e.getBoundingClientRect();return {{x:r.x+r.width/2,y:r.y+r.height/2}}}})({selector})"
    ))?;
    let (Some(x), Some(y)) = (value["x"].as_f64(), value["y"].as_f64()) else {
        return Err(invalid(format!("{selector} has no visible box")));
    };
    Ok((x, y))
}

fn mouse_move(page: &mut Page, x: f64, y: f64) -> io::Result<()> {
    page.command(
        "Input.dispatchMouseEvent",
        json!({"type":"mouseMoved","x":x,"y":y}),
    )?;
    Ok(())
}

fn mouse_click(page: &mut Page, x: f64, y: f64, modifiers: u32) -> io::Result<()> {
    mouse_move(page, x, y)?;
    for kind in ["mousePressed", "mouseReleased"] {
        page.command(
            "Input.dispatchMouseEvent",
            json!({"type":kind,"x":x,"y":y,"button":"left",
                   "buttons":if kind == "mousePressed" { 1 } else { 0 },
                   "modifiers":if kind == "mousePressed" { modifiers } else { 0 },
                   "clickCount":1}),
        )?;
    }
    Ok(())
}

fn mouse_down_up(page: &mut Page, x: f64, y: f64) -> io::Result<()> {
    for kind in ["mousePressed", "mouseReleased"] {
        page.command(
            "Input.dispatchMouseEvent",
            json!({"type":kind,"x":x,"y":y,"button":"left",
                   "buttons":if kind == "mousePressed" { 1 } else { 0 },
                   "clickCount":1}),
        )?;
    }
    Ok(())
}

fn press(page: &mut Page, key: &str, code: &str, number: u32, modifiers: u32) -> io::Result<()> {
    for kind in ["rawKeyDown", "keyUp"] {
        page.command(
            "Input.dispatchKeyEvent",
            json!({"type":kind,"key":key,"code":code,
                   "windowsVirtualKeyCode":number,"nativeVirtualKeyCode":number,
                   "modifiers":if kind == "rawKeyDown" { modifiers } else { 0 }}),
        )?;
    }
    Ok(())
}

fn focus_selector(page: &mut Page, selector: &str) -> io::Result<()> {
    let selector = expression(selector);
    page.evaluate(&format!(
        "(()=>{{const e=document.querySelector({selector});if(!e)return false;e.focus();return true}})()"
    ))?;
    Ok(())
}

fn visible(page: &mut Page, selector: &str) -> io::Result<bool> {
    let selector = expression(selector);
    let value = page.evaluate(&format!(
        "((s)=>{{const e=document.querySelector(s);return !!e && !!(e.offsetWidth||e.offsetHeight||e.getClientRects().length)}})({selector})"
    ))?;
    Ok(value == true)
}

fn text_of(page: &mut Page, expression_text: &str) -> io::Result<String> {
    let value = page.evaluate(expression_text)?;
    Ok(value.as_str().unwrap_or_default().to_string())
}

fn count(page: &mut Page, selector: &str) -> io::Result<usize> {
    let selector = expression(selector);
    let value = page.evaluate(&format!("document.querySelectorAll({selector}).length"))?;
    Ok(value.as_u64().unwrap_or_default() as usize)
}

#[derive(Debug, PartialEq, Eq)]
struct Tip {
    text: String,
    keys: Vec<String>,
}

fn tip(page: &mut Page) -> io::Result<Option<Tip>> {
    let value = page.evaluate(
        "(()=>{const t=document.querySelector('.ed-tip');if(!t||t.hidden)return null;return {text:t.firstChild?.textContent??'',keys:[...t.querySelectorAll('kbd')].map(k=>k.textContent)}})()",
    )?;
    if value.is_null() {
        return Ok(None);
    }
    let text = value["text"]
        .as_str()
        .unwrap_or_default()
        .trim()
        .to_string();
    let keys = value["keys"]
        .as_array()
        .map(|rows| {
            rows.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    Ok(Some(Tip { text, keys }))
}

fn undo_attrs(page: &mut Page) -> io::Result<Value> {
    page.evaluate(
        r#"(()=>{const n=document.querySelector('.ed-topbar .ed-btn[data-cmd="undo"]');return n?{title:n.getAttribute('title'),label:n.getAttribute('aria-label'),hint:n.dataset.hint??null}:null})()"#,
    )
}

fn mod_key(page: &mut Page) -> io::Result<String> {
    if page.evaluate("navigator.platform.includes('Mac')")? == true {
        Ok("⌘".into())
    } else {
        Ok("Ctrl".into())
    }
}

fn strip_keys(title: &str) -> &str {
    match title.rfind('(') {
        Some(at) => title[..at].trim_end(),
        None => title,
    }
}

fn load_document(page: &mut Page) -> io::Result<()> {
    let expression = "(()=>{const d=JSON.parse(JSON.stringify(window.bento.doc));const txt=(id,x)=>({id,type:'text',x,y:100,w:400,h:100,rotation:0,opacity:1,html:id==='a'?'Quarterly results':'B',fontSize:32,color:'#1E2A3A'});d.slides=[{id:'s1',background:'#ffffff',notes:'',elements:[txt('a',100),txt('b',700)]}];window.bento.loadDoc(JSON.stringify(d));return true})()";
    if page.evaluate(expression)? != true {
        return Err(invalid("hints rig could not load its document"));
    }
    thread::sleep(Duration::from_millis(400));
    Ok(())
}

fn context_line(page: &mut Page) -> io::Result<(String, String)> {
    let value = page.evaluate(
        "({name:document.querySelector('.ed-context-name')?.textContent??'',how:document.querySelector('.ed-context-how')?.textContent??''})",
    )?;
    Ok((
        value["name"].as_str().unwrap_or_default().to_string(),
        value["how"].as_str().unwrap_or_default().to_string(),
    ))
}

fn pick(page: &mut Page, id: &str, shift: bool) -> io::Result<()> {
    let selector = format!(".ed-stage-scale [data-el-id=\"{id}\"]");
    let (x, y) = center(page, &selector)?;
    // Playwright's keyboard.down('Shift') leaves the modifier held in Chrome's
    // key state; the mouse event alone is not enough for the editor's shiftKey.
    if shift {
        page.command(
            "Input.dispatchKeyEvent",
            json!({"type":"rawKeyDown","key":"Shift","code":"ShiftLeft",
                   "windowsVirtualKeyCode":16,"nativeVirtualKeyCode":16,
                   "modifiers":SHIFT}),
        )?;
    }
    mouse_click(page, x, y, if shift { SHIFT } else { 0 })?;
    if shift {
        page.command(
            "Input.dispatchKeyEvent",
            json!({"type":"keyUp","key":"Shift","code":"ShiftLeft",
                   "windowsVirtualKeyCode":16,"nativeVirtualKeyCode":16,
                   "modifiers":0}),
        )?;
    }
    thread::sleep(Duration::from_millis(250));
    Ok(())
}

fn click_tab(page: &mut Page, name: &str) -> io::Result<()> {
    let name = json!(name);
    let value = page.evaluate(&format!(
        "((n)=>{{const e=[...document.querySelectorAll('.ed-props .ed-tabs [role=\"tab\"]')].find(t=>t.textContent.includes(n));if(!e)return null;const r=e.getBoundingClientRect();return {{x:r.x+r.width/2,y:r.y+r.height/2}}}})({name})"
    ))?;
    let (Some(x), Some(y)) = (value["x"].as_f64(), value["y"].as_f64()) else {
        return Err(invalid(format!("no inspector tab named {name}")));
    };
    mouse_click(page, x, y, 0)
}

fn check(results: &mut Vec<(bool, String)>, condition: bool, message: String) {
    println!("  {}    {}", if condition { "ok" } else { "FAIL" }, message);
    results.push((condition, message));
}

fn run_scenarios(page: &mut Page) -> io::Result<Vec<(bool, String)>> {
    let mut results = Vec::new();
    let mut events = Vec::new();
    events.extend(page.take_events());
    let error_mark = events.len();
    let mod_k = mod_key(page)?;

    let (ux, uy) = center(page, ".ed-topbar .ed-btn[data-cmd=\"undo\"]")?;
    let (rx, ry) = center(page, ".ed-topbar .ed-btn[data-cmd=\"redo\"]")?;
    let before = undo_attrs(page)?;

    mouse_move(page, ux, uy)?;
    thread::sleep(Duration::from_millis(120));
    check(&mut results, tip(page)?.is_none(), "not at once".into());
    thread::sleep(Duration::from_millis(500));
    let t1 = tip(page)?;
    check(
        &mut results,
        t1.as_ref().is_some_and(|t| t.text == "Undo"),
        format!("after a rest, the words ({t1:?})"),
    );
    check(
        &mut results,
        t1.as_ref()
            .is_some_and(|t| t.keys == vec![format!("{mod_k}Z")]),
        format!(
            "and the shortcut as keys ({:?})",
            t1.as_ref().map(|t| &t.keys)
        ),
    );

    let during = undo_attrs(page)?;
    check(
        &mut results,
        during["title"].is_null(),
        "the title is borrowed while hovered (no native tooltip on top)".into(),
    );
    check(
        &mut results,
        during["label"] == json!("Undo") || before["label"] == during["label"],
        format!(
            "and the button keeps its accessible name ({})",
            during["label"]
        ),
    );

    mouse_move(page, rx, ry)?;
    thread::sleep(Duration::from_millis(60));
    check(
        &mut results,
        tip(page)?.is_some_and(|t| t.text == "Redo"),
        "moving straight on shows the next hint at once".into(),
    );
    let after = undo_attrs(page)?;
    check(
        &mut results,
        after == before,
        format!("the title and name are given back exactly ({after})"),
    );

    mouse_down_up(page, rx, ry)?;
    check(
        &mut results,
        tip(page)?.is_none(),
        "a press dismisses it".into(),
    );

    mouse_move(page, 700.0, 450.0)?;
    focus_selector(page, ".ed-title")?;
    press(page, "Tab", "Tab", 9, 0)?;
    thread::sleep(Duration::from_millis(600));
    let focused = text_of(page, "document.activeElement?.getAttribute('title') ?? ''")?;
    let shown = tip(page)?;
    check(
        &mut results,
        !focused.is_empty()
            && shown
                .as_ref()
                .is_some_and(|t| t.text == strip_keys(&focused)),
        format!("keyboard focus shows the hint ({focused})"),
    );
    check(
        &mut results,
        !focused.is_empty(),
        "and leaves the title where it is".into(),
    );

    load_document(page)?;
    press(page, "Escape", "Escape", 27, 0)?;
    thread::sleep(Duration::from_millis(200));
    let (name, how) = context_line(page)?;
    check(
        &mut results,
        name == "Slide 1" && how.contains("Select something"),
        format!(
            "with nothing selected it names the slide and says how to see more ({} {})",
            name, how
        ),
    );

    pick(page, "a", false)?;
    let (name, how) = context_line(page)?;
    check(
        &mut results,
        name == "Quarterly results" && how.contains("empty part of the slide"),
        format!(
            "one element: its name, and the way back to the slide ({} {})",
            name, how
        ),
    );
    for tab in ["Animate", "Interact"] {
        click_tab(page, tab)?;
        check(
            &mut results,
            visible(page, ".ed-context")?,
            format!("the line is there on {tab} too"),
        );
    }
    click_tab(page, "Format")?;
    let (dx, dy) = center(page, ".ed-context .ed-btn-icon")?;
    mouse_move(page, dx, dy)?;
    thread::sleep(Duration::from_millis(600));
    let dup_tip = tip(page)?;
    check(
        &mut results,
        dup_tip.as_ref().is_some_and(|t| {
            t.text == "Duplicate" && t.keys.len() == 1 && t.keys[0].ends_with('D')
        }),
        format!("its actions show their shortcut ({dup_tip:?})"),
    );

    pick(page, "b", true)?;
    let (name, how) = context_line(page)?;
    check(
        &mut results,
        name == "2 elements" && how.contains("Shift-click"),
        format!(
            "several: how many, and how to change the set ({} {})",
            name, how
        ),
    );

    press(page, "Escape", "Escape", 27, 0)?;
    thread::sleep(Duration::from_millis(200));
    pick(page, "a", false)?;
    let q = ".ed-props > .ed-section[data-key=\"Text\"] + .ed-section-body > .ed-help-btn";
    let hint = ".ed-props > .ed-section[data-key=\"Text\"] + .ed-section-body > p.ed-hint";
    check(
        &mut results,
        count(page, q)? == 1,
        "Text has a ? on its header line".into(),
    );
    check(
        &mut results,
        !visible(page, hint)?,
        "its help is folded away".into(),
    );
    let (qx, qy) = center(page, q)?;
    let header_center = page.evaluate(
        "(()=>{const e=document.querySelector('.ed-props > .ed-section[data-key=\"Text\"]');if(!e)return null;const r=e.getBoundingClientRect();return r.y+r.height/2})()",
    )?;
    check(
        &mut results,
        header_center.as_f64().is_some_and(|y| (qy - y).abs() < 6.0),
        "the ? sits on the header line".into(),
    );
    mouse_move(page, qx, qy)?;
    thread::sleep(Duration::from_millis(600));
    check(
        &mut results,
        tip(page)?.is_some_and(|t| t.text.contains("markdown")),
        "hovering it shows the help as a hint".into(),
    );
    mouse_click(page, qx, qy, 0)?;
    thread::sleep(Duration::from_millis(150));
    let expanded = text_of(
        page,
        &format!(
            "document.querySelector({})?.getAttribute('aria-expanded') ?? ''",
            expression(q)
        ),
    )?;
    check(
        &mut results,
        visible(page, hint)? && expanded == "true",
        "a click unfolds it in place".into(),
    );

    events.extend(page.take_events());
    let mut errors: Vec<String> = events[error_mark..]
        .iter()
        .filter(|event| event["method"] == "Runtime.exceptionThrown")
        .map(|event| event["params"]["exceptionDetails"].to_string())
        .collect();
    let page_errors = page.evaluate("window.__bentoPageErrors || []")?;
    if let Some(rows) = page_errors.as_array() {
        errors.extend(rows.iter().filter_map(Value::as_str).map(str::to_string));
    }
    check(
        &mut results,
        errors.is_empty(),
        format!(
            "no page errors{}",
            if errors.is_empty() {
                String::new()
            } else {
                format!(": {}", errors.join(" | "))
            }
        ),
    );
    Ok(results)
}

pub fn handles(command: &str) -> bool {
    command == "test-slides-hints-browser"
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
                "command":"test-slides-hints-browser",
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
            "{failed} slides hints browser checks failed"
        )));
    }
    println!("slides hints: one tooltip for the chrome, with real hover and focus");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_hints_pins_the_complete_original() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(handles("test-slides-hints-browser"));
        assert!(!handles("test-slides-stacks-browser"));
        assert_eq!(normalized_hash(&root.join(SOURCE)).unwrap(), PIN);
        assert_eq!(strip_keys("Undo (CtrlZ)"), "Undo");
    }
}
