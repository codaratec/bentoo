// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! The actual native-built converter, its real chooser and a downloaded file.
//! No production UI hooks, JavaScript host, synthetic import or remote shell.
use super::{invalid, Browser, Page};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use std::{
    fs, io,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

fn require(value: bool, message: &str) -> io::Result<()> {
    if value {
        Ok(())
    } else {
        Err(invalid(message))
    }
}
fn click(page: &mut Page, expression: &str) -> io::Result<()> {
    let point=page.evaluate(&format!("(()=>{{const e={expression};if(!e)throw Error('Missing converter control');e.scrollIntoView({{block:'center'}});const r=e.getBoundingClientRect();return {{x:r.x+r.width/2,y:r.y+r.height/2}}}})()"))?;
    for kind in ["mousePressed", "mouseReleased"] {
        page.command(
            "Input.dispatchMouseEvent",
            json!({"type":kind,"x":point["x"],"y":point["y"],"button":"left","clickCount":1}),
        )?;
    }
    Ok(())
}
fn choose(page: &mut Page, path: &Path) -> io::Result<()> {
    page.command(
        "Page.setInterceptFileChooserDialog",
        json!({"enabled":true}),
    )?;
    page.file_chooser = None;
    click(page, "document.getElementById('drop')")?;
    let until = Instant::now() + Duration::from_secs(10);
    while page.file_chooser.is_none() {
        page.evaluate("true")?;
        if Instant::now() >= until {
            return Err(invalid("converter's native file chooser did not open"));
        }
        thread::sleep(Duration::from_millis(20));
    }
    let node = page.file_chooser.take().unwrap();
    page.command(
        "DOM.setFileInputFiles",
        json!({"backendNodeId":node,"files":[path]}),
    )?;
    Ok(())
}
struct DownloadDirectory(PathBuf);
impl DownloadDirectory {
    fn new() -> io::Result<Self> {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(invalid)?
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "bentoo-native-converter-download-{}-{nonce}",
            std::process::id()
        ));
        fs::create_dir(&path)?;
        Ok(Self(path))
    }
    fn read(&self, name: &str) -> io::Result<Vec<u8>> {
        let until = Instant::now() + Duration::from_secs(15);
        loop {
            let path = self.0.join(name);
            if path.is_file() && !self.0.join(format!("{name}.crdownload")).exists() {
                return fs::read(path);
            }
            if Instant::now() >= until {
                return Err(invalid(format!(
                    "converter download did not finish: {name}"
                )));
            }
            thread::sleep(Duration::from_millis(30));
        }
    }
}
impl Drop for DownloadDirectory {
    fn drop(&mut self) {
        if self.0.parent() == Some(std::env::temp_dir().as_path())
            && self.0.file_name().is_some_and(|s| {
                s.to_string_lossy()
                    .starts_with("bentoo-native-converter-download-")
            })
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
fn assert_document(doc: &Value) -> io::Result<()> {
    require(
        doc["format"] == "bento/type" && doc["title"] == "python-docx independent source",
        "converter download lost Word document format or producer title",
    )?;
    let body = doc["body"]
        .as_array()
        .ok_or_else(|| invalid("converter Word JSON has no body"))?;
    require(
        body.iter()
            .any(|b| b["kind"] == "h1" && b["text"] == "Python producer heading 😀"),
        "converter lost the independent Word heading/Unicode",
    )?;
    require(
        body.iter().any(|b| b["kind"] == "ul")
            && body.iter().filter(|b| b["kind"] == "cell").count() == 4,
        "converter lost the independent Word list or table cells",
    )?;
    require(
        body.iter().any(|b| {
            b["text"]
                .as_str()
                .is_some_and(|s| s.contains("colored bold"))
                && b["marks"].as_array().is_some_and(|marks| {
                    marks
                        .iter()
                        .any(|m| m["t"] == "font" && m["color"] == "#8B1234")
                })
        }),
        "converter lost Word run formatting",
    )?;
    let images: Vec<_> = body.iter().filter(|b| b["kind"] == "image").collect();
    require(
        images.len() == 1
            && images[0]["image"]["src"]
                .as_str()
                .is_some_and(|s| s.starts_with("data:image/png;base64,")),
        "converter did not embed its original Word picture offline",
    )?;
    Ok(())
}

pub fn check(root: &Path, browser: &Browser) -> io::Result<()> {
    let artifact = root.join("tools/bentoo-cli/.cache/convert/index.html");
    require(
        artifact.is_file(),
        "native converter is not built; run bentoo convert first",
    )?;
    let fixture = root.join("scripts/fixtures/type-docx-python.docx");
    require(
        fixture.is_file(),
        "independent python-docx fixture is missing",
    )?;
    let download = DownloadDirectory::new()?;
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command("Network.enable", json!({}))?;
    page.command(
        "Network.setBlockedURLs",
        json!({"urls":["http://*","https://*"]}),
    )?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1440,"height":1000,"deviceScaleFactor":1,"mobile":false}),
    )?;
    page.command(
        "Browser.setDownloadBehavior",
        json!({"behavior":"allow","downloadPath":download.0,"eventsEnabled":true}),
    )?;
    page.command("Page.addScriptToEvaluateOnNewDocument",json!({"source":r#"
      window.__nativeConverter={csp:[],fetches:[],modules:0};
      addEventListener('securitypolicyviolation',e=>window.__nativeConverter.csp.push({directive:e.violatedDirective,blocked:e.blockedURI}));
      const nativeFetch=window.fetch;window.fetch=function(input,...args){const raw=typeof input==='string'?input:input instanceof URL?input.href:input.url;const url=new URL(raw,location.href).href;if(/^https?:/.test(url))window.__nativeConverter.fetches.push(url);return Reflect.apply(nativeFetch,this,[input,...args])};
      WebAssembly.Module=new Proxy(WebAssembly.Module,{construct(target,args){window.__nativeConverter.modules++;return Reflect.construct(target,args)}});
    "#}))?;
    let url = reqwest::Url::from_file_path(&artifact)
        .map_err(|_| invalid("cannot form native converter file URL"))?;
    page.command("Page.navigate", json!({"url":url.as_str()}))?;
    page.wait("document.readyState==='complete' && !!document.getElementById('file')")?;
    choose(&mut page, &fixture)?;
    page.wait("!!document.querySelector('input[name=to][value=\"docx-to-type-json\"]')")?;
    let word_option=page.evaluate("({count:document.querySelectorAll('input[name=to]').length,selected:document.querySelector('input[name=to]:checked')?.value,disabled:document.getElementById('convert').disabled})")?;
    require(
        word_option == json!({"count":1,"selected":"docx-to-type-json","disabled":false}),
        "Word input did not offer a selected, usable offline JSON conversion",
    )?;
    click(&mut page, "document.getElementById('convert')")?;
    page.wait(
        "!!document.getElementById('download') && !document.getElementById('result').hidden",
    )?;
    let report=page.evaluate("({name:document.getElementById('download').download,href:document.getElementById('download').getAttribute('href'),text:document.getElementById('result').textContent,report:document.querySelector('#result .report')?.textContent??''})")?;
    require(
        report["name"] == "type-docx-python.type.json"
            && report["href"]
                .as_str()
                .is_some_and(|s| s.starts_with("blob:")),
        "Word converter did not produce the expected local JSON download",
    )?;
    let text = report["text"].as_str().unwrap_or("");
    require(text.contains("No document or image was uploaded or fetched.") && text.contains("Replace from JSON") && report["report"].as_str().is_some_and(|s|s.contains("separate in-flow image blocks")),"Word converter omitted its offline promise, usable import instructions or picture fidelity finding")?;
    click(&mut page, "document.getElementById('download')")?;
    let bytes = download.read("type-docx-python.type.json")?;
    assert_document(&serde_json::from_slice(&bytes).map_err(invalid)?)?;
    let screenshot = page.command("Page.captureScreenshot", json!({"format":"png"}))?;
    let screenshots = root.join("tools/bentoo-cli/.cache/screenshots");
    fs::create_dir_all(&screenshots)?;
    fs::write(
        screenshots.join("convert.png"),
        STANDARD
            .decode(
                screenshot["data"]
                    .as_str()
                    .ok_or_else(|| invalid("converter screenshot has no bytes"))?,
            )
            .map_err(invalid)?,
    )?;
    click(&mut page, "document.getElementById('sample')")?;
    page.wait("!!document.querySelector('input[name=to][value=\"slides-to-pptx\"]')")?;
    let sample=page.evaluate("({options:[...document.querySelectorAll('input[name=to]')].map(e=>({id:e.value,disabled:e.disabled})),selected:document.querySelector('input[name=to]:checked')?.value})")?;
    require(
        sample["selected"] == "slides-to-pptx"
            && sample["options"].as_array().is_some_and(|list| {
                list.len() >= 2
                    && list
                        .iter()
                        .any(|o| o["id"] == "slides-to-pptx" && o["disabled"] == false)
                    && list.iter().any(|o| o["id"] == "json-to-slides")
            }),
        &format!("sample JSON lost its PowerPoint/export or signed-shell option: {sample}"),
    )?;
    let state=page.evaluate("({csp:window.__nativeConverter.csp,fetches:window.__nativeConverter.fetches,modules:window.__nativeConverter.modules,httpResources:performance.getEntriesByType('resource').filter(e=>/^https?:/.test(e.name)).map(e=>e.name)})")?;
    require(
        state == json!({"csp":[],"fetches":[],"modules":0,"httpResources":[]}),
        &format!("converter CSP, network or extra WASM regression: {state}"),
    )?;
    require(
        page.http_requests.is_empty() && page.exceptions.is_empty(),
        &format!(
            "converter HTTP requests {:?}, uncaught errors {:?}",
            page.http_requests, page.exceptions
        ),
    )?;
    page.command("Browser.setDownloadBehavior", json!({"behavior":"default"}))?;
    page.command("Page.close", json!({}))?;
    println!("native converter: actual DOCX chooser/conversion/JSON download, Unicode heading/list/table/color/picture, fidelity report, sample options, zero HTTP/WASM/CSP/errors passed");
    Ok(())
}
