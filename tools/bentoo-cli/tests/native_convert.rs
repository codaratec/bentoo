// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
#[path = "../src/convert.rs"]
mod convert;
use base64::{engine::general_purpose::STANDARD, Engine};
use regex::Regex;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "bentoo-native-convert-test-{}-{stamp}",
            std::process::id()
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        if self.0.parent() == Some(std::env::temp_dir().as_path())
            && self
                .0
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("bentoo-native-convert-test-")
        {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}
fn root() -> PathBuf {
    std::env::var_os("BENTOO_SOURCE_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."))
}
fn compiler() -> PathBuf {
    if let Some(path) = std::env::var_os("BENTOO_ESBUILD") {
        return PathBuf::from(path);
    }
    let platform = match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => "win32-x64",
        ("windows", "aarch64") => "win32-arm64",
        ("linux", "x86_64") => "linux-x64",
        ("linux", "aarch64") => "linux-arm64",
        ("macos", "x86_64") => "darwin-x64",
        ("macos", "aarch64") => "darwin-arm64",
        _ => panic!("set BENTOO_ESBUILD for this platform"),
    };
    let path = root()
        .join("tools/bentoo-cli/.cache/node_modules/@esbuild")
        .join(platform)
        .join(if cfg!(windows) {
            "esbuild.exe"
        } else {
            "bin/esbuild"
        });
    assert!(
        path.is_file(),
        "run bentoo deps before native converter tests, or set BENTOO_ESBUILD"
    );
    path
}
fn capture<'a>(pattern: &str, value: &'a str) -> &'a str {
    Regex::new(pattern)
        .unwrap()
        .captures(value)
        .unwrap()
        .get(1)
        .unwrap()
        .as_str()
}
fn sha(text: &str) -> String {
    format!(
        "'sha256-{}'",
        STANDARD.encode(Sha256::digest(text.as_bytes()))
    )
}
fn policy(html: &str) -> BTreeMap<&str, Vec<&str>> {
    capture(
        r#"<meta http-equiv="Content-Security-Policy" content="([^"]*)">"#,
        html,
    )
    .split(';')
    .map(|entry| {
        let mut fields = entry.split_whitespace();
        (fields.next().unwrap(), fields.collect())
    })
    .collect()
}
fn assert_policy(html: &str) {
    let policy = policy(html);
    let js = capture(r#"(?s)<script type="module">(.*?)</script>"#, html);
    let css = capture(r"(?s)<style>(.*?)</style>", html);
    assert_eq!(policy.len(), 7);
    for (key, value) in [
        ("default-src", vec!["'none'"]),
        ("connect-src", vec!["'self'"]),
        ("img-src", vec!["'self'", "data:"]),
        ("base-uri", vec!["'none'"]),
        ("form-action", vec!["'none'"]),
    ] {
        assert_eq!(policy[key], value);
    }
    assert_eq!(policy["script-src"], vec![sha(js)]);
    assert_eq!(policy["style-src"], vec![sha(css)]);
    assert_eq!(
        html.matches("http-equiv=\"Content-Security-Policy\"")
            .count(),
        1
    );
    assert_eq!(html.matches("<script type=\"module\">").count(), 1);
    assert!(!js.to_ascii_lowercase().contains(concat!("</scr", "ipt")));
    for source in policy.values().flatten() {
        assert!(
            !source.contains("unsafe-")
                && !source.starts_with("http")
                && !source.starts_with("blob:")
                && *source != "*"
        );
    }
}
fn fixture(root: &Path, source: &str) {
    fs::create_dir_all(root.join("convert/page")).unwrap();
    fs::create_dir_all(root.join("site-src")).unwrap();
    fs::write(root.join("convert/page/convert-page.ts"), source).unwrap();
    fs::write(root.join("site-src/convert.html"),"<!doctype html><html><head><!--CONVERT_CSP--><style>\r\nbody{color:red}\r\n</style></head><body><input id=\"file\" type=\"file\"><!--CONVERT_SCRIPT--></body></html>").unwrap();
}

#[test]
fn real_converter_build_preserves_pairs_docx_reader_and_exact_offline_csp() {
    let output = Scratch::new();
    convert::build(&root(), &compiler(), &output.0).unwrap();
    let html = fs::read_to_string(output.0.join("index.html")).unwrap();
    assert_policy(&html);
    assert!(
        html.contains("docx-to-type-json"),
        "offline DOCX conversion remains reachable"
    );
    let pairs = fs::read_to_string(root().join("convert/src/pairs.ts")).unwrap();
    let ids = Regex::new(r#"\bid:\s*['"]([^'"]+)['"]"#).unwrap();
    let ids: Vec<_> = ids
        .captures_iter(&pairs)
        .map(|c| c[1].to_string())
        .collect();
    assert!(
        ids.len() >= 5,
        "production conversion table was actually inspected"
    );
    for id in ids {
        assert!(
            html.contains(&id),
            "conversion/flag {id} remains in the native page bundle"
        );
    }
    assert!(
        html.contains("A little more portable"),
        "built-in sample remains embedded"
    );
    assert!(
        html.contains(".docx")
            && html.contains(
                "application/vnd.openxmlformats-officedocument.wordprocessingml.document"
            )
    );
    assert!(!html.contains("AGFzbQ"), "converter embeds no app WASM");
}
#[test]
fn native_build_reads_changed_source_and_never_reuses_compiled_site_or_dist() {
    let fixture_root = Scratch::new();
    let output = Scratch::new();
    fixture(
        &fixture_root.0,
        r#"console.log("fresh-source-one", "$& $' $`");"#,
    );
    fs::create_dir_all(fixture_root.0.join("site")).unwrap();
    fs::write(
        fixture_root.0.join("site/convert.html"),
        "counterfeit compiled output",
    )
    .unwrap();
    convert::build(&fixture_root.0, &compiler(), &output.0).unwrap();
    let first = fs::read_to_string(output.0.join("index.html")).unwrap();
    assert_policy(&first);
    assert!(first.contains("fresh-source-one") && first.contains("$& $' $`"));
    fs::write(
        fixture_root.0.join("convert/page/convert-page.ts"),
        "console.log('fresh-source-two')",
    )
    .unwrap();
    let explicit = output.0.join("explicit.html");
    convert::build(&fixture_root.0, &compiler(), &explicit).unwrap();
    let next = fs::read_to_string(explicit).unwrap();
    assert_policy(&next);
    assert!(next.contains("fresh-source-two") && !next.contains("fresh-source-one"));
    assert_ne!(policy(&first)["script-src"], policy(&next)["script-src"]);
}
#[test]
fn native_converter_refuses_external_modules_installed_packages_and_app_wasm_without_overwriting_output(
) {
    let fixture_root = Scratch::new();
    let output = Scratch::new();
    let target = output.0.join("index.html");
    fs::write(&target, "keep existing output").unwrap();
    for source in [
        "import('https://example.invalid/external.js')",
        r#"console.log("AGFzbQEAAAA=")"#,
        "import fs from 'node:fs'; console.log(fs)",
    ] {
        fixture(&fixture_root.0, source);
        assert!(convert::build(&fixture_root.0, &compiler(), &output.0).is_err());
        assert_eq!(fs::read_to_string(&target).unwrap(), "keep existing output");
    }
    let package = fixture_root.0.join("node_modules/native-convert-test");
    fs::create_dir_all(&package).unwrap();
    fs::write(
        package.join("package.json"),
        r#"{"name":"native-convert-test","main":"index.js"}"#,
    )
    .unwrap();
    fs::write(package.join("index.js"), "export const marker=123;").unwrap();
    fixture(
        &fixture_root.0,
        "import {marker} from 'native-convert-test'; console.log(marker)",
    );
    assert!(convert::build(&fixture_root.0, &compiler(), &output.0)
        .unwrap_err()
        .to_string()
        .contains("package-installed"));
    assert_eq!(fs::read_to_string(&target).unwrap(), "keep existing output");
}
