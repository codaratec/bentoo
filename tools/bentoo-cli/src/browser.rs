// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native Chrome DevTools Protocol checks. No Playwright/JavaScript host process.
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use std::{
    fs, io,
    net::{SocketAddr, TcpStream},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tungstenite::{stream::MaybeTlsStream, Message, WebSocket};
#[path = "browser/converter.rs"]
mod converter;
#[path = "browser/office.rs"]
mod office;
#[path = "browser/slides.rs"]
mod slides;

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}
/// Whether a socket error means only that nothing has arrived, or that the
/// socket had no room just now; both are answered by asking again.
fn would_block(error: &tungstenite::Error) -> bool {
    matches!(error, tungstenite::Error::Io(inner) if inner.kind() == io::ErrorKind::WouldBlock)
}
/// What becomes of a request Chrome paused, answered where Chrome reports
/// it: the owner of a page may be blocked in the very command that request
/// holds up, a navigation on its own document.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// The rule says this one waits for the owner.
    Hold,
    Continue,
    Fail,
}
pub struct Browser {
    process: Child,
    profile: PathBuf,
    port: u16,
}
impl Browser {
    pub fn launch() -> io::Result<Self> {
        Self::launch_inner(None, false)
    }
    pub fn launch_with_proxy(proxy: &SocketAddr) -> io::Result<Self> {
        if !proxy.ip().is_loopback() || proxy.port() == 0 {
            return Err(invalid(
                "browser proxy must be an explicit loopback socket with a nonzero port",
            ));
        }
        Self::launch_inner(Some(proxy), false)
    }
    /// The browser the reviewed browser channel opens application pages in:
    /// behind the dead proxy, and with the switches Playwright gives its own
    /// Chromium, so a page under test behaves as it does under the original.
    pub fn launch_with_proxy_for_pages(proxy: &SocketAddr) -> io::Result<Self> {
        if !proxy.ip().is_loopback() || proxy.port() == 0 {
            return Err(invalid(
                "browser proxy must be an explicit loopback socket with a nonzero port",
            ));
        }
        Self::launch_inner_with_extension(Some(proxy), false, None, true)
    }
    #[cfg(test)]
    pub(crate) fn launch_for_extension_checks(
        proxy: &SocketAddr,
        extension: Option<&Path>,
    ) -> io::Result<Self> {
        if !proxy.ip().is_loopback() || proxy.port() == 0 {
            return Err(invalid(
                "extension check proxy must be an explicit loopback socket with a nonzero port",
            ));
        }
        Self::launch_inner_with_extension(Some(proxy), true, extension, false)
    }
    fn launch_inner(proxy: Option<&SocketAddr>, extension_checks: bool) -> io::Result<Self> {
        Self::launch_inner_with_extension(proxy, extension_checks, None, false)
    }
    fn launch_inner_with_extension(
        proxy: Option<&SocketAddr>,
        extension_checks: bool,
        extension: Option<&Path>,
        pages: bool,
    ) -> io::Result<Self> {
        if extension.is_some_and(|path| !extension_checks || !path.is_absolute() || !path.is_dir())
        {
            return Err(invalid(
                "extension check directory must be an explicit absolute directory",
            ));
        }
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
        let mut command = Command::new(executable);
        command.args([
            "--headless=new",
            "--disable-gpu",
            "--no-first-run",
            "--no-default-browser-check",
            "--remote-debugging-port=0",
            "--allow-file-access-from-files",
        ]);
        if extension_checks {
            command.arg("--enable-unsafe-extension-debugging");
        }
        if pages {
            // Pages under test act as visible and unfettered whatever else
            // is open, as they do under Playwright.
            command.args([
                "--disable-background-timer-throttling",
                "--disable-backgrounding-occluded-windows",
                "--disable-renderer-backgrounding",
                "--disable-popup-blocking",
                "--disable-ipc-flooding-protection",
                "--disable-field-trial-config",
                "--disable-back-forward-cache",
                "--force-color-profile=srgb",
            ]);
        }
        if let Some(path) = extension {
            command
                .arg(format!("--load-extension={}", path.display()))
                .arg(format!("--disable-extensions-except={}", path.display()));
        }
        if let Some(proxy) = proxy {
            command.arg(format!("--proxy-server=http://{proxy}")).args([
                "--proxy-bypass-list=<-loopback>",
                "--disable-quic",
                "--disable-background-networking",
                "--disable-component-update",
            ]);
        }
        let process = command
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
            allowed_http_prefix: None,
            events: EventQueue::default(),
            auto_dismiss_dialogs: false,
            held_requests: vec![],
            hold_requests: false,
            kept: vec![],
            router: None,
            released: 0,
            denied: vec![],
            refused_requests: vec![],
            nonblocking: false,
            outstanding: vec![],
            late: vec![],
        };
        page.command("Browser.setDownloadBehavior", json!({"behavior":"deny"}))?;
        page.command("Page.addScriptToEvaluateOnNewDocument",json!({"source":"window.__nativeBlockedWebSockets=[];window.WebSocket=new Proxy(WebSocket,{construct(_target,args){window.__nativeBlockedWebSockets.push(String(args[0]));throw new DOMException('WebSocket blocked by the offline native check','NetworkError')}});"}))?;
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
type Router = Box<dyn FnMut(&str) -> Verdict + Send>;

pub struct Page {
    socket: WebSocket<MaybeTlsStream<TcpStream>>,
    next_id: u64,
    exceptions: Vec<String>,
    wasm_requests: Vec<String>,
    file_chooser: Option<i64>,
    http_requests: Vec<String>,
    allowed_http_prefix: Option<String>,
    events: EventQueue,
    auto_dismiss_dialogs: bool,
    /// A page under the browser channel answers its own paused requests.
    held_requests: Vec<Value>,
    hold_requests: bool,
    /// CDP methods this page keeps in the evidence queue beyond the fixed set.
    kept: Vec<String>,
    /// The rule for a paused request, asked inside `command`.
    router: Option<Router>,
    /// The paused requests `command` let go under that rule, and the ones it
    /// refused, as requests the owner reports to the rig.
    released: u64,
    denied: Vec<String>,
    refused_requests: Vec<Value>,
    /// A socket that reports "nothing yet" instead of waiting.
    nonblocking: bool,
    /// Commands sent and not yet answered, and the answers that arrived
    /// while the one who sent them was doing something else.
    outstanding: Vec<(u64, String)>,
    late: Vec<(u64, io::Result<Value>)>,
}
#[derive(Default)]
struct EventQueue {
    values: Vec<Value>,
    bytes: usize,
    overflow: bool,
}
impl EventQueue {
    fn push(&mut self, value: &Value, bytes: usize, kept: &[String]) -> io::Result<()> {
        let kept_here = value["method"]
            .as_str()
            .is_some_and(|method| kept.iter().any(|name| name == method));
        if !kept_here
            && !matches!(
                value["method"].as_str(),
                Some(
                    "Runtime.bindingCalled"
                        | "Log.entryAdded"
                        | "Runtime.exceptionThrown"
                        | "Network.requestWillBeSent"
                        | "Fetch.requestPaused"
                        | "Page.javascriptDialogOpening"
                        | "Target.receivedMessageFromTarget"
                        | "Target.detachedFromTarget"
                )
            )
        {
            return Ok(());
        }
        if self.overflow
            || self.values.len() >= 20_000
            || self.bytes.saturating_add(bytes) > 8 * 1024 * 1024
        {
            self.overflow = true;
            return Err(invalid("Chrome evidence queue exceeded its bounded budget"));
        }
        self.bytes += bytes;
        self.values.push(value.clone());
        Ok(())
    }
    fn take(&mut self) -> Vec<Value> {
        self.bytes = 0;
        std::mem::take(&mut self.values)
    }
}
fn loopback_prefix(prefix: &str) -> io::Result<()> {
    let url = reqwest::Url::parse(prefix).map_err(invalid)?;
    if url.scheme() != "http"
        || !matches!(url.host_str(), Some("127.0.0.1" | "[::1]"))
        || url.port().is_none_or(|port| port == 0)
        || !url.username().is_empty()
        || url.password().is_some()
        || url.path() != "/"
        || url.query().is_some()
        || url.fragment().is_some()
        || url.as_str() != prefix
    {
        return Err(invalid("browser allowance must be a canonical literal loopback HTTP origin with an explicit port and trailing slash"));
    }
    Ok(())
}
impl Page {
    pub fn set_auto_dismiss_dialogs(&mut self, enabled: bool) {
        self.auto_dismiss_dialogs = enabled;
    }
    pub fn take_events(&mut self) -> Vec<Value> {
        self.events.take()
    }
    pub fn allow_http_prefix(&mut self, prefix: &str) -> io::Result<()> {
        loopback_prefix(prefix)?;
        allow_server(self, prefix)
    }
    /// The caller answers every paused request of this page itself.
    pub fn hold_requests(&mut self) {
        self.hold_requests = true;
    }
    pub fn take_held_requests(&mut self) -> Vec<Value> {
        std::mem::take(&mut self.held_requests)
    }
    /// Keeps these CDP methods in this page's evidence queue as well.
    pub fn keep_events(&mut self, methods: &[&str]) {
        self.kept
            .extend(methods.iter().map(|method| method.to_string()));
    }
    /// Reads whatever Chrome has queued for this page. Events are only read
    /// while a command waits for its reply, so a caller that owns a page must
    /// keep it moving to see its events.
    pub fn flush(&mut self) {
        if let Ok(events) = self.command(
            "Runtime.evaluate",
            json!({"expression":"0","returnByValue":false}),
        ) {
            drop(events);
        }
    }
    /// Hands the page the rule for a request Chrome pauses. The owner may be
    /// blocked in the very command that request holds up, so `command` asks
    /// the rule first and keeps only what the rule says waits for the owner.
    pub fn route_with(&mut self, router: impl FnMut(&str) -> Verdict + Send + 'static) {
        self.router = Some(Box::new(router));
    }
    /// How many paused requests `command` let go under the rule, and the
    /// URLs it refused.
    pub fn answered(&self) -> (u64, &[String]) {
        (self.released, &self.denied)
    }
    /// The requests `command` refused, each once, for the owner to report.
    pub fn take_refused_requests(&mut self) -> Vec<Value> {
        std::mem::take(&mut self.refused_requests)
    }
    /// Makes the socket report "nothing yet" instead of waiting, for an
    /// owner that reads what has arrived and does other work in between.
    pub fn nonblocking(&mut self) -> io::Result<()> {
        if let MaybeTlsStream::Plain(stream) = self.socket.get_ref() {
            stream.set_nonblocking(true)?;
        }
        self.nonblocking = true;
        Ok(())
    }
    /// Writes one frame. A non-blocking socket may have no room for a
    /// moment; the frame then stays buffered and the next flush sends it,
    /// so it is written once and only flushed again.
    fn write(&mut self, text: String) -> io::Result<()> {
        let mut buffered = false;
        for _ in 0..200 {
            let outcome = if buffered {
                self.socket.flush()
            } else {
                self.socket.send(Message::Text(text.clone().into()))
            };
            match outcome {
                Ok(()) => return Ok(()),
                Err(error) if would_block(&error) => {
                    buffered = true;
                    thread::sleep(Duration::from_millis(5));
                }
                Err(error) => return Err(invalid(error)),
            }
        }
        Err(invalid(
            "Chrome DevTools socket had no room for a command for one second",
        ))
    }
    /// Sends a command whose reply nobody waits for.
    pub fn post(&mut self, method: &str, params: Value) -> io::Result<()> {
        if self.events.overflow {
            return Err(invalid(
                "Chrome evidence queue overflowed; the proof is invalid",
            ));
        }
        self.next_id += 1;
        let id = self.next_id;
        self.write(json!({"id":id,"method":method,"params":params}).to_string())
    }
    /// Sends a command and returns its id, for an owner that serves other
    /// work before `arrived` brings the reply.
    pub fn send(&mut self, method: &str, params: Value) -> io::Result<u64> {
        if self.events.overflow {
            return Err(invalid(
                "Chrome evidence queue overflowed; the proof is invalid",
            ));
        }
        self.next_id += 1;
        let id = self.next_id;
        self.write(json!({"id":id,"method":method,"params":params}).to_string())?;
        self.outstanding.push((id, method.to_string()));
        Ok(id)
    }
    /// Brings the reply to `id` when it has arrived, reading whatever came
    /// with it; `Ok(None)` means Chrome has not answered yet. A reply to a
    /// command nobody is waiting on is kept for it.
    pub fn arrived(&mut self, id: u64) -> io::Result<Option<io::Result<Value>>> {
        if let Some(at) = self.late.iter().position(|(sent, _)| *sent == id) {
            let (_, result) = self.late.remove(at);
            return Ok(Some(result));
        }
        loop {
            let message = match self.socket.read() {
                Ok(message) => message,
                Err(error) if would_block(&error) => return Ok(None),
                Err(error) => return Err(invalid(error)),
            };
            let Message::Text(message) = message else {
                continue;
            };
            let value: Value = serde_json::from_str(&message).map_err(invalid)?;
            if let Some(result) = self.absorb(value, message.len(), id)? {
                return Ok(Some(result));
            }
        }
    }
    /// Reads what Chrome has queued for this page without waiting and
    /// without asking it anything. A page whose navigation waits on one of
    /// the rig's routes answers nothing, not even the `flush` probe, so the
    /// owner of such a page reads it this way.
    pub fn drain(&mut self) -> io::Result<()> {
        loop {
            let message = match self.socket.read() {
                Ok(message) => message,
                Err(error) if would_block(&error) => return Ok(()),
                Err(error) => return Err(invalid(error)),
            };
            let Message::Text(message) = message else {
                continue;
            };
            let value: Value = serde_json::from_str(&message).map_err(invalid)?;
            self.absorb(value, message.len(), 0)?;
        }
    }
    /// The error for a command Chrome left unanswered.
    pub fn give_up(&mut self, id: u64) -> io::Error {
        let method = self
            .outstanding
            .iter()
            .find(|(sent, _)| *sent == id)
            .map(|(_, method)| method.clone())
            .unwrap_or_default();
        self.outstanding.retain(|(sent, _)| *sent != id);
        invalid(format!("Chrome did not answer {method} in time"))
    }
    pub fn command(&mut self, method: &str, params: Value) -> io::Result<Value> {
        let id = self.send(method, params)?;
        let until = Instant::now() + Duration::from_secs(20);
        loop {
            if let Some(result) = self.arrived(id)? {
                return result;
            }
            // Only a non-blocking socket gets here; a blocking one waited.
            if Instant::now() >= until {
                return Err(self.give_up(id));
            }
            thread::sleep(Duration::from_millis(1));
        }
    }
    /// Notes one message from Chrome, its events included, and answers with
    /// the reply when it is the command waited on.
    fn absorb(
        &mut self,
        value: Value,
        bytes: usize,
        waiting: u64,
    ) -> io::Result<Option<io::Result<Value>>> {
        self.events.push(&value, bytes, &self.kept)?;
        if self.auto_dismiss_dialogs && value["method"] == "Page.javascriptDialogOpening" {
            self.next_id += 1;
            self.socket.send(Message::Text(json!({"id":self.next_id,"method":"Page.handleJavaScriptDialog","params":{"accept":false}}).to_string().into())).map_err(invalid)?;
        }
        if value["method"] == "Fetch.requestPaused" {
            if self.hold_requests {
                let url = value["params"]["request"]["url"].as_str().unwrap_or("");
                // The rule answers here: the owner of this page may be the
                // command waiting on this request. Only what waits for the
                // owner is kept; nothing leaves this page without the rule.
                let verdict = self
                    .router
                    .as_mut()
                    .map_or(Verdict::Hold, |router| router(url));
                if verdict == Verdict::Hold {
                    if self.held_requests.len() >= 1024 {
                        return Err(invalid("browser channel page held more than 1024 requests"));
                    }
                    self.held_requests.push(value.clone());
                } else {
                    if verdict == Verdict::Continue {
                        self.released += 1;
                    } else {
                        if self.denied.len() < 200 {
                            self.denied.push(url.to_string());
                        }
                        if self.refused_requests.len() < 1024 {
                            self.refused_requests.push(json!({
                                "networkId": value["params"]["networkId"],
                                "url": url, "method": value["params"]["request"]["method"],
                                "headers": value["params"]["request"]["headers"],
                                "postData": value["params"]["request"]["postData"],
                                "resourceType": value["params"]["resourceType"],
                            }));
                        }
                    }
                    let action = if verdict == Verdict::Continue {
                        "Fetch.continueRequest"
                    } else {
                        "Fetch.failRequest"
                    };
                    let mut params = json!({"requestId":value["params"]["requestId"]});
                    if verdict == Verdict::Fail {
                        params["errorReason"] = json!("BlockedByClient");
                    }
                    self.post(action, params)?;
                }
            } else {
                let url = value["params"]["request"]["url"].as_str().unwrap_or("");
                let allowed = self
                    .allowed_http_prefix
                    .as_ref()
                    .is_some_and(|prefix| url.starts_with(prefix));
                let action = if allowed {
                    "Fetch.continueRequest"
                } else {
                    "Fetch.failRequest"
                };
                let mut params = json!({"requestId":value["params"]["requestId"]});
                if !allowed {
                    params["errorReason"] = json!("BlockedByClient");
                }
                self.post(action, params)?;
            }
        }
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
        if let Some(sent) = value["id"].as_u64() {
            let method = self
                .outstanding
                .iter()
                .find(|(known, _)| *known == sent)
                .map(|(_, method)| method.as_str())
                .unwrap_or("");
            let result = if value.get("error").is_some() {
                Err(invalid(format!("CDP {method}: {}", value["error"])))
            } else {
                Ok(value["result"].clone())
            };
            if sent == waiting {
                self.outstanding.retain(|(known, _)| *known != sent);
                return Ok(Some(result));
            }
            if !method.is_empty() {
                self.outstanding.retain(|(known, _)| *known != sent);
                self.late.push((sent, result));
            }
        }
        Ok(None)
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
    check_at(root, apps, None)
}

pub fn check_online(root: &Path, apps: &[String], base: &str) -> io::Result<()> {
    let url = reqwest::Url::parse(base).map_err(invalid)?;
    if !matches!(url.scheme(), "http" | "https")
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || url.path() != "/"
    {
        return Err(invalid(
            "--base-url must be a root HTTP(S) URL without credentials, query or fragment",
        ));
    }
    check_at(root, apps, Some(url.as_str()))
}

fn allow_server(page: &mut Page, base: &str) -> io::Result<()> {
    page.allowed_http_prefix = Some(base.to_string());
    page.command("Fetch.enable",json!({"patterns":[{"urlPattern":"http://*","requestStage":"Request"},{"urlPattern":"https://*","requestStage":"Request"}]}))?;
    Ok(())
}

fn check_at(root: &Path, apps: &[String], base: Option<&str>) -> io::Result<()> {
    let browser = Browser::launch()?;
    check_loader(root, &browser)?;
    let screenshots = root.join("tools/bentoo-cli/.cache/screenshots");
    fs::create_dir_all(&screenshots)?;
    if let Some(base) = base {
        check_hub(&browser, base, &screenshots)?;
    }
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
        if let Some(base) = base {
            allow_server(&mut page, base)?;
        } else {
            page.command(
                "Network.setBlockedURLs",
                json!({"urls":["http://*","https://*"]}),
            )?;
        }
        page.command(
            "Emulation.setDeviceMetricsOverride",
            json!({"width":1440,"height":1000,"deviceScaleFactor":1,"mobile":false}),
        )?;
        page.command("Emulation.setLocaleOverride", json!({"locale":"zh-CN"}))?;
        page.command("Page.addScriptToEvaluateOnNewDocument",json!({"source":"Object.defineProperty(navigator,'language',{get:()=> 'zh-CN'});Object.defineProperty(navigator,'languages',{get:()=> ['zh-CN','zh']});window.__nativeModules=[];WebAssembly.Module=new Proxy(WebAssembly.Module,{construct(target,args){window.__nativeModules.push(args[0].byteLength);return Reflect.construct(target,args)}});"}))?;
        let url = if let Some(base) = base {
            reqwest::Url::parse(&format!("{base}{app}/")).map_err(invalid)?
        } else {
            reqwest::Url::from_file_path(&path)
                .map_err(|_| invalid("cannot form local artifact URL"))?
        };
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
        if app == "slides" {
            slides::check(root, &mut page, &browser)?;
        }
        if app == "dash" {
            office::excel(root, &mut page)?;
        }
        if app == "type" {
            office::word(root, &mut page, &browser)?;
        }
        page.command("Page.close", json!({}))?;
        println!("bentoo/{app}: native CDP offline startup, one own WASM ({expected_len} bytes), English and compatible API passed");
    }
    if base.is_none() && apps.len() == crate::runtime::APPS.len() {
        converter::check(root, &browser)?;
    }
    Ok(())
}

fn check_hub(browser: &Browser, base: &str, screenshots: &Path) -> io::Result<()> {
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command("Network.enable", json!({}))?;
    allow_server(&mut page, base)?;
    page.command("Page.navigate", json!({"url":base}))?;
    page.wait("document.querySelectorAll('a.app-card').length===8")?;
    let state=page.evaluate("({language:document.documentElement.lang,apps:[...document.querySelectorAll('a.app-card')].map(a=>({id:a.dataset.app,url:a.href,target:a.target}))})")?;
    let mut actual = state["apps"]
        .as_array()
        .ok_or_else(|| invalid("static launcher has no app links"))?
        .iter()
        .map(|a| a["id"].as_str().unwrap_or(""))
        .collect::<Vec<_>>();
    actual.sort();
    let mut expected = crate::runtime::APPS.to_vec();
    expected.sort();
    if state["language"] != "en"
        || actual != expected
        || state["apps"].as_array().unwrap().iter().any(|a| {
            a["target"] != "_blank"
                || a["url"] != format!("{}{}/", base, a["id"].as_str().unwrap_or(""))
        })
        || !page.exceptions.is_empty()
    {
        return Err(invalid(format!(
            "static launcher failed: {state}; {:?}",
            page.exceptions
        )));
    }
    let image = page.command("Page.captureScreenshot", json!({"format":"png"}))?;
    fs::write(
        screenshots.join("hub.png"),
        STANDARD
            .decode(
                image["data"]
                    .as_str()
                    .ok_or_else(|| invalid("launcher screenshot absent"))?,
            )
            .map_err(invalid)?,
    )?;
    page.command("Page.close", json!({}))?;
    println!("static launcher: English default and eight independent app links passed over HTTP");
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

#[cfg(test)]
mod event_tests {
    use super::*;
    #[test]
    fn browser_allowance_requires_exact_loopback_origin() {
        assert!(Browser::launch_with_proxy(&"10.0.0.1:4174".parse().unwrap()).is_err());
        assert!(Browser::launch_with_proxy(&"127.0.0.1:0".parse().unwrap()).is_err());
        for good in ["http://127.0.0.1:4174/", "http://[::1]:4174/"] {
            assert!(loopback_prefix(good).is_ok(), "{good}");
        }
        for bad in [
            "http://localhost:4174/",
            "http://127.1:4174/",
            "http://127.0.0.1:4174",
            "http://127.0.0.1:4174/path",
            "http://127.0.0.1:4174/?x",
            "http://127.0.0.1:4174/#x",
            "http://u@127.0.0.1:4174/",
            "https://127.0.0.1:4174/",
            "http://127.0.0.1/",
            "http://127.0.0.1:0/",
        ] {
            assert!(loopback_prefix(bad).is_err(), "{bad}");
        }
    }
    #[test]
    fn event_evidence_has_bounded_count_and_bytes_and_sticky_failure() {
        let mut queue = EventQueue::default();
        let event = json!({"method":"Runtime.bindingCalled","params":{"payload":"x"}});
        queue
            .push(&json!({"id":42,"result":{}}), usize::MAX, &[])
            .unwrap();
        assert!(queue.take().is_empty());
        for _ in 0..20_000 {
            queue.push(&event, 1, &[]).unwrap();
        }
        assert!(queue.push(&event, 1, &[]).is_err());
        assert_eq!(queue.take().len(), 20_000);
        assert!(queue.push(&event, 1, &[]).is_err());
        let mut queue = EventQueue::default();
        queue.push(&event, 8 * 1024 * 1024, &[]).unwrap();
        assert!(queue.push(&event, 1, &[]).is_err());
        let mut queue = EventQueue::default();
        queue.push(&event, 1, &[]).unwrap();
        assert_eq!(queue.take(), vec![event.clone()]);
        assert_eq!(queue.bytes, 0);
        queue.push(&event, 1, &[]).unwrap();
    }
    #[test]
    fn attached_target_messages_share_the_evidence_budget() {
        let mut queue = EventQueue::default();
        let reply = json!({"method":"Target.receivedMessageFromTarget","params":{"sessionId":"owned-session","message":"{\"id\":1,\"result\":{}}"}});
        let detached =
            json!({"method":"Target.detachedFromTarget","params":{"sessionId":"owned-session"}});
        queue.push(&reply, 7, &[]).unwrap();
        queue.push(&detached, 9, &[]).unwrap();
        assert_eq!(queue.take(), vec![reply.clone(), detached]);
        assert_eq!(queue.bytes, 0);
        assert!(queue.push(&reply, 8 * 1024 * 1024 + 1, &[]).is_err());
        assert!(queue.push(&reply, 1, &[]).is_err());
    }
}
