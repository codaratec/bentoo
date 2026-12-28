// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native counterpart of the standalone-shell (S.5 / T5) rig.
//! Scans plaintext AND inflated runtime payloads of every built shell plus the
//! frozen 1.2.10 release for unapproved bento.page addresses, navigation sinks
//! and hostname tests, plants positive controls inside a compressed payload,
//! and boots each shell from file:// with all network requests refused.
use crate::{browser::Browser, pack, shell_gate, type_i18n::pin};
use regex::Regex;
use serde_json::json;
use std::{
    fs, io,
    num::NonZeroU64,
    path::{Path, PathBuf},
};

const SOURCE: &str = "scripts/test-shell-standalone.mjs";
const PIN: &str = "83e601e5b5b047a94c9f244a8f2f3e55a0c34da1f0ca23de36e1d364b92e792f";
const GATE1: &str = "kernel/src/gate1.ts";
const GATE1_PIN: &str = "c4433f6787235d0c4b0debe28a81aebc19372e891b5bd09b233c9506b4d35c0c";
const FROZEN: &str = "home/fixtures/gate1/real/slides-1.2.10/Bento_Slides.bento.html";
const APPS: [&str; 5] = ["slides", "spaces", "dash", "type", "talk"];
const ALLOWED: [&str; 5] = [
    r"^bento\.page$",
    r"^bento\.page/releases/(slides|spaces|dash|type|talk)(/(manifest|history)\.json)?$",
    r"^sync\.bento\.page$",
    r"^(signin\.)?id\.bento\.page(/l)?$",
    r"^bento\.page/(help|agents\.md|llms\.txt|convert|import|slides|spaces|dash|type|schema/[a-z]+\.json)$",
];
const HINT: &str = r"^bento\.page(/help|agents\.md|llms\.txt|convert|import|slides|spaces|dash|type|schema/[a-z]+\.json)?$";

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}

struct Report {
    found: Vec<String>,
    stray: Vec<String>,
    sinks: Vec<String>,
    host_tests: Vec<String>,
}

fn hosts(text: &str, re: &Regex) -> Vec<String> {
    re.find_iter(text)
        .map(|m| {
            let lower = m.as_str().to_ascii_lowercase();
            let lead = lower.len() - lower.trim_start_matches(['.', '-']).len();
            lower[lead..].trim_end_matches(['.', '/', '-']).to_string()
        })
        .collect()
}

fn check_html(html: &str) -> io::Result<Report> {
    let host_re = Regex::new(r"(?i)[a-z0-9.-]*bento\.page[a-zA-Z0-9._~/%-]*").map_err(invalid)?;
    let hint_re = Regex::new(HINT).map_err(invalid)?;
    let allowed: Vec<Regex> = ALLOWED
        .iter()
        .map(|p| Regex::new(p).map_err(invalid))
        .collect::<io::Result<_>>()?;
    let mut all = html.to_string();
    for (_, text) in shell_gate::payloads(html).map_err(invalid)? {
        all.push('\n');
        all.push_str(&text);
    }
    let found: Vec<String> = hosts(&all, &host_re)
        .into_iter()
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect();
    let stray: Vec<String> = found
        .iter()
        .filter(|h| !allowed.iter().any(|re| re.is_match(h)))
        .cloned()
        .collect();
    let mut sinks = vec![];
    for pattern in [
        r"\blocation\s*\.\s*(href\s*=|assign\s*\(|replace\s*\()",
        r"\blocation\s*=[^=]",
        r"\bwindow\.open\s*\(",
    ] {
        let re = Regex::new(pattern).map_err(invalid)?;
        for m in re.find_iter(&all) {
            let slice = &all[m.start()..all.len().min(m.start() + 220)];
            let first = slice.split([';', '\n']).next().unwrap_or("");
            for h in hosts(first, &host_re) {
                if !hint_re.is_match(&h) {
                    sinks.push(format!("{} → {}", m.as_str().trim(), h));
                }
            }
        }
    }
    let plain_re =
        Regex::new(r"(?is)<(script|style)\b[^>]*>.*?</(?:script|style)>").map_err(invalid)?;
    let plain = plain_re.replace_all(html, |caps: &regex::Captures| {
        " ".repeat(caps.get(0).unwrap().as_str().len())
    });
    let refresh = Regex::new(r#"(?i)<meta[^>]+http-equiv\s*=\s*["']?refresh"#).map_err(invalid)?;
    if refresh.is_match(&plain) {
        sinks.push("a meta refresh".into());
    }
    let base = Regex::new(r"(?i)<base[\s>]").map_err(invalid)?;
    if base.is_match(&plain) {
        sinks.push("a <base>".into());
    }
    let host_tests_re =
        Regex::new(r"\b(hostname|host|origin)\b[^;\n]{0,60}bento\.page").map_err(invalid)?;
    let host_tests: Vec<String> = host_tests_re
        .find_iter(&all)
        .map(|m| m.as_str().chars().take(80).collect())
        .collect();
    Ok(Report {
        found,
        stray,
        sinks,
        host_tests,
    })
}

/// Append code to the compressed `bento-rt` payload, re-deflate and re-b86.
fn plant(html: &str, code: &str) -> io::Result<String> {
    let rt = shell_gate::scan_scripts(html)
        .map_err(invalid)?
        .into_iter()
        .find(|s| s.id == "bento-rt" && s.kind == "bento/deflate-b86")
        .ok_or_else(|| invalid("no bento/deflate-b86 bento-rt payload"))?;
    let start = rt.text.as_ptr() as usize - html.as_ptr() as usize;
    let end = start + rt.text.len();
    let compressed = pack::decode86(rt.text).map_err(invalid)?;
    let js = miniz_oxide::inflate::decompress_to_vec_with_limit(&compressed, 64 * 1024 * 1024)
        .map_err(|e| invalid(format!("planted payload did not inflate: {e:?}")))?;
    let mut source = String::from_utf8_lossy(&js).into_owned();
    source.push('\n');
    source.push_str(code);
    let mut bytes = Vec::new();
    zopfli::compress(
        zopfli::Options {
            iteration_count: NonZeroU64::new(1).unwrap(),
            maximum_block_splits: 0,
            ..Default::default()
        },
        zopfli::Format::Deflate,
        source.as_bytes(),
        &mut bytes,
    )
    .map_err(invalid)?;
    Ok(format!(
        "{}{}{}",
        &html[..start],
        pack::encode86(&bytes),
        &html[end..]
    ))
}

fn shells(root: &Path) -> io::Result<Vec<PathBuf>> {
    let mut out = vec![];
    for app in APPS {
        let dir = root.join(app).join("dist-single");
        if !dir.is_dir() {
            continue;
        }
        let mut files: Vec<PathBuf> = fs::read_dir(&dir)?
            .map(|e| e.map(|e| e.path()))
            .collect::<io::Result<_>>()?;
        files.sort();
        out.extend(files.into_iter().filter(|p| {
            p.file_name()
                .is_some_and(|n| n.to_string_lossy().ends_with(".bento.html"))
        }));
    }
    out.push(root.join(FROZEN));
    Ok(out)
}

fn file_url(path: &Path) -> io::Result<String> {
    let text = path.to_string_lossy().replace('\\', "/");
    let clean = text.strip_prefix("//?/").unwrap_or(&text);
    Ok(format!("file:///{clean}"))
}

pub fn handles(command: &str) -> bool {
    command == "test-shell-standalone"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(invalid(format!("unexpected argument: {other}"))),
        }
    }
    for (file, want) in [(SOURCE, PIN), (GATE1, GATE1_PIN)] {
        let src = fs::read_to_string(root.join(file))?;
        if pin(&src) != want {
            return Err(invalid(format!(
                "{file} changed; review its body before updating the pin"
            )));
        }
    }
    shell_gate::check_authorities(root).map_err(invalid)?;
    let shells = shells(root)?;
    let mut results = vec![];
    let mut check = |ok: bool, message: &str| {
        println!("  {}  {message}", if ok { "ok  " } else { "FAIL" });
        results.push((ok, message.to_string()));
    };

    println!("=== 1-2. addresses and navigation, inside the payloads too");
    for file in &shells {
        let name = file
            .strip_prefix(root)
            .unwrap_or(file)
            .to_string_lossy()
            .replace('\\', "/");
        let report = check_html(&fs::read_to_string(file)?)?;
        check(
            report.stray.is_empty(),
            &format!(
                "{name}: every bento.page address is allowed ({} distinct{})",
                report.found.len(),
                if report.stray.is_empty() {
                    String::new()
                } else {
                    format!("; NOT: {}", report.stray.join(", "))
                }
            ),
        );
        check(
            report.sinks.is_empty(),
            &format!(
                "{name}: no navigation sink takes a bento.page address{}",
                if report.sinks.is_empty() {
                    String::new()
                } else {
                    format!(": {}", report.sinks[..report.sinks.len().min(3)].join("; "))
                }
            ),
        );
        check(
            report.host_tests.is_empty(),
            &format!(
                "{name}: no code tests the page's host against bento.page{}",
                if report.host_tests.is_empty() {
                    String::new()
                } else {
                    format!(": {}", report.host_tests[0])
                }
            ),
        );
    }

    println!("\n=== positive controls (planted in a copy)");
    let base = fs::read_to_string(&shells[0])?;
    let planted = plant(&base, "const LIBRARY = 'https://open.bento.page/x'")?;
    let r = check_html(&planted)?;
    check(
        r.stray.iter().any(|h| h == "open.bento.page/x"),
        "an address planted inside the compressed runtime is found",
    );
    let planted = plant(
        &base,
        "if (location.protocol === 'file:') location.href = 'https://home.bento.page/open'",
    )?;
    let r = check_html(&planted)?;
    check(
        !r.stray.is_empty() && !r.sinks.is_empty(),
        "a planted file:// redirect to a library address fails the scan",
    );
    let planted = plant(
        &base,
        "const live = location.hostname.endsWith('bento.page')",
    )?;
    let r = check_html(&planted)?;
    check(
        !r.host_tests.is_empty(),
        "a planted hostname test against bento.page fails the scan",
    );

    println!("\n=== 3. opened from file:// with no network");
    let browser = Browser::launch()?;
    let mut booted = 0;
    for file in &shells {
        let mut page = browser.page()?;
        // Empty mock routes: file:/data:/blob: continue, all HTTP(S) fail,
        // and the browser's WebSocket constructor is blocked by Browser::page.
        page.set_mock_routes(vec![])?;
        page.command("Page.navigate", json!({"url": file_url(file)?}))?;
        let up = page
            .wait("!!(window.bento && (window.bento.doc || window.bento.locked))")
            .is_ok();
        if up {
            booted += 1;
        }
        let name = file
            .strip_prefix(root)
            .unwrap_or(file)
            .to_string_lossy()
            .replace('\\', "/");
        check(up, &format!("{name}: boots with every request refused"));
    }
    println!();
    let passed = results.iter().filter(|(ok, _)| *ok).count();
    println!("{passed}/{} checks passed", results.len());
    if machine {
        println!(
            "{}",
            json!({"command":"test-shell-standalone","passed":passed,"checks":results.len(),"failures":results.len()-passed,"booted":booted})
        );
    }
    if passed != results.len() {
        return Err(invalid("shell standalone checks failed"));
    }
    Ok(())
}
