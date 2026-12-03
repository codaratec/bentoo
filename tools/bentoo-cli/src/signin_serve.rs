// SPDX-License-Identifier: MIT
//! The sign-in worker's original local host, without a JavaScript server.
//! Worker routing/data is captured at startup; mapped public bytes are hot read.
#[path = "signin_serve/model.rs"]
mod model;
#[cfg(test)]
#[path = "signin_serve/oracle.rs"]
mod oracle;
#[cfg(test)]
#[path = "signin_serve/tests.rs"]
mod tests;
use crate::home_web_serve::{self as http, Headers};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    io::{self, Write},
    net::{Ipv4Addr, Shutdown, TcpListener, TcpStream},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc, Mutex,
    },
    thread::{self, JoinHandle},
    time::Duration,
};
pub const SOURCE: &str = "server/signin/local.mjs";
pub const SOURCE_PIN: &str = "d7cf479538669aa35593e55e361679141f33b3201c581fc995754311fc8d02c2";
pub const DEFAULT_PORT: u16 = 8789;
const MAX_ASSET: u64 = 64 * 1024 * 1024;
fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}
fn hash(bytes: impl AsRef<[u8]>) -> String {
    format!("{:x}", Sha256::digest(bytes.as_ref()))
}
fn at(root: &Path, relative: &str) -> PathBuf {
    relative.split('/').fold(root.to_path_buf(), |mut p, c| {
        p.push(c);
        p
    })
}
fn read(path: &Path, limit: u64) -> io::Result<Vec<u8>> {
    http::read_verified_file(path, limit)?.ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            format!("missing sign-in input: {}", path.display()),
        )
    })
}
#[derive(Clone, Debug, Serialize)]
pub struct SourceProof {
    pub source: &'static str,
    pub sha256: String,
    pub worker: PathBuf,
    pub worker_sha256: String,
    pub handler_approval_sha256: &'static str,
}
pub struct Options {
    pub dir: PathBuf,
    pub port: u16,
}
impl Options {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self {
            dir: dir.into(),
            port: DEFAULT_PORT,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Response {
    pub status: u16,
    pub headers: Headers,
    pub body: Vec<u8>,
}
/// A startup snapshot of the admitted worker, equivalent to siteHandler().
/// Asset files are deliberately excluded: assetsEnv reads them for each fetch.
pub struct Site {
    dir: PathBuf,
    worker: model::Worker,
    pub proof: SourceProof,
}
impl Site {
    pub fn load(root: &Path, dir: &Path) -> io::Result<Self> {
        let root = crate::native_file_ops::normalized_file_path(root)?;
        let dir = crate::native_file_ops::normalized_file_path(dir)?;
        let authority = read(&at(&root, SOURCE), 128 * 1024)?;
        let text = std::str::from_utf8(&authority).map_err(invalid)?;
        if hash(text.replace("\r\n", "\n")) != SOURCE_PIN {
            return Err(invalid(
                "complete original server/signin/local.mjs changed; review native host behavior",
            ));
        }
        let path = at(&dir, "src/worker.js");
        let bytes = read(&path, 256 * 1024)?;
        let worker = model::parse(std::str::from_utf8(&bytes).map_err(invalid)?)?;
        // Pin the worker directory at startup without requiring public/ or any
        // mapped asset to exist: assetsEnv treats missing files as ordinary 404s.
        crate::deck_assets::directory_identity(&dir)?;
        if read(&path, 256 * 1024)? != bytes || read(&at(&root, SOURCE), 128 * 1024)? != authority {
            return Err(invalid("sign-in sources changed during startup"));
        }
        Ok(Self {
            dir,
            worker,
            proof: SourceProof {
                source: SOURCE,
                sha256: hash(authority),
                worker: path,
                worker_sha256: hash(bytes),
                handler_approval_sha256: model::HANDLER_PIN,
            },
        })
    }
    fn answer(&self, status: u16, body: &[u8], kind: &str, head: bool) -> Response {
        Response {
            status,
            headers: self.worker.headers(kind),
            body: if head { vec![] } else { body.to_vec() },
        }
    }
    /// The original default worker, with an injectable ASSETS binding. An error
    /// from that binding is a 500; a non-success/missing asset is a 404.
    pub fn response_with_assets(
        &self,
        method: &str,
        url: &str,
        mut assets: impl FnMut(&reqwest::Url) -> io::Result<Option<Vec<u8>>>,
    ) -> io::Result<Response> {
        let head = method == "HEAD";
        if method != "GET" && !head {
            return Ok(self.answer(
                405,
                b"Method not allowed\n",
                "text/plain; charset=utf-8",
                false,
            ));
        }
        let url = reqwest::Url::parse(url).map_err(invalid)?;
        let Some((asset, kind)) = self.worker.files.get(url.path()) else {
            return Ok(self.answer(404, b"Not found\n", "text/plain; charset=utf-8", head));
        };
        let asset_url = match url.join(asset) {
            Ok(u) => u,
            Err(_) => {
                return Ok(self.answer(500, b"Server error\n", "text/plain; charset=utf-8", head))
            }
        };
        Ok(match assets(&asset_url) {
            Ok(Some(bytes)) if bytes.len() as u64 <= MAX_ASSET => {
                self.answer(200, &bytes, kind, head)
            }
            Ok(_) => self.answer(404, b"Not found\n", "text/plain; charset=utf-8", head),
            Err(_) => self.answer(500, b"Server error\n", "text/plain; charset=utf-8", head),
        })
    }
    pub fn response(&self, method: &str, url: &str) -> io::Result<Response> {
        self.response_with_assets(method, url, |url| {
            // assetsEnv catches every filesystem failure and returns a 404.
            // Safe native reads additionally refuse links/FIFOs and oversize
            // files; no URL host ever selects a network or filesystem root.
            Ok(self.asset(url).unwrap_or(None))
        })
    }
    fn asset(&self, url: &reqwest::Url) -> io::Result<Option<Vec<u8>>> {
        if !matches!(url.scheme(), "http" | "https") {
            return Ok(None);
        }
        let path = url.path();
        if path.contains("..") || path.contains(['\\', '\0', ':']) {
            return Ok(None);
        }
        let mut file = self.dir.join("public");
        for part in path.split('/').filter(|p| !p.is_empty()) {
            file.push(part);
        }
        http::read_verified_file(&file, MAX_ASSET)
    }
}
pub struct Server {
    pub url: String,
    pub proof: SourceProof,
    stop: Arc<AtomicBool>,
    active: Arc<Mutex<BTreeMap<u64, TcpStream>>>,
    accept: Option<JoinHandle<()>>,
    workers: Vec<JoinHandle<()>>,
}
impl Server {
    pub fn close(&mut self) -> io::Result<()> {
        self.stop.store(true, Ordering::Release);
        if let Ok(active) = self.active.lock() {
            for stream in active.values() {
                let _ = stream.shutdown(Shutdown::Both);
            }
        }
        let mut failed = false;
        if let Some(h) = self.accept.take() {
            failed |= h.join().is_err();
        }
        for h in self.workers.drain(..) {
            failed |= h.join().is_err();
        }
        if failed {
            Err(invalid("sign-in host thread panicked"))
        } else {
            Ok(())
        }
    }
}
impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.close();
    }
}
pub fn start(root: &Path, options: &Options) -> io::Result<Server> {
    let site = Arc::new(Site::load(root, &options.dir)?);
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, options.port))?;
    listener.set_nonblocking(true)?;
    let port = listener.local_addr()?.port();
    let stop = Arc::new(AtomicBool::new(false));
    let active = Arc::new(Mutex::new(BTreeMap::<u64, TcpStream>::new()));
    let (tx, rx) = mpsc::sync_channel::<(u64, TcpStream)>(16);
    let rx = Arc::new(Mutex::new(rx));
    let mut workers = vec![];
    for _ in 0..4 {
        let (rx, stop, active, site) = (rx.clone(), stop.clone(), active.clone(), site.clone());
        workers.push(thread::spawn(move || loop {
            let item = match rx.lock() {
                Ok(rx) => rx.recv(),
                Err(_) => break,
            };
            let (id, mut stream) = match item {
                Ok(item) => item,
                Err(_) => break,
            };
            // Accepted sockets must explicitly return to blocking mode on
            // platforms where they inherit the nonblocking listener state.
            let _ = stream.set_nonblocking(false);
            if !stop.load(Ordering::Acquire) {
                let _ = connection(&site, &mut stream);
            }
            let _ = stream.shutdown(Shutdown::Both);
            if let Ok(mut active) = active.lock() {
                active.remove(&id);
            }
        }));
    }
    let (flag, sockets) = (stop.clone(), active.clone());
    let accept = thread::spawn(move || {
        let mut id = 0u64;
        while !flag.load(Ordering::Acquire) {
            match listener.accept() {
                Ok((stream, peer)) => {
                    if !peer.ip().is_loopback() {
                        let _ = stream.shutdown(Shutdown::Both);
                        continue;
                    }
                    id = id.wrapping_add(1);
                    let copy = match stream.try_clone() {
                        Ok(s) => s,
                        Err(_) => continue,
                    };
                    if let Ok(mut active) = sockets.lock() {
                        active.insert(id, copy);
                    } else {
                        break;
                    }
                    match tx.try_send((id, stream)) {
                        Ok(()) => {}
                        Err(mpsc::TrySendError::Full((id, mut stream))) => {
                            let _ = stream.set_write_timeout(Some(Duration::from_millis(100)));
                            let _ =
                                http::respond_local(&mut stream, 503, &Headers::new(), &[], false);
                            if let Ok(mut active) = sockets.lock() {
                                active.remove(&id);
                            }
                        }
                        Err(mpsc::TrySendError::Disconnected(_)) => break,
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(5))
                }
                Err(_) => break,
            }
        }
    });
    Ok(Server {
        url: format!("http://127.0.0.1:{port}"),
        proof: site.proof.clone(),
        stop,
        active,
        accept: Some(accept),
        workers,
    })
}
fn connection(site: &Site, stream: &mut TcpStream) -> io::Result<()> {
    let req = match http::read_local_request(stream) {
        Ok(r) => r,
        Err(_) => return http::respond_local(stream, 400, &Headers::new(), &[], false),
    };
    let url = format!(
        "http://{}{}",
        req.headers.get("host").map_or("undefined", String::as_str),
        req.target
    );
    let response = match site.response(&req.method, &url) {
        Ok(r) => r,
        Err(_) => {
            return http::respond_local(stream, 400, &Headers::new(), &[], req.method == "HEAD")
        }
    };
    http::respond_local(
        stream,
        response.status,
        &response.headers,
        &response.body,
        req.method == "HEAD",
    )
}
pub fn handles(command: &str) -> bool {
    command == "signin-serve"
}
pub fn cli_options(args: &[String], default_root: &Path) -> io::Result<(PathBuf, Options, bool)> {
    if args.first().map(String::as_str) != Some("signin-serve") {
        return Err(invalid("expected signin-serve command"));
    }
    let mut root = default_root.to_path_buf();
    let mut dir = None;
    let mut port = None;
    let mut machine = false;
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--json" if !machine => machine = true,
            "--dir" | "--root" | "--port" => {
                let flag = &args[i];
                i += 1;
                let value = args
                    .get(i)
                    .filter(|s| !s.is_empty() && !s.starts_with("--"))
                    .ok_or_else(|| invalid(format!("{flag} needs a value")))?;
                match flag.as_str() {
                    "--root" => root = value.into(),
                    "--dir" => {
                        if dir.replace(PathBuf::from(value)).is_some() {
                            return Err(invalid("--dir repeated"));
                        }
                    }
                    _ => {
                        if port.replace(parse_port(value)?).is_some() {
                            return Err(invalid("port repeated"));
                        }
                    }
                }
            }
            value if !value.starts_with('-') => {
                if port.replace(parse_port(value)?).is_some() {
                    return Err(invalid("port repeated"));
                }
            }
            unknown => return Err(invalid(format!("unknown signin-serve option: {unknown}"))),
        }
        i += 1;
    }
    let root = crate::native_file_ops::normalized_file_path(&root)?;
    let dir = dir.map_or_else(
        || at(&root, "server/signin"),
        |p| if p.is_absolute() { p } else { root.join(p) },
    );
    Ok((
        root,
        Options {
            dir,
            port: port.unwrap_or(DEFAULT_PORT),
        },
        machine,
    ))
}
fn parse_port(text: &str) -> io::Result<u16> {
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return Err(invalid(
            "sign-in port must be an integer from 0 through 65535",
        ));
    }
    text.parse().map_err(invalid)
}
pub fn run(args: &[String], default_root: &Path) -> io::Result<()> {
    let (root, options, machine) = cli_options(args, default_root)?;
    let server = start(&root, &options)?;
    if machine {
        println!(
            "{}",
            serde_json::json!({"command":"signin-serve","url":server.url,"proof":server.proof,"loopback_only":true,"asset_reads":"hot","worker_reload":"startup"})
        );
    } else {
        println!("sign-in host (local, headers only): {}/", server.url);
    }
    io::stdout().flush()?;
    // Foreground CLI; embedded callers have a joined, bounded close operation.
    loop {
        thread::park();
    }
}
