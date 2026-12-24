// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native counterpart of the slides hint key-chip regex rig.
//! The pinned `slides/src/editor/hints.ts` KEY and SHORTCUT definitions are
//! verified before the equivalent Rust matcher checks every tooltip case.
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path};

const SOURCE: &str = "scripts/test-slides-hint-keys.ts";
const PIN: &str = "826bcf34b69f8ed6673eadb849b2563a3c31f54c9df60d6cfd25e0f8c3454d83";
const HINTS: &str = "slides/src/editor/hints.ts";
const HINTS_PIN: &str = "fa0ba3eda84c91136602e3a5c432f1c091c2ddad104be2b0caeb148f5fcbed3e";
const KEY: &str = r"(?:(?:[⌘⇧⌥⌃⌫]|Ctrl|Alt|Shift|Esc|Tab|Del|F\d)[^()\s]*|[A-Z0-9?←→↑↓](?![^()\s·])|Space|Home|End|PgUp|PgDn)";
const SHORTCUT: &str = r"\s*\((KEY(?:\s*·\s*[^()\s]+)*)\)\s*$";

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}
fn pin(source: &str) -> String {
    format!(
        "{:x}",
        Sha256::digest(source.replace("\r\n", "\n").as_bytes())
    )
}
fn check(results: &mut Vec<(bool, String)>, condition: bool, message: impl Into<String>) {
    let message = message.into();
    println!("  {}    {}", if condition { "ok" } else { "FAIL" }, message);
    results.push((condition, message));
}

/// Exact Rust equivalent of the pinned SHORTCUT trailing-parentheses matcher.
fn shortcut(text: &str) -> Option<&str> {
    let trimmed = text.trim_end();
    let close = trimmed.rfind(')')?;
    let open = trimmed[..close].rfind('(')?;
    let body = &trimmed[open + 1..close];
    if body.is_empty() || body.chars().any(|c| c == '(' || c == ')') {
        return None;
    }
    let mut parts = body.split('·');
    let first = parts.next()?.trim();
    if !key(first) {
        return None;
    }
    for part in parts {
        let token = part.trim();
        if token.is_empty()
            || token
                .chars()
                .any(|c| c.is_whitespace() || c == '(' || c == ')')
        {
            return None;
        }
    }
    Some(&trimmed[open + 1..close])
}
fn key(candidate: &str) -> bool {
    if matches!(candidate, "Space" | "Home" | "End" | "PgUp" | "PgDn") {
        return true;
    }
    let chars: Vec<char> = candidate.chars().collect();
    if chars.is_empty() {
        return false;
    }
    if matches!(chars[0], '⌘' | '⇧' | '⌥' | '⌃' | '⌫')
        || ["Ctrl", "Alt", "Shift", "Esc", "Tab", "Del"]
            .iter()
            .any(|prefix| candidate.starts_with(prefix))
        || (candidate.starts_with('F') && candidate[1..].starts_with(|c: char| c.is_ascii_digit()))
    {
        return !chars
            .iter()
            .skip(1)
            .any(|c| c.is_whitespace() || *c == '(' || *c == ')');
    }
    if chars.len() == 1
        && (chars[0].is_ascii_uppercase()
            || chars[0].is_ascii_digit()
            || matches!(chars[0], '?' | '←' | '→' | '↑' | '↓'))
    {
        return true;
    }
    false
}

pub fn handles(command: &str) -> bool {
    command == "test-slides-hint-keys"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(invalid(format!("unexpected argument: {other}"))),
        }
    }
    let source = fs::read_to_string(root.join(SOURCE))?;
    if pin(&source) != PIN {
        return Err(invalid(
            "slides hint keys original source changed; review its body before updating the pin",
        ));
    }
    let hints = fs::read_to_string(root.join(HINTS))?;
    if pin(&hints) != HINTS_PIN {
        return Err(invalid(
            "slides hints source changed; review its regex before updating the pin",
        ));
    }
    let expected_key = format!("const KEY = '{}'", KEY.replace('\\', "\\\\"));
    let expected_shortcut = format!(
        "export const SHORTCUT = new RegExp(`{}`)",
        SHORTCUT.replace('\\', "\\\\").replace("KEY", "${KEY}")
    );
    if !hints.contains(&expected_key) || !hints.contains(&expected_shortcut) {
        return Err(invalid(
            "slides hints KEY/SHORTCUT regex drifted from the pinned Rust matcher",
        ));
    }
    let cases: [(&str, Option<&str>); 10] = [
        ("Laser pointer (L)", Some("L")),
        ("Next (→)", Some("→")),
        ("Shortcuts (?)", Some("?")),
        ("Group (⌘G)", Some("⌘G")),
        ("Undo · redo (⌘Z · ⌘⇧Z)", Some("⌘Z · ⌘⇧Z")),
        ("Prev · next (← · →)", Some("← · →")),
        ("Start over (Home)", Some("Home")),
        ("Export (PDF)", None),
        ("Indent (⇧Tab while editing)", None),
        ("Accent (A1)", None),
    ];
    let mut results = vec![];
    for (text, want) in cases {
        let got = shortcut(text);
        check(
            &mut results,
            got == want,
            format!(
                "\"{text}\" → {}",
                got.map(|k| format!("keys {k}"))
                    .unwrap_or_else(|| "text".to_string())
            ),
        );
    }
    let passed = results.iter().filter(|(ok, _)| *ok).count();
    println!("\n{passed}/{} checks passed", results.len());
    if machine {
        println!(
            "{}",
            serde_json::json!({"command":"test-slides-hint-keys","passed":passed,"checks":results.len(),"failures":results.len()-passed})
        );
    }
    if passed != results.len() {
        return Err(invalid("slides hint keys checks failed"));
    }
    Ok(())
}
