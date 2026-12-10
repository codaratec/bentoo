// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides bullet-indent browser rig. The
//! original wrapper is pinned; every assertion is driven through the real
//! editor with trusted Chrome/CDP mouse and key events, without Playwright or
//! a JavaScript host process.
use crate::browser::{Browser, Page};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path, thread, time::Duration};

const SOURCE: &str = "scripts/test-slides-bullet-indent-browser.mjs";
const PIN: &str = "f8ee3f7ad623a2040466b6f0a961f2c0fc675176aad637d44d1f6909b34b4713";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
const LIST: &str = "<ul><li>One</li><li>Two</li><li>Three</li></ul>";
const NESTED: &str = "<ul><li>One<ul><li>Two</li></ul></li><li>Three</li></ul>";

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
            "slides bullet-indent original source changed; review its complete body before updating the pin",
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

fn load(page: &mut Page) -> io::Result<()> {
    let list = serde_json::to_string(LIST).map_err(invalid)?;
    let expression = format!(
        "(()=>{{const list={list};const d=JSON.parse(JSON.stringify(window.bento.doc));const text=(id,y,html)=>({{id,type:'text',x:120,y,w:520,h:150,rotation:0,opacity:1,html,fontSize:28,color:'#1E2A3A',align:'left'}});d.slides=[{{id:'s1',background:'#ffffff',elements:[text('list',60,list),text('typed',240,'x'),text('plain',420,'Plain words'),{{id:'tbl',type:'table',x:700,y:60,w:420,h:120,rotation:0,opacity:1,columns:[{{w:1}},{{w:1}}],header:false,rows:[{{cells:[{{html:'A'}},{{html:'B'}}]}},{{cells:[{{html:'C'}},{{html:'D'}}]}}],style:{{}}}}]}}];return !!window.bento.loadDoc(JSON.stringify(d))}})()"
    );
    if page.evaluate(&expression)? != true {
        return Err(invalid(
            "slides bullet-indent rig could not load its document",
        ));
    }
    thread::sleep(Duration::from_millis(400));
    Ok(())
}

fn inner(id: &str) -> String {
    format!(".ed-stage-scale [data-el-id=\"{id}\"] .bento-text-inner")
}

fn norm(html: &str) -> String {
    html.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .replace("<br></li>", "</li>")
}

fn source(page: &mut Page, id: &str) -> io::Result<String> {
    let value = page.evaluate(&format!(
        "window.bento.doc.slides[0].elements.find(e=>e.id==='{id}').html"
    ))?;
    value
        .as_str()
        .map(norm)
        .ok_or_else(|| invalid(format!("{id} has no saved html")))
}

fn live(page: &mut Page, id: &str) -> io::Result<String> {
    let selector = json!(inner(id));
    let value = page.evaluate(&format!(
        "((s)=>{{const e=document.querySelector(s);return e?e.innerHTML:null}})({selector})"
    ))?;
    value
        .as_str()
        .map(norm)
        .ok_or_else(|| invalid(format!("{id} has no live html")))
}

fn focused_in(page: &mut Page, id: &str) -> io::Result<bool> {
    let selector = json!(inner(id));
    let value = page.evaluate(&format!(
        "((s)=>{{const e=document.querySelector(s);return !!e&&e.contains(document.activeElement)}})({selector})"
    ))?;
    Ok(value == true)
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

fn edit(page: &mut Page, id: &str) -> io::Result<()> {
    let point = format!(
        "(()=>{{const e=document.querySelector('.ed-stage-scale [data-el-id=\"{id}\"]');if(!e)return null;const r=e.getBoundingClientRect();return r.width&&r.height?{{x:r.x+30,y:r.y+20}}:null}})()"
    );
    click_count(page, &point, "the text element", 2)?;
    thread::sleep(Duration::from_millis(200));
    page.wait(&format!(
        "!!document.querySelector('[data-el-id=\"{id}\"] [contenteditable=\"true\"]')"
    ))
}

fn commit(page: &mut Page, id: &str) -> io::Result<()> {
    key(page, "Escape", "Escape", 27, 0, None)?;
    thread::sleep(Duration::from_millis(250));
    page.wait(&format!(
        "!document.querySelector('[data-el-id=\"{id}\"] [contenteditable=\"true\"]')"
    ))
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

/// Functional keys use Playwright's event split: text-bearing Enter goes down
/// as `keyDown` with `\r`; Tab and modifiers use `rawKeyDown`.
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

fn type_text(page: &mut Page, text: &str) -> io::Result<()> {
    for character in text.chars() {
        let value = character.to_string();
        let (key_name, code, number) = match character {
            'a'..='z' => (
                value.clone(),
                format!("Key{}", character.to_ascii_uppercase()),
                u32::from(character) - u32::from('a') + 65,
            ),
            ' ' => (value.clone(), "Space".into(), 32),
            '-' => (value.clone(), "Minus".into(), 189),
            other => return Err(invalid(format!("unsupported rig character: {other:?}"))),
        };
        key(page, &key_name, &code, number, 0, Some(&value))?;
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

fn caret_after(page: &mut Page, id: &str, word: &str) -> io::Result<()> {
    let selector = json!(inner(id));
    let word = json!(word);
    let expression = format!(
        "(([s,w])=>{{const root=document.querySelector(s);const walk=document.createTreeWalker(root,NodeFilter.SHOW_TEXT);for(let n=walk.nextNode();n;n=walk.nextNode())if(n.data.trim()===w){{const r=document.createRange();r.setStart(n,n.data.length);r.collapse(true);const sel=getSelection();sel.removeAllRanges();sel.addRange(r);return true}}return false}})([{selector},{word}])"
    );
    if page.evaluate(&expression)? != true {
        return Err(invalid(format!("could not put the caret after {word:?}")));
    }
    Ok(())
}

fn panel_button(page: &mut Page, label: &str) -> io::Result<()> {
    let selector = json!(format!(".ed-props .ed-tool[aria-label=\"{label}\"]"));
    let expression = format!(
        "((s)=>{{const e=document.querySelector(s);if(!e)return null;const r=e.getBoundingClientRect();return r.width&&r.height?{{x:r.x+r.width/2,y:r.y+r.height/2}}:null}})({selector})"
    );
    click_count(page, &expression, &format!("the {label} button"), 1)
}

fn select_list(page: &mut Page) -> io::Result<()> {
    let point = r#"(()=>{const e=document.querySelector('.ed-stage-scale [data-el-id="list"]');if(!e)return null;const r=e.getBoundingClientRect();return r.width&&r.height?{x:r.x+30,y:r.y+20}:null})()"#;
    click_count(page, point, "the list element", 1)?;
    thread::sleep(Duration::from_millis(200));
    Ok(())
}

fn table_cell(page: &mut Page) -> io::Result<()> {
    let point = r#"(()=>{const e=document.querySelector('.ed-stage-scale [data-el-id="tbl"] td');if(!e)return null;const r=e.getBoundingClientRect();return r.width&&r.height?{x:r.x+r.width/2,y:r.y+r.height/2}:null})()"#;
    click_count(page, point, "the table cell", 2)?;
    thread::sleep(Duration::from_millis(200));
    Ok(())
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

    load(page)?;

    edit(page, "list")?;
    caret_after(page, "list", "Two")?;
    press(page, "Tab", "Tab", 9, 0, None)?;
    let current = live(page, "list")?;
    check(
        &mut results,
        current == NESTED,
        format!("Tab nests item 2 under item 1 ({current})"),
    );
    check(
        &mut results,
        focused_in(page, "list")?,
        "the caret stays in the box".into(),
    );
    press(page, "Tab", "Tab", 9, 8, None)?;
    check(
        &mut results,
        live(page, "list")? == LIST,
        "Shift+Tab puts it back".into(),
    );
    caret_after(page, "list", "One")?;
    press(page, "Tab", "Tab", 9, 0, None)?;
    check(
        &mut results,
        live(page, "list")? == LIST && focused_in(page, "list")?,
        "Tab on the first item changes nothing and keeps focus".into(),
    );
    press(page, "Tab", "Tab", 9, 8, None)?;
    check(
        &mut results,
        live(page, "list")? == LIST && focused_in(page, "list")?,
        "Shift+Tab at the top level changes nothing and keeps focus".into(),
    );

    caret_after(page, "list", "Two")?;
    press(page, "Tab", "Tab", 9, 0, None)?;
    key(page, "z", "KeyZ", 90, modifier, None)?;
    check(
        &mut results,
        live(page, "list")? == LIST,
        "⌘Z after a Tab restores the box".into(),
    );

    caret_after(page, "list", "Two")?;
    press(page, "Tab", "Tab", 9, 0, None)?;
    commit(page, "list")?;
    let stored = source(page, "list")?;
    check(
        &mut results,
        stored == NESTED,
        format!("the stored html nests ({stored})"),
    );
    page.evaluate("window.bento.undo()")?;
    thread::sleep(Duration::from_millis(150));
    check(
        &mut results,
        source(page, "list")? == LIST,
        "one undo takes the whole edit back".into(),
    );

    edit(page, "typed")?;
    type_text(page, "- a")?;
    press(page, "Enter", "Enter", 13, 0, Some("\r"))?;
    type_text(page, "- b")?;
    press(page, "Tab", "Tab", 9, 0, None)?;
    let typed = live(page, "typed")?;
    check(
        &mut results,
        typed.contains("<ul><li>a<ul><li>b</li></ul></li></ul>") && focused_in(page, "typed")?,
        format!("Tab on a typed \"- b\" bullet makes it a sub-bullet, caret kept ({typed})"),
    );
    commit(page, "typed")?;
    let typed = source(page, "typed")?;
    check(
        &mut results,
        typed.contains("<ul><li>a<ul><li>b</li></ul></li></ul>"),
        format!("committed, b is nested under a ({typed})"),
    );

    edit(page, "list")?;
    caret_after(page, "list", "Two")?;
    panel_button(page, "Indent")?;
    check(
        &mut results,
        live(page, "list")? == NESTED && focused_in(page, "list")?,
        "editing: Indent nests the item under the caret, caret kept".into(),
    );
    panel_button(page, "Outdent")?;
    check(
        &mut results,
        live(page, "list")? == LIST,
        "editing: Outdent puts it back".into(),
    );
    commit(page, "list")?;
    key(page, "Escape", "Escape", 27, 0, None)?;
    select_list(page)?;
    panel_button(page, "Indent")?;
    thread::sleep(Duration::from_millis(150));
    let whole = source(page, "list")?;
    check(
        &mut results,
        whole == "<ul><li>One<ul><li>Two</li><li>Three</li></ul></li></ul>",
        format!("not editing: the whole box indents ({whole})"),
    );
    page.evaluate("window.bento.undo()")?;
    thread::sleep(Duration::from_millis(150));
    check(
        &mut results,
        source(page, "list")? == LIST,
        "and one undo takes it back".into(),
    );

    edit(page, "plain")?;
    press(page, "Tab", "Tab", 9, 0, None)?;
    thread::sleep(Duration::from_millis(150));
    check(
        &mut results,
        !focused_in(page, "plain")?,
        "in a plain text box, Tab still lets focus go".into(),
    );
    check(
        &mut results,
        source(page, "plain")? == "Plain words",
        "and the text is untouched".into(),
    );

    table_cell(page)?;
    press(page, "Tab", "Tab", 9, 0, None)?;
    thread::sleep(Duration::from_millis(150));
    let now_in = page.evaluate(
        "(document.activeElement?.closest?.('td')?.textContent ?? document.activeElement?.textContent ?? '').trim()",
    )?;
    let now_in = now_in.as_str().unwrap_or("");
    check(
        &mut results,
        now_in == "B",
        format!("in a table cell, Tab still moves to the next cell (now in \"{now_in}\")"),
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
    command == "test-slides-bullet-indent-browser"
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
                "command":"test-slides-bullet-indent-browser",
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
            "{failed} slides bullet-indent browser checks failed"
        )));
    }
    println!("slides bullet indent: Tab, panel tools and undo work in the real editor");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_bullet_indent_pins_the_complete_original() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(handles("test-slides-bullet-indent-browser"));
        assert!(!handles("test-slides-typed-list-browser"));
        assert_eq!(normalized_hash(&root.join(SOURCE)).unwrap(), PIN);
    }
}
