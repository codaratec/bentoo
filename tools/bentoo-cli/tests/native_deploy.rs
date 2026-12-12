// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Export boundary tests. Fixtures exercise carrier shape; full runtime/WASM
//! validation belongs to the app build gates and real HTTP browser checks.
#[path = "../src/deploy.rs"]
mod deploy;

use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

const APPS: [&str; 8] = [
    "slides", "spaces", "dash", "type", "draw", "form", "talk", "mail",
];
struct Fixture {
    base: PathBuf,
    root: PathBuf,
    out: PathBuf,
}
impl Fixture {
    fn new() -> Self {
        let id = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let base =
            std::env::temp_dir().join(format!("bentoo-deploy-test-{}-{id}", std::process::id()));
        let root = base.join("repo");
        let out = base.join("export");
        fs::create_dir_all(root.join("home/local-preview")).unwrap();
        for (name, bytes) in [
            (
                "index.html",
                b"<!doctype html><script type=module src=/preview.mjs></script>".as_slice(),
            ),
            (
                "preview.mjs",
                b"import './apps.mjs'; import './catalogs.mjs';".as_slice(),
            ),
            (
                "catalogs.mjs",
                b"export const CATALOGS={en:{label:'English'}};".as_slice(),
            ),
        ] {
            fs::write(root.join("home/local-preview").join(name), bytes).unwrap();
        }
        fs::write(
            root.join("home/local-preview/apps.mjs"),
            format!(
                "export const PREVIEW_APPS=[{}];",
                APPS.map(|app| format!("{{id:'{app}'}}")).join(",")
            ),
        )
        .unwrap();
        for app in APPS {
            fs::create_dir_all(root.join(format!("{app}/dist-single"))).unwrap();
            fs::write(
                root.join(format!("{app}/dist-single/bentoo_{app}.bento.html")),
                html(app, "bento/deflate-b86"),
            )
            .unwrap();
        }
        Self { base, root, out }
    }
    fn source(&self, app: &str) -> PathBuf {
        self.root
            .join(format!("{app}/dist-single/bentoo_{app}.bento.html"))
    }
    fn export(&self) {
        deploy::export(&self.root, &self.out).unwrap();
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.base);
    }
}
fn html(app: &str, kind: &str) -> String {
    format!(
        r##"<!doctype html><html><head><meta name="generator" content="bento-{app}"><link rel="icon" href="data:image/svg+xml,icon"><link rel="canonical" href="https://example.invalid/{app}/"></head><body><script id="bento-doc" type="application/bento+json">{{"format":"bento/{app}","docId":"identity-{app}","title":"中文 😀"}}</script><script id="bento-rt-css" type="{kind}" data-len="4">ABCD</script><script id="bento-rt" type="{kind}" data-len="4">ABCD</script><script type="module">const literal = '<img src="https://not-a-resource.invalid/">';</script></body></html>"##
    )
}
fn snapshot(root: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(base: &Path, dir: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
        for entry in fs::read_dir(dir).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            if entry.file_type().unwrap().is_dir() {
                walk(base, &path, out);
            } else {
                out.insert(
                    path.strip_prefix(base)
                        .unwrap()
                        .to_string_lossy()
                        .replace('\\', "/"),
                    fs::read(path).unwrap(),
                );
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(root, root, &mut out);
    out
}

#[test]
fn copies_exact_allowlist_and_checksums_without_rewriting_documents() {
    let f = Fixture::new();
    f.export();
    let files = snapshot(&f.out);
    assert_eq!(files.len(), 13);
    for app in APPS {
        assert_eq!(
            files[&format!("{app}/index.html")],
            fs::read(f.source(app)).unwrap()
        );
    }
    for name in ["index.html", "preview.mjs", "apps.mjs", "catalogs.mjs"] {
        assert_eq!(
            files[name],
            fs::read(f.root.join("home/local-preview").join(name)).unwrap()
        );
    }
    let manifest: Value = serde_json::from_slice(&files["manifest.json"]).unwrap();
    assert_eq!(manifest["files"].as_array().unwrap().len(), 12);
    for item in manifest["files"].as_array().unwrap() {
        let name = item["path"].as_str().unwrap();
        assert_eq!(item["bytes"].as_u64().unwrap(), files[name].len() as u64);
        assert_eq!(
            item["sha256"],
            format!("{:x}", Sha256::digest(&files[name]))
        );
    }
    f.export();
    assert_eq!(
        snapshot(&f.out),
        files,
        "an unchanged export is deterministic"
    );
}

#[test]
fn accepts_all_frozen_carriers_and_replaces_only_a_managed_export() {
    let f = Fixture::new();
    f.export();
    for kind in ["bento/deflate-b64", "bento/deflate-b86", "bento/lzma-b91"] {
        fs::write(f.source("slides"), html("slides", kind)).unwrap();
        f.export();
        assert_eq!(
            fs::read(f.out.join("slides/index.html")).unwrap(),
            fs::read(f.source("slides")).unwrap()
        );
    }
    assert!(fs::read_dir(&f.base).unwrap().all(|e| !e
        .unwrap()
        .file_name()
        .to_string_lossy()
        .contains("bentoo-stage-")));
}

#[test]
fn accepts_pristine_empty_document_blocks_without_inventing_an_identity() {
    let f = Fixture::new();
    for app in APPS {
        let pristine = html(app, "bento/deflate-b86").replace(
            &format!(r#"{{"format":"bento/{app}","docId":"identity-{app}","title":"中文 😀"}}"#),
            "",
        );
        fs::write(f.source(app), pristine).unwrap();
    }
    f.export();
    for app in APPS {
        assert_eq!(
            fs::read(f.out.join(format!("{app}/index.html"))).unwrap(),
            fs::read(f.source(app)).unwrap()
        );
    }
}

#[test]
fn missing_input_or_bad_shell_keeps_the_entire_old_export() {
    let f = Fixture::new();
    f.export();
    let before = snapshot(&f.out);
    let source = f.source("type");
    fs::remove_file(&source).unwrap();
    assert!(deploy::export(&f.root, &f.out).is_err());
    assert_eq!(snapshot(&f.out), before);
    let valid = html("type", "bento/deflate-b86");
    for bad in [
        valid.replace("bento-type", "bento-draw"),
        valid.replace("bento/type", "bento/draw"),
        valid.replace("data-len=\"4\"", "data-len=\"5\""),
        valid.replace("bento/deflate-b86", "bento/unknown"),
        valid.replace("<body>", "<body><script src='evil.js'></script>"),
        valid.replace("<body>", "<body><link rel=stylesheet href='/style.css'>"),
        valid.replace(
            "<body>",
            "<body><style>@import 'https://evil.invalid/x';</style>",
        ),
        valid.replace(
            "</body>",
            "<script id='bento-doc'>duplicate</script></body>",
        ),
        valid.replace("<body>", "<body><img src='/missing.png'>"),
    ] {
        fs::write(&source, bad).unwrap();
        assert!(deploy::export(&f.root, &f.out).is_err());
        assert_eq!(snapshot(&f.out), before);
    }
}

#[test]
fn preserves_unknown_or_modified_output_and_rejects_source_overlap() {
    let f = Fixture::new();
    fs::create_dir(&f.out).unwrap();
    fs::write(f.out.join("personal.txt"), "keep me").unwrap();
    let before = snapshot(&f.out);
    assert!(deploy::export(&f.root, &f.out).is_err());
    assert_eq!(snapshot(&f.out), before);
    for target in [
        &f.root,
        &f.base,
        &f.root.join("type"),
        &f.root.join("type/new-export"),
        &f.root.join("tools/cache"),
        &f.root.join("home/local-preview"),
        &f.root.join("deploy/static"),
    ] {
        assert!(
            deploy::export(&f.root, target).is_err(),
            "unsafe target {}",
            target.display()
        );
    }
    fs::remove_file(f.out.join("personal.txt")).unwrap();
    f.export();
    fs::write(f.out.join("type/index.html"), "a user-modified file").unwrap();
    let modified = snapshot(&f.out);
    assert!(deploy::export(&f.root, &f.out).is_err());
    assert_eq!(snapshot(&f.out), modified);
}

#[test]
fn refuses_unknown_files_even_with_a_valid_export_marker() {
    let f = Fixture::new();
    f.export();
    fs::write(f.out.join("private.txt"), "keep").unwrap();
    let before = snapshot(&f.out);
    assert!(deploy::export(&f.root, &f.out).is_err());
    assert_eq!(snapshot(&f.out), before);
}

#[test]
fn static_launcher_cannot_acquire_an_api_dependency_or_drop_an_app() {
    let f = Fixture::new();
    f.export();
    let before = snapshot(&f.out);
    fs::write(
        f.root.join("home/local-preview/preview.mjs"),
        "fetch('/api/documents')",
    )
    .unwrap();
    assert!(deploy::export(&f.root, &f.out).is_err());
    assert_eq!(snapshot(&f.out), before);
    fs::write(
        f.root.join("home/local-preview/preview.mjs"),
        "import './apps.mjs'",
    )
    .unwrap();
    fs::write(
        f.root.join("home/local-preview/apps.mjs"),
        "export const PREVIEW_APPS=[{id:'type'}]",
    )
    .unwrap();
    assert!(deploy::export(&f.root, &f.out).is_err());
    assert_eq!(snapshot(&f.out), before);
}

#[cfg(any(unix, windows))]
#[test]
fn refuses_linked_destination_ancestors_and_linked_inputs() {
    fn link(target: &Path, link: &Path) {
        #[cfg(unix)]
        std::os::unix::fs::symlink(target, link).unwrap();
        #[cfg(windows)]
        {
            if std::os::windows::fs::symlink_dir(target, link).is_err() {
                let status = std::process::Command::new("cmd.exe")
                    .args(["/C", "mklink", "/J"])
                    .arg(link)
                    .arg(target)
                    .stdout(std::process::Stdio::null())
                    .status()
                    .unwrap();
                assert!(
                    status.success(),
                    "create a Windows directory junction for the safety regression"
                );
            }
        }
    }
    let f = Fixture::new();
    let target = f.base.join("personal");
    fs::create_dir(&target).unwrap();
    fs::write(target.join("keep.txt"), "keep").unwrap();
    let linked = f.base.join("linked");
    link(&target, &linked);
    assert!(deploy::export(&f.root, &linked).is_err());
    assert!(deploy::export(&f.root, &linked.join("new-export")).is_err());
    assert_eq!(fs::read_to_string(target.join("keep.txt")).unwrap(), "keep");
    #[cfg(unix)]
    fs::remove_file(&linked).unwrap();
    #[cfg(windows)]
    fs::remove_dir(&linked).unwrap();
    let input = f.root.join("type/dist-single");
    let moved = f.root.join("type/original");
    fs::rename(&input, &moved).unwrap();
    link(&moved, &input);
    assert!(deploy::export(&f.root, &f.out).is_err());
    assert!(!f.out.exists());
    #[cfg(unix)]
    fs::remove_file(input).unwrap();
    #[cfg(windows)]
    fs::remove_dir(input).unwrap();
}

#[test]
fn nginx_container_is_a_closed_static_runtime() {
    let docker = include_str!("../../../deploy/static/Dockerfile").replace("\r\n", "\n");
    let nginx = include_str!("../../../deploy/static/nginx.conf").replace("\r\n", "\n");
    let context = include_str!("../../../deploy/static/.dockerignore").replace("\r\n", "\n");
    assert!(docker.starts_with("FROM nginx:stable-alpine\n"));
    assert_eq!(docker.matches("FROM ").count(), 1);
    assert!(docker.contains("! command -v node && ! command -v npm"));
    assert!(docker.contains("COPY public/ /srv/bentoo/public/"));
    assert!(docker.contains("\"-c\", \"/etc/nginx/nginx.conf\""));
    assert!(nginx.contains("text/javascript js mjs;"));
    assert!(nginx.contains("root public;"));
    assert!(nginx.contains("location / { return 404; }"));
    assert!(!nginx.contains("proxy_pass"));
    assert!(!nginx.contains("try_files $uri /index.html"));
    assert!(context.starts_with("**\n"));
    for app in APPS {
        assert!(context.contains(&format!("!public/{app}/index.html")));
    }
}
