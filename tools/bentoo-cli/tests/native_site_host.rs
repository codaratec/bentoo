// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
#[allow(dead_code)]
#[path = "../src/site_host.rs"]
mod site_host;

use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use site_host::*;
use std::{
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::atomic::{AtomicU64, Ordering},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

static NEXT_FIXTURE: AtomicU64 = AtomicU64::new(0);

fn create_fixture_base(parent: &Path, nonce: u128, next: &AtomicU64) -> io::Result<PathBuf> {
    for _ in 0..128 {
        // The `compare_exchange` loop is std's own `fetch_update` body, spelled
        // out for the crate's declared rust-version, where the renamed
        // `try_update` does not exist yet.
        let mut current = next.load(Ordering::Relaxed);
        let sequence = loop {
            let Some(following) = current.checked_add(1) else {
                return Err(io::Error::other("site host fixture counter exhausted"));
            };
            match next.compare_exchange(current, following, Ordering::Relaxed, Ordering::Relaxed) {
                Ok(_) => break current,
                Err(observed) => current = observed,
            }
        };
        let base = parent.join(format!(
            "bentoo-site-host-test-{}-{nonce}-{sequence}",
            std::process::id()
        ));
        match fs::create_dir(&base) {
            Ok(()) => return Ok(base),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::other(
        "site host fixture collision retry budget exhausted",
    ))
}

struct Fixture {
    parent: PathBuf,
    base: PathBuf,
    root: PathBuf,
    tree: PathBuf,
}
impl Fixture {
    fn new() -> Self {
        let parent = std::env::temp_dir().canonicalize().unwrap();
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let base = create_fixture_base(&parent, nonce, &NEXT_FIXTURE).unwrap();
        let root = base.join("repo");
        let tree = base.join("tree");
        fs::create_dir_all(root.join("site-src/host")).unwrap();
        fs::create_dir(&tree).unwrap();
        let real = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .canonicalize()
            .unwrap();
        for name in ["_headers", "wrangler.toml", ".assetsignore"] {
            fs::copy(
                real.join("site-src/host").join(name),
                root.join("site-src/host").join(name),
            )
            .unwrap();
        }
        Self {
            parent,
            base,
            root,
            tree,
        }
    }
    fn put(&self, name: &str, bytes: &[u8]) {
        let path = self.tree.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }
    fn sentinel_hosts(&self) {
        for name in HOST_FILES {
            self.put(name, format!("original {name}").as_bytes());
        }
    }
    fn assert_sentinels(&self) {
        for name in HOST_FILES {
            assert_eq!(
                fs::read(self.tree.join(name)).unwrap(),
                format!("original {name}").as_bytes()
            );
        }
    }
}
#[test]
fn same_clock_fixture_creation_is_unique_and_preserves_existing_paths() {
    let fixture = Fixture::new();
    let counter = AtomicU64::new(0);
    let occupied = fixture
        .base
        .join(format!("bentoo-site-host-test-{}-42-0", std::process::id()));
    fs::create_dir(&occupied).unwrap();
    fs::write(occupied.join("sentinel"), b"keep existing path").unwrap();
    let paths = thread::scope(|scope| {
        let handles = (0..8)
            .map(|_| scope.spawn(|| create_fixture_base(&fixture.base, 42, &counter).unwrap()))
            .collect::<Vec<_>>();
        handles
            .into_iter()
            .map(|handle| handle.join().unwrap())
            .collect::<Vec<_>>()
    });
    assert_eq!(
        paths
            .iter()
            .collect::<std::collections::BTreeSet<_>>()
            .len(),
        8
    );
    assert!(paths.iter().all(|path| path != &occupied && path.is_dir()));
    assert_eq!(
        fs::read(occupied.join("sentinel")).unwrap(),
        b"keep existing path"
    );
}
impl Drop for Fixture {
    fn drop(&mut self) {
        if self.base.parent() == Some(&self.parent)
            && self
                .base
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("bentoo-site-host-test-")
        {
            let _ = fs::remove_dir_all(&self.base);
        }
    }
}
fn strings(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| (*value).to_owned()).collect()
}
fn files() -> Vec<String> {
    strings(&[
        "index.html",
        "404.html",
        "404.bento.html",
        "hello.bento.html",
        "slides/index.html",
        "help/index.html",
        "gallery/picnic-playful.bento.html",
        "releases/slides/Bento_Slides.bento.html",
        "releases/slides/manifest.json",
        "releases/slides/packs/ja.json",
        "og.png",
        "llms.txt",
        "CNAME",
        ".nojekyll",
        "a/b/index.html",
        "a/b/c.html",
        "releases/slides/packs/ko.json",
        "schema/s-1.json",
        "schema/s-2.json",
        "agents.md",
        "skills/x/SKILL.md",
        "robots.txt",
        "LICENSE",
        "sitemap.xml",
        "skills/x.zip",
        "mixed/one.json",
        "mixed/two.md",
    ])
}

#[test]
fn redirect_forms_preserve_signed_paths_order_duplicates_and_original_bounds() {
    assert_eq!(workers_redirects(&[]).unwrap(), "\n");
    let output = workers_redirects(&strings(&[
        "a/b/index.html",
        "index.html",
        "x.bento.html",
        "x.json",
        "_headers",
    ]))
    .unwrap();
    assert_eq!(output, "/a/b/ /a/b/index.html 200\n/a/b /a/b/ 301\n/ /index.html 200\n/x.bento /x.bento.html 200\n");
    assert_eq!(
        workers_redirects(&strings(&["x.html", "x.html"])).unwrap(),
        "/x /x.html 200\n/x /x.html 200\n"
    );
    assert!(workers_redirects(
        &(0..950)
            .map(|i| format!("d{i}/index.html"))
            .collect::<Vec<_>>()
    )
    .is_ok());
    assert!(workers_redirects(
        &(0..951)
            .map(|i| format!("d{i}/index.html"))
            .collect::<Vec<_>>()
    )
    .is_err());
    let original = workers_redirects(&files()).unwrap();
    let mut reversed = files();
    reversed.reverse();
    assert_eq!(workers_redirects(&reversed).unwrap(), original);
    assert!(!original
        .lines()
        .any(|line| line.split(' ').next().unwrap().ends_with(".html")));
}

#[test]
fn header_types_consolidation_and_failures_match_the_original_contract() {
    assert_eq!(
        workers_headers(&[]).unwrap(),
        format!("{HEADERS_MARKER}\n\n")
    );
    let text = workers_headers(&files()).unwrap();
    assert!(text.contains(
        "/schema/:file\n  ! Content-Type\n  Content-Type: application/json; charset=utf-8"
    ));
    assert!(text.contains("/mixed/one.json\n") && text.contains("/mixed/two.md\n"));
    assert!(text.contains("/a/b\n  ! Content-Type\n"));
    assert!(text
        .contains("/skills/x.zip\n  ! Content-Type\n  Content-Type: application/x-zip-compressed"));
    assert!(!text.lines().any(|line| line.ends_with(".html")));
    assert!(workers_headers(&strings(&["font.woff2"])).is_err());
    assert!(workers_headers(&strings(&["UPPER.JSON"])).is_err());
    assert!(workers_headers(&(0..90).map(|i| format!("d{i}/a.json")).collect::<Vec<_>>()).is_ok());
    assert!(workers_headers(&(0..91).map(|i| format!("d{i}/a.json")).collect::<Vec<_>>()).is_err());
}

#[test]
fn stages_all_four_files_preserves_content_and_is_idempotent() {
    let fixture = Fixture::new();
    for file in files() {
        fixture.put(&file, b"content must remain unchanged");
    }
    fixture.put(".git/private", b"ignored source control metadata");
    let report = stage_host_files(&fixture.tree, &fixture.root).unwrap();
    assert_eq!(report.outputs.len(), 4);
    assert!(!report.files.iter().any(|path| path.starts_with(".git/")));
    assert_eq!(
        fs::read_to_string(fixture.tree.join("_redirects")).unwrap(),
        workers_redirects(&files()).unwrap()
    );
    for name in ["wrangler.toml", ".assetsignore"] {
        assert_eq!(
            fs::read(fixture.tree.join(name)).unwrap(),
            fs::read(fixture.root.join("site-src/host").join(name)).unwrap()
        );
    }
    let before = HOST_FILES.map(|name| fs::read(fixture.tree.join(name)).unwrap());
    let again = stage_host_files(&fixture.tree, &fixture.root).unwrap();
    assert_eq!(
        again
            .outputs
            .iter()
            .map(|out| &out.sha256)
            .collect::<Vec<_>>(),
        report
            .outputs
            .iter()
            .map(|out| &out.sha256)
            .collect::<Vec<_>>()
    );
    for (name, bytes) in HOST_FILES.into_iter().zip(before) {
        assert_eq!(fs::read(fixture.tree.join(name)).unwrap(), bytes);
    }
    assert_eq!(
        fs::read(fixture.tree.join("index.html")).unwrap(),
        b"content must remain unchanged"
    );
}

#[test]
fn unsupported_types_and_unsafe_route_names_do_not_replace_existing_outputs() {
    for path in [
        "asset.woff2",
        "a b.html",
        "a#b.html",
        "a%b.html",
        "a:b.html",
    ] {
        let fixture = Fixture::new();
        fixture.sentinel_hosts();
        // ':' is not a regular Windows filename (it names an alternate stream).
        if cfg!(windows) && path.contains(':') {
            continue;
        }
        fixture.put(path, b"unsupported");
        assert!(
            stage_host_files(&fixture.tree, &fixture.root).is_err(),
            "{path}"
        );
        fixture.assert_sentinels();
    }
    let fixture = Fixture::new();
    fixture.sentinel_hosts();
    fs::remove_file(fixture.tree.join("_redirects")).unwrap();
    fs::create_dir(fixture.tree.join("_redirects")).unwrap();
    assert!(stage_host_files(&fixture.tree, &fixture.root).is_err());
    assert_eq!(
        fs::read(fixture.tree.join("_headers")).unwrap(),
        b"original _headers"
    );
}

#[test]
fn invalid_template_and_authored_output_refusal_happen_before_writes() {
    let fixture = Fixture::new();
    fixture.sentinel_hosts();
    fixture.put("index.html", b"x");
    fs::write(fixture.root.join("site-src/host/_headers"), [0xff]).unwrap();
    assert!(stage_host_files(&fixture.tree, &fixture.root).is_err());
    fixture.assert_sentinels();
    assert!(stage_host_files(&fixture.root.join("site-src/host"), &fixture.root).is_err());
}

#[test]
fn native_hardening_rejects_inherited_mime_keys_before_any_output_write() {
    // The JavaScript CONTENT_TYPES plain object exposes these inherited keys.
    // They are deliberately outside exact parity: no callable/object value may
    // become a Content-Type header in a native build.
    for extension in ["constructor", "toString", "hasOwnProperty", "__proto__"] {
        let fixture = Fixture::new();
        fixture.sentinel_hosts();
        fixture.put(&format!("asset.{extension}"), b"unsupported");
        assert!(stage_host_files(&fixture.tree, &fixture.root).is_err());
        fixture.assert_sentinels();
    }
}

#[test]
fn ecmascript_template_trimming_does_not_drop_non_js_whitespace() {
    let fixture = Fixture::new();
    fs::write(
        fixture.root.join("site-src/host/_headers"),
        "head\u{0085}\u{feff}\r\n",
    )
    .unwrap();
    stage_host_files(&fixture.tree, &fixture.root).unwrap();
    assert_eq!(
        fs::read_to_string(fixture.tree.join("_headers")).unwrap(),
        format!("head\u{0085}\n\n{HEADERS_MARKER}\n\n")
    );
}

#[test]
fn explicit_cli_options_cannot_infer_a_publish_or_default_tree() {
    let fixture = Fixture::new();
    assert!(handles("site-host"));
    assert!(!handles("publish"));
    for args in [
        vec!["site-host"],
        vec!["publish", "--tree", "x"],
        vec!["site-host", "--publish"],
        vec!["site-host", "--tree"],
        vec!["site-host", "--tree", "x", "--tree", "y"],
        vec!["site-host", "--tree", "x", "--json", "--json"],
    ] {
        assert!(run(&strings(&args), &fixture.root).is_err(), "{args:?}");
    }
    let args = vec![
        "site-host".to_owned(),
        "--tree".to_owned(),
        fixture.tree.to_string_lossy().into_owned(),
        "--json".to_owned(),
    ];
    run(&args, &fixture.root).unwrap();
}

#[cfg(any(unix, windows))]
#[test]
fn links_at_source_tree_and_target_boundaries_are_refused() {
    fn link_file(source: &Path, target: &Path) {
        #[cfg(unix)]
        std::os::unix::fs::symlink(source, target).unwrap();
        #[cfg(windows)]
        std::os::windows::fs::symlink_file(source, target).unwrap();
    }
    fn link_dir(source: &Path, target: &Path) {
        #[cfg(unix)]
        std::os::unix::fs::symlink(source, target).unwrap();
        #[cfg(windows)]
        std::os::windows::fs::symlink_dir(source, target).unwrap();
    }
    for at in ["tree", "target", "template", "ancestor"] {
        let fixture = Fixture::new();
        fixture.sentinel_hosts();
        let external = fixture.base.join("external.txt");
        fs::write(&external, b"outside sentinel").unwrap();
        match at {
            "tree" => link_file(&external, &fixture.tree.join("outside.txt")),
            "target" => {
                fs::remove_file(fixture.tree.join("_headers")).unwrap();
                link_file(&external, &fixture.tree.join("_headers"));
            }
            "template" => {
                let path = fixture.root.join("site-src/host/wrangler.toml");
                fs::remove_file(&path).unwrap();
                link_file(&external, &path);
            }
            "ancestor" => {
                let alias = fixture.base.join("alias");
                link_dir(&fixture.tree, &alias);
                assert!(stage_host_files(&alias, &fixture.root).is_err());
                continue;
            }
            _ => unreachable!(),
        }
        assert!(
            stage_host_files(&fixture.tree, &fixture.root).is_err(),
            "{at}"
        );
        assert_eq!(fs::read(&external).unwrap(), b"outside sentinel");
        if at != "target" {
            fixture.assert_sentinels();
        }
    }
}

fn chrome_oracle(source: &str, cases: &Value, fixture: &Fixture) -> Value {
    let imports = [
        "import { copyFileSync, readdirSync, readFileSync, writeFileSync } from 'node:fs'",
        "import { join } from 'node:path'",
    ];
    let mut pure = source.to_owned();
    for import in imports {
        assert_eq!(pure.matches(import).count(), 1);
        pure = pure.replacen(import, "", 1);
    }
    // Original pure function bodies are unchanged. Any attempt to use the
    // impure staging/walk bodies fails instead of receiving a filesystem shim.
    pure = format!("const denied=()=>{{throw Error('impure oracle helper')}};const copyFileSync=denied,readdirSync=denied,readFileSync=denied,writeFileSync=denied,join=denied;\n{pure}");
    let encoded = serde_json::to_string(&pure)
        .unwrap()
        .replace('<', "\\u003c");
    let script = format!(
        r#"try{{const url=URL.createObjectURL(new Blob([{encoded}],{{type:'text/javascript'}}));const m=await import(url);URL.revokeObjectURL(url);const rows={cases};const result=rows.map(files=>{{let redirects,headers;try{{redirects={{ok:m.workersRedirects(files)}}}}catch(e){{redirects={{error:String(e.message)}}}}try{{headers={{ok:m.workersHeaders(files)}}}}catch(e){{headers={{error:String(e.message)}}}}return{{redirects,headers}}}});document.body.textContent=btoa(unescape(encodeURIComponent(JSON.stringify({{result}}))));}}catch(e){{document.body.textContent=btoa(JSON.stringify({{error:String(e.stack||e)}}));}}"#
    );
    let html = fixture.base.join("oracle.html");
    fs::write(&html, format!("<!doctype html><meta charset=\"utf-8\"><meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; script-src 'unsafe-inline' blob:; connect-src 'none'\"><body><script type=\"module\">{script}{}", concat!("</scr", "ipt>"))).unwrap();
    let profile = fixture.base.join("chrome-profile");
    let chrome = std::env::var_os("BENTOO_CHROME")
        .or_else(|| std::env::var_os("CHROME_PATH"))
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            if cfg!(windows) {
                PathBuf::from("C:/Program Files/Google/Chrome/Application/chrome.exe")
            } else if cfg!(target_os = "macos") {
                PathBuf::from("/Applications/Google Chrome.app/Contents/MacOS/Google Chrome")
            } else {
                PathBuf::from("/usr/bin/google-chrome")
            }
        });
    let mut child = Command::new(chrome)
        .args([
            "--headless=new",
            "--disable-gpu",
            "--no-first-run",
            "--no-default-browser-check",
            "--dump-dom",
            "--virtual-time-budget=5000",
            "--proxy-server=http://127.0.0.1:9",
            "--proxy-bypass-list=<-loopback>",
            "--disable-quic",
            "--disable-background-networking",
            "--disable-component-update",
        ])
        .arg(format!("--user-data-dir={}", profile.display()))
        .arg(reqwest::Url::from_file_path(&html).unwrap().as_str())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut stdout = child.stdout.take().unwrap();
    let reader = thread::spawn(move || {
        let mut out = vec![];
        stdout
            .by_ref()
            .take(8 * 1024 * 1024 + 1)
            .read_to_end(&mut out)
            .unwrap();
        out
    });
    let start = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if start.elapsed() > Duration::from_secs(30) {
            child.kill().unwrap();
            child.wait().unwrap();
            panic!("Chrome site oracle timed out");
        }
        thread::sleep(Duration::from_millis(20));
    };
    assert!(status.success(), "Chrome site oracle failed");
    let bytes = reader.join().unwrap();
    assert!(bytes.len() <= 8 * 1024 * 1024);
    let output = String::from_utf8(bytes).unwrap();
    let body = output
        .split_once("<body>")
        .unwrap()
        .1
        .split_once("</body>")
        .unwrap()
        .0;
    let bytes = STANDARD
        .decode(body.trim())
        .unwrap_or_else(|_| panic!("oracle produced no completed result: {output}"));
    serde_json::from_slice(&bytes).unwrap()
}

#[test]
#[ignore = "requires native Chrome; runs original site-routing pure bodies as the parity oracle"]
fn chrome_original_site_routing_output_and_refusals_match() {
    let fixture = Fixture::new();
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap();
    let source = fs::read_to_string(root.join("scripts/site-routing.mjs")).unwrap();
    let mut cases = vec![
        vec![],
        files(),
        strings(&HOST_FILES),
        strings(&["x.html", "x.html"]),
        strings(&["x.HTML"]),
        strings(&["font.woff2"]),
        strings(&[".dotfile", "LICENSE", "last."]),
        strings(&["a//index.html"]),
        strings(&["\u{e000}/a.json", "😀/b.json", "😀/c.json", "中/index.html"]),
        strings(&["x😀.html", "x\u{e000}.html"]),
        strings(&["mixed/a.html", "mixed/b.json", "same/a.json", "same/b.json"]),
    ];
    cases.push((0..950).map(|i| format!("d{i}/index.html")).collect());
    cases.push((0..951).map(|i| format!("d{i}/index.html")).collect());
    cases.push((0..90).map(|i| format!("d{i}/a.json")).collect());
    cases.push((0..91).map(|i| format!("d{i}/a.json")).collect());
    let mut seed = 0x39c82a55u32;
    for _ in 0..80 {
        let mut row = vec![];
        for n in 0..30 {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let dirs = [
                "",
                "packs/",
                "schema/",
                "mixed/",
                "nested/a/",
                "😀/",
                "\u{e000}/",
            ];
            let extensions = ["html", "json", "md", "png", "txt", "zip", "xml", "woff2"];
            let dir = dirs[(seed as usize >> 4) % dirs.len()];
            let extension = extensions[(seed as usize >> 12) % extensions.len()];
            row.push(if seed.is_multiple_of(9) {
                format!("{dir}index.html")
            } else {
                format!("{dir}f{n}.{extension}")
            });
        }
        cases.push(row);
    }
    let oracle = chrome_oracle(&source, &json!(cases), &fixture);
    assert!(oracle.get("error").is_none(), "{oracle}");
    let rows = oracle["result"].as_array().unwrap();
    assert_eq!(rows.len(), cases.len());
    for (input, actual) in cases.iter().zip(rows) {
        for (kind, native) in [
            ("redirects", workers_redirects(input)),
            ("headers", workers_headers(input)),
        ] {
            let expected = match native {
                Ok(body) => json!({"ok":body}),
                Err(error) => json!({"error":error.to_string()}),
            };
            assert_eq!(actual[kind], expected, "{kind} for {input:?}");
        }
    }
    eprintln!(
        "original site-routing oracle: {} cases, {} exact output/refusal comparisons",
        cases.len(),
        cases.len() * 2
    );
}
