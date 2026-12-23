// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides saved-document layout rig.
//! The original wrapper is pinned; serialization, hostile asset escaping,
//! recovery/reopen behaviour and the release conformance gate run natively.
use crate::{
    browser::{Browser, Page},
    shell_gate,
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

const SOURCE: &str = "scripts/test-slides-doc-layout-browser.mjs";
const PIN: &str = "c5df7b3eae9032b57686ea95b9940517eab206dd25eef22d721f3a5d09c9ce63";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
const OPEN: &str = "<script type=\"application/bento+json\" id=\"bento-doc\">";
const CLOSE: &str = concat!("</scr", "ipt>");
const PNG: &str = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
const BOOT: &str = "!!window.bento?.doc && !!document.querySelector('.ed-topbar .ed-title')";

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
            "slides doc-layout original source changed; review its complete body before updating the pin",
        ));
    }
    let shell = root.join(SHELL);
    if !shell.is_file() {
        return Err(invalid(
            "slides packaged shell is missing; build it with bentoo build --app slides",
        ));
    }
    fs::read_to_string(&shell)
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

fn block(html: &str) -> io::Result<&str> {
    let at = html
        .find(OPEN)
        .ok_or_else(|| invalid("no #bento-doc block"))?
        + OPEN.len();
    let end = html[at..]
        .find(CLOSE)
        .ok_or_else(|| invalid("unterminated #bento-doc block"))?
        + at;
    Ok(html[at..end].trim())
}

fn file_url(path: &Path) -> io::Result<String> {
    Ok(reqwest::Url::from_file_path(path)
        .map_err(|_| invalid("invalid temp deck path"))?
        .to_string())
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

fn init(page: &mut Page, download: Option<&Path>) -> io::Result<()> {
    page.command("Page.enable", json!({}))?;
    page.command("Page.bringToFront", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    if let Some(dir) = download {
        page.command(
            "Browser.setDownloadBehavior",
            json!({"behavior":"allow","downloadPath":dir}),
        )?;
    }
    block_http(page)?;
    Ok(())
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

fn download<F>(page: &mut Page, dir: &Path, act: F) -> io::Result<Option<Vec<u8>>>
where
    F: FnOnce(&mut Page) -> io::Result<()>,
{
    let _ = take_download(dir)?;
    act(page)?;
    let until = Instant::now() + Duration::from_secs(15);
    loop {
        if let Some(bytes) = take_download(dir)? {
            return Ok(Some(bytes));
        }
        if Instant::now() >= until {
            return Ok(None);
        }
        thread::sleep(Duration::from_millis(100));
    }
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

fn ctrl_s(page: &mut Page) -> io::Result<()> {
    for kind in ["keyDown", "keyUp"] {
        let mut params = json!({
            "type":kind,"key":"s","code":"KeyS","windowsVirtualKeyCode":83,
            "nativeVirtualKeyCode":83,
            "modifiers":if kind == "keyDown" { 2 } else { 0 }
        });
        if kind == "keyDown" {
            params["text"] = json!("s");
            params["unmodifiedText"] = json!("s");
        }
        page.command("Input.dispatchKeyEvent", params)?;
    }
    Ok(())
}

fn value(page: &mut Page, expression: &str) -> io::Result<Value> {
    let raw = page.evaluate(expression)?;
    if raw.is_string() {
        if let Some(text) = raw.as_str() {
            if let Ok(parsed) = serde_json::from_str(text) {
                return Ok(parsed);
            }
        }
    }
    Ok(raw)
}

fn edit_title(page: &mut Page, title: &str) -> io::Result<()> {
    let expr = format!(
        r#"(()=>{{const i=document.querySelector('.ed-topbar .ed-title');if(!i)return false;i.focus();i.value={t};i.dispatchEvent(new Event('input',{{bubbles:true}}));i.dispatchEvent(new Event('change',{{bubbles:true}}));return true}})()"#,
        t = json!(title)
    );
    page.evaluate(&expr)?;
    key(page, "Enter", "Enter", 13)?;
    let until = Instant::now() + Duration::from_secs(5);
    loop {
        if page.evaluate(&format!("window.bento.doc.title==={}", json!(title)))? == true {
            return Ok(());
        }
        if Instant::now() >= until {
            return Err(invalid("title edit did not land"));
        }
        thread::sleep(Duration::from_millis(50));
    }
}

fn doc() -> Value {
    json!({
        "format": "bento/slides", "version": 1, "title": "layout rig",
        "size": {"width": 1280, "height": 720},
        "theme": {"background": "#ffffff", "color": "#111111", "accent": "#ff9e8a", "fontFamily": "system-ui, sans-serif"},
        "assets": {"pic": PNG},
        "slides": [{"id": "s1", "background": "#ffffff", "transition": "none", "notes": "",
            "elements": [
                {"type": "image", "id": "img", "x": 100, "y": 100, "w": 200, "h": 200,
                 "rotation": 0, "opacity": 1, "src": "asset:pic", "fit": "cover", "radius": 0}
            ]}]
    })
}

pub fn handles(command: &str) -> bool {
    command == "test-slides-doc-layout-browser"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(io::Error::other(format!("unexpected argument: {other}"))),
        }
    }
    let shell_html = approve(root)?;
    let dir: PathBuf =
        std::env::temp_dir().join(format!("bentoo-doc-layout-{}", std::process::id()));
    let inputs = dir.join("inputs");
    fs::create_dir_all(&inputs)?;
    let browser = Browser::launch()?;
    let mut results = Vec::new();
    let doc = doc();
    let png_slice = &PNG[30..];

    // --- 1. serialization with an asset, pruning, hostile value --------------
    {
        let mut page = browser.page()?;
        init(&mut page, None)?;
        page.command("Page.navigate", json!({"url":file_url(&root.join(SHELL))?}))?;
        page.wait("!!window.bento?.loadDoc")?;
        page.evaluate(&format!("window.bento.loadDoc({})", json!(doc.to_string())))?;
        thread::sleep(Duration::from_millis(200));

        let with_pic = block(
            value(&mut page, "window.bento.serialize()")?
                .as_str()
                .unwrap_or(""),
        )?
        .to_string();
        let lines: Vec<&str> = with_pic.split('\n').collect();
        check(
            &mut results,
            lines.len() == 2 && lines[1].starts_with("\"assets\":") && lines[1].contains(png_slice),
            format!(
                "a deck with a picture: the picture data is its own LAST line ({} chars)",
                lines
                    .iter()
                    .map(|l| l.len().to_string())
                    .collect::<Vec<_>>()
                    .join(" + ")
            ),
        );
        check(
            &mut results,
            !lines[0].contains(png_slice) && lines[0].contains("\"slides\""),
            "line 1 is the document, with no picture data in it",
        );
        let parsed: Value = serde_json::from_str(&with_pic).unwrap_or(json!({}));
        check(
            &mut results,
            parsed["assets"]["pic"] == PNG
                && parsed["slides"][0]["elements"][0]["src"] == "asset:pic"
                && parsed
                    .as_object()
                    .and_then(|o| o.keys().next_back())
                    .map(String::as_str)
                    == Some("assets"),
            "it parses back to the document, assets last",
        );
        page.evaluate("window.bento.doc.slides[0].elements=[];true")?;
        let without = block(
            value(&mut page, "window.bento.serialize()")?
                .as_str()
                .unwrap_or(""),
        )?
        .to_string();
        check(
            &mut results,
            without.split('\n').count() == 1 && !without.contains("\"assets\""),
            "with the picture gone, the save is one line again",
        );

        let hostile = format!(
            "data:image/svg+xml;utf8,<svg xmlns=\"http://www.w3.org/2000/svg\"><script>1{}<!--<script></svg>",
            CLOSE
        );
        let set_hostile = format!(
            "(()=>{{window.bento.doc.assets={{...(window.bento.doc.assets??{{}}),evil:{h}}};window.bento.doc.slides[0].elements=[{{type:'image',id:'evil',x:0,y:0,w:100,h:100,rotation:0,opacity:1,src:'asset:evil',fit:'cover',radius:0}}];return true}})()",
            h = json!(hostile)
        );
        page.evaluate(&set_hostile)?;
        let hostile_file = value(&mut page, "window.bento.serialize()")?
            .as_str()
            .unwrap_or("")
            .to_string();
        let hostile_block = block(&hostile_file)?.to_string();
        let hostile_doc: Option<Value> = serde_json::from_str(&hostile_block).ok();
        page.evaluate(&format!("window.bento.doc.assets.evil={};true", json!(PNG)))?;
        let plain_file = value(&mut page, "window.bento.serialize()")?
            .as_str()
            .unwrap_or("")
            .to_string();
        page.evaluate(&set_hostile)?;
        let shell_ends = plain_file.split(CLOSE).count();
        check(
            &mut results,
            hostile_doc.as_ref().and_then(|d| d["assets"]["evil"].as_str()) == Some(&hostile)
                && hostile_block.split('\n').next_back().is_some_and(|l| l.starts_with("\"assets\":"))
                && !hostile_block.contains('<'),
            "an asset value containing a literal </script> and <!-- is escaped on its line: the block ends where it should and parses back to the exact value",
        );
        check(
            &mut results,
            hostile_file.split(CLOSE).count() == shell_ends,
            format!(
                "the saved file has exactly as many script-close tags as the same deck with a plain picture ({})",
                shell_ends - 1
            ),
        );
        let reparsed = page
            .evaluate(&format!(
                "new DOMParser().parseFromString({},'text/html').getElementById('bento-doc')?.textContent??''",
                json!(hostile_file)
            ))?
            .as_str()
            .unwrap_or("")
            .to_string();
        let reparsed_doc: Option<Value> = serde_json::from_str(reparsed.trim()).ok();
        check(
            &mut results,
            reparsed_doc
                .as_ref()
                .and_then(|d| d["assets"]["evil"].as_str())
                == Some(&hostile),
            "a browser parsing the saved file reads the same asset value back",
        );
        let hostile_path = inputs.join("hostile.bento.html");
        fs::write(&hostile_path, &hostile_file)?;
        let gate = shell_gate::gate_file(root, &hostile_path);
        check(
            &mut results,
            gate.is_ok(),
            format!(
                "the release conformance gate passes on it{}",
                gate.err()
                    .map(|e| format!(" — {}", e.message))
                    .unwrap_or_default()
            ),
        );
        check(
            &mut results,
            exceptions(&mut page).is_empty(),
            "no page errors",
        );
    }

    // --- 2. reopening a saved deck with an asset ------------------------------
    let doc_id = "rig-doc-layout-fixed".to_string();
    let mut head = doc.clone();
    head.as_object_mut().unwrap().remove("slides");
    let old_json = json!({
        "format": head["format"], "version": head["version"], "title": head["title"],
        "size": head["size"], "theme": head["theme"], "docId": doc_id,
        "assets": head["assets"], "slides": doc["slides"]
    });
    let old_file = inputs.join("old-layout.bento.html");
    let at = shell_html
        .find(OPEN)
        .ok_or_else(|| invalid("no #bento-doc"))?
        + OPEN.len();
    let end = shell_html[at..]
        .find(CLOSE)
        .ok_or_else(|| invalid("no close"))?
        + at;
    let spliced = format!(
        "{}\n{}\n{}{}",
        &shell_html[..at],
        old_json.to_string().replace('<', "\\u003c"),
        CLOSE,
        &shell_html[end + CLOSE.len()..]
    );
    fs::write(&old_file, &spliced)?;
    let old_block = block(&spliced)?.to_string();
    let old_keys: Vec<String> = serde_json::from_str::<Value>(&old_block)
        .unwrap_or(json!({}))
        .as_object()
        .map(|o| o.keys().cloned().collect())
        .unwrap_or_default();
    check(
        &mut results,
        old_block.split('\n').count() == 1
            && old_keys.iter().position(|k| k == "assets").unwrap_or(99) < old_keys.len() - 1,
        "the deck on disk is in the old layout: one line, assets mid-document",
    );

    let init_script = "(()=>{delete window.showSaveFilePicker;try{localStorage.setItem('bento-slideshow-started','1');localStorage.setItem('bento-save-notice','seen')}catch{};return true})()";
    let open_page = |file: &Path, errors: &mut Vec<String>| -> io::Result<Page> {
        let mut p = browser.page()?;
        init(&mut p, Some(&dir))?;
        p.command(
            "Page.addScriptToEvaluateOnNewDocument",
            json!({"source":init_script}),
        )?;
        p.set_accept_dialogs(false);
        p.command("Page.navigate", json!({"url":file_url(file)?}))?;
        p.wait(BOOT)?;
        thread::sleep(Duration::from_millis(400));
        errors.extend(exceptions(&mut p).iter().cloned());
        Ok(p)
    };
    let mut page_errors = Vec::new();
    let recovered = |p: &mut Page, id: &str| -> io::Result<Option<String>> {
        let expr = format!(
            r#"(async()=>{{for(const {{name}} of await indexedDB.databases()){{const db=await new Promise((res,rej)=>{{const r=indexedDB.open(name);r.onsuccess=()=>res(r.result);r.onerror=()=>rej(r.error)}});const found=Array.from(db.objectStoreNames).includes('recovery')?await new Promise((res)=>{{const r=db.transaction('recovery').objectStore('recovery').getAll();r.onsuccess=()=>res(r.result.find((s)=>s.docId==={id})??null);r.onerror=()=>res(null)}}):null;db.close();if(found)return found.json}}return null}})()"#,
            id = json!(id)
        );
        Ok(p.evaluate(&expr)?.as_str().map(|s| s.to_string()))
    };
    let wait_recovery = |p: &mut Page, title: &str| -> io::Result<bool> {
        let until = Instant::now() + Duration::from_secs(12);
        loop {
            if let Some(json) = recovered(p, &doc_id)? {
                let value: Value = serde_json::from_str(&json).unwrap_or(json!({}));
                if value["title"].as_str() == Some(title) {
                    return Ok(true);
                }
            }
            if Instant::now() >= until {
                return Ok(false);
            }
            thread::sleep(Duration::from_millis(100));
        }
    };
    let banner_shown = |p: &mut Page| -> io::Result<bool> {
        let until = Instant::now() + Duration::from_secs(12);
        loop {
            if p.evaluate(
                "[...document.querySelectorAll('.ed-recover button')].some((b)=>/^Restore/.test(b.textContent??''))",
            )? == true {
                return Ok(true);
            }
            if Instant::now() >= until {
                return Ok(false);
            }
            thread::sleep(Duration::from_millis(100));
        }
    };

    let mark = format!("layout rig, edited {}", std::process::id());
    let saved_path = dir.join("saved.bento.html");
    {
        let mut first = open_page(&old_file, &mut page_errors)?;
        edit_title(&mut first, &mark)?;
        let _ = wait_recovery(&mut first, &mark)?;
        let bytes = download(&mut first, &dir, ctrl_s)?;
        check(
            &mut results,
            bytes.is_some(),
            "the edit was saved (a download: no in-place write in this browser)",
        );
        if let Some(bytes) = bytes {
            fs::write(&saved_path, &bytes)?;
        }
        thread::sleep(Duration::from_millis(1200));
        first.command("Page.close", json!({}))?;
    }
    let saved_bytes = fs::read(&saved_path).unwrap_or_default();
    let saved_html = String::from_utf8_lossy(&saved_bytes);
    let saved_block = block(&saved_html).unwrap_or("").to_string();
    let saved_json: Value = serde_json::from_str(&saved_block).unwrap_or(json!({}));
    let file_keys: Vec<String> = saved_json
        .as_object()
        .map(|o| o.keys().cloned().collect())
        .unwrap_or_default();
    check(
        &mut results,
        saved_block.split('\n').count() == 2
            && file_keys.last() == Some(&"assets".to_string())
            && saved_json["title"] == mark,
        "the saved file is in the new layout, assets last, with the edit",
    );
    {
        let mut second = open_page(&saved_path, &mut page_errors)?;
        let snap = recovered(&mut second, &doc_id)?;
        let snap_json: Option<Value> = snap.as_deref().and_then(|s| serde_json::from_str(s).ok());
        let snap_keys: Vec<String> = snap_json
            .as_ref()
            .and_then(|v| v.as_object())
            .map(|o| o.keys().cloned().collect())
            .unwrap_or_default();
        check(
            &mut results,
            snap_json.as_ref().and_then(|v| v["title"].as_str()) == Some(mark.as_str()),
            "opening it, the recovery store holds this deck with the same edit",
        );
        check(
            &mut results,
            snap_keys.join(",") != file_keys.join(",") && snap_keys.last().map(String::as_str) != Some("assets"),
            format!(
                "and with its keys in a different order from the file's — the case under test (recovery: …{}; file: …{})",
                snap_keys.iter().rev().take(3).map(String::as_str).collect::<Vec<_>>().join(", "),
                file_keys.iter().rev().take(3).map(String::as_str).collect::<Vec<_>>().join(", ")
            ),
        );
        check(
            &mut results,
            !banner_shown(&mut second)?,
            "no Restore banner: the reopened deck is not mistaken for a changed one",
        );
        let unsaved = format!("layout rig, not saved {}", std::process::id());
        edit_title(&mut second, &unsaved)?;
        let _ = wait_recovery(&mut second, &unsaved)?;
        thread::sleep(Duration::from_millis(300));
        second.command("Page.close", json!({}))?;
    }
    {
        let mut third = open_page(&saved_path, &mut page_errors)?;
        check(
            &mut results,
            banner_shown(&mut third)?,
            "control: an edit that was not saved does bring the banner up on the next open",
        );
        third.command("Page.close", json!({}))?;
    }
    check(&mut results, page_errors.is_empty(), "no page errors");
    let gate = shell_gate::gate_file(root, &saved_path);
    check(
        &mut results,
        gate.is_ok(),
        format!(
            "scripts/shell-gate.mjs passes on a deck saved with its picture data on its own line{}",
            gate.err()
                .map(|e| format!(" — {}", e.message))
                .unwrap_or_default()
        ),
    );

    let _ = fs::remove_dir_all(&dir);
    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let total = results.len();
    if machine {
        println!(
            "{}",
            json!({"command":"test-slides-doc-layout-browser","passed":passed,"checks":total,"failures":total-passed})
        );
    }
    println!("\n{passed}/{total} checks passed");
    if passed != total {
        return Err(invalid(format!("{} checks failed", total - passed)));
    }
    Ok(())
}
