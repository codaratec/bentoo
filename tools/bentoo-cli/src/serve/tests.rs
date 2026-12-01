// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
use super::*;
use std::{
    net::Shutdown,
    sync::atomic::{AtomicU64, Ordering},
};

static NEXT: AtomicU64 = AtomicU64::new(0);
struct Root(PathBuf);
impl Root {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "bentoo-preview-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        let root = Self(path.canonicalize().unwrap());
        for (name, bytes) in [
            (
                "home/local-preview/index.html",
                b"<!doctype html><html lang=\"en\">hub</html>".as_slice(),
            ),
            ("home/local-preview/preview.mjs", b"import './apps.mjs'"),
            (
                "home/local-preview/apps.mjs",
                b"export const PREVIEW_APPS = []",
            ),
            (
                "home/local-preview/catalogs.mjs",
                b"export const CATALOGS = {en:{}}",
            ),
            (".git/config", b"NEVER SERVE THIS"),
            ("README.md", b"NEVER SERVE THIS"),
            ("kernel/src/save.ts", b"NEVER SERVE THIS"),
        ] {
            root.put(name, bytes);
        }
        for app in APPS {
            root.put(
                &format!("{app}/dist-single/bentoo_{app}.bento.html"),
                format!("<!doctype html><script id=\"bento-doc\">{app}</script>").as_bytes(),
            );
        }
        root
    }
    fn put(&self, name: &str, bytes: &[u8]) {
        let path = self.0.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }
}
impl Drop for Root {
    fn drop(&mut self) {
        // This exact directory was created by this fixture, never supplied by
        // a caller. Assert ownership before recursive test-fixture cleanup.
        assert!(self
            .0
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("bentoo-preview-test-"));
        assert_eq!(
            self.0.parent().unwrap(),
            std::env::temp_dir().canonicalize().unwrap()
        );
        fs::remove_dir_all(&self.0).unwrap();
    }
}
struct Reply {
    head: String,
    body: Vec<u8>,
}
impl Reply {
    fn status(&self) -> u16 {
        self.head
            .split_whitespace()
            .nth(1)
            .unwrap()
            .parse()
            .unwrap()
    }
    fn length(&self) -> usize {
        self.head
            .lines()
            .find_map(|line| line.strip_prefix("Content-Length: "))
            .unwrap()
            .trim()
            .parse()
            .unwrap()
    }
}
fn request(root: &Path, bytes: &[u8]) -> Reply {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let root = root.to_path_buf();
    let worker = thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        connection(&root, stream).unwrap();
    });
    let mut client = TcpStream::connect(address).unwrap();
    client
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    client.write_all(bytes).unwrap();
    client.shutdown(Shutdown::Write).unwrap();
    let mut reply = Vec::new();
    client.read_to_end(&mut reply).unwrap();
    worker.join().unwrap();
    let end = reply
        .windows(4)
        .position(|bytes| bytes == b"\r\n\r\n")
        .unwrap();
    let reply = Reply {
        head: String::from_utf8(reply[..end].to_vec()).unwrap(),
        body: reply[end + 4..].to_vec(),
    };
    if !bytes.starts_with(b"HEAD ") {
        assert_eq!(
            reply.body.len(),
            reply.length(),
            "HTTP response body was truncated"
        );
    }
    reply
}
fn get(root: &Path, path: &str) -> Reply {
    request(
        root,
        format!("GET {path} HTTP/1.1\r\nHost: localhost\r\n\r\n").as_bytes(),
    )
}

#[test]
fn serves_exact_launcher_modules_and_all_eight_built_shells() {
    let root = Root::new();
    for path in [
        "/",
        "/index.html",
        "/preview.mjs",
        "/apps.mjs",
        "/catalogs.mjs",
    ] {
        let response = get(&root.0, path);
        let (relative, mime) = asset(path).unwrap();
        assert_eq!(response.status(), 200, "{path}");
        assert!(response.head.contains(&format!("Content-Type: {mime}")));
        assert_eq!(response.body, fs::read(root.0.join(relative)).unwrap());
        assert_eq!(response.length(), response.body.len());
        assert!(response.head.contains("Cache-Control: no-store"));
        assert!(response.head.contains("X-Content-Type-Options: nosniff"));
    }
    for app in APPS {
        let alias = format!("/{app}/bentoo_{app}.bento.html");
        let response = get(&root.0, &format!("/{app}/"));
        assert_eq!(response.status(), 200);
        assert_eq!(response.body, get(&root.0, &alias).body);
        assert!(String::from_utf8(response.body)
            .unwrap()
            .contains(&format!("id=\"bento-doc\">{app}")));
    }
}

#[test]
fn api_reports_current_build_availability_and_no_private_paths() {
    let root = Root::new();
    let all = get(&root.0, "/api/apps?refresh=1");
    assert!(all.head.contains("application/json; charset=utf-8"));
    let body = String::from_utf8(all.body).unwrap();
    assert_eq!(body.matches("\"available\":true").count(), 8);
    for app in APPS {
        assert!(body.contains(&format!(
            "{{\"id\":\"{app}\",\"url\":\"/{app}/\",\"available\":true}}"
        )));
    }
    fs::remove_file(root.0.join("dash/dist-single/bentoo_dash.bento.html")).unwrap();
    let missing = String::from_utf8(get(&root.0, "/api/apps").body).unwrap();
    assert!(missing.contains("\"id\":\"dash\",\"url\":\"/dash/\",\"available\":false"));
    let response = get(&root.0, "/dash/");
    assert_eq!(response.status(), 503);
    assert!(response.head.contains("no-store"));
    assert!(!String::from_utf8(response.body).unwrap().contains("npm"));
}

#[test]
fn rejects_non_routes_traversal_and_writes() {
    let root = Root::new();
    for path in [
        "/.git/config",
        "/README.md",
        "/kernel/src/save.ts",
        "/../README.md",
        "/%2e%2e/.git/config",
        "/type/../../.git/config",
        "/type/%2f../README.md",
        "/type/..\\..\\README.md",
        "/type",
        "/type/src/main.ts",
        "/C:/Windows/win.ini",
        "/does-not-exist",
    ] {
        let reply = get(&root.0, path);
        assert_eq!(reply.status(), 404, "{path}");
        assert!(!reply.body.windows(5).any(|v| v == b"NEVER"));
    }
    for method in ["POST", "PUT", "DELETE", "OPTIONS", "PATCH"] {
        let reply = request(
            &root.0,
            format!("{method} /type/ HTTP/1.1\r\nHost: localhost\r\nContent-Length: 4\r\n\r\ntest")
                .as_bytes(),
        );
        assert_eq!(reply.status(), 405);
        assert!(reply.head.contains("Allow: GET, HEAD"));
    }
}

#[test]
fn head_preserves_lengths_and_omits_every_response_body() {
    let root = Root::new();
    for path in [
        "/",
        "/catalogs.mjs",
        "/api/apps",
        "/type/",
        "/not-found",
        "/favicon.ico",
    ] {
        let get = get(&root.0, path);
        let head = request(
            &root.0,
            format!("HEAD {path} HTTP/1.1\r\nHost: localhost\r\n\r\n").as_bytes(),
        );
        assert_eq!(head.status(), get.status());
        assert_eq!(head.length(), get.length());
        assert!(head.body.is_empty());
    }
    fs::remove_file(root.0.join("mail/dist-single/bentoo_mail.bento.html")).unwrap();
    let head = request(&root.0, b"HEAD /mail/ HTTP/1.1\r\nHost: localhost\r\n\r\n");
    assert_eq!(head.status(), 503);
    assert!(head.body.is_empty());
}

#[test]
fn rejects_invalid_and_oversized_headers_without_request_smuggling() {
    let root = Root::new();
    for bytes in [
        b"GET /\r\n".as_slice(),
        b"GET / HTTP/2.0\r\nHost: local\r\n\r\n",
        b"GET / HTTP/1.1\r\n\r\n",
        b"GET / HTTP/1.1\r\nHost: a\r\nHost: b\r\n\r\n",
        b"GET / HTTP/1.1\r\n bad-header\r\n\r\n",
        b"GET http://example.com/ HTTP/1.1\r\nHost: local\r\n\r\n",
        b"GET / HTTP/1.1\r\nHost: local\0host\r\n\r\n",
    ] {
        assert_eq!(request(&root.0, bytes).status(), 400);
    }
    let large = format!(
        "GET / HTTP/1.1\r\nHost: local\r\nX-Huge: {}",
        "a".repeat(HEADER_LIMIT)
    );
    assert_eq!(request(&root.0, large.as_bytes()).status(), 431);
    let reply = request(
        &root.0,
        b"GET / HTTP/1.1\r\nHost: local\r\n\r\nGET /.git/config HTTP/1.1\r\nHost: local\r\n\r\n",
    );
    assert_eq!(reply.status(), 200);
    assert_eq!(
        reply.body,
        fs::read(root.0.join("home/local-preview/index.html")).unwrap()
    );
}

#[test]
fn oversized_requests_receive_complete_errors_before_clean_eof() {
    let root = Root::new();
    let large = format!(
        "GET / HTTP/1.1\r\nHost: local\r\nX-Huge: {}\r\n\r\n",
        "a".repeat(48 * 1024)
    );
    // Independent requests exercise the Windows close/reset race repeatedly;
    // no request is retried and read_to_end must return a clean EOF each time.
    for _ in 0..24 {
        let reply = request(&root.0, large.as_bytes());
        assert_eq!(reply.status(), 431);
        assert_eq!(reply.body, b"Request headers too large");
        assert_eq!(reply.body.len(), reply.length());
    }
}

#[test]
fn response_half_closes_without_waiting_indefinitely_for_client_eof() {
    let root = Root::new();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let path = root.0.clone();
    let started = Instant::now();
    let worker = thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        connection(&path, stream).unwrap();
    });
    let mut client = TcpStream::connect(address).unwrap();
    client
        .set_read_timeout(Some(Duration::from_secs(3)))
        .unwrap();
    client
        .write_all(b"GET / HTTP/1.1\r\nHost: local\r\n\r\n")
        .unwrap();
    // Intentionally keep this client's write half open. The response FIN must
    // still deliver EOF to the reader, and the worker's drain must expire.
    let mut reply = String::new();
    client.read_to_string(&mut reply).unwrap();
    assert!(reply.starts_with("HTTP/1.1 200 OK\r\n"));
    assert!(reply.ends_with("hub</html>"));
    worker.join().unwrap();
    assert!(started.elapsed() < Duration::from_secs(3));
}

#[test]
fn allows_only_loopback_hosts_and_unprivileged_or_automatic_ports() {
    let root = Root::new();
    assert!(
        PreviewServer::bind(&root.0, "127.0.0.1", 0)
            .unwrap()
            .local_addr()
            .unwrap()
            .port()
            > 0
    );
    for host in ["0.0.0.0", "192.168.1.1", "example.com", "::"] {
        assert!(PreviewServer::bind(&root.0, host, 0).is_err());
    }
    assert!(PreviewServer::bind(&root.0, "127.0.0.1", 80).is_err());
    assert!(PreviewServer::bind(&root.0.join("no-such-directory"), "127.0.0.1", 0).is_err());
}

#[test]
fn serves_repository_launcher_and_language_catalog_bytes_without_transforming() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap();
    let launcher = get(&root, "/");
    assert!(String::from_utf8(launcher.body)
        .unwrap()
        .contains("<html lang=\"en\">"));
    for name in ["apps.mjs", "catalogs.mjs", "preview.mjs"] {
        assert_eq!(
            get(&root, &format!("/{name}")).body,
            fs::read(root.join("home/local-preview").join(name)).unwrap()
        );
    }
    let metadata = fs::read_to_string(root.join("home/local-preview/apps.mjs")).unwrap();
    assert_eq!(metadata.matches("{ id: '").count(), APPS.len());
    for app in APPS {
        assert!(metadata.contains(&format!("{{ id: '{app}'")));
    }
}

#[cfg(unix)]
#[test]
fn refuses_allowlisted_symlinks_even_when_the_target_is_inside_the_repo() {
    let root = Root::new();
    let file = root.0.join("type/dist-single/bentoo_type.bento.html");
    fs::remove_file(&file).unwrap();
    std::os::unix::fs::symlink(root.0.join(".git/config"), file).unwrap();
    assert_eq!(get(&root.0, "/type/").status(), 503);
    assert!(String::from_utf8(get(&root.0, "/api/apps").body)
        .unwrap()
        .contains("\"id\":\"type\",\"url\":\"/type/\",\"available\":false"));
}
