// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native counterpart of the packaged mail Rust-search browser rig.
//! Pinned TypeScript reference oracles compute the expectations while the
//! real mail shell's Rust WASM search is driven over Chrome DevTools Protocol.
use crate::browser::{Browser, Page};
use regex::Regex;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

const SOURCE: &str = "scripts/test-mail-rust-search-browser.mjs";
const PIN: &str = "9acd671492e8fc5c686838dbce307b83685f8eca85251a244b4af6d3e3dc0568";
const SHELL: &str = "mail/dist-single/bentoo_mail.bento.html";
const ORACLES: [(&str, &str); 3] = [
    (
        "mail/src/mime-reference.ts",
        "ced6f05c86571c6bae55aed01878c93cb88e923601adb3ac7a896d882f030441",
    ),
    (
        "mail/src/search-reference.ts",
        "47ba5e14578ebde76ab56c2f095455d3503ae34c8605bcc55d5c393de5fd79e9",
    ),
    (
        "mail/src/thread.ts",
        "0a920a28d6f8671a64671cfb5b60f62c7bab44e9eb6206d67aab592b177ba051",
    ),
];
const PROBE: &str = r#"window.__searchProof={modules:0,completed:{},maxBytes:0,badProjection:false};
WebAssembly.Module=new Proxy(WebAssembly.Module,{construct(target,args){window.__searchProof.modules++;return Reflect.construct(target,args)}});
WebAssembly.Instance=new Proxy(WebAssembly.Instance,{construct(target,args){
  const instance=Reflect.construct(target,args),exports={...instance.exports},dispatch=exports.bentoo_dispatch;
  if(dispatch)exports.bentoo_dispatch=(ptr,length)=>{
    const decoder=new TextDecoder(),request=JSON.parse(decoder.decode(new Uint8Array(exports.memory.buffer,ptr,length)));
    const out=dispatch(ptr,length);
    if(request.op.startsWith('mail.search.')){
      const proof=window.__searchProof,reply=JSON.parse(decoder.decode(new Uint8Array(exports.memory.buffer,out,exports.bentoo_result_len())));
      proof.maxBytes=Math.max(proof.maxBytes,length);
      if(Object.hasOwn(reply,'result'))proof.completed[request.op]=(proof.completed[request.op]||0)+1;
      for(const group of request.groups??[])for(const message of group)if(Object.hasOwn(message,'raw')||Object.hasOwn(message,'attachments')||Object.hasOwn(message,'pools'))proof.badProjection=true;
    }
    return out;
  };
  return new Proxy(instance,{get(target,key){return key==='exports'?exports:Reflect.get(target,key,target)}});
}});"#;
const FIXTURES: &str = r#"(()=>{
  const make=(id,subject,body,html=false,flags={})=>{
    const raw=[...new TextEncoder().encode([
      'From: Ana <ana@example.test>','To: ben@example.test',`Subject: ${subject}`,
      `Message-ID: <${id}@search.test>`,'Date: Sun, 08 Mar 2026 06:30:00 +0000',
      'MIME-Version: 1.0',`Content-Type: text/${html?'html':'plain'}; charset=utf-8`,'',body
    ].join('\r\n'))].map(b=>String.fromCharCode(b)).join('');
    return {id,raw,sum:{...window.__oracle.summarize(raw),snippet:'Ordinary preview'},flags,labels:[],added:1};
  };
  return {
    inbox:[make('orchid','Inbox board','padding '.repeat(80)+'HiddenOrchid'),
      make('newsletter','Newsletter','other body',false,{seen:true}),
      make('unicode','ΣΟΣ İSTANBUL','<p>東京😀</p><script>NeverExecute()</script>',true)],
    trash:[make('deleted','HiddenOrchid deleted','trash')],
    spam:[make('junk','HiddenOrchid junk','spam')],
  };
})()"#;
const QUERIES: [&str; 7] = [
    "HiddenOrchid",
    "in:anywhere HiddenOrchid",
    "is:unread -newsletter",
    "subject:\"ΣΟΣ\"",
    "from:ana after:2026-03-08 before:2026-03-09",
    "has:attachment",
    "東京😀",
];

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}

fn pin(source: &str) -> String {
    format!(
        "{:x}",
        Sha256::digest(source.replace("\r\n", "\n").as_bytes())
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

fn oracle(root: &Path) -> io::Result<String> {
    let imports =
        Regex::new(r##"(?m)^import\b[\s\S]*?from\s*['"][^'"]+['"];?\s*"##).map_err(invalid)?;
    let mut parts = vec!["(()=>{const invokeRuntime=()=>({ok:false});".to_string()];
    for (relative, want) in ORACLES {
        let source = fs::read_to_string(root.join(relative))?;
        if pin(&source) != want {
            return Err(invalid(format!(
                "mail search oracle {relative} changed; review its body before updating the pin"
            )));
        }
        let stripped = crate::webext_id::strip::erase(&source, relative)?;
        let cleaned = imports.replace_all(&stripped, "");
        let cleaned = cleaned
            .lines()
            .filter(|line| !line.starts_with("export type ") && !line.starts_with("export {"))
            .map(|line| line.replacen("export ", "", 1))
            .collect::<Vec<_>>()
            .join("\n");
        parts.push(cleaned);
    }
    parts.push(
        "window.__oracle={summarize,parseMessage,buildThreads,parseQuery,matches,bodyText}})();"
            .to_string(),
    );
    Ok(parts.join("\n"))
}

fn approve(root: &Path) -> io::Result<PathBuf> {
    let source = fs::read_to_string(root.join(SOURCE))?;
    if pin(&source) != PIN {
        return Err(invalid(
            "mail rust search original source changed; review its complete body before updating the pin",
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

fn wait_ready(page: &mut Page, expression: &str, seconds: u64) -> io::Result<()> {
    let until = Instant::now() + Duration::from_secs(seconds);
    while page.evaluate(expression)? != true {
        if Instant::now() >= until {
            return Err(invalid(format!(
                "browser condition timed out: {expression}"
            )));
        }
        thread::sleep(Duration::from_millis(50));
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

fn key(page: &mut Page, name: &str, code: &str, vk: i32, modifiers: i32) -> io::Result<()> {
    for kind in ["rawKeyDown", "keyUp"] {
        page.command(
            "Input.dispatchKeyEvent",
            json!({"type":kind,"key":name,"code":code,"windowsVirtualKeyCode":vk,"nativeVirtualKeyCode":vk,"modifiers":if kind=="rawKeyDown" {modifiers} else {0}}),
        )?;
    }
    Ok(())
}

fn fill(page: &mut Page, selector: &str, text: &str) -> io::Result<()> {
    click(page, selector)?;
    let modifier = if page.evaluate("/Mac|iPhone|iPad/.test(navigator.platform)")? == true {
        4
    } else {
        2
    };
    key(page, "a", "KeyA", 65, modifier)?;
    page.command("Input.insertText", json!({"text":text}))?;
    Ok(())
}

pub fn handles(command: &str) -> bool {
    command == "test-mail-rust-search-browser"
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
    let oracle = oracle(root)?;
    let browser = Browser::launch()?;
    let mut results = vec![];

    let mut page = browser.page()?;
    page.set_accept_dialogs(true);
    page.command("Page.enable", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command(
        "Emulation.setTimezoneOverride",
        json!({"timezoneId":"America/New_York"}),
    )?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1280,"height":900,"deviceScaleFactor":1,"mobile":false}),
    )?;
    page.command(
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source":PROBE}),
    )?;
    page.command(
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source":oracle}),
    )?;
    page.set_mock_routes(vec![])?;
    page.command("Page.navigate", json!({"url":url(&shell)?}))?;
    page.wait("!!window.bento?.doc")?;

    let fixtures = page.evaluate(FIXTURES)?;
    let initial_id = page.evaluate(&format!(
        r#"(()=>{{const doc=JSON.parse(bentoo.serialize());
          if(!doc.folders.some(f=>f.role==='spam'))doc.folders.push({{id:'f-spam',name:'Spam',role:'spam',messages:[]}});
          for(const folder of doc.folders)folder.messages=({})[folder.role]??[];
          doc.labels=[];doc.calendars[0].tz='America/New_York';
          window.__searchProof.completed={{}};bentoo.loadDoc(JSON.stringify(doc));
          return bentoo.doc.docId;}})()"#,
        serde_json::to_string(&fixtures).map_err(invalid)?
    ))?;
    let body_ready = wait_ready(
        &mut page,
        "(window.__searchProof.completed['mail.search.body']||0)>=5",
        20,
    );
    if let Err(error) = body_ready {
        let state = page.evaluate("({proof:window.__searchProof,folders:bentoo.doc.folders.map(f=>[f.role,f.messages.length])})")?;
        return Err(invalid(format!(
            "body-index proof failed: {state}; errors {:?}; {error}",
            exceptions(&mut page)
        )));
    }

    page.evaluate(
        r#"(()=>{
      const doc=JSON.parse(bentoo.serialize()),o=window.__oracle;
      window.__expected=o.buildThreads(doc.folders);
      window.__bodies=new Map();
      for(const folder of doc.folders)for(const m of folder.messages){
        const parsed=o.parseMessage(m.raw);
        window.__bodies.set(m.id,o.bodyText(parsed.text,parsed.html));
      }
    })()"#,
    )?;

    for source in QUERIES {
        let expected = page.evaluate(&format!(
            r#"(()=>{{const doc=JSON.parse(bentoo.serialize()),o=window.__oracle,q=o.parseQuery({});
              return window.__expected.threads.filter(t=>t.items.some(it=>o.matches(q,it.msg,{{folder:it.folder,labels:doc.labels,tz:'America/New_York',body:id=>window.__bodies.get(id)}}))).map(t=>t.id);}})()"#,
            json!(source)
        ))?;
        fill(&mut page, ".mv-search-input", source)?;
        key(&mut page, "Enter", "Enter", 13, 0)?;
        let want = serde_json::to_string(&expected).map_err(invalid)?;
        let rows_expr =
            "JSON.stringify([...document.querySelectorAll('.mv-row')].map(r=>r.dataset.key))";
        let ready = wait_ready(&mut page, &format!("{rows_expr}==={}", json!(want)), 10);
        let got = page.evaluate("[document.querySelectorAll('.mv-row')].length?[...document.querySelectorAll('.mv-row')].map(r=>r.dataset.key):[]")?;
        if let Err(error) = ready {
            return Err(invalid(format!(
                "query {source:?} expected {want}, got {got}; proof {}; errors {:?}; {error}",
                page.evaluate("window.__searchProof")?,
                exceptions(&mut page)
            )));
        }
        eq(
            &mut results,
            got,
            expected.clone(),
            format!("query {source}"),
        );
    }

    fill(&mut page, ".mv-search-input", "in:anywhere")?;
    key(&mut page, "Enter", "Enter", 13, 0)?;
    wait_ready(
        &mut page,
        "!!document.querySelector('.mv-row[data-key=\"unicode\"]')",
        10,
    )?;
    click(&mut page, ".mv-row[data-key=\"unicode\"]")?;
    eq(
        &mut results,
        page.evaluate("document.querySelector('iframe')?.getAttribute('sandbox')")?,
        "",
        "the message opens in an opaque reader",
    );
    let proof = page.evaluate("({...window.__searchProof,runtime:bentoo.runtime,id:bento.doc.docId,doc:bentoo.serialize()})")?;
    eq(
        &mut results,
        proof["id"].clone(),
        initial_id,
        "document identity preserved",
    );
    eq(
        &mut results,
        proof["modules"].clone(),
        1,
        "exactly one own WASM module",
    );
    eq(
        &mut results,
        proof["runtime"]["backend"].clone(),
        "rust-wasm",
        "Rust WASM backend",
    );
    check(
        &mut results,
        proof["runtime"]["features"]
            .as_array()
            .is_some_and(|f| f.iter().any(|x| x == "mail-search")),
        "mail-search feature present",
    );
    let completed = &proof["completed"];
    check(
        &mut results,
        completed["mail.search.parse"].as_u64().unwrap_or(0) >= 7
            && completed["mail.search.match"].as_u64().unwrap_or(0) >= 7
            && completed["mail.search.body"].as_u64().unwrap_or(0) >= 5,
        format!("Rust search ops executed ({completed})"),
    );
    eq(
        &mut results,
        proof["badProjection"].clone(),
        false,
        "no raw bytes crossed the search ABI",
    );
    check(
        &mut results,
        proof["maxBytes"].as_u64().unwrap_or(u64::MAX) < 1024 * 1024,
        "search projection stays bounded",
    );
    let doc_text = proof["doc"].to_string();
    check(
        &mut results,
        !doc_text.contains("searchHays")
            && !doc_text.contains("searchDays")
            && !doc_text.contains("bodyIndex"),
        "derived plaintext search caches are not persisted",
    );
    let errors = exceptions(&mut page);
    let requests = page.take_mock_log();
    check(
        &mut results,
        requests.is_empty(),
        format!("no HTTP requests ({requests:?})"),
    );
    check(
        &mut results,
        errors.is_empty(),
        format!("no page errors ({errors:?})"),
    );
    page.command("Page.close", json!({}))?;

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let total = results.len();
    if machine {
        println!(
            "{}",
            json!({"command":"test-mail-rust-search-browser","passed":passed,"checks":total,"failures":total-passed})
        );
    }
    println!("\n{passed}/{total} checks passed");
    if passed != total {
        return Err(invalid(format!("{} checks failed", total - passed)));
    }
    Ok(())
}
