// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides formatting-bar indent rig. The
//! original wrapper is pinned; every assertion is driven through the real
//! editor with trusted Chrome/CDP mouse and key events, without Playwright or
//! a JavaScript host process.
use crate::browser::{Browser, Page};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path, thread, time::Duration};

const SOURCE: &str = "scripts/test-slides-fmtbar-indent-browser.mjs";
const PIN: &str = "46da90c50768f327f770d42d3a396c8af5fff0db4187a5f12eefa236141e61f3";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
const UL: &str = "<ul><li>One</li><li>Two</li><li>Three</li></ul>";
const OL: &str = "<ol><li>One</li><li>Two</li><li>Three</li></ol>";
const PLAIN: &str = "Plain words here";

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
            "slides fmtbar indent original source changed; review its complete body before updating the pin",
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
    let ul = serde_json::to_string(UL).map_err(invalid)?;
    let ol = serde_json::to_string(OL).map_err(invalid)?;
    let expression = format!(
        "(()=>{{const ul={ul},ol={ol};const d=JSON.parse(JSON.stringify(window.bento.doc));const mk=(id,y,html)=>({{id,type:'text',x:120,y,w:520,h:150,rotation:0,opacity:1,html,fontSize:28,color:'#1E2A3A',align:'left'}});d.slides=[{{id:'s1',background:'#ffffff',elements:[mk('ul',40,ul),mk('ol',230,ol),mk('plain',420,'Plain words here')]}}];return !!window.bento.loadDoc(JSON.stringify(d))}})()"
    );
    if page.evaluate(&expression)? != true {
        return Err(invalid(
            "slides fmtbar indent rig could not load its document",
        ));
    }
    page.wait(
        "['ul','ol','plain'].every(id=>!!document.querySelector(`.ed-stage-scale [data-el-id=\"${id}\"] .bento-text-inner`))",
    )?;
    thread::sleep(Duration::from_millis(400));
    Ok(())
}

fn inner(id: &str) -> String {
    format!(".ed-stage-scale [data-el-id=\"{id}\"] .bento-text-inner")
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
    let expression = format!(
        "(()=>{{const e=document.querySelector('.ed-stage-scale [data-el-id=\"{id}\"]');if(!e)return null;const r=e.getBoundingClientRect();return r.width&&r.height?{{x:r.x+30,y:r.y+20}}:null}})()"
    );
    click_count(page, &expression, "the text element", 2)?;
    thread::sleep(Duration::from_millis(200));
    page.wait(&format!(
        "!!document.querySelector('.ed-stage-scale [data-el-id=\"{id}\"] [contenteditable=\"true\"]')"
    ))
}

fn select_word(page: &mut Page, id: &str, word: &str) -> io::Result<()> {
    let selector = serde_json::to_string(&inner(id)).map_err(invalid)?;
    let expected = serde_json::to_string(word).map_err(invalid)?;
    let expression = format!(
        "(([s,w])=>{{const root=document.querySelector(s);if(!root)return false;const walk=document.createTreeWalker(root,NodeFilter.SHOW_TEXT);for(let n=walk.nextNode();n;n=walk.nextNode())if(n.data.trim()===w){{const r=document.createRange();r.selectNodeContents(n);const sel=getSelection();sel.removeAllRanges();sel.addRange(r);return true}}return false}})([{selector},{expected}])"
    );
    if page.evaluate(&expression)? != true {
        return Err(invalid(format!(
            "slides fmtbar indent rig could not select {word:?} in {id}"
        )));
    }
    Ok(())
}

fn key(page: &mut Page, key: &str, code: &str, number: u32) -> io::Result<()> {
    for kind in ["keyDown", "keyUp"] {
        page.command(
            "Input.dispatchKeyEvent",
            json!({
                "type":kind,
                "key":key,
                "code":code,
                "windowsVirtualKeyCode":number,
                "nativeVirtualKeyCode":number,
                "modifiers":0
            }),
        )?;
    }
    Ok(())
}

fn leave(page: &mut Page) -> io::Result<()> {
    key(page, "Escape", "Escape", 27)?;
    thread::sleep(Duration::from_millis(250));
    Ok(())
}

fn bar_up(page: &mut Page) -> io::Result<bool> {
    thread::sleep(Duration::from_millis(150));
    Ok(page.evaluate("document.querySelectorAll('.ed-fmtbar').length>0")? == true)
}

fn bar_counts(page: &mut Page) -> io::Result<Value> {
    page.evaluate(
        "(()=>({bars:document.querySelectorAll('.ed-fmtbar').length,indent:document.querySelectorAll('.ed-fmtbar [data-indent=\"1\"]').length,outdent:document.querySelectorAll('.ed-fmtbar [data-indent=\"-1\"]').length}))()",
    )
}

fn button_state(page: &mut Page, direction: i32) -> io::Result<Value> {
    page.evaluate(&format!(
        "(()=>{{const e=document.querySelector('.ed-fmtbar [data-indent=\"{direction}\"]');if(!e)return {{present:false,enabled:false,disabled:false}};const disabled=e.hasAttribute('disabled')||e.disabled===true;return {{present:true,enabled:!disabled,disabled}}}})()"
    ))
}

fn click_button(page: &mut Page, direction: i32) -> io::Result<()> {
    let expression = format!(
        "(()=>{{const e=document.querySelector('.ed-fmtbar [data-indent=\"{direction}\"]');if(!e)return null;const r=e.getBoundingClientRect();return r.width&&r.height?{{x:r.x+r.width/2,y:r.y+r.height/2}}:null}})()"
    );
    click_count(page, &expression, "the indent button", 1)?;
    thread::sleep(Duration::from_millis(100));
    Ok(())
}

fn live(page: &mut Page, id: &str) -> io::Result<String> {
    let selector = serde_json::to_string(&inner(id)).map_err(invalid)?;
    let value = page.evaluate(&format!(
        r#"((s)=>{{const e=document.querySelector(s);if(!e)return null;return e.innerHTML.replace(/\s+/g,' ').replace(/<br>(?=<\/li>)/g,'')}})({selector})"#
    ))?;
    value
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| invalid(format!("{id} text box has no normalized html")))
}

fn selection_text(page: &mut Page) -> io::Result<String> {
    let value = page.evaluate("getSelection().toString()")?;
    value
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| invalid("the selection is not a string"))
}

fn label_left(page: &mut Page, id: &str) -> io::Result<Vec<f64>> {
    let selector = serde_json::to_string(&inner(id)).map_err(invalid)?;
    let expression = format!(
        r#"((s)=>{{const out=[];for(const li of document.querySelectorAll(s+' li')){{const t=[...li.childNodes].find(n=>n.nodeType===3);if(!t)return null;const r=document.createRange();r.selectNodeContents(t);out.push(Math.round(r.getBoundingClientRect().left))}}return out}})({selector})"#
    );
    let value = page.evaluate(&expression)?;
    let values = value
        .as_array()
        .ok_or_else(|| invalid(format!("{id} canvas list has no label geometry")))?
        .iter()
        .map(|entry| {
            entry
                .as_f64()
                .ok_or_else(|| invalid(format!("{id} canvas label has no x position")))
        })
        .collect::<io::Result<Vec<_>>>()?;
    Ok(values)
}

fn thumbnail_left(page: &mut Page, id: &str) -> io::Result<Vec<f64>> {
    let literal = serde_json::to_string(id).map_err(invalid)?;
    let expression = format!(
        r#"((i)=>{{const root=[...document.querySelectorAll(`[data-el-id="${{i}}"]`)].find(e=>!e.closest('.ed-stage-scale'));if(!root)return null;const out=[];for(const li of root.querySelectorAll('li')){{const t=[...li.childNodes].find(n=>n.nodeType===3);if(!t)return null;const r=document.createRange();r.selectNodeContents(t);out.push(r.getBoundingClientRect().left)}}return out}})({literal})"#
    );
    let value = page.evaluate(&expression)?;
    let values = value
        .as_array()
        .ok_or_else(|| invalid(format!("{id} sidebar thumbnail has no label geometry")))?
        .iter()
        .map(|entry| {
            entry
                .as_f64()
                .ok_or_else(|| invalid(format!("{id} thumbnail label has no x position")))
        })
        .collect::<io::Result<Vec<_>>>()?;
    Ok(values)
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

    load(page)?;
    for (id, tag, flat) in [("ul", "ul", UL), ("ol", "ol", OL)] {
        edit(page, id)?;
        select_word(page, id, "Two")?;
        bar_up(page)?;
        let counts = bar_counts(page)?;
        let indent = button_state(page, 1)?;
        let outdent = button_state(page, -1)?;
        check(
            &mut results,
            counts["bars"].as_u64() == Some(1)
                && counts["indent"].as_u64() == Some(1)
                && counts["outdent"].as_u64() == Some(1),
            "the bar has Outdent and Indent".into(),
        );
        check(
            &mut results,
            indent["enabled"] == true && outdent["enabled"] == true,
            "enabled inside a list".into(),
        );

        click_button(page, 1)?;
        let current = live(page, id)?;
        let nested =
            format!("<{tag}><li>One<{tag}><li>Two</li></{tag}></li><li>Three</li></{tag}>");
        check(
            &mut results,
            current == nested,
            format!("Indent nests item 2 ({current})"),
        );
        let selected = selection_text(page)?;
        check(
            &mut results,
            selected == "Two" && bar_up(page)?,
            "the selection and the bar stay".into(),
        );

        let lefts = label_left(page, id)?;
        check(
            &mut results,
            lefts.len() == 3 && lefts[1] > lefts[0] + 10.0 && lefts[2] == lefts[0],
            format!("the nested item is painted further in on the canvas ({lefts:?})"),
        );

        click_button(page, -1)?;
        let current = live(page, id)?;
        check(
            &mut results,
            current == flat,
            format!("Outdent puts it back ({current})"),
        );

        select_word(page, id, "One")?;
        bar_up(page)?;
        click_button(page, 1)?;
        let current = live(page, id)?;
        check(
            &mut results,
            current == flat,
            format!("the first item cannot indent ({current})"),
        );

        click_button(page, -1)?;
        let current = live(page, id)?;
        check(
            &mut results,
            current == flat,
            format!("a top-level item cannot outdent ({current})"),
        );

        select_word(page, id, "Two")?;
        bar_up(page)?;
        click_button(page, 1)?;
        leave(page)?;
        let thumb = thumbnail_left(page, id)?;
        let rounded: Vec<i64> = thumb.iter().map(|value| value.round() as i64).collect();
        check(
            &mut results,
            thumb.len() == 3 && thumb[1] > thumb[0] && thumb[2] == thumb[0],
            format!("and in the sidebar thumbnail ({rounded:?})"),
        );
    }

    edit(page, "plain")?;
    select_word(page, "plain", PLAIN)?;
    check(&mut results, bar_up(page)?, "the bar is up".into());
    let indent = button_state(page, 1)?;
    let outdent = button_state(page, -1)?;
    check(
        &mut results,
        indent["disabled"] == true && outdent["disabled"] == true,
        "both buttons are disabled".into(),
    );
    let before = live(page, "plain")?;
    click_button(page, 1)?;
    let after = live(page, "plain")?;
    check(
        &mut results,
        after == before,
        "a click changes nothing".into(),
    );
    leave(page)?;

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
    command == "test-slides-fmtbar-indent-browser"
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
                "command":"test-slides-fmtbar-indent-browser",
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
            "{failed} slides fmtbar indent browser checks failed"
        )));
    }
    println!("slides formatting bar: Indent and Outdent nest lists without losing the selection");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_fmtbar_indent_pins_the_complete_original() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(handles("test-slides-fmtbar-indent-browser"));
        assert!(!handles("test-slides-code-run-exit-browser"));
        assert_eq!(normalized_hash(&root.join(SOURCE)).unwrap(), PIN);
    }
}
