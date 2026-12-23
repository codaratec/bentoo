// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides "Save a copy" and recovery-banner rig.
//! The original wrapper is pinned; picker stub, key/menu actions, spliced deck
//! and IndexedDB snapshot planting come from Rust/CDP.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::Path,
    thread,
    time::{Duration, Instant},
};

const SOURCE: &str = "scripts/test-slides-save-copy-browser.mjs";
const PIN: &str = "495bc14a31be071a9c1917768e26fe6f03a29d83e934b9a9196fddfa5a9671af";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
const OPEN: &str = "<script type=\"application/bento+json\" id=\"bento-doc\">";
const CLOSE: &str = concat!("</scr", "ipt>");
const COPY_TOAST: &str = "Copy saved — you are still editing the original";
const OLDER: &str = "This recovered copy looks older than the file you opened. Keep the file unless you know it’s newer.";
const INIT: &str = "(()=>{window.__picks=[];window.__writes=[];const names=['original.bento.html','copy.bento.html'];const handleFor=(name)=>({kind:'file',name,async queryPermission(){return 'granted'},async requestPermission(){return 'granted'},async isSameEntry(o){return o?.name===name},async createWritable(){return {async write(b){window.__writes.push(name);void b},async close(){}}}});window.showSaveFilePicker=async()=>{const n=names[Math.min(window.__picks.length,names.length-1)];window.__picks.push(n);return handleFor(n)};try{localStorage.setItem('bento-slideshow-started','1')}catch{};return true})()";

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

fn approve(root: &Path) -> io::Result<(String, String, String)> {
    let source_hash = normalized_hash(&root.join(SOURCE))?;
    if source_hash != PIN {
        return Err(invalid(
            "slides save-copy original source changed; review its complete body before updating the pin",
        ));
    }
    let shell = root.join(SHELL).canonicalize().map_err(|_| {
        invalid(
            "slides packaged shell is missing; build it with bentoo build --app slides before running this rig",
        )
    })?;
    let shell_bytes = fs::read(&shell)?;
    let shell_hash = format!("{:x}", Sha256::digest(&shell_bytes));
    let url = reqwest::Url::from_file_path(&shell)
        .map(|url| url.to_string())
        .map_err(|_| invalid("invalid packaged shell path"))?;
    Ok((
        url,
        shell_hash,
        String::from_utf8_lossy(&shell_bytes).into_owned(),
    ))
}

fn key(
    page: &mut Page,
    name: &str,
    code: &str,
    vk: u32,
    modifiers: u32,
    text: Option<&str>,
) -> io::Result<()> {
    for kind in ["rawKeyDown", "keyUp"] {
        let mut params = json!({
            "type":kind,"key":name,"code":code,
            "windowsVirtualKeyCode":vk,"nativeVirtualKeyCode":vk,
            "modifiers":if kind == "keyUp" { 0 } else { modifiers }
        });
        if kind == "rawKeyDown" {
            if let Some(value) = text {
                params["text"] = json!(value);
                params["unmodifiedText"] = json!(value);
            }
        }
        page.command("Input.dispatchKeyEvent", params)?;
    }
    Ok(())
}

fn click_xy(page: &mut Page, x: f64, y: f64) -> io::Result<()> {
    for kind in ["mouseMoved", "mousePressed", "mouseReleased"] {
        page.command(
            "Input.dispatchMouseEvent",
            json!({
                "type":kind,"x":x,"y":y,"modifiers":0,
                "button":if kind == "mouseMoved" { "none" } else { "left" },
                "buttons":if kind == "mousePressed" { 1 } else { 0 },
                "clickCount":1,"pointerType":"mouse"
            }),
        )?;
    }
    thread::sleep(Duration::from_millis(150));
    Ok(())
}

fn click_selector(page: &mut Page, selector: &str) -> io::Result<()> {
    let point = page.evaluate(&format!(
        "(()=>{{const e=document.querySelector({});if(!e)return null;const r=e.getBoundingClientRect();return {{x:r.x+r.width/2,y:r.y+r.height/2}}}})()",
        json!(selector)
    ))?;
    let (Some(x), Some(y)) = (point["x"].as_f64(), point["y"].as_f64()) else {
        return Err(invalid(format!("missing element {selector}")));
    };
    click_xy(page, x, y)
}

fn fill_title(page: &mut Page, value: &str) -> io::Result<()> {
    if page.evaluate(&format!(
        "(()=>{{const e=document.querySelector('.ed-title');if(!e)return false;e.focus();e.value={};e.dispatchEvent(new Event('input',{{bubbles:true}}));e.dispatchEvent(new Event('change',{{bubbles:true}}));return true}})()",
        json!(value)
    ))? != true {
        return Err(invalid("missing .ed-title"));
    }
    key(page, "Tab", "Tab", 9, 0, None)?;
    Ok(())
}

fn wait_true(page: &mut Page, expression: &str, seconds: u64) -> io::Result<bool> {
    let until = Instant::now() + Duration::from_secs(seconds);
    loop {
        if page.evaluate(expression)? == true {
            return Ok(true);
        }
        if Instant::now() >= until {
            return Ok(false);
        }
        thread::sleep(Duration::from_millis(100));
    }
}

fn wait_present(page: &mut Page, selector: &str, seconds: u64) -> io::Result<()> {
    let until = Instant::now() + Duration::from_secs(seconds);
    let expr = format!("!!document.querySelector({})", json!(selector));
    loop {
        if page.evaluate(&expr)? == true {
            return Ok(());
        }
        if Instant::now() >= until {
            return Ok(());
        }
        thread::sleep(Duration::from_millis(100));
    }
}

fn state(page: &mut Page) -> io::Result<Value> {
    page.evaluate(
        "(()=>({chip:document.querySelector('.ed-filechip')?.textContent??'',title:document.title,dirty:!!document.querySelector('.ed-dirty.on'),picks:[...window.__picks],writes:[...window.__writes]}))()",
    )
}

fn exceptions(page: &mut Page) -> Vec<String> {
    page.take_events()
        .into_iter()
        .filter(|event| event["method"] == "Runtime.exceptionThrown")
        .map(|event| event["params"]["exceptionDetails"].to_string())
        .collect()
}

fn check(results: &mut Vec<(bool, String)>, condition: bool, message: impl Into<String>) {
    let message = message.into();
    println!("  {}    {}", if condition { "ok" } else { "FAIL" }, message);
    results.push((condition, message));
}

pub fn handles(command: &str) -> bool {
    command == "test-slides-save-copy-browser"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(io::Error::other(format!("unexpected argument: {other}"))),
        }
    }
    let (shell_url, shell_hash, shell) = approve(root)?;
    let browser = Browser::launch()?;
    let mut results = Vec::new();

    println!("\nSave a copy… keeps you on the original\n");
    {
        let mut page = browser.page()?;
        page.command("Page.enable", json!({}))?;
        page.command("Page.bringToFront", json!({}))?;
        page.command("Runtime.enable", json!({}))?;
        page.command(
            "Page.addScriptToEvaluateOnNewDocument",
            json!({"source":INIT}),
        )?;
        page.command(
            "Page.setInterceptFileChooserDialog",
            json!({"enabled":true}),
        )?;
        page.clear_file_chooser();
        page.command(
            "Fetch.enable",
            json!({"patterns":[
                {"urlPattern":"http://*","requestStage":"Request"},
                {"urlPattern":"https://*","requestStage":"Request"}
            ]}),
        )?;
        page.command(
            "Emulation.setDeviceMetricsOverride",
            json!({"width":1440,"height":900,"deviceScaleFactor":1,"mobile":false}),
        )?;
        page.command("Page.navigate", json!({"url":shell_url}))?;
        page.wait("!!window.bento?.doc && !!document.querySelector('.ed-title')")?;
        fill_title(&mut page, "Quarterly review")?;
        key(&mut page, "s", "KeyS", 83, 2, None)?;
        if !wait_true(&mut page, "window.__writes.length >= 1", 10)? {
            return Err(invalid("Ctrl+S did not write original.bento.html"));
        }
        thread::sleep(Duration::from_millis(300));
        let after_save = state(&mut page)?;
        check(
            &mut results,
            after_save["writes"][0] == "original.bento.html" && after_save["dirty"] != true,
            format!(
                "⌘S wrote original.bento.html and the dot went out ({})",
                after_save["writes"]
            ),
        );
        fill_title(&mut page, "Quarterly review v2")?;
        let before = state(&mut page)?;
        click_selector(&mut page, ".ed-split-caret")?;
        if page.evaluate(
            "(()=>{const b=[...document.querySelectorAll('.ed-save-menu > .ed-btn')].find((x)=>(x.getAttribute('aria-label')??x.textContent).startsWith('Save a copy'));if(!b)return false;b.click();return true})()",
        )? != true {
            return Err(invalid("missing Save a copy… menu item"));
        }
        if !wait_true(&mut page, "window.__writes.includes('copy.bento.html')", 10)? {
            return Err(invalid("Save a copy… did not write copy.bento.html"));
        }
        thread::sleep(Duration::from_millis(300));
        let after_copy = state(&mut page)?;
        let toast = page
            .evaluate("document.querySelector('.ed-toast')?.textContent ?? ''")?
            .as_str()
            .unwrap_or("")
            .to_string();
        check(
            &mut results,
            toast == COPY_TOAST,
            format!("the toast says the copy is saved and you are on the original (\"{toast}\")"),
        );
        check(
            &mut results,
            after_copy["chip"] == before["chip"] && after_copy["title"] == before["title"],
            format!(
                "the file chip and window title still name the original (\"{}\" / \"{}\")",
                after_copy["chip"], after_copy["title"]
            ),
        );
        check(
            &mut results,
            after_copy["dirty"] == true,
            "the unsaved dot stays on: the original has not been saved",
        );
        let writes_before = after_copy["writes"]
            .as_array()
            .map(|a| a.len())
            .unwrap_or(0);
        key(&mut page, "s", "KeyS", 83, 2, None)?;
        if !wait_true(
            &mut page,
            &format!("window.__writes.length > {writes_before}"),
            10,
        )? {
            return Err(invalid("second Ctrl+S did not write"));
        }
        thread::sleep(Duration::from_millis(300));
        let after_resave = state(&mut page)?;
        let writes = after_resave["writes"]
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|v| v.as_str().unwrap_or(""))
                    .collect::<Vec<_>>()
                    .join(" → ")
            })
            .unwrap_or_default();
        check(
            &mut results,
            after_resave["writes"]
                .as_array()
                .and_then(|a| a.last())
                .and_then(|v| v.as_str())
                == Some("original.bento.html")
                && after_resave["picks"] == after_copy["picks"],
            format!("the next ⌘S writes the original, with no picker ({writes})"),
        );
        let toast2 = page
            .evaluate("document.querySelector('.ed-toast')?.textContent ?? ''")?
            .as_str()
            .unwrap_or("")
            .to_string();
        check(
            &mut results,
            after_resave["dirty"] != true && toast2 == "Saved",
            "and that save is a real \"Saved\" of the original",
        );
        let found = exceptions(&mut page);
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
    }

    // Build a saved deck with a fixed docId and modified time, spliced into the shell.
    let at = shell
        .find(OPEN)
        .ok_or_else(|| invalid("packaged shell has no #bento-doc block"))?
        + OPEN.len();
    let close_at = shell[at..]
        .find(CLOSE)
        .ok_or_else(|| invalid("packaged shell has no #bento-doc close"))?
        + at;
    let dir = std::env::temp_dir().join(format!("bentoo-save-copy-{}", std::process::id()));
    fs::create_dir_all(&dir)?;
    let deck_file = dir.join("deck.bento.html");
    let modified_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
        - 2 * 86_400_000;
    {
        let mut page = browser.page()?;
        page.command("Page.enable", json!({}))?;
        page.command(
            "Fetch.enable",
            json!({"patterns":[
                {"urlPattern":"http://*","requestStage":"Request"},
                {"urlPattern":"https://*","requestStage":"Request"}
            ]}),
        )?;
        page.command("Page.navigate", json!({"url":shell_url}))?;
        page.wait("!!window.bento?.doc")?;
        let doc = page.evaluate(
            "(()=>{const m=new Date(Date.now()-2*86_400_000).toISOString();const d=JSON.parse(JSON.stringify(window.bento.doc));d.docId='rig-recovery-deck';d.modified=m;delete d.collab;return d})()",
        )?;
        page.command("Page.close", json!({}))?;
        let json_text = serde_json::to_string(&doc)
            .map_err(invalid)?
            .replace('<', "\\u003c");
        fs::write(
            &deck_file,
            format!("{}{}{}", &shell[..at], json_text, &shell[close_at..]),
        )?;
    }
    let deck_url = reqwest::Url::from_file_path(&deck_file)
        .map(|url| url.to_string())
        .map_err(|_| invalid("invalid spliced deck path"))?;

    let with_snapshot = |timestamp: i64| -> io::Result<Page> {
        let mut page = browser.page()?;
        page.command("Page.enable", json!({}))?;
        page.command("Page.bringToFront", json!({}))?;
        page.command("Runtime.enable", json!({}))?;
        page.command(
            "Fetch.enable",
            json!({"patterns":[
                {"urlPattern":"http://*","requestStage":"Request"},
                {"urlPattern":"https://*","requestStage":"Request"}
            ]}),
        )?;
        page.command("Page.navigate", json!({"url":deck_url.clone()}))?;
        page.wait("!!window.bento?.doc")?;
        let planted = page.evaluate(&format!(
            "(async()=>{{const db=await new Promise((res,rej)=>{{const r=indexedDB.open('bento-slides-autosave');r.onsuccess=()=>res(r.result);r.onerror=()=>rej(r.error)}});const d=JSON.parse(JSON.stringify(window.bento.doc));const snap=JSON.parse(JSON.stringify(d));snap.title='Recovered edits';await new Promise((res,rej)=>{{const tx=db.transaction('recovery','readwrite');tx.objectStore('recovery').put({{docId:d.docId,at:{},title:snap.title,json:JSON.stringify(snap)}});tx.oncomplete=res;tx.onerror=()=>rej(tx.error)}});db.close();return true}})()",
            timestamp
        ))?;
        if planted != true {
            return Err(invalid("could not plant the recovery snapshot"));
        }
        page.command("Page.reload", json!({"ignoreCache":true}))?;
        page.wait("!!window.bento?.doc")?;
        wait_present(&mut page, ".ed-recover", 8)?;
        Ok(page)
    };

    println!("\nan older snapshot: the warning banner\n");
    {
        let older_at = modified_ms - 86_400_000;
        let mut page = with_snapshot(older_at)?;
        let banner = page.evaluate(
            "(()=>{const bar=document.querySelector('.ed-recover');return bar?{text:bar.querySelector('span')?.textContent??'',buttons:[...bar.querySelectorAll('button')].map((x)=>x.textContent),focused:document.activeElement?.textContent??''}:null})()",
        )?;
        let text = banner["text"].as_str().unwrap_or("");
        check(
            &mut results,
            banner.is_object() && text == OLDER,
            format!("the banner warns the copy looks older (\"{text}\")"),
        );
        let buttons = banner["buttons"]
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|v| v.as_str().unwrap_or(""))
                    .collect::<Vec<_>>()
                    .join(" · ")
            })
            .unwrap_or_default();
        check(
            &mut results,
            banner["buttons"][0] == "Keep the file" && banner["buttons"][1] == "Restore anyway",
            format!("\"Keep the file\" first, then \"Restore anyway\" ({buttons})"),
        );
        check(
            &mut results,
            banner["focused"] == "Keep the file",
            "keeping the file is the default (focused)",
        );
        page.evaluate(
            "(()=>{const b=[...document.querySelectorAll('.ed-recover button')].find((x)=>x.textContent==='Keep the file');if(b)b.click();return true})()",
        )?;
        thread::sleep(Duration::from_millis(1000));
        let kept = page.evaluate(
            "(async()=>{const gone=!document.querySelector('.ed-recover');const db=await new Promise((res)=>{const r=indexedDB.open('bento-slides-autosave');r.onsuccess=()=>res(r.result)});const snap=await new Promise((res)=>{const r=db.transaction('recovery').objectStore('recovery').get('rig-recovery-deck');r.onsuccess=()=>res(r.result)});db.close();return {gone,snap:snap?{at:snap.at,title:snap.title}:null,title:window.bento.doc.title}})()",
        )?;
        check(
            &mut results,
            kept["gone"] == true && kept["title"] != "Recovered edits",
            "Keep the file closes the banner and keeps the file",
        );
        check(
            &mut results,
            kept["snap"]["title"] == "Recovered edits" && kept["snap"]["at"] == older_at,
            format!(
                "without deleting the planted snapshot (a clock-skewed \"older\" must never cost work) ({})",
                kept["snap"]
            ),
        );
        page.command("Page.close", json!({}))?;
    }

    println!("\na snapshot that is not older: the plain banner\n");
    {
        let mut page = with_snapshot(modified_ms + 86_400_000)?;
        let banner = page.evaluate(
            "(()=>{const bar=document.querySelector('.ed-recover');return bar?{text:bar.textContent??'',buttons:[...bar.querySelectorAll('button')].map((x)=>x.textContent)}:null})()",
        )?;
        let text = banner["text"].as_str().unwrap_or("");
        let buttons = banner["buttons"]
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|v| v.as_str().unwrap_or(""))
                    .collect::<Vec<_>>()
                    .join(",")
            })
            .unwrap_or_default();
        check(
            &mut results,
            banner.is_object()
                && text.starts_with("Unsaved changes from ")
                && buttons == "Restore,Discard",
            format!("the plain banner ({})", buttons),
        );
        check(
            &mut results,
            banner.is_object()
                && !regex::Regex::new("(?i)newer|older|safe")
                    .map_err(invalid)?
                    .is_match(text),
            format!("and it claims nothing about newer, older or safe (\"{text}\")"),
        );
        page.command("Page.close", json!({}))?;
    }
    let _ = fs::remove_dir_all(&dir);

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let failed = results.len() - passed;
    if machine {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "command":"test-slides-save-copy-browser",
                "shell":shell_url,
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
            "{failed} slides save-copy browser checks failed"
        )));
    }
    println!(
        "slides Save a copy: original stays open, and recovery banners distinguish older snapshots"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_save_copy_pins_the_complete_original() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(handles("test-slides-save-copy-browser"));
        assert!(!handles("test-slides-math-morph-browser"));
        assert_eq!(normalized_hash(&root.join(SOURCE)).unwrap(), PIN);
        assert!(INIT.contains("showSaveFilePicker"));
    }
}
