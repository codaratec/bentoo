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
pub struct Browser {
    process: Child,
    profile: PathBuf,
    owns_profile: bool,
    port: u16,
}
impl Browser {
    pub fn launch() -> io::Result<Self> {
        Self::launch_inner(None, false, None)
    }
    /// Launch Chrome against a caller-owned directory on disk so IndexedDB and
    /// WebCrypto keys survive closing and reopening the browser. The caller is
    /// responsible for removing that directory.
    pub fn launch_with_profile(profile: &Path) -> io::Result<Self> {
        if !profile.is_absolute() || !profile.is_dir() {
            return Err(invalid("browser profile must be an existing absolute directory"));
        }
        Self::launch_inner(None, false, Some(profile))
    }
    pub fn launch_with_proxy(proxy: &SocketAddr) -> io::Result<Self> {
        if !proxy.ip().is_loopback() || proxy.port() == 0 {
            return Err(invalid(
                "browser proxy must be an explicit loopback socket with a nonzero port",
            ));
        }
        Self::launch_inner(Some(proxy), false, None)
    }
    /// Launch through a loopback off-box proxy while writing a Chrome net log,
    /// so a rig can prove that no routed hostname was resolved by the engine.
    pub fn launch_with_netlog(proxy: &SocketAddr, netlog: &Path) -> io::Result<Self> {
        if !proxy.ip().is_loopback()
            || proxy.port() == 0
            || netlog.parent().is_none_or(|p| !p.is_dir())
        {
            return Err(invalid(
                "browser off-box launch needs an explicit loopback proxy and a writable log directory",
            ));
        }
        Self::launch_inner_with_extension(Some(proxy), false, None, Some(netlog), None)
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
        Self::launch_inner_with_extension(Some(proxy), true, extension, None, None)
    }
    fn launch_inner(
        proxy: Option<&SocketAddr>,
        extension_checks: bool,
        profile_override: Option<&Path>,
    ) -> io::Result<Self> {
        Self::launch_inner_with_extension(proxy, extension_checks, None, None, profile_override)
    }
    fn launch_inner_with_extension(
        proxy: Option<&SocketAddr>,
        extension_checks: bool,
        extension: Option<&Path>,
        netlog: Option<&Path>,
        profile_override: Option<&Path>,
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
        let owns_profile = profile_override.is_none();
        let profile = match profile_override {
            Some(path) => path.to_path_buf(),
            None => std::env::temp_dir().join(format!(
                "bentoo-native-browser-{}-{nonce}",
                std::process::id()
            )),
        };
        if owns_profile {
            fs::create_dir(&profile)?;
        }
        // A reused disk profile keeps the previous process's DevToolsActivePort;
        // remove it so a relaunch waits for its own live endpoint.
        let active_port = profile.join("DevToolsActivePort");
        let _ = fs::remove_file(&active_port);
        let mut command = Command::new(executable);
        command.args([
            "--headless=new",
            "--disable-gpu",
            "--no-first-run",
            "--no-default-browser-check",
            "--remote-debugging-port=0",
            "--allow-file-access-from-files",
            "--disable-background-timer-throttling",
            "--disable-backgrounding-occluded-windows",
            "--disable-renderer-backgrounding",
            "--disable-background-networking",
            "--disable-component-update",
            "--disable-sync",
            "--metrics-recording-only",
        ]);
        if extension.is_none() {
            command.arg("--disable-extensions");
        }
        if extension_checks {
            command.arg("--enable-unsafe-extension-debugging");
        }
        if let Some(netlog) = netlog {
            command.arg(format!("--log-net-log={}", netlog.display()));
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
            owns_profile,
            port: 0,
        };
        let until = Instant::now() + Duration::from_secs(20);
        loop {
            if let Ok(active) = fs::read_to_string(&active_port) {
                if let Some(port) = active.lines().next().and_then(|s| s.parse().ok()) {
                    let live = reqwest::blocking::Client::builder()
                        .timeout(Duration::from_millis(500))
                        .build()
                        .ok()
                        .and_then(|client| {
                            client
                                .get(format!("http://127.0.0.1:{port}/json/version"))
                                .send()
                                .ok()
                        })
                        .is_some();
                    if live {
                        browser.port = port;
                        return Ok(browser);
                    }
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
        let mut page = Self::connect_page(url)?;
        page.command("Browser.setDownloadBehavior", json!({"behavior":"deny"}))?;
        page.command("Page.addScriptToEvaluateOnNewDocument",json!({"source":"window.__nativeBlockedWebSockets=[];window.WebSocket=new Proxy(WebSocket,{construct(_target,args){window.__nativeBlockedWebSockets.push(String(args[0]));throw new DOMException('WebSocket blocked by the offline native check','NetworkError')}});"}))?;
        Ok(page)
    }
    /// Connect to an out-of-process sandboxed child frame (an OOPIF target with
    /// an opaque `about:srcdoc` origin the parent page cannot script).
    pub fn attach_frame(&self, url_prefix: &str) -> io::Result<Page> {
        let list = reqwest::blocking::get(format!("http://127.0.0.1:{}/json/list", self.port))
            .map_err(invalid)?
            .error_for_status()
            .map_err(invalid)?
            .text()
            .map_err(invalid)?;
        let targets: Value = serde_json::from_str(&list).map_err(invalid)?;
        let target = targets
            .as_array()
            .into_iter()
            .flatten()
            .find(|target| {
                target["type"] == "iframe"
                    && target["url"]
                        .as_str()
                        .is_some_and(|url| url.starts_with(url_prefix))
            })
            .ok_or_else(|| {
                let urls = targets
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|target| target["type"] == "iframe")
                    .filter_map(|target| target["url"].as_str())
                    .collect::<Vec<_>>();
                invalid(format!(
                    "expected sandboxed iframe target {url_prefix}, got {urls:?}"
                ))
            })?;
        let url = target["webSocketDebuggerUrl"]
            .as_str()
            .ok_or_else(|| invalid("sandboxed iframe target has no debugger URL"))?;
        Self::connect_page(url)
    }
    fn connect_page(url: &str) -> io::Result<Page> {
        let (socket, _) = tungstenite::connect(url).map_err(invalid)?;
        if let MaybeTlsStream::Plain(stream) = socket.get_ref() {
            stream.set_read_timeout(Some(Duration::from_secs(20)))?;
        }
        Ok(Page {
            socket,
            next_id: 0,
            exceptions: vec![],
            wasm_requests: vec![],
            file_chooser: None,
            file_chooser_seen: false,
            http_requests: vec![],
            allowed_http_prefix: None,
            mock_routes: vec![],
            mock_header_mode: false,
            mock_log: vec![],
            mock_hits: vec![],
            mock_refused: vec![],
            responder: None,
            events: EventQueue::default(),
            auto_dismiss_dialogs: false,
            accept_beforeunload: false,
            accept_dialogs: false,
            dialog_prompt: None,
        })
    }
    /// Wait for a newly opened popup page whose URL starts with `url_prefix`,
    /// excluding the caller's own target id, and attach a native CDP Page.
    /// URLs of every live `page` target, so a rig can prove a popup never
    /// opened (or capture one that did) without a context event stream.
    pub fn page_target_urls(&self) -> io::Result<Vec<String>> {
        Ok(self
            .page_targets()?
            .into_iter()
            .map(|(_, url)| url)
            .collect())
    }

    /// Every live page target as `(target_id, url)`.
    pub fn page_targets(&self) -> io::Result<Vec<(String, String)>> {
        let list = reqwest::blocking::get(format!("http://127.0.0.1:{}/json/list", self.port))
            .map_err(invalid)?
            .error_for_status()
            .map_err(invalid)?
            .text()
            .map_err(invalid)?;
        let targets: Value = serde_json::from_str(&list).map_err(invalid)?;
        Ok(targets
            .as_array()
            .map(|items| {
                items
                    .iter()
                    .filter(|t| t["type"] == "page")
                    .filter_map(|t| {
                        Some((
                            t["id"].as_str()?.to_string(),
                            t["url"].as_str().unwrap_or("").to_string(),
                        ))
                    })
                    .collect()
            })
            .unwrap_or_default())
    }

    /// The browser-level CDP WebSocket URL (for context-wide Fetch interception).
    pub fn debugger_url(&self) -> io::Result<String> {
        let version = reqwest::blocking::get(format!("http://127.0.0.1:{}/json/version", self.port))
            .map_err(invalid)?
            .error_for_status()
            .map_err(invalid)?
            .text()
            .map_err(invalid)?;
        let value: Value = serde_json::from_str(&version).map_err(invalid)?;
        value["webSocketDebuggerUrl"]
            .as_str()
            .map(str::to_string)
            .ok_or_else(|| invalid("Chrome returned no browser debugger URL"))
    }

    /// Attach a native CDP session to a known page target (e.g. a popup).
    pub fn attach_page(&self, id: &str) -> io::Result<Page> {
        let list = reqwest::blocking::get(format!("http://127.0.0.1:{}/json/list", self.port))
            .map_err(invalid)?
            .error_for_status()
            .map_err(invalid)?
            .text()
            .map_err(invalid)?;
        let targets: Value = serde_json::from_str(&list).map_err(invalid)?;
        let ws = targets
            .as_array()
            .into_iter()
            .flatten()
            .find(|target| target["type"] == "page" && target["id"] == id)
            .and_then(|target| target["webSocketDebuggerUrl"].as_str())
            .ok_or_else(|| invalid(format!("page target {id} is no longer available")))?;
        let mut page = Self::connect_page(ws)
            .map_err(|e| invalid(format!("attach page {id}: {e}")))?;
        page.command("Page.enable", json!({}))?;
        page.command("Runtime.enable", json!({}))?;
        page.command("Network.enable", json!({}))?;
        Ok(page)
    }

    pub fn wait_for_popup(
        &self,
        url_prefix: &str,
        exclude: &str,
        seconds: u64,
    ) -> io::Result<Page> {
        let client = reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(5))
            .build()
            .map_err(invalid)?;
        let until = Instant::now() + Duration::from_secs(seconds);
        loop {
            let list = client
                .get(format!("http://127.0.0.1:{}/json/list", self.port))
                .send()
                .map_err(invalid)?
                .error_for_status()
                .map_err(invalid)?
                .text()
                .map_err(invalid)?;
            let targets: Value = serde_json::from_str(&list).map_err(invalid)?;
            let found = targets.as_array().and_then(|targets| {
                targets.iter().find(|target| {
                    target["type"] == "page"
                        && target["id"].as_str() != Some(exclude)
                        && target["url"]
                            .as_str()
                            .is_some_and(|url| url.starts_with(url_prefix))
                        && target["webSocketDebuggerUrl"].is_string()
                })
            });
            if let Some(target) = found {
                let url = target["webSocketDebuggerUrl"]
                    .as_str()
                    .ok_or_else(|| invalid("popup target has no WebSocket URL"))?;
                let mut page = Self::connect_page(url)?;
                page.command("Page.enable", json!({}))?;
                page.command("Runtime.enable", json!({}))?;
                page.command("Page.bringToFront", json!({}))?;
                return Ok(page);
            }
            if Instant::now() >= until {
                return Err(invalid("timed out waiting for the speaker popup"));
            }
            thread::sleep(Duration::from_millis(100));
        }
    }
}
impl Drop for Browser {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
        // Only remove the unique directory this invocation created in the OS temp directory.
        if self.owns_profile
            && self.profile.parent() == Some(std::env::temp_dir().as_path())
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
/// A Rust-owned HTTP(S) response used by `Page::set_mock_routes` and
/// `Page::set_header_routes`. Headers are explicit so security-sensitive rigs
/// can serve the exact CSP, COOP and X-Frame-Options of the real origin.
#[derive(Clone, Debug)]
pub struct MockRoute {
    pub prefix: String,
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}
impl MockRoute {
    pub fn simple(
        prefix: impl Into<String>,
        status: u16,
        content_type: impl Into<String>,
        body: Vec<u8>,
    ) -> Self {
        Self {
            prefix: prefix.into(),
            status,
            headers: vec![
                ("Content-Type".into(), content_type.into()),
                ("Access-Control-Allow-Origin".into(), "*".into()),
                (
                    "Access-Control-Allow-Methods".into(),
                    "GET, POST, OPTIONS".into(),
                ),
                ("Access-Control-Allow-Headers".into(), "*".into()),
            ],
            body,
        }
    }
}
/// One intercepted request's method, Origin header and POST body.
#[derive(Clone, Debug)]
pub struct MockHit {
    pub url: String,
    pub method: String,
    pub origin: Option<String>,
    pub post_data: String,
}
/// A response computed at request time by a Rust-owned `Page::set_dynamic_routes` handler.
#[derive(Clone, Debug)]
pub struct DynamicResponse {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}
type DynamicResponder = Box<dyn FnMut(&MockHit) -> Option<DynamicResponse>>;
pub struct Page {
    socket: WebSocket<MaybeTlsStream<TcpStream>>,
    next_id: u64,
    exceptions: Vec<String>,
    wasm_requests: Vec<String>,
    file_chooser: Option<i64>,
    file_chooser_seen: bool,
    http_requests: Vec<String>,
    allowed_http_prefix: Option<String>,
    mock_routes: Vec<MockRoute>,
    mock_header_mode: bool,
    mock_log: Vec<String>,
    mock_hits: Vec<MockHit>,
    mock_refused: Vec<String>,
    responder: Option<DynamicResponder>,
    events: EventQueue,
    auto_dismiss_dialogs: bool,
    accept_beforeunload: bool,
    accept_dialogs: bool,
    dialog_prompt: Option<String>,
}
#[derive(Default)]
struct EventQueue {
    values: Vec<Value>,
    bytes: usize,
    overflow: bool,
}
impl EventQueue {
    fn push(&mut self, value: &Value, bytes: usize) -> io::Result<()> {
        if !matches!(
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
        ) {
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
    pub fn target_id(&mut self) -> io::Result<String> {
        let info = self.command("Target.getTargetInfo", json!({}))?;
        Ok(info["targetInfo"]["targetId"]
            .as_str()
            .unwrap_or("")
            .to_string())
    }
    /// Accept `beforeunload` and dismiss every other dialog — the mode the
    /// dash/browser rigs run in: leaving a dirty page must be allowed while an
    /// app alert still gets the dismissal a user's "cancel" would give.
    pub fn set_accept_beforeunload(&mut self, enabled: bool) {
        self.accept_beforeunload = enabled;
        if enabled {
            self.auto_dismiss_dialogs = true;
            self.accept_dialogs = false;
        }
    }

    pub fn set_auto_dismiss_dialogs(&mut self, enabled: bool) {
        self.auto_dismiss_dialogs = enabled;
    }
    pub fn set_accept_dialogs(&mut self, enabled: bool) {
        self.accept_dialogs = enabled;
        if !enabled {
            self.dialog_prompt = None;
        }
    }
    pub fn set_accept_prompt(&mut self, text: impl Into<String>) {
        self.accept_dialogs = true;
        self.dialog_prompt = Some(text.into());
    }
    pub fn take_events(&mut self) -> Vec<Value> {
        self.events.take()
    }
    pub fn clear_file_chooser(&mut self) {
        self.file_chooser = None;
        self.file_chooser_seen = false;
    }
    pub fn take_file_chooser(&mut self) -> Option<i64> {
        self.file_chooser.take()
    }
    pub fn take_file_chooser_event(&mut self) -> bool {
        std::mem::take(&mut self.file_chooser_seen)
    }
    pub fn allow_http_prefix(&mut self, prefix: &str) -> io::Result<()> {
        loopback_prefix(prefix)?;
        allow_server(self, prefix)
    }
    /// Serve intercepted HTTP(S) requests from Rust-owned in-memory routes.
    /// Every matched URL is recorded for egress assertions; everything else fails.
    pub fn set_mock_routes(
        &mut self,
        routes: Vec<(String, u16, String, Vec<u8>)>,
    ) -> io::Result<()> {
        let routes = routes
            .into_iter()
            .map(|(prefix, status, content_type, body)| {
                MockRoute::simple(prefix, status, content_type, body)
            })
            .collect();
        self.set_route_list(routes, false)
    }
    /// Serve intercepted HTTP(S) requests from a Rust-owned request handler.
    /// Headers are verbatim (for exact CSP/COOP/frame-ancestors proofs), and
    /// every request is recorded as a hit or a refusal for egress assertions.
    pub fn set_dynamic_routes(
        &mut self,
        responder: impl FnMut(&MockHit) -> Option<DynamicResponse> + 'static,
    ) -> io::Result<()> {
        self.mock_routes.clear();
        self.mock_header_mode = true;
        self.responder = Some(Box::new(responder));
        self.mock_hits.clear();
        self.mock_refused.clear();
        self.allowed_http_prefix = None;
        self.command(
            "Fetch.enable",
            json!({"patterns":[{"urlPattern":"*","requestStage":"Request"}]}),
        )?;
        Ok(())
    }
    fn set_route_list(&mut self, routes: Vec<MockRoute>, header_mode: bool) -> io::Result<()> {
        for route in &routes {
            if !(route.prefix.starts_with("http://") || route.prefix.starts_with("https://"))
                || !(100..=599).contains(&route.status)
            {
                return Err(invalid(
                    "mock route needs an absolute HTTP(S) prefix and a valid status",
                ));
            }
            for (name, value) in &route.headers {
                if name.is_empty() || name.contains(['\r', '\n', ':']) || value.contains(['\r', '\n'])
                {
                    return Err(invalid("mock route header contains invalid characters"));
                }
            }
        }
        self.mock_routes = routes;
        self.mock_header_mode = header_mode;
        self.mock_hits.clear();
        self.mock_refused.clear();
        self.allowed_http_prefix = None;
        self.command(
            "Fetch.enable",
            json!({"patterns":[{"urlPattern":"*","requestStage":"Request"}]}),
        )?;
        Ok(())
    }
    pub fn take_mock_log(&mut self) -> Vec<String> {
        std::mem::take(&mut self.mock_log)
    }
    pub fn take_route_hits(&mut self) -> Vec<MockHit> {
        std::mem::take(&mut self.mock_hits)
    }
    pub fn take_route_refused(&mut self) -> Vec<String> {
        std::mem::take(&mut self.mock_refused)
    }
    pub fn command(&mut self, method: &str, params: Value) -> io::Result<Value> {
        if self.events.overflow {
            return Err(invalid(
                "Chrome evidence queue overflowed; the proof is invalid",
            ));
        }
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
            self.events.push(&value, message.len())?;
            if (self.auto_dismiss_dialogs || self.accept_dialogs)
                && value["method"] == "Page.javascriptDialogOpening"
            {
                let is_beforeunload =
                    value["params"]["type"].as_str() == Some("beforeunload");
                let accept = self.accept_dialogs
                    || (self.accept_beforeunload && is_beforeunload);
                self.next_id += 1;
                let mut params = json!({"accept":accept});
                if self.accept_dialogs {
                    if let Some(text) = &self.dialog_prompt {
                        params["promptText"] = json!(text);
                    }
                }
                self.socket.send(Message::Text(json!({"id":self.next_id,"method":"Page.handleJavaScriptDialog","params":params}).to_string().into())).map_err(invalid)?;
            }
            if value["method"] == "Fetch.requestPaused" {
                let request = &value["params"]["request"];
                let url = request["url"].as_str().unwrap_or("");
                let request_id = value["params"]["requestId"].clone();
                if url.starts_with("file:") || url.starts_with("data:") || url.starts_with("blob:")
                {
                    self.next_id += 1;
                    self.socket
                        .send(Message::Text(
                            json!({"id":self.next_id,"method":"Fetch.continueRequest","params":{"requestId":request_id}})
                                .to_string()
                                .into(),
                        ))
                        .map_err(invalid)?;
                } else if self.mock_header_mode {
                    let hit = MockHit {
                        url: url.to_string(),
                        method: request["method"].as_str().unwrap_or("GET").to_string(),
                        origin: request["headers"].as_object().and_then(|headers| {
                            headers
                                .iter()
                                .find(|(name, _)| name.eq_ignore_ascii_case("origin"))
                                .and_then(|(_, value)| value.as_str())
                                .map(str::to_string)
                        }),
                        post_data: request["postData"].as_str().unwrap_or("").to_string(),
                    };
                    let matched = self
                        .mock_routes
                        .iter()
                        .find(|route| url.starts_with(&route.prefix))
                        .map(|route| DynamicResponse {
                            status: route.status,
                            headers: route.headers.clone(),
                            body: route.body.clone(),
                        })
                        .or_else(|| self.responder.as_mut().and_then(|responder| responder(&hit)));
                    if let Some(response) = matched {
                        self.mock_log.push(url.to_string());
                        self.mock_hits.push(hit);
                        let headers: Vec<Value> = response
                            .headers
                            .iter()
                            .map(|(name, value)| json!({"name":name,"value":value}))
                            .collect();
                        self.next_id += 1;
                        self.socket
                            .send(Message::Text(
                                json!({
                                    "id":self.next_id,
                                    "method":"Fetch.fulfillRequest",
                                    "params":{
                                        "requestId":request_id,
                                        "responseCode":response.status,
                                        "responseHeaders":headers,
                                        "body":STANDARD.encode(&response.body)
                                    }
                                })
                                .to_string()
                                .into(),
                            ))
                            .map_err(invalid)?;
                    } else {
                        self.mock_refused.push(url.to_string());
                        self.next_id += 1;
                        self.socket
                            .send(Message::Text(
                                json!({"id":self.next_id,"method":"Fetch.failRequest","params":{"requestId":request_id,"errorReason":"BlockedByClient"}})
                                    .to_string()
                                    .into(),
                            ))
                            .map_err(invalid)?;
                    }
                } else if let Some(route) = self
                    .mock_routes
                    .iter()
                    .find(|route| url.starts_with(&route.prefix))
                {
                    self.mock_log.push(url.to_string());
                    let headers: Vec<Value> = route
                        .headers
                        .iter()
                        .map(|(name, value)| json!({"name":name,"value":value}))
                        .collect();
                    self.next_id += 1;
                    self.socket
                        .send(Message::Text(
                            json!({
                                "id":self.next_id,
                                "method":"Fetch.fulfillRequest",
                                "params":{
                                    "requestId":request_id,
                                    "responseCode":route.status,
                                    "responseHeaders":headers,
                                    "body":STANDARD.encode(&route.body)
                                }
                            })
                            .to_string()
                            .into(),
                        ))
                        .map_err(invalid)?;
                } else {
                    let allowed = self
                        .allowed_http_prefix
                        .as_ref()
                        .is_some_and(|prefix| url.starts_with(prefix));
                    self.next_id += 1;
                    let action = if allowed {
                        "Fetch.continueRequest"
                    } else {
                        "Fetch.failRequest"
                    };
                    let mut params = json!({"requestId":request_id});
                    if !allowed {
                        params["errorReason"] = json!("BlockedByClient");
                    }
                    self.socket
                        .send(Message::Text(
                            json!({"id":self.next_id,"method":action,"params":params})
                                .to_string()
                                .into(),
                        ))
                        .map_err(invalid)?;
                }
            }
            if value["method"] == "Runtime.exceptionThrown" {
                self.exceptions
                    .push(value["params"]["exceptionDetails"].to_string());
            }
            if value["method"] == "Page.fileChooserOpened" {
                self.file_chooser = value["params"]["backendNodeId"].as_i64();
                self.file_chooser_seen = true;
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
            .push(&json!({"id":42,"result":{}}), usize::MAX)
            .unwrap();
        assert!(queue.take().is_empty());
        for _ in 0..20_000 {
            queue.push(&event, 1).unwrap();
        }
        assert!(queue.push(&event, 1).is_err());
        assert_eq!(queue.take().len(), 20_000);
        assert!(queue.push(&event, 1).is_err());
        let mut queue = EventQueue::default();
        queue.push(&event, 8 * 1024 * 1024).unwrap();
        assert!(queue.push(&event, 1).is_err());
        let mut queue = EventQueue::default();
        queue.push(&event, 1).unwrap();
        assert_eq!(queue.take(), vec![event.clone()]);
        assert_eq!(queue.bytes, 0);
        queue.push(&event, 1).unwrap();
    }
    #[test]
    fn attached_target_messages_share_the_evidence_budget() {
        let mut queue = EventQueue::default();
        let reply = json!({"method":"Target.receivedMessageFromTarget","params":{"sessionId":"owned-session","message":"{\"id\":1,\"result\":{}}"}});
        let detached =
            json!({"method":"Target.detachedFromTarget","params":{"sessionId":"owned-session"}});
        queue.push(&reply, 7).unwrap();
        queue.push(&detached, 9).unwrap();
        assert_eq!(queue.take(), vec![reply.clone(), detached]);
        assert_eq!(queue.bytes, 0);
        assert!(queue.push(&reply, 8 * 1024 * 1024 + 1).is_err());
        assert!(queue.push(&reply, 1).is_err());
    }
}
