// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides code-run-exit browser rig. The
//! original wrapper is pinned; every assertion is driven through the real
//! editor with trusted Chrome/CDP mouse and key events, without Playwright or
//! a JavaScript host process.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path, thread, time::Duration};

const SOURCE: &str = "scripts/test-slides-code-run-exit-browser.mjs";
const PIN: &str = "d26f268455512fbd2e16d0d4f649843aaac27fdd868b629ebdb8e99b1df5524e";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
const ID: &str = "t1";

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
            "slides code-run-exit original source changed; review its complete body before updating the pin",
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

fn load(page: &mut Page, source: &str) -> io::Result<()> {
    let literal = serde_json::to_string(source).map_err(invalid)?;
    let expression = format!(
        "(()=>{{const h={literal};const d=JSON.parse(JSON.stringify(window.bento.doc));d.slides=[{{id:'s1',background:'#ffffff',elements:[{{id:'t1',type:'text',x:100,y:200,w:800,h:200,rotation:0,opacity:1,html:h,fontSize:32,color:'#1e2a3a'}}]}}];return !!window.bento.loadDoc(JSON.stringify(d))}})()"
    );
    if page.evaluate(&expression)? != true {
        return Err(invalid(
            "slides code-run-exit rig could not load its document",
        ));
    }
    thread::sleep(Duration::from_millis(400));
    Ok(())
}

fn html(page: &mut Page) -> io::Result<String> {
    let value = page.evaluate(&format!(
        "window.bento.doc.slides[0].elements.find(e=>e.id==='{ID}').html"
    ))?;
    value
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| invalid("text element has no html"))
}

fn click(page: &mut Page, point: &str, what: &str, count: u32) -> io::Result<()> {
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

fn edit(page: &mut Page) -> io::Result<()> {
    click(
        page,
        r#"(()=>{const e=document.querySelector('.ed-stage-scale [data-el-id="t1"]');if(!e)return null;const r=e.getBoundingClientRect();return r.width&&r.height?{x:r.x+30,y:r.y+15}:null})()"#,
        "the text element",
        2,
    )?;
    thread::sleep(Duration::from_millis(250));
    page.wait("!!document.querySelector('[data-el-id=\"t1\"] [contenteditable=\"true\"]')")
}

fn leave(page: &mut Page) -> io::Result<()> {
    click(
        page,
        r#"(()=>{const e=document.querySelector('.ed-stage-scale');if(!e)return null;const r=e.getBoundingClientRect();return r.width&&r.height?{x:r.x+20,y:r.y+r.height-20}:null})()"#,
        "the canvas",
        1,
    )?;
    thread::sleep(Duration::from_millis(250));
    page.wait("!document.querySelector('[data-el-id=\"t1\"] [contenteditable=\"true\"]')")
}

fn click_right_of(page: &mut Page, nth: usize) -> io::Result<()> {
    let expression = format!(
        "(()=>{{const e=document.querySelectorAll('.ed-stage-scale [data-el-id=\"t1\"] code')[{nth}];if(!e)return null;const c=e.getBoundingClientRect();return {{x:c.right+40,y:c.top+c.height/2}}}})()"
    );
    click(page, &expression, "the point right of the code run", 1)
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

/// Playwright's `keyboard.type(' after', { delay: 15 })`: one trusted key
/// event per character, matching the editor's real insertion path.
fn type_after(page: &mut Page) -> io::Result<()> {
    for character in " after".chars() {
        let value = character.to_string();
        let (code, number) = if character == ' ' {
            ("Space".to_string(), 32)
        } else {
            let upper = character.to_ascii_uppercase();
            (
                format!("Key{upper}"),
                u32::from(upper) - u32::from('A') + 65,
            )
        };
        key(page, &value, &code, number, 0, Some(&value))?;
        thread::sleep(Duration::from_millis(15));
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

fn exceptions(events: Vec<Value>) -> Vec<String> {
    events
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

    load(page, "Hello <code>code</code>")?;
    edit(page)?;
    click_right_of(page, 0)?;
    type_after(page)?;
    leave(page)?;
    let first = html(page)?;
    check(
        &mut results,
        first == "Hello <code>code</code> after",
        format!("click at the end, type: plain text ({first})"),
    );

    load(page, "First line<br>Hello <code>code</code>")?;
    edit(page)?;
    key(page, "ArrowDown", "ArrowDown", 40, modifier, None)?;
    key(page, "End", "End", 35, 0, None)?;
    type_after(page)?;
    leave(page)?;
    let second = html(page)?;
    check(
        &mut results,
        second == "First line<br>Hello <code>code</code> after",
        format!("⌘↓ + End in the last line: plain text ({second})"),
    );

    load(page, "Hello <code>code</code><br>Second line")?;
    edit(page)?;
    click_right_of(page, 0)?;
    type_after(page)?;
    leave(page)?;
    let third = html(page)?;
    check(
        &mut results,
        third == "Hello <code>code</code> after<br>Second line",
        format!("a code run ending the FIRST line: plain text ({third})"),
    );

    for source in [
        "Hello <code>code</code>",
        "A <code>mid</code> line<br>End <code>run</code>",
    ] {
        load(page, source)?;
        let dirty_before = page
            .evaluate("!!document.querySelector('.ed-dirty')?.classList.contains('on')")?
            == true;
        edit(page)?;
        key(page, "Escape", "Escape", 27, 0, None)?;
        leave(page)?;
        let current = html(page)?;
        check(
            &mut results,
            current == source && !current.contains('\u{200b}'),
            format!("open and close \"{source}\": html identical, no zero-width space saved"),
        );
        let dirty_after = page
            .evaluate("!!document.querySelector('.ed-dirty')?.classList.contains('on')")?
            == true;
        check(
            &mut results,
            dirty_after == dirty_before,
            "and the deck is no dirtier than before".into(),
        );
    }

    let errors = exceptions(page.take_events());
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
    command == "test-slides-code-run-exit-browser"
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
                "command":"test-slides-code-run-exit-browser",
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
            "{failed} slides code-run-exit browser checks failed"
        )));
    }
    println!("slides code run at end of line: typing stays plain, open/close is inert");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_code_run_exit_pins_the_complete_original() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(handles("test-slides-code-run-exit-browser"));
        assert!(!handles("test-slides-backslash-browser"));
        assert_eq!(normalized_hash(&root.join(SOURCE)).unwrap(), PIN);
    }
}
