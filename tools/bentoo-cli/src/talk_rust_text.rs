// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native counterpart of bento/talk's Rust text-runtime browser check.
//! Trusted CDP keyboard input, WebAssembly dispatch instrumentation and a
//! saved-file reopen drive the packaged talk shell; no Node or Playwright runs.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::Path,
    thread,
    time::{Duration, Instant},
};

const SOURCE: &str = "scripts/test-talk-rust-text-browser.mjs";
const PIN: &str = "5ecd064de0508815ac37be10b40603cb3c8962131d94f4ed50897f049082e094";
const SHELL: &str = "talk/dist-single/bentoo_talk.bento.html";
const PROBE: &str = r#"window.__textModules=[];window.__textOps=[];window.__textInputs=[];window.__failText='';
WebAssembly.Module=new Proxy(WebAssembly.Module,{construct(T,args){window.__textModules.push(args[0].byteLength);return Reflect.construct(T,args)}});
WebAssembly.Instance=new Proxy(WebAssembly.Instance,{construct(T,args){
  const instance=Reflect.construct(T,args),original=instance.exports,wrapped={...original};
  wrapped.bentoo_dispatch=(pointer,length)=>{
    const request=JSON.parse(new TextDecoder().decode(new Uint8Array(original.memory.buffer,pointer,length)));
    const result=original.bentoo_dispatch(pointer,length);
    if(request.op?.startsWith('talk.text.')){
      window.__textOps.push(request.op);window.__textInputs.push(JSON.stringify(request));
      if(window.__failText===request.op){
        window.__failText='';const size=original.bentoo_result_len(),bytes=new Uint8Array(original.memory.buffer,result,size);
        const invalid=new TextEncoder().encode('{"ok":false}');
        if(size>=invalid.length){bytes.fill(32);bytes.set(invalid)}
      }
    }
    return result;
  };
  return {exports:wrapped};
}});"#;

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}

fn pin(content: &str) -> String {
    format!(
        "{:x}",
        Sha256::digest(content.replace("\r\n", "\n").as_bytes())
    )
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

fn url(path: &Path) -> io::Result<String> {
    reqwest::Url::from_file_path(path.canonicalize()?)
        .map(|u| u.to_string())
        .map_err(|_| invalid("cannot form local shell URL"))
}

fn pump(page: &mut Page, ms: u64) -> io::Result<()> {
    let until = Instant::now() + Duration::from_millis(ms);
    while Instant::now() < until {
        page.evaluate("new Promise(r=>setTimeout(r,50))")?;
    }
    Ok(())
}

fn wait(page: &mut Page, expression: &str) -> io::Result<()> {
    let until = Instant::now() + Duration::from_secs(10);
    loop {
        if page.evaluate(expression)? == true {
            return Ok(());
        }
        if Instant::now() >= until {
            return Err(invalid(format!(
                "browser condition timed out: {expression}"
            )));
        }
        thread::sleep(Duration::from_millis(50));
    }
}

fn focus(page: &mut Page, selector: &str) -> io::Result<()> {
    let ok = page.evaluate(&format!(
        "(()=>{{const e=document.querySelector({});if(!e)return false;e.focus();return true}})()",
        json!(selector)
    ))?;
    if ok != true {
        return Err(invalid(format!("missing input: {selector}")));
    }
    Ok(())
}

fn fill(page: &mut Page, selector: &str, value: &str) -> io::Result<()> {
    let encoded = serde_json::to_string(value).map_err(invalid)?;
    let ok = page.evaluate(&format!(
        "(()=>{{const e=document.querySelector({selector});if(!e)return false;e.focus();e.value={encoded};e.dispatchEvent(new Event('input',{{bubbles:true}}));return true}})()",
        selector = json!(selector)
    ))?;
    if ok != true {
        return Err(invalid(format!("missing input: {selector}")));
    }
    Ok(())
}

fn press(page: &mut Page, name: &str, code: &str, vk: i32) -> io::Result<()> {
    for kind in ["rawKeyDown", "keyUp"] {
        page.command(
            "Input.dispatchKeyEvent",
            json!({"type":kind,"key":name,"code":code,"windowsVirtualKeyCode":vk,"nativeVirtualKeyCode":vk,"modifiers":0}),
        )?;
    }
    Ok(())
}

fn type_text(page: &mut Page, text: &str) -> io::Result<()> {
    for ch in text.chars() {
        for kind in ["keyDown", "keyUp"] {
            let value = if kind == "keyDown" {
                ch.to_string()
            } else {
                String::new()
            };
            page.command(
                "Input.dispatchKeyEvent",
                json!({"type":kind,"key":ch.to_string(),"text":value,"unmodifiedText":value}),
            )?;
        }
    }
    Ok(())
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

fn errors(page: &mut Page) -> Vec<String> {
    page.take_events()
        .into_iter()
        .filter(|event| event["method"] == "Runtime.exceptionThrown")
        .map(|event| event["params"]["exceptionDetails"].to_string())
        .collect()
}

pub fn handles(command: &str) -> bool {
    command == "test-talk-rust-text-browser"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(invalid(format!("unexpected argument: {other}"))),
        }
    }
    let source = fs::read_to_string(root.join(SOURCE))?;
    if pin(&source) != PIN {
        return Err(invalid(
            "talk Rust text original source changed; review its complete body before updating the pin",
        ));
    }
    let shell = url(&root.join(SHELL))?;
    let browser = Browser::launch()?;
    let mut results = vec![];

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
    page.command("Page.navigate", json!({"url":shell}))?;
    wait(&mut page, "!!window.bentoo?.textRuntime")?;
    let initial = page.evaluate(
        "({id:window.bentoo.doc.docId,locale:window.bentoo.i18n.locale(),runtime:window.bentoo.runtime,stats:window.bentoo.textRuntime(),modules:window.__textModules})",
    )?;
    eq(
        &mut results,
        initial["locale"].clone(),
        "en",
        "English is default even in a Chinese browser",
    );
    eq(
        &mut results,
        initial["runtime"]["backend"].clone(),
        "rust-wasm",
        "message parser is in the own Rust module",
    );
    check(
        &mut results,
        initial["runtime"]["features"]
            .as_array()
            .is_some_and(|f| f.contains(&json!("message-text"))),
        "message-text feature is declared",
    );
    eq(
        &mut results,
        initial["modules"].as_array().map(Vec::len),
        Some(1),
        "one own WASM module",
    );
    check(
        &mut results,
        initial["stats"]["compatibilityCalls"] == 0
            && initial["stats"]["rustCalls"].as_u64().unwrap_or(0) > 0,
        "starter messages already execute Rust",
    );
    page.evaluate(
        r#"(()=>{
          const d=JSON.parse(JSON.stringify(window.bentoo.doc));delete d.collab;
          d.channels=[{id:'c-general',name:'general',messages:[
            {id:'ann-root',by:'author-ann',name:'Ann Lee',at:1,text:'reference root'},
            {id:'file-only',by:'author-ann',name:'Ann Lee',at:2,text:'',files:[{key:'ref',name:'report-needle.pdf',mime:'application/pdf',size:1}]},
          ]}];
          d.assets={secret:'POOL_BYTES_MUST_STAY_OUT_OF_TEXT_REQUESTS'};
          window.bentoo.loadDoc(d);
        })()"#,
    )?;
    let display_dates = |page: &mut Page| -> io::Result<Value> {
        page.evaluate("[document.querySelector('.tk-day')?.textContent,document.querySelector('#tkList time')?.textContent,document.querySelector('#tkList time')?.title]")
    };
    let expected_dates = |page: &mut Page, code: &str| -> io::Result<Value> {
        page.evaluate(&format!(
            "(()=>{{const d=new Date(1);return[d.toLocaleDateString({0},{{weekday:'short',day:'numeric',month:'short',year:'numeric'}}),d.toLocaleTimeString({0},{{hour:'2-digit',minute:'2-digit'}}),d.toLocaleString({0})]}})()",
            json!(code)
        ))
    };
    eq(
        &mut results,
        display_dates(&mut page)?,
        expected_dates(&mut page, "en")?,
        "English date formatting",
    );
    let before_locale = page.evaluate("JSON.stringify(window.bentoo.doc)")?;
    page.evaluate("window.bentoo.i18n.setLocale('de')")?;
    eq(
        &mut results,
        display_dates(&mut page)?,
        expected_dates(&mut page, "de")?,
        "German date formatting after live locale switch",
    );
    page.evaluate("window.bentoo.i18n.setLocale('x-pseudo')")?;
    eq(
        &mut results,
        display_dates(&mut page)?,
        expected_dates(&mut page, "en")?,
        "unknown pseudo locale falls back to English dates",
    );
    page.evaluate("window.bentoo.i18n.setLocale('en')")?;
    eq(
        &mut results,
        page.evaluate("JSON.stringify(window.bentoo.doc)")?,
        before_locale,
        "date locale changes neither document nor identity",
    );

    let text = "native **bold** and *italic* ~~strike~~ `code` https://example.test/a_(b). <img src=x onerror=window.__pwned=1>";
    fill(&mut page, "#tkInput", text)?;
    press(&mut page, "Enter", "Enter", 13)?;
    wait(&mut page, "!!document.querySelector('.bkd-card input')")?;
    fill(&mut page, ".bkd-card input", "WASM Author")?;
    press(&mut page, "Enter", "Enter", 13)?;
    wait(
        &mut page,
        &format!(
            "window.bentoo.doc.channels[0].messages.at(-1)?.text==={}",
            json!(text)
        ),
    )?;
    let posted = page
        .evaluate("window.bentoo.doc.channels[0].messages.at(-1).id")?
        .as_str()
        .ok_or_else(|| invalid("posted message has no id"))?
        .to_string();
    let row = format!("#tkList .tk-msg[data-id=\"{posted}\"]");
    eq(
        &mut results,
        page.evaluate(&format!(
            "document.querySelector({})?.textContent",
            json!(format!("{row} strong"))
        ))?,
        "bold",
        "native bold tree is rendered as a real strong node",
    );
    eq(
        &mut results,
        page.evaluate(&format!(
            "document.querySelector({})?.textContent",
            json!(format!("{row} em"))
        ))?,
        "italic",
        "native italic tree is rendered",
    );
    eq(
        &mut results,
        page.evaluate(&format!(
            "document.querySelector({})?.textContent",
            json!(format!("{row} code"))
        ))?,
        "code",
        "native inline code is rendered",
    );
    eq(
        &mut results,
        page.evaluate(&format!(
            "document.querySelector({})?.getAttribute('href')",
            json!(format!("{row} a"))
        ))?,
        "https://example.test/a_(b)",
        "native URL punctuation and balanced parentheses survive",
    );
    check(
        &mut results,
        page.evaluate(&format!(
            "document.querySelectorAll({}).length",
            json!(format!("{row} img"))
        ))? == 0
            && page.evaluate("window.__pwned===undefined")? == true,
        "hostile message text stays text",
    );

    fill(&mut page, "#tkSearch", "report-needle")?;
    wait(&mut page, "!!document.querySelector('.tk-hit')")?;
    eq(
        &mut results,
        page.evaluate("document.querySelectorAll('.tk-hit').length")?,
        1,
        "native search includes attachment file names",
    );
    fill(&mut page, "#tkSearch", "native bold")?;
    pump(&mut page, 100)?;
    eq(
        &mut results,
        page.evaluate("document.querySelectorAll('.tk-hit').length")?,
        1,
        "native all-word search finds rendered message",
    );
    let before_failure = page.evaluate("window.bentoo.textRuntime()")?;
    page.evaluate("window.__failText='talk.text.search'")?;
    fill(&mut page, "#tkSearch", "native")?;
    pump(&mut page, 150)?;
    eq(
        &mut results,
        page.evaluate("document.querySelectorAll('.tk-hit').length")?,
        1,
        "a lost native reply recovers the same complete search result",
    );
    let failed = page.evaluate("window.bentoo.textRuntime()")?;
    eq(
        &mut results,
        failed["compatibilityCalls"].clone(),
        before_failure["compatibilityCalls"].as_u64().unwrap_or(0) + 1,
        "the fault really exercised compatibility",
    );
    fill(&mut page, "#tkSearch", "native bold")?;
    pump(&mut page, 150)?;
    let resumed = page.evaluate("window.bentoo.textRuntime()")?;
    check(
        &mut results,
        resumed["rustCalls"].as_u64().unwrap_or(0) > failed["rustCalls"].as_u64().unwrap_or(0)
            && resumed["lastBackend"] == "rust-wasm",
        "next search resumes the Rust engine",
    );
    press(&mut page, "Escape", "Escape", 27)?;

    focus(&mut page, "#tkInput")?;
    type_text(&mut page, "hey @Ann")?;
    wait(
        &mut page,
        "!!document.querySelector('#tkComposer .tk-mentions')",
    )?;
    press(&mut page, "Tab", "Tab", 9)?;
    type_text(&mut page, "look")?;
    press(&mut page, "Enter", "Enter", 13)?;
    wait(
        &mut page,
        "window.bentoo.doc.channels[0].messages.at(-1)?.text==='hey @Ann Lee look'",
    )?;
    let mention = page.evaluate(
        r#"(()=>{const m=window.bentoo.doc.channels[0].messages.at(-1);return{ids:m.mentions,runs:[...document.querySelectorAll('#tkList .tk-msg[data-id="'+m.id+'"] .tk-at')].map(n=>n.textContent)}})()"#,
    )?;
    check(
        &mut results,
        mention["ids"] == json!(["author-ann"]) && mention["runs"] == json!(["@Ann Lee"]),
        "trusted mention selection stores native matched ids and draws the exact name",
    );
    page.evaluate(&format!(
        "window.bentoo.edit({},'edited **native**')",
        json!(posted)
    ))?;
    fill(&mut page, "#tkSearch", "edited native")?;
    pump(&mut page, 150)?;
    eq(
        &mut results,
        page.evaluate("document.querySelectorAll('.tk-hit').length")?,
        1,
        "editing invalidates the searchable projection",
    );

    let state = page.evaluate(
        "({id:window.bentoo.doc.docId,ops:window.__textOps,inputs:window.__textInputs,stats:window.bentoo.textRuntime()})",
    )?;
    for op in [
        "parse",
        "plain",
        "people",
        "splitMentions",
        "mentionIds",
        "search",
    ] {
        check(
            &mut results,
            state["ops"]
                .as_array()
                .is_some_and(|ops| ops.contains(&json!(format!("talk.text.{op}")))),
            format!("{op} uses actual owned-buffer dispatch in the UI"),
        );
    }
    check(
        &mut results,
        !state["inputs"].as_array().is_some_and(|inputs| {
            inputs.iter().any(|s| {
                s.as_str()
                    .is_some_and(|s| s.contains("POOL_BYTES_MUST_STAY_OUT"))
            })
        }),
        "text RPC excludes the file pool",
    );
    eq(
        &mut results,
        state["id"].clone(),
        initial["id"].clone(),
        "editing preserves document identity",
    );

    let saved = page
        .evaluate("window.bentoo.serialize()")?
        .as_str()
        .ok_or_else(|| invalid("serialize returned no text"))?
        .to_string();
    let path = std::env::temp_dir().join(format!(
        "bentoo-talk-rust-text-{}-{}.bento.html",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(invalid)?
            .as_nanos()
    ));
    fs::write(&path, &saved)?;
    press(&mut page, "Escape", "Escape", 27)?;
    let saved_url = url(&path)?;
    page.command("Page.navigate", json!({"url":saved_url}))?;
    wait(&mut page, "!!window.bentoo?.textRuntime")?;
    check(
        &mut results,
        page.evaluate(&format!(
            "window.bentoo.doc.docId==={}",
            json!(initial["id"])
        ))? == true,
        "saved file reopens with the same identity",
    );
    fill(&mut page, "#tkSearch", "edited native")?;
    pump(&mut page, 150)?;
    eq(
        &mut results,
        page.evaluate("document.querySelectorAll('.tk-hit').length")?,
        1,
        "offline reopened file searches through Rust",
    );
    let reopened = page.evaluate(
        "({modules:window.__textModules.length,stats:window.bentoo.textRuntime(),locale:window.bentoo.i18n.locale()})",
    )?;
    check(
        &mut results,
        reopened["modules"] == 1 && reopened["stats"]["compatibilityCalls"] == 0,
        "reopened ordinary messages need no fallback or extra module",
    );
    eq(
        &mut results,
        reopened["locale"].clone(),
        "en",
        "English selection persists across reopening",
    );
    pump(&mut page, 100)?;
    let network = blocked(&mut page);
    let sockets = page.evaluate("window.__nativeBlockedWebSockets ?? []")?;
    let page_errors = errors(&mut page);
    eq(
        &mut results,
        (network.is_empty() && sockets == json!([]) && page_errors.is_empty()).to_string(),
        "true",
        format!("no network, WebSocket or page errors ({network:?}, {sockets}, {page_errors:?})"),
    );
    let _ = fs::remove_file(&path);
    page.command("Page.close", json!({}))?;

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let total = results.len();
    if machine {
        println!(
            "{}",
            json!({"command":"test-talk-rust-text-browser","passed":passed,"checks":total,"failures":total-passed})
        );
    }
    println!("\n{passed}/{total} checks passed");
    if passed != total {
        return Err(invalid(format!("{} checks failed", total - passed)));
    }
    Ok(())
}
