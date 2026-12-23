// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides encrypted-deck open rig.
//! The original wrapper is pinned; the real password save, the strict blob-only
//! loader policy, downloads and the self-update re-splice run in Chrome via CDP.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

const SOURCE: &str = "scripts/test-slides-encrypted-open-browser.mjs";
const PIN: &str = "ef7c1eadac63c91c58de1066e75f0a7de91a688cc3cccfba0780f8a63ea5fdbd";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
const PASS: &str = "correct horse 42";
const SHELL_URL: &str = "https://rig.test/shell.html";
const INIT: &str = "(()=>{delete window.showSaveFilePicker;try{localStorage.setItem('bento-slideshow-started','1')}catch{};return true})()";
const BLOB_ONLY: &str = "(()=>{const append=Element.prototype.appendChild;Element.prototype.appendChild=function(n){if(n&&n.id==='bento-rt-script')throw new Error('rig: inline script refused');return append.call(this,n)};const F=window.Function;window.Function=new Proxy(F,{construct(){throw new Error('rig: Function refused')}});return true})()";

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}

fn approve(root: &Path) -> io::Result<(Vec<u8>, String)> {
    let source = fs::read_to_string(root.join(SOURCE))?;
    let pin = format!(
        "{:x}",
        Sha256::digest(source.replace("\r\n", "\n").as_bytes())
    );
    if pin != PIN {
        return Err(invalid(
            "slides encrypted-open original source changed; review its complete body before updating the pin",
        ));
    }
    let shell = root.join(SHELL);
    if !shell.is_file() {
        return Err(invalid(
            "slides packaged shell is missing; build it with bentoo build --app slides",
        ));
    }
    let bytes = fs::read(&shell)?;
    let hash = format!("{:x}", Sha256::digest(&bytes));
    Ok((bytes, hash))
}

fn check(results: &mut Vec<(bool, String)>, condition: bool, message: impl Into<String>) {
    let message = message.into();
    println!("  {}    {}", if condition { "ok" } else { "FAIL" }, message);
    results.push((condition, message));
}

fn file_url(path: &Path) -> io::Result<String> {
    Ok(reqwest::Url::from_file_path(path)
        .map_err(|_| invalid("invalid temp deck path"))?
        .to_string())
}

fn open_file(
    browser: &Browser,
    file: &Path,
    dir: &Path,
    shell: &[u8],
    blob_only: bool,
) -> io::Result<Page> {
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Page.bringToFront", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command(
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source":INIT}),
    )?;
    if blob_only {
        page.command(
            "Page.addScriptToEvaluateOnNewDocument",
            json!({"source":BLOB_ONLY}),
        )?;
    }
    page.command(
        "Browser.setDownloadBehavior",
        json!({"behavior":"allow","downloadPath":dir}),
    )?;
    page.set_mock_routes(vec![(
        SHELL_URL.to_string(),
        200,
        "text/html".into(),
        shell.to_vec(),
    )])?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1280,"height":860,"deviceScaleFactor":1,"mobile":false}),
    )?;
    page.set_accept_dialogs(true);
    page.command("Page.navigate", json!({"url":file_url(file)?}))?;
    let until = Instant::now() + Duration::from_secs(10);
    loop {
        let ready = page.evaluate(
            "!!(window.bento?.loader || /every loader path/.test(document.body?.innerText||''))",
        )? == true;
        if ready || Instant::now() >= until {
            break;
        }
        thread::sleep(Duration::from_millis(100));
    }
    thread::sleep(Duration::from_millis(400));
    Ok(page)
}

fn state(page: &mut Page) -> io::Result<Value> {
    page.evaluate(
        "(()=>({gates:document.querySelectorAll('.ed-pwcard').length,card:/every loader path/.test(document.body.innerText),locked:window.bento?.locked===true&&!window.bento.doc,path:window.bento?.loader?.path,tried:window.bento?.loader?.tried?.length}))()",
    )
}

fn unlock(page: &mut Page, pass: &str) -> io::Result<()> {
    page.evaluate(&format!(
        "(()=>{{const i=document.querySelector('.ed-pwcard input[type=password]');if(!i)return false;i.value={};i.dispatchEvent(new KeyboardEvent('keydown',{{key:'Enter',bubbles:true}}));return true}})()",
        json!(pass)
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

fn exceptions(page: &mut Page) -> Vec<String> {
    page.take_events()
        .into_iter()
        .filter(|event| event["method"] == "Runtime.exceptionThrown")
        .map(|event| event["params"]["exceptionDetails"].to_string())
        .collect()
}

/// Chrome's background component updater can drop its own CRX files into the
/// allowed download directory, so accept only complete Bento HTML downloads
/// and remove each captured file before waiting for the next one.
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

fn download<F>(page: &mut Page, dir: &Path, label: &str, act: F) -> io::Result<Vec<u8>>
where
    F: FnOnce(&mut Page) -> io::Result<()>,
{
    let _ = take_download(dir)?;
    act(page)?;
    let until = Instant::now() + Duration::from_secs(15);
    loop {
        if let Some(bytes) = take_download(dir)? {
            return Ok(bytes);
        }
        if Instant::now() >= until {
            return Err(invalid(format!("no download produced for {label}")));
        }
        thread::sleep(Duration::from_millis(100));
    }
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

pub fn handles(command: &str) -> bool {
    command == "test-slides-encrypted-open-browser"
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
    let dir: PathBuf =
        std::env::temp_dir().join(format!("bentoo-encrypted-open-{}", std::process::id()));
    fs::create_dir_all(&dir)?;
    let inputs = dir.join("inputs");
    fs::create_dir_all(&inputs)?;
    let plain_file = inputs.join("plain.bento.html");
    fs::write(&plain_file, &shell)?;

    let browser = Browser::launch()?;
    let mut results = Vec::new();

    // --- make an encrypted deck through the real UI --------------------------
    let mut made = open_file(&browser, &plain_file, &dir, &shell, false)?;
    if !booted(&mut made)? {
        return Err(invalid("the plain shell never booted"));
    }
    let slides = made
        .evaluate("window.bento.doc.slides.length")?
        .as_u64()
        .unwrap_or(0);
    made.evaluate("(()=>{document.querySelector('.ed-split-caret')?.click();return true})()")?;
    thread::sleep(Duration::from_millis(150));
    made.evaluate(
        "(()=>{const b=[...document.querySelectorAll('.ed-save-menu *')].find((x)=>x.textContent.trim()==='Save with password…');if(!b)return false;b.click();return true})()",
    )?;
    thread::sleep(Duration::from_millis(200));
    made.evaluate(&format!(
        "(()=>{{const d=document.querySelector('dialog.ed-pwdialog');if(!d)return false;d.querySelector('.pw1').value={};d.querySelector('.pw2').value={};d.querySelectorAll('button')[d.querySelectorAll('button').length-1].click();return true}})()",
        json!(PASS),
        json!(PASS)
    ))?;
    let enc_bytes = download(&mut made, &dir, "encrypted deck", |_| Ok(()))?;
    let enc_file = inputs.join("made-encrypted.bento.html");
    fs::write(&enc_file, &enc_bytes)?;
    made.command("Page.close", json!({}))?;
    let enc_text = String::from_utf8_lossy(&enc_bytes);
    check(
        &mut results,
        enc_text.contains("bento/enc"),
        format!("the saved deck carries an encrypted envelope ({slides} slides inside)"),
    );

    for (label, blob_only) in [
        ("every loader path allowed", false),
        ("only the blob import allowed", true),
    ] {
        println!("\n{label}\n");
        let mut page = open_file(&browser, &enc_file, &dir, &shell, blob_only)?;
        let s = state(&mut page)?;
        check(
            &mut results,
            s["gates"] == 1 && s["card"] != true,
            format!(
                "one password gate, no failure card ({} gate(s){})",
                s["gates"],
                if s["card"] == true {
                    ", failure card shown"
                } else {
                    ""
                }
            ),
        );
        check(
            &mut results,
            s["locked"] == true,
            "window.bento is the locked stub, with no doc",
        );
        let expected_path = if blob_only { "blob" } else { "inline" };
        check(
            &mut results,
            s["path"] == expected_path,
            format!(
                "the loader stopped at the {} path ({}; {} tried)",
                if blob_only { "blob" } else { "first" },
                s["path"],
                s["tried"]
            ),
        );
        unlock(&mut page, "not the password")?;
        thread::sleep(Duration::from_millis(800));
        let w = page.evaluate(
            "(()=>({gates:document.querySelectorAll('.ed-pwcard').length,err:document.querySelector('.ed-pwerr')?.textContent||'',doc:!!window.bento.doc}))()",
        )?;
        check(
            &mut results,
            w["gates"] == 1 && w["err"].as_str().is_some_and(|e| !e.is_empty()) && w["doc"] != true,
            format!(
                "a wrong password keeps the one gate and says so (\"{}\")",
                w["err"].as_str().unwrap_or("")
            ),
        );
        unlock(&mut page, PASS)?;
        let up = booted(&mut page)?;
        let after = page.evaluate(
            "(()=>({n:window.bento.doc?.slides.length,gates:document.querySelectorAll('.ed-pwcard, .ed-pwgate').length,card:/every loader path/.test(document.body.innerText)}))()",
        )?;
        check(
            &mut results,
            up && after["n"] == slides && after["gates"] == 0 && after["card"] != true,
            format!(
                "the password boots the editor ({} slides, {} gate(s) left)",
                after["n"], after["gates"]
            ),
        );
        let real = exceptions(&mut page)
            .into_iter()
            .filter(|e| !e.contains("rig: "))
            .collect::<Vec<_>>();
        check(
            &mut results,
            real.is_empty(),
            format!(
                "no page error{}",
                if real.is_empty() {
                    String::new()
                } else {
                    format!(" — {}", &real[0][..real[0].len().min(100)])
                }
            ),
        );

        if !blob_only {
            println!("\nwhat this version writes opens again\n");
            let resaved = download(&mut page, &dir, "encrypted re-save", ctrl_s)?;
            let updated = page.evaluate(&format!(
                "window.bento.updates.build({{url:{},sha256:{},version:'99.0.0'}})",
                json!(SHELL_URL),
                json!(shell_hash)
            ))?;
            let updated = updated
                .as_str()
                .ok_or_else(|| invalid("updates.build returned no file"))?;
            for (what, bytes) in [
                ("the ⌘S re-save", resaved.as_slice()),
                ("the self-update re-splice", updated.as_bytes()),
            ] {
                let path = inputs.join(format!(
                    "reopen-{}.bento.html",
                    if what.contains("⌘S") {
                        "save"
                    } else {
                        "update"
                    }
                ));
                fs::write(&path, bytes)?;
                let encrypted = String::from_utf8_lossy(bytes).contains("bento/enc");
                check(
                    &mut results,
                    encrypted,
                    format!("{what} is still encrypted"),
                );
                let mut other = open_file(&browser, &path, &dir, &shell, false)?;
                let s2 = state(&mut other)?;
                unlock(&mut other, PASS)?;
                let up2 = booted(&mut other)?;
                let n2 = other.evaluate("window.bento.doc?.slides.length")?;
                check(
                    &mut results,
                    s2["gates"] == 1 && s2["card"] != true && up2 && n2 == slides,
                    format!("{what} opens: one gate, no card, unlocks to {slides} slides"),
                );
                other.command("Page.close", json!({}))?;
            }
        }
        page.command("Page.close", json!({}))?;
    }

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let total = results.len();
    if machine {
        println!(
            "{}",
            json!({"command":"test-slides-encrypted-open-browser","passed":passed,"checks":total,"failures":total-passed})
        );
    } else {
        println!("\n{passed}/{total} checks passed");
    }
    if passed != total {
        let failed = total - passed;
        return Err(invalid(format!("{failed} checks failed")));
    }
    Ok(())
}
