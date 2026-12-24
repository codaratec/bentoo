// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native counterpart of the packaged bento/talk offline boot rig.
//! The file:// shell and a memory-served saved copy are driven over Chrome
//! DevTools Protocol; no Playwright, Node or JavaScript host process runs.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::{Path, PathBuf},
    time::Instant,
};

const SOURCE: &str = "scripts/test-talk-boot-browser.mjs";
const PIN: &str = "aea1b3fb75b02745068954fabc549b4f5da9b273afbd471a13200d0848540ce0";
const SHELL: &str = "talk/dist-single/Bento_Talk.bento.html";
const SAVED: &str = "http://saved.talk.test/Saved.bento.html";
const BOOT: &str = "!!window.bento?.doc";

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}

fn check(results: &mut Vec<(bool, String)>, condition: bool, message: impl Into<String>) {
    let message = message.into();
    println!("  {}    {}", if condition { "ok" } else { "FAIL" }, message);
    results.push((condition, message));
}

fn approve(root: &Path) -> io::Result<PathBuf> {
    let source = fs::read_to_string(root.join(SOURCE))?;
    let pin = format!(
        "{:x}",
        Sha256::digest(source.replace("\r\n", "\n").as_bytes())
    );
    if pin != PIN {
        return Err(invalid(
            "talk boot original source changed; review its complete body before updating the pin",
        ));
    }
    root.join(SHELL).canonicalize().map_err(|_| {
        invalid("talk packaged shell is missing; build it with bentoo build --app talk")
    })
}

fn url(path: &Path) -> io::Result<String> {
    reqwest::Url::from_file_path(path.canonicalize()?)
        .map(|u| u.to_string())
        .map_err(|_| invalid("cannot form local shell URL"))
}

fn exceptions(page: &mut Page) -> Vec<String> {
    page.take_events()
        .into_iter()
        .filter(|event| event["method"] == "Runtime.exceptionThrown")
        .map(|event| event["params"]["exceptionDetails"].to_string())
        .collect()
}

/// HTTP(S) attempts that were actually refused, excluding fulfilled mock routes.
fn blocked(page: &mut Page) -> Vec<String> {
    let fulfilled = page.take_mock_log();
    page.take_events()
        .into_iter()
        .filter(|event| event["method"] == "Fetch.requestPaused")
        .filter_map(|event| event["params"]["request"]["url"].as_str().map(String::from))
        .filter(|u| {
            (u.starts_with("http://") || u.starts_with("https://")) && !fulfilled.contains(u)
        })
        .collect()
}

fn pump(page: &mut Page, ms: u64) -> io::Result<()> {
    let until = Instant::now() + std::time::Duration::from_millis(ms);
    while Instant::now() < until {
        page.evaluate("new Promise(r=>setTimeout(r,50))")?;
    }
    Ok(())
}

fn errors_text(page: &mut Page, errors: &mut Vec<String>) {
    errors.extend(exceptions(page));
    let sockets = page
        .evaluate("window.__nativeBlockedWebSockets ?? []")
        .unwrap_or(Value::Null);
    if let Some(list) = sockets.as_array() {
        for socket in list {
            errors.push(format!("websocket: {socket}"));
        }
    }
}

pub fn handles(command: &str) -> bool {
    command == "test-talk-boot-browser"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(invalid(format!("unexpected argument: {other}"))),
        }
    }
    let shell = approve(root)?;
    let browser = Browser::launch()?;
    let mut results = vec![];
    let mut errors = vec![];

    let mut page = browser.page()?;
    page.set_accept_dialogs(true);
    page.command("Page.enable", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1200,"height":800,"deviceScaleFactor":1,"mobile":false}),
    )?;
    page.set_mock_routes(vec![])?;
    page.command("Page.navigate", json!({"url":url(&shell)?}))?;
    page.wait(BOOT)?;

    let loader = page.evaluate("window.bento.loader")?;
    errors_text(&mut page, &mut errors);
    check(
        &mut results,
        loader["path"] == "inline" && errors.is_empty(),
        format!("boots from file:// on the loader's inline path with no page error (path {}; errors {errors:?})", loader["path"]),
    );
    let starter = page.evaluate("({format:window.bento.format,channels:window.bento.doc.channels.length,msgs:document.querySelectorAll('#tkList .tk-msg').length})")?;
    check(
        &mut results,
        starter["format"] == "bento/talk"
            && starter["channels"] == 1
            && starter["msgs"].as_u64().unwrap_or(0) > 0,
        format!("the starter talk is on screen ({starter})"),
    );

    let id = page.evaluate("window.bento.post('written before the save')")?;
    page.wait(&format!(
        "!!document.querySelector('#tkList .tk-msg[data-id={}]')",
        json!(id)
    ))?;
    let text = page.evaluate(&format!(
        "document.querySelector('#tkList .tk-msg[data-id={}] .tk-text')?.textContent",
        json!(id)
    ))?;
    check(
        &mut results,
        text == "written before the save",
        "a posted message is drawn",
    );

    let saved = page
        .evaluate("window.bento.serialize()")?
        .as_str()
        .ok_or_else(|| invalid("talk did not serialize"))?
        .to_string();
    let doc_id = page.evaluate("window.bento.doc.docId")?;
    pump(&mut page, 300)?;
    let attempts = blocked(&mut page);
    errors_text(&mut page, &mut errors);
    check(
        &mut results,
        attempts.is_empty(),
        format!(
            "the file:// open touched no network ({} attempts: {attempts:?})",
            attempts.len()
        ),
    );
    page.command("Page.close", json!({}))?;

    let mut reopened = browser.page()?;
    reopened.set_accept_dialogs(true);
    reopened.command("Page.enable", json!({}))?;
    reopened.command("Runtime.enable", json!({}))?;
    reopened.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1200,"height":800,"deviceScaleFactor":1,"mobile":false}),
    )?;
    reopened.set_mock_routes(vec![
        (
            SAVED.into(),
            200,
            "text/html; charset=utf-8".into(),
            saved.into_bytes(),
        ),
        (
            "http://saved.talk.test/favicon.ico".into(),
            204,
            "image/x-icon".into(),
            vec![],
        ),
    ])?;
    reopened.command("Page.navigate", json!({"url":SAVED}))?;
    reopened.wait(BOOT)?;
    let same = reopened.evaluate(
        "({id:window.bento.doc.docId,last:[...document.querySelectorAll('#tkList .tk-msg .tk-text')].at(-1)?.textContent})",
    )?;
    check(
        &mut results,
        same["id"] == doc_id && same["last"] == "written before the save",
        "the saved file opens as the same talk, with the message in it",
    );
    pump(&mut reopened, 400)?;
    let attempts = blocked(&mut reopened);
    errors_text(&mut reopened, &mut errors);
    check(
        &mut results,
        attempts.is_empty() && errors.is_empty(),
        format!(
            "and a never-live saved talk stays off the network when reopened ({} attempts: {attempts:?}; errors {errors:?})",
            attempts.len()
        ),
    );
    reopened.command("Page.close", json!({}))?;

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let total = results.len();
    if machine {
        println!(
            "{}",
            json!({"command":"test-talk-boot-browser","passed":passed,"checks":total,"failures":total-passed})
        );
    }
    println!("\n{passed}/{total} checks passed");
    if passed != total {
        return Err(invalid(format!("{} checks failed", total - passed)));
    }
    Ok(())
}
