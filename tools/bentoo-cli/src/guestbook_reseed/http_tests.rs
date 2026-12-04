// SPDX-License-Identifier: MIT
use super::*;
#[path = "oracle.rs"]
mod oracle;
use std::{
    collections::BTreeMap,
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    thread,
    time::Duration,
};

const TOKEN: &str = "owned-reseed-admin-token-18";
struct Fixture {
    stage: crate::deck_assets::Stage,
    key: PathBuf,
    fresh: PathBuf,
}
impl Fixture {
    fn new() -> Self {
        let stage =
            crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize().unwrap()).unwrap();
        let key = stage.path.join("explicit-key.txt");
        let fresh = stage.path.join("explicit-shell.html");
        fs::write(&key, format!("\u{feff}\u{00a0}{TOKEN}\r\n")).unwrap();
        fs::write(
            &fresh,
            shell(&json!({"format":"bento/slides","docId":"starter"}), "fresh"),
        )
        .unwrap();
        Self { stage, key, fresh }
    }
    fn options(&self, base: reqwest::Url, dry: bool) -> options::Options {
        options::Options {
            root: root(),
            base,
            key: self.key.clone(),
            shell: self.fresh.clone(),
            dry,
            json: true,
        }
    }
}
#[derive(Clone, Debug)]
struct Request {
    method: String,
    target: String,
    headers: BTreeMap<String, String>,
    body: Vec<u8>,
}
struct Reply {
    status: u16,
    body: Vec<u8>,
    location: Option<String>,
}
impl Reply {
    fn new(status: u16, body: impl Into<Vec<u8>>) -> Self {
        Self {
            status,
            body: body.into(),
            location: None,
        }
    }
    fn redirect(status: u16, location: String) -> Self {
        Self {
            status,
            body: vec![],
            location: Some(location),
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
        let stopping = Arc::clone(&stop);
        let records = Arc::clone(&requests);
        let worker = thread::spawn(move || {
            'accept: while !stopping.load(Ordering::Acquire) {
                let (mut socket, _) = match listener.accept() {
                    Ok(value) => value,
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(5));
                        continue;
                    }
                    Err(e) => panic!("owned HTTP accept failed: {e}"),
                };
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
                        Ok(0) => panic!("partial HTTP request ended before its header terminator"),
                        Ok(_) => bytes.push(byte[0]),
                        Err(e) => panic!(
                            "HTTP fixture header read failed within its original 3s timeout: {e}"
                        ),
                    }
                    assert!(bytes.len() <= 16 << 10);
                }
                let text = String::from_utf8(bytes).unwrap();
                let mut lines = text.split("\r\n");
                let mut first = lines.next().unwrap().split_whitespace();
                let method = first.next().unwrap().to_owned();
                let target = first.next().unwrap().to_owned();
                let headers: BTreeMap<String, String> = lines
                    .filter_map(|s| s.split_once(':'))
                    .map(|(k, v)| (k.to_ascii_lowercase(), v.trim().to_owned()))
                    .collect();
                let length = headers
                    .get("content-length")
                    .map_or(0, |s| s.parse::<usize>().unwrap());
                assert!(length <= SHELL_LIMIT);
                let mut body = vec![0; length];
                socket.read_exact(&mut body).unwrap();
                let request = Request {
                    method,
                    target,
                    headers,
                    body,
                };
                records.lock().unwrap().push(request.clone());
                assert!(records.lock().unwrap().len() <= 64);
                let reply = handler(&request);
                let location = reply
                    .location
                    .as_ref()
                    .map_or(String::new(), |s| format!("Location: {s}\r\n"));
                let header = format!("HTTP/1.1 {} Fixture\r\nContent-Length: {}\r\n{location}Connection: close\r\n\r\n", reply.status, reply.body.len());
                socket.write_all(header.as_bytes()).unwrap();
                // A deliberately over-budget response may be closed by the
                // client after limit+1 bytes. Other test assertions remain.
                let written = socket.write_all(&reply.body);
                if reply.body.len() <= SHELL_LIMIT {
                    written.unwrap();
                }
            }
        });
        Self {
            base,
            requests,
            stop,
            worker: Some(worker),
        }
    }
    fn calls(&self) -> Vec<Request> {
        self.requests.lock().unwrap().clone()
    }
}
impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            worker.join().unwrap();
        }
    }
}
fn completed(value: Result<Report>) -> Report {
    match value {
        Ok(report) => report,
        Err(error) => panic!("unexpected safety refusal: {}", error.message),
    }
}
fn current() -> String {
    shell(&doc(), "old")
}

#[test]
fn reseed_real_http_preserves_identity_walls_room_epoch_unknown_fields_and_is_idempotent() {
    let fixture = Fixture::new();
    let stored = Arc::new(Mutex::new(current().into_bytes()));
    let live = Arc::clone(&stored);
    let server = Server::new(move |r| match (r.method.as_str(), r.target.as_str()) {
        ("GET", "/guestbook.bento.html") => Reply::new(200, live.lock().unwrap().clone()),
        ("PUT", "/guestbook-admin/seed") => {
            *live.lock().unwrap() = r.body.clone();
            Reply::new(200, b"{\"seeded\":true}".to_vec())
        }
        _ => panic!("unreviewed request: {} {}", r.method, r.target),
    });
    let options = fixture.options(server.base.clone(), false);
    let result = completed(execute(&root(), &options, &mut Hooks::default()));
    assert_eq!(result.outcome, Outcome::Seeded);
    assert!(result.operation_complete && result.put_attempted && result.seed_acknowledged);
    assert_eq!(result.get_status, Some(200));
    assert_eq!(result.put_status, Some(200));
    let calls = server.calls();
    assert_eq!(calls.len(), 2);
    assert!(!calls[0].headers.contains_key("authorization"));
    assert_eq!(calls[0].headers["cache-control"], "no-cache");
    assert_eq!(calls[1].headers["authorization"], format!("Bearer {TOKEN}"));
    assert_eq!(calls[1].headers["content-type"], "text/html");
    let body = String::from_utf8(calls[1].body.clone()).unwrap();
    assert_eq!(document::extract(&body).unwrap(), doc());
    let fresh = fs::read_to_string(&fixture.fresh).unwrap();
    assert_eq!(body, document::splice_original(&fresh, &doc()).unwrap());
    assert_eq!(document::app_hash(&body), document::app_hash(&fresh));
    let report = serde_json::to_string(&result).unwrap();
    for secret in [
        TOKEN,
        "owned-room-secret",
        "owned-fixture-room",
        "owned-reseed-fixture-18",
        "the wall stays",
    ] {
        assert!(!report.contains(secret));
    }
    let second = completed(execute(&root(), &options, &mut Hooks::default()));
    assert_eq!(second.outcome, Outcome::AlreadyCurrent);
    assert!(second.operation_complete && !second.put_attempted);
    assert_eq!(server.calls().len(), 3);
}

#[test]
fn reseed_real_http_dry_and_original_best_effort_failures_are_never_claimed_seeded() {
    for (get_status, body, put_status, dry, expected, count) in [
        (200, current(), 200, true, Outcome::DryRun, 1),
        (
            503,
            format!("reflected {TOKEN}"),
            200,
            false,
            Outcome::Skipped,
            1,
        ),
        (
            200,
            "missing document".into(),
            200,
            false,
            Outcome::Skipped,
            1,
        ),
        (200, current(), 403, false, Outcome::Unknown, 2),
    ] {
        let fixture = Fixture::new();
        let server = Server::new(move |r| {
            if r.method == "GET" {
                Reply::new(get_status, body.as_bytes().to_vec())
            } else {
                Reply::new(
                    put_status,
                    format!("reflect {TOKEN} and room owned-fixture-room").into_bytes(),
                )
            }
        });
        let report = completed(execute(
            &root(),
            &fixture.options(server.base.clone(), dry),
            &mut Hooks::default(),
        ));
        assert_eq!(report.outcome, expected);
        assert_eq!(server.calls().len(), count);
        assert_eq!(report.operation_complete, dry);
        assert!(!report.seed_acknowledged);
        let json = serde_json::to_string(&report).unwrap();
        assert!(!json.contains(TOKEN) && !json.contains("owned-fixture-room"));
    }
    let fixture = Fixture::new();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = reqwest::Url::parse(&format!("http://{}/", listener.local_addr().unwrap())).unwrap();
    drop(listener);
    let report = completed(execute(
        &root(),
        &fixture.options(base, false),
        &mut Hooks::default(),
    ));
    assert_eq!(report.outcome, Outcome::Skipped);
    assert!(!report.operation_complete && !report.put_attempted);
}

#[test]
fn reseed_missing_empty_alias_invalid_shell_and_before_put_mutations_never_send_seed() {
    let fixture = Fixture::new();
    let server = Server::new(|_| Reply::new(200, current().into_bytes()));
    let mut options = fixture.options(server.base.clone(), false);
    options.key = fixture.stage.path.join("missing-key");
    assert_eq!(
        completed(execute(&root(), &options, &mut Hooks::default())).outcome,
        Outcome::Skipped
    );
    options.key = fixture.key.clone();
    fs::write(&fixture.key, " \r\n").unwrap();
    assert_eq!(
        completed(execute(&root(), &options, &mut Hooks::default())).outcome,
        Outcome::Skipped
    );
    fs::write(&fixture.key, TOKEN).unwrap();
    options.shell = fixture.key.clone();
    assert!(execute(&root(), &options, &mut Hooks::default()).is_err());
    options.shell = fixture.fresh.clone();
    fs::write(&fixture.fresh, "not a shell").unwrap();
    assert_eq!(
        completed(execute(&root(), &options, &mut Hooks::default())).outcome,
        Outcome::Skipped
    );
    fs::write(
        &fixture.fresh,
        shell(&doc(), "fresh").replace("bento-doc", "forged-doc"),
    )
    .unwrap();
    assert!(execute(&root(), &options, &mut Hooks::default()).is_err());
    assert!(server.calls().is_empty());
    fs::write(&fixture.fresh, shell(&doc(), "fresh")).unwrap();
    let mut change = || fs::write(&fixture.fresh, shell(&doc(), "changed-during-get"));
    assert!(execute(
        &root(),
        &options,
        &mut Hooks {
            before_put: Some(&mut change)
        }
    )
    .is_err());
    assert_eq!(server.calls().len(), 1);
    assert_eq!(server.calls()[0].method, "GET");
    assert_eq!(fs::read_to_string(&fixture.key).unwrap(), TOKEN);
}

#[test]
fn reseed_redirects_keep_credentials_and_methods_on_the_exact_reviewed_route() {
    let trap = Server::new(|_| panic!("credential/route trap must never be contacted"));
    for (put, location, status) in [
        (
            false,
            trap.base.join("guestbook.bento.html").unwrap().to_string(),
            302,
        ),
        (false, "/guestbook-admin/owner".into(), 302),
        (false, "/guestbook.bento.html?key=reflected".into(), 302),
        (true, "/guestbook-admin/owner".into(), 307),
        (true, "/guestbook-admin/seed".into(), 303),
    ] {
        let fixture = Fixture::new();
        let server = Server::new(move |r| {
            if put && r.method == "GET" {
                Reply::new(200, current().into_bytes())
            } else {
                Reply::redirect(status, location.clone())
            }
        });
        let report = completed(execute(
            &root(),
            &fixture.options(server.base.clone(), false),
            &mut Hooks::default(),
        ));
        assert_eq!(
            report.outcome,
            if put {
                Outcome::Unknown
            } else {
                Outcome::Skipped
            }
        );
        assert!(!report.operation_complete && !report.seed_acknowledged);
        assert_eq!(server.calls().len(), if put { 2 } else { 1 });
    }
    assert!(trap.calls().is_empty());
    let fixture = Fixture::new();
    let mut puts = 0;
    let server = Server::new(move |r| {
        if r.method == "GET" {
            return Reply::new(200, current().into_bytes());
        }
        assert_eq!(r.method, "PUT");
        puts += 1;
        if puts == 1 {
            Reply::redirect(307, "/guestbook-admin/seed".into())
        } else {
            Reply::new(200, b"ok".to_vec())
        }
    });
    assert_eq!(
        completed(execute(
            &root(),
            &fixture.options(server.base.clone(), false),
            &mut Hooks::default()
        ))
        .outcome,
        Outcome::Seeded
    );
    let calls = server.calls();
    assert_eq!(calls.len(), 3);
    assert_eq!(calls[1].body, calls[2].body);
    assert_eq!(
        calls[1].headers["authorization"],
        calls[2].headers["authorization"]
    );
}

#[test]
fn reseed_response_budgets_dollar_refusals_and_delayed_fixture_requests_are_real() {
    let fixture = Fixture::new();
    let server = Server::new(|r| {
        if r.method == "GET" {
            Reply::new(200, vec![b'x'; SHELL_LIMIT + 1])
        } else {
            panic!("oversized current must not seed")
        }
    });
    let report = completed(execute(
        &root(),
        &fixture.options(server.base.clone(), false),
        &mut Hooks::default(),
    ));
    assert_eq!(report.outcome, Outcome::Skipped);
    assert_eq!(server.calls().len(), 1);
    let fixture = Fixture::new();
    let server = Server::new(|r| {
        if r.method == "GET" {
            Reply::new(200, current().into_bytes())
        } else {
            Reply::new(200, vec![b'x'; REPLY_LIMIT + 1])
        }
    });
    let report = completed(execute(
        &root(),
        &fixture.options(server.base.clone(), false),
        &mut Hooks::default(),
    ));
    assert_eq!(report.outcome, Outcome::Unknown);
    assert!(report.put_attempted && !report.seed_acknowledged && !report.operation_complete);
    let server = Server::new(|_| Reply::new(200, b"{}".to_vec()));
    let address = server.base.socket_addrs(|| None).unwrap()[0];
    drop(TcpStream::connect(address).unwrap());
    let mut request = TcpStream::connect(address).unwrap();
    request
        .set_read_timeout(Some(Duration::from_secs(3)))
        .unwrap();
    thread::sleep(Duration::from_millis(30));
    request
        .write_all(b"GET /probe HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n")
        .unwrap();
    let mut response = String::new();
    request.read_to_string(&mut response).unwrap();
    assert!(response.starts_with("HTTP/1.1 200") && response.ends_with("{}"));
    assert_eq!(server.calls().len(), 1);
}
