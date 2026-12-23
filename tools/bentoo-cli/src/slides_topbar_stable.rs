// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides topbar-stability browser rig.
//! The original wrapper is pinned; every save, title edit and key comes from
//! Rust/CDP, without Playwright or a JavaScript host process.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::Path,
    thread,
    time::{Duration, Instant},
};

const SOURCE: &str = "scripts/test-slides-topbar-stable-browser.mjs";
const PIN: &str = "1b915401c5d51d777d59f61a7fcf81949dd07e2d2aae192c1c74120ce5813578";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
const CTRL: u32 = 2;
const STUB: &str = r#"(()=>{const handle={name:'stable-test.bento.html',kind:'file',async queryPermission(){return 'granted'},async requestPermission(){return 'granted'},async createWritable(){return {async write(){},async close(){}}}};window.showSaveFilePicker=async()=>handle})()"#;
const RECTS: &str = r#"(()=>Object.fromEntries([['Undo (⌘Z)','undo'],['Redo (⇧⌘Z)','redo']].map(([t,cmd])=>{const b=[...document.querySelectorAll('.ed-topbar .ed-btn')].find((x)=>x.dataset.cmd===cmd&&x.getBoundingClientRect().width);const r=b?.getBoundingClientRect();return [t,r?`${r.x.toFixed(1)},${r.y.toFixed(1)},${r.width.toFixed(1)}`:'missing']})))()"#;
const TAG: &str = r#"(()=>{const t=document.querySelector('.ed-autosaved.show'),bar=document.querySelector('.ed-topbar');if(!t)return null;const r=t.getBoundingClientRect(),b=bar.getBoundingClientRect();return {text:t.textContent,inBar:r.top>=b.top-1&&r.bottom<=b.bottom+1&&r.width>0,opacity:+getComputedStyle(t).opacity}})()"#;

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
            "slides topbar-stable original source changed; review its complete body before updating the pin",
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

fn arrive(browser: &Browser, shell: &str, width: u32, height: u32) -> io::Result<Page> {
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Page.bringToFront", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.set_accept_dialogs(true);
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":width,"height":height,"deviceScaleFactor":1,"mobile":false}),
    )?;
    page.command(
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source":STUB}),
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
    thread::sleep(Duration::from_millis(400));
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

fn press(page: &mut Page, name: &str, code: &str, vk: u32, modifiers: u32) -> io::Result<()> {
    key(page, "rawKeyDown", name, code, vk, modifiers)?;
    key(page, "keyUp", name, code, vk, 0)
}

fn fill_title(page: &mut Page, value: &str) -> io::Result<()> {
    page.evaluate(&format!(
        "(()=>{{const s=document.querySelector('.ed-title');if(!s)return false;s.focus();s.value={};s.dispatchEvent(new Event('input',{{bubbles:true}}));s.dispatchEvent(new Event('change',{{bubbles:true}}));s.blur();return true}})()",
        json!(value)
    ))?;
    press(page, "Tab", "Tab", 9, 0)
}

fn click_xy(page: &mut Page, x: f64, y: f64) -> io::Result<()> {
    for (kind, buttons) in [("mouseMoved", 0), ("mousePressed", 1), ("mouseReleased", 0)] {
        page.command(
            "Input.dispatchMouseEvent",
            json!({
                "type":kind,"x":x,"y":y,
                "button":if kind == "mouseMoved" { "none" } else { "left" },
                "buttons":buttons,"clickCount":1,"pointerType":"mouse"
            }),
        )?;
    }
    Ok(())
}

fn rects(page: &mut Page) -> io::Result<Value> {
    page.evaluate(RECTS)
}

fn wait_show(page: &mut Page, timeout: Duration) -> io::Result<bool> {
    let until = Instant::now() + timeout;
    loop {
        if exists_show(page)? {
            return Ok(true);
        }
        if Instant::now() >= until {
            return Ok(false);
        }
        thread::sleep(Duration::from_millis(50));
    }
}

fn exists_show(page: &mut Page) -> io::Result<bool> {
    Ok(page
        .evaluate("!!document.querySelector('.ed-autosaved.show')")?
        .as_bool()
        .unwrap_or(false))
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

fn scenario(
    browser: &Browser,
    shell: &str,
    label: &str,
    width: u32,
    height: u32,
) -> io::Result<Vec<(bool, String)>> {
    let mut results = Vec::new();
    println!("\n{label} ({width}px)\n");
    let mut page = arrive(browser, shell, width, height)?;
    press(&mut page, "s", "KeyS", 83, CTRL)?;
    thread::sleep(Duration::from_millis(600));
    let base = rects(&mut page)?;
    let undo = base["Undo (⌘Z)"].as_str().unwrap_or("missing");
    let redo = base["Redo (⇧⌘Z)"].as_str().unwrap_or("missing");
    let expected = undo != "missing" && (label == "phone" || redo != "missing");
    check(
        &mut results,
        expected,
        format!(
            "{} on the bar ({})",
            if label == "phone" {
                "Undo is"
            } else {
                "Undo and Redo are"
            },
            base
        ),
    );
    fill_title(&mut page, "Stability check")?;
    let _ = wait_show(&mut page, Duration::from_secs(6));
    let during = rects(&mut page)?;
    let tag = page.evaluate(TAG)?;
    let in_bar = tag
        .as_object()
        .is_some_and(|o| o.get("inBar").and_then(Value::as_bool).unwrap_or(false));
    check(
        &mut results,
        in_bar,
        format!("the \"Saved\" flash shows, inside the bar ({tag})"),
    );
    check(
        &mut results,
        during == base,
        format!("Undo and Redo do not move while it shows ({during})"),
    );
    thread::sleep(Duration::from_millis(2000));
    let after = rects(&mut page)?;
    check(&mut results, after == base, "nor after it fades");
    fill_title(&mut page, "stable-test")?;
    thread::sleep(Duration::from_millis(300));
    let quiet = rects(&mut page)?;
    check(
        &mut results,
        quiet == base,
        format!("renaming the deck to its file's name leaves them put ({quiet})"),
    );
    click_xy(&mut page, 10.0, height as f64 - 10.0)?;
    press(&mut page, "z", "KeyZ", 90, CTRL)?;
    thread::sleep(Duration::from_millis(300));
    let undone = page.evaluate("window.bento.doc.title")?;
    let undone = undone.as_str().unwrap_or("");
    let undone_rects = rects(&mut page)?;
    check(
        &mut results,
        undone != "stable-test" && undone_rects == base,
        format!("and so does undoing it (title \"{undone}\")"),
    );
    let found = errors(&mut page);
    check(
        &mut results,
        found.is_empty(),
        if found.is_empty() {
            "no page errors".to_string()
        } else {
            format!("no page errors: {}", found.join("; "))
        },
    );
    page.command("Page.close", json!({}))?;
    Ok(results)
}

pub fn handles(command: &str) -> bool {
    command == "test-slides-topbar-stable-browser"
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
    let mut results = Vec::new();
    for (label, width, height) in [("desktop", 1440, 900), ("phone", 390, 844)] {
        results.extend(scenario(&browser, &shell, label, width, height)?);
    }
    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let failed = results.len() - passed;
    if machine {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "command":"test-slides-topbar-stable-browser",
                "shell":shell,
                "shell_sha256":shell_hash,
                "original_source_sha256":PIN,
                "viewports":["desktop 1440x900","phone 390x844"],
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
            "{failed} slides topbar-stable browser checks failed"
        )));
    }
    println!("slides topbar: Undo/Redo stay put through saved flash, rename and undo");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_topbar_stable_pins_the_complete_original() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(handles("test-slides-topbar-stable-browser"));
        assert!(!handles("test-slides-shortcuts-ui-browser"));
        assert_eq!(normalized_hash(&root.join(SOURCE)).unwrap(), PIN);
        assert!(STUB.contains("showSaveFilePicker"));
    }
}
