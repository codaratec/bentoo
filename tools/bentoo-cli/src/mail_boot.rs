// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native counterpart of bento/mail's hostile-message boot check.
//! Pinned MIME/hostile oracles and real CDP frame/screenshot probes drive the
//! packaged shell; no Playwright, Node or JavaScript host process runs.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use std::{
    fs, io,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

const SOURCE: &str = "scripts/test-mail-boot-browser.mjs";
const PIN: &str = "789c50456bcae242164568d27189605c5c91f898f636224040c844d13358fd11";
const SHELL: &str = "mail/dist-single/bentoo_mail.bento.html";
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
    if crate::mail_oracle::pin(&source) != PIN {
        return Err(invalid(
            "mail boot original source changed; review its complete body before updating the pin",
        ));
    }
    root.join(SHELL).canonicalize().map_err(|_| {
        invalid("mail packaged shell is missing; build it with bentoo build --app mail")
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
    let until = Instant::now() + Duration::from_millis(ms);
    while Instant::now() < until {
        page.evaluate("new Promise(r=>setTimeout(r,50))")?;
    }
    Ok(())
}

fn click(page: &mut Page, selector: &str) -> io::Result<()> {
    let point = page.evaluate(&format!(
        "(()=>{{const e=document.querySelector({});if(!e)return null;const r=e.getBoundingClientRect();return {{x:r.x+r.width/2,y:r.y+r.height/2}}}})()",
        json!(selector)
    ))?;
    let (Some(x), Some(y)) = (point["x"].as_f64(), point["y"].as_f64()) else {
        return Err(invalid(format!("missing element: {selector}")));
    };
    for kind in ["mouseMoved", "mousePressed", "mouseReleased"] {
        page.command(
            "Input.dispatchMouseEvent",
            json!({"type":kind,"x":x,"y":y,"modifiers":0,
                "button":if kind == "mouseMoved" { "none" } else { "left" },
                "buttons":if kind == "mousePressed" { 1 } else { 0 },
                "clickCount":1,"pointerType":"mouse"}),
        )?;
    }
    Ok(())
}

fn frame_eval(browser: &Browser, expression: &str) -> io::Result<Value> {
    browser.attach_frame("about:srcdoc")?.evaluate(expression)
}

fn wait_frame(browser: &Browser, expression: &str) -> io::Result<()> {
    let until = Instant::now() + Duration::from_secs(10);
    loop {
        match browser
            .attach_frame("about:srcdoc")
            .and_then(|mut frame| frame.evaluate(expression))
        {
            Ok(value) if value == true => return Ok(()),
            Ok(_) => {}
            Err(error)
                if error
                    .to_string()
                    .contains("expected sandboxed iframe target")
                    || error
                        .to_string()
                        .contains("Execution context was destroyed") =>
            {
                // The opaque message frame is still loading.
            }
            Err(error) => return Err(error),
        }
        if Instant::now() >= until {
            return Err(invalid(format!(
                "message frame condition timed out: {expression}"
            )));
        }
        thread::sleep(Duration::from_millis(50));
    }
}

pub fn handles(command: &str) -> bool {
    command == "test-mail-boot-browser"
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
    let oracle = crate::mail_oracle::reference_oracle(root)?;
    let hostile = crate::mail_oracle::hostile_raw(root)?;
    let browser = Browser::launch()?;
    let mut results = vec![];

    let mut page = browser.page()?;
    page.set_accept_dialogs(true);
    page.command("Page.enable", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1280,"height":900,"deviceScaleFactor":1,"mobile":false}),
    )?;
    page.command(
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source":oracle}),
    )?;
    page.set_mock_routes(vec![])?;
    page.command("Page.navigate", json!({"url":url(&shell)?}))?;
    page.wait(BOOT)?;

    page.evaluate(&format!(
        r#"(()=>{{const d=JSON.parse(window.bento.serialize());
          for(const f of d.folders)f.messages=[];
          const raw={};
          d.folders.find(f=>f.role==='inbox').messages.push({{id:'m-hostile',raw,sum:window.__mailRef.summarize(raw),flags:{{}},labels:[],added:1}});
          window.bento.loadDoc(JSON.stringify(d));return true;}})()"#,
        json!(hostile)
    ))?;
    check(
        &mut results,
        page.evaluate("document.querySelectorAll('.mv-row').length")? == 1,
        "the app starts and lists the message",
    );
    click(&mut page, ".mv-row")?;
    wait_frame(
        &browser,
        "document.body.innerText.includes('Visible text of the message.')",
    )?;
    let sandbox =
        page.evaluate("document.querySelector('iframe.m-frame').getAttribute('sandbox')")?;
    check(
        &mut results,
        sandbox == "",
        format!("the message frame's sandbox is empty ({sandbox})"),
    );
    let hrefs = frame_eval(
        &browser,
        "[document.querySelectorAll('[href]').length,document.querySelectorAll('a[data-link]').length]",
    )?;
    check(
        &mut results,
        hrefs == json!([0, 2]),
        format!("no link in it has an href, and its two links are numbered instead ({hrefs})"),
    );

    let clip = page.evaluate("(()=>{const r=document.querySelector('iframe.m-frame').getBoundingClientRect();return {x:r.x,y:r.y,width:r.width,height:r.height,scale:1}})()")?;
    let shot = page.command(
        "Page.captureScreenshot",
        json!({"format":"png","clip":clip,"captureBeyondViewport":false}),
    )?;
    let png = shot["data"]
        .as_str()
        .ok_or_else(|| invalid("screenshot returned no PNG data"))?;
    let green = crate::mail_oracle::green_pixels(&mut page, png)?;
    let green_count = green.as_u64().unwrap_or(0);
    check(
        &mut results,
        green_count > 8000,
        format!("the message is really on screen ({green_count} pixels of its green block)"),
    );
    pump(&mut page, 300)?;
    let requests = blocked(&mut page);
    let sockets = page.evaluate("window.__nativeBlockedWebSockets ?? []")?;
    let errors = exceptions(&mut page);
    let pwned = page.evaluate("typeof window.PWNED")?;
    check(
        &mut results,
        requests.is_empty() && sockets == json!([]),
        format!(
            "and nothing was requested ({}: {requests:?}, websockets {sockets})",
            requests.len()
        ),
    );
    check(
        &mut results,
        errors.is_empty() && pwned == "undefined",
        format!("nothing in it ran, and no page error (errors {errors:?}, PWNED {pwned})"),
    );
    page.command("Page.close", json!({}))?;

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let total = results.len();
    if machine {
        println!(
            "{}",
            json!({"command":"test-mail-boot-browser","passed":passed,"checks":total,"failures":total-passed})
        );
    }
    println!("\n{passed}/{total} checks passed");
    if passed != total {
        return Err(invalid(format!("{} checks failed", total - passed)));
    }
    Ok(())
}
