// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native counterpart of the eight-app packaged offline startup rig.
//! Each shell boots under a Rust-driven Chromium with its own single WASM
//! module and no HTTP traffic; no Playwright, Node or JS host process runs.
use crate::browser::{Browser, Page};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path};

const SOURCE: &str = "scripts/test-rust-suite-browser.mjs";
const PIN: &str = "16b137b076cd77c7da533f4c873c4e720b2b3f7fa5ab9db3f1ec5b1206845686";
const APPS: [&str; 8] = [
    "slides", "spaces", "dash", "type", "draw", "form", "talk", "mail",
];
const PROBE: &str = r#"window.__compiledBentooModules=0;window.__compiledBentooBytes=[];
WebAssembly.Module=new Proxy(WebAssembly.Module,{construct(target,args){
  window.__compiledBentooModules++;window.__compiledBentooBytes.push(args[0].byteLength);
  return Reflect.construct(target,args);
}});"#;
const SPLASH_GONE: &str = "(()=>{const s=document.getElementById('bento-splash');return !s||s.hidden||getComputedStyle(s).display==='none'})()";
const STATE: &str = "({runtime:window.bentoo.runtime,locale:window.bentoo.i18n?.locale(),modules:window.__compiledBentooModules,bytes:window.__compiledBentooBytes,alias:window.bentoo===window.bento})";

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}

fn check(results: &mut Vec<(bool, String)>, condition: bool, message: impl Into<String>) {
    let message = message.into();
    println!("  {}    {}", if condition { "ok" } else { "FAIL" }, message);
    results.push((condition, message));
}

fn eq(
    results: &mut Vec<(bool, String)>,
    got: impl Into<Value>,
    want: impl Into<Value>,
    message: impl Into<String>,
) {
    let got = got.into();
    let want = want.into();
    let message = message.into();
    let ok = got == want;
    let note = if ok {
        message
    } else {
        format!("{message} (got {got}, want {want})")
    };
    check(results, ok, note);
}

fn approve(root: &Path) -> io::Result<()> {
    let source = fs::read_to_string(root.join(SOURCE))?;
    let pin = format!(
        "{:x}",
        Sha256::digest(source.replace("\r\n", "\n").as_bytes())
    );
    if pin != PIN {
        return Err(invalid(
            "rust suite original source changed; review its complete body before updating the pin",
        ));
    }
    Ok(())
}

fn constant(source: &str, name: &str) -> io::Result<String> {
    source
        .split_once(&format!("export const {name} = '"))
        .and_then(|(_, rest)| rest.split_once('\''))
        .map(|(value, _)| value.to_string())
        .ok_or_else(|| invalid(format!("missing runtime constant {name}")))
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

pub fn handles(command: &str) -> bool {
    command == "test-rust-suite-browser"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(invalid(format!("unexpected argument: {other}"))),
        }
    }
    approve(root)?;
    let browser = Browser::launch()?;
    let mut results = vec![];

    for app in APPS {
        let shell = root
            .join(format!("{app}/dist-single/bentoo_{app}.bento.html"))
            .canonicalize()
            .map_err(|_| {
                invalid(format!(
                    "{app} packaged shell is missing; build it with bentoo build --app {app}"
                ))
            })?;
        let constants =
            fs::read_to_string(root.join(format!("{app}/src/runtime-bytes.generated.ts")))?;
        let sha = constant(&constants, "WASM_SHA256")?;
        let base64 = constant(&constants, "WASM_BASE64")?;
        let wasm_bytes = STANDARD
            .decode(&base64)
            .map_err(|_| invalid(format!("{app} WASM_BASE64 is not base64")))?
            .len();

        let mut page = browser.page()?;
        page.set_accept_dialogs(true);
        page.command("Page.enable", json!({}))?;
        page.command("Runtime.enable", json!({}))?;
        page.command("Emulation.setLocaleOverride", json!({"locale":"zh-CN"}))?;
        page.command(
            "Emulation.setDeviceMetricsOverride",
            json!({"width":1440,"height":1000,"deviceScaleFactor":1,"mobile":false}),
        )?;
        page.command(
            "Page.addScriptToEvaluateOnNewDocument",
            json!({"source":PROBE}),
        )?;
        page.set_mock_routes(vec![])?;
        page.command("Page.navigate", json!({"url":url(&shell)?}))?;
        let until = std::time::Instant::now() + std::time::Duration::from_secs(20);
        // Reading window.bentoo installs the runtime getter on window.bento.
        while page.evaluate("!!window.bentoo?.runtime")? != true {
            if std::time::Instant::now() >= until {
                let state = page.evaluate("({url:location.href,ready:document.readyState,bento:!!window.bento,bentooAlias:!!window.bentoo,runtime:!!window.bentoo?.runtime,title:document.title,text:document.body?.innerText?.slice(0,200)})")?;
                return Err(invalid(format!(
                    "{app} runtime boot timed out: {state}; errors: {:?}",
                    exceptions(&mut page)
                )));
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        page.wait(SPLASH_GONE)?;
        let state = page.evaluate(STATE)?;
        let errors = exceptions(&mut page);
        let log = page.take_mock_log();
        let paused = page
            .take_events()
            .into_iter()
            .filter(|event| event["method"] == "Fetch.requestPaused")
            .filter_map(|event| event["params"]["request"]["url"].as_str().map(String::from))
            .filter(|u| (u.starts_with("http://") || u.starts_with("https://")) && !log.contains(u))
            .collect::<Vec<_>>();

        eq(
            &mut results,
            state["runtime"]["app"].clone(),
            app,
            format!("bentoo/{app}: runtime app"),
        );
        eq(
            &mut results,
            state["runtime"]["name"].clone(),
            format!("bentoo/{app}/runtime"),
            format!("bentoo/{app}: runtime name"),
        );
        eq(
            &mut results,
            state["runtime"]["wasmSha256"].clone(),
            sha,
            format!("bentoo/{app}: embeds its current app-specific module"),
        );
        eq(
            &mut results,
            state["runtime"]["backend"].clone(),
            "rust-wasm",
            format!("bentoo/{app}: Rust WASM backend"),
        );
        eq(
            &mut results,
            state["modules"].clone(),
            1,
            format!("bentoo/{app}: compiles exactly one module"),
        );
        eq(
            &mut results,
            state["bytes"].clone(),
            json!([wasm_bytes]),
            format!("bentoo/{app}: own module byte length"),
        );
        eq(
            &mut results,
            state["alias"].clone(),
            true,
            format!("bentoo/{app}: bentoo and bento share one API"),
        );
        if state["locale"].is_string() {
            eq(
                &mut results,
                state["locale"].clone(),
                "en",
                format!("bentoo/{app}: starts in English"),
            );
        }
        check(
            &mut results,
            paused.is_empty(),
            format!("bentoo/{app}: no HTTP or WASM fetch ({paused:?})"),
        );
        check(
            &mut results,
            errors.is_empty(),
            format!("bentoo/{app}: no uncaught page errors ({errors:?})"),
        );
        page.command("Page.close", json!({}))?;
    }

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let total = results.len();
    if machine {
        println!(
            "{}",
            json!({"command":"test-rust-suite-browser","passed":passed,"checks":total,"failures":total-passed})
        );
    }
    println!("\n{passed}/{total} checks passed");
    if passed != total {
        return Err(invalid(format!("{} checks failed", total - passed)));
    }
    Ok(())
}
