// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged bento/type find-opening browser rig.
//! The original wrapper is pinned; every assertion is driven through the real
//! editor with trusted Chrome/CDP mouse and key events, without Playwright or
//! a JavaScript host process.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path, thread, time::Duration};

const SOURCE: &str = "scripts/test-type-find-browser.mjs";
const PIN: &str = "efffb4a39a952f002274877f1182624b740c555b3a324edbcca65b796072f756";
const SHELL: &str = "type/dist-single/Bento_Type.bento.html";
const STARTS: [&str; 4] = [
    "the editor as it opens",
    "the side panel hidden",
    "the Review tab showing",
    "the Pages view showing",
];
const OPENERS: [&str; 3] = ["the toolbar button", "⌘F", "Ctrl+F"];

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
            "type find original source changed; review its complete body before updating the pin",
        ));
    }
    let shell = root.join(SHELL).canonicalize().map_err(|_| {
        invalid(
            "type packaged shell is missing; build it with bentoo build-checked --app type --single before running this rig",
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
    page.wait("!!window.bento?.doc && !!document.querySelector('#paper p[data-kind=para]')")?;
    click(
        &mut page,
        r#"(()=>{const e=document.querySelector('#paper p[data-kind=para]');if(!e)return null;const r=e.getBoundingClientRect();return r.width&&r.height?{x:r.x+4,y:r.y+r.height/2}:null})()"#,
        "the first paragraph",
    )?;
    Ok(page)
}

fn click(page: &mut Page, point: &str, what: &str) -> io::Result<()> {
    let location = page.evaluate(point)?;
    let (Some(x), Some(y)) = (location["x"].as_f64(), location["y"].as_f64()) else {
        return Err(invalid(format!("{what} is not visible or has no box")));
    };
    page.command(
        "Input.dispatchMouseEvent",
        json!({"type":"mouseMoved","x":x,"y":y}),
    )?;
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

fn click_selector(page: &mut Page, selector: &str, what: &str) -> io::Result<()> {
    let literal = serde_json::to_string(selector).map_err(invalid)?;
    let expression = format!(
        "(()=>{{const e=document.querySelector({literal});if(!e)return null;const r=e.getBoundingClientRect();return r.width&&r.height?{{x:r.x+r.width/2,y:r.y+r.height/2}}:null}})()"
    );
    click(page, &expression, what)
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

/// Playwright's `keyboard.type`: one trusted key event per character.
fn type_text(page: &mut Page, text: &str) -> io::Result<()> {
    for character in text.chars() {
        let value = character.to_string();
        let upper = character.to_ascii_uppercase();
        if !upper.is_ascii_alphabetic() {
            return Err(invalid(format!("unsupported rig character: {character:?}")));
        }
        let code = format!("Key{upper}");
        let number = u32::from(upper) - u32::from('A') + 65;
        let modifiers = if character.is_ascii_uppercase() { 8 } else { 0 };
        key(page, &value, &code, number, modifiers, Some(&value))?;
    }
    Ok(())
}

fn apply_start(page: &mut Page, start: &str) -> io::Result<()> {
    match start {
        "the editor as it opens" => Ok(()),
        "the side panel hidden" => {
            click_selector(page, "#sidebar", "the sidebar button")?;
            page.wait("document.querySelector('.t-main').classList.contains('t-side-off')")
        }
        "the Review tab showing" => {
            click_selector(
                page,
                ".t-tabs button[data-tab=\"review\"]",
                "the Review tab",
            )?;
            page.wait("document.querySelector('.t-tabs button[data-tab=\"review\"]').classList.contains('on')")
        }
        "the Pages view showing" => {
            click_selector(
                page,
                "#navSeg button[data-view=\"pages\"]",
                "the Pages view button",
            )?;
            page.wait("document.querySelector('#navSeg button[data-view=\"pages\"]').classList.contains('on')")
        }
        other => Err(invalid(format!("unknown rig start state: {other}"))),
    }
}

fn open_find(page: &mut Page, opener: &str) -> io::Result<()> {
    match opener {
        "the toolbar button" => click_selector(page, "#tool-find", "the find toolbar button"),
        "⌘F" => key(page, "f", "KeyF", 70, 4, None),
        "Ctrl+F" => key(page, "f", "KeyF", 70, 2, None),
        other => Err(invalid(format!("unknown rig opener: {other}"))),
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

fn run_scenarios(browser: &Browser, shell: &str) -> io::Result<Vec<(bool, String)>> {
    let mut results = Vec::new();
    let mut page_errors = Vec::new();
    for start in STARTS {
        for opener in OPENERS {
            let mut page = arrive(browser, shell)?;
            apply_start(&mut page, start)?;
            let hidden_before = page.evaluate(
                "!(document.querySelector('.t-find-q')?.getBoundingClientRect().width ?? 0)",
            )? == true;
            open_find(&mut page, opener)?;
            thread::sleep(Duration::from_millis(200));
            let state = page.evaluate(
                r#"(()=>{const q=document.querySelector('.t-find-q');if(!q)return {shown:false,focused:false};const r=q.getBoundingClientRect();return {shown:r.width>0&&r.height>0,focused:document.activeElement===q}})()"#,
            )?;
            type_text(&mut page, "Payment")?;
            thread::sleep(Duration::from_millis(300));
            let count_value = page
                .evaluate("document.querySelector('.t-find-count')?.textContent?.trim() ?? ''")?;
            let count = count_value.as_str().unwrap_or("");
            let shown = state["shown"] == true;
            let focused = state["focused"] == true;
            let searched = count.chars().any(|c| ('1'..='9').contains(&c));
            check(
                &mut results,
                hidden_before && shown && focused && searched,
                format!(
                    "from {start}, {opener} opens find: the box was hidden, is now on screen ({shown}) and focused ({focused}), and typing searches (\"{count}\")"
                ),
            );
            page_errors.extend(exceptions(page.take_events()));
            page.command("Page.close", json!({}))?;
        }
    }
    check(
        &mut results,
        page_errors.is_empty(),
        format!(
            "no page errors across all twelve pages {}",
            serde_json::to_string(&page_errors).map_err(invalid)?
        ),
    );
    Ok(results)
}

pub fn handles(command: &str) -> bool {
    command == "test-type-find-browser"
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
    let results = run_scenarios(&browser, &shell)?;
    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let failed = results.len() - passed;
    if machine {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "command":"test-type-find-browser",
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
        return Err(invalid(format!("{failed} type find browser checks failed")));
    }
    println!("bento/type find opens from toolbar, Meta+F and Ctrl+F in every starting state");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_type_find_pins_the_complete_original() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(handles("test-type-find-browser"));
        assert!(!handles("test-type-boot-browser"));
        assert_eq!(STARTS.len(), 4);
        assert_eq!(OPENERS.len(), 3);
        assert_eq!(normalized_hash(&root.join(SOURCE)).unwrap(), PIN);
    }
}
