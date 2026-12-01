// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native Chrome DevTools Protocol checks. No Playwright/JavaScript host process.
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use std::{
    fs, io,
    net::TcpStream,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tungstenite::{stream::MaybeTlsStream, Message, WebSocket};
mod converter;
mod office;

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}
pub struct Browser {
    process: Child,
    profile: PathBuf,
    port: u16,
}
impl Browser {
    pub fn launch() -> io::Result<Self> {
        let executable = chrome_path()?;
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(invalid)?
            .as_nanos();
        let profile = std::env::temp_dir().join(format!(
            "bentoo-native-browser-{}-{nonce}",
            std::process::id()
        ));
        fs::create_dir(&profile)?;
        let process = Command::new(executable)
            .args([
                "--headless=new",
                "--disable-gpu",
                "--no-first-run",
                "--no-default-browser-check",
                "--remote-debugging-port=0",
                "--allow-file-access-from-files",
            ])
            .arg(format!("--user-data-dir={}", profile.display()))
            .arg("about:blank")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        let process = match process {
            Ok(process) => process,
            Err(error) => {
                let _ = fs::remove_dir(&profile);
                return Err(error);
            }
        };
        let mut browser = Self {
            process,
            profile,
            port: 0,
        };
        let until = Instant::now() + Duration::from_secs(20);
        loop {
            if let Ok(active) = fs::read_to_string(browser.profile.join("DevToolsActivePort")) {
                if let Some(port) = active.lines().next().and_then(|s| s.parse().ok()) {
                    browser.port = port;
                    return Ok(browser);
                }
            }
            if browser.process.try_wait()?.is_some() {
                return Err(invalid("Chrome exited before exposing its DevTools port"));
            }
            if Instant::now() >= until {
                return Err(invalid("Chrome DevTools startup timed out"));
            }
            thread::sleep(Duration::from_millis(50));
        }
    }
    pub fn page(&self) -> io::Result<Page> {
        let response = reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(10))
            .build()
            .map_err(invalid)?
            .put(format!(
                "http://127.0.0.1:{}/json/new?about:blank",
                self.port
            ))
            .send()
            .map_err(invalid)?
            .error_for_status()
            .map_err(invalid)?
            .text()
            .map_err(invalid)?;
        let target: Value = serde_json::from_str(&response).map_err(invalid)?;
        let url = target["webSocketDebuggerUrl"]
            .as_str()
            .ok_or_else(|| invalid("Chrome returned no target WebSocket"))?;
        let (socket, _) = tungstenite::connect(url).map_err(invalid)?;
        if let MaybeTlsStream::Plain(stream) = socket.get_ref() {
            stream.set_read_timeout(Some(Duration::from_secs(20)))?;
        }
        let mut page = Page {
            socket,
            next_id: 0,
            exceptions: vec![],
            wasm_requests: vec![],
            file_chooser: None,
            http_requests: vec![],
        };
        page.command("Browser.setDownloadBehavior", json!({"behavior":"deny"}))?;
        Ok(page)
    }
}
impl Drop for Browser {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
        // Only remove the unique directory this invocation created in the OS temp directory.
        if self.profile.parent() == Some(std::env::temp_dir().as_path())
            && self
                .profile
                .file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with("bentoo-native-browser-"))
        {
            for _ in 0..20 {
                if fs::remove_dir_all(&self.profile).is_ok() {
                    break;
                }
                thread::sleep(Duration::from_millis(50));
            }
        }
    }
}
pub struct Page {
    socket: WebSocket<MaybeTlsStream<TcpStream>>,
    next_id: u64,
    exceptions: Vec<String>,
    wasm_requests: Vec<String>,
    file_chooser: Option<i64>,
    http_requests: Vec<String>,
}
impl Page {
    pub fn command(&mut self, method: &str, params: Value) -> io::Result<Value> {
        self.next_id += 1;
        let id = self.next_id;
        self.socket
            .send(Message::Text(
                json!({"id":id,"method":method,"params":params})
                    .to_string()
                    .into(),
            ))
            .map_err(invalid)?;
        loop {
            let message = self.socket.read().map_err(invalid)?;
            let Message::Text(message) = message else {
                continue;
            };
            let value: Value = serde_json::from_str(&message).map_err(invalid)?;
            if value["method"] == "Runtime.exceptionThrown" {
                self.exceptions
                    .push(value["params"]["exceptionDetails"].to_string());
            }
            if value["method"] == "Page.fileChooserOpened" {
                self.file_chooser = value["params"]["backendNodeId"].as_i64();
            }
            if value["method"] == "Network.requestWillBeSent" {
                if let Some(url) = value["params"]["request"]["url"].as_str() {
                    if url.starts_with("http://") || url.starts_with("https://") {
                        self.http_requests.push(url.into());
                    }
                    if url.starts_with("http")
                        && url
                            .split(['?', '#'])
                            .next()
                            .is_some_and(|s| s.ends_with(".wasm"))
                    {
                        self.wasm_requests.push(url.into());
                    }
                }
            }
            if value["id"] == id {
                if value.get("error").is_some() {
                    return Err(invalid(format!("CDP {method}: {}", value["error"])));
                }
                return Ok(value["result"].clone());
            }
        }
    }
    pub fn evaluate(&mut self, expression: &str) -> io::Result<Value> {
        let result = self.command(
            "Runtime.evaluate",
            json!({"expression":expression,"returnByValue":true,"awaitPromise":true}),
        )?;
        if result.get("exceptionDetails").is_some() {
            return Err(invalid(format!(
                "browser evaluation: {}",
                result["exceptionDetails"]
            )));
        }
        Ok(result["result"]["value"].clone())
    }
    pub fn wait(&mut self, expression: &str) -> io::Result<()> {
        let until = Instant::now() + Duration::from_secs(20);
        loop {
            if self.evaluate(expression)? == true {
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
}

pub fn check(root: &Path, apps: &[String]) -> io::Result<()> {
    let browser = Browser::launch()?;
    check_loader(root, &browser)?;
    let screenshots = root.join("tools/bentoo-cli/.cache/screenshots");
    fs::create_dir_all(&screenshots)?;
    for app in apps {
        let path = root
            .join(format!("{app}/dist-single/bentoo_{app}.bento.html"))
            .canonicalize()?;
        let source =
            fs::read_to_string(root.join(format!("{app}/src/runtime-bytes.generated.ts")))?;
        let constant = |name: &str| -> io::Result<String> {
            source
                .split_once(&format!("export const {name} = '"))
                .and_then(|(_, s)| s.split_once('\''))
                .map(|(s, _)| s.to_string())
                .ok_or_else(|| invalid(format!("missing runtime constant {name}")))
        };
        let expected_len = STANDARD
            .decode(constant("WASM_BASE64")?)
            .map_err(invalid)?
            .len();
        let expected_sha = constant("WASM_SHA256")?;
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
        page.command("Emulation.setLocaleOverride", json!({"locale":"zh-CN"}))?;
        page.command("Page.addScriptToEvaluateOnNewDocument",json!({"source":"Object.defineProperty(navigator,'language',{get:()=> 'zh-CN'});Object.defineProperty(navigator,'languages',{get:()=> ['zh-CN','zh']});window.__nativeModules=[];WebAssembly.Module=new Proxy(WebAssembly.Module,{construct(target,args){window.__nativeModules.push(args[0].byteLength);return Reflect.construct(target,args)}});"}))?;
        let url = reqwest::Url::from_file_path(&path)
            .map_err(|_| invalid("cannot form local artifact URL"))?;
        page.command("Page.navigate", json!({"url":url.as_str()}))?;
        page.wait("!!window.bentoo?.runtime && (!document.getElementById('bento-splash') || document.getElementById('bento-splash').hidden || getComputedStyle(document.getElementById('bento-splash')).display==='none')")?;
        let state = page.evaluate("({runtime:window.bentoo.runtime,locale:window.bentoo.i18n?.locale(),language:navigator.language,alias:window.bentoo===window.bento,modules:window.__nativeModules})")?;
        if state["language"] != "zh-CN"
            || state["runtime"]["app"] != *app
            || state["runtime"]["name"] != format!("bentoo/{app}/runtime")
            || state["runtime"]["backend"] != "rust-wasm"
            || state["runtime"]["wasmSha256"] != expected_sha
            || state["modules"] != json!([expected_len])
            || state["alias"] != true
        {
            return Err(invalid(format!(
                "bentoo/{app} native browser runtime/isolation check failed: {state}"
            )));
        }
        if state.get("locale").is_some() && state["locale"] != "en" {
            return Err(invalid(format!("bentoo/{app} does not default to English")));
        }
        if !page.exceptions.is_empty() || !page.wasm_requests.is_empty() {
            return Err(invalid(format!(
                "bentoo/{app} page errors {:?}; remote WASM requests {:?}",
                page.exceptions, page.wasm_requests
            )));
        }
        let screenshot = page.command("Page.captureScreenshot", json!({"format":"png"}))?;
        let png = STANDARD
            .decode(
                screenshot["data"]
                    .as_str()
                    .ok_or_else(|| invalid("Chrome screenshot has no image"))?,
            )
            .map_err(invalid)?;
        fs::write(screenshots.join(format!("{app}.png")), png)?;
        if app == "dash" {
            office::excel(root, &mut page)?;
        }
        if app == "type" {
            office::word(root, &mut page, &browser)?;
        }
        page.command("Page.close", json!({}))?;
        println!("bentoo/{app}: native CDP offline startup, one own WASM ({expected_len} bytes), English and compatible API passed");
    }
    if apps.len() == crate::runtime::APPS.len() {
        converter::check(root, &browser)?;
    }
    Ok(())
}

fn check_loader(root: &Path, browser: &Browser) -> io::Result<()> {
    let source = r#"<!doctype html><html lang="en"><head><meta name="generator" content="bento-type"><title>bentoo/type</title><!-- NOTICE MIT conformance fixture --><style rel="stylesheet">body{color:#123456}</style></head><body><script type="application/bento+json" id="bento-doc">{"format":"bento/type","docId":"native-loader-identity","unknown":"\u003ctag> 中文"}</script><div id="app"></div><script type="module">(()=>{window.__nativeRuns=(window.__nativeRuns||0)+1;window.__nativeBeforeReady=document.readyState==='loading';window.bento={doc:JSON.parse(document.getElementById('bento-doc').textContent),strip:'[data-bento-transient]'};document.getElementById('app').textContent='native loader mounted';})();</script></body></html>"#;
    let html = crate::pack::pack_html(root, "type", source).map_err(invalid)?;
    let path = root.join("tools/bentoo-cli/.cache/native-loader-fixture.html");
    fs::create_dir_all(path.parent().unwrap())?;
    fs::write(&path, html)?;
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    let url = reqwest::Url::from_file_path(&path)
        .map_err(|_| invalid("invalid native loader fixture path"))?;
    page.command("Page.navigate", json!({"url":url.as_str()}))?;
    page.wait("!!window.bento?.loader")?;
    let state = page.evaluate("({runs:window.__nativeRuns,before:window.__nativeBeforeReady,id:window.bento.doc.docId,path:window.bento.loader.path,text:document.getElementById('app').textContent,color:getComputedStyle(document.body).color,transient:document.getElementById('bento-rt-style').hasAttribute('data-bento-transient')})")?;
    if state
        != json!({"runs":1,"before":true,"id":"native-loader-identity","path":"inline","text":"native loader mounted","color":"rgb(18, 52, 86)","transient":true})
        || !page.exceptions.is_empty()
    {
        return Err(invalid(format!(
            "native synchronous loader conformance failed: {state}; {:?}",
            page.exceptions
        )));
    }
    page.command("Page.close", json!({}))?;
    println!("native loader: real Chrome synchronous execution, one mount, identity, CSS and transient markers passed");
    Ok(())
}

fn chrome_path() -> io::Result<PathBuf> {
    if let Some(path) = std::env::var_os("CHROME_PATH").or_else(|| std::env::var_os("BENTO_CHROME"))
    {
        let path = PathBuf::from(path);
        if path.is_file() {
            return Ok(path);
        }
        return Err(invalid("CHROME_PATH does not point to a file"));
    }
    let candidates = [
        "C:/Program Files/Google/Chrome/Application/chrome.exe",
        "C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe",
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
        "/usr/bin/google-chrome",
        "/usr/bin/chromium",
        "/usr/bin/chromium-browser",
    ];
    candidates
        .into_iter()
        .map(PathBuf::from)
        .find(|p| p.is_file())
        .ok_or_else(|| {
            invalid("Chrome/Chromium not found; set CHROME_PATH to its native executable")
        })
}
