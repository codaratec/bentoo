// SPDX-License-Identifier: MIT
use super::*;
use std::{
    fs,
    io::{Read, Write},
    net::SocketAddr,
    time::Instant,
};
pub(super) fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}
pub(super) fn worker() -> String {
    fs::read_to_string(at(&root(), "server/signin/src/worker.js"))
        .unwrap()
        .replace("\r\n", "\n")
}
pub(super) struct Fixture {
    pub stage: crate::deck_assets::Stage,
    pub dir: PathBuf,
}
impl Fixture {
    pub fn new() -> Self {
        let stage =
            crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize().unwrap()).unwrap();
        let dir = stage.path.join("signin");
        fs::create_dir(&dir).unwrap();
        fs::create_dir(dir.join("src")).unwrap();
        fs::create_dir(dir.join("public")).unwrap();
        fs::write(at(&dir, "src/worker.js"), worker()).unwrap();
        for entry in fs::read_dir(at(&root(), "server/signin/public")).unwrap() {
            let entry = entry.unwrap();
            assert!(entry.file_type().unwrap().is_file());
            fs::copy(entry.path(), dir.join("public").join(entry.file_name())).unwrap();
        }
        Self { stage, dir }
    }
    pub fn site(&self) -> Site {
        Site::load(&root(), &self.dir).unwrap()
    }
    pub fn start(&self) -> Server {
        start(
            &root(),
            &Options {
                dir: self.dir.clone(),
                port: 0,
            },
        )
        .unwrap()
    }
    pub fn mutate(&self, old: &str, new: &str) {
        let text = fs::read_to_string(at(&self.dir, "src/worker.js")).unwrap();
        assert_eq!(
            text.matches(old).count(),
            1,
            "worker mutation must apply exactly once"
        );
        fs::write(at(&self.dir, "src/worker.js"), text.replace(old, new)).unwrap();
    }
}
fn client() -> reqwest::blocking::Client {
    reqwest::blocking::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(5))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .unwrap()
}
fn response(server: &Server, path: &str, method: reqwest::Method) -> reqwest::blocking::Response {
    client()
        .request(method, format!("{}{path}", server.url))
        .send()
        .unwrap()
}
fn request_raw(server: &Server, bytes: &[u8]) -> Vec<u8> {
    let address: SocketAddr = server.url.trim_start_matches("http://").parse().unwrap();
    let mut stream = TcpStream::connect(address).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    stream.write_all(bytes).unwrap();
    stream.shutdown(Shutdown::Write).unwrap();
    let mut out = vec![];
    stream.read_to_end(&mut out).unwrap();
    out
}
#[test]
fn signin_model_reads_actual_data_and_refuses_algorithm_or_effect_drift() {
    let text = worker();
    let actual = model::parse(&text).unwrap();
    assert_eq!(actual.files.len(), 10);
    assert_eq!(
        actual.files["/setup"],
        ("/setup.html".into(), "text/html; charset=utf-8".into())
    );
    assert_eq!(actual.headers("type/x")["content-type"], "type/x");
    assert_eq!(actual.headers("type/x")["x-frame-options"], "DENY");
    for (old, new) in [
        ("return answer(405,", "return answer(403,"),
        (
            "'/': ['/index.html'",
            "'/': [fetch('https://outside.invalid/'), '/index.html'",
        ),
        (
            "'cache-control': 'no-cache'",
            "get 'cache-control'(){return 'no-cache'}",
        ),
        (
            "'cache-control': 'no-cache'",
            "'cache-control': (Object.hasOwn = () => true, 'no-cache')",
        ),
        ("'cache-control': 'no-cache'", "'cache-control': '\\ud800'"),
        ("'cache-control': 'no-cache'", "'content-length': '1'"),
        (
            "'cache-control': 'no-cache'",
            "'cache-control': 'bad\\r\\nheader: yes'",
        ),
        (
            "export const DIRECTORY_ORIGIN",
            "import 'outside';\nexport const DIRECTORY_ORIGIN",
        ),
    ] {
        assert!(
            model::parse(&text.replace(old, new)).is_err(),
            "worker effect/drift must refuse: {new}"
        );
    }
    let changed = model::parse(&text.replace("'no-cache'", "'max-age=10'")).unwrap();
    assert_eq!(changed.headers("text/plain")["cache-control"], "max-age=10");
    let duplicate = model::parse(&text.replace(
        "'cache-control': 'no-cache'",
        "'X-Data': 'first', 'x-data': 'second', 'cache-control': 'old', 'cache-control': 'last'",
    ))
    .unwrap();
    let h = duplicate.headers("text/plain");
    assert_eq!(h["x-data"], "first, second");
    assert_eq!(h["cache-control"], "last");
}
#[test]
fn signin_real_http_routes_headers_bodies_and_hot_reads() {
    let fixture = Fixture::new();
    let mut server = fixture.start();
    let site = fixture.site();
    for (route, (asset, kind)) in &site.worker.files {
        let expected = fs::read(
            fixture
                .dir
                .join("public")
                .join(asset.trim_start_matches('/')),
        )
        .unwrap();
        let r = response(
            &server,
            &format!("{route}?query=kept"),
            reqwest::Method::GET,
        );
        assert_eq!(r.status().as_u16(), 200);
        assert_eq!(r.headers()["content-type"], kind.as_str());
        for (k, v) in site.worker.headers(kind) {
            assert_eq!(
                r.headers().get(k.as_str()).unwrap().as_bytes(),
                v.as_bytes()
            );
        }
        assert_eq!(r.bytes().unwrap().as_ref(), expected);
        let r = response(&server, route, reqwest::Method::HEAD);
        assert_eq!(r.status().as_u16(), 200);
        assert!(r.bytes().unwrap().is_empty());
    }
    for path in [
        "/.well-known/webauthn",
        "/index.html",
        "/setup/",
        "/SIGNIN.JS",
        "/constructor",
        "/toString",
        "/%2e%2e/no-such-file",
    ] {
        let r = response(&server, path, reqwest::Method::GET);
        assert_eq!(r.status().as_u16(), 404);
        assert_eq!(r.headers()["x-frame-options"], "DENY");
        assert_eq!(r.text().unwrap(), "Not found\n");
    }
    for method in [
        reqwest::Method::POST,
        reqwest::Method::PUT,
        reqwest::Method::DELETE,
        reqwest::Method::OPTIONS,
    ] {
        let r = client()
            .request(method, format!("{}/", server.url))
            .body("ignored body")
            .send()
            .unwrap();
        assert_eq!(r.status().as_u16(), 405);
        assert_eq!(r.text().unwrap(), "Method not allowed\n");
    }
    let asset = at(&fixture.dir, "public/signin.js");
    fs::write(&asset, b"changed hot bytes\0\xff").unwrap();
    assert_eq!(
        response(&server, "/signin.js", reqwest::Method::GET)
            .bytes()
            .unwrap()
            .as_ref(),
        b"changed hot bytes\0\xff"
    );
    fs::rename(&asset, at(&fixture.dir, "public/signin.old")).unwrap();
    assert_eq!(
        response(&server, "/signin.js", reqwest::Method::GET)
            .status()
            .as_u16(),
        404
    );
    fs::write(&asset, b"restored").unwrap();
    assert_eq!(
        response(&server, "/signin.js", reqwest::Method::GET)
            .bytes()
            .unwrap()
            .as_ref(),
        b"restored"
    );
    fixture.mutate(
        "'cache-control': 'no-cache'",
        "'cache-control': 'new-worker'",
    );
    assert_eq!(
        response(&server, "/", reqwest::Method::GET).headers()["cache-control"],
        "no-cache"
    );
    let mut newer = fixture.start();
    assert_eq!(
        response(&newer, "/", reqwest::Method::GET).headers()["cache-control"],
        "new-worker"
    );
    newer.close().unwrap();
    server.close().unwrap();
    server.close().unwrap();
}
#[test]
fn signin_asset_binding_missing_errors_mapping_and_no_network() {
    let fixture = Fixture::new();
    let site = fixture.site();
    let r = site
        .response_with_assets("GET", "https://signin.id.bento.page/", |_| {
            Err(invalid("binding down"))
        })
        .unwrap();
    assert_eq!(r.status, 500);
    assert_eq!(r.body, b"Server error\n");
    assert_eq!(r.headers["x-frame-options"], "DENY");
    let r = site
        .response_with_assets("HEAD", "https://signin.id.bento.page/", |_| {
            Err(invalid("binding down"))
        })
        .unwrap();
    assert_eq!(r.status, 500);
    assert!(r.body.is_empty());
    assert_eq!(
        site.response_with_assets("GET", "https://signin.id.bento.page/", |_| Ok(None))
            .unwrap()
            .status,
        404
    );
    fixture.mutate(
        "'/signin.js': ['/signin.js',",
        "'/signin.js': ['https://outside.invalid/nested/literal%20name',",
    );
    fs::create_dir(at(&fixture.dir, "public/nested")).unwrap();
    fs::write(
        at(&fixture.dir, "public/nested/literal%20name"),
        b"local bytes, never fetched remotely",
    )
    .unwrap();
    let site = fixture.site();
    assert_eq!(
        site.response("GET", "https://signin.id.bento.page/signin.js")
            .unwrap()
            .body,
        b"local bytes, never fetched remotely"
    );
    let mut called = false;
    assert_eq!(
        site.response_with_assets("POST", "invalid URL is ignored for refused methods", |_| {
            called = true;
            Ok(None)
        })
        .unwrap()
        .status,
        405
    );
    assert!(!called);
    fs::rename(fixture.dir.join("public"), fixture.dir.join("public-old")).unwrap();
    assert_eq!(
        fixture
            .site()
            .response("GET", "https://signin.id.bento.page/")
            .unwrap()
            .status,
        404
    );
}
#[test]
fn signin_native_hardening_refuses_link_escapes_and_bounded_http_ambiguity() {
    let fixture = Fixture::new();
    let sentinel = fixture.stage.path.join("outside.txt");
    fs::write(&sentinel, b"must not serve this").unwrap();
    let asset = at(&fixture.dir, "public/signin.js");
    fs::rename(&asset, at(&fixture.dir, "public/original.js")).unwrap();
    #[cfg(windows)]
    std::os::windows::fs::symlink_file(&sentinel, &asset).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(&sentinel, &asset).unwrap();
    let mut server = fixture.start();
    assert_eq!(
        response(&server, "/signin.js", reqwest::Method::GET)
            .status()
            .as_u16(),
        404
    );
    assert_eq!(fs::read(&sentinel).unwrap(), b"must not serve this");
    for request in [
        "GET / HTTP/1.1\r\nHost: one\r\nHost: two\r\n\r\n",
        "POST / HTTP/1.1\r\nHost: local\r\nContent-Length: 0\r\nContent-Length: 1\r\n\r\n",
        "POST / HTTP/1.1\r\nHost: local\r\nTransfer-Encoding: chunked\r\n\r\n0\r\n\r\n",
        "POST / HTTP/1.1\r\nHost: local\r\nContent-Length: 1048577\r\n\r\n",
        "POST / HTTP/1.1\r\nHost: local\r\nContent-Length: 5\r\n\r\nx",
        "GET //authority/path HTTP/1.1\r\nHost: local\r\n\r\n",
    ] {
        let r = request_raw(&server, request.as_bytes());
        assert!(r.starts_with(b"HTTP/1.1 400"));
    }
    // A virtual sign-in Host is intentional: browser rigs route the genuine
    // RP origin to a loopback socket. Host text never chooses an asset root.
    let r = request_raw(
        &server,
        b"GET / HTTP/1.1\r\nHost: signin.id.bento.page\r\n\r\n",
    );
    assert!(r.starts_with(b"HTTP/1.1 200"));
    server.close().unwrap();
}
#[test]
fn signin_default_cli_loopback_and_close_cancel_active_connections() {
    let args = |s: &[&str]| s.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let (_, o, m) = cli_options(&args(&["signin-serve"]), &root()).unwrap();
    assert_eq!(o.port, 8789);
    assert_eq!(o.dir, at(&root(), "server/signin"));
    assert!(!m);
    assert_eq!(
        cli_options(&args(&["signin-serve", "0"]), &root())
            .unwrap()
            .1
            .port,
        0
    );
    for a in [
        &["signin-serve", "--host", "0.0.0.0"][..],
        &["signin-serve", "65536"],
        &["signin-serve", "-1"],
        &["signin-serve", "0", "--port", "0"],
        &["signin-serve", "--dir"],
    ] {
        assert!(cli_options(&args(a), &root()).is_err());
    }
    let fixture = Fixture::new();
    let mut server = fixture.start();
    let address: SocketAddr = server.url.trim_start_matches("http://").parse().unwrap();
    assert!(address.ip().is_loopback());
    let mut sockets = vec![];
    for _ in 0..8 {
        let mut s = TcpStream::connect(address).unwrap();
        s.write_all(b"POST / HTTP/1.1\r\nHost: test\r\nContent-Length: 100\r\n\r\nx")
            .unwrap();
        sockets.push(s);
    }
    thread::sleep(Duration::from_millis(30));
    let started = Instant::now();
    server.close().unwrap();
    assert!(started.elapsed() < Duration::from_secs(2));
    assert!(TcpStream::connect(address).is_err());
    drop(sockets);
}
