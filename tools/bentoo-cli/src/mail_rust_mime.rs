// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native counterpart of bento/mail's real file-chooser, MIME, attachment and
//! composer browser rig. Pinned TypeScript reference oracles and real CDP
//! chooser/download/sandbox probes drive the packaged shell without Node.
use crate::browser::{Browser, Page};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const SOURCE: &str = "scripts/test-mail-rust-mime-browser.mjs";
const PIN: &str = "739efff4dd2277b35278404a66ee36422d3f8103eddf3490707dc8821fd03ca9";
const SHELL: &str = "mail/dist-single/bentoo_mail.bento.html";
const PROBE: &str = r#"window.__mimeProof={modules:0,completed:{},refused:0};
WebAssembly.Module=new Proxy(WebAssembly.Module,{construct(target,args){window.__mimeProof.modules++;return Reflect.construct(target,args)}});
WebAssembly.Instance=new Proxy(WebAssembly.Instance,{construct(target,args){const instance=Reflect.construct(target,args),e={...instance.exports},dispatch=e.bentoo_dispatch;
  if(dispatch)e.bentoo_dispatch=(p,n)=>{const decoder=new TextDecoder(),q=JSON.parse(decoder.decode(new Uint8Array(e.memory.buffer,p,n))),out=dispatch(p,n);
    if(q.op.startsWith('mail.mime.')){const r=JSON.parse(decoder.decode(new Uint8Array(e.memory.buffer,out,e.bentoo_result_len())));
      if(Object.hasOwn(r,'result'))window.__mimeProof.completed[q.op]=(window.__mimeProof.completed[q.op]||0)+1;
      if(!r.ok)window.__mimeProof.refused++}return out};
  return new Proxy(instance,{get(target,key){return key==='exports'?e:Reflect.get(target,key,target)}});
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

fn latin1_bytes(text: &str) -> Vec<u8> {
    text.chars().map(|c| c as u8).collect()
}

fn bytes_latin1(bytes: &[u8]) -> String {
    bytes.iter().map(|b| *b as char).collect()
}

struct TempDir(PathBuf);
impl TempDir {
    fn new(prefix: &str) -> io::Result<Self> {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(invalid)?
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "bentoo-native-{prefix}-{}-{nonce}",
            std::process::id()
        ));
        fs::create_dir(&path)?;
        Ok(Self(path))
    }
    fn join(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
    fn read(&self, name: &str) -> io::Result<Vec<u8>> {
        self.wait_file(&self.join(name), name)
    }
    fn read_newest_excluding(
        &self,
        extension: &str,
        excluded: &[&str],
    ) -> io::Result<(String, Vec<u8>)> {
        let until = Instant::now() + Duration::from_secs(15);
        loop {
            let mut entries = fs::read_dir(&self.0)
                .map_err(invalid)?
                .filter_map(|e| e.ok())
                .filter(|e| {
                    e.path().is_file()
                        && e.path().extension().and_then(|x| x.to_str()) == Some(extension)
                        && !e.path().extension().is_some_and(|x| x == "crdownload")
                        && !excluded
                            .iter()
                            .any(|name| e.file_name().to_str() == Some(*name))
                })
                .collect::<Vec<_>>();
            entries.sort_by_key(|e| e.metadata().and_then(|m| m.modified()).ok());
            if let Some(last) = entries.pop() {
                let name = last.file_name().to_string_lossy().into_owned();
                if !self.0.join(format!("{name}.crdownload")).exists() {
                    return Ok((name, fs::read(last.path())?));
                }
            }
            if Instant::now() >= until {
                return Err(invalid("download did not finish"));
            }
            thread::sleep(Duration::from_millis(30));
        }
    }
    fn wait_file(&self, path: &Path, name: &str) -> io::Result<Vec<u8>> {
        let until = Instant::now() + Duration::from_secs(15);
        loop {
            if path.is_file() && !self.0.join(format!("{name}.crdownload")).exists() {
                return fs::read(path);
            }
            if Instant::now() >= until {
                return Err(invalid(format!("download did not finish: {name}")));
            }
            thread::sleep(Duration::from_millis(30));
        }
    }
}
impl Drop for TempDir {
    fn drop(&mut self) {
        if self.0.parent() == Some(std::env::temp_dir().as_path())
            && self
                .0
                .file_name()
                .is_some_and(|s| s.to_string_lossy().starts_with("bentoo-native-mail-mime-"))
        {
            for _ in 0..10 {
                if fs::remove_dir_all(&self.0).is_ok() {
                    break;
                }
                thread::sleep(Duration::from_millis(30));
            }
        }
    }
}

fn wait(page: &mut Page, expression: &str) -> io::Result<()> {
    let until = Instant::now() + Duration::from_secs(15);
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

fn pump(page: &mut Page, ms: u64) -> io::Result<()> {
    let until = Instant::now() + Duration::from_millis(ms);
    while Instant::now() < until {
        page.evaluate("new Promise(r=>setTimeout(r,50))")?;
    }
    Ok(())
}

fn click_point(page: &mut Page, point: &Value) -> io::Result<()> {
    let (Some(x), Some(y)) = (point["x"].as_f64(), point["y"].as_f64()) else {
        return Err(invalid(format!("missing click target: {point}")));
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

fn click(page: &mut Page, expression: &str) -> io::Result<()> {
    let point = page.evaluate(&format!(
        "(()=>{{const e={expression};if(!e)return null;e.scrollIntoView({{block:'center'}});const r=e.getBoundingClientRect();return {{x:r.x+r.width/2,y:r.y+r.height/2}}}})()"
    ))?;
    click_point(page, &point)
}

fn click_text(page: &mut Page, selector: &str, label: &str, exact: bool) -> io::Result<bool> {
    let matcher = if exact {
        format!(
            "(x.textContent.trim()==={} || x.getAttribute('aria-label')==={})",
            json!(label),
            json!(label)
        )
    } else {
        format!("x.textContent.includes({})", json!(label))
    };
    let point = page.evaluate(&format!(
        "(()=>{{const e=[...document.querySelectorAll({})].find(x=>{});if(!e)return null;e.scrollIntoView({{block:'center'}});const r=e.getBoundingClientRect();return {{x:r.x+r.width/2,y:r.y+r.height/2}}}})()",
        json!(selector), matcher
    ))?;
    if point["x"].is_null() {
        return Ok(false);
    }
    click_point(page, &point)?;
    Ok(true)
}

fn fill_label(page: &mut Page, label: &str, value: &str) -> io::Result<()> {
    let ok = page.evaluate(&format!(
        r#"(()=>{{const e=[...document.querySelectorAll('input,textarea')].find(x=>{{
          const l=x.getAttribute('aria-label');
          return l==={label} || (x.id && document.querySelector(`label[for="${{x.id}}"]`)?.textContent.trim()==={label}) || x.closest('label')?.textContent.trim()==={label};
        }});if(!e)return false;e.focus();e.value={value};e.dispatchEvent(new Event('input',{{bubbles:true}}));e.dispatchEvent(new Event('change',{{bubbles:true}}));return true}})()"#,
        label = json!(label),
        value = json!(value)
    ))?;
    if ok != true {
        return Err(invalid(format!("missing labeled input: {label}")));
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
    command == "test-mail-rust-mime-browser"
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
            "mail Rust MIME original source changed; review its complete body before updating the pin",
        ));
    }
    let oracle = crate::mail_oracle::reference_oracle(root)?;
    let first = [
        "From: =?UTF-8?B?5Lit5paH?= <ANA@EXAMPLE.TEST>",
        "To: reader@example.test",
        "Subject: =?UTF-8?B?UnVzdCBNSU1FIOa1i+ivlQ==?=",
        "Message-ID: <native-mime-one@example.test>",
        "Date: Fri, 1 Jan 2021 09:00:00 +0000",
        "Content-Type: multipart/mixed; boundary=outer",
        "",
        "--outer",
        "Content-Type: multipart/alternative; boundary=inner",
        "",
        "--inner",
        "Content-Type: text/plain; charset=utf-8",
        "",
        "Rust MIME 中文 body",
        "--inner",
        "Content-Type: text/html; charset=utf-8",
        "",
        "<p>Rust MIME 中文 body</p><script>window.MimeExecuted=true</script><img src=\"https://mime.invalid/never.png\">",
        "--inner--",
        "--outer",
        "Content-Type: application/octet-stream; name*=utf-8''%E4%B8%AD%E6%96%87.bin",
        "Content-Disposition: attachment",
        "Content-Transfer-Encoding: base64",
        "",
        "AAEC/w==",
        "--outer--",
        "",
    ]
    .join("\r\n");
    let second = "From: a@example.test\nTo: reader@example.test\nSubject: mbox second\nMessage-ID: <native-mime-two@example.test>\n\n>From escaped\n";
    let mbox = format!("From one now\r\n{first}\r\nFrom two now\n{second}");
    let work = TempDir::new("mail-mime-")?;
    let downloads = TempDir::new("mail-mime-download-")?;
    let input = work.join("native.eml");
    fs::write(&input, mbox.as_bytes())?;
    let shell = reqwest::Url::from_file_path(root.join(SHELL).canonicalize()?)
        .map_err(|_| invalid("cannot form local shell URL"))?
        .to_string();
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
        json!({"source":PROBE}),
    )?;
    page.command(
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source":oracle}),
    )?;
    page.set_mock_routes(vec![])?;
    page.command(
        "Browser.setDownloadBehavior",
        json!({"behavior":"allow","downloadPath":downloads.0,"eventsEnabled":true}),
    )?;
    page.command("Page.navigate", json!({"url":shell}))?;
    page.wait("!!window.bentoo?.doc")?;
    let id = page.evaluate(&format!(
        r#"(()=>{{const doc=JSON.parse(bento.serialize());for(const f of doc.folders)f.messages=[];bento.loadDoc(JSON.stringify(doc));window.__mimeProof.completed={{}};const mbox=atob('{}');window.__expected=window.__mailRef.splitMbox(mbox);window.__expectedSum=window.__expected.map(window.__mailRef.summarize);return doc.docId}})()"#,
        STANDARD.encode(mbox.as_bytes())
    ))?;
    page.command(
        "Page.setInterceptFileChooserDialog",
        json!({"enabled":true}),
    )?;
    click(&mut page, "document.querySelector('.mv-import-btn')")?;
    let until = Instant::now() + Duration::from_secs(10);
    while !page.take_file_chooser_event() {
        if Instant::now() >= until {
            return Err(invalid("mail import file chooser did not open"));
        }
        page.evaluate("new Promise(r=>setTimeout(r,20))")?;
    }
    let node = page
        .take_file_chooser()
        .ok_or_else(|| invalid("file chooser opened without a backend node"))?;
    page.command(
        "DOM.setFileInputFiles",
        json!({"backendNodeId":node,"files":[input.to_string_lossy()]}),
    )?;
    wait(
        &mut page,
        "bentoo.doc.folders.flatMap(f=>f.messages).length===2",
    )?;
    let imported = page.evaluate(
        "(()=>{const m=bentoo.doc.folders.flatMap(f=>f.messages).map(m=>({raw:m.raw,sum:m.sum}));return{raws:m.map(x=>x.raw),sums:m.map(x=>x.sum),expected:window.__expected,expectedSum:window.__expectedSum}})()",
    )?;
    check(
        &mut results,
        imported["raws"] == imported["expected"],
        "real mbox importer retains exact unescaped binary source",
    );
    check(
        &mut results,
        imported["sums"] == imported["expectedSum"],
        "real import summaries match frozen parser",
    );
    let undo = page.evaluate("window.bento.store.undo()")? == true
        && page.evaluate("window.bento.doc.folders.flatMap(f=>f.messages).length")? == 0;
    let redo = page.evaluate("window.bento.store.redo()")? == true
        && page.evaluate("window.bento.doc.folders.flatMap(f=>f.messages).length")? == 2;
    check(
        &mut results,
        undo && redo,
        "undo and redo restore the imported messages",
    );
    click(
        &mut page,
        "[...document.querySelectorAll('.mv-row')].find(x=>x.textContent.includes('Rust MIME'))",
    )?;
    let until = Instant::now() + Duration::from_secs(10);
    loop {
        match browser.attach_frame("about:srcdoc").and_then(|mut frame| {
            frame.evaluate("document.body.innerText.includes('Rust MIME 中文 body')")
        }) {
            Ok(value) if value == true => break,
            Ok(_) => {}
            Err(error)
                if error
                    .to_string()
                    .contains("expected sandboxed iframe target")
                    || error
                        .to_string()
                        .contains("Execution context was destroyed") => {}
            Err(error) => return Err(error),
        }
        if Instant::now() >= until {
            return Err(invalid(
                "opaque message frame did not render Rust MIME body",
            ));
        }
        thread::sleep(Duration::from_millis(50));
    }
    let sandbox =
        page.evaluate("document.querySelector('iframe.m-frame').getAttribute('sandbox')")?;
    check(
        &mut results,
        sandbox == "",
        "opaque reader frame has an empty sandbox",
    );
    check(
        &mut results,
        page.evaluate("typeof window.MimeExecuted")? == "undefined",
        "script in the HTML part never ran",
    );
    check(
        &mut results,
        click_text(&mut page, "button.mv-att", "中文.bin", false)?,
        "attachment button for the Unicode filename is present",
    );
    let attachment = downloads.read("中文.bin")?;
    check(
        &mut results,
        attachment == [0, 1, 2, 255],
        format!("binary attachment downloads byte-exact ({attachment:?})"),
    );
    check(
        &mut results,
        click_text(&mut page, ".mv-msg-side button", "More", true)?,
        "message More menu opens",
    );
    check(
        &mut results,
        click_text(&mut page, "[role=menuitem]", "Export .eml", true)?,
        "Export .eml menuitem is activated",
    );
    let (eml_name, eml_bytes) = downloads.read_newest_excluding("eml", &["中文.bin"])?;
    let expected_raw0 = page
        .evaluate("window.__expected[0]")?
        .as_str()
        .ok_or_else(|| invalid("expected mbox source is not a string"))?
        .to_string();
    check(
        &mut results,
        eml_bytes == latin1_bytes(&expected_raw0),
        format!("actual source download is byte exact ({eml_name})"),
    );
    check(
        &mut results,
        click_text(&mut page, "button", "New message", true)?,
        "New message opens the composer",
    );
    if page.evaluate("document.querySelectorAll('.mv-fromdlg').length")? != 0 {
        fill_label(&mut page, "Your name", "Native Author")?;
        fill_label(&mut page, "Your address", "author@example.test")?;
        click_text(&mut page, ".mv-fromdlg button", "Continue", true)?;
    }
    wait(&mut page, "!!document.querySelector('.mv-compose')")?;
    fill_label(&mut page, "To", "中文 <to@example.test>")?;
    fill_label(&mut page, "Subject", "MIME authored 中文")?;
    fill_label(&mut page, "Message", "First line\n中文 😀\nFrom next")?;
    check(
        &mut results,
        click_text(&mut page, "button", "Download .eml", true)?,
        "Download .eml in composer is activated",
    );
    let (_, outgoing_bytes) = downloads.read_newest_excluding("eml", &[&eml_name])?;
    let outgoing = bytes_latin1(&outgoing_bytes);
    let parsed = page.evaluate(&format!(
        "window.__mailRef.parseMessage({})",
        json!(outgoing)
    ))?;
    check(
        &mut results,
        parsed["subject"] == "MIME authored 中文"
            && parsed["text"] == "First line\n中文 😀\nFrom next"
            && parsed["to"] == json!([{"name":"中文","addr":"to@example.test"}]),
        format!("composed .eml parses back with Unicode subject, body and address ({parsed})"),
    );
    check(
        &mut results,
        click_text(&mut page, "button", "Save draft", true)?,
        "Save draft is activated",
    );
    let draft = page.evaluate(
        "(()=>{const d=bentoo.doc.folders.find(f=>f.role==='drafts').messages.at(-1);return {raw:d.raw,sum:d.sum,subject:window.__mailRef.parseMessage(d.raw).subject,expectedSum:window.__mailRef.summarize(d.raw)}})()",
    )?;
    check(
        &mut results,
        draft["subject"] == "MIME authored 中文" && draft["sum"] == draft["expectedSum"],
        "saved draft carries the authored subject and exact summary",
    );
    let snapshot = page.evaluate("bentoo.serialize()")?;
    page.evaluate(&format!("bentoo.loadDoc({})", json!(snapshot)))?;
    check(
        &mut results,
        page.evaluate("bentoo.doc.docId")? == id,
        "save-reopen keeps the document identity",
    );
    let proof =
        page.evaluate("({...window.__mimeProof,runtime:bentoo.runtime,doc:bentoo.serialize()})")?;
    check(
        &mut results,
        proof["modules"] == 1
            && proof["runtime"]["app"] == "mail"
            && proof["runtime"]["features"]
                .as_array()
                .is_some_and(|f| f.contains(&json!("mime-engine")))
            && proof["refused"] == 0,
        "single own WASM, mime-engine feature and zero refusals",
    );
    let ops = [
        "bytesToBinary",
        "looksMbox",
        "splitMbox",
        "summarize",
        "parse",
        "addresses",
        "build",
        "binaryToBytes",
    ];
    for op in ops {
        let key = format!("mail.mime.{op}");
        check(
            &mut results,
            proof["completed"][&key].as_u64().unwrap_or(0) > 0,
            format!("live call path {key}"),
        );
    }
    pump(&mut page, 150)?;
    let requests = blocked(&mut page);
    let sockets = page.evaluate("window.__nativeBlockedWebSockets ?? []")?;
    let page_errors = errors(&mut page);
    check(
        &mut results,
        requests.is_empty() && sockets == json!([]) && page_errors.is_empty(),
        format!("no network, WebSocket or page errors ({requests:?}, {sockets}, {page_errors:?})"),
    );
    check(
        &mut results,
        !proof["doc"].as_str().unwrap_or("").contains("__mimeProof"),
        "ephemeral bridge proof is not persisted",
    );
    page.command("Browser.setDownloadBehavior", json!({"behavior":"default"}))?;
    page.command("Page.close", json!({}))?;

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let total = results.len();
    if machine {
        println!(
            "{}",
            json!({"command":"test-mail-rust-mime-browser","passed":passed,"checks":total,"failures":total-passed})
        );
    }
    println!("\n{passed}/{total} checks passed");
    if passed != total {
        return Err(invalid(format!("{} checks failed", total - passed)));
    }
    Ok(())
}
