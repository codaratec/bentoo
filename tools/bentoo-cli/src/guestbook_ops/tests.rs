// SPDX-License-Identifier: MIT
use super::*;
#[path = "oracle.rs"]
mod oracle;
use std::{
    fs,
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    thread,
    time::Duration,
};

const TOKEN: &str = "owned-fixture-admin-token-17";
struct Fixture {
    stage: crate::deck_assets::Stage,
    root: PathBuf,
    key: PathBuf,
    out: PathBuf,
    backup: PathBuf,
}
impl Fixture {
    fn new() -> Self {
        let stage =
            crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize().unwrap()).unwrap();
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .canonicalize()
            .unwrap();
        let key = stage.path.join("explicit-key.txt");
        fs::write(&key, format!("\u{feff}\u{00a0}{TOKEN}\r\n")).unwrap();
        let out = stage.path.join("archives");
        let backup = stage.path.join("write-evidence");
        Self {
            stage,
            root,
            key,
            out,
            backup,
        }
    }
    fn options(&self, base: reqwest::Url) -> options::Options {
        options::Options {
            root: self.root.clone(),
            base,
            key: self.key.clone(),
            out: self.out.clone(),
            backup: Some(self.backup.clone()),
            json: true,
        }
    }
}
#[derive(Clone, Debug)]
struct Request {
    method: String,
    target: String,
    authorization: String,
}
struct Reply {
    status: u16,
    body: Vec<u8>,
    location: Option<String>,
}
impl Reply {
    fn body(status: u16, body: impl Into<Vec<u8>>) -> Self {
        Self {
            status,
            body: body.into(),
            location: None,
        }
    }
}
struct Server {
    base: reqwest::Url,
    requests: Arc<Mutex<Vec<Request>>>,
    stop: Arc<AtomicBool>,
    worker: Option<thread::JoinHandle<()>>,
}
impl Server {
    fn new(mut handler: impl FnMut(&Request) -> Reply + Send + 'static) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let base =
            reqwest::Url::parse(&format!("http://{}/", listener.local_addr().unwrap())).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let requests = Arc::new(Mutex::new(Vec::new()));
        let thread_stop = Arc::clone(&stop);
        let records = Arc::clone(&requests);
        let worker = thread::spawn(move || {
            'accept: while !thread_stop.load(Ordering::Acquire) {
                let (mut socket, _) = match listener.accept() {
                    Ok(value) => value,
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(5));
                        continue;
                    }
                    Err(_) => break,
                };
                // Windows may inherit the listener's nonblocking mode. The
                // fixture polls accept only; header reads have a real deadline.
                socket.set_nonblocking(false).unwrap();
                socket
                    .set_read_timeout(Some(Duration::from_secs(3)))
                    .unwrap();
                socket
                    .set_write_timeout(Some(Duration::from_secs(3)))
                    .unwrap();
                let mut bytes = Vec::new();
                let mut byte = [0];
                while !bytes.ends_with(b"\r\n\r\n") {
                    match socket.read(&mut byte) {
                        Ok(0) if bytes.is_empty() => continue 'accept,
                        Ok(0) => panic!(
                            "nonempty partial HTTP request ended before its header terminator"
                        ),
                        Ok(_) => {}
                        Err(error) => panic!(
                            "HTTP fixture read failed within its unchanged 3s deadline: {error}"
                        ),
                    }
                    bytes.push(byte[0]);
                    assert!(bytes.len() <= 16 << 10);
                }
                let text = String::from_utf8(bytes).unwrap();
                let mut lines = text.split("\r\n");
                let mut first = lines.next().unwrap().split_whitespace();
                let method = first.next().unwrap().to_owned();
                let target = first.next().unwrap().to_owned();
                let authorization = lines
                    .filter_map(|line| line.split_once(':'))
                    .find(|(name, _)| name.eq_ignore_ascii_case("authorization"))
                    .map(|(_, value)| value.trim().to_string())
                    .unwrap_or_default();
                let request = Request {
                    method,
                    target,
                    authorization,
                };
                records.lock().unwrap().push(request.clone());
                assert!(records.lock().unwrap().len() <= 256);
                let reply = handler(&request);
                let mut headers = format!("HTTP/1.1 {} Fixture\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n", reply.status, reply.body.len());
                if let Some(location) = reply.location {
                    headers.push_str(&format!("Location: {location}\r\n"));
                }
                let _ = socket.write_all(headers.as_bytes());
                let _ = socket.write_all(b"\r\n");
                let _ = socket.write_all(&reply.body);
            }
        });
        Self {
            base,
            requests,
            stop,
            worker: Some(worker),
        }
    }
    fn records(&self) -> Vec<Request> {
        self.requests.lock().unwrap().clone()
    }
}
impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
#[test]
fn archive_fixture_empty_eof_connection_does_not_consume_an_http_request() {
    let server = Server::new(|_| Reply::body(200, b"{}".to_vec()));
    let empty =
        TcpStream::connect((server.base.host_str().unwrap(), server.base.port().unwrap())).unwrap();
    drop(empty);
    let auth = reqwest::header::HeaderValue::from_static("Bearer owned-fixture");
    let client = transport::Client::new(&server.base, auth).unwrap();
    let response = client.get("status", 100, true).unwrap();
    assert_eq!(response.status, 200);
    assert_eq!(response.body, b"{}");
    let requests = server.records();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].method, "GET");
    assert_eq!(requests[0].target, "/guestbook-admin/status");
}
fn succeeded(result: Result<Report>) -> Report {
    match result {
        Ok(report) => report,
        Err(error) => panic!("archive fixture failed: {}", error.message),
    }
}
fn failed(result: Result<Report>) -> Failure {
    match result {
        Ok(_) => panic!("archive fixture unexpectedly passed"),
        Err(error) => error,
    }
}

#[test]
fn archive_fixture_waits_for_delayed_headers_within_the_original_deadline() {
    let server = Server::new(|_| Reply::body(200, b"{}".to_vec()));
    let mut socket =
        TcpStream::connect((server.base.host_str().unwrap(), server.base.port().unwrap())).unwrap();
    socket
        .set_read_timeout(Some(Duration::from_secs(3)))
        .unwrap();
    // Give accept time to observe a connection before the first HTTP byte.
    thread::sleep(Duration::from_millis(30));
    write!(socket,"GET /guestbook-admin/status HTTP/1.1\r\nHost: owned-fixture\r\nAuthorization: Bearer {TOKEN}\r\nConnection: close\r\n\r\n").unwrap();
    let mut response = Vec::new();
    socket.read_to_end(&mut response).unwrap();
    assert!(response.starts_with(b"HTTP/1.1 200 Fixture\r\n"));
    assert!(response.ends_with(b"\r\n\r\n{}"));
    let requests = server.records();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].target, "/guestbook-admin/status");
    assert_eq!(requests[0].authorization, format!("Bearer {TOKEN}"));
}

#[test]
fn archive_key_admission_never_turns_unknown_keys_into_empty_success() {
    for key in [
        "epoch-1.bento.html",
        "archives/../owner",
        "archives/a/b",
        "archives/a%2fb",
        "archives/a?x",
        "archives/a#x",
        "archives/a\\b",
        "archives/CON.txt",
        "archives/a.",
        "archives/.hidden",
        "archives/中文.bento.html",
    ] {
        assert!(store::local_name(key).is_err(), "accepted {key}");
    }
    assert_eq!(
        store::local_name("archives/epoch-8-2026-07-22-19-15.bento.html").unwrap(),
        "epoch-8-2026-07-22-19-15.bento.html"
    );
    assert_eq!(
        store::local_name("archives/notes.bin").unwrap(),
        "notes.bin"
    );
}
#[test]
fn archive_authorities_are_fixed_complete_originals() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap();
    let authorities = source::Authorities::capture(&root).unwrap();
    assert_eq!(authorities.receipts().len(), 2);
    authorities.verify().unwrap();
}

#[test]
fn archive_real_http_preserves_order_duplicates_binary_and_initial_skip_semantics() {
    let fixture = Fixture::new();
    fs::create_dir(&fixture.out).unwrap();
    fs::write(
        fixture.out.join("already.bento.html"),
        b"existing bytes are deliberately not parsed",
    )
    .unwrap();
    let mut duplicate = 0;
    let server = Server::new(move |request| {
        match request.target.as_str() {
        "/guestbook-admin/status" => Reply::body(200, br#"{"archives":["archives/already.bento.html","archives/new.bento.html","archives/new.bento.html","archives/gone.bento.html","archives/raw.bin"],"cursor":"must-not-be-followed"}"#.to_vec()),
        "/guestbook-admin/archives/new.bento.html" => { duplicate += 1; Reply::body(200, if duplicate == 1 { vec![0, 255, 7] } else { vec![1, 0, 254, 8] }) },
        "/guestbook-admin/archives/gone.bento.html" => Reply::body(404, b"not found".to_vec()),
        "/guestbook-admin/archives/raw.bin" => Reply::body(200, vec![0, 17, 255]),
        _ => Reply::body(500, b"unapproved route".to_vec()),
    }
    });
    let options = fixture.options(server.base.clone());
    let report = succeeded(execute(&fixture.root, &options, &mut Hooks::default()));
    assert!(report.operation_complete);
    assert!(!report.all_available_mirrored);
    assert!(!report.existing_bytes_verified);
    assert_eq!(
        (
            report.daemon_archives,
            report.pulled,
            report.skipped_existing,
            report.total_archive_files
        ),
        (5, 3, 1, 2)
    );
    assert_eq!(report.http_skipped.len(), 1);
    assert_eq!(
        fs::read(fixture.out.join("new.bento.html")).unwrap(),
        vec![1, 0, 254, 8]
    );
    assert_eq!(
        fs::read(fixture.out.join("raw.bin")).unwrap(),
        vec![0, 17, 255]
    );
    assert_eq!(
        fs::read(fixture.out.join("already.bento.html")).unwrap(),
        b"existing bytes are deliberately not parsed"
    );
    let records = server.records();
    assert_eq!(
        records
            .iter()
            .map(|r| r.target.as_str())
            .collect::<Vec<_>>(),
        [
            "/guestbook-admin/status",
            "/guestbook-admin/archives/new.bento.html",
            "/guestbook-admin/archives/new.bento.html",
            "/guestbook-admin/archives/gone.bento.html",
            "/guestbook-admin/archives/raw.bin"
        ]
    );
    assert!(records.iter().all(|r| r.method == "GET"
        && r.authorization == format!("Bearer {TOKEN}")
        && !r.target.contains('?')));
    assert_eq!(
        fs::read_dir(&fixture.backup)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().starts_with("artifact-"))
            .count(),
        3
    );
    let public = serde_json::to_string(&report).unwrap();
    assert!(!public.contains(TOKEN));
    assert!(!public.contains("Bearer"));
    let second = succeeded(execute(&fixture.root, &options, &mut Hooks::default()));
    assert_eq!(
        (
            second.pulled,
            second.skipped_existing,
            second.total_archive_files
        ),
        (0, 4, 2)
    );
    assert!(!second.all_available_mirrored);
    assert_eq!(server.records().len(), 7); // second status + the still-missing404 only
    assert!(fixture.stage.path.exists());
}

#[test]
fn archive_status_errors_and_unknown_json_never_become_an_empty_success() {
    for (status, body) in [
        (401, format!("must not echo {TOKEN}").into_bytes()),
        (200, b"not JSON".to_vec()),
        (200, b"null".to_vec()),
        (200, br#"{"archives":"archives/a"}"#.to_vec()),
        (200, br#"{"archives":["archives/../owner"]}"#.to_vec()),
    ] {
        let fixture = Fixture::new();
        let server = Server::new(move |_| Reply::body(status, body.clone()));
        let failure = failed(execute(
            &fixture.root,
            &fixture.options(server.base.clone()),
            &mut Hooks::default(),
        ));
        assert!(!failure.report.operation_complete);
        assert!(!failure.report.all_available_mirrored);
        assert_eq!(failure.report.pulled, 0);
        assert_eq!(server.records().len(), 1);
        assert!(!failure.message.contains(TOKEN));
        assert!(!serde_json::to_string(&failure.report)
            .unwrap()
            .contains(TOKEN));
    }
    let fixture = Fixture::new();
    let server = Server::new(|_| Reply::body(200, b"\xef\xbb\xbf{\"archives\":null}".to_vec()));
    let report = succeeded(execute(
        &fixture.root,
        &fixture.options(server.base.clone()),
        &mut Hooks::default(),
    ));
    assert!(report.operation_complete && report.all_available_mirrored);
    assert_eq!(report.daemon_archives, 0);
}

#[test]
fn archive_key_aliases_and_uncertain_write_evidence_are_preserved_and_refused() {
    let fixture = Fixture::new();
    fs::create_dir(&fixture.out).unwrap();
    let alias = fixture.out.join("alias.bento.html");
    fs::hard_link(&fixture.key, &alias).unwrap();
    let before = fs::read(&fixture.key).unwrap();
    let server = Server::new(|_| Reply::body(500, b"must not connect".to_vec()));
    let failure = failed(execute(
        &fixture.root,
        &fixture.options(server.base.clone()),
        &mut Hooks::default(),
    ));
    assert!(failure.message.contains("alias"));
    assert!(server.records().is_empty());
    assert_eq!(fs::read(&alias).unwrap(), before);
    assert_eq!(fs::read(&fixture.key).unwrap(), before);
    let fixture = Fixture::new();
    let before = fs::read(&fixture.key).unwrap();
    let server = Server::new(|request| {
        if request.target == "/guestbook-admin/status" {
            Reply::body(200, br#"{"archives":["archives/new.bento.html"]}"#.to_vec())
        } else {
            Reply::body(200, b"downloaded public archive".to_vec())
        }
    });
    let options = fixture.options(server.base.clone());
    let mut hook = |target: &Path| fs::hard_link(&fixture.key, target);
    let failure = failed(execute(
        &fixture.root,
        &options,
        &mut Hooks {
            before_commit: Some(&mut hook),
        },
    ));
    assert!(failure.report.local_write_uncertain);
    assert!(!failure.report.operation_complete);
    assert_eq!(fs::read(&fixture.key).unwrap(), before);
    assert_eq!(
        fs::read(fixture.out.join("new.bento.html")).unwrap(),
        before
    );
    assert!(fixture
        .out
        .join(".bentoo-archive-pull.pending.json")
        .is_file());
    assert!(fs::read_dir(&fixture.backup)
        .unwrap()
        .filter_map(|entry| entry.ok())
        .any(|entry| entry.file_name().to_string_lossy().starts_with("artifact-")));
    let failure = failed(execute(&fixture.root, &options, &mut Hooks::default()));
    assert!(failure.message.contains("unresolved"));
    assert_eq!(server.records().len(), 2);
}

#[test]
fn archive_redirect_namespace_and_body_limits_are_closed() {
    let trap = Server::new(|_| Reply::body(200, b"must not be fetched".to_vec()));
    let location = trap.base.to_string();
    let redirect = Server::new(move |_| Reply {
        status: 302,
        body: vec![],
        location: Some(location.clone()),
    });
    let mut auth = reqwest::header::HeaderValue::from_static("Bearer owned-fixture");
    auth.set_sensitive(true);
    let client = transport::Client::new(&redirect.base, auth.clone()).unwrap();
    assert!(client.get("status", 100, true).is_err());
    assert!(trap.records().is_empty());
    let owner = Server::new(|request| {
        if request.target == "/guestbook-admin/status" {
            Reply {
                status: 302,
                body: vec![],
                location: Some("/guestbook-admin/owner".into()),
            }
        } else {
            Reply::body(500, b"unexpected owner access".to_vec())
        }
    });
    let client = transport::Client::new(&owner.base, auth.clone()).unwrap();
    assert!(client.get("status", 100, true).is_err());
    assert_eq!(owner.records().len(), 1);
    let large = Server::new(|_| Reply::body(200, b"12345".to_vec()));
    let client = transport::Client::new(&large.base, auth).unwrap();
    assert!(client.get("status", 4, true).is_err());
}

#[test]
fn archive_options_require_explicit_inputs_and_refuse_unknown_or_duplicate_variants() {
    let fixture = Fixture::new();
    for args in [
        vec!["guestbook-archive-pull"],
        vec![
            "guestbook-archive-pull",
            "--base",
            "https://example.test",
            "--json",
            "--json",
        ],
        vec!["guestbook-archive-pull", "--base", "http://example.test"],
        vec![
            "guestbook-archive-pull",
            "--base",
            "https://example.test/path",
        ],
        vec![
            "guestbook-archive-pull",
            "--base",
            "https://user:secret@example.test/",
        ],
        vec![
            "guestbook-archive-pull",
            "--base",
            "https://example.test?query=1",
        ],
        vec!["guestbook-archive-pull", "--dry"],
    ] {
        assert!(options::Options::parse(
            &args.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
            &fixture.root
        )
        .is_err());
    }
}
