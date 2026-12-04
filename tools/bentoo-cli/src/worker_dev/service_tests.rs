// SPDX-License-Identifier: AGPL-3.0-only
//! Actual original services over verified native workerd, not fake bindings.
//! All writes, generated credentials and retained logs are owned local fixtures.
use super::*;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use p256::ecdsa::{
    signature::{Signer, Verifier},
    Signature, SigningKey, VerifyingKey,
};
use p256::elliptic_curve::rand_core::{OsRng, RngCore};
use reqwest::{blocking::Client, header::HeaderMap, Method};
use std::{
    io::{Read, Write},
    sync::Mutex,
    thread::{self, JoinHandle},
    time::{SystemTime, UNIX_EPOCH},
};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}
fn random<const N: usize>() -> [u8; N] {
    let mut bytes = [0; N];
    OsRng.try_fill_bytes(&mut bytes).unwrap();
    bytes
}
struct Fixture {
    root: PathBuf,
    held: crate::native_file_ops::HeldDirectory,
}
impl Fixture {
    fn new() -> Self {
        let root = root();
        let cache = crate::artifact_output::ensure_directory(&root.join(".cache")).unwrap();
        // SQLite itself has tighter Windows path limits than the Rust reader.
        // Keep the profile, generated sources and native namespaces short.
        for _ in 0..32 {
            let suffix = random::<4>().map(|b| format!("{b:02x}")).join("");
            let path = cache.path().join(format!("w19t-{suffix}"));
            match fs::create_dir(&path) {
                Ok(()) => {
                    let held = crate::native_file_ops::hold_directory(&path).unwrap();
                    crate::guestbook::protect_private_dir(held.path()).unwrap();
                    held.check().unwrap();
                    println!(
                        "retained owned native Worker fixture: {}",
                        held.path().display()
                    );
                    return Self { root, held };
                }
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => panic!("could not create owned native Worker fixture: {error}"),
            }
        }
        panic!("owned native Worker fixture name collision bound reached");
    }
    fn options(&self, service: &str, variables: Option<&Path>) -> options::Options {
        let mut args = vec![
            "worker-dev".into(),
            "--service".into(),
            service.into(),
            "--state".into(),
            self.held.path().join("p").to_str().unwrap().into(),
            "--port".into(),
            "0".into(),
            "--no-watch".into(),
        ];
        if let Some(path) = variables {
            args.extend(["--vars".into(), path.to_str().unwrap().into()]);
        }
        options::Options::parse(&args, &self.root).unwrap()
    }
    fn proof(&self, value: &Value) {
        self.held.check().unwrap();
        fs::write(
            self.held.path().join("proof.json"),
            serde_json::to_vec_pretty(value).unwrap(),
        )
        .unwrap();
    }
    fn retain_runtime_log(&self, generated: &Generation, name: &str) -> String {
        let bytes = fs::read(generated.directory.join("runtime.log")).unwrap();
        let mut file =
            crate::private_file::NewPrivateFile::create(&self.held.path().join(name)).unwrap();
        file.write_all(&bytes).unwrap();
        file.finish().unwrap();
        hash(bytes)
    }
}
fn client() -> Client {
    Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(2))
        .timeout(Duration::from_secs(20))
        .build()
        .unwrap()
}
struct Reply {
    status: u16,
    headers: HeaderMap,
    bytes: Vec<u8>,
}
impl Reply {
    fn json(&self) -> Value {
        serde_json::from_slice(&self.bytes).expect("actual local Worker JSON response")
    }
}
fn http(
    client: &Client,
    address: SocketAddr,
    method: Method,
    path: &str,
    bearer: Option<&str>,
    body: Option<Vec<u8>>,
) -> Reply {
    assert!(address.ip().is_loopback() && address.port() != 0);
    assert!(path.starts_with('/') && !path.starts_with("//"));
    let mut request = client.request(method, format!("http://{address}{path}"));
    if let Some(bearer) = bearer {
        request = request.bearer_auth(bearer);
    }
    if let Some(body) = body {
        request = request
            .header("content-type", "application/json")
            .body(body);
    }
    let response = request
        .send()
        .expect("actual owned loopback Worker request");
    let status = response.status().as_u16();
    let headers = response.headers().clone();
    let mut bytes = Vec::new();
    response
        .take((1 << 20) + 1)
        .read_to_end(&mut bytes)
        .unwrap();
    assert!(
        bytes.len() <= 1 << 20,
        "local Worker response exceeded fixture bound"
    );
    Reply {
        status,
        headers,
        bytes,
    }
}
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis()
        .try_into()
        .unwrap()
}
fn lever_key(state: &state::State) -> SigningKey {
    let bytes =
        crate::home_web_serve::read_verified_file(&state.path().join("lever-key.jwk"), 16 << 10)
            .unwrap()
            .unwrap();
    let jwk: Value = serde_json::from_slice(&bytes).unwrap();
    let scalar = URL_SAFE_NO_PAD.decode(jwk["d"].as_str().unwrap()).unwrap();
    SigningKey::from_slice(&scalar).unwrap()
}
fn lever_body(key: &SigningKey, operation: &str, t0: u64, t1: Option<u64>) -> Value {
    let nonce = URL_SAFE_NO_PAD.encode(random::<18>());
    let command = format!(
        "lvr.{operation}.native-worker-proof.{t0}.{}..1.{}.{nonce}",
        t1.map(|n| n.to_string()).unwrap_or_default(),
        now(),
    );
    let signature: Signature = key.sign(command.as_bytes());
    let signature = signature.normalize_s().unwrap_or(signature);
    json!({"cmd":command,"sig":URL_SAFE_NO_PAD.encode(signature.to_bytes())})
}
fn incidents(client: &Client, listen: SocketAddr) -> Value {
    let response = http(
        client,
        listen,
        Method::GET,
        &format!(
            "/v1/device/status?e=native-worker-proof%40example.invalid&c={}",
            "A".repeat(43)
        ),
        None,
        None,
    );
    assert_eq!(response.status, 200);
    let status = response.json();
    assert_eq!(status["state"], "unknown");
    assert_eq!(status["incidents"].as_array().unwrap().len(), 1);
    status["incidents"][0].clone()
}
fn verify_incident(record: &Value, keys: &Value, from: u64, to: u64) {
    assert_eq!(record["id"], "native-worker-proof");
    assert_eq!(record["from"], from);
    assert_eq!(record["to"], to);
    let text = record["inc"].as_str().unwrap();
    let parts = text.split('.').collect::<Vec<_>>();
    assert_eq!(parts.len(), 6);
    assert_eq!(parts[0], "inc");
    assert_eq!(parts[1], "native-worker-proof");
    assert_eq!(parts[2], from.to_string());
    assert_eq!(parts[3], to.to_string());
    assert!(parts[4].parse::<u64>().unwrap() >= to);
    let key = keys
        .as_array()
        .unwrap()
        .iter()
        .find(|key| key["kid"] == parts[5])
        .unwrap();
    let point = URL_SAFE_NO_PAD
        .decode(key["pub"].as_str().unwrap())
        .unwrap();
    let signature = URL_SAFE_NO_PAD
        .decode(record["sig"].as_str().unwrap())
        .unwrap();
    let verifier = VerifyingKey::from_sec1_bytes(&point).unwrap();
    verifier
        .verify(text.as_bytes(), &Signature::from_slice(&signature).unwrap())
        .unwrap();
}

#[test]
#[ignore = "actual original directory Worker, native SDK/Go compiler and fresh fixture P256 credentials; owned loopback only"]
fn worker_dev_original_directory_signed_incident_survives_native_restart() {
    let fixture = Fixture::new();
    let options = fixture.options("directory", None);
    let tool = crate::worker_tools::prepare(&fixture.root, true).unwrap();
    let builder = build::Builder::new(&fixture.root, false).unwrap();
    let state = state::State::open(&options).unwrap();
    let key = lever_key(&state);
    let cancel = AtomicBool::new(false);
    let generated = generation(&options, &state, &builder, &cancel).unwrap();
    let listen = address(&options).unwrap();
    let mut worker = start(&options, &state, &tool, &generated, listen, &cancel).unwrap();
    let client = client();
    let keys = http(&client, listen, Method::GET, "/v1/keys", None, None);
    assert_eq!(keys.status, 200);
    let public_keys = keys.json()["keys"].clone();
    assert_eq!(
        public_keys,
        serde_json::from_str::<Value>(&state.variables()["DIR_PUBKEYS"]).unwrap()
    );
    let from = now() - 120_000;
    let to = from + 60_000;
    let open = lever_body(&key, "open", from, None);
    let mut forged = open.clone();
    forged["sig"] = json!(URL_SAFE_NO_PAD.encode([0u8; 64]));
    let refused = http(
        &client,
        listen,
        Method::POST,
        "/v1/lever",
        None,
        Some(serde_json::to_vec(&forged).unwrap()),
    );
    assert_eq!(refused.status, 401);
    assert_eq!(refused.json()["error"], "sig");
    let opened = http(
        &client,
        listen,
        Method::POST,
        "/v1/lever",
        None,
        Some(serde_json::to_vec(&open).unwrap()),
    );
    assert_eq!(opened.status, 200);
    assert_eq!(
        opened.json()["record"],
        json!({"id":"native-worker-proof","from":from,"to":null})
    );
    assert!(opened.headers.get("access-control-allow-origin").is_none());
    assert_eq!(opened.headers["cache-control"], "no-store");
    let close = lever_body(&key, "close", from, Some(to));
    let closed = http(
        &client,
        listen,
        Method::POST,
        "/v1/lever",
        None,
        Some(serde_json::to_vec(&close).unwrap()),
    );
    assert_eq!(closed.status, 200);
    assert_eq!(
        closed.json()["record"],
        json!({"id":"native-worker-proof","from":from,"to":to})
    );
    let before = incidents(&client, listen);
    verify_incident(&before, &public_keys, from, to);
    worker.stop().unwrap();
    let first_log = fixture.retain_runtime_log(&generated, "directory-first-runtime.log");
    state.check().unwrap();
    let namespace = state.namespace().to_owned();
    drop(state);
    let state = state::State::open(&options).unwrap();
    assert_eq!(state.namespace(), namespace);
    let mut restarted = start(&options, &state, &tool, &generated, listen, &cancel).unwrap();
    let after = incidents(&client, listen);
    assert_eq!(
        before, after,
        "original ObIndex record and signature must survive a native process restart"
    );
    verify_incident(&after, &public_keys, from, to);
    let replay = http(
        &client,
        listen,
        Method::POST,
        "/v1/lever",
        None,
        Some(serde_json::to_vec(&close).unwrap()),
    );
    assert_eq!(replay.status, 403);
    assert_eq!(replay.json()["error"], "replay");
    restarted.stop().unwrap();
    state.check().unwrap();
    tool.verify().unwrap();
    fixture.proof(&json!({"complete":true,"service":"directory","nativeRuntime":tool.receipt,"sourceSha256":generated.bundle.fingerprint,"inputs":generated.bundle.receipts,"firstRuntimeLogSha256":first_log,"wrongSignatureRefused":true,"signedOpenClose":true,"publishedIncidentP256Verified":true,"obIndexRecordAndNonceSurvivedRestart":true,"externalOperations":false}));
}

struct Fallback {
    listen: SocketAddr,
    stop: Arc<AtomicBool>,
    redirect: Arc<AtomicBool>,
    requests: Arc<Mutex<Vec<String>>>,
    task: Option<JoinHandle<io::Result<()>>>,
}
impl Fallback {
    fn new(body: Vec<u8>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let listen = listener.local_addr().unwrap();
        listener.set_nonblocking(true).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stopping = Arc::clone(&stop);
        let redirect = Arc::new(AtomicBool::new(false));
        let redirecting = Arc::clone(&redirect);
        let requests = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&requests);
        let task = thread::spawn(move || -> io::Result<()> {
            while !stopping.load(Ordering::Acquire) {
                let (mut stream, peer) = match listener.accept() {
                    Ok(value) => value,
                    Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(10));
                        continue;
                    }
                    Err(error) => return Err(error),
                };
                if !peer.ip().is_loopback() {
                    return Err(invalid("nonlocal fallback fixture client"));
                }
                stream.set_read_timeout(Some(Duration::from_secs(2)))?;
                stream.set_write_timeout(Some(Duration::from_secs(2)))?;
                let mut header = Vec::new();
                while !header.ends_with(b"\r\n\r\n") {
                    let mut byte = [0];
                    if stream.read(&mut byte)? == 0 || header.len() >= 8192 {
                        return Err(invalid("bounded fallback fixture request header missing"));
                    }
                    header.push(byte[0]);
                }
                let first = std::str::from_utf8(&header)
                    .map_err(invalid)?
                    .lines()
                    .next()
                    .unwrap_or("")
                    .to_owned();
                if !first.starts_with("GET /guestbook.bento.html HTTP/") {
                    return Err(invalid("unexpected fallback fixture route"));
                }
                let mut recorded = seen.lock().map_err(invalid)?;
                if recorded.len() >= 16 {
                    return Err(invalid("fallback fixture request budget exceeded"));
                }
                recorded.push(first);
                drop(recorded);
                if redirecting.swap(false, Ordering::AcqRel) {
                    stream.write_all(b"HTTP/1.1 302 Found\r\nLocation: http://192.0.2.1:9/denied\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")?;
                } else {
                    write!(stream,"HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",body.len())?;
                    stream.write_all(&body)?;
                }
            }
            Ok(())
        });
        Self {
            listen,
            stop,
            redirect,
            requests,
            task: Some(task),
        }
    }
    fn finish(&mut self) {
        self.stop.store(true, Ordering::Release);
        self.task.take().unwrap().join().unwrap().unwrap();
    }
}
impl Drop for Fallback {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(task) = self.task.take() {
            let _ = task.join();
        }
    }
}

#[test]
#[ignore = "actual original guestbook Worker, native KV/cron SDK and owned loopback fallback; no live relay/room or production credential"]
fn worker_dev_original_guestbook_preserves_seed_bytes_and_native_kv_across_restart() {
    let fixture = Fixture::new();
    let fallback_body = "<!doctype html><p>owned native fallback é😀</p>"
        .as_bytes()
        .to_vec();
    let mut fallback = Fallback::new(fallback_body.clone());
    let variables = fixture.held.path().join("override.json");
    fs::write(
        &variables,
        serde_json::to_vec(
            &json!({"ORIGIN_FALLBACK":format!("http://{}",fallback.listen),"ROLL_HOURS":"0"}),
        )
        .unwrap(),
    )
    .unwrap();
    let options = fixture.options("guestbook", Some(&variables));
    let tool = crate::worker_tools::prepare(&fixture.root, true).unwrap();
    let builder = build::Builder::new(&fixture.root, false).unwrap();
    let state = state::State::open(&options).unwrap();
    let admin = state.variables()["ADMIN_KEY"].clone();
    let cancel = AtomicBool::new(false);
    let generated = generation(&options, &state, &builder, &cancel).unwrap();
    let listen = address(&options).unwrap();
    let mut worker = start(&options, &state, &tool, &generated, listen, &cancel).unwrap();
    let client = client();
    for bearer in [None, Some("wrong-owned-token")] {
        assert_eq!(
            http(
                &client,
                listen,
                Method::GET,
                "/guestbook-admin/status",
                bearer,
                None
            )
            .status,
            401
        );
    }
    let initial = http(
        &client,
        listen,
        Method::GET,
        "/guestbook-admin/status",
        Some(&admin),
        None,
    );
    assert_eq!(initial.status, 200);
    assert_eq!(initial.json(), json!({"archives":[]}));
    let initial_file = http(
        &client,
        listen,
        Method::GET,
        "/guestbook.bento.html",
        None,
        None,
    );
    assert_eq!(initial_file.status, 200);
    assert_eq!(initial_file.bytes, fallback_body);
    fallback.redirect.store(true, Ordering::Release);
    let redirected = http(
        &client,
        listen,
        Method::GET,
        "/guestbook.bento.html",
        None,
        None,
    );
    assert_eq!(
        redirected.status, 500,
        "native network must reject a loopback server's redirect outside the admitted network"
    );
    assert_eq!(
        http(
            &client,
            listen,
            Method::PUT,
            "/guestbook-admin/seed",
            None,
            Some(b"unauthorized input".to_vec())
        )
        .status,
        401
    );
    assert_eq!(
        http(
            &client,
            listen,
            Method::PUT,
            "/guestbook-admin/seed",
            Some(&admin),
            Some(b"not a deck".to_vec())
        )
        .status,
        500
    );
    assert_eq!(
        http(
            &client,
            listen,
            Method::GET,
            "/guestbook-admin/status",
            Some(&admin),
            None
        )
        .json(),
        json!({"archives":[]}),
        "rejected seed attempts must not create native KV metadata"
    );
    assert_eq!(
        http(
            &client,
            listen,
            Method::GET,
            "/guestbook.bento.html",
            None,
            None
        )
        .bytes,
        fallback_body,
        "rejected seed attempts must not replace the current file"
    );
    let doc = json!({"format":"bento/slides","docId":"owned-native-seed-stable","title":"résumé 你好 😀","guestbookEpoch":37,"slides":[],"unknown-future-field":{"nested":[true,0,"保留"]}});
    let seed = format!("<!doctype html>\n<!-- exact owned whitespace -->\n<script type=\"application/bento+json\" id=\"bento-doc\">\n{}\n{}\n<p>préservé 😀</p>\n",serde_json::to_string_pretty(&doc).unwrap(),concat!("</scr","ipt>"));
    let seeded = http(
        &client,
        listen,
        Method::PUT,
        "/guestbook-admin/seed",
        Some(&admin),
        Some(seed.as_bytes().to_vec()),
    );
    assert_eq!(seeded.status, 200);
    assert_eq!(
        seeded.json(),
        json!({"seeded":true,"epoch":37,"bytes":seed.encode_utf16().count()})
    );
    let public = http(
        &client,
        listen,
        Method::GET,
        "/guestbook.bento.html",
        None,
        None,
    );
    assert_eq!(public.status, 200);
    assert_eq!(public.bytes, seed.as_bytes());
    assert_eq!(public.headers["content-type"], "text/html; charset=utf-8");
    assert_eq!(public.headers["cache-control"], "no-cache");
    assert!(!public
        .bytes
        .windows(admin.len())
        .any(|value| value == admin.as_bytes()));
    let metadata = http(
        &client,
        listen,
        Method::GET,
        "/guestbook-admin/status",
        Some(&admin),
        None,
    )
    .json();
    assert_eq!(metadata["epoch"], 37);
    assert_eq!(metadata["killed"], false);
    assert_eq!(metadata["archives"], json!([]));
    assert!(metadata["seededAt"]
        .as_str()
        .is_some_and(|s| s.ends_with('Z')));
    assert!(metadata["lastRoll"]
        .as_str()
        .is_some_and(|s| s.ends_with('Z')));
    assert_eq!(
        http(
            &client,
            listen,
            Method::GET,
            "/guestbook-admin/owner",
            None,
            None
        )
        .status,
        401
    );
    assert_eq!(
        http(
            &client,
            listen,
            Method::GET,
            "/guestbook-admin/owner",
            Some(&admin),
            None
        )
        .status,
        404
    );
    worker.stop().unwrap();
    let first_log = fixture.retain_runtime_log(&generated, "guestbook-first-runtime.log");
    let runtime_log = fs::read_to_string(generated.directory.join("runtime.log")).unwrap();
    assert!(
        runtime_log.contains("192.0.2.1:9") && runtime_log.contains("not allowed"),
        "native network denial missing from private runtime log {}",
        generated.directory.join("runtime.log").display()
    );
    state.check().unwrap();
    let namespace = state.namespace().to_owned();
    drop(state);
    let state = state::State::open(&options).unwrap();
    assert_eq!(state.namespace(), namespace);
    assert_eq!(state.variables()["ADMIN_KEY"], admin);
    let mut restarted = start(&options, &state, &tool, &generated, listen, &cancel).unwrap();
    let reopened = http(
        &client,
        listen,
        Method::GET,
        "/guestbook.bento.html",
        None,
        None,
    );
    assert_eq!(reopened.status, 200);
    assert_eq!(reopened.bytes, seed.as_bytes());
    let after = http(
        &client,
        listen,
        Method::GET,
        "/guestbook-admin/status",
        Some(&admin),
        None,
    );
    assert_eq!(after.status, 200);
    assert_eq!(
        after.json(),
        metadata,
        "native KV metadata must persist without rewriting the seed/roll clock"
    );
    assert_eq!(
        http(
            &client,
            listen,
            Method::GET,
            "/guestbook-admin/status",
            Some("wrong-owned-token"),
            None
        )
        .status,
        401
    );
    restarted.stop().unwrap();
    state.check().unwrap();
    tool.verify().unwrap();
    fallback.finish();
    assert_eq!(
        fallback.requests.lock().unwrap().len(),
        3,
        "seeded/restarted public reads must use native KV instead of the network fallback"
    );
    fixture.proof(&json!({"complete":true,"service":"guestbook","nativeRuntime":tool.receipt,"sourceSha256":generated.bundle.fingerprint,"inputs":generated.bundle.receipts,"firstRuntimeLogSha256":first_log,"adminAuthentication":true,"fallbackLoopback":true,"redirectOutsideNativeNetworkDenied":true,"seedUtf16Length":seed.encode_utf16().count(),"seedSha256":hash(seed.as_bytes()),"unknownFieldsAndUnicodeByteExact":true,"nativeKvAndMetadataSurvivedRestart":true,"liveRelayRoomOrProductionCredentials":false}));
}
