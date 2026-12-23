// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides copy-slides browser rig.
//! The original wrapper is pinned; every click, key and clipboard event comes
//! from Rust/CDP, without Playwright or a JavaScript host process.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path, thread, time::Duration};

const SOURCE: &str = "scripts/test-slides-copy-slides-browser.mjs";
const PIN: &str = "e10d2066fd9d95d312513742cfe9336fb0b0b90f03ffb8c24e6332b0fd11e7a4";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
const CTRL: u32 = 2;
const SHIFT: u32 = 8;
const CLIP_INIT: &str = r#"(()=>{window.__clips=[];const clip=navigator.clipboard??{};Object.defineProperty(navigator,'clipboard',{configurable:true,value:Object.assign(Object.create(Object.getPrototypeOf(clip)??Object.prototype),clip,{writeText:(t)=>{window.__clips.push(String(t));return Promise.resolve()},readText:()=>Promise.resolve(window.__clips.at(-1)??'')})})})()"#;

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
            "slides copy-slides original source changed; review its complete body before updating the pin",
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
    page.command("Page.bringToFront", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1440,"height":1000,"deviceScaleFactor":1,"mobile":false}),
    )?;
    page.command(
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source":CLIP_INIT}),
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
        "!!window.bento?.doc && document.querySelectorAll('.ed-sidebar .ed-thumb').length > 3",
    )?;
    thread::sleep(Duration::from_millis(500));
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

fn thumb(page: &mut Page, index: usize, modifier: u32) -> io::Result<()> {
    let expression = format!(
        "(()=>{{const n=document.querySelector('.ed-sidebar .ed-thumb[data-index=\"{index}\"]');if(!n)return null;n.scrollIntoView({{block:'center'}});const b=n.getBoundingClientRect();return {{x:b.x+b.width/2,y:b.y+b.height/2}}}})()"
    );
    let value = page.evaluate(&expression)?;
    let x = value["x"]
        .as_f64()
        .ok_or_else(|| invalid("thumb has no x"))?;
    let y = value["y"]
        .as_f64()
        .ok_or_else(|| invalid("thumb has no y"))?;
    let (name, code, vk) = match modifier {
        CTRL => ("Control", "ControlLeft", 17),
        SHIFT => ("Shift", "ShiftLeft", 16),
        _ => ("", "", 0),
    };
    if modifier != 0 {
        key(page, "rawKeyDown", name, code, vk, modifier)?;
    }
    mouse(page, "mouseMoved", x, y, 0, modifier)?;
    mouse(page, "mousePressed", x, y, 1, modifier)?;
    mouse(page, "mouseReleased", x, y, 0, modifier)?;
    if modifier != 0 {
        key(page, "keyUp", name, code, vk, 0)?;
    }
    thread::sleep(Duration::from_millis(200));
    Ok(())
}

fn copy(page: &mut Page) -> io::Result<Value> {
    page.evaluate(
        "(()=>{window.__clips.length=0;document.querySelectorAll('.ed-toast').forEach((t)=>t.remove());return true})()",
    )?;
    key(page, "rawKeyDown", "c", "KeyC", 67, CTRL)?;
    key(page, "keyUp", "c", "KeyC", 67, 0)?;
    thread::sleep(Duration::from_millis(250));
    page.evaluate(
        "(()=>{const raw=window.__clips.at(-1);let payload=null;try{payload=JSON.parse(raw)}catch{}const toasts=[...document.querySelectorAll('.ed-toast')].map((t)=>t.textContent.trim());return {payload,toast:toasts.at(-1)??''}})()",
    )
}

fn slide_ids(result: &Value) -> Vec<String> {
    result["payload"]["slides"]
        .as_array()
        .unwrap_or(&Vec::new())
        .iter()
        .filter_map(|s| s["id"].as_str().map(str::to_string))
        .collect()
}

fn any_state(result: &Value) -> bool {
    result["payload"]["slides"]
        .as_array()
        .unwrap_or(&Vec::new())
        .iter()
        .any(|s| s.get("stateOf").is_some_and(|v| !v.is_null()))
}

fn check(results: &mut Vec<(bool, String)>, condition: bool, message: impl Into<String>) {
    let message = message.into();
    println!("  {}    {}", if condition { "ok" } else { "FAIL" }, message);
    results.push((condition, message));
}

fn errors(page: &mut Page) -> Vec<String> {
    page.take_events()
        .into_iter()
        .filter(|event| event["method"] == "Runtime.exceptionThrown")
        .map(|event| event["params"]["exceptionDetails"].to_string())
        .collect()
}

fn run_scenarios(page: &mut Page) -> io::Result<Vec<(bool, String)>> {
    let mut results = Vec::new();
    let plan = page.evaluate(
        "(()=>{const s=window.bento.doc.slides;const st=s.findIndex((x)=>x.stateOf);const parent=s.findIndex((x)=>x.id===s[st]?.stateOf);const plain=s.findIndex((x,i)=>i<parent&&!x.stateOf&&!s.some((y)=>y.stateOf===x.id));return {parent,state:st,plain,ids:s.map((x)=>x.id),stateOf:s.map((x)=>x.stateOf??null)}})()",
    )?;
    let parent = plan["parent"].as_u64().unwrap_or(0) as usize;
    let state = plan["state"].as_u64().unwrap_or(0) as usize;
    let plain = plan["plain"].as_u64().unwrap_or(0) as usize;
    let ids: Vec<String> = plan["ids"]
        .as_array()
        .unwrap_or(&Vec::new())
        .iter()
        .filter_map(|v| v.as_str().map(str::to_string))
        .collect();
    let state_of: Vec<bool> = plan["stateOf"]
        .as_array()
        .unwrap_or(&Vec::new())
        .iter()
        .map(|v| !v.is_null())
        .collect();
    check(
        &mut results,
        parent >= 1 && state > parent && plain < parent,
        format!(
            "the starter deck has a plain slide ({plain}), a parent ({parent}) and its state ({state})"
        ),
    );

    println!("\ntwo thumbnails, one a parent with states\n");
    thumb(page, plain, 0)?;
    thumb(page, parent, CTRL)?;
    let r = copy(page)?;
    check(
        &mut results,
        r["payload"]["__bento"].as_str() == Some("clip")
            && r["payload"]["kind"].as_str() == Some("slides"),
        "the clipboard holds a Bento slides payload",
    );
    let got = slide_ids(&r);
    let want = vec![ids[plain].clone(), ids[parent].clone()];
    check(
        &mut results,
        got == want,
        format!("both slides, in deck order ({})", got.join(", ")),
    );
    check(
        &mut results,
        !any_state(&r) && !got.contains(&ids[state]),
        "no state slide rides along with its parent",
    );
    let toast = r["toast"].as_str().unwrap_or("").to_string();
    check(
        &mut results,
        toast == "Slides copied — ⌘V in any deck to paste them",
        format!("the toast is plural (\"{toast}\")"),
    );

    println!("\na Shift-click range across a parent and its states\n");
    let after = state_of
        .iter()
        .enumerate()
        .find(|(i, is_state)| *i > state && !*is_state)
        .map(|(i, _)| i)
        .unwrap_or(ids.len() - 1);
    thumb(page, plain, 0)?;
    thumb(page, after, SHIFT)?;
    let r = copy(page)?;
    let got = slide_ids(&r);
    let want: Vec<String> = ids
        .iter()
        .enumerate()
        .filter(|(i, _)| *i >= plain && *i <= after && !state_of[*i])
        .map(|(_, id)| id.clone())
        .collect();
    check(
        &mut results,
        got == want && !any_state(&r),
        format!(
            "every parent in the range, in order, and none of the states it crosses ({} of {} thumbnails)",
            got.len(),
            after - plain + 1
        ),
    );

    println!("\none slide\n");
    thumb(page, plain, 0)?;
    let r = copy(page)?;
    let got = slide_ids(&r);
    check(
        &mut results,
        got == vec![ids[plain].clone()],
        format!("just the current slide ({})", got.join(", ")),
    );
    let toast = r["toast"].as_str().unwrap_or("").to_string();
    check(
        &mut results,
        toast == "Slide copied — ⌘V in any deck to paste it",
        format!("the toast is singular (\"{toast}\")"),
    );
    let found = errors(page);
    check(
        &mut results,
        found.is_empty(),
        if found.is_empty() {
            "no page errors".to_string()
        } else {
            format!("no page errors: {}", found.join("; "))
        },
    );
    Ok(results)
}

pub fn handles(command: &str) -> bool {
    command == "test-slides-copy-slides-browser"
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
                "command":"test-slides-copy-slides-browser",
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
            "{failed} slides copy-slides browser checks failed"
        )));
    }
    println!(
        "slides thumbnail copy: multi-slide and Shift ranges copy parents only with plural/singular toasts"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_copy_slides_pins_the_complete_original() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(handles("test-slides-copy-slides-browser"));
        assert!(!handles("test-slides-inspector-tabs-browser"));
        assert_eq!(normalized_hash(&root.join(SOURCE)).unwrap(), PIN);
        assert!(CLIP_INIT.contains("readText"));
    }
}
