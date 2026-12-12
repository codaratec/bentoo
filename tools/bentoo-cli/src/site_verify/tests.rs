// SPDX-License-Identifier: MIT
use super::oracle::{fixture_files, fixture_key};
use super::*;

#[test]
fn cli_explicit_tree_and_public_key_verify_actual_loopback_bytes() {
    let root = crate::default_root().unwrap();
    let fixture = Fixture::new();
    let server = Server::start(fixture.files.clone(), Knobs::default());
    let key = fixture._stage.path.join("public-key.json");
    fs::write(&key, serde_json::to_vec(&fixture.public).unwrap()).unwrap();
    let args = vec![
        "site-verify".into(),
        "--root".into(),
        root.to_str().unwrap().into(),
        "--tree".into(),
        fixture.tree.to_str().unwrap().into(),
        "--base".into(),
        server.origin.clone(),
        "--public-key".into(),
        key.to_str().unwrap().into(),
        "--concurrency".into(),
        "2".into(),
        "--json".into(),
    ];
    run(&args).unwrap();
    let mut private = fixture.public.clone();
    private["d"] = json!("not-admitted");
    fs::write(&key, serde_json::to_vec(&private).unwrap()).unwrap();
    let error = run(&args).unwrap_err();
    assert_eq!(error.exit_code, 1);
    assert!(error
        .message
        .contains("public key without private material"));
}

#[test]
fn mutations_after_filter_cannot_produce_a_successful_report() {
    let original = crate::default_root().unwrap();
    for mutation in ["body", "membership", "authority", "anchor"] {
        let stage =
            crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize().unwrap()).unwrap();
        fs::create_dir_all(stage.path.join("scripts")).unwrap();
        fs::create_dir_all(stage.path.join("kernel/src")).unwrap();
        fs::create_dir(stage.path.join("tree")).unwrap();
        fs::copy(original.join(SOURCE), stage.path.join(SOURCE)).unwrap();
        let anchor = "kernel/src/update.ts";
        fs::copy(original.join(anchor), stage.path.join(anchor)).unwrap();
        fs::write(stage.path.join("tree/index.html"), b"before").unwrap();
        let options = Options {
            tree: stage.path.join("tree"),
            base: "http://127.0.0.1:12345".into(),
            candidate: None,
            preview: false,
            allow: vec![],
            concurrency: 1,
            public_key: None,
        };
        let error = verify_inner(
            &stage.path,
            &options,
            &RecordedFetcher {
                map: BTreeMap::new(),
            },
            || match mutation {
                "body" => fs::write(stage.path.join("tree/index.html"), b"changed"),
                "membership" => fs::write(stage.path.join("tree/new.txt"), b"new"),
                "authority" => {
                    let source = fs::read_to_string(stage.path.join(SOURCE))?;
                    fs::write(
                        stage.path.join(SOURCE),
                        if source.contains("\r\n") {
                            source.replace("\r\n", "\n")
                        } else {
                            source.replace('\n', "\r\n")
                        },
                    )
                }
                _ => {
                    let mut source = fs::read(stage.path.join(anchor))?;
                    source.extend_from_slice(b"\n// changed after filtering\n");
                    fs::write(stage.path.join(anchor), source)
                }
            },
        )
        .unwrap_err();
        assert!(
            error.to_string().contains("changed") || error.to_string().contains("membership"),
            "{mutation}: {error}"
        );
    }
}

#[test]
fn real_response_budget_failure_cannot_be_accepted_by_allow() {
    let root = crate::default_root().unwrap();
    let stage =
        crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize().unwrap()).unwrap();
    let files = BTreeMap::from([
        ("index.html".into(), b"landing".to_vec()),
        ("404.html".into(), b"missing".to_vec()),
    ]);
    for (name, bytes) in &files {
        fs::write(stage.path.join(name), bytes).unwrap();
    }
    let server = Server::start(
        files,
        Knobs {
            oversized_length: true,
            ..Knobs::default()
        },
    );
    let (_, public, _) = fixture_key();
    let options = Options {
        tree: stage.path.clone(),
        base: server.origin.clone(),
        candidate: None,
        preview: false,
        allow: vec![".*".into()],
        concurrency: 2,
        public_key: Some(public),
    };
    let error = verify(&root, &options).unwrap_err();
    assert!(
        error.to_string().contains("response body budget"),
        "{error}"
    );
}

use std::{
    fs,
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    thread::{self, JoinHandle},
    time::Duration,
};
pub(super) struct RecordedFetcher {
    map: BTreeMap<String, Response>,
}
impl RecordedFetcher {
    pub fn from_value(v: &Value) -> Self {
        Self {
            map: v
                .as_object()
                .unwrap()
                .iter()
                .map(|(u, r)| {
                    (
                        u.clone(),
                        Response {
                            status: r["status"].as_u64().unwrap() as u16,
                            headers: serde_json::from_value(r["headers"].clone()).unwrap(),
                            body: serde_json::from_value(r["body"].clone()).unwrap(),
                        },
                    )
                })
                .collect(),
        }
    }
}
impl Fetcher for RecordedFetcher {
    fn get(&self, url: &str) -> io::Result<Response> {
        self.map
            .get(url)
            .cloned()
            .ok_or_else(|| invalid(format!("undeclared test request {url}")))
    }
}
pub(super) struct Fixture {
    pub _stage: crate::deck_assets::Stage,
    pub tree: PathBuf,
    pub files: BTreeMap<String, Vec<u8>>,
    pub public: Value,
}
impl Fixture {
    pub fn new() -> Self {
        let stage =
            crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize().unwrap()).unwrap();
        let tree = stage.path.join("tree");
        fs::create_dir(&tree).unwrap();
        let (key, public, _) = fixture_key();
        let files = fixture_files(&key);
        for (name, bytes) in &files {
            let p = tree.join(name);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, bytes).unwrap();
        }
        Self {
            _stage: stage,
            tree,
            files,
            public,
        }
    }
}
#[derive(Default, Clone)]
struct Knobs {
    pages_html: bool,
    redirect_cors: bool,
    no_acao_json: bool,
    nosniff: bool,
    tamper: bool,
    cache404: bool,
    noindex: bool,
    codec: Option<&'static str>,
    oversized_length: bool,
}
struct Server {
    origin: String,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    requests: Arc<Mutex<Vec<(String, String)>>>,
}
impl Server {
    fn start(files: BTreeMap<String, Vec<u8>>, knobs: Knobs) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let origin = format!("http://{}", listener.local_addr().unwrap());
        let stop = Arc::new(AtomicBool::new(false));
        let s = stop.clone();
        let requests = Arc::new(Mutex::new(vec![]));
        let observed = requests.clone();
        let server_origin = origin.clone();
        let task = thread::spawn(move || {
            while !s.load(Ordering::Acquire) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        stream.set_nonblocking(false).unwrap();
                        stream
                            .set_read_timeout(Some(Duration::from_secs(3)))
                            .unwrap();
                        let mut request = vec![];
                        let mut byte = [0; 1];
                        while request.len() < 65536 && stream.read_exact(&mut byte).is_ok() {
                            request.push(byte[0]);
                            if request.ends_with(b"\r\n\r\n") {
                                break;
                            }
                        }
                        let header = String::from_utf8_lossy(&request);
                        let target = header
                            .lines()
                            .next()
                            .and_then(|l| l.split_whitespace().nth(1))
                            .unwrap_or("/");
                        let origin_header = header
                            .lines()
                            .skip(1)
                            .filter_map(|s| s.split_once(':'))
                            .find(|(k, _)| k.eq_ignore_ascii_case("origin"))
                            .map_or("", |(_, v)| v.trim());
                        observed
                            .lock()
                            .unwrap()
                            .push((target.into(), origin_header.into()));
                        let path = target.split('?').next().unwrap();
                        let mut headers = BTreeMap::<String, String>::new();
                        headers.insert("access-control-allow-origin".into(), "*".into());
                        let mut status = 200;
                        let redirect = knobs.pages_html && path.ends_with(".html");
                        let (name, mut body) = if redirect {
                            status = 308;
                            headers
                                .insert("location".into(), path.trim_end_matches(".html").into());
                            if !knobs.redirect_cors {
                                headers.remove("access-control-allow-origin");
                            }
                            headers.insert("content-type".into(), "text/html".into());
                            (String::new(), b"moved".to_vec())
                        } else {
                            let name = path.trim_start_matches('/');
                            let index = if name.is_empty() {
                                "index.html".into()
                            } else {
                                format!("{name}index.html")
                            };
                            if path.ends_with('/') && files.contains_key(&index) {
                                (index.clone(), files[&index].clone())
                            } else if files.keys().any(|n| n.starts_with(&format!("{name}/"))) {
                                if files.contains_key(&format!("{name}/index.html")) {
                                    status = 301;
                                    headers.insert(
                                        "location".into(),
                                        format!("{server_origin}{path}/"),
                                    );
                                    headers.insert("content-type".into(), "text/html".into());
                                    (String::new(), b"moved".to_vec())
                                } else {
                                    status = 404;
                                    ("404.html".into(), files["404.html"].clone())
                                }
                            } else if files.contains_key(name) && !name.contains("_headers") {
                                (name.into(), files[name].clone())
                            } else if files.contains_key(&format!("{name}.html")) {
                                (
                                    format!("{name}.html"),
                                    files[&format!("{name}.html")].clone(),
                                )
                            } else {
                                status = 404;
                                ("404.html".into(), files["404.html"].clone())
                            }
                        };
                        if !headers.contains_key("content-type") {
                            headers.insert(
                                "content-type".into(),
                                if name.ends_with(".html") {
                                    "text/html; charset=utf-8"
                                } else if name.ends_with(".json") {
                                    "application/json; charset=utf-8"
                                } else if name.ends_with(".png") {
                                    "image/png"
                                } else {
                                    "application/octet-stream"
                                }
                                .into(),
                            );
                        }
                        if status == 200 || status == 301 || status == 308 {
                            headers.insert("cache-control".into(), "max-age=600".into());
                        }
                        if knobs.no_acao_json && name.ends_with(".json") {
                            headers.remove("access-control-allow-origin");
                        }
                        if knobs.nosniff {
                            headers.insert("x-content-type-options".into(), "nosniff".into());
                        }
                        if knobs.cache404 && status == 404 {
                            headers.insert("cache-control".into(), "max-age=600".into());
                        }
                        if knobs.noindex {
                            headers.insert("x-robots-tag".into(), "noindex".into());
                        }
                        if knobs.tamper && name.ends_with(".bento.html") {
                            body.push(b' ');
                        }
                        if let Some(codec) = knobs.codec {
                            let mut out = vec![];
                            if codec == "gzip" {
                                let mut writer = flate2::write::GzEncoder::new(
                                    &mut out,
                                    flate2::Compression::default(),
                                );
                                writer.write_all(&body).unwrap();
                                writer.finish().unwrap();
                            } else if codec == "deflate" {
                                let mut writer = flate2::write::ZlibEncoder::new(
                                    &mut out,
                                    flate2::Compression::default(),
                                );
                                writer.write_all(&body).unwrap();
                                writer.finish().unwrap();
                            } else {
                                brotli::CompressorReader::new(body.as_slice(), 4096, 5, 22)
                                    .read_to_end(&mut out)
                                    .unwrap();
                            }
                            body = out;
                            headers.insert("content-encoding".into(), codec.into());
                        }
                        let mut response =
                            format!(
                            "HTTP/1.1 {status} Test\r\nConnection: close\r\nContent-Length: {}\r\n",
                            if knobs.oversized_length { MAX_FILE as usize + 1 } else { body.len() }
                        );
                        for (k, v) in headers {
                            response.push_str(&format!("{k}: {v}\r\n"))
                        }
                        response.push_str("\r\n");
                        let _ = stream.write_all(response.as_bytes());
                        let _ = stream.write_all(&body);
                    }
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(2))
                    }
                    Err(_) => break,
                }
            }
        });
        Self {
            origin,
            stop,
            thread: Some(task),
            requests,
        }
    }
}
impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        let _ = TcpStream::connect(self.origin.trim_start_matches("http://"));
        if let Some(task) = self.thread.take() {
            task.join().unwrap();
        }
    }
}
fn options(f: &Fixture, base: &Server, candidate: Option<&Server>) -> Options {
    Options {
        tree: f.tree.clone(),
        base: base.origin.clone(),
        candidate: candidate.map(|s| s.origin.clone()),
        preview: false,
        allow: vec![],
        concurrency: 8,
        public_key: Some(f.public.clone()),
    }
}
#[test]
fn published_plan_preserves_literal_rules_and_utf16_directory_order() {
    let files = [
        "index.html",
        "help/index.html",
        "hello.bento.html",
        "fooindex.html",
        "nested/_headers",
        "_headers",
        "releases/slides/manifest.json",
        "x/\u{10000}/a.txt",
        "x/\u{e000}/b.txt",
    ]
    .map(String::from);
    let p = url_plan(&files);
    let paths = p.iter().map(|x| x.path.as_str()).collect::<Vec<_>>();
    assert!(
        paths.contains(&"/")
            && paths.contains(&"/help/")
            && paths.contains(&"/help")
            && paths.contains(&"/hello.bento")
    );
    assert!(!paths.contains(&"/_headers"));
    assert!(paths.contains(&"/nested/_headers"));
    assert!(!paths.contains(&"/fooindex"));
    let a = paths.iter().position(|p| *p == "/x/\u{10000}/").unwrap();
    let b = paths.iter().position(|p| *p == "/x/\u{e000}/").unwrap();
    assert!(a < b);
}
#[test]
fn pure_header_comparison_and_real_updater_key_keep_original_semantics() {
    let a = Observed {
        status: 301,
        headers: BTreeMap::from([(
            "location".into(),
            "https://bento.page/help/#fragment".into(),
        )]),
        sha: "a".into(),
        cf_cache: None,
    };
    let mut b = a.clone();
    b.headers.insert("location".into(), "/help/".into());
    b.sha = "b".into();
    assert!(
        compare_responses(&a, &b, "https://bento.page", "https://preview.test", false)
            .fails
            .is_empty()
    );
    b.headers.insert("location".into(), "/help".into());
    assert_eq!(
        compare_responses(&a, &b, "https://bento.page", "https://preview.test", false)
            .fails
            .len(),
        1
    );
    let root = crate::default_root().unwrap();
    let source = text(
        &read_verified_file(&root.join("kernel/src/update.ts"), 4 * 1024 * 1024)
            .unwrap()
            .unwrap(),
    );
    update::validate_key(&release_jwk(&source).unwrap()).unwrap();
    assert!(release_jwk("const PUBLIC_KEY_JWK = {}").is_err());
}
#[test]
fn actual_http_bytes_signed_hops_mutants_origin_and_all_content_encodings() {
    let root = crate::default_root().unwrap();
    let fixture = Fixture::new();
    let live = Server::start(fixture.files.clone(), Knobs::default());
    let same = Server::start(fixture.files.clone(), Knobs::default());
    let good = verify(&root, &options(&fixture, &live, Some(&same))).unwrap();
    assert!(good.failures.is_empty(), "{:?}", good.failures);
    assert_eq!(
        good.notes
            .iter()
            .filter(|n| n.contains("shell matches its pin"))
            .count(),
        2
    );
    assert_eq!(
        good.notes
            .iter()
            .filter(|n| n.contains("1 pack(s) match"))
            .count(),
        2
    );
    for (knobs, needle) in [
        (
            Knobs {
                pages_html: true,
                ..Knobs::default()
            },
            "status 200 → 308",
        ),
        (
            Knobs {
                no_acao_json: true,
                ..Knobs::default()
            },
            "no CORS grant",
        ),
        (
            Knobs {
                nosniff: true,
                ..Knobs::default()
            },
            "x-content-type-options",
        ),
        (
            Knobs {
                tamper: true,
                ..Knobs::default()
            },
            "sha256",
        ),
        (
            Knobs {
                cache404: true,
                ..Knobs::default()
            },
            "cache-control",
        ),
        (
            Knobs {
                noindex: true,
                ..Knobs::default()
            },
            "x-robots-tag",
        ),
    ] {
        let candidate = Server::start(fixture.files.clone(), knobs);
        let r = verify(&root, &options(&fixture, &live, Some(&candidate))).unwrap();
        assert!(
            r.failures.iter().any(|f| f.contains(needle)),
            "{needle}: {:?}",
            r.failures
        );
    }
    let candidate = Server::start(
        fixture.files.clone(),
        Knobs {
            pages_html: true,
            redirect_cors: true,
            ..Knobs::default()
        },
    );
    let r = verify(&root, &options(&fixture, &live, Some(&candidate))).unwrap();
    assert!(r.failures.iter().any(|f| f.contains("status 200 → 308")));
    assert!(!r.failures.iter().any(|f| f.contains("update path")));
    for codec in ["gzip", "deflate", "br"] {
        let candidate = Server::start(
            fixture.files.clone(),
            Knobs {
                codec: Some(codec),
                ..Knobs::default()
            },
        );
        let r = verify(&root, &options(&fixture, &live, Some(&candidate))).unwrap();
        assert!(r.failures.is_empty(), "{codec}: {:?}", r.failures);
    }
    assert!(live
        .requests
        .lock()
        .unwrap()
        .iter()
        .all(|(_, o)| o == "null"));
    assert!(same
        .requests
        .lock()
        .unwrap()
        .iter()
        .any(|(p, _)| p.contains("packs/bento-slides")));
}
#[test]
fn update_cors_requires_each_hop_and_caps_redirects_without_network() {
    let origin = "http://127.0.0.1:12345";
    let mut map = BTreeMap::new();
    for i in 0..=7 {
        map.insert(
            format!("{origin}/{i}"),
            Response {
                status: 302,
                headers: BTreeMap::from([
                    ("location".into(), format!("/{}", i + 1)),
                    ("access-control-allow-origin".into(), "*".into()),
                ]),
                body: vec![],
            },
        );
    }
    let fetch = RecordedFetcher { map };
    let r = update::cors_fetch(&format!("{origin}/0"), &fetch).unwrap();
    assert_eq!(r.hops.len(), 6);
    assert_eq!(r.error.as_deref(), Some("too many redirects"));
    let mut map = fetch.map;
    map.get_mut(&format!("{origin}/2"))
        .unwrap()
        .headers
        .remove("access-control-allow-origin");
    let r = update::cors_fetch(&format!("{origin}/0"), &RecordedFetcher { map }).unwrap();
    assert_eq!(r.hops.len(), 3);
    assert!(r.error.unwrap().contains("at 302"));
}
#[test]
fn signature_exact_bytes_tampering_loose_ascii_base64_and_wrong_keys() {
    let (key, public, _) = fixture_key();
    let p = json!({"n":"é🚀","order":[1,2]});
    let envelope = oracle::signed(&key, &p);
    let vkey = update::validate_key(&public).unwrap();
    assert_eq!(
        update::verify_envelope(envelope.as_bytes(), &vkey).unwrap(),
        p
    );
    let mut e: Value = serde_json::from_str(&envelope).unwrap();
    let sig = e["sig"].as_str().unwrap().to_string();
    e["sig"] = json!(format!(" \n{}#\t", sig.replace('+', "-").replace('/', "_")));
    assert_eq!(
        update::verify_envelope(serde_json::to_string(&e).unwrap().as_bytes(), &vkey).unwrap(),
        p
    );
    e["payload"] = json!(format!(" {}", e["payload"].as_str().unwrap()));
    assert_eq!(
        update::verify_envelope(serde_json::to_string(&e).unwrap().as_bytes(), &vkey)
            .unwrap_err()
            .to_string(),
        "signature INVALID"
    );
    let (_, wrong, _) = fixture_key();
    assert!(
        update::verify_envelope(envelope.as_bytes(), &update::validate_key(&wrong).unwrap())
            .is_err()
    );
}
#[test]
fn tree_drift_links_authority_and_cli_usage_cannot_be_certified() {
    let f = Fixture::new();
    let snapshot = Tree::capture(&f.tree).unwrap();
    fs::write(f.tree.join("unexpected.bin"), b"new").unwrap();
    assert!(snapshot.snapshot.verify().is_err());
    let temporary =
        crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize().unwrap()).unwrap();
    fs::create_dir(temporary.path.join("scripts")).unwrap();
    fs::write(temporary.path.join(SOURCE), "fake").unwrap();
    assert!(check_authority(&temporary.path).is_err());
    #[cfg(windows)]
    {
        use std::os::windows::fs::symlink_file;
        let link = f.tree.join("linked.txt");
        if symlink_file(f.tree.join("index.html"), &link).is_ok() {
            assert!(Tree::capture(&f.tree).is_err());
        }
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(f.tree.join("index.html"), f.tree.join("linked.txt")).unwrap();
        assert!(Tree::capture(&f.tree).is_err());
    }
    assert!(parse_base("file:///private").is_err());
    assert!(parse_base("http://user:secret@127.0.0.1").is_err());
    for args in [
        vec!["site-verify"],
        vec!["site-verify", "--tree"],
        vec!["site-verify", "--unknown", "x"],
    ] {
        let e = run(&args.into_iter().map(String::from).collect::<Vec<_>>()).unwrap_err();
        assert_eq!(e.exit_code, 2);
    }
}
