// SPDX-License-Identifier: MIT
use super::*;
use std::{
    fs,
    io::{Read, Write},
    net::TcpStream,
    sync::atomic::Ordering,
    thread,
    time::{Duration, Instant},
};

struct Fixture {
    stage: crate::deck_assets::Stage,
}
impl Fixture {
    fn new() -> Self {
        let stage =
            crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize().unwrap()).unwrap();
        for directory in [
            "home/local-preview",
            "dash/src",
            "type/src",
            "kernel/src",
            "runtime/core/src",
            "runtime/apps/dash/src",
            "runtime/apps/type/src",
            "scripts",
        ] {
            fs::create_dir_all(stage.path.join(directory)).unwrap();
        }
        fs::write(
            stage.path.join("home/local-preview/index.html"),
            "<!doctype html>",
        )
        .unwrap();
        fs::write(stage.path.join("dash/src/main.ts"), "const value=1;").unwrap();
        Self { stage }
    }
    fn options(&self) -> options::Options {
        options::Options {
            root: self.stage.path.clone(),
            app: "dash".into(),
            host: "127.0.0.1".parse().unwrap(),
            port: 0,
        }
    }
}
fn shared() -> Shared {
    Arc::new(Mutex::new(State::new("dash")))
}
fn request(address: std::net::SocketAddr, target: &str, host: &str, method: &str) -> Vec<u8> {
    let mut stream = TcpStream::connect(address).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    write!(
        stream,
        "{method} {target} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n"
    )
    .unwrap();
    let mut bytes = Vec::new();
    stream.read_to_end(&mut bytes).unwrap();
    bytes
}
fn until(mut condition: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(30);
    while !condition() {
        assert!(
            Instant::now() < deadline,
            "native development state did not settle"
        );
        thread::sleep(Duration::from_millis(25));
    }
}

#[test]
fn native_dev_options_are_finite_and_do_not_accept_remote_hosts() {
    let fixture = Fixture::new();
    for args in [
        vec!["dev"],
        vec!["dev", "--app", "unknown"],
        vec!["dev", "--app", "dash", "--app", "type"],
        vec!["dev", "--app", "dash", "--all"],
        vec!["dev", "--app", "dash", "--host", "0.0.0.0"],
        vec!["dev", "--app", "dash", "--port", "80"],
        vec!["dev", "--app", "dash", "--port", "70000"],
        vec!["dev", "--app", "dash", "--port", "0", "--port", "0"],
        vec!["dev", "--app", "dash", "--port", "-1"],
    ] {
        assert!(
            options::Options::parse(
                &args.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
                &fixture.stage.path
            )
            .is_err(),
            "accepted {args:?}"
        );
    }
    for app in crate::runtime::APPS {
        let result = options::Options::parse(
            &[
                "dev".into(),
                "--app".into(),
                app.into(),
                "--port".into(),
                "0".into(),
            ],
            &fixture.stage.path,
        )
        .unwrap();
        assert_eq!(result.app, app);
        assert_eq!(result.port, 0);
    }
}

#[test]
fn native_dev_watch_uses_content_directory_and_selected_runtime_inputs() {
    let fixture = Fixture::new();
    let root = &fixture.stage.path;
    let first = watch::capture(root, "dash").unwrap();
    fs::write(root.join("dash/src/main.ts"), "const value=2;").unwrap();
    let changed = watch::capture(root, "dash").unwrap();
    assert_ne!(first, changed);
    fs::write(root.join("type/src/other.ts"), "other app").unwrap();
    assert_eq!(changed, watch::capture(root, "dash").unwrap());
    fs::write(root.join("runtime/apps/type/src/lib.rs"), "other Rust app").unwrap();
    assert_eq!(changed, watch::capture(root, "dash").unwrap());
    fs::write(root.join("runtime/core/src/lib.rs"), "shared Rust core").unwrap();
    let core = watch::capture(root, "dash").unwrap();
    assert_ne!(changed, core);
    fs::create_dir(root.join("dash/src/new-empty")).unwrap();
    let added = watch::capture(root, "dash").unwrap();
    assert_ne!(core, added);
    fs::remove_dir(root.join("dash/src/new-empty")).unwrap();
    assert_eq!(core, watch::capture(root, "dash").unwrap());
    fs::write(root.join("scripts/test-dash-i18n.ts"), "changed generator").unwrap();
    let generator = watch::capture(root, "dash").unwrap();
    assert_ne!(core, generator);
    fs::create_dir_all(root.join("tools/bentoo-cli/.cache/node_modules/fixture")).unwrap();
    fs::write(
        root.join("tools/bentoo-cli/.cache/node_modules/fixture/file.js"),
        "dependency",
    )
    .unwrap();
    assert_ne!(generator, watch::capture(root, "dash").unwrap());
    let dependency = watch::capture(root, "dash").unwrap();
    fs::create_dir(root.join("scripts/lib")).unwrap();
    fs::write(
        root.join("scripts/lib/app-artifacts.mjs"),
        "changed recipe helper",
    )
    .unwrap();
    let helper = watch::capture(root, "dash").unwrap();
    assert_ne!(dependency, helper);
    fs::write(root.join(".npmrc"), "ignore-scripts=false").unwrap();
    assert_ne!(helper, watch::capture(root, "dash").unwrap());
}

#[test]
fn native_dev_failed_build_never_replaces_last_good_generation() {
    let mut state = State::new("dash");
    state.publish("original".into()).unwrap();
    let digest = state.status.html_sha256.clone();
    state.begin();
    state.failed("actual syntax error");
    assert_eq!(state.status.generation, 1);
    assert_eq!(state.status.html_sha256, digest);
    assert_eq!(state.html.as_deref().unwrap().as_str(), "original");
    assert!(state.status.ready);
    assert_eq!(state.status.error.as_deref(), Some("actual syntax error"));
    state.publish("original".into()).unwrap();
    assert_eq!(state.status.generation, 1);
    state.publish("new".into()).unwrap();
    assert_eq!(state.status.generation, 2);
    assert!(state.status.error.is_none());
    state.failed(&"界".repeat(20_000));
    assert!(state.status.error.unwrap().len() < 17 * 1024);
}

#[test]
fn native_dev_client_only_offers_explicit_refresh_and_is_transient() {
    let html = http::decorate(
        "<!doctype html><html><head></head><body>document</body></html>",
        9,
    )
    .unwrap();
    assert!(html.contains("data-bento-transient=\"native-dev\" data-bentoo-dev-generation=\"9\""));
    assert!(http::decorate(&html, 10).is_err());
    let client = include_str!("client.js");
    assert!(!client
        .to_ascii_lowercase()
        .contains(concat!("</scr", "ipt")));
    assert!(client.contains("refresh.addEventListener('click', () => location.reload())"));
    for forbidden in [
        "localStorage",
        "sessionStorage",
        "bento.doc",
        "bentoo.doc",
        "loadDoc",
        "JSON.stringify",
    ] {
        assert!(
            !client.contains(forbidden),
            "development client must not access/persist the document: {forbidden}"
        );
    }
}

#[test]
fn native_dev_output_preflight_preserves_linked_directories_and_hardlink_sentinels() {
    let fixture = Fixture::new();
    let outside = fixture.stage.path.join("outside-output");
    fs::create_dir(&outside).unwrap();
    let sentinel = outside.join("sentinel");
    fs::write(&sentinel, b"external sentinel").unwrap();
    let output = fixture.stage.path.join("dash/dist-single");
    #[cfg(windows)]
    std::os::windows::fs::symlink_dir(&outside, &output).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(&outside, &output).unwrap();
    assert!(build::output_preflight(&fixture.stage.path, "dash").is_err());
    assert_eq!(fs::read(&sentinel).unwrap(), b"external sentinel");
    #[cfg(windows)]
    fs::remove_dir(&output).unwrap();
    #[cfg(unix)]
    fs::remove_file(&output).unwrap();
    fs::create_dir(&output).unwrap();
    for name in [
        "Bento_Dash.bento.html",
        "bentoo_dash.bento.html",
        "native-build.json",
    ] {
        let alias = output.join(name);
        fs::hard_link(&sentinel, &alias).unwrap();
        assert!(build::output_preflight(&fixture.stage.path, "dash").is_err());
        assert_eq!(fs::read(&sentinel).unwrap(), b"external sentinel");
        assert_eq!(fs::read(&alias).unwrap(), b"external sentinel");
        fs::remove_file(alias).unwrap();
    }
    let held = build::output_preflight(&fixture.stage.path, "dash").unwrap();
    held.check().unwrap();
}

#[test]
fn native_dev_output_preflight_refuses_existing_staged_names_and_nonregular_leaves() {
    let fixture = Fixture::new();
    let output = fixture.stage.path.join("dash/dist-single");
    fs::create_dir(&output).unwrap();
    let staged = output.join("bentoo_dash.bento.native-12345.tmp");
    fs::write(&staged, b"retained unknown prior stage").unwrap();
    assert!(build::output_preflight(&fixture.stage.path, "dash").is_err());
    assert_eq!(fs::read(&staged).unwrap(), b"retained unknown prior stage");
    fs::remove_file(staged).unwrap();
    fs::create_dir(output.join("native-build.json")).unwrap();
    assert!(build::output_preflight(&fixture.stage.path, "dash").is_err());
    assert!(output.join("native-build.json").is_dir());
}

#[test]
fn native_dev_http_routes_host_and_generation_bytes_are_bounded() {
    let fixture = Fixture::new();
    let state = shared();
    let cancel = Arc::new(AtomicBool::new(false));
    state
        .lock()
        .unwrap()
        .publish("<html><head></head><body>first</body></html>".into())
        .unwrap();
    let server = http::Server::start(&fixture.options(), Arc::clone(&state), cancel).unwrap();
    let address = server.address;
    let host = address.to_string();
    let good = request(address, "/", &host, "GET");
    let good = String::from_utf8(good).unwrap();
    assert!(good.starts_with("HTTP/1.1 200"));
    assert!(good.contains("<body>first</body>"));
    for route in [
        "/../Cargo.toml",
        "/%2e%2e/Cargo.toml",
        "/@fs/C:/Windows/win.ini",
        "/kernel/src/save.ts",
    ] {
        assert!(request(address, route, &host, "GET").starts_with(b"HTTP/1.1 404"));
    }
    assert!(request(address, "/", "evil.invalid", "GET").starts_with(b"HTTP/1.1 400"));
    assert!(request(address, "/", &host, "POST").starts_with(b"HTTP/1.1 405"));
    let status = request(address, "/__bentoo_dev/status", &host, "GET");
    let from = status.windows(4).position(|s| s == b"\r\n\r\n").unwrap() + 4;
    let value: serde_json::Value = serde_json::from_slice(&status[from..]).unwrap();
    assert_eq!(value["generation"], 1);
    assert_eq!(value["refresh"], "explicit-full-page-refresh");
    let idle = TcpStream::connect(address).unwrap();
    server.stop().unwrap();
    drop(idle);
}

#[test]
fn native_dev_watcher_rejects_mid_build_edits_and_recovers_without_reloading() {
    let fixture = Fixture::new();
    let options = fixture.options();
    let state = shared();
    let cancel = Arc::new(AtomicBool::new(false));
    let thread_state = Arc::clone(&state);
    let thread_cancel = Arc::clone(&cancel);
    let source = options.root.join("dash/src/main.ts");
    let handle = thread::spawn(move || {
        let mut count = 0;
        watch::run_with(&options, &thread_state, &thread_cancel, &mut || {
            count += 1;
            if count == 1 {
                fs::write(&source, "changed during build").unwrap();
            }
            if fs::read_to_string(&source).unwrap() == "syntax error" {
                return Err(invalid("synthetic compiler syntax error"));
            }
            Ok(format!("built {count}"))
        })
        .unwrap();
    });
    until(|| state.lock().unwrap().status.ready);
    assert_eq!(
        state.lock().unwrap().html.as_deref().unwrap().as_str(),
        "built 2"
    );
    fs::write(fixture.stage.path.join("dash/src/main.ts"), "syntax error").unwrap();
    until(|| {
        state.lock().unwrap().status.error.as_deref() == Some("synthetic compiler syntax error")
    });
    assert_eq!(state.lock().unwrap().status.generation, 1);
    fs::write(fixture.stage.path.join("dash/src/main.ts"), "fixed source").unwrap();
    until(|| state.lock().unwrap().status.generation == 2);
    cancel.store(true, Ordering::Release);
    handle.join().unwrap();
}
