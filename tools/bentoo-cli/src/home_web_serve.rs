// SPDX-License-Identifier: MIT
//! The three-origin local home/web server. No Node, publication or key discovery.
//! Trusted Rust handlers only construct response plans; waits belong to this
//! server so shutdown can cancel delays and gates. The CLI loads no handlers.
#[path = "home_web_serve/files.rs"]
mod files;
#[path = "home_web_serve/headers.rs"]
mod headers;
#[path = "home_web_serve/http.rs"]
mod http;
#[cfg(test)]
#[path = "home_web_serve/tests.rs"]
mod tests;

pub use headers::{headers_for, parse_headers, HeaderRule, Headers};

/// The bounded local HTTP adapter shared by the native development hosts.
/// This preserves the home server's existing request limits and drains (rather
/// than exposes) request bodies. It does not perform host or route admission.
#[derive(Clone, Debug, Serialize)]
pub(crate) struct LocalRequest {
    pub method: String,
    pub target: String,
    pub headers: Headers,
    pub raw_headers: Vec<(String, String)>,
}
pub(crate) fn read_local_request(stream: &mut std::net::TcpStream) -> io::Result<LocalRequest> {
    let (request, remaining, deadline) = http::request(stream, Site::Release)?;
    http::drain_body(stream, remaining, deadline)?;
    Ok(LocalRequest {
        method: request.method,
        target: request.target,
        headers: request.headers,
        raw_headers: request.raw_headers,
    })
}
pub(crate) fn validate_local_headers(headers: &Headers) -> io::Result<()> {
    headers::validate(headers)
}
pub(crate) fn respond_local(
    stream: &mut std::net::TcpStream,
    status: u16,
    headers: &Headers,
    body: &[u8],
    head: bool,
) -> io::Result<()> {
    http::respond(stream, status, headers, body, head)
}
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    io,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Condvar, Mutex,
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const SOURCE: &str = "home/web/serve.mjs";
const SOURCE_PIN: &str = "ba19ca6d54e1bc4f8cf19ff60b7ec0ef1460c4e7137be88a5c49ee062ad8c013";
const MAX_BODY: usize = 64 * 1024 * 1024;
const MAX_FILES: usize = 2048;
const MAX_MAP_BYTES: usize = 128 * 1024 * 1024;
const MAX_WAIT: Duration = Duration::from_secs(60);

/// A build-time input uses the same held/no-follow readers as the HTTP host.
/// Absence is distinct from a directory; no path or cache is ever created.
pub(crate) fn read_verified_file(path: &Path, limit: u64) -> io::Result<Option<Vec<u8>>> {
    if !path.is_absolute() {
        return Err(invalid("verified input paths must be absolute"));
    }
    let parent = files::deployment(
        path.parent()
            .ok_or_else(|| invalid("input has no parent directory"))?,
    )?;
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| invalid("input has no UTF8/WTF8-safe filename"))?;
    files::read_regular(&parent, name, limit)
}

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}

#[derive(Clone, Debug, Serialize)]
pub struct SourceProof {
    pub source: &'static str,
    pub sha256: String,
    pub normalized_approval_sha256: &'static str,
}
pub fn verify_source(root: &Path) -> io::Result<SourceProof> {
    let root = files::root(root)?;
    let bytes = files::read(&root, SOURCE, 128 * 1024)?
        .ok_or_else(|| invalid("original home/web server source missing"))?;
    let text = std::str::from_utf8(&bytes).map_err(invalid)?;
    if format!(
        "{:x}",
        Sha256::digest(text.replace("\r\n", "\n").as_bytes())
    ) != SOURCE_PIN
    {
        return Err(invalid("complete original home/web/serve.mjs changed; review the native server contract before updating its approval"));
    }
    Ok(SourceProof {
        source: SOURCE,
        sha256: format!("{:x}", Sha256::digest(&bytes)),
        normalized_approval_sha256: SOURCE_PIN,
    })
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Ports {
    pub library: u16,
    pub frame: u16,
    pub release: u16,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Site {
    Library,
    Frame,
    Release,
}
#[derive(Clone, Debug, Serialize)]
pub struct RequestObservation {
    pub site: Site,
    pub method: String,
    /// Original origin-form target, including its query string.
    pub target: String,
    /// Node's lower-case incoming header keys (duplicates joined with a comma).
    pub headers: Headers,
    /// Ordered original field names/values, retaining duplicates without loss.
    pub raw_headers: Vec<(String, String)>,
    pub at_unix_ms: u128,
}
impl RequestObservation {
    pub fn url(&self) -> String {
        format!(
            "http://{}{}",
            self.headers.get("host").map_or("", String::as_str),
            self.target
        )
    }
}
pub type Observer = Arc<dyn Fn(&RequestObservation) + Send + Sync>;
pub struct Options {
    pub dist: PathBuf,
    pub ports: Ports,
    pub releases: Option<PathBuf>,
    pub on_request: Option<Observer>,
}
impl Options {
    pub fn new(dist: impl Into<PathBuf>) -> Self {
        Self {
            dist: dist.into(),
            ports: Ports::default(),
            releases: None,
            on_request: None,
        }
    }
}

#[derive(Clone, Default)]
pub struct Gate {
    open: Arc<AtomicBool>,
}
impl Gate {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn release(&self) {
        self.open.store(true, Ordering::Release);
    }
    fn is_open(&self) -> bool {
        self.open.load(Ordering::Acquire)
    }
}
#[derive(Clone, Default)]
pub struct ResponsePlan {
    /// None reproduces the original map's null/undefined (404).
    pub body: Option<Vec<u8>>,
    pub delay: Duration,
    pub gate: Option<Gate>,
}
impl ResponsePlan {
    pub fn bytes(body: impl Into<Vec<u8>>) -> Self {
        Self {
            body: Some(body.into()),
            ..Self::default()
        }
    }
    pub fn delayed(body: impl Into<Vec<u8>>, delay: Duration) -> Self {
        Self {
            delay,
            ..Self::bytes(body)
        }
    }
    fn validate(&self) -> io::Result<()> {
        if self.body.as_ref().is_some_and(|b| b.len() > MAX_BODY) || self.delay > MAX_WAIT {
            return Err(invalid("release response plan exceeds body/delay budget"));
        }
        Ok(())
    }
}
/// This trusted callback must synchronously return a plan, never block or do IO.
/// Request-dependent plans preserve the old function seam without JS execution;
/// asynchronous work is represented by cancellable delay/gate plan fields.
pub type Handler = Arc<dyn Fn(&RequestObservation) -> io::Result<ResponsePlan> + Send + Sync>;
#[derive(Clone)]
enum Value {
    Plan(ResponsePlan),
    Handler(Handler),
}
impl Value {
    fn bytes(&self) -> usize {
        match self {
            Self::Plan(p) => p.body.as_ref().map_or(0, Vec::len),
            Self::Handler(_) => 0,
        }
    }
}
#[derive(Default)]
struct MapState {
    values: BTreeMap<String, Value>,
    bytes: usize,
}
#[derive(Clone, Default)]
pub struct ReleaseMap {
    state: Arc<Mutex<MapState>>,
}
impl ReleaseMap {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn set(&self, path: &str, body: impl Into<Vec<u8>>) -> io::Result<()> {
        self.set_plan(path, ResponsePlan::bytes(body))
    }
    pub fn set_slow(
        &self,
        path: &str,
        body: impl Into<Vec<u8>>,
        delay: Duration,
    ) -> io::Result<()> {
        self.set_plan(path, ResponsePlan::delayed(body, delay))
    }
    pub fn set_plan(&self, path: &str, plan: ResponsePlan) -> io::Result<()> {
        plan.validate()?;
        self.insert(path, Value::Plan(plan))
    }
    pub fn set_handler(&self, path: &str, handler: Handler) -> io::Result<()> {
        self.insert(path, Value::Handler(handler))
    }
    fn insert(&self, path: &str, value: Value) -> io::Result<()> {
        release_path(path)?;
        let mut s = self
            .state
            .lock()
            .map_err(|_| invalid("release map unavailable"))?;
        let size = s
            .bytes
            .saturating_sub(s.values.get(path).map_or(0, Value::bytes))
            .saturating_add(value.bytes());
        if size > MAX_MAP_BYTES || (!s.values.contains_key(path) && s.values.len() >= MAX_FILES) {
            return Err(invalid("release map budget exceeded"));
        }
        s.bytes = size;
        s.values.insert(path.into(), value);
        Ok(())
    }
    pub fn remove(&self, path: &str) -> io::Result<()> {
        release_path(path)?;
        let mut s = self
            .state
            .lock()
            .map_err(|_| invalid("release map unavailable"))?;
        if let Some(v) = s.values.remove(path) {
            s.bytes -= v.bytes();
        }
        Ok(())
    }
    fn plan(&self, path: &str, request: &RequestObservation) -> io::Result<ResponsePlan> {
        let value = self
            .state
            .lock()
            .map_err(|_| invalid("release map unavailable"))?
            .values
            .get(path)
            .cloned();
        let p = match value {
            Some(Value::Plan(p)) => p,
            Some(Value::Handler(h)) => {
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| h(request)))
                    .map_err(|_| invalid("trusted release planner panicked"))??
            }
            None => ResponsePlan::default(),
        };
        p.validate()?;
        Ok(p)
    }
}
fn release_path(path: &str) -> io::Result<()> {
    let relative = path
        .strip_prefix("/releases/")
        .ok_or_else(|| invalid("release map path must be under /releases/"))?;
    files::relative(relative)?;
    if path.len() > 4096 || path.contains(['?', '#', '%']) {
        return Err(invalid("release map path is not a canonical URL path"));
    }
    Ok(())
}

#[derive(Default)]
struct Log {
    values: Vec<RequestObservation>,
    bytes: usize,
    overflow: bool,
}
struct Shared {
    stop: AtomicBool,
    wake: Condvar,
    wait: Mutex<()>,
    log: Mutex<Log>,
    observer: Option<Observer>,
}
impl Shared {
    fn record(&self, request: RequestObservation) -> io::Result<()> {
        let len = serde_json::to_vec(&request).map_err(invalid)?.len();
        {
            let mut log = self
                .log
                .lock()
                .map_err(|_| invalid("request observations unavailable"))?;
            if log.overflow
                || log.values.len() >= 10_000
                || log.bytes.saturating_add(len) > 4 * 1024 * 1024
            {
                log.overflow = true;
                return Err(invalid("request observation budget exceeded"));
            }
            log.bytes += len;
            log.values.push(request.clone());
        }
        if let Some(observer) = &self.observer {
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| observer(&request)))
                .map_err(|_| invalid("trusted request observer panicked"))?;
        }
        Ok(())
    }
    fn wait_plan(&self, plan: &ResponsePlan) -> io::Result<()> {
        let start = std::time::Instant::now();
        let mut lock = self
            .wait
            .lock()
            .map_err(|_| invalid("server wait state unavailable"))?;
        loop {
            if self.stop.load(Ordering::Acquire) {
                return Err(invalid("server stopped during release response"));
            }
            let elapsed = start.elapsed();
            if elapsed >= plan.delay && plan.gate.as_ref().is_none_or(Gate::is_open) {
                return Ok(());
            }
            if elapsed >= MAX_WAIT {
                return Err(invalid("release response gate timed out"));
            }
            lock = self
                .wake
                .wait_timeout(lock, Duration::from_millis(10))
                .map_err(|_| invalid("server wait unavailable"))?
                .0;
        }
    }
}
pub struct Servers {
    pub library: String,
    pub frame: String,
    pub release: String,
    pub files: ReleaseMap,
    pub proof: SourceProof,
    shared: Arc<Shared>,
    servers: Vec<http::Server>,
}
impl Servers {
    pub fn observations(&self) -> io::Result<Vec<RequestObservation>> {
        let log = self
            .shared
            .log
            .lock()
            .map_err(|_| invalid("request observations unavailable"))?;
        if log.overflow {
            return Err(invalid(
                "request observation budget exceeded; evidence incomplete",
            ));
        }
        Ok(log.values.clone())
    }
    pub fn take_observations(&self) -> io::Result<Vec<RequestObservation>> {
        let mut log = self
            .shared
            .log
            .lock()
            .map_err(|_| invalid("request observations unavailable"))?;
        if log.overflow {
            return Err(invalid(
                "request observation budget exceeded; evidence incomplete",
            ));
        }
        log.bytes = 0;
        Ok(std::mem::take(&mut log.values))
    }
    pub fn stop(&mut self) -> io::Result<()> {
        self.shared.stop.store(true, Ordering::Release);
        self.shared.wake.notify_all();
        let mut error = None;
        for server in &mut self.servers {
            if let Err(e) = server.stop() {
                error.get_or_insert(e);
            }
        }
        error.map_or(Ok(()), Err)
    }
}
impl Drop for Servers {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}

pub fn release_dir(dir: &Path, map: &ReleaseMap) -> io::Result<()> {
    let root = files::root(dir)?;
    // Load once, matching original releaseDir, then permit map replacement.
    let mut pending = Vec::new();
    for app in std::fs::read_dir(&root)? {
        let app = app?;
        files::no_link(&std::fs::symlink_metadata(app.path())?)?;
        if !app.file_type()?.is_dir() {
            continue;
        }
        let app_name = app
            .file_name()
            .into_string()
            .map_err(|_| invalid("non-UTF8 release app name"))?;
        files::relative(&app_name)?;
        for file in std::fs::read_dir(app.path())? {
            let file = file?;
            let name = file
                .file_name()
                .into_string()
                .map_err(|_| invalid("non-UTF8 release filename"))?;
            let relative = format!("{app_name}/{name}");
            let body = files::read(&root, &relative, MAX_BODY as u64)?
                .ok_or_else(|| invalid("release directory changed while loading"))?;
            pending.push((format!("/releases/{relative}"), body));
            if pending.len() > MAX_FILES
                || pending.iter().map(|(_, b)| b.len()).sum::<usize>() > MAX_MAP_BYTES
            {
                return Err(invalid("release directory budget exceeded"));
            }
        }
    }
    for (path, body) in pending {
        map.set(&path, body)?;
    }
    Ok(())
}
pub fn free_ports(n: usize) -> io::Result<Vec<u16>> {
    if !(1..=16).contains(&n) {
        return Err(invalid("free_ports requires 1 through 16 ports"));
    }
    let sockets = (0..n)
        .map(|_| std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)))
        .collect::<io::Result<Vec<_>>>()?;
    sockets.iter().map(|s| Ok(s.local_addr()?.port())).collect()
}
pub fn start(root: &Path, options: &Options) -> io::Result<Servers> {
    start_with_map(root, options, ReleaseMap::new())
}
pub fn start_with_map(root: &Path, options: &Options, map: ReleaseMap) -> io::Result<Servers> {
    let proof = verify_source(root)?;
    let dist = files::deployment(&options.dist)?;
    files::deployment(&dist.join("library"))?;
    files::deployment(&dist.join("frame"))?;
    if let Some(dir) = &options.releases {
        release_dir(dir, &map)?;
    }
    let shared = Arc::new(Shared {
        stop: AtomicBool::new(false),
        wake: Condvar::new(),
        wait: Mutex::new(()),
        log: Mutex::new(Log::default()),
        observer: options.on_request.clone(),
    });
    let mut servers = Vec::new();
    for (site, port) in [
        (Site::Library, options.ports.library),
        (Site::Frame, options.ports.frame),
        (Site::Release, options.ports.release),
    ] {
        match http::Server::start(site, port, dist.clone(), shared.clone(), map.clone()) {
            Ok(server) => servers.push(server),
            Err(e) => {
                shared.stop.store(true, Ordering::Release);
                for s in &mut servers {
                    let _ = s.stop();
                }
                return Err(e);
            }
        }
    }
    Ok(Servers {
        library: format!("http://127.0.0.1:{}", servers[0].port),
        frame: format!("http://localhost:{}", servers[1].port),
        release: format!("http://127.0.0.1:{}", servers[2].port),
        files: map,
        proof,
        shared,
        servers,
    })
}

pub fn run(args: &[String], default_root: &Path) -> io::Result<()> {
    let (root, options) = cli_options(args, default_root)?;
    let server = start(&root, &options)?;
    println!(
        "library {}/   frame {}/frame.html   releases {}/releases/",
        server.library, server.frame, server.release
    );
    // Foreground process; the OS closes its owned sockets on Ctrl-C/termination.
    // Embedded callers use Servers::stop for explicit, joined cancellation.
    loop {
        std::thread::park();
    }
}
pub fn cli_options(args: &[String], default_root: &Path) -> io::Result<(PathBuf, Options)> {
    if args.first().map(String::as_str) != Some("home-web-serve") {
        return Err(invalid("expected home-web-serve command"));
    }
    let mut values = BTreeMap::new();
    let mut i = 1;
    while i < args.len() {
        let flag = args[i].as_str();
        if !matches!(
            flag,
            "--dist" | "--library" | "--frame" | "--releases" | "--release-port" | "--root"
        ) || values.contains_key(flag)
        {
            return Err(invalid(format!(
                "unknown or repeated home-web-serve option: {flag}"
            )));
        }
        let value = args
            .get(i + 1)
            .filter(|v| !v.starts_with("--") && !v.is_empty())
            .ok_or_else(|| invalid(format!("{flag} needs a value")))?;
        values.insert(flag, value.as_str());
        i += 2;
    }
    let root = files::root(
        &values
            .get("--root")
            .map_or_else(|| default_root.to_path_buf(), PathBuf::from),
    )?;
    let resolve = |s: &str| {
        let p = PathBuf::from(s);
        if p.is_absolute() {
            p
        } else {
            root.join(p)
        }
    };
    let mut options = Options::new(
        values
            .get("--dist")
            .map_or_else(|| root.join("home/web/dist"), |p| resolve(p)),
    );
    let port = |name, default| -> io::Result<u16> {
        values.get(name).map_or(Ok(default), |s| {
            if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
                return Err(invalid(format!("{name} needs a TCP port")));
            }
            s.parse::<u16>().map_err(invalid)
        })
    };
    options.ports = Ports {
        library: port("--library", 5310)?,
        frame: port("--frame", 5311)?,
        release: port("--release-port", 5312)?,
    };
    options.releases = values.get("--releases").map(|p| resolve(p));
    Ok((root, options))
}
