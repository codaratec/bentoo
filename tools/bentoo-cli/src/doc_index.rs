// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native counterpart of the document indexer conformance rig.
//! Reimplements `home/doc-index.mjs` `describe()` with UTF-16 slicing semantics
//! and checks every corpus case against the frozen expectations.
use regex::Regex;
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path};

const SOURCE: &str = "scripts/test-doc-index.mjs";
const PIN: &str = "cfffa4272dec186e2e07aacb38ec8c3a5f716bf8223d9ad46a776797c3bdac3b";
const ORACLE: &str = "home/doc-index.mjs";
const ORACLE_PIN: &str = "ca7e992c8059e1e7a69205cc1950dc89759e9bd55e440464a33347cbf8b3ae70";
const EXPECTED: &str = "home/fixtures/expected.json";
const EXPECTED_PIN: &str = "4c0015b28b6e653ab11e5b8ab47ea7808f332ee55f1dfeff1e9e89d271343b8d";
const MARKER: &str = "id=\"bento-doc\"";
const SNIFF_BYTES: usize = 64 * 1024;
const HEAD_BYTES: usize = 300 * 1024;
const TEXT_BUDGET: usize = 40 * 1024;

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}
fn pin(source: &str) -> String {
    format!(
        "{:x}",
        Sha256::digest(source.replace("\r\n", "\n").as_bytes())
    )
}
fn units(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}
fn slice_units(units: &[u16], start: usize, end: usize) -> String {
    String::from_utf16_lossy(&units[start.min(units.len())..end.min(units.len())])
}
fn digest16(text: &str) -> String {
    let hex = format!("{:x}", Sha256::digest(text.as_bytes()));
    hex[..16].to_string()
}

struct Regexes {
    title: Regex,
    app: Regex,
    enc: Regex,
    data_uri: Regex,
    value: Regex,
    word: Regex,
    tag: Regex,
    entity: Regex,
    space: Regex,
}
impl Regexes {
    fn new() -> io::Result<Self> {
        Ok(Self {
            title: Regex::new(r#""title"\s*:\s*"((?:[^"\\]|\\.){0,200})""#).map_err(invalid)?,
            app: Regex::new(r#""format"\s*:\s*"bento/([a-z]+)""#).map_err(invalid)?,
            enc: Regex::new(r#""format"\s*:\s*"bento/enc""#).map_err(invalid)?,
            data_uri: Regex::new(r#"data:[^"\\]{200,}"#).map_err(invalid)?,
            value: Regex::new(r#"":"((?:[^"\\]|\\.){1,400})""#).map_err(invalid)?,
            word: Regex::new(r"[A-Za-z]{3,}").map_err(invalid)?,
            tag: Regex::new(r"<[^>]{1,200}>").map_err(invalid)?,
            entity: Regex::new(r"(?i)&[a-z]+;|&#\d+;").map_err(invalid)?,
            // JS \s includes U+FEFF (BOM), which Rust's Unicode \s excludes.
            space: Regex::new(r"[\s\u{feff}]+").map_err(invalid)?,
        })
    }
}

fn preview_of(whole: &str) -> Option<String> {
    let start = whole.find("<div data-bento-preview")?;
    let end = whole[start..].find("<script data-bento-preview")? + start;
    (end > start).then(|| whole[start..end].to_string())
}

fn extract_text(html: &str, re: &Regexes) -> Option<String> {
    let start = html.find(MARKER)?;
    let end = html[start..].find("</script>")? + start;
    let block = &html[start..end];
    let block = re.data_uri.replace_all(block, " ");
    let mut out: Vec<&str> = Vec::new();
    let mut size = 0usize;
    for caps in re.value.captures_iter(&block) {
        let v = caps.get(1)?.as_str();
        if !re.word.is_match(v) {
            continue;
        }
        out.push(v);
        size += units(v).len();
        if size > TEXT_BUDGET {
            break;
        }
    }
    let joined = out.join(" ");
    let untagged = re.tag.replace_all(&joined, " ");
    let cleaned = re.entity.replace_all(&untagged, " ");
    let normalized = re.space.replace_all(&cleaned, " ").trim().to_string();
    let u = units(&normalized);
    let clipped = slice_units(&u, 0, TEXT_BUDGET);
    (!clipped.is_empty()).then_some(clipped)
}

fn describe(whole: &str, re: &Regexes) -> serde_json::Value {
    let u = units(whole);
    let head = slice_units(&u, 0, HEAD_BYTES);
    let sniff = slice_units(&u, 0, SNIFF_BYTES);
    if !sniff.contains(MARKER) {
        return serde_json::json!({"isDocument":false,"title":null,"app":null,"encrypted":false,"preview":null,"text":null});
    }
    let encrypted = re.enc.is_match(&head) || head.contains("data-bento-enc");
    let title = re
        .title
        .captures(&head)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().to_string());
    let app = re
        .app
        .captures(&head)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().to_string());
    serde_json::json!({
        "isDocument": true,
        "title": title,
        "app": app,
        "encrypted": encrypted,
        "preview": if encrypted { None } else { preview_of(whole) },
        "text": if encrypted { None } else { extract_text(whole, re) },
    })
}

pub fn handles(command: &str) -> bool {
    command == "test-doc-index"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(invalid(format!("unexpected argument: {other}"))),
        }
    }
    for (file, want) in [
        (SOURCE, PIN),
        (ORACLE, ORACLE_PIN),
        (EXPECTED, EXPECTED_PIN),
    ] {
        let source = fs::read_to_string(root.join(file))?;
        if pin(&source) != want {
            return Err(invalid(format!(
                "{file} changed; review its body before updating the pin"
            )));
        }
    }
    let expected: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(root.join(EXPECTED))?).map_err(invalid)?;
    let cases_dir = root.join("home/fixtures/cases");
    let re = Regexes::new()?;
    let mut results: Vec<(bool, String)> = Vec::new();
    let mut check = |condition: bool, message: String| {
        if !condition {
            println!("  FAIL  {message}");
        }
        results.push((condition, message));
    };
    for (k, want) in [
        ("textBudget", TEXT_BUDGET),
        ("sniffBytes", SNIFF_BYTES),
        ("headBytes", HEAD_BYTES),
    ] {
        check(
            expected[k].as_u64() == Some(want as u64),
            format!("constants {k}: {want}"),
        );
    }
    let mut cases: Vec<String> = fs::read_dir(&cases_dir)?
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    cases.sort();
    let expected_cases = expected["cases"].as_object().unwrap();
    let unknown: Vec<&String> = cases
        .iter()
        .filter(|c| !expected_cases.contains_key(*c))
        .collect();
    let missing: Vec<String> = expected_cases
        .keys()
        .filter(|k| !cases.contains(k))
        .cloned()
        .collect();
    check(
        unknown.is_empty(),
        format!("no unexpected corpus cases ({unknown:?})"),
    );
    check(
        missing.is_empty(),
        format!("no missing corpus cases ({missing:?})"),
    );
    for name in &cases {
        let want = &expected_cases[name];
        let whole = fs::read_to_string(cases_dir.join(name))?;
        let got = describe(&whole, &re);
        check(
            got["isDocument"] == want["isDocument"],
            format!("{name}: isDocument"),
        );
        check(got["title"] == want["title"], format!("{name}: title"));
        check(got["app"] == want["app"], format!("{name}: app"));
        check(
            got["encrypted"] == want["encrypted"],
            format!("{name}: encrypted"),
        );
        check(
            (!got["preview"].is_null()) == want["hasPreview"].as_bool().unwrap_or(false),
            format!("{name}: hasPreview"),
        );
        let len = got["text"].as_str().map(|s| units(s).len());
        let want_len = want["textLength"].as_u64().map(|n| n as usize);
        check(len == want_len, format!("{name}: textLength"));
        let digest = got["text"].as_str().map(digest16);
        check(
            digest.as_deref() == want["textSha256_16"].as_str(),
            format!("{name}: text digest"),
        );
        if let Some(verbatim) = want["text"].as_str() {
            check(
                got["text"].as_str() == Some(verbatim),
                format!("{name}: verbatim text"),
            );
        }
    }
    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let failed = results.len() - passed;
    println!(
        "{}",
        if failed == 0 {
            format!("doc-index: {} cases pass", cases.len())
        } else {
            format!(
                "doc-index: {failed} failure(s) across {} cases",
                cases.len()
            )
        }
    );
    println!("{passed}/{} checks passed", results.len());
    if machine {
        println!(
            "{}",
            serde_json::json!({"command":"test-doc-index","passed":passed,"checks":results.len(),"failures":failed})
        );
    }
    if failed > 0 {
        return Err(invalid("doc-index conformance failed"));
    }
    Ok(())
}
