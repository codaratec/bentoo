// SPDX-License-Identifier: MIT
//! Exercise the production drive() loop, not a second watcher implementation.
use super::*;
use std::{net::TcpStream, thread};

struct CancelOnDrop<'a>(&'a AtomicBool);
impl Drop for CancelOnDrop<'_> {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release);
    }
}
fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}
fn response(client: &reqwest::blocking::Client, address: SocketAddr) -> io::Result<String> {
    let response = client
        .get(format!("http://{address}/"))
        .send()
        .and_then(reqwest::blocking::Response::error_for_status)
        .map_err(|_| invalid("owned watch fixture did not answer HTTP 200"))?;
    let mut bytes = Vec::new();
    response.take(257).read_to_end(&mut bytes)?;
    if bytes.len() > 256 {
        return Err(invalid("owned watch fixture response exceeded its bound"));
    }
    String::from_utf8(bytes).map_err(|_| invalid("owned watch fixture response is not UTF-8"))
}
fn wait_body(
    client: &reqwest::blocking::Client,
    address: SocketAddr,
    prefix: &str,
    previous: Option<&str>,
) -> String {
    let began = Instant::now();
    loop {
        if let Ok(body) = response(client, address) {
            if body.starts_with(prefix)
                && body.len() > prefix.len()
                && previous.is_none_or(|old| old != body)
            {
                return body;
            }
        }
        assert!(
            began.elapsed() < Duration::from_secs(50),
            "the real watch loop did not reach the expected healthy generation; inspect retained local runtime logs"
        );
        thread::sleep(Duration::from_millis(50));
    }
}
fn continuously_serves(
    client: &reqwest::blocking::Client,
    address: SocketAddr,
    expected: &str,
    duration: Duration,
) {
    let began = Instant::now();
    let mut samples = 0;
    while began.elapsed() < duration {
        let body = response(client, address)
            .expect("last healthy generation stopped answering during a rejected source revision");
        // Avoid printing the runtime's response body in failure diagnostics.
        assert!(
            body == expected,
            "the last healthy Worker was restarted/replaced for unchanged rejected source"
        );
        samples += 1;
        thread::sleep(Duration::from_millis(50));
    }
    assert!(samples >= 3, "availability observation was vacuous");
}
fn generation_paths(state: &state::State) -> Vec<PathBuf> {
    let mut paths = fs::read_dir(state.path().join("generations"))
        .unwrap()
        .map(|entry| {
            let entry = entry.unwrap();
            assert!(entry.file_type().unwrap().is_dir());
            assert!(entry.file_name().to_string_lossy().starts_with("g-"));
            entry.path()
        })
        .collect::<Vec<_>>();
    paths.sort();
    paths
}
fn source_revision(original: &str, marker: &str) -> String {
    const ORIGINAL_INDEX: &str = "'bento-sync relay — see https://bento.page'";
    assert_eq!(original.matches(ORIGINAL_INDEX).count(), 1);
    // Keep the actual complete sync Worker; only its existing informational
    // index response becomes an observable marker. A real random boot identity
    // distinguishes restoration from silently retaining/restarting a process.
    format!(
        "let __bentooWatchBoot;\n{}",
        original.replacen(
            ORIGINAL_INDEX,
            &format!("`{marker}:${{__bentooWatchBoot??=crypto.randomUUID()}}`"),
            1
        )
    )
}
fn publish_source(path: &Path, bytes: impl AsRef<[u8]>) {
    // This owned test fixture deliberately uses the same normal source edits as
    // an editor. Graph capture must reject an in-progress/invalid edit and retry
    // the next complete bytes; it must never stop the last healthy runtime.
    let bytes = bytes.as_ref();
    fs::write(path, bytes).unwrap();
    assert!(fs::read(path).unwrap() == bytes);
}

#[test]
#[ignore = "requires previously verified native SDK/compiler; actual watch loop, real compile/restart/rollback and owned TCP teardown"]
fn native_watch_retains_good_code_and_rolls_back_bad_startup_once_per_source_fingerprint() {
    let authority = root();
    // Retain failed and successful evidence. The existing helper creates and
    // holds the directory/ancestors before protecting its ACL. These guards stay
    // alive through the final proof; no Stage destructor deletes private logs.
    let retained = authority.join("tools/bentoo-cli/.cache").join(format!(
        "w19w-{}",
        &crate::script_tests::terminal_registration_token().unwrap()[..8]
    ));
    let owned = state::private_directory(&retained).unwrap();
    let source_guard = state::private_directory(&owned.path().join("source")).unwrap();
    let fixture = source_guard.path().to_path_buf();
    let original_graph = graph::Graph::capture(&authority, "sync").unwrap();
    original_graph.stage(&fixture).unwrap();
    let manifest = graph::manifest("sync").unwrap();
    fs::write(fixture.join(manifest), &original_graph.files[manifest]).unwrap();
    original_graph.verify().unwrap();
    config::verify(&fixture, "sync").unwrap();
    let entry = fixture.join(graph::entry("sync").unwrap());
    let original =
        std::str::from_utf8(&original_graph.files[graph::entry("sync").unwrap()]).unwrap();
    let first = source_revision(original, "watch-one");
    let second = source_revision(original, "watch-two");
    publish_source(&entry, &first);
    let address = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap();
    let options = options::Options {
        root: fixture.clone(),
        service: "sync".into(),
        state: owned.path().join("profile"),
        host: address.ip(),
        port: address.port(),
        watch: true,
        no_download: true,
        prepare_only: false,
        duration_ms: Some(180_000),
        vars: None,
        runtime_archive: None,
    };
    println!(
        "native watch fixture private state: {}",
        options.state.display()
    );
    // No downloads or ambient credential discovery. CI prepares/verifies the
    // fixed-SRI SDK before this suite; absence fails explicitly, never skips.
    let tool = crate::worker_tools::prepare(&authority, false).unwrap();
    let builder = build::Builder::new(&authority, true)
        .unwrap()
        .with_source_root_for_test(&fixture);
    let state = state::State::open(&options).unwrap();
    let client = reqwest::blocking::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_millis(200))
        .timeout(Duration::from_millis(500))
        .pool_max_idle_per_host(0)
        .build()
        .unwrap();
    let cancel = AtomicBool::new(false);
    let canary = format!(
        "local-watch-private-{}",
        crate::script_tests::terminal_registration_token().unwrap()
    );
    thread::scope(|scope| {
        let driver = scope.spawn(|| {
            drive(&options, &state, &builder, &tool, &cancel)
                .inspect_err(|error| eprintln!("owned watch driver stopped: {error}"))
        });
        let _cancel_on_panic = CancelOnDrop(&cancel);
        let first_body = wait_body(&client, address, "watch-one:", None);
        assert_eq!(generation_paths(&state).len(), 1);
        publish_source(&entry, &second);
        let second_body = wait_body(&client, address, "watch-two:", None);
        assert!(first_body != second_body);
        assert_eq!(generation_paths(&state).len(), 2);

        // The production graph/parser sees a genuine broken edit, while all
        // requests keep reaching the already-live last good process.
        publish_source(&entry, format!("{second}\nconst broken = ;\n"));
        continuously_serves(&client, address, &second_body, Duration::from_secs(2));
        assert_eq!(generation_paths(&state).len(), 2);

        // Also exercise a genuine native compiler refusal, not only the SWC
        // source parser: duplicate object keys are legal JS but esbuild emits a
        // warning, and Builder's existing strict compiler contract rejects it.
        publish_source(
            &entry,
            format!("{second}\nconst watchWarning={{x:1,x:2}};void watchWarning;\n"),
        );
        continuously_serves(&client, address, &second_body, Duration::from_secs(2));
        assert_eq!(generation_paths(&state).len(), 2);

        // This remains the actual full Worker and graph, with a deliberate
        // module initialization failure before its original definitions run.
        // Real workerd must reject startup, then drive() must restore version2.
        let bad = format!(
            "console.error({});throw Error({});\n{second}",
            json!(canary),
            json!(canary)
        );
        publish_source(&entry, &bad);
        let restored = wait_body(&client, address, "watch-two:", Some(&second_body));
        assert!(
            restored != second_body,
            "restoration did not start a fresh real process"
        );
        let generations = generation_paths(&state);
        assert_eq!(generations.len(), 3);
        let rejected = generations
            .iter()
            .filter(|path| {
                fs::read_to_string(path.join("worker.js"))
                    .unwrap()
                    .contains(&canary)
            })
            .collect::<Vec<_>>();
        assert_eq!(rejected.len(), 1);
        let log = rejected[0].join("runtime.log");
        let private_log = crate::home_web_serve::read_verified_file(&log, 17 << 20)
            .unwrap()
            .expect("failed runtime must retain its diagnostics");
        assert!(private_log
            .windows(canary.len())
            .any(|w| w == canary.as_bytes()));
        // More than four scan intervals with the exact same bad bytes. The
        // pre-fix loop repeatedly stopped/restored the healthy worker here.
        continuously_serves(&client, address, &restored, Duration::from_secs(2));
        assert_eq!(generation_paths(&state), generations);
        assert!(fs::read(&entry).unwrap() == bad.as_bytes());

        // A real subsequent edit must still advance after the rejected one.
        let third = source_revision(original, "watch-three");
        publish_source(&entry, third);
        let latest = wait_body(&client, address, "watch-three:", None);
        assert!(latest != restored);
        assert_eq!(generation_paths(&state).len(), 4);
        cancel.store(true, Ordering::Release);
        let outcome = driver.join().expect("production watch loop panicked");
        assert!(
            outcome.is_ok(),
            "production watch loop failed after owned cancellation"
        );
    });
    assert!(TcpStream::connect_timeout(&address, Duration::from_millis(300)).is_err());
    state.check().unwrap();
    tool.verify().unwrap();
    original_graph.verify().unwrap();
    source_guard.check().unwrap();
    owned.check().unwrap();
    let generations = generation_paths(&state);
    let rejected = generations
        .iter()
        .find(|path| {
            fs::read_to_string(path.join("worker.js"))
                .unwrap()
                .contains(&canary)
        })
        .expect("rejected generation evidence must remain available");
    let compiler = crate::deps::verify_installed(&authority).unwrap();
    let proof = json!({
        "schema":"bentoo/native-worker-watch-proof/1",
        "service":"sync",
        "productionDriveLoop":true,
        "sourceAuthorityFingerprint":original_graph.fingerprint,
        "sourceAuthorityInputs":original_graph.receipts,
        "compilerSha256":compiler.esbuild_sha256,
        "runtimeExecutableSha256":tool.expected_exe_sha256,
        "sourceCopy":fixture,
        "state":state.path(),
        "address":address.to_string(),
        "goodReload":true,
        "syntaxRefusalPreservedHealthyProcess":true,
        "strictCompilerRefusalPreservedHealthyProcess":true,
        "startupFailureRestoredPreviousCode":true,
        "unchangedRejectedSourceObservationMs":2000,
        "unchangedRejectedSourceKeptSameBootIdentity":true,
        "generationCount":generations.len(),
        "privateFailedRuntimeLog":rejected.join("runtime.log"),
        "privateCanaryFound":true,
        "publicWarningsCaptured":false,
        "subsequentGoodEdit":true,
        "cancelledAndPortClosed":true,
        "releaseEligible":false
    });
    let mut output =
        crate::private_file::NewPrivateFile::create(&owned.path().join("watch-proof.json"))
            .unwrap();
    output
        .write_all(&serde_json::to_vec_pretty(&proof).unwrap())
        .unwrap();
    output.finish().unwrap();
    owned.check().unwrap();
    // Rust's process-wide stderr is deliberately not redirected from a test
    // thread. This test proves private retained canary diagnostics plus actual
    // rollback/availability; CLI warning redaction needs separate capture.
}
