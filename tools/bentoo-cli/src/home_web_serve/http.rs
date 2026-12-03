// SPDX-License-Identifier: MIT
use super::*;
use std::{
    io::{Read, Write},
    net::{Ipv4Addr, Shutdown, TcpListener, TcpStream},
    sync::mpsc,
    thread::{self, JoinHandle},
    time::Instant,
};

pub(super) struct Server {
    pub port: u16,
    shared: Arc<Shared>,
    active: Arc<Mutex<BTreeMap<u64, TcpStream>>>,
    accept: Option<JoinHandle<()>>,
    workers: Vec<JoinHandle<()>>,
}
impl Server {
    pub fn start(
        site: Site,
        port: u16,
        dist: PathBuf,
        shared: Arc<Shared>,
        map: ReleaseMap,
    ) -> io::Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))?;
        listener.set_nonblocking(true)?;
        let port = listener.local_addr()?.port();
        let active = Arc::new(Mutex::new(BTreeMap::<u64, TcpStream>::new()));
        let (tx, rx) = mpsc::sync_channel::<(u64, TcpStream)>(16);
        let rx = Arc::new(Mutex::new(rx));
        let mut workers = vec![];
        for _ in 0..4 {
            let rx = rx.clone();
            let active = active.clone();
            let shared = shared.clone();
            let map = map.clone();
            let dist = dist.clone();
            workers.push(thread::spawn(move || loop {
                let item = match rx.lock() {
                    Ok(rx) => rx.recv(),
                    Err(_) => break,
                };
                let (id, mut stream) = match item {
                    Ok(s) => s,
                    Err(_) => break,
                };
                if !shared.stop.load(Ordering::Acquire) {
                    let _ = connection(site, port, &dist, &shared, &map, &mut stream);
                }
                let _ = stream.shutdown(Shutdown::Both);
                if let Ok(mut a) = active.lock() {
                    a.remove(&id);
                }
            }));
        }
        let state = shared.clone();
        let sockets = active.clone();
        let accept = thread::spawn(move || {
            let mut id = 0u64;
            while !state.stop.load(Ordering::Acquire) {
                match listener.accept() {
                    Ok((stream, peer)) => {
                        if !peer.ip().is_loopback() {
                            let _ = stream.shutdown(Shutdown::Both);
                            continue;
                        }
                        id = id.wrapping_add(1);
                        let copy = match stream.try_clone() {
                            Ok(c) => c,
                            Err(_) => continue,
                        };
                        if let Ok(mut a) = sockets.lock() {
                            a.insert(id, copy);
                        } else {
                            break;
                        }
                        match tx.try_send((id, stream)) {
                            Ok(()) => {}
                            Err(mpsc::TrySendError::Full((id, mut s))) => {
                                let _ = s.set_write_timeout(Some(Duration::from_millis(100)));
                                let _ = respond(&mut s, 503, &Headers::new(), &[], false);
                                if let Ok(mut a) = sockets.lock() {
                                    a.remove(&id);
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
        Ok(Self {
            port,
            shared,
            active,
            accept: Some(accept),
            workers,
        })
    }
    pub fn stop(&mut self) -> io::Result<()> {
        self.shared.stop.store(true, Ordering::Release);
        self.shared.wake.notify_all();
        if let Ok(sockets) = self.active.lock() {
            for socket in sockets.values() {
                let _ = socket.shutdown(Shutdown::Both);
            }
        }
        let mut failed = false;
        if let Some(accept) = self.accept.take() {
            failed |= accept.join().is_err();
        }
        for worker in self.workers.drain(..) {
            failed |= worker.join().is_err();
        }
        if failed {
            Err(invalid("home/web server thread panicked"))
        } else {
            Ok(())
        }
    }
}
impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}

pub(super) fn request(
    stream: &mut TcpStream,
    site: Site,
) -> io::Result<(RequestObservation, usize, Instant)> {
    stream.set_read_timeout(Some(Duration::from_millis(100)))?;
    stream.set_write_timeout(Some(Duration::from_secs(3)))?;
    let mut data = vec![];
    let mut chunk = [0u8; 2048];
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        if data.windows(4).any(|s| s == b"\r\n\r\n") {
            break;
        }
        if Instant::now() >= deadline {
            return Err(invalid("home/web request header timeout"));
        }
        match stream.read(&mut chunk) {
            Ok(0) => return Err(invalid("incomplete HTTP request")),
            Ok(n) => data.extend_from_slice(&chunk[..n]),
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
                ) =>
            {
                continue
            }
            Err(e) => return Err(e),
        }
        if data.len() > 16 * 1024 {
            return Err(invalid("HTTP request header budget exceeded"));
        }
    }
    let end = data.windows(4).position(|s| s == b"\r\n\r\n").unwrap();
    // Node represents HTTP header values as Latin-1, not UTF-8.
    let text = data[..end]
        .iter()
        .map(|b| char::from(*b))
        .collect::<String>();
    let mut lines = text.split("\r\n");
    let mut first = lines.next().unwrap_or("").split(' ');
    let method = first.next().unwrap_or("");
    let target = first.next().unwrap_or("");
    let version = first.next().unwrap_or("");
    if first.next().is_some()
        || !known_method(method)
        || !matches!(version, "HTTP/1.0" | "HTTP/1.1")
        || target.len() > 4096
        || !target.starts_with('/')
        || target.starts_with("//")
        || target.bytes().any(|b| b <= 0x20 || b >= 0x7f)
    {
        return Err(invalid("malformed HTTP request line"));
    }
    let mut headers = Headers::new();
    let mut raw_headers = Vec::new();
    let mut count = 0;
    for line in lines {
        count += 1;
        if count > 100 {
            return Err(invalid("HTTP request header count exceeded"));
        }
        let (name, value) = line
            .split_once(':')
            .ok_or_else(|| invalid("malformed HTTP header"))?;
        let original_name = name;
        let name = name.to_ascii_lowercase();
        let value = value.trim_matches([' ', '\t']);
        if !headers::token(&name) || !headers::value(value) {
            return Err(invalid("malformed HTTP header"));
        }
        if headers.contains_key(&name)
            && matches!(
                name.as_str(),
                "host" | "content-length" | "transfer-encoding"
            )
        {
            return Err(invalid("ambiguous HTTP request header"));
        }
        raw_headers.push((original_name.into(), value.into()));
        let separator = if name == "cookie" { "; " } else { ", " };
        headers
            .entry(name)
            .and_modify(|v: &mut String| {
                v.push_str(separator);
                v.push_str(value)
            })
            .or_insert(value.into());
    }
    if headers.contains_key("transfer-encoding") {
        return Err(invalid(
            "chunked request bodies are unsupported by the bounded home/web server",
        ));
    }
    let length = headers
        .get("content-length")
        .map_or(Ok(0), |v| v.parse::<usize>().map_err(invalid))?;
    if length > 1024 * 1024 {
        return Err(invalid("request body budget exceeded"));
    }
    let received = data.len().saturating_sub(end + 4);
    let remaining = length.saturating_sub(received);
    Ok((
        RequestObservation {
            site,
            method: method.into(),
            target: target.into(),
            headers,
            raw_headers,
            at_unix_ms: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_err(invalid)?
                .as_millis(),
        },
        remaining,
        deadline,
    ))
}
pub(super) fn drain_body(
    stream: &mut TcpStream,
    mut remaining: usize,
    deadline: Instant,
) -> io::Result<()> {
    let mut chunk = [0; 2048];
    while remaining > 0 {
        if Instant::now() >= deadline {
            return Err(invalid("HTTP request body timed out"));
        }
        let chunk_size = remaining.min(chunk.len());
        match stream.read(&mut chunk[..chunk_size]) {
            Ok(0) => return Err(invalid("incomplete HTTP request body")),
            Ok(n) => remaining -= n,
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
                ) =>
            {
                continue
            }
            Err(e) => return Err(e),
        }
    }
    Ok(())
}
fn known_method(method: &str) -> bool {
    // Node v23.6.0 deps/llhttp/include/llhttp.h HTTP_METHOD_MAP (35 HTTP
    // methods, excluding RTSP and HTTP/2 PRI). An arbitrary token is refused.
    // https://github.com/nodejs/node/blob/v23.6.0/deps/llhttp/include/llhttp.h
    matches!(
        method,
        "ACL"
            | "BIND"
            | "CHECKOUT"
            | "CONNECT"
            | "COPY"
            | "DELETE"
            | "GET"
            | "HEAD"
            | "LINK"
            | "LOCK"
            | "M-SEARCH"
            | "MERGE"
            | "MKACTIVITY"
            | "MKCALENDAR"
            | "MKCOL"
            | "MOVE"
            | "NOTIFY"
            | "OPTIONS"
            | "PATCH"
            | "POST"
            | "PROPFIND"
            | "PROPPATCH"
            | "PURGE"
            | "PUT"
            | "QUERY"
            | "REBIND"
            | "REPORT"
            | "SEARCH"
            | "SOURCE"
            | "SUBSCRIBE"
            | "TRACE"
            | "UNBIND"
            | "UNLINK"
            | "UNLOCK"
            | "UNSUBSCRIBE"
    )
}
fn connection(
    site: Site,
    port: u16,
    dist: &Path,
    shared: &Shared,
    map: &ReleaseMap,
    stream: &mut TcpStream,
) -> io::Result<()> {
    let (request, remaining, deadline) = match request(stream, site) {
        Ok(r) => r,
        Err(_) => return respond(stream, 400, &Headers::new(), &[], false),
    };
    let head = request.method == "HEAD";
    shared.record(request.clone())?;
    if drain_body(stream, remaining, deadline).is_err() {
        return respond(stream, 400, &Headers::new(), &[], head);
    }
    let allowed_host = match site {
        Site::Frame => format!("localhost:{port}"),
        _ => format!("127.0.0.1:{port}"),
    };
    if request
        .headers
        .get("host")
        .is_none_or(|h| h != &allowed_host)
    {
        return respond(stream, 421, &Headers::new(), &[], head);
    }
    let result = match site {
        Site::Release => release(map, shared, &request, stream),
        Site::Library | Site::Frame => site_response(site, dist, &request, stream),
    };
    // A malformed/unreadable deployment must never be served with missing CSP.
    if result.is_err() && !shared.stop.load(Ordering::Acquire) {
        let _ = respond(stream, 500, &Headers::new(), &[], head);
    }
    result
}
fn url_path(target: &str) -> io::Result<String> {
    let parsed = reqwest::Url::parse(&format!("http://x{target}")).map_err(invalid)?;
    Ok(parsed.path().into())
}
fn decode_path(path: &str) -> io::Result<String> {
    let bytes = path.as_bytes();
    let mut decoded = vec![];
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 2 >= bytes.len() {
                return Err(invalid("malformed URL encoding"));
            }
            let digit = |b: u8| (b as char).to_digit(16).map(|v| v as u8);
            let (a, b) = (
                digit(bytes[i + 1]).ok_or_else(|| invalid("malformed URL encoding"))?,
                digit(bytes[i + 2]).ok_or_else(|| invalid("malformed URL encoding"))?,
            );
            decoded.push(a * 16 + b);
            i += 3;
        } else {
            decoded.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(decoded).map_err(invalid)
}
fn site_response(
    site: Site,
    dist: &Path,
    request: &RequestObservation,
    stream: &mut TcpStream,
) -> io::Result<()> {
    let head = request.method == "HEAD";
    let directory = dist.join(if site == Site::Library {
        "library"
    } else {
        "frame"
    });
    let rules = match files::read(&directory, "_headers", 128 * 1024)? {
        Some(b) => parse_headers(&String::from_utf8_lossy(&b))?,
        None => vec![],
    };
    let p = decode_path(&url_path(&request.target)?)?;
    if !matches!(request.method.as_str(), "GET" | "HEAD") {
        return respond(stream, 405, &Headers::new(), &[], false);
    }
    let file = if p == "/" && site == Site::Library {
        "index.html"
    } else {
        p.strip_prefix('/').unwrap_or("")
    };
    let h = headers_for(&rules, &p);
    let body = if file.is_empty()
        || file.starts_with('_')
        || file.contains("..")
        || files::relative(file).is_err()
    {
        None
    } else {
        files::read(&directory, file, MAX_BODY as u64)?
    };
    match body {
        Some(body) => {
            let mut headers = Headers::from([("content-type".into(), content_type(file).into())]);
            headers.extend(h);
            respond(stream, 200, &headers, &body, head)
        }
        None => {
            if let Some(body) = files::read(&directory, "404.html", MAX_BODY as u64)? {
                let mut headers =
                    Headers::from([("content-type".into(), "text/html; charset=utf-8".into())]);
                headers.extend(h);
                respond(stream, 404, &headers, &body, head)
            } else {
                respond(stream, 404, &Headers::new(), &[], head)
            }
        }
    }
}
fn release(
    map: &ReleaseMap,
    shared: &Shared,
    request: &RequestObservation,
    stream: &mut TcpStream,
) -> io::Result<()> {
    let path = url_path(&request.target)?;
    // The original computes/awaits its function before the OPTIONS branch.
    let plan = if release_path(&path).is_ok() {
        map.plan(&path, request)?
    } else {
        ResponsePlan::default()
    };
    shared.wait_plan(&plan)?;
    let mut headers = Headers::from([
        ("access-control-allow-origin".into(), "*".into()),
        ("cache-control".into(), "no-store".into()),
    ]);
    if request.method == "OPTIONS" {
        return respond(stream, 204, &headers, &[], false);
    }
    match plan.body {
        None => respond(stream, 404, &headers, &[], request.method == "HEAD"),
        Some(body) => {
            headers.insert(
                "content-type".into(),
                if path.ends_with(".json") {
                    "application/json"
                } else {
                    "text/html"
                }
                .into(),
            );
            respond(stream, 200, &headers, &body, request.method == "HEAD")
        }
    }
}
fn content_type(path: &str) -> &'static str {
    match Path::new(path).extension().and_then(|e| e.to_str()) {
        Some("html") => "text/html; charset=utf-8",
        Some("json") => "application/json",
        Some("js") => "text/javascript",
        Some("webmanifest") => "application/manifest+json",
        Some("png") => "image/png",
        _ => "application/octet-stream",
    }
}
pub(super) fn respond(
    stream: &mut TcpStream,
    status: u16,
    headers: &Headers,
    body: &[u8],
    head: bool,
) -> io::Result<()> {
    headers::validate(headers)?;
    let reason = match status {
        200 => "OK",
        204 => "No Content",
        400 => "Bad Request",
        404 => "Not Found",
        405 => "Method Not Allowed",
        421 => "Misdirected Request",
        500 => "Internal Server Error",
        503 => "Service Unavailable",
        _ => return Err(invalid("unsupported HTTP status")),
    };
    let mut prefix = format!("HTTP/1.1 {status} {reason}\r\n");
    for (k, v) in headers {
        prefix.push_str(&format!("{k}: {v}\r\n"));
    }
    prefix.push_str(&format!(
        "content-length: {}\r\nconnection: close\r\n\r\n",
        if status == 204 { 0 } else { body.len() }
    ));
    // Names/framing are ASCII; validated values must retain Latin-1 wire bytes.
    let prefix = prefix.chars().map(|c| c as u8).collect::<Vec<_>>();
    stream.write_all(&prefix)?;
    if !head && status != 204 {
        stream.write_all(body)?;
    }
    stream.flush()
}
