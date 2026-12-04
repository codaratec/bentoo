// SPDX-License-Identifier: AGPL-3.0-only
// Local operator transport controls; original server/directory/lever.mjs.
use super::*;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use p256::ecdsa::{signature::Verifier, Signature, SigningKey};
use serde_json::{json, Value};
use std::{
    fs,
    io::{Read, Write},
    net::TcpListener,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

pub(super) struct FixtureServer {
    pub base: String,
    pub requests: Arc<Mutex<Vec<Value>>>,
    stop: Arc<AtomicBool>,
    thread: Option<thread::JoinHandle<()>>,
}
impl FixtureServer {
    pub fn new(key: &SigningKey, replies: Vec<(u16, String)>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let stop = Arc::new(AtomicBool::new(false));
        let requests = Arc::new(Mutex::new(vec![]));
        let stopped = Arc::clone(&stop);
        let records = Arc::clone(&requests);
        let verifier = *key.verifying_key();
        let thread = thread::spawn(move || {
            let mut replies = replies.into_iter();
            while !stopped.load(Ordering::Acquire) {
                let (mut stream, _) = match listener.accept() {
                    Ok(v) => v,
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(5));
                        continue;
                    }
                    Err(e) => panic!("fixture accept: {e}"),
                };
                stream.set_nonblocking(false).unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(3)))
                    .unwrap();
                stream
                    .set_write_timeout(Some(Duration::from_secs(3)))
                    .unwrap();
                let mut header = vec![];
                while !header.ends_with(b"\r\n\r\n") {
                    let mut b = [0];
                    let n = stream.read(&mut b).unwrap();
                    if n == 0 && header.is_empty() {
                        break;
                    }
                    assert_eq!(n, 1, "partial fixture request");
                    header.push(b[0]);
                    assert!(header.len() <= 32768)
                }
                if header.is_empty() {
                    continue;
                }
                let text = String::from_utf8(header).unwrap();
                let mut lines = text.split("\r\n");
                assert_eq!(lines.next().unwrap(), "POST /v1/lever HTTP/1.1");
                let length = lines
                    .clone()
                    .filter_map(|line| line.split_once(':'))
                    .find(|(name, _)| name.eq_ignore_ascii_case("content-length"))
                    .unwrap()
                    .1
                    .trim()
                    .parse::<usize>()
                    .unwrap();
                assert!(length <= 65536);
                assert!(lines
                    .clone()
                    .any(|line| line.eq_ignore_ascii_case("content-type: application/json")));
                let mut bytes = vec![0; length];
                stream.read_exact(&mut bytes).unwrap();
                let request: Value = serde_json::from_slice(&bytes).unwrap();
                assert_eq!(request.as_object().unwrap().len(), 2);
                let cmd = request["cmd"].as_str().unwrap();
                let sig = Signature::from_slice(
                    &URL_SAFE_NO_PAD
                        .decode(request["sig"].as_str().unwrap())
                        .unwrap(),
                )
                .unwrap();
                assert!(sig.normalize_s().is_none());
                verifier.verify(cmd.as_bytes(), &sig).unwrap();
                let fields = cmd.split('.').collect::<Vec<_>>();
                assert_eq!(fields.len(), 9);
                assert_eq!(fields[0], "lvr");
                assert_eq!(URL_SAFE_NO_PAD.decode(fields[8]).unwrap().len(), 18);
                let now = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap()
                    .as_millis() as i64;
                let issued = fields[7].parse::<i64>().unwrap();
                assert!((now - issued).abs() < 30_000);
                records.lock().unwrap().push(request);
                let (status, body) = replies
                    .next()
                    .expect("unexpected extra native HTTP request");
                let mut bytes=format!("HTTP/1.1 {status} Fixture\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",body.len()).into_bytes();
                bytes.extend(body.as_bytes());
                let _ = stream.write_all(&bytes);
            }
        });
        Self {
            base,
            requests,
            stop,
            thread: Some(thread),
        }
    }
}
impl Drop for FixtureServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            thread.join().unwrap()
        }
    }
}
pub(super) fn fixture() -> (
    crate::deck_assets::Stage,
    PathBuf,
    InputSnapshot,
    SigningKey,
) {
    let owned =
        crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize().unwrap()).unwrap();
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap();
    let mut inputs = authorities(&root).unwrap();
    let path = owned.path.join("fixture-key.jwk");
    let secret = p256::SecretKey::from_slice(&[7; 32]).unwrap();
    fs::write(&path, serde_json::to_vec(&crypto::jwk(&secret)).unwrap()).unwrap();
    let key = crypto::read(&path, &mut inputs).unwrap();
    (owned, path, inputs, key)
}
pub(super) fn operation(
    base: &str,
    key: &Path,
    op: &str,
    apply: bool,
    cursor: &str,
) -> options::Options {
    options::Options {
        directory: base.into(),
        key: key.into(),
        op: op.into(),
        id: "incident".into(),
        t0: 1767225600000.0,
        t1: Some(1767312000000.0),
        page: 25.0,
        cursor: cursor.into(),
        apply,
    }
}

#[test]
fn lever_real_loopback_post_verifies_every_low_s_signature_and_resume_order() {
    let (_owned, path, inputs, key) = fixture();
    let replies = vec![
        (
            200,
            json!({"next":"2026-01-01~","counts":{"visited":1}}).to_string(),
        ),
        (
            200,
            json!({"next":null,"counts":{"certificates":2}}).to_string(),
        ),
        (
            200,
            json!({"next":"2026-01-02~","counts":{"held":1}}).to_string(),
        ),
        (
            200,
            json!({"next":null,"counts":{"mailFailed":2}}).to_string(),
        ),
    ];
    let server = FixtureServer::new(&key, replies);
    let mut channel = http::Channel::new(&server.base, key, inputs).unwrap();
    let options = operation(&server.base, &path, "run", true, "2026-01-01~");
    let result = engine::operate(&options, &mut channel).unwrap();
    assert_eq!(result.code, 3);
    let requests = server.requests.lock().unwrap();
    assert_eq!(requests.len(), 4);
    let fields = requests
        .iter()
        .map(|v| v["cmd"].as_str().unwrap().split('.').collect::<Vec<_>>())
        .collect::<Vec<_>>();
    assert_eq!(
        fields.iter().map(|v| v[1]).collect::<Vec<_>>(),
        ["plan", "plan", "run", "run"]
    );
    assert_eq!(
        fields.iter().map(|v| v[5]).collect::<Vec<_>>(),
        ["", "2026-01-01~", "2026-01-01~", "2026-01-02~"]
    );
    assert!(fields.windows(2).all(|v| v[0][8] != v[1][8]));
}

#[test]
fn lever_real_loopback_dry_and_non_json_failure_never_apply() {
    let (_owned, path, inputs, key) = fixture();
    let server = FixtureServer::new(&key, vec![(403, "not JSON (fixture)".into())]);
    let mut channel = http::Channel::new(&server.base, key, inputs).unwrap();
    let result = engine::operate(
        &operation(&server.base, &path, "run", true, ""),
        &mut channel,
    )
    .unwrap();
    assert_eq!(result.code, 1);
    assert_eq!(server.requests.lock().unwrap().len(), 1);
    assert!(server.requests.lock().unwrap()[0]["cmd"]
        .as_str()
        .unwrap()
        .starts_with("lvr.plan."));
    assert_eq!(result.logs, ["plan: 403 "]);
}

#[test]
fn lever_valid_but_unrepresentable_json_is_not_malformed_json_fallback() {
    for raw in [
        r#"{"counts":{"visited":1e400},"next":null}"#,
        r#"{"counts":{"visited":"\ud800"},"next":null}"#,
    ] {
        let (_owned, path, inputs, key) = fixture();
        let server = FixtureServer::new(&key, vec![(200, raw.into())]);
        let mut channel = http::Channel::new(&server.base, key, inputs).unwrap();
        let error = engine::operate(
            &operation(&server.base, &path, "run", false, ""),
            &mut channel,
        )
        .err()
        .expect("valid unsupported JSON must not become an empty page");
        assert!(error
            .to_string()
            .contains("outside the admitted Rust response representation"));
        assert_eq!(server.requests.lock().unwrap().len(), 1);
    }
    // Even when the first value-conversion error was an overflowing number,
    // later malformed syntax must retain the original r.json() catch behavior.
    for malformed in [
        r#"{"counts":{"visited":1e400,},"next":null}"#,
        r#"{"next":"\ud800",}"#,
        r#"{"next":"\uD80X"}"#,
        "not JSON",
    ] {
        assert_eq!(http::decode_json(malformed.as_bytes()).unwrap(), json!({}));
    }
    assert_eq!(
        http::decode_json(br#"{"next":"\ud83d\ude00"}"#).unwrap(),
        json!({"next":"😀"})
    );
}

#[test]
fn lever_json_depth_bound_never_becomes_a_malformed_response() {
    let valid = format!("{}0{}", "[".repeat(140), "]".repeat(140));
    // The pinned syntax-only visitor is iterative and actually admits this;
    // the production Value depth limit remains an explicit admission boundary.
    assert!(serde_json::from_str::<serde::de::IgnoredAny>(&valid).is_ok());
    for raw in [valid, format!("{}0,{}", "[".repeat(140), "]".repeat(140))] {
        let error = http::decode_json(raw.as_bytes())
            .err()
            .expect("depth exhaustion must be unsupported, even with later malformed syntax");
        assert!(error
            .to_string()
            .contains("JSON depth is outside the admitted"));
    }
}
