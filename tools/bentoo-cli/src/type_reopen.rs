// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged type saved-file reopen rig.
//! The relay WebSocket is answered in-page while a real save/reopen checks
//! that the Share button and live room reconnect without a page error.
use crate::browser::{Browser, Page};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::{Path, PathBuf},
    thread,
    time::Duration,
};

const SOURCE: &str = "scripts/test-type-reopen-browser.mjs";
const PIN: &str = "aa43255122b06b55adcb29bf409675937cf262dccad76a3ce8b2e24827e20800";
const SHELL: &str = "type/dist-single/Bento_Type.bento.html";
const INIT: &str = r#"(()=>{
delete window.showSaveFilePicker;
window.__typeSockets=[];
window.WebSocket=class{
 static CONNECTING=0;static OPEN=1;static CLOSING=2;static CLOSED=3;
 constructor(url){this.url=String(url);this.readyState=1;window.__typeSockets.push(this.url);setTimeout(()=>{if(this.onopen)this.onopen({})},0)}
 send(data){if(String(data)==='ping')setTimeout(()=>{if(this.onmessage)this.onmessage({data:'pong'})},0)}
 close(){this.readyState=3}
 addEventListener(){}removeEventListener(){}
};
window.__typeBlobs=new Map();window.__typeDownloads=[];
const make=URL.createObjectURL.bind(URL);
URL.createObjectURL=(b)=>{const u=make(b);window.__typeBlobs.set(u,b);return u};
const anchorClick=HTMLAnchorElement.prototype.click;
HTMLAnchorElement.prototype.click=function(){if(this.download&&window.__typeBlobs.has(this.href))window.__typeDownloads.push({name:this.download,url:this.href});return anchorClick.call(this)};
return true})()"#;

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
            "type reopen original source changed; review its complete body before updating the pin",
        ));
    }
    let shell = root.join(SHELL).canonicalize().map_err(|_| {
        invalid("type packaged shell is missing; build it with bentoo build --app type")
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

fn open(browser: &Browser, url: &str) -> io::Result<Page> {
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Page.bringToFront", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1440,"height":900,"deviceScaleFactor":1,"mobile":false}),
    )?;
    page.command(
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source":INIT}),
    )?;
    page.set_mock_routes(vec![
        ("http://".into(), 200, "image/png".into(), Vec::new()),
        ("https://".into(), 200, "image/png".into(), Vec::new()),
    ])?;
    page.command("Page.navigate", json!({"url":url}))?;
    page.wait("!!window.bento?.doc&&!!window.bento?.sync")?;
    Ok(page)
}

fn save(page: &mut Page) -> io::Result<String> {
    page.evaluate("window.bento.save(false);true")?;
    page.wait("window.__typeDownloads.length>0")?;
    let html = page.evaluate("(async()=>{const d=window.__typeDownloads.at(-1);return await window.__typeBlobs.get(d.url).text()})()")?;
    Ok(html.as_str().unwrap_or("").to_string())
}

fn rooms(page: &mut Page) -> io::Result<Vec<String>> {
    let value = page.evaluate("window.__typeSockets.map(u=>new URL(u).pathname)")?;
    Ok(value
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default())
}

pub fn handles(command: &str) -> bool {
    command == "test-type-reopen-browser"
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
        std::env::temp_dir().join(format!("bentoo-type-reopen-{}", std::process::id()));
    fs::create_dir_all(&dir)?;
    let shell = root.join(SHELL);
    let url = reqwest::Url::from_file_path(&shell)
        .map_err(|_| invalid("invalid packaged shell path"))?
        .to_string();
    let browser = Browser::launch()?;
    let mut results = Vec::new();
    let mut errors = Vec::new();

    println!("\ngo live, then save through the app's own save path");
    let mut a = open(&browser, &url)?;
    a.evaluate("(()=>{const d=JSON.parse(JSON.stringify(window.bento.doc));d.title='Reopen check';d.body=[{id:'p1',kind:'para',text:'Saved, then opened again.'}];window.bento.loadDoc(JSON.stringify(d));window.bento.sync.share();return true})()")?;
    let _ = a.wait("window.bento.sync.online()==='open'");
    let first_online = a
        .evaluate("window.bento.sync.online()")?
        .as_str()
        .unwrap_or("")
        .to_string();
    let a_rooms = rooms(&mut a)?;
    errors.extend(exceptions(&mut a));
    check(
        &mut results,
        first_online == "open" && !a_rooms.is_empty() && errors.is_empty(),
        format!(
            "the document goes live before saving (online {first_online}; sockets {}; errors {:?})",
            a_rooms.len(),
            errors
        ),
    );
    let room = a_rooms.first().cloned();
    let html = save(&mut a)?;
    let file = dir.join("reopen.bento.html");
    fs::write(&file, &html)?;
    a.command("Page.close", json!({}))?;

    println!("\nreopen the saved file in a new browser profile");
    let saved_url = reqwest::Url::from_file_path(&file)
        .map_err(|_| invalid("invalid saved path"))?
        .to_string();
    let mut b = open(&browser, &saved_url)?;
    thread::sleep(Duration::from_millis(800));
    let title = b
        .evaluate("window.bento.doc.title")?
        .as_str()
        .unwrap_or("")
        .to_string();
    check(
        &mut results,
        title == "Reopen check",
        format!("the saved file reopens with its own content (title {title:?})"),
    );
    let b_errors = exceptions(&mut b);
    check(
        &mut results,
        b_errors.is_empty(),
        format!("no page error on reopen ({b_errors:?})"),
    );
    let share = b.evaluate("(()=>{const s=document.querySelector('.t-bar .tc-share-btn');return {present:!!s,visible:!!s&&s.getBoundingClientRect().width>0,sync:typeof window.bento.sync?.online}})()")?;
    check(
        &mut results,
        share["present"] == true && share["visible"] == true,
        format!("the Share button is mounted and visible ({share})"),
    );
    check(
        &mut results,
        share["sync"] == "function",
        format!("window.bento.sync is wired ({})", share["sync"]),
    );
    let _ = b.wait("window.bento.sync?.online?.()==='open'");
    let st = b.evaluate("({online:window.bento.sync?.online?.()??'no sync',live:!!document.querySelector('.tc-share-btn.live')})")?;
    let b_rooms = rooms(&mut b)?;
    check(
        &mut results,
        room.is_some() && !b_rooms.is_empty() && b_rooms.iter().all(|r| Some(r) == room.as_ref()),
        format!("the reopened file reconnects to the room it was live in ({room:?} → {b_rooms:?})"),
    );
    check(
        &mut results,
        st["online"] == "open" && st["live"] == true,
        format!("the live session reports open and the Share button shows it ({st})"),
    );
    errors.extend(b_errors);
    b.command("Page.close", json!({}))?;

    println!("\na document that never went live, saved and reopened");
    let mut c = open(&browser, &url)?;
    let html = save(&mut c)?;
    let plain = dir.join("plain.bento.html");
    fs::write(&plain, &html)?;
    c.command("Page.close", json!({}))?;
    let plain_url = reqwest::Url::from_file_path(&plain)
        .map_err(|_| invalid("invalid saved path"))?
        .to_string();
    let mut d = open(&browser, &plain_url)?;
    thread::sleep(Duration::from_millis(800));
    let plain_share = d.evaluate("!!document.querySelector('.t-bar .tc-share-btn')&&typeof window.bento.sync?.online==='function'")? == true;
    let d_errors = exceptions(&mut d);
    check(&mut results, d_errors.is_empty() && plain_share,
        format!("a never-shared document, saved and reopened: no page error, Share button and bento.sync present (errors {d_errors:?}; share {plain_share})"));
    errors.extend(d_errors);
    d.command("Page.close", json!({}))?;

    let _ = fs::remove_dir_all(&dir);
    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let total = results.len();
    if machine {
        println!(
            "{}",
            json!({"command":"test-type-reopen-browser","passed":passed,"checks":total,"failures":total-passed})
        );
    }
    println!("\n{passed}/{total} checks passed");
    if passed != total {
        return Err(invalid(format!("{} checks failed", total - passed)));
    }
    Ok(())
}
