// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides font-lifecycle browser rig.
//! The original wrapper and its two font fixtures are pinned; every Replace
//! from JSON, title edit and font check comes from Rust/CDP, without Playwright
//! or a JavaScript host process.
use crate::browser::{Browser, Page};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path, thread, time::Duration};

const SOURCE: &str = "scripts/test-slides-font-lifecycle-browser.mjs";
const PIN: &str = "6f13afda11db5b408b8acec1d301880715cbedcae7be42a4623acfecd3974a2e";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
const FONT400: &str = "scripts/gallery-fonts/SpaceMono-400-latin.woff2";
const FONT400_PIN: &str = "e0c8e616bda27642f4c3cebaecff6525d901e73afc8a227cbbb0f2af4810f300";
const FONT700: &str = "scripts/gallery-fonts/SpaceMono-700-latin.woff2";
const FONT700_PIN: &str = "af7cf6d2b897ec453acdcdacde4e9bcc8410718af5914de865b453e09f10eebc";
const BOOT: &str = "!!window.bento?.doc && !!document.querySelector('.ed-logo')";
const APPLY: &str = "(()=>{const b=[...document.querySelectorAll('.ed-about-overlay button')].find((x)=>x.textContent.trim()==='Apply');if(!b)return null;const r=b.getBoundingClientRect();return {x:r.x+r.width/2,y:r.y+r.height/2}})()";
const ABSENT: &str = "(()=>!document.getElementById('bento-fonts').textContent.includes('Review516') && ![...document.fonts].some((f)=>f.family.includes('Review516')))()";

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

fn raw_hash(path: &Path) -> io::Result<String> {
    Ok(format!("{:x}", Sha256::digest(fs::read(path)?)))
}

fn approve(root: &Path) -> io::Result<(String, String, String, String)> {
    let source_hash = normalized_hash(&root.join(SOURCE))?;
    if source_hash != PIN {
        return Err(invalid(
            "slides font-lifecycle original source changed; review its complete body before updating the pin",
        ));
    }
    if raw_hash(&root.join(FONT400))? != FONT400_PIN
        || raw_hash(&root.join(FONT700))? != FONT700_PIN
    {
        return Err(invalid(
            "slides gallery font fixtures changed; review them before updating the pins",
        ));
    }
    let shell = root.join(SHELL).canonicalize().map_err(|_| {
        invalid(
            "slides packaged shell is missing; build it with bentoo build --app slides before running this rig",
        )
    })?;
    let shell_hash = raw_hash(&shell)?;
    Ok((
        shell.to_string_lossy().into_owned(),
        shell_hash,
        format!(
            "data:font/woff2;base64,{}",
            STANDARD.encode(fs::read(root.join(FONT400))?)
        ),
        format!(
            "data:font/woff2;base64,{}",
            STANDARD.encode(fs::read(root.join(FONT700))?)
        ),
    ))
}

fn arrive(browser: &Browser, shell: &str) -> io::Result<Page> {
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Page.bringToFront", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.set_accept_dialogs(true);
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
    page.wait(BOOT)?;
    Ok(page)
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

fn click_selector(page: &mut Page, selector: &str) -> io::Result<bool> {
    let point = page.evaluate(&format!(
        "(()=>{{const e=document.querySelector({});if(!e)return null;const r=e.getBoundingClientRect();return {{x:r.x+r.width/2,y:r.y+r.height/2}}}})()",
        json!(selector)
    ))?;
    let Some(x) = point["x"].as_f64() else {
        return Ok(false);
    };
    click_xy(page, x, point["y"].as_f64().unwrap_or(0.0))?;
    thread::sleep(Duration::from_millis(120));
    Ok(true)
}

fn press(page: &mut Page, name: &str, code: &str, vk: u32, modifiers: u32) -> io::Result<()> {
    for (kind, mods) in [("rawKeyDown", modifiers), ("keyUp", 0)] {
        page.command(
            "Input.dispatchKeyEvent",
            json!({"type":kind,"key":name,"code":code,
                   "windowsVirtualKeyCode":vk,"nativeVirtualKeyCode":vk,"modifiers":mods}),
        )?;
    }
    Ok(())
}

fn replace(page: &mut Page, doc: &Value) -> io::Result<bool> {
    let opened = click_selector(page, ".ed-logo")?
        && click_selector(page, ".ed-file-menu [data-cmd=\"replace-json\"]")?;
    if !opened {
        return Ok(false);
    }
    let payload = serde_json::to_string(doc).map_err(invalid)?;
    let filled = page.evaluate(&format!(
        "(()=>{{const s=document.querySelector('.ed-about-json');if(!s)return false;s.value={};s.dispatchEvent(new Event('input',{{bubbles:true}}));return true}})()",
        json!(payload)
    ))?;
    if filled != true {
        return Ok(false);
    }
    let point = page.evaluate(APPLY)?;
    let Some(x) = point["x"].as_f64() else {
        return Ok(false);
    };
    click_xy(page, x, point["y"].as_f64().unwrap_or(0.0))?;
    thread::sleep(Duration::from_millis(300));
    Ok(true)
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

pub fn handles(command: &str) -> bool {
    command == "test-slides-font-lifecycle-browser"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(invalid(format!("unexpected argument: {other}"))),
        }
    }
    let (shell, shell_hash, font400, font700) = approve(root)?;
    let browser = Browser::launch()?;
    let mut results = Vec::new();
    let mut page = arrive(&browser, &shell)?;
    let original = page.evaluate("JSON.parse(JSON.stringify(window.bento.doc))")?;
    let mut custom = original.clone();
    custom["fonts"] = json!([{"family": "Review516", "asset": "review-font"}]);
    let mut assets = original["assets"].clone();
    if let Some(object) = assets.as_object_mut() {
        object.insert("review-font".into(), json!(font400));
    } else {
        assets = json!({"review-font": font400});
    }
    custom["assets"] = assets;

    check(
        &mut results,
        replace(&mut page, &custom)?,
        "Replace from JSON installs the custom font",
    );
    let loaded = page.evaluate(
        "(async()=>{await document.fonts.load('32px Review516');return [...document.fonts].some((f)=>f.family.includes('Review516')&&f.status==='loaded')})()",
    )?;
    check(
        &mut results,
        loaded == true,
        "document.fonts loads the imported face",
    );
    page.evaluate(
        "(()=>{window.fontChanges=0;window.fontObserver=new MutationObserver((r)=>window.fontChanges+=r.length);window.fontObserver.observe(document.getElementById('bento-fonts'),{childList:true,characterData:true,subtree:true});return true})()",
    )?;
    for i in 0..3 {
        let text = format!("Unrelated edit {i}");
        let changed = page.evaluate(&format!(
            "(()=>{{const s=document.querySelector('.ed-title');if(!s)return false;s.focus();s.value={};s.dispatchEvent(new Event('input',{{bubbles:true}}));s.dispatchEvent(new Event('change',{{bubbles:true}}));s.blur();return true}})()",
            json!(text)
        ))?;
        if changed != true {
            check(&mut results, false, "title edit reaches the editor");
        }
        press(&mut page, "Tab", "Tab", 9, 0)?;
    }
    let changes = page.evaluate("window.fontChanges")?;
    check(
        &mut results,
        changes == json!(0),
        format!("unrelated edits cause zero stylesheet writes ({changes})"),
    );
    let mut removed = custom.clone();
    removed["fonts"] = json!([]);
    if let Some(object) = removed["assets"].as_object_mut() {
        object.remove("review-font");
    }
    check(
        &mut results,
        replace(&mut page, &removed)? && page.evaluate(ABSENT)? == true,
        "removing the font from JSON removes its face and stylesheet rule",
    );
    check(
        &mut results,
        replace(&mut page, &custom)?,
        "re-adding the custom font",
    );
    page.evaluate("!!window.bento.undo()")?;
    check(
        &mut results,
        page.evaluate(ABSENT)? == true,
        "undo of the replacement removes the font again",
    );
    page.evaluate("!!window.bento.redo()")?;
    let has_rule =
        page.evaluate("document.getElementById('bento-fonts').textContent.includes('Review516')")?;
    check(
        &mut results,
        has_rule == true,
        "redo restores the font stylesheet rule",
    );
    let mut changed = custom.clone();
    if let Some(object) = changed["assets"].as_object_mut() {
        object.insert("review-font".into(), json!(font700));
    }
    check(
        &mut results,
        replace(&mut page, &changed)?
            && page.evaluate(&format!(
                "document.getElementById('bento-fonts').textContent.includes({})",
                json!(font700)
            ))? == true,
        "changing bytes under the same font key invalidates the registration",
    );
    check(
        &mut results,
        replace(&mut page, &original)?,
        "restoring the original document",
    );
    page.evaluate("window.fontObserver.disconnect()")?;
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

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let failed = results.len() - passed;
    if machine {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "command":"test-slides-font-lifecycle-browser",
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
            "{failed} slides font-lifecycle browser checks failed"
        )));
    }
    println!("slides fonts: JSON import loads; removal, undo/redo and asset replacement refresh; unrelated edits cause zero stylesheet writes");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_font_lifecycle_pins_the_complete_original() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(handles("test-slides-font-lifecycle-browser"));
        assert!(!handles("test-slides-scrub-browser"));
        assert_eq!(normalized_hash(&root.join(SOURCE)).unwrap(), PIN);
        assert_eq!(raw_hash(&root.join(FONT400)).unwrap(), FONT400_PIN);
        assert_eq!(raw_hash(&root.join(FONT700)).unwrap(), FONT700_PIN);
        assert!(ABSENT.contains("Review516"));
    }
}
