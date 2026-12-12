// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Local read-only preview. Routes never derive filesystem paths from input.
use std::{
    fs::{self, File},
    io::{self, Read, Write},
    net::{IpAddr, Shutdown, SocketAddr, TcpListener, TcpStream},
    path::{Path, PathBuf},
    sync::{mpsc, Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

pub const APPS: [&str; 8] = [
    "type", "dash", "slides", "spaces", "draw", "form", "mail", "talk",
];
const HTML: &str = "text/html; charset=utf-8";
const JS: &str = "text/javascript; charset=utf-8";
const TEXT: &str = "text/plain; charset=utf-8";
const HEADER_LIMIT: usize = 16 * 1024;

pub fn serve(root: &Path, bind: &str, port: u16) -> io::Result<()> {
    let server = PreviewServer::bind(root, bind, port)?;
    let address = server.local_addr()?;
    println!("bentoo suite local preview: http://{address}/");
    for app in APPS {
        println!("  bentoo/{app}: http://{address}/{app}/");
    }
    io::stdout().flush()?;
    server.run()
}

pub struct PreviewServer {
    root: PathBuf,
    listener: TcpListener,
}

impl PreviewServer {
    pub fn bind(root: &Path, bind: &str, port: u16) -> io::Result<Self> {
        let address: IpAddr = bind.parse().map_err(|_| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "host must be a loopback IP address",
            )
        })?;
        if !address.is_loopback() || (port != 0 && port < 1024) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "choose a loopback host and port 1024 through 65535, or port 0",
            ));
        }
        let root = root.canonicalize()?;
        if !root.join("home/local-preview/index.html").is_file() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "repository root must contain home/local-preview/index.html; pass --root PATH",
            ));
        }
        Ok(Self {
            root,
            listener: TcpListener::bind(SocketAddr::new(address, port))?,
        })
    }

    pub fn local_addr(&self) -> io::Result<SocketAddr> {
        self.listener.local_addr()
    }

    pub fn run(self) -> io::Result<()> {
        // Bounded workers and queue prevent idle connections or a slow reader
        // from allocating unbounded threads. Every response closes its socket.
        let root = Arc::new(self.root);
        let (send, receive) = mpsc::sync_channel::<TcpStream>(32);
        let receive = Arc::new(Mutex::new(receive));
        for _ in 0..4 {
            let root = Arc::clone(&root);
            let receive = Arc::clone(&receive);
            thread::spawn(move || loop {
                let stream = match receive.lock().unwrap().recv() {
                    Ok(stream) => stream,
                    Err(_) => break,
                };
                let _ = connection(&root, stream);
            });
        }
        for stream in self.listener.incoming() {
            let stream = stream?;
            if let Err(mpsc::TrySendError::Full(mut stream)) = send.try_send(stream) {
                let _ = stream.set_write_timeout(Some(Duration::from_secs(1)));
                let result = response(
                    &mut stream,
                    503,
                    TEXT,
                    b"Preview is busy. Try again.",
                    false,
                    None,
                );
                if result.is_ok() {
                    finish_connection(&mut stream);
                }
            }
        }
        Ok(())
    }
}

fn asset(path: &str) -> Option<(String, &'static str)> {
    let launcher = match path {
        "/" | "/index.html" => Some(("index.html", HTML)),
        "/preview.mjs" => Some(("preview.mjs", JS)),
        "/apps.mjs" => Some(("apps.mjs", JS)),
        "/catalogs.mjs" => Some(("catalogs.mjs", JS)),
        _ => None,
    };
    if let Some((file, mime)) = launcher {
        return Some((format!("home/local-preview/{file}"), mime));
    }
    for app in APPS {
        let name = format!("bentoo_{app}.bento.html");
        if path == format!("/{app}/") || path == format!("/{app}/{name}") {
            return Some((format!("{app}/dist-single/{name}"), HTML));
        }
    }
    None
}

fn allowed_file(root: &Path, relative: &str) -> io::Result<File> {
    let mut path = root.to_path_buf();
    for component in Path::new(relative).components() {
        path.push(component);
        if fs::symlink_metadata(&path)?.file_type().is_symlink() {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "preview assets must not redirect through symbolic links",
            ));
        }
    }
    if !path.canonicalize()?.starts_with(root) {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "preview asset escapes the repository",
        ));
    }
    let file = File::open(path)?;
    if !file.metadata()?.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            "not a regular preview file",
        ));
    }
    Ok(file)
}

fn connection(root: &Path, mut stream: TcpStream) -> io::Result<()> {
    let result = respond_connection(root, &mut stream);
    if result.is_ok() {
        finish_connection(&mut stream);
    }
    result
}

fn finish_connection(stream: &mut TcpStream) {
    // Dropping a socket with unread request bytes can send RST on Windows,
    // discarding even a fully written HTTP error. Send FIN after the response
    // first, then drain a bounded amount while the peer consumes it and closes.
    // A client that never closes must not retain a worker indefinitely.
    if stream.flush().is_err() {
        return;
    }
    let _ = stream.shutdown(Shutdown::Write);
    let deadline = Instant::now() + Duration::from_millis(500);
    let mut drained = 0;
    let mut buffer = [0; 4096];
    while drained < 64 * 1024 {
        let Some(remaining) = deadline.checked_duration_since(Instant::now()) else {
            break;
        };
        if stream.set_read_timeout(Some(remaining)).is_err() {
            break;
        }
        match stream.read(&mut buffer) {
            Ok(0) | Err(_) => break,
            Ok(count) => drained += count,
        }
    }
}

fn respond_connection(root: &Path, stream: &mut TcpStream) -> io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(3)))?;
    stream.set_write_timeout(Some(Duration::from_secs(10)))?;
    let mut bytes = Vec::with_capacity(1024);
    let mut chunk = [0; 1024];
    loop {
        match stream.read(&mut chunk) {
            Ok(0) if bytes.is_empty() => return Ok(()),
            Ok(0) => return response(stream, 400, TEXT, b"Bad request", false, None),
            Ok(count) => bytes.extend_from_slice(&chunk[..count]),
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
                ) =>
            {
                return response(stream, 408, TEXT, b"Request timed out", false, None)
            }
            Err(error) => return Err(error),
        }
        if let Some(end) = bytes.windows(4).position(|part| part == b"\r\n\r\n") {
            bytes.truncate(end + 4);
            break;
        }
        if bytes.len() >= HEADER_LIMIT {
            return response(stream, 431, TEXT, b"Request headers too large", false, None);
        }
    }
    if bytes.len() > HEADER_LIMIT {
        return response(stream, 431, TEXT, b"Request headers too large", false, None);
    }
    let request = match std::str::from_utf8(&bytes) {
        Ok(request)
            if !request
                .bytes()
                .any(|byte| byte == 0 || (byte < 32 && !b"\r\n\t".contains(&byte))) =>
        {
            request
        }
        _ => return response(stream, 400, TEXT, b"Bad request", false, None),
    };
    let line = request.split("\r\n").next().unwrap_or("");
    let pieces: Vec<_> = line.split(' ').collect();
    if pieces.len() != 3
        || !matches!(pieces[2], "HTTP/1.0" | "HTTP/1.1")
        || !pieces[1].starts_with('/')
        || pieces[1].contains('#')
    {
        return response(stream, 400, TEXT, b"Bad request", false, None);
    }
    let head = pieces[0] == "HEAD";
    let mut hosts = 0;
    for line in request
        .split("\r\n")
        .skip(1)
        .filter(|line| !line.is_empty())
    {
        let Some((name, value)) = line.split_once(':') else {
            return response(stream, 400, TEXT, b"Bad request", head, None);
        };
        if name.is_empty() || !name.bytes().all(header_token) || value.contains(['\r', '\n']) {
            return response(stream, 400, TEXT, b"Bad request", head, None);
        }
        if name.eq_ignore_ascii_case("host") {
            hosts += 1;
            if hosts > 1 || value.trim().is_empty() {
                return response(stream, 400, TEXT, b"Bad request", head, None);
            }
        }
    }
    if pieces[2] == "HTTP/1.1" && hosts != 1 {
        return response(stream, 400, TEXT, b"Bad request", head, None);
    }
    if pieces[0] != "GET" && !head {
        return response(
            stream,
            405,
            TEXT,
            b"Method not allowed",
            false,
            Some("Allow: GET, HEAD\r\n"),
        );
    }
    let path = pieces[1].split('?').next().unwrap_or("");
    if path == "/favicon.ico" {
        return response(stream, 204, TEXT, b"", head, None);
    }
    if path == "/api/apps" {
        let apps: Vec<_> = APPS
            .iter()
            .map(|app| {
                let available =
                    allowed_file(root, &format!("{app}/dist-single/bentoo_{app}.bento.html"))
                        .is_ok();
                format!("{{\"id\":\"{app}\",\"url\":\"/{app}/\",\"available\":{available}}}")
            })
            .collect();
        return response(
            stream,
            200,
            "application/json; charset=utf-8",
            format!("[{}]", apps.join(",")).as_bytes(),
            head,
            None,
        );
    }
    let Some((relative, mime)) = asset(path) else {
        return response(stream, 404, TEXT, b"Not found", head, None);
    };
    match allowed_file(root, &relative) {
        Ok(mut file) => {
            headers(stream, 200, mime, file.metadata()?.len(), None)?;
            if !head {
                io::copy(&mut file, stream)?;
            }
            Ok(())
        }
        Err(_) => response(
            stream,
            503,
            TEXT,
            b"This app needs a local build. Build it with bentoo, then refresh.",
            head,
            None,
        ),
    }
}

fn headers(
    stream: &mut TcpStream,
    status: u16,
    mime: &str,
    length: u64,
    extra: Option<&str>,
) -> io::Result<()> {
    let reason = match status {
        200 => "OK",
        204 => "No Content",
        400 => "Bad Request",
        404 => "Not Found",
        405 => "Method Not Allowed",
        408 => "Request Timeout",
        431 => "Request Header Fields Too Large",
        _ => "Service Unavailable",
    };
    write!(stream, "HTTP/1.1 {status} {reason}\r\nContent-Type: {mime}\r\nContent-Length: {length}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n{}\r\n", extra.unwrap_or(""))
}
fn response(
    stream: &mut TcpStream,
    status: u16,
    mime: &str,
    body: &[u8],
    head: bool,
    extra: Option<&str>,
) -> io::Result<()> {
    headers(stream, status, mime, body.len() as u64, extra)?;
    if !head {
        stream.write_all(body)?;
    }
    Ok(())
}

fn header_token(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&byte)
}

#[cfg(test)]
mod tests;
