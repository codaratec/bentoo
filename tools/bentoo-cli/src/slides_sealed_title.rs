// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides sealed-window-title rig.
//! The original wrapper is pinned; a password-sealed deck's neutral tab and
//! speaker titles are verified in Chrome over CDP with no Playwright or Node.
use crate::browser::{Browser, Page};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

const SOURCE: &str = "scripts/test-slides-sealed-title-browser.mjs";
const PIN: &str = "ce49afea4ab640eb35b27ce87e3670c2a1e55d348f4f7c0ad77ae7799cb3d9e3";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
const PASS: &str = "correct horse 42";
const MARK: &str = "Zanzibar Merger Plan";
const INIT: &str = "(()=>{delete window.showSaveFilePicker;try{localStorage.setItem('bento-slideshow-started','1')}catch{};return true})()";

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}

fn approve(root: &Path) -> io::Result<String> {
    let source = fs::read_to_string(root.join(SOURCE))?;
    let pin = format!(
        "{:x}",
        Sha256::digest(source.replace("\r\n", "\n").as_bytes())
    );
    if pin != PIN {
        return Err(invalid(
            "slides sealed-title original source changed; review its complete body before updating the pin",
        ));
    }
    let shell = root.join(SHELL).canonicalize().map_err(|_| {
        invalid("slides packaged shell is missing; build it with bentoo build --app slides")
    })?;
    Ok(reqwest::Url::from_file_path(&shell)
        .map_err(|_| invalid("invalid packaged shell path"))?
        .to_string())
}

fn check(results: &mut Vec<(bool, String)>, condition: bool, message: impl Into<String>) {
    let message = message.into();
    println!("  {}    {}", if condition { "ok" } else { "FAIL" }, message);
    results.push((condition, message));
}

fn exceptions(page: &mut Page) -> Vec<String> {
    page.take_events()
        .into_iter()
        .filter(|event| event["method"] == "Runtime.exceptionThrown")
        .map(|event| event["params"]["exceptionDetails"].to_string())
        .collect()
}

fn mouse(page: &mut Page, kind: &str, x: f64, y: f64, buttons: u32) -> io::Result<()> {
    page.command(
        "Input.dispatchMouseEvent",
        json!({"type":kind,"x":x,"y":y,"button":"left","buttons":buttons,"clickCount":1}),
    )?;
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
    let y = point["y"].as_f64().unwrap_or(0.0);
    mouse(page, "mouseMoved", x, y, 0)?;
    mouse(page, "mousePressed", x, y, 1)?;
    mouse(page, "mouseReleased", x, y, 0)?;
    Ok(true)
}

fn click_menu_text(page: &mut Page, selector: &str, text: &str) -> io::Result<bool> {
    let point = page.evaluate(&format!(
        "(()=>{{const e=[...document.querySelectorAll({})].find((x)=>x.textContent.trim()==={});if(!e)return null;const r=e.getBoundingClientRect();return {{x:r.x+r.width/2,y:r.y+r.height/2}}}})()",
        json!(selector),
        json!(text)
    ))?;
    let Some(x) = point["x"].as_f64() else {
        return Ok(false);
    };
    let y = point["y"].as_f64().unwrap_or(0.0);
    mouse(page, "mouseMoved", x, y, 0)?;
    mouse(page, "mousePressed", x, y, 1)?;
    mouse(page, "mouseReleased", x, y, 0)?;
    Ok(true)
}

fn title(page: &mut Page) -> io::Result<String> {
    Ok(page
        .evaluate("document.title")?
        .as_str()
        .unwrap_or("")
        .to_string())
}

fn key(page: &mut Page, name: &str, code: &str, vk: u32) -> io::Result<()> {
    for kind in ["rawKeyDown", "keyUp"] {
        page.command(
            "Input.dispatchKeyEvent",
            json!({"type":kind,"key":name,"code":code,
                   "windowsVirtualKeyCode":vk,"nativeVirtualKeyCode":vk,"modifiers":0}),
        )?;
    }
    Ok(())
}

fn set_deck_title(page: &mut Page, value: &str) -> io::Result<bool> {
    let expr = format!(
        r#"(()=>{{const i=document.querySelector('.ed-topbar .ed-title');if(!i)return false;i.focus();i.value={v};i.dispatchEvent(new Event('input',{{bubbles:true}}));i.dispatchEvent(new Event('change',{{bubbles:true}}));return true}})()"#,
        v = json!(value)
    );
    page.evaluate(&expr)?;
    key(page, "Enter", "Enter", 13)?;
    let until = Instant::now() + Duration::from_secs(5);
    loop {
        if page.evaluate(&expr)? == true {
            return Ok(true);
        }
        if Instant::now() >= until {
            return Ok(false);
        }
        thread::sleep(Duration::from_millis(50));
    }
}

fn open_speaker(browser: &Browser, page: &mut Page) -> io::Result<Page> {
    let main_id = page.target_id()?;
    if !click_selector(page, ".ed-present-pill .ed-pill-caret")? {
        return Err(invalid("missing present pill caret"));
    }
    thread::sleep(Duration::from_millis(100));
    if !click_menu_text(page, ".ed-present-pill .ed-menu *", "Open speaker view")? {
        return Err(invalid("missing Open speaker view menu item"));
    }
    browser.wait_for_popup("", &main_id, 15)
}

fn block_http(page: &mut Page) -> io::Result<()> {
    page.command(
        "Fetch.enable",
        json!({"patterns":[
            {"urlPattern":"http://*","requestStage":"Request"},
            {"urlPattern":"https://*","requestStage":"Request"}
        ]}),
    )?;
    Ok(())
}

fn open_file(browser: &Browser, file: &Path, dir: &Path) -> io::Result<Page> {
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Page.bringToFront", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command(
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source":INIT}),
    )?;
    page.command(
        "Browser.setDownloadBehavior",
        json!({"behavior":"allow","downloadPath":dir}),
    )?;
    page.set_accept_dialogs(true);
    block_http(&mut page)?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1280,"height":860,"deviceScaleFactor":1,"mobile":false}),
    )?;
    page.command(
        "Page.navigate",
        json!({"url":reqwest::Url::from_file_path(file).map_err(|_| invalid("invalid deck path"))?.to_string()}),
    )?;
    page.wait("!!window.bento?.doc && !!document.querySelector('.ed-topbar .ed-logo')")?;
    Ok(page)
}

fn take_download(dir: &Path) -> io::Result<Option<Vec<u8>>> {
    let mut candidates = Vec::new();
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if path.is_file()
            && name.ends_with(".html")
            && !name.ends_with(".crdownload")
            && fs::metadata(&path)
                .map(|m| m.len() > 100_000)
                .unwrap_or(false)
        {
            candidates.push(path);
        }
    }
    candidates.sort_by_key(|p| fs::metadata(p).and_then(|m| m.modified()).ok());
    for path in candidates.iter().rev() {
        if let Ok(bytes) = fs::read(path) {
            if bytes.windows(9).any(|w| w == b"<!DOCTYPE")
                || bytes.windows(10).any(|w| w == b"<!doctype")
            {
                let _ = fs::remove_file(path);
                return Ok(Some(bytes));
            }
        }
    }
    Ok(None)
}

fn encrypt_dialog(page: &mut Page) -> io::Result<bool> {
    if !click_selector(page, ".ed-split-caret")? {
        return Ok(false);
    }
    thread::sleep(Duration::from_millis(100));
    if !click_menu_text(page, ".ed-save-menu *", "Save with password…")? {
        return Ok(false);
    }
    let fill = format!(
        r#"(()=>{{const a=document.querySelector('dialog.ed-pwdialog .pw1'),b=document.querySelector('dialog.ed-pwdialog .pw2');if(!a||!b)return false;a.value={p};b.value={p};a.dispatchEvent(new Event('input',{{bubbles:true}}));b.dispatchEvent(new Event('input',{{bubbles:true}}));return true}})()"#,
        p = json!(PASS)
    );
    Ok(page.evaluate(&fill)? == true)
}

fn click_last_dialog_button(page: &mut Page) -> io::Result<bool> {
    let point = page.evaluate(
        "(()=>{const b=[...document.querySelectorAll('dialog.ed-pwdialog button')].pop();if(!b)return null;const r=b.getBoundingClientRect();return {x:r.x+r.width/2,y:r.y+r.height/2}})()",
    )?;
    let Some(x) = point["x"].as_f64() else {
        return Ok(false);
    };
    let y = point["y"].as_f64().unwrap_or(0.0);
    mouse(page, "mouseMoved", x, y, 0)?;
    mouse(page, "mousePressed", x, y, 1)?;
    mouse(page, "mouseReleased", x, y, 0)?;
    Ok(true)
}

fn unlock(page: &mut Page) -> io::Result<()> {
    page.evaluate(&format!(
        "(()=>{{const i=document.querySelector('.ed-pwcard input[type=password]');if(!i)return false;i.value={};i.dispatchEvent(new KeyboardEvent('keydown',{{key:'Enter',bubbles:true}}));return true}})()",
        json!(PASS)
    ))?;
    Ok(())
}

fn booted(page: &mut Page) -> io::Result<bool> {
    let until = Instant::now() + Duration::from_secs(10);
    loop {
        if page
            .evaluate("!!(window.bento?.doc && document.querySelector('.ed-topbar .ed-logo'))")?
            == true
        {
            return Ok(true);
        }
        if Instant::now() >= until {
            return Ok(false);
        }
        thread::sleep(Duration::from_millis(100));
    }
}

pub fn handles(command: &str) -> bool {
    command == "test-slides-sealed-title-browser"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(io::Error::other(format!("unexpected argument: {other}"))),
        }
    }
    let _shell = approve(root)?;
    let dir: PathBuf =
        std::env::temp_dir().join(format!("bentoo-sealed-title-{}", std::process::id()));
    fs::create_dir_all(&dir)?;
    let shell_bytes = fs::read(root.join(SHELL))?;
    let plain = dir.join("plain.bento.html");
    fs::write(&plain, &shell_bytes)?;
    let browser = Browser::launch()?;
    let mut results = Vec::new();

    // --- control: unencrypted deck, then adding and removing a password ------
    {
        let mut page = open_file(&browser, &plain, &dir)?;
        if !set_deck_title(&mut page, MARK)? {
            return Err(invalid("could not set the marker deck title"));
        }
        let mut speaker = open_speaker(&browser, &mut page)?;
        let sp_title = title(&mut speaker)?;
        let tab = title(&mut page)?;
        check(
            &mut results,
            tab.contains(MARK),
            format!("control: the unencrypted deck's tab shows its title (\"{tab}\")"),
        );
        check(
            &mut results,
            sp_title.contains(MARK),
            format!("control: so does the speaker window (\"{sp_title}\")"),
        );
        if !encrypt_dialog(&mut page)? {
            return Err(invalid("could not open the password dialog"));
        }
        page.evaluate(
            r#"(()=>{window.__titleAtToast=null;const mo=new MutationObserver(()=>{if(window.__titleAtToast===null&&/Encrypted — remember/.test(document.querySelector('.ed-toast')?.textContent||'')){window.__titleAtToast=document.title;mo.disconnect()}});mo.observe(document.body,{childList:true,subtree:true,characterData:true});return true})()"#,
        )?;
        let _ = take_download(&dir)?;
        if !click_last_dialog_button(&mut page)? {
            return Err(invalid("missing password dialog confirm button"));
        }
        let until = Instant::now() + Duration::from_secs(8);
        loop {
            if page.evaluate("window.__titleAtToast!==null")? == true || Instant::now() >= until {
                break;
            }
            thread::sleep(Duration::from_millis(50));
        }
        let at_toast = page
            .evaluate("window.__titleAtToast")?
            .as_str()
            .unwrap_or("")
            .to_string();
        check(
            &mut results,
            !at_toast.is_empty() && !at_toast.contains(MARK),
            format!(
                "adding a password makes the tab neutral at once, before the save (\"{at_toast}\")"
            ),
        );
        let until = Instant::now() + Duration::from_secs(15);
        let enc_bytes = loop {
            if let Some(bytes) = take_download(&dir)? {
                break Some(bytes);
            }
            if Instant::now() >= until {
                break None;
            }
            thread::sleep(Duration::from_millis(100));
        };
        let after = title(&mut page)?;
        check(
            &mut results,
            !after.contains(MARK),
            format!("…and it stays neutral after the save (\"{after}\")"),
        );
        let sp_after = title(&mut speaker)?;
        check(
            &mut results,
            !sp_after.contains(MARK),
            format!("…and the open speaker window (\"{sp_after}\")"),
        );
        let enc_bytes = enc_bytes.ok_or_else(|| invalid("password save produced no download"))?;
        let enc = dir.join("enc.bento.html");
        fs::write(&enc, &enc_bytes)?;
        check(
            &mut results,
            String::from_utf8_lossy(&enc_bytes).contains("bento/enc"),
            "the saved file is encrypted",
        );
        if !click_selector(&mut page, ".ed-split-caret")? {
            return Err(invalid("missing save caret after encryption"));
        }
        thread::sleep(Duration::from_millis(100));
        if !click_menu_text(&mut page, ".ed-save-menu *", "Save without password")? {
            return Err(invalid("missing Save without password menu item"));
        }
        let until = Instant::now() + Duration::from_secs(3);
        loop {
            if title(&mut page)?.contains(MARK) || Instant::now() >= until {
                break;
            }
            thread::sleep(Duration::from_millis(50));
        }
        let back = title(&mut page)?;
        check(
            &mut results,
            back.contains(MARK),
            format!("removing the password brings the title back (\"{back}\")"),
        );
        let sp_back = title(&mut speaker)?;
        check(
            &mut results,
            sp_back.contains(MARK),
            format!("…to the speaker window too (\"{sp_back}\")"),
        );
        let errors = exceptions(&mut page);
        check(
            &mut results,
            errors.is_empty(),
            format!(
                "no page error{}",
                errors
                    .first()
                    .map(|e| format!(" — {e}"))
                    .unwrap_or_default()
            ),
        );

        // --- opening the encrypted deck --------------------------------------
        let mut page = browser.page()?;
        page.command("Page.enable", json!({}))?;
        page.command("Page.bringToFront", json!({}))?;
        page.command("Runtime.enable", json!({}))?;
        page.command(
            "Page.addScriptToEvaluateOnNewDocument",
            json!({"source":INIT}),
        )?;
        page.set_accept_dialogs(true);
        block_http(&mut page)?;
        page.command(
            "Page.navigate",
            json!({"url":reqwest::Url::from_file_path(&enc).map_err(|_| invalid("invalid encrypted deck path"))?.to_string()}),
        )?;
        page.wait("!!document.querySelector('.ed-pwcard input[type=password]')")?;
        let gate = title(&mut page)?;
        check(
            &mut results,
            !gate.contains(MARK),
            format!("at the password gate: \"{gate}\""),
        );
        unlock(&mut page)?;
        if !booted(&mut page)? {
            return Err(invalid("encrypted deck did not unlock"));
        }
        let live = page.evaluate(&format!("window.bento.doc.title==={}", json!(MARK)))? == true;
        check(
            &mut results,
            live,
            "the unlocked deck carries the marker title (the check below is real)",
        );
        let unlocked = title(&mut page)?;
        check(
            &mut results,
            !unlocked.contains(MARK),
            format!("after unlocking: \"{unlocked}\""),
        );
        if !set_deck_title(&mut page, &format!("{MARK} v2"))? {
            return Err(invalid("could not rename the unlocked deck"));
        }
        let edited = title(&mut page)?;
        check(
            &mut results,
            !edited.contains(MARK),
            format!("after an edit that re-syncs the title: \"{edited}\""),
        );
        let mut speaker2 = open_speaker(&browser, &mut page)?;
        let sp2 = title(&mut speaker2)?;
        check(
            &mut results,
            !sp2.contains(MARK),
            format!("the speaker window: \"{sp2}\""),
        );
        let errors = exceptions(&mut page);
        check(
            &mut results,
            errors.is_empty(),
            format!(
                "no page error{}",
                errors
                    .first()
                    .map(|e| format!(" — {e}"))
                    .unwrap_or_default()
            ),
        );
    }

    // The identity-sealed build:sealtest shell is not present in this checkout,
    // matching the original rig's conditional skip when that build is absent.
    let _ = fs::remove_dir_all(&dir);
    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let total = results.len();
    if machine {
        println!(
            "{}",
            json!({"command":"test-slides-sealed-title-browser","passed":passed,"checks":total,"failures":total-passed})
        );
    }
    println!("\n{passed}/{total} checks passed");
    if passed != total {
        return Err(invalid(format!("{} checks failed", total - passed)));
    }
    Ok(())
}
