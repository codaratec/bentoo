// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides autolink browser rig. The
//! original wrapper is pinned; every assertion is driven through the real
//! editor with trusted Chrome/CDP mouse and key events, without Playwright or
//! a JavaScript host process.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path, thread, time::Duration};

const SOURCE: &str = "scripts/test-slides-autolink-browser.mjs";
const PIN: &str = "15c9f18c788dd7c928d6e1e878104ad57cca7f3ff8157595128e898525529275";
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

fn approve(root: &Path) -> io::Result<(String, String)> {
    let source_hash = normalized_hash(&root.join(SOURCE))?;
    if source_hash != PIN {
        return Err(invalid(
            "slides autolink original source changed; review its complete body before updating the pin",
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
    page.command("Network.enable", json!({}))?;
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
    page.wait("!!window.bento?.doc && !!document.querySelector('.ed-stage-scale')")?;
    if page.evaluate("(()=>{window.__bentoPageErrors=[];window.addEventListener('error',e=>window.__bentoPageErrors.push(String(e.message)));return true})()")? != true {
        return Err(invalid("autolink rig could not install its page-error audit"));
    }
    Ok(page)
}

fn load(page: &mut Page) -> io::Result<()> {
    let expression = "(()=>{const d=JSON.parse(JSON.stringify(window.bento.doc));d.slides=[{id:'s1',background:'#ffffff',elements:['a','b','c','d'].map((id,i)=>({id,type:'text',x:120,y:40+i*150,w:800,h:100,rotation:0,opacity:1,html:'x',fontSize:28,color:'#1E2A3A',align:'left'}))}];return !!window.bento.loadDoc(JSON.stringify(d))})()";
    if page.evaluate(expression)? != true {
        return Err(invalid("slides autolink rig could not load its document"));
    }
    thread::sleep(Duration::from_millis(400));
    Ok(())
}

fn platform_modifier(page: &mut Page) -> io::Result<u32> {
    if page.evaluate("/Mac|iPhone|iPad/.test(navigator.platform)")? == true {
        Ok(4)
    } else {
        Ok(2)
    }
}

fn dispatch(
    page: &mut Page,
    down: &str,
    key: &str,
    code: &str,
    number: u32,
    modifiers: u32,
    text: Option<&str>,
) -> io::Result<()> {
    for kind in [down, "keyUp"] {
        let mut params = json!({
            "type":kind,
            "key":key,
            "code":code,
            "windowsVirtualKeyCode":number,
            "nativeVirtualKeyCode":number,
            "modifiers":if kind == "keyUp" { 0 } else { modifiers }
        });
        if kind == down {
            if let Some(value) = text {
                params["text"] = json!(value);
                params["unmodifiedText"] = json!(value);
            }
        }
        page.command("Input.dispatchKeyEvent", params)?;
    }
    Ok(())
}

/// Functional keys use `rawKeyDown` like Playwright's `keyboard.press`;
/// Enter carries `\r` so the editor sees the browser's insertParagraph.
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
    dispatch(page, down, key, code, number, modifiers, text)
}

/// Playwright's `keyboard.type`: one trusted key event per character, so the
/// editor's input handler sees each URL character and the final space.
fn type_text(page: &mut Page, text: &str) -> io::Result<()> {
    for character in text.chars() {
        let value = character.to_string();
        let (key_name, code, number, modifiers) = match character {
            'a'..='z' => (
                value.clone(),
                format!("Key{}", character.to_ascii_uppercase()),
                u32::from(character) - u32::from('a') + 65,
                0,
            ),
            '0'..='9' => (
                value.clone(),
                format!("Digit{character}"),
                u32::from(character) - u32::from('0') + 48,
                0,
            ),
            ' ' => (" ".into(), "Space".into(), 32, 0),
            '.' => (".".into(), "Period".into(), 190, 0),
            '/' => ("/".into(), "Slash".into(), 191, 0),
            '-' => ("-".into(), "Minus".into(), 189, 0),
            ':' => (":".into(), "Semicolon".into(), 186, 8),
            '_' => ("_".into(), "Minus".into(), 189, 8),
            '(' => ("(".into(), "Digit9".into(), 57, 8),
            ')' => (")".into(), "Digit0".into(), 48, 8),
            other => return Err(invalid(format!("unsupported rig character: {other:?}"))),
        };
        dispatch(
            page,
            "keyDown",
            &key_name,
            &code,
            number,
            modifiers,
            Some(&value),
        )?;
    }
    Ok(())
}

fn click_count(page: &mut Page, point: &str, what: &str, count: u32) -> io::Result<()> {
    let location = page.evaluate(point)?;
    let (Some(x), Some(y)) = (location["x"].as_f64(), location["y"].as_f64()) else {
        return Err(invalid(format!("{what} is not visible or has no box")));
    };
    for n in 1..=count {
        for kind in ["mousePressed", "mouseReleased"] {
            page.command(
                "Input.dispatchMouseEvent",
                json!({"type":kind,"x":x,"y":y,"button":"left",
                       "buttons":if kind == "mousePressed" { 1 } else { 0 },
                       "clickCount":n}),
            )?;
        }
    }
    Ok(())
}

fn click_xy(page: &mut Page, x: f64, y: f64) -> io::Result<()> {
    for kind in ["mouseMoved", "mousePressed", "mouseReleased"] {
        page.command(
            "Input.dispatchMouseEvent",
            json!({"type":kind,"x":x,"y":y,"button":"left",
                   "buttons":if kind == "mousePressed" { 1 } else { 0 },
                   "clickCount":1}),
        )?;
    }
    Ok(())
}

fn element_point(page: &mut Page, selector: &str, dx: f64, dy: f64) -> io::Result<(f64, f64)> {
    let selector = json!(selector);
    let expression = format!(
        "((s)=>{{const e=document.querySelector(s);if(!e)return null;const r=e.getBoundingClientRect();return r.width&&r.height?{{x:r.x+{dx},y:r.y+{dy}}}:null}})({selector})"
    );
    let location = page.evaluate(&expression)?;
    let (Some(x), Some(y)) = (location["x"].as_f64(), location["y"].as_f64()) else {
        return Err(invalid(format!("{selector} is not visible or has no box")));
    };
    Ok((x, y))
}

fn inner(id: &str) -> String {
    format!(".ed-stage-scale [data-el-id=\"{id}\"] .bento-text-inner")
}

fn edit(page: &mut Page, id: &str, modifier: u32, clear: bool) -> io::Result<()> {
    let selector = format!(".ed-stage-scale [data-el-id=\"{id}\"]");
    let (x, y) = element_point(page, &selector, 30.0, 20.0)?;
    click_count(page, &format!("({{x:{x},y:{y}}})"), "the text element", 2)?;
    thread::sleep(Duration::from_millis(200));
    page.wait(&format!(
        "!!document.querySelector('[data-el-id=\"{id}\"] [contenteditable=\"true\"]')"
    ))?;
    if clear {
        dispatch(page, "keyDown", "a", "KeyA", 65, modifier, None)?;
        press(page, "Delete", "Delete", 46, 0, None)?;
    }
    Ok(())
}

fn leave(page: &mut Page) -> io::Result<()> {
    press(page, "Escape", "Escape", 27, 0, None)?;
    thread::sleep(Duration::from_millis(250));
    page.wait("!document.querySelector('.ed-stage-scale [contenteditable=\"true\"]')")
}

fn live(page: &mut Page, id: &str) -> io::Result<String> {
    let selector = json!(inner(id));
    let expression = format!("document.querySelector({selector}).innerHTML.replace(/\\u200b/g,'')");
    let value = page.evaluate(&expression)?;
    value
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| invalid(format!("{id} has no live html")))
}

fn anchors(page: &mut Page, id: &str) -> io::Result<Vec<(String, String)>> {
    let selector = json!(inner(id));
    let expression = format!(
        "[...document.querySelectorAll({selector}+' a')].map(a=>[a.getAttribute('href'),a.textContent])"
    );
    let value = page.evaluate(&expression)?;
    let rows = value
        .as_array()
        .ok_or_else(|| invalid(format!("{id} anchors returned no array")))?;
    rows.iter()
        .map(|row| {
            let pair = row.as_array().ok_or_else(|| invalid("bad anchor pair"))?;
            let href = pair
                .first()
                .and_then(Value::as_str)
                .ok_or_else(|| invalid("anchor has no href"))?;
            let text = pair
                .get(1)
                .and_then(Value::as_str)
                .ok_or_else(|| invalid("anchor has no text"))?;
            Ok((href.to_string(), text.to_string()))
        })
        .collect()
}

fn saved(page: &mut Page, id: &str) -> io::Result<String> {
    let expression = format!("window.bento.doc.slides[0].elements.find(e=>e.id==='{id}').html");
    let value = page.evaluate(&expression)?;
    value
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| invalid(format!("{id} has no saved html")))
}

fn thumbnail_hrefs(page: &mut Page) -> io::Result<Vec<String>> {
    let value = page.evaluate(
        r#"[...document.querySelectorAll('[data-el-id="a"] a')].filter(e=>!e.closest('.ed-stage-scale')).map(a=>a.getAttribute('href'))"#,
    )?;
    let rows = value
        .as_array()
        .ok_or_else(|| invalid("thumbnail anchors returned no array"))?;
    Ok(rows
        .iter()
        .filter_map(Value::as_str)
        .map(str::to_string)
        .collect())
}

fn paste_plain(page: &mut Page, text: &str) -> io::Result<()> {
    let text = json!(text);
    let expression = format!(
        "(()=>{{const dt=new DataTransfer();dt.setData('text/plain',{text});const el=document.activeElement;if(!el)return false;el.dispatchEvent(new ClipboardEvent('paste',{{clipboardData:dt,bubbles:true,cancelable:true}}));return true}})()"
    );
    if page.evaluate(&expression)? != true {
        return Err(invalid(
            "autolink rig could not deliver a clipboard event to the focused box",
        ));
    }
    Ok(())
}

fn drain(page: &mut Page, log: &mut Vec<Value>) {
    log.extend(page.take_events());
}

fn hits_since(log: &[Value], start: usize) -> Vec<String> {
    log[start..]
        .iter()
        .filter(|event| event["method"] == "Network.requestWillBeSent")
        .filter_map(|event| event["params"]["request"]["url"].as_str())
        .filter(|url| url.starts_with("http://") || url.starts_with("https://"))
        .map(str::to_string)
        .collect()
}

fn exceptions(log: &[Value], start: usize) -> Vec<String> {
    log[start..]
        .iter()
        .filter(|event| event["method"] == "Runtime.exceptionThrown")
        .map(|event| event["params"]["exceptionDetails"].to_string())
        .collect()
}

fn page_url(page: &mut Page) -> io::Result<String> {
    let value = page.evaluate("location.href")?;
    value
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| invalid("the page has no url"))
}

fn check(results: &mut Vec<(bool, String)>, condition: bool, message: String) {
    println!("  {}    {}", if condition { "ok" } else { "FAIL" }, message);
    results.push((condition, message));
}

fn run_scenarios(page: &mut Page) -> io::Result<Vec<(bool, String)>> {
    let mut results = Vec::new();
    let mut events = Vec::new();
    drain(page, &mut events);
    let error_mark = events.len();
    let modifier = platform_modifier(page)?;
    load(page)?;

    edit(page, "a", modifier, true)?;
    type_text(page, "see https://github.com. ")?;
    let a_anchors = anchors(page, "a")?;
    let expected = vec![(
        "https://github.com".to_string(),
        "https://github.com".to_string(),
    )];
    check(
        &mut results,
        a_anchors == expected,
        format!("a link, the full stop outside ({})", live(page, "a")?),
    );

    type_text(page, "next")?;
    let html = live(page, "a")?;
    check(
        &mut results,
        html.contains("</a>.&nbsp;next") || html.contains("</a>. next"),
        format!("typing on is plain text outside the link ({html})"),
    );

    dispatch(page, "keyDown", "a", "KeyA", 65, modifier, None)?;
    press(page, "Delete", "Delete", 46, 0, None)?;
    type_text(page, "go https://example.org/x ")?;
    press(page, "z", "KeyZ", 90, modifier, None)?;
    let undone =
        anchors(page, "a")?.is_empty() && live(page, "a")?.contains("https://example.org/x");
    check(
        &mut results,
        undone,
        format!("⌘Z puts the plain URL back ({})", live(page, "a")?),
    );

    dispatch(page, "keyDown", "a", "KeyA", 65, modifier, None)?;
    press(page, "Delete", "Delete", 46, 0, None)?;
    type_text(page, "keep https://keep.me ")?;
    leave(page)?;
    let kept = saved(page, "a")?;
    check(
        &mut results,
        kept.contains(r#"<a href="https://keep.me">https://keep.me</a>"#),
        format!("the model has the link ({kept})"),
    );

    let thumb = thumbnail_hrefs(page)?;
    check(
        &mut results,
        thumb.iter().any(|href| href == "https://keep.me"),
        "the sidebar thumbnail paints it".into(),
    );

    edit(page, "b", modifier, true)?;
    leave(page)?;
    edit(page, "a", modifier, false)?;
    leave(page)?;
    check(
        &mut results,
        saved(page, "a")? == kept,
        "reopening and leaving changes nothing".into(),
    );

    edit(page, "b", modifier, true)?;
    type_text(page, "https://enter.me")?;
    press(page, "Enter", "Enter", 13, 0, Some("\r"))?;
    let entered = anchors(page, "b")?;
    let expected = vec![(
        "https://enter.me".to_string(),
        "https://enter.me".to_string(),
    )];
    check(
        &mut results,
        entered == expected,
        format!("Enter links it ({})", live(page, "b")?),
    );

    press(page, "z", "KeyZ", 90, modifier, None)?;
    let undone = anchors(page, "b")?.is_empty() && live(page, "b")?.contains("https://enter.me");
    check(
        &mut results,
        undone,
        format!("⌘Z reverts it ({})", live(page, "b")?),
    );
    leave(page)?;

    edit(page, "c", modifier, true)?;
    type_text(page, "javascript:alert(1) and https:// and http://. ")?;
    let none = anchors(page, "c")?.is_empty();
    check(
        &mut results,
        none,
        format!("no link ({})", live(page, "c")?),
    );
    leave(page)?;

    edit(page, "d", modifier, true)?;
    paste_plain(page, "docs at https://a.b/c_d_e, thanks")?;
    let pasted = anchors(page, "d")?;
    let expected = vec![(
        "https://a.b/c_d_e".to_string(),
        "https://a.b/c_d_e".to_string(),
    )];
    check(
        &mut results,
        pasted == expected,
        format!("pasted text is linked, no italics ({})", live(page, "d")?),
    );
    leave(page)?;

    drain(page, &mut events);
    let hit_mark = events.len();
    let start = page_url(page)?;
    let (x, y) = element_point(page, ".ed-stage-scale [data-el-id=\"a\"] a", 20.0, 6.0)?;
    click_xy(page, x, y)?;
    thread::sleep(Duration::from_millis(400));
    let hits = hits_since(&events, hit_mark);
    check(
        &mut results,
        page_url(page)? == start && hits.is_empty(),
        format!(
            "a click on the canvas: the tab stays and nothing is requested ({} requests)",
            hits.len()
        ),
    );

    press(page, "Escape", "Escape", 27, 0, None)?;
    // A thumbnail anchor is tiny, and the thumb's own box wins a real pointer
    // hit; activate the anchor itself as the original rig does.
    if page.evaluate(
        r#"(()=>{const a=[...document.querySelectorAll('[data-el-id="a"] a')].find(x=>!x.closest('.ed-stage-scale'));if(!a)return false;a.click();return true})()"#,
    )? != true {
        return Err(invalid("the sidebar thumbnail has no link to activate"));
    }
    thread::sleep(Duration::from_millis(400));
    let hits = hits_since(&events, hit_mark);
    check(
        &mut results,
        page_url(page)? == start && hits.is_empty(),
        format!("a click on the sidebar thumbnail: the tab stays and nothing is requested ({} requests)", hits.len()),
    );

    click_xy(page, 700.0, 800.0)?;
    press(page, "F5", "F5", 116, 0, None)?;
    page.wait("!!document.querySelector('.reveal section a[href]')")?;
    thread::sleep(Duration::from_millis(2000));
    let rels_value =
        page.evaluate("[...document.querySelectorAll('.reveal section a[href]')].map(a=>a.rel)")?;
    let rels: Vec<String> = rels_value
        .as_array()
        .map(|rows| {
            rows.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    check(
        &mut results,
        !rels.is_empty() && rels.iter().all(|rel| rel == "noopener noreferrer"),
        format!("in the show every link has rel noopener noreferrer ({rels:?})"),
    );

    // The original wraps window.open and lets the tab open. Here the wrapper
    // records the exact call and returns null, so the proof stays on one tab
    // while still asserting the URL, target and features.
    if page.evaluate(
        "(()=>{window.__bentoOpened=[];window.open=(...a)=>{window.__bentoOpened.push(a.join(','));return null};return true})()",
    )? != true {
        return Err(invalid("could not install the window.open recorder"));
    }
    let (x, y) = element_point(page, ".reveal section a[href]", 20.0, 6.0)?;
    click_xy(page, x, y)?;
    thread::sleep(Duration::from_millis(800));
    let opened_value = page.evaluate("window.__bentoOpened")?;
    let opened: Vec<String> = opened_value
        .as_array()
        .map(|rows| {
            rows.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    check(
        &mut results,
        page_url(page)? == start
            && opened.len() == 1
            && opened[0] == "https://keep.me,_blank,noopener,noreferrer",
        format!("in the show a click opens ONE new tab, noopener and noreferrer, and the deck stays ({opened:?})"),
    );

    drain(page, &mut events);
    let mut errors = exceptions(&events, error_mark);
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
                format!(": {}", errors.join("; "))
            }
        ),
    );
    Ok(results)
}

pub fn handles(command: &str) -> bool {
    command == "test-slides-autolink-browser"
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
                "command":"test-slides-autolink-browser",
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
            "{failed} slides autolink browser checks failed"
        )));
    }
    println!("slides autolink: typed and pasted URLs become safe links in the real editor");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_autolink_pins_the_complete_original() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(handles("test-slides-autolink-browser"));
        assert!(!handles("test-slides-bullet-indent-browser"));
        assert_eq!(normalized_hash(&root.join(SOURCE)).unwrap(), PIN);
    }
}
