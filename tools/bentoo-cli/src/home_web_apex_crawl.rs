// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native counterpart of the apex-site library-redirect crawl.
//! Statically inspects every page, script and header file under `site-src/`
//! for unclicked navigation into `home.bento.page`, with the original planted
//! positive controls and the three in-memory mutants that must turn the crawl
//! red. Plain links are allowed because they require a click.
use regex::Regex;
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path, sync::OnceLock};

const SOURCE: &str = "scripts/test-home-web-apex-crawl.mjs";
const PIN: &str = "5d63a51dba673aaec09aa388c1b00040bdd3fb106964d6dcf4f381b5fa5bc1c3";
const SITE: &str = "site-src";

struct Mutant {
    name: &'static str,
    why: &'static str,
    file: &'static str,
    from: Option<&'static str>,
    to: &'static str,
}
const MUTANTS: [Mutant; 3] = [
    Mutant {
        name: "auto-redirect",
        why: "an automatic redirect from /slides into the library",
        file: "landing.html",
        from: Some("</head>"),
        to: r#"<script>if (location.pathname.startsWith("/slides")) location.href = "https://home.bento.page/"</script></head>"#,
    },
    Mutant {
        name: "meta-refresh",
        why: "a meta refresh into the library",
        file: "404.html",
        from: Some("</head>"),
        to: r#"<meta http-equiv="refresh" content="0; url=https://home.bento.page/open"></head>"#,
    },
    Mutant {
        name: "refresh-header",
        why: "a Refresh header into the library",
        file: "host/_headers",
        from: None,
        to: "\n/slides\n  Refresh: 0; url=https://home.bento.page/\n",
    },
];

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}
fn pin(source: &str) -> String {
    format!(
        "{:x}",
        Sha256::digest(source.replace("\r\n", "\n").as_bytes())
    )
}
fn take_chars(text: &str, max: usize) -> String {
    text.trim().chars().take(max).collect()
}

fn library() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?i)home\.bento\.page").expect("fixed library expression"))
}
fn header_line() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)^\s+(refresh|location)\s*:").expect("fixed header expression")
    })
}
fn redirect_comment() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^\s*#").expect("fixed comment expression"))
}
fn page_extension() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?i)\.(html?|m?js)$").expect("fixed extension expression"))
}
fn meta_refresh() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r#"(?i)<meta\b[^>]*http-equiv\s*=\s*["']?refresh[^>]*>"#)
            .expect("fixed meta expression")
    })
}
fn form_tag() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?i)<form\b[^>]*>").expect("fixed form expression"))
}
fn script_tag() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?is)<script\b[^>]*>(.*?)</script>").expect("fixed script expression")
    })
}
fn sink() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(?i)\blocation\s*(?:\.\s*(?:href|assign|replace)\b|=)|\bwindow\s*\.\s*open\s*\(|\.submit\s*\(",
        )
        .expect("fixed navigation sink expression")
    })
}

fn has_sink(statement: &str) -> bool {
    sink().find_iter(statement).any(|m| {
        let matched = m.as_str();
        // The original uses `=(?!=)`: reject `location == ...` comparisons.
        !(matched.trim_end().ends_with('=') && statement[m.end()..].starts_with('='))
    })
}

/// Every way a file moves someone into the library without a click: [file, what].
fn crawl(files: &[(String, String)]) -> Vec<(String, String)> {
    let mut found = vec![];
    for (name, text) in files {
        let base = name.rsplit('/').next().unwrap_or(name);
        if base == "_headers" {
            for line in text.split('\n') {
                if header_line().is_match(line) && library().is_match(line) {
                    found.push((name.clone(), format!("header {}", take_chars(line, 100))));
                }
            }
            continue;
        }
        if base == "_redirects" {
            for line in text.split('\n') {
                if !redirect_comment().is_match(line) && library().is_match(line) {
                    found.push((name.clone(), format!("redirect {}", take_chars(line, 100))));
                }
            }
            continue;
        }
        if !page_extension().is_match(base) {
            continue;
        }
        for m in meta_refresh().find_iter(text) {
            if library().is_match(m.as_str()) {
                found.push((
                    name.clone(),
                    format!("meta refresh {}", take_chars(m.as_str(), 80)),
                ));
            }
        }
        for m in form_tag().find_iter(text) {
            if library().is_match(m.as_str()) {
                found.push((name.clone(), format!("form {}", take_chars(m.as_str(), 80))));
            }
        }
        let scripts: Vec<String> = if base.ends_with(".js") || base.ends_with(".mjs") {
            vec![text.clone()]
        } else {
            script_tag()
                .captures_iter(text)
                .map(|c| c[1].to_string())
                .collect()
        };
        for sc in scripts {
            for st in sc.split([';', '\n']) {
                if !library().is_match(st) {
                    continue;
                }
                if has_sink(st) {
                    found.push((name.clone(), format!("script {}", take_chars(st, 100))));
                }
            }
        }
    }
    found
}

fn read_site(site: &Path) -> io::Result<Vec<(String, String)>> {
    let mut files = vec![];
    let mut stack = vec![site.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(&dir)? {
            let entry = entry?;
            let path = entry.path();
            if entry.file_type()?.is_dir() {
                stack.push(path);
            } else {
                let name = entry.file_name().to_string_lossy().to_string();
                if page_extension().is_match(&name) || name == "_headers" || name == "_redirects" {
                    let rel = path
                        .strip_prefix(site)
                        .map_err(invalid)?
                        .to_string_lossy()
                        .replace('\\', "/");
                    files.push((rel, fs::read_to_string(&path)?));
                }
            }
        }
    }
    files.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(files)
}

pub fn handles(command: &str) -> bool {
    command == "test-home-web-apex-crawl"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    let mut mutants_only = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            "--mutants" => mutants_only = true,
            other => return Err(invalid(format!("unexpected argument: {other}"))),
        }
    }
    let src = fs::read_to_string(root.join(SOURCE))?;
    if pin(&src) != PIN {
        return Err(invalid(format!(
            "{SOURCE} changed; review its body before updating the pin"
        )));
    }
    let site = root.join(SITE);
    let files = read_site(&site)?;
    let mut results: Vec<(bool, String)> = vec![];
    let mut ok = |cond: bool, message: String| {
        println!("  {}    {}", if cond { "ok  " } else { "FAIL" }, message);
        results.push((cond, message));
    };

    if !mutants_only {
        println!(
            "=== [T7] the apex site ({} pages, scripts and header files under {SITE})",
            files.len()
        );
        ok(
            files.len() > 3 && files.iter().any(|(name, _)| name == "landing.html"),
            format!(
                "the crawl reads the site's pages ({}, landing.html among them)",
                files.len()
            ),
        );
        let hits = crawl(&files);
        ok(
            hits.is_empty(),
            format!(
                "nothing on the apex site moves a person into the library without a click{}",
                if hits.is_empty() {
                    String::new()
                } else {
                    format!(
                        ": {}",
                        hits.iter()
                            .map(|(f, w)| format!("{f}: {w}"))
                            .collect::<Vec<_>>()
                            .join("; ")
                    )
                }
            ),
        );
        ok(
            crawl(&[(
                "planted.html".into(),
                r#"<head><meta http-equiv="refresh" content="0; url=https://home.bento.page/"></head>"#.into(),
            )])
            .len()
                == 1,
            "positive control: a planted meta refresh into the library is found".into(),
        );
        ok(
            crawl(&[(
                "_headers".into(),
                "/x\n  Refresh: 0; url=https://home.bento.page/\n".into(),
            )])
            .len()
                == 1,
            "positive control: a planted Refresh header into the library is found".into(),
        );
        ok(
            crawl(&[(
                "planted.html".into(),
                "<script>\nwindow.location.replace(\"https://home.bento.page/open\")\n</script>"
                    .into(),
            )])
            .len()
                == 1,
            "positive control: a planted script redirect into the library is found".into(),
        );
        ok(
            crawl(&[(
                "planted.html".into(),
                r#"<a href="https://home.bento.page/">Open bento/home</a>"#.into(),
            )])
            .is_empty(),
            "a plain link into the library is allowed: it needs a click".into(),
        );
    }

    let mut killed = 0;
    for mutant in &MUTANTS {
        let mut mutated = files.clone();
        let entry = mutated
            .iter_mut()
            .find(|(name, _)| name == mutant.file)
            .ok_or_else(|| {
                invalid(format!(
                    "mutant {} file {} is missing",
                    mutant.name, mutant.file
                ))
            })?;
        let original = &mut entry.1;
        if let Some(from) = mutant.from {
            if original.matches(from).count() != 1 {
                return Err(invalid(format!(
                    "mutant {}: {from:?} is not in {} exactly once",
                    mutant.name, mutant.file
                )));
            }
            *original = original.replacen(from, mutant.to, 1);
        } else {
            original.push_str(mutant.to);
        }
        let hits = crawl(&mutated);
        let caught = hits.iter().any(|(name, _)| name == mutant.file);
        if caught {
            killed += 1;
        }
        ok(
            caught,
            format!(
                "{}: {} — moves a person into the library ({})",
                mutant.name,
                mutant.why,
                if caught { "red on its row" } else { "SURVIVED" }
            ),
        );
    }

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    println!("\n{passed}/{} checks passed", results.len());
    if machine {
        println!(
            "{}",
            serde_json::json!({
                "command": "test-home-web-apex-crawl",
                "passed": passed,
                "checks": results.len(),
                "failures": results.len() - passed,
                "mutants_killed": killed
            })
        );
    }
    if passed != results.len() {
        return Err(invalid("apex crawl checks failed"));
    }
    Ok(())
}
