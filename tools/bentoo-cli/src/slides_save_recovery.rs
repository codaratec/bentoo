// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides save-recovery browser rig.
//! The original wrapper is pinned; title edits, Ctrl+S, picker dismissal,
//! downloads, and IndexedDB recovery/version reads come from Rust/CDP.
use crate::browser::{Browser, Page};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::Path,
    thread,
    time::{Duration, Instant},
};

const SOURCE: &str = "scripts/test-slides-save-recovery-browser.mjs";
const PIN: &str = "969287b8e2b9d7b74004ed3c1c8a025a46cf78c8c65170e809a694f80866cac4";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
const BOOT: &str = "!!window.bento?.doc && !!document.querySelector('.ed-topbar .ed-title')";
const STORES: &str = "async(m)=>{const hits=[];for(const{name}of await indexedDB.databases()){const db=await new Promise((res,rej)=>{const r=indexedDB.open(name);r.onsuccess=()=>res(r.result);r.onerror=()=>rej(r.error)});for(const store of Array.from(db.objectStoreNames)){const all=await new Promise((res)=>{const r=db.transaction(store).objectStore(store).getAll();r.onsuccess=()=>res(r.result);r.onerror=()=>res([])});if(JSON.stringify(all).includes(m))hits.push(store)}db.close()}return hits}";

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
            "slides save-recovery original source changed; review its complete body before updating the pin",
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

fn press(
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

fn arrive(browser: &Browser, shell: &str, dir: &Path, with_picker: bool) -> io::Result<Page> {
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Page.bringToFront", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command(
        "Browser.setDownloadBehavior",
        json!({"behavior":"allow","downloadPath":dir}),
    )?;
    let init = format!(
        "(()=>{{try{{localStorage.setItem('bento-slideshow-started','1')}}catch{{}};if(!{})delete window.showSaveFilePicker;return true}})()",
        with_picker
    );
    page.command(
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source":init}),
    )?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1280,"height":860,"deviceScaleFactor":1,"mobile":false}),
    )?;
    page.command(
        "Fetch.enable",
        json!({"patterns":[
            {"urlPattern":"http://*","requestStage":"Request"},
            {"urlPattern":"https://*","requestStage":"Request"}
        ]}),
    )?;
    if with_picker {
        page.command(
            "Page.setInterceptFileChooserDialog",
            json!({"enabled":true}),
        )?;
        page.clear_file_chooser();
    }
    let file = dir.join(format!("deck-{}.bento.html", with_picker));
    fs::write(&file, fs::read(shell)?)?;
    let url =
        reqwest::Url::from_file_path(&file).map_err(|_| invalid("invalid temporary deck path"))?;
    page.command("Page.navigate", json!({"url":url.as_str()}))?;
    page.wait(BOOT)?;
    thread::sleep(Duration::from_millis(400));
    Ok(page)
}

fn retitle(page: &mut Page, title: &str) -> io::Result<()> {
    let expression = format!(
        "(()=>{{const s=document.querySelector('.ed-topbar .ed-title');if(!s)return false;s.focus();s.value={};s.dispatchEvent(new Event('input',{{bubbles:true}}));s.dispatchEvent(new Event('change',{{bubbles:true}}));return true}})()",
        json!(title)
    );
    if page.evaluate(&expression)? != true {
        return Err(invalid("title input is missing"));
    }
    press(page, "Enter", "Enter", 13, 0, None)?;
    page.wait(&format!("window.bento.doc.title==={}", json!(title)))
}

fn stores(page: &mut Page, marker: &str) -> io::Result<Vec<String>> {
    let hits = page.evaluate(&format!("({STORES})({})", json!(marker)))?;
    Ok(hits
        .as_array()
        .map(|array| {
            array
                .iter()
                .filter_map(|v| v.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default())
}

fn wait_stores(
    page: &mut Page,
    marker: &str,
    baseline: bool,
    seconds: u64,
) -> io::Result<Vec<String>> {
    let until = Instant::now() + Duration::from_secs(seconds);
    loop {
        let hits = stores(page, marker)?;
        let ready = if baseline {
            hits.contains(&"recovery".to_string()) && hits.contains(&"versions".to_string())
        } else {
            hits.contains(&"recovery".to_string())
        };
        if ready || Instant::now() >= until {
            return Ok(hits);
        }
        thread::sleep(Duration::from_millis(200));
    }
}

fn exceptions(page: &mut Page) -> Vec<String> {
    page.take_events()
        .into_iter()
        .filter(|event| event["method"] == "Runtime.exceptionThrown")
        .map(|event| event["params"]["exceptionDetails"].to_string())
        .collect()
}

fn download_arrived(dir: &Path) -> bool {
    fs::read_dir(dir).ok().is_some_and(|entries| {
        entries.flatten().any(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            name.ends_with(".bento.html") && !name.ends_with(".crdownload")
        })
    })
}

fn check(results: &mut Vec<(bool, String)>, condition: bool, message: impl Into<String>) {
    let message = message.into();
    println!("  {}    {}", if condition { "ok" } else { "FAIL" }, message);
    results.push((condition, message));
}

pub fn handles(command: &str) -> bool {
    command == "test-slides-save-recovery-browser"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(io::Error::other(format!("unexpected argument: {other}"))),
        }
    }
    let (shell, shell_hash) = approve(root)?;
    let dir = std::env::temp_dir().join(format!("bento-save-recovery-{}", std::process::id()));
    fs::create_dir_all(&dir)?;
    let browser = Browser::launch()?;
    let mut results = Vec::new();

    println!("a save the user dismisses\n");
    {
        let mut page = arrive(&browser, &shell, &dir, true)?;
        let has_picker = page.evaluate("typeof window.showSaveFilePicker==='function'")?;
        check(
            &mut results,
            has_picker == true,
            "this browser has a save picker (left unanswered, the save is cancelled)",
        );
        let mark = format!("Cancelled save {}", std::process::id());
        retitle(&mut page, &mark)?;
        thread::sleep(Duration::from_millis(300)); // well inside the 2.5 s debounce
        press(&mut page, "s", "KeyS", 83, 2, Some("s"))?;
        thread::sleep(Duration::from_millis(500));
        // Dismiss the intercepted save picker, then press Escape as the original rig does.
        let chooser_seen = page.take_file_chooser_event();
        check(
            &mut results,
            chooser_seen,
            "the save picker opened and was cancelled",
        );
        if chooser_seen {
            let _ = page.command("Page.handleFileChooser", json!({"action":"cancel"}));
        }
        press(&mut page, "Escape", "Escape", 27, 0, None)?;
        // Past the 2.5 s debounce; poll so a loaded renderer cannot flake.
        let hits = wait_stores(&mut page, &mark, false, 8)?;
        check(
            &mut results,
            hits.contains(&"recovery".to_string()),
            format!(
                "the edit is in the recovery store after the dismissed save ({})",
                if hits.is_empty() {
                    "nowhere".to_string()
                } else {
                    hits.join(", ")
                }
            ),
        );
        let found = exceptions(&mut page);
        check(
            &mut results,
            found.is_empty(),
            if found.is_empty() {
                "no page error".to_string()
            } else {
                format!("no page error — {}", found.join("; "))
            },
        );
        page.command("Page.close", json!({}))?;
    }

    println!("\na save that succeeds\n");
    {
        let mut page = arrive(&browser, &shell, &dir, false)?;
        let mark = format!("Saved deck {}", std::process::id());
        retitle(&mut page, &mark)?;
        press(&mut page, "s", "KeyS", 83, 2, Some("s"))?;
        let until = Instant::now() + Duration::from_secs(15);
        while !download_arrived(&dir) && Instant::now() < until {
            thread::sleep(Duration::from_millis(100));
        }
        check(
            &mut results,
            download_arrived(&dir),
            "the save went through (a download: this browser cannot write in place)",
        );
        // The deferred baseline + version checkpoint runs when the page is idle.
        let hits = wait_stores(&mut page, &mark, true, 8)?;
        check(
            &mut results,
            hits.contains(&"recovery".to_string()) && hits.contains(&"versions".to_string()),
            format!(
                "the save recorded a recovery baseline and a version ({})",
                if hits.is_empty() {
                    "nowhere".to_string()
                } else {
                    hits.join(", ")
                }
            ),
        );
        let found = exceptions(&mut page);
        check(
            &mut results,
            found.is_empty(),
            if found.is_empty() {
                "no page error".to_string()
            } else {
                format!("no page error — {}", found.join("; "))
            },
        );
        page.command("Page.close", json!({}))?;
    }

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let failed = results.len() - passed;
    if machine {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "command":"test-slides-save-recovery-browser",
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
            "{failed} slides save-recovery browser checks failed"
        )));
    }
    println!("slides save: cancelled picker keeps the recovery copy, successful save records baseline and version");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_save_recovery_pins_the_complete_original() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(handles("test-slides-save-recovery-browser"));
        assert!(!handles("test-slides-recovery-off-browser"));
        assert_eq!(normalized_hash(&root.join(SOURCE)).unwrap(), PIN);
        assert!(STORES.contains("indexedDB.databases()"));
    }
}
