// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides paste-position browser rig.
//! The original wrapper is pinned; every key, mouse and clipboard event comes
//! from Rust/CDP, without Playwright or a JavaScript host process.
use crate::browser::{Browser, Page};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path, thread, time::Duration};

const SOURCE: &str = "scripts/test-slides-paste-position-browser.mjs";
const PIN: &str = "66e1e027599d6e50e3afb1d041f8787b97eee1aacfc14f8c61c88b73da06ef02";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
const CTRL: u32 = 2;
const CLIP_INIT: &str = r#"(()=>{window.__clips=[];const clip=navigator.clipboard??{};Object.defineProperty(navigator,'clipboard',{configurable:true,value:Object.assign(Object.create(Object.getPrototypeOf(clip)??Object.prototype),clip,{writeText:(t)=>{window.__clips.push(String(t));return Promise.resolve()}})})})()"#;
const FIRST_LOAD: &str = r#"(()=>{const d=JSON.parse(JSON.stringify(window.bento.doc));d.slides=[{id:'s1',background:'#ffffff',elements:[{id:'box',type:'shape',shape:'rect',x:200,y:160,w:180,h:120,rotation:0,opacity:1,fill:'#5E7699'}]},{id:'s2',background:'#ffffff',elements:[]}];window.bento.loadDoc(JSON.stringify(d));return true})()"#;
const GROUP_LOAD: &str = r#"(()=>{const d=JSON.parse(JSON.stringify(window.bento.doc));const box=(id,x)=>({id,type:'shape',shape:'rect',x,y:300,w:160,h:100,rotation:0,opacity:1,fill:'#5E7699',groupId:'g'});d.slides=[{id:'s1',background:'#ffffff',elements:[box('m1',200),box('m2',500)]}];window.bento.loadDoc(JSON.stringify(d));return true})()"#;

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
            "slides paste-position original source changed; review its complete body before updating the pin",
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
    page.wait("!!window.bento?.doc && !!document.querySelector('.ed-stage-scale')")?;
    Ok(page)
}

fn center(page: &mut Page, selector: &str) -> io::Result<(f64, f64)> {
    let expression = format!(
        "(()=>{{const b=document.querySelector({selector})?.getBoundingClientRect();if(!b)return null;return {{x:b.x+b.width/2,y:b.y+b.height/2}}}})()",
        selector = json!(selector)
    );
    let value = page.evaluate(&expression)?;
    Ok((
        value["x"]
            .as_f64()
            .ok_or_else(|| invalid("control has no x"))?,
        value["y"]
            .as_f64()
            .ok_or_else(|| invalid("control has no y"))?,
    ))
}

fn click_center(page: &mut Page, selector: &str, wait: u64) -> io::Result<()> {
    let (x, y) = center(page, selector)?;
    for kind in ["mouseMoved", "mousePressed", "mouseReleased"] {
        page.command(
            "Input.dispatchMouseEvent",
            json!({
                "type":kind,
                "x":x,
                "y":y,
                "button":if kind == "mouseMoved" { "none" } else { "left" },
                "buttons":if kind == "mousePressed" { 1 } else { 0 },
                "clickCount":1,
                "pointerType":"mouse"
            }),
        )?;
    }
    thread::sleep(Duration::from_millis(wait));
    Ok(())
}

fn combo(page: &mut Page, key: &str, code: &str, number: u32, modifiers: u32) -> io::Result<()> {
    for kind in ["rawKeyDown", "keyUp"] {
        page.command(
            "Input.dispatchKeyEvent",
            json!({
                "type":kind,
                "key":key,
                "code":code,
                "windowsVirtualKeyCode":number,
                "nativeVirtualKeyCode":number,
                "modifiers":if kind == "rawKeyDown" { modifiers } else { 0 }
            }),
        )?;
    }
    Ok(())
}

fn paste(page: &mut Page) -> io::Result<()> {
    page.evaluate(
        "(()=>{const dt=new DataTransfer();dt.setData('text/plain',window.__clips.at(-1));document.dispatchEvent(new ClipboardEvent('paste',{bubbles:true,cancelable:true,clipboardData:dt}));return true})()",
    )?;
    thread::sleep(Duration::from_millis(250));
    Ok(())
}

fn positions(page: &mut Page, slide: usize) -> io::Result<Vec<String>> {
    let expression =
        format!("window.bento.doc.slides[{slide}].elements.map((e)=>`${{e.x}},${{e.y}}`)");
    Ok(page
        .evaluate(&expression)?
        .as_array()
        .unwrap_or(&Vec::new())
        .iter()
        .filter_map(|v| v.as_str().map(str::to_string))
        .collect())
}

fn groups(page: &mut Page) -> io::Result<Vec<String>> {
    Ok(page
        .evaluate("window.bento.doc.slides[0].elements.map((e)=>e.groupId??'')")?
        .as_array()
        .unwrap_or(&Vec::new())
        .iter()
        .filter_map(|v| v.as_str().map(str::to_string))
        .collect())
}

fn fresh_group(gs: &[String]) -> bool {
    gs.len() == 4 && gs[2] == gs[3] && gs[2] != "g" && gs[0] == "g" && gs[1] == "g"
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
    page.evaluate(FIRST_LOAD)?;
    thread::sleep(Duration::from_millis(400));

    click_center(page, ".ed-stage-scale [data-el-id=\"box\"]", 150)?;
    combo(page, "c", "KeyC", 67, CTRL)?;
    thread::sleep(Duration::from_millis(150));
    let clip = page
        .evaluate("window.__clips.at(-1)??''")?
        .as_str()
        .unwrap_or("")
        .to_string();
    check(
        &mut results,
        clip.contains("\"__bento\":\"clip\""),
        "⌘C wrote a Bento clip payload",
    );

    click_center(page, ".ed-sidebar .ed-thumb[data-index=\"1\"]", 250)?;
    paste(page)?;
    let s2 = positions(page, 1)?;
    check(
        &mut results,
        s2.len() == 1 && s2[0] == "200,160",
        format!(
            "onto another slide it keeps its position ({})",
            s2.join(" ")
        ),
    );

    click_center(page, ".ed-sidebar .ed-thumb[data-index=\"0\"]", 250)?;
    paste(page)?;
    paste(page)?;
    let s1 = positions(page, 0)?;
    check(
        &mut results,
        s1.join(" ") == "200,160 220,180 240,200",
        format!(
            "onto the source slide it steps +20, then cascades ({})",
            s1.join(" ")
        ),
    );

    // groups duplicate and paste as groups of their own
    page.evaluate(GROUP_LOAD)?;
    thread::sleep(Duration::from_millis(400));
    click_center(page, ".ed-stage-scale [data-el-id=\"m1\"]", 200)?;
    let selection_len = page
        .evaluate("window.bento.selection.length")?
        .as_u64()
        .unwrap_or(0);
    check(
        &mut results,
        selection_len == 2,
        "precondition: a click selects the whole pair",
    );
    combo(page, "d", "KeyD", 68, CTRL)?;
    thread::sleep(Duration::from_millis(250));
    let gs = groups(page)?;
    check(
        &mut results,
        fresh_group(&gs),
        format!(
            "⌘D: the copies form one new group of their own ({})",
            gs.join(" ")
        ),
    );
    combo(page, "z", "KeyZ", 90, CTRL)?;
    thread::sleep(Duration::from_millis(250));
    click_center(page, ".ed-stage-scale [data-el-id=\"m1\"]", 200)?;
    combo(page, "c", "KeyC", 67, CTRL)?;
    thread::sleep(Duration::from_millis(150));
    paste(page)?;
    let gs = groups(page)?;
    check(
        &mut results,
        fresh_group(&gs),
        format!(
            "paste: the copies form one new group of their own ({})",
            gs.join(" ")
        ),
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
    command == "test-slides-paste-position-browser"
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
                "command":"test-slides-paste-position-browser",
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
            "{failed} slides paste-position browser checks failed"
        )));
    }
    println!(
        "slides clipboard: paste keeps position across slides, cascades on source, fresh group ids"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_paste_position_pins_the_complete_original() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(handles("test-slides-paste-position-browser"));
        assert!(!handles("test-slides-figma-paint-browser"));
        assert_eq!(normalized_hash(&root.join(SOURCE)).unwrap(), PIN);
        assert!(CLIP_INIT.contains("writeText"));
        assert!(FIRST_LOAD.contains("window.bento.loadDoc"));
    }
}
