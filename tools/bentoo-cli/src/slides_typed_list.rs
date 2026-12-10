// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides typed-list browser rig. The
//! original wrapper is pinned; every assertion is driven through the real
//! editor with trusted Chrome/CDP mouse and key events, without Playwright or
//! a JavaScript host process.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path, thread, time::Duration};

const SOURCE: &str = "scripts/test-slides-typed-list-browser.mjs";
const PIN: &str = "03fa4eada57a9b4705a6824498ff3d1054e6e6d0511863efc8adaab0e67802c1";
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
            "slides typed-list original source changed; review its complete body before updating the pin",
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
    Ok(page)
}

fn inner() -> &'static str {
    ".ed-stage-scale [data-el-id=\"t\"] .bento-text-inner"
}

fn load(page: &mut Page, source: &str, extra: &Value) -> io::Result<()> {
    let html = serde_json::to_string(source).map_err(invalid)?;
    let extra = serde_json::to_string(extra).map_err(invalid)?;
    let expression = format!(
        "(()=>{{const h={html},ex={extra};const d=JSON.parse(JSON.stringify(window.bento.doc));d.slides=[{{id:'s1',background:'#ffffff',elements:[{{id:'t',type:'text',x:120,y:60,w:520,h:300,rotation:0,opacity:1,html:h,fontSize:28,color:'#1E2A3A',align:'left'}},...ex]}}];return !!window.bento.loadDoc(JSON.stringify(d))}})()"
    );
    if page.evaluate(&expression)? != true {
        return Err(invalid("slides typed-list rig could not load its document"));
    }
    thread::sleep(Duration::from_millis(400));
    Ok(())
}

fn normalize(html: &str) -> String {
    html.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .replace("<br></li>", "</li>")
        .replace("&nbsp;", " ")
}

fn live(page: &mut Page) -> io::Result<String> {
    let selector = json!(inner());
    let value = page.evaluate(&format!(
        "((s)=>{{const e=document.querySelector(s);return e?e.innerHTML:null}})({selector})"
    ))?;
    value
        .as_str()
        .map(normalize)
        .ok_or_else(|| invalid("the open text box has no inner html"))
}

fn saved(page: &mut Page) -> io::Result<String> {
    let value = page.evaluate("window.bento.doc.slides[0].elements[0].html")?;
    value
        .as_str()
        .map(normalize)
        .ok_or_else(|| invalid("the text element has no saved html"))
}

fn click_count(page: &mut Page, point: &str, what: &str, count: u32) -> io::Result<()> {
    let location = page.evaluate(point)?;
    let (Some(x), Some(y)) = (location["x"].as_f64(), location["y"].as_f64()) else {
        return Err(invalid(format!("{what} is not visible or has no box")));
    };
    page.command(
        "Input.dispatchMouseEvent",
        json!({"type":"mouseMoved","x":x,"y":y}),
    )?;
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

fn open(page: &mut Page) -> io::Result<()> {
    click_count(
        page,
        r#"(()=>{const e=document.querySelector('.ed-stage-scale [data-el-id="t"]');if(!e)return null;const r=e.getBoundingClientRect();return r.width&&r.height?{x:r.x+30,y:r.y+20}:null})()"#,
        "the text element",
        2,
    )?;
    thread::sleep(Duration::from_millis(200));
    page.wait("!!document.querySelector('[data-el-id=\"t\"] [contenteditable=\"true\"]')")
}

fn commit(page: &mut Page) -> io::Result<()> {
    key(page, "Escape", "Escape", 27, 0, None)?;
    thread::sleep(Duration::from_millis(300));
    page.wait("!document.querySelector('[data-el-id=\"t\"] [contenteditable=\"true\"]')")
}

fn key(
    page: &mut Page,
    key: &str,
    code: &str,
    number: u32,
    modifiers: u32,
    text: Option<&str>,
) -> io::Result<()> {
    for kind in ["keyDown", "keyUp"] {
        let mut params = json!({
            "type":kind,
            "key":key,
            "code":code,
            "windowsVirtualKeyCode":number,
            "nativeVirtualKeyCode":number,
            "modifiers":if kind == "keyUp" { 0 } else { modifiers }
        });
        if kind == "keyDown" {
            if let Some(value) = text {
                params["text"] = json!(value);
                params["unmodifiedText"] = json!(value);
            }
        }
        page.command("Input.dispatchKeyEvent", params)?;
    }
    Ok(())
}

/// Playwright's `keyboard.type`: one trusted key event per character, so the
/// editor sees the marker and each following insertion separately.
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
            ' ' => (value.clone(), "Space".into(), 32, 0),
            '-' => (value.clone(), "Minus".into(), 189, 0),
            '\\' => (value.clone(), "Backslash".into(), 220, 0),
            '*' => (value.clone(), "Digit8".into(), 56, 8),
            other => return Err(invalid(format!("unsupported rig character: {other:?}"))),
        };
        key(page, &key_name, &code, number, modifiers, Some(&value))?;
    }
    Ok(())
}

/// Functional keys use `rawKeyDown` like Playwright's `keyboard.press`; the
/// editor's list editing relies on the browser default action for Enter and
/// on the listindent keydown handler for Tab.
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

fn platform_modifier(page: &mut Page) -> io::Result<u32> {
    if page.evaluate("/Mac|iPhone|iPad/.test(navigator.platform)")? == true {
        Ok(4)
    } else {
        Ok(2)
    }
}

fn at_end(page: &mut Page, child: Option<&str>) -> io::Result<()> {
    let selector = json!(inner());
    let child = json!(child);
    let expression = format!(
        "(([s,c])=>{{const e=document.querySelector(s);const t=c?e.querySelector(c):e;if(!t)return false;const r=document.createRange();r.selectNodeContents(t);r.collapse(false);const q=getSelection();q.removeAllRanges();q.addRange(r);return true}})([{selector},{child}])"
    );
    if page.evaluate(&expression)? != true {
        return Err(invalid("could not place the caret at the end of the item"));
    }
    Ok(())
}

fn paste_plain(page: &mut Page, text: &str) -> io::Result<()> {
    let selector = json!(inner());
    let data = json!({"text/plain": text});
    let data = serde_json::to_string(&data).map_err(invalid)?;
    let expression = format!(
        "((d)=>{{const dt=new DataTransfer();dt.setData('text/plain',d['text/plain']);const e=document.querySelector({selector});if(!e)return false;e.dispatchEvent(new ClipboardEvent('paste',{{clipboardData:dt,bubbles:true,cancelable:true}}));return true}})({data})"
    );
    if page.evaluate(&expression)? != true {
        return Err(invalid("the plain-text paste event was not delivered"));
    }
    Ok(())
}

fn table_cell(page: &mut Page) -> io::Result<()> {
    click_count(
        page,
        r#"(()=>{const e=document.querySelector('.ed-stage-scale [data-el-id="tbl"] td');if(!e)return null;const r=e.getBoundingClientRect();return r.width&&r.height?{x:r.x+r.width/2,y:r.y+r.height/2}:null})()"#,
        "the table cell",
        2,
    )?;
    thread::sleep(Duration::from_millis(200));
    page.wait(
        "!!document.activeElement && !!document.activeElement.closest('[data-el-id=\"tbl\"]')",
    )
}

fn exceptions(page: &mut Page) -> Vec<String> {
    page.take_events()
        .into_iter()
        .filter(|event| event["method"] == "Runtime.exceptionThrown")
        .map(|event| event["params"]["exceptionDetails"].to_string())
        .collect()
}

fn check(results: &mut Vec<(bool, String)>, condition: bool, message: String) {
    println!("  {}    {}", if condition { "ok" } else { "FAIL" }, message);
    results.push((condition, message));
}

fn run_scenarios(page: &mut Page) -> io::Result<Vec<(bool, String)>> {
    let mut results = Vec::new();
    let modifier = platform_modifier(page)?;
    let empty = json!([]);

    load(page, "x", &empty)?;
    open(page)?;
    type_text(page, "- one")?;
    let current = live(page)?;
    check(
        &mut results,
        current == "<ul><li>one</li></ul>",
        format!("\"- one\" \u{2192} a list while still open ({current})"),
    );
    press(page, "Enter", "Enter", 13, 0, Some("\r"))?;
    type_text(page, "two")?;
    let current = live(page)?;
    check(
        &mut results,
        current == "<ul><li>one</li><li>two</li></ul>",
        format!("Enter starts the next item ({current})"),
    );
    press(page, "Enter", "Enter", 13, 0, Some("\r"))?;
    press(page, "Enter", "Enter", 13, 0, Some("\r"))?;
    type_text(page, "after")?;
    let ended = live(page)?;
    check(
        &mut results,
        ended.starts_with("<ul><li>one</li><li>two</li></ul>")
            && ended.contains("after")
            && !ended.contains("<li>after"),
        format!("Enter on an empty item ends the list ({ended})"),
    );
    commit(page)?;
    let text = saved(page)?;
    check(
        &mut results,
        !text.contains('\u{2022}') && !text.contains('\u{25e6}'),
        format!("committed with no glyph ({text})"),
    );

    load(page, "x", &empty)?;
    open(page)?;
    type_text(page, "* star")?;
    let current = live(page)?;
    check(
        &mut results,
        current == "<ul><li>star</li></ul>",
        format!("\"* \" works too ({current})"),
    );
    commit(page)?;

    load(page, "x", &empty)?;
    open(page)?;
    type_text(page, "- one")?;
    press(page, "Enter", "Enter", 13, 0, Some("\r"))?;
    type_text(page, "  - sub")?;
    let current = live(page)?;
    check(
        &mut results,
        current == "<ul><li>one<ul><li>sub</li></ul></li></ul>",
        format!("two spaces then \"- \" nests ({current})"),
    );
    press(page, "Enter", "Enter", 13, 0, Some("\r"))?;
    press(page, "Enter", "Enter", 13, 0, Some("\r"))?;
    let current = live(page)?;
    check(
        &mut results,
        current == "<ul><li>one<ul><li>sub</li></ul></li><li></li></ul>",
        format!("Enter on an empty nested item outdents it ({current})"),
    );
    type_text(page, "back")?;
    press(page, "Tab", "Tab", 9, 0, None)?;
    let current = live(page)?;
    check(
        &mut results,
        current == "<ul><li>one<ul><li>sub</li><li>back</li></ul></li></ul>",
        format!("Tab still nests ({current})"),
    );
    press(page, "Tab", "Tab", 9, 8, None)?;
    let current = live(page)?;
    check(
        &mut results,
        current == "<ul><li>one<ul><li>sub</li></ul></li><li>back</li></ul>",
        format!("Shift+Tab still un-nests ({current})"),
    );
    commit(page)?;

    load(page, "x", &empty)?;
    open(page)?;
    type_text(page, "- ")?;
    let current = live(page)?;
    check(
        &mut results,
        current.contains("<li>"),
        "the marker converted".into(),
    );
    key(page, "z", "KeyZ", 90, modifier, None)?;
    let undone = live(page)?;
    check(
        &mut results,
        !undone.contains("<li>") && (undone == "-" || undone == "- "),
        format!("⌘Z puts the typed marker back ({undone})"),
    );
    type_text(page, "x")?;
    let current = live(page)?;
    check(
        &mut results,
        current == "- x",
        format!("and typing on is plain text ({current})"),
    );
    commit(page)?;

    load(page, "x", &empty)?;
    open(page)?;
    type_text(page, "\\- keep")?;
    commit(page)?;
    let text = saved(page)?;
    check(
        &mut results,
        !text.contains("<li>") && text.contains("- keep") && !text.contains('\\'),
        format!("\"\\- \" keeps a literal dash ({text})"),
    );

    load(page, "<ul><li>one</li></ul>", &empty)?;
    open(page)?;
    at_end(page, Some("li"))?;
    press(page, "Enter", "Enter", 13, 0, Some("\r"))?;
    type_text(page, "  - sub")?;
    let inner = live(page)?;
    check(
        &mut results,
        inner == "<ul><li>one<ul><li>sub</li></ul></li></ul>",
        format!("a marker in an item nests it, one bullet ({inner})"),
    );
    check(
        &mut results,
        !inner.contains('\u{2022}') && !inner.contains('\u{25e6}'),
        "no glyph beside the item bullet".into(),
    );
    commit(page)?;

    load(page, "\u{2022} a<br>\u{2022} b", &empty)?;
    open(page)?;
    commit(page)?;
    let text = saved(page)?;
    check(
        &mut results,
        text == "<ul><li>a</li><li>b</li></ul>",
        format!("glyph decks still become lists on commit ({text})"),
    );

    load(page, "x", &empty)?;
    open(page)?;
    paste_plain(page, "- a\n- b")?;
    commit(page)?;
    let text = saved(page)?;
    check(
        &mut results,
        text == "<ul><li>a</li><li>b</li></ul>",
        format!("pasted \"- a / - b\" becomes a list ({text})"),
    );

    let table = json!([{
        "id":"tbl","type":"table","x":700,"y":60,"w":420,"h":120,
        "rotation":0,"opacity":1,"columns":[{"w":1}],"header":false,
        "rows":[{"cells":[{"html":"A"}]}],"style":{}
    }]);
    load(page, "x", &table)?;
    table_cell(page)?;
    key(page, "a", "KeyA", 65, modifier, None)?;
    type_text(page, "- c")?;
    let cell = page.evaluate("document.activeElement?.innerHTML ?? ''")?;
    let cell = cell.as_str().unwrap_or("");
    check(
        &mut results,
        !cell.contains("<li>") && cell.contains('\u{2022}'),
        format!("a table cell keeps the glyph ({cell})"),
    );

    let errors = exceptions(page);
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
    command == "test-slides-typed-list-browser"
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
                "command":"test-slides-typed-list-browser",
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
            "{failed} slides typed-list browser checks failed"
        )));
    }
    println!("slides typed list: markers, nesting, undo and paste behave in the real editor");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_typed_list_pins_the_complete_original() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(handles("test-slides-typed-list-browser"));
        assert!(!handles("test-slides-empty-fold-browser"));
        assert_eq!(normalized_hash(&root.join(SOURCE)).unwrap(), PIN);
    }
}
