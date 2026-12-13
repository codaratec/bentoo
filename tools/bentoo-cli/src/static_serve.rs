// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Loopback-only static directory preview. It never lists a directory, follows
//! a symlink, or derives a path outside the canonical served root.
use std::{
    fs,
    io::{self, Read, Write},
    net::{IpAddr, SocketAddr, TcpListener, TcpStream},
    path::{Path, PathBuf},
    time::Duration,
};

const HEADER_LIMIT: usize = 16 * 1024;
const MAX_FILE: u64 = 64 * 1024 * 1024;

pub fn handles(command: &str) -> bool {
    command == "serve-dir"
}

struct Options {
    dir: PathBuf,
    host: IpAddr,
    port: u16,
}

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message.to_string())
}

fn parse(args: &[String]) -> io::Result<Options> {
    let mut dir = None;
    let mut host = None;
    let mut port = None;
    let mut at = 1;
    while at < args.len() {
        if matches!(args[at].as_str(), "--help" | "-h") {
            println!(
                "bentoo serve-dir --dir DIRECTORY --host IP --port PORT\n  Loopback-only static preview; no directory listing, symlinks or traversal."
            );
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "help printed"));
        }
        let value = args
            .get(at + 1)
            .filter(|v| !v.is_empty())
            .ok_or_else(|| invalid("option needs a value"))?;
        match args[at].as_str() {
            "--dir" => {
                if dir.is_some() {
                    return Err(invalid("repeated --dir"));
                }
                dir = Some(PathBuf::from(value));
            }
            "--host" => {
                if host.is_some() {
                    return Err(invalid("repeated --host"));
                }
                host = Some(
                    value
                        .parse::<IpAddr>()
                        .map_err(|_| invalid("--host must be an IP address"))?,
                );
            }
            "--port" => {
                if port.is_some() {
                    return Err(invalid("repeated --port"));
                }
                port = Some(
                    value
                        .parse::<u16>()
                        .map_err(|_| invalid("--port must be 1024-65535"))?,
                );
            }
            _ => return Err(invalid(format!("unknown serve-dir option {}", args[at]))),
        }
        at += 2;
    }
    let host = host.ok_or_else(|| invalid("serve-dir requires --host"))?;
    if !host.is_loopback() {
        return Err(invalid("serve-dir only binds a loopback host"));
    }
    let port = port.ok_or_else(|| invalid("serve-dir requires --port"))?;
    if port < 1024 {
        return Err(invalid("serve-dir requires port 1024-65535"));
    }
    Ok(Options {
        dir: dir.ok_or_else(|| invalid("serve-dir requires --dir"))?,
        host,
        port,
    })
}

pub fn run(args: &[String]) -> io::Result<()> {
    let options = match parse(args) {
        Ok(options) => options,
        Err(error)
            if error.kind() == io::ErrorKind::InvalidInput
                && args.iter().any(|a| matches!(a.as_str(), "--help" | "-h")) =>
        {
            return Ok(());
        }
        Err(error) => return Err(error),
    };
    serve(&options.dir, options.host, options.port)
}

fn canonical_root(dir: &Path) -> io::Result<PathBuf> {
    let mut observed = PathBuf::new();
    for component in dir.components() {
        observed.push(component.as_os_str());
        if let Ok(meta) = fs::symlink_metadata(&observed) {
            if meta.file_type().is_symlink() {
                return Err(invalid(
                    "serve-dir refuses a symlink in the served directory path",
                ));
            }
        }
    }
    let root = dir.canonicalize()?;
    if !root.is_dir() {
        return Err(invalid("serve-dir --dir must name a directory"));
    }
    Ok(root)
}

pub fn serve(dir: &Path, host: IpAddr, port: u16) -> io::Result<()> {
    if !host.is_loopback() || port < 1024 {
        return Err(invalid("serve-dir only binds loopback on port 1024-65535"));
    }
    let root = canonical_root(dir)?;
    let listener = TcpListener::bind(SocketAddr::new(host, port))?;
    println!("bento static preview: http://{}/", listener.local_addr()?);
    io::stdout().flush()?;
    for stream in listener.incoming() {
        let stream = stream?;
        let _ = respond(&root, stream);
    }
    Ok(())
}

fn percent_decode(value: &str) -> io::Result<String> {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] == b'%' {
            let pair = bytes
                .get(at + 1..at + 3)
                .ok_or_else(|| invalid("truncated percent escape"))?;
            let hex = std::str::from_utf8(pair).map_err(|_| invalid("invalid percent escape"))?;
            out.push(u8::from_str_radix(hex, 16).map_err(|_| invalid("invalid percent escape"))?);
            at += 3;
        } else {
            out.push(bytes[at]);
            at += 1;
        }
    }
    String::from_utf8(out).map_err(|_| invalid("request path is not UTF-8"))
}

fn resolve(root: &Path, target: &str) -> io::Result<Option<PathBuf>> {
    let raw = target.split('?').next().unwrap_or("");
    if !raw.starts_with('/') {
        return Err(invalid("request target must be an absolute path"));
    }
    let decoded = percent_decode(raw.trim_start_matches('/'))?;
    let mut path = root.to_path_buf();
    for part in decoded.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".."
            || part.contains('\\')
            || part.contains('\0')
            || part.contains('\r')
            || part.contains('\n')
        {
            return Err(invalid("request path escapes the served directory"));
        }
        path.push(part);
        if let Ok(meta) = fs::symlink_metadata(&path) {
            if meta.file_type().is_symlink() {
                return Err(invalid("request path follows a symlink"));
            }
        }
    }
    if path.is_dir() {
        path.push("index.html");
        if let Ok(meta) = fs::symlink_metadata(&path) {
            if meta.file_type().is_symlink() {
                return Err(invalid("index follows a symlink"));
            }
        }
    }
    if !path.exists() {
        return Ok(None);
    }
    if !path.canonicalize()?.starts_with(root) {
        return Err(invalid("request path escapes the served directory"));
    }
    if !path.is_file() {
        return Ok(None);
    }
    Ok(Some(path))
}

fn mime(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "html" | "htm" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" | "map" => "application/json; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "wasm" => "application/wasm",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "txt" | "md" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

fn result(
    stream: &mut TcpStream,
    status: &str,
    body: &[u8],
    content_type: &str,
    head: bool,
) -> io::Result<()> {
    let header = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(header.as_bytes())?;
    if !head {
        stream.write_all(body)?;
    }
    stream.flush()
}

fn respond(root: &Path, mut stream: TcpStream) -> io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(3)))?;
    stream.set_write_timeout(Some(Duration::from_secs(10)))?;
    let mut bytes = Vec::with_capacity(1024);
    let mut chunk = [0u8; 1024];
    loop {
        match stream.read(&mut chunk) {
            Ok(0) if bytes.is_empty() => return Ok(()),
            Ok(0) => break,
            Ok(count) => bytes.extend_from_slice(&chunk[..count]),
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
                ) =>
            {
                return result(
                    &mut stream,
                    "408 Request Timeout",
                    b"Request timed out",
                    "text/plain; charset=utf-8",
                    false,
                )
            }
            Err(error) => return Err(error),
        }
        if bytes
            .windows(4)
            .position(|part| part == b"\r\n\r\n")
            .is_some()
        {
            break;
        }
        if bytes.len() >= HEADER_LIMIT {
            return result(
                &mut stream,
                "431 Request Header Fields Too Large",
                b"Request headers too large",
                "text/plain; charset=utf-8",
                false,
            );
        }
    }
    let request = String::from_utf8_lossy(&bytes);
    let line = request.lines().next().unwrap_or("");
    let mut parts = line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let target = parts.next().unwrap_or("");
    let head = method == "HEAD";
    if !matches!(method, "GET" | "HEAD") {
        return result(
            &mut stream,
            "405 Method Not Allowed",
            b"Method not allowed",
            "text/plain; charset=utf-8",
            false,
        );
    }
    match resolve(root, target) {
        Ok(Some(path)) => {
            let meta = fs::metadata(&path)?;
            if meta.len() > MAX_FILE {
                return result(
                    &mut stream,
                    "413 Content Too Large",
                    b"File is too large",
                    "text/plain; charset=utf-8",
                    head,
                );
            }
            let mut body = Vec::with_capacity(meta.len() as usize);
            fs::File::open(&path)?.read_to_end(&mut body)?;
            result(&mut stream, "200 OK", &body, mime(&path), head)
        }
        Ok(None) => result(
            &mut stream,
            "404 Not Found",
            b"Not found",
            "text/plain; charset=utf-8",
            head,
        ),
        Err(_) => result(
            &mut stream,
            "403 Forbidden",
            b"Forbidden",
            "text/plain; charset=utf-8",
            head,
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_only_accept_loopback_and_a_bounded_port() {
        let args = |values: &[&str]| values.iter().map(|v| (*v).to_owned()).collect::<Vec<_>>();
        let ok = parse(&args(&[
            "serve-dir",
            "--dir",
            "site",
            "--host",
            "127.0.0.1",
            "--port",
            "4174",
        ]))
        .unwrap();
        assert_eq!(ok.port, 4174);
        for values in [
            vec![
                "serve-dir",
                "--dir",
                "site",
                "--host",
                "0.0.0.0",
                "--port",
                "4174",
            ],
            vec![
                "serve-dir",
                "--dir",
                "site",
                "--host",
                "127.0.0.1",
                "--port",
                "80",
            ],
            vec![
                "serve-dir",
                "--dir",
                "site",
                "--host",
                "not-an-ip",
                "--port",
                "4174",
            ],
            vec!["serve-dir", "--dir", "site", "--host", "127.0.0.1"],
            vec![
                "serve-dir",
                "--dir",
                "site",
                "--host",
                "127.0.0.1",
                "--port",
                "4174",
                "--port",
                "4175",
            ],
        ] {
            assert!(parse(&args(&values)).is_err(), "{values:?}");
        }
    }

    #[test]
    fn resolution_refuses_traversal_symlinks_and_directory_listing() {
        let root = std::env::temp_dir().join(format!(
            "bento-static-serve-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let nested = root.join("nested");
        fs::create_dir_all(&nested).unwrap();
        fs::write(root.join("index.html"), "root").unwrap();
        fs::write(nested.join("index.html"), "nested").unwrap();
        let root = canonical_root(&root).unwrap();
        assert_eq!(
            resolve(&root, "/").unwrap().unwrap(),
            root.join("index.html")
        );
        assert_eq!(
            resolve(&root, "/nested/?x=1").unwrap().unwrap(),
            root.join("nested").join("index.html")
        );
        for target in [
            "/../secret",
            "/%2e%2e/secret",
            "/nested/../../x",
            "/a\\b",
            "/%zz",
            "/missing",
        ] {
            if target == "/missing" {
                assert!(resolve(&root, target).unwrap().is_none());
            } else {
                assert!(resolve(&root, target).is_err(), "{target}");
            }
        }
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn mime_table_covers_the_local_preview_formats() {
        assert_eq!(mime(Path::new("a.mjs")), "text/javascript; charset=utf-8");
        assert_eq!(mime(Path::new("a.bento.html")), "text/html; charset=utf-8");
        assert_eq!(mime(Path::new("a.wasm")), "application/wasm");
        assert_eq!(mime(Path::new("a.unknown")), "application/octet-stream");
    }
}
