// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged dash password-gate loader rig.
//! The original wrapper is pinned; encrypted, corrupt and ordinary documents
//! are spliced into the built shell and the loader's mounted contract is
//! checked over CDP.
use crate::browser::{Browser, Page};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::{Path, PathBuf},
    thread,
    time::Duration,
};

const SOURCE: &str = "scripts/test-dash-gate-browser.mjs";
const PIN: &str = "17e44b896d5bf3b5860ed18ee62ba466cc6b92af00ca4acdb7297a33b115986b";
const SHELL: &str = "dash/dist-single/Bento_Dash.bento.html";
const OPEN: &str = "<script type=\"application/bento+json\" id=\"bento-doc\">";
const CLOSE: &str = concat!("</scr", "ipt>");
const REAL_TITLE: &str = "Q3 board pack — bento/dash";
const WORKBOOK: &str = r#"{"format":"bento/dash","version":1,"policy":"bento-dash-1","docId":"gate-rig","title":"Locked workbook","sheets":[{"id":"sh","kind":"table","name":"Data","rids":[[1,1]],"nextRid":2,"columns":[{"id":"v","name":"Value","type":"number"}],"data":{"v":{"enc":"raw","v":[42]}},"steps":[]}]}"#;
const PREDICATE: &str = "!!(window.bento && (window.bento.doc || window.bento.locked))";
const ENVELOPE_JS: &str = r#"(async()=>{
  const b64=(u)=>{let s='';for(let i=0;i<u.length;i++)s+=String.fromCharCode(u[i]);return btoa(s)};
  const salt=new Uint8Array(16).fill(7),iv=new Uint8Array(12).fill(3);
  const material=await crypto.subtle.importKey('raw',new TextEncoder().encode('hunter2'),'PBKDF2',false,['deriveKey']);
  const key=await crypto.subtle.deriveKey({name:'PBKDF2',hash:'SHA-256',salt,iterations:1000},material,{name:'AES-GCM',length:256},false,['encrypt']);
  const ct=await crypto.subtle.encrypt({name:'AES-GCM',iv},key,new TextEncoder().encode(WORKBOOK_JSON));
  return JSON.stringify({format:'bento/enc',v:1,it:1000,salt:b64(salt),iv:b64(iv),data:b64(new Uint8Array(ct))});
})()"#;

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}

fn approve(root: &Path) -> io::Result<()> {
    let source = fs::read_to_string(root.join(SOURCE))?;
    let pin = format!(
        "{:x}",
        Sha256::digest(source.replace("\r\n", "\n").as_bytes())
    );
    if pin != PIN {
        return Err(invalid(
            "dash gate original source changed; review its complete body before updating the pin",
        ));
    }
    let shell = root.join(SHELL).canonicalize().map_err(|_| {
        invalid("dash packaged shell is missing; build it with bentoo build --app dash")
    })?;
    let _ =
        reqwest::Url::from_file_path(&shell).map_err(|_| invalid("invalid packaged shell path"))?;
    Ok(())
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

fn open(browser: &Browser, path: &Path) -> io::Result<Page> {
    let url = reqwest::Url::from_file_path(path)
        .map_err(|_| invalid("invalid spliced file path"))?
        .to_string();
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Page.bringToFront", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.set_mock_routes(vec![
        ("http://".into(), 200, "image/png".into(), Vec::new()),
        ("https://".into(), 200, "image/png".into(), Vec::new()),
    ])?;
    page.command("Page.navigate", json!({"url":url}))?;
    Ok(page)
}

fn center(page: &mut Page, selector: &str) -> io::Result<(f64, f64)> {
    let point = page.evaluate(&format!(
        "(()=>{{const e=document.querySelector({});if(!e)return null;const r=e.getBoundingClientRect();return {{x:r.x+r.width/2,y:r.y+r.height/2}}}})()",
        json!(selector)
    ))?;
    let (Some(x), Some(y)) = (point["x"].as_f64(), point["y"].as_f64()) else {
        return Err(invalid(format!("missing selector {selector}")));
    };
    Ok((x, y))
}

fn click(page: &mut Page, selector: &str) -> io::Result<()> {
    let (x, y) = center(page, selector)?;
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

fn fill(page: &mut Page, selector: &str, text: &str) -> io::Result<()> {
    click(page, selector)?;
    page.command(
        "Input.dispatchKeyEvent",
        json!({
            "type":"rawKeyDown","key":"a","code":"KeyA","windowsVirtualKeyCode":65,
            "nativeVirtualKeyCode":65,"modifiers":2
        }),
    )?;
    page.command(
        "Input.dispatchKeyEvent",
        json!({
            "type":"keyUp","key":"a","code":"KeyA","windowsVirtualKeyCode":65,
            "nativeVirtualKeyCode":65,"modifiers":0
        }),
    )?;
    page.command("Input.insertText", json!({"text":text}))?;
    Ok(())
}

fn splice(shell: &str, block: &str) -> io::Result<String> {
    let at = shell
        .find(OPEN)
        .ok_or_else(|| invalid("no #bento-doc in shell"))?
        + OPEN.len();
    let end = shell[at..]
        .find(CLOSE)
        .ok_or_else(|| invalid("no closing bento-doc script tag"))?
        + at;
    let html = format!(
        "{}\n{}\n{}{}",
        &shell[..at],
        block.replace('<', "\\u003c"),
        CLOSE,
        &shell[end + CLOSE.len()..]
    );
    let with_title = regex::Regex::new(r"<title>[^<]*</title>")
        .map_err(invalid)?
        .replace(&html, format!("<title>{REAL_TITLE}</title>"))
        .into_owned();
    Ok(with_title)
}

pub fn handles(command: &str) -> bool {
    command == "test-dash-gate-browser"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(io::Error::other(format!("unexpected argument: {other}"))),
        }
    }
    approve(root)?;
    let dir: PathBuf =
        std::env::temp_dir().join(format!("bentoo-dash-gate-{}", std::process::id()));
    fs::create_dir_all(&dir)?;
    let shell = fs::read_to_string(root.join(SHELL))?;
    let browser = Browser::launch()?;
    let mut results = Vec::new();

    // The kernel's envelope (PBKDF2-SHA-256 then AES-GCM-256, base64) is built
    // in a scratch page's WebCrypto so no JS host or crypto crate is added.
    let scratch = dir.join("scratch.html");
    fs::write(&scratch, "<!doctype html><title>scratch</title>")?;
    let mut page = open(&browser, &scratch)?;
    let envelope = page.evaluate(&ENVELOPE_JS.replace(
        "WORKBOOK_JSON",
        &serde_json::to_string(WORKBOOK).map_err(invalid)?,
    ))?;
    let envelope = envelope
        .as_str()
        .ok_or_else(|| invalid("no encrypted envelope produced"))?
        .to_string();
    let _ = exceptions(&mut page);
    page.command("Page.close", json!({}))?;

    println!("an encrypted workbook");
    let encrypted = dir.join("encrypted.bento.html");
    fs::write(&encrypted, splice(&shell, &envelope)?)?;
    let mut page = open(&browser, &encrypted)?;
    page.wait("!!document.querySelector('.dx-gate input[type=\"password\"]')")?;
    thread::sleep(Duration::from_millis(200));
    let state = page.evaluate(
        "({format:window.bento?.format,locked:window.bento?.locked,doc:!!window.bento?.doc})",
    )?;
    check(&mut results, state["format"] == "bento/dash" && state["locked"] == true && state["doc"] == false,
        format!("at the gate, window.bento is {{ format: 'bento/dash', locked: true }} with no doc — {state}"));
    check(
        &mut results,
        page.evaluate(PREDICATE)? == true,
        "so the loader's mounted check (doc OR locked) is TRUE while the gate is up",
    );
    let title = page
        .evaluate("document.title")?
        .as_str()
        .unwrap_or("")
        .to_string();
    check(&mut results, title == "bentoo/dash", format!("at the gate the tab says only \"bentoo/dash\", not the file's own <title> — got \"{title}\""));
    fill(&mut page, ".dx-gate input[type=\"password\"]", "wrong")?;
    click(&mut page, ".dx-unlock")?;
    page.wait("/Wrong password/.test(document.querySelector('.dx-err')?.textContent ?? '')")?;
    let locked = page.evaluate("window.bento?.locked === true && !window.bento?.doc")? == true;
    check(&mut results, locked, "a wrong password keeps it locked");
    fill(&mut page, ".dx-gate input[type=\"password\"]", "hunter2")?;
    click(&mut page, ".dx-unlock")?;
    page.wait("!!window.bento?.doc")?;
    let after = page.evaluate("({title:window.bento.doc.title,locked:window.bento.locked})")?;
    check(
        &mut results,
        after["title"] == "Locked workbook" && after["locked"].is_null(),
        format!("the right password opens the workbook and replaces the locked marker — {after}"),
    );
    let title = page
        .evaluate("document.title")?
        .as_str()
        .unwrap_or("")
        .to_string();
    check(&mut results, title == "bentoo/dash", format!("unlocked, the password still seals it: the tab still says only \"bentoo/dash\" — got \"{title}\""));
    let errors = exceptions(&mut page);
    check(
        &mut results,
        !errors.iter().any(|e| e.contains("loader path")),
        format!(
            "no \"every loader path was refused\" error{}",
            if errors.is_empty() {
                String::new()
            } else {
                format!(" — {}", errors.join("; "))
            }
        ),
    );
    page.command("Page.close", json!({}))?;

    println!("\nan unopenable file");
    let corrupt = dir.join("corrupt.bento.html");
    fs::write(
        &corrupt,
        splice(
            &shell,
            "{\"format\":\"bento/dash\",\"version\":99,\"sheets\":\"nope\"}",
        )?,
    )?;
    let mut page = open(&browser, &corrupt)?;
    page.wait("!!document.querySelector('.dx-gate #dx-copy')")?;
    let state = page.evaluate("({format:window.bento?.format,locked:window.bento?.locked,refused:window.bento?.refused,doc:!!window.bento?.doc})")?;
    check(
        &mut results,
        state["format"] == "bento/dash"
            && state["locked"] == true
            && state["refused"] == true
            && state["doc"] == false,
        format!("the refusal page marks the app up and says why there is no doc — {state}"),
    );
    check(
        &mut results,
        page.evaluate(PREDICATE)? == true,
        "and the loader's mounted check is TRUE there too",
    );
    page.command("Page.close", json!({}))?;

    println!("\nan ordinary workbook is unchanged");
    let ordinary = dir.join("ordinary.bento.html");
    fs::write(&ordinary, splice(&shell, WORKBOOK)?)?;
    let mut page = open(&browser, &ordinary)?;
    page.wait("!!window.bento?.doc")?;
    let plain = page.evaluate(
        "window.bento.locked === undefined && window.bento.doc.title === 'Locked workbook'",
    )? == true;
    check(
        &mut results,
        plain,
        "a plain file boots straight to its doc, never locked",
    );
    let title = page
        .evaluate("document.title")?
        .as_str()
        .unwrap_or("")
        .to_string();
    check(
        &mut results,
        title == "Locked workbook — bentoo/dash",
        format!("CONTROL: a plain file's tab shows its title — \"{title}\""),
    );
    page.command("Page.close", json!({}))?;

    let _ = fs::remove_dir_all(&dir);
    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let total = results.len();
    if machine {
        println!(
            "{}",
            json!({"command":"test-dash-gate-browser","passed":passed,"checks":total,"failures":total-passed})
        );
    }
    println!("\n{passed}/{total} checks passed");
    if passed != total {
        return Err(invalid(format!("{} checks failed", total - passed)));
    }
    Ok(())
}
