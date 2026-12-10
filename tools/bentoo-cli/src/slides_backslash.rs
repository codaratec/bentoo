// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides typed-backslash browser rig. The
//! original wrapper is pinned; every assertion is driven through the real
//! editor with trusted Chrome/CDP mouse and key events, without Playwright or
//! a JavaScript host process.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path, thread, time::Duration};

const SOURCE: &str = "scripts/test-slides-backslash-browser.mjs";
const PIN: &str = "df67ed6c4382856744aa5d9fc588e2116a097507a92def7fdde3308d2f1fcc39";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
const IDS: [&str; 3] = ["a", "b", "c"];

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
            "slides backslash original source changed; review its complete body before updating the pin",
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
    page.wait("!!window.bento?.doc && !!document.querySelector('.ed-stage-scale')")?;

    let elements = json!(IDS
        .iter()
        .enumerate()
        .map(|(i, id)| {
            json!({"id":id,"type":"text","x":120,"y":60+i*180,"w":520,"h":120,
                   "rotation":0,"opacity":1,"html":"x","fontSize":28,"color":"#1E2A3A","align":"left"})
        })
        .collect::<Vec<_>>());
    let mut expression = String::from("(()=>{const d=JSON.parse(JSON.stringify(window.bento.doc));d.slides=[{id:'s1',background:'#ffffff',elements:");
    expression.push_str(&elements.to_string());
    expression.push_str("}];return !!window.bento.loadDoc(JSON.stringify(d))})()");
    if page.evaluate(&expression)? != true {
        return Err(invalid("slides backslash rig could not load its document"));
    }
    thread::sleep(Duration::from_millis(400));
    Ok(page)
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
/// editor sees each insertion (and its markdown autoformat) separately.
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
            '-' => (value.clone(), "Minus".into(), 189, 0),
            '\\' => (value.clone(), "Backslash".into(), 220, 0),
            '*' => (value.clone(), "Digit8".into(), 56, 8),
            other => return Err(invalid(format!("unsupported rig character: {other:?}"))),
        };
        key(page, &key_name, &code, number, modifiers, Some(&value))?;
    }
    Ok(())
}

fn dblclick(page: &mut Page, id: &str) -> io::Result<()> {
    let selector = json!(format!(".ed-stage-scale [data-el-id=\"{id}\"]"));
    let expression = format!("(()=>{{const e=document.querySelector({selector});if(!e)throw Error('Missing text element');const r=e.getBoundingClientRect();if(!r.width||!r.height)throw Error('Hidden text element');return {{x:r.x+30,y:r.y+20}}}})()");
    let point = page.evaluate(&expression)?;
    let (x, y) = (point["x"].as_f64(), point["y"].as_f64());
    let (Some(x), Some(y)) = (x, y) else {
        return Err(invalid(format!("no bounding box for text element {id}")));
    };
    page.command(
        "Input.dispatchMouseEvent",
        json!({"type":"mouseMoved","x":x,"y":y}),
    )?;
    for count in 1..=2 {
        for kind in ["mousePressed", "mouseReleased"] {
            page.command(
                "Input.dispatchMouseEvent",
                json!({"type":kind,"x":x,"y":y,"button":"left",
                       "buttons":if kind == "mousePressed" { 1 } else { 0 },
                       "clickCount":count}),
            )?;
        }
    }
    page.wait(&format!(
        "!!document.querySelector('[data-el-id=\"{id}\"] [contenteditable=\"true\"]')"
    ))
}

fn leave(page: &mut Page, id: &str) -> io::Result<()> {
    key(page, "Escape", "Escape", 27, 0, None)?;
    thread::sleep(Duration::from_millis(250));
    page.wait(&format!(
        "!document.querySelector('[data-el-id=\"{id}\"] [contenteditable=\"true\"]')"
    ))
}

fn retype(page: &mut Page, id: &str, text: &str) -> io::Result<()> {
    dblclick(page, id)?;
    let modifier = if page.evaluate("/Mac|iPhone|iPad/.test(navigator.platform)")? == true {
        4
    } else {
        2
    };
    key(page, "a", "KeyA", 65, modifier, None)?;
    type_text(page, text)?;
    leave(page, id)
}

fn html(page: &mut Page, id: &str) -> io::Result<String> {
    let value = page.evaluate(&format!(
        "window.bento.doc.slides[0].elements.find(e=>e.id==='{id}').html"
    ))?;
    value
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| invalid("text element has no html"))
}

fn check(results: &mut Vec<(bool, String)>, condition: bool, message: String) {
    println!("  {}    {}", if condition { "ok" } else { "FAIL" }, message);
    results.push((condition, message));
}

fn run_scenarios(page: &mut Page) -> io::Result<Vec<(bool, String)>> {
    let mut results = Vec::new();

    retype(page, "a", "a\\-b")?;
    let a = html(page, "a")?;
    check(
        &mut results,
        a == "a\\-b",
        format!("scenario 1: a\\-b stays ({a})"),
    );

    retype(page, "b", "a\\\\-b")?;
    let b = html(page, "b")?;
    check(
        &mut results,
        b == "a\\\\-b",
        format!("scenario 2: a\\\\-b stays ({b})"),
    );
    dblclick(page, "b")?;
    leave(page, "b")?;
    let b = html(page, "b")?;
    check(
        &mut results,
        b == "a\\\\-b",
        format!("scenario 2: and after reopening and leaving ({b})"),
    );

    retype(page, "c", "\\*x\\*")?;
    let c = html(page, "c")?;
    check(
        &mut results,
        c == "*x*",
        format!("a real escape still collapses ({c})"),
    );
    dblclick(page, "c")?;
    leave(page, "c")?;
    let c = html(page, "c")?;
    check(
        &mut results,
        c == "*x*",
        format!("and reopening changes nothing ({c})"),
    );

    let errors: Vec<Value> = page
        .take_events()
        .into_iter()
        .filter(|event| event["method"] == "Runtime.exceptionThrown")
        .map(|event| json!(event["params"]["exceptionDetails"].to_string()))
        .collect();
    check(
        &mut results,
        errors.is_empty(),
        format!(
            "no page errors {}",
            errors
                .iter()
                .map(Value::to_string)
                .collect::<Vec<_>>()
                .join(", ")
        ),
    );
    Ok(results)
}

pub fn handles(command: &str) -> bool {
    command == "test-slides-backslash-browser"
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
                "command":"test-slides-backslash-browser",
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
            "{failed} slides backslash browser checks failed"
        )));
    }
    println!("slides typed backslashes: literal escapes survive commit and reopen, real escape still collapses");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_backslash_pins_the_complete_original() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(handles("test-slides-backslash-browser"));
        assert!(!handles("test-save-browser"));
        assert_eq!(normalized_hash(&root.join(SOURCE)).unwrap(), PIN);
        assert_eq!(IDS.len(), 3);
    }
}
