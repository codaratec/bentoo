// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native counterpart of the tracked stylesheet brace-balance browser-independent rig.
//! The pinned checker's exact scanning rules are reimplemented in Rust and run
//! over every `git ls-files '*.css'` stylesheet, with the original negative controls.
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path, process::Command};

const SOURCE: &str = "scripts/test-css-balance.ts";
const PIN: &str = "740b322ab74a1530c86b1be64cf26adb6166603c00c2af321b170af4054bf1da";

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

/// Brace balance of one stylesheet, ignoring comments, strings and url().
fn balance(css: &str) -> Result<(), String> {
    let chars: Vec<char> = css.chars().collect();
    let mut open: Vec<usize> = vec![];
    let mut line = 1usize;
    let mut i = 0usize;
    while i < chars.len() {
        let c = chars[i];
        if c == '\n' {
            line += 1;
            i += 1;
            continue;
        }
        if c == '/' && chars.get(i + 1) == Some(&'*') {
            let mut j = i + 2;
            while j + 1 < chars.len() && !(chars[j] == '*' && chars[j + 1] == '/') {
                if chars[j] == '\n' {
                    line += 1;
                }
                j += 1;
            }
            let stop = if j + 1 < chars.len() {
                j + 2
            } else {
                chars.len()
            };
            i = stop;
            continue;
        }
        if c == '"' || c == '\'' {
            let mut j = i + 1;
            while j < chars.len() && chars[j] != c && chars[j] != '\n' {
                if chars[j] == '\\' {
                    j += 1;
                }
                j += 1;
            }
            i = j;
        }
        if c == 'u' || c == 'U' {
            let slice: String = chars[i..chars.len().min(i + 4)].iter().collect();
            if slice.eq_ignore_ascii_case("url(") {
                if let Some(rel) = chars[i + 4..].iter().position(|&ch| ch == ')') {
                    let end = i + 4 + rel;
                    for ch in &chars[i..end] {
                        if *ch == '\n' {
                            line += 1;
                        }
                    }
                    i = end;
                    continue;
                }
            }
        }
        if c == '{' {
            open.push(line);
        } else if c == '}' {
            if open.is_empty() {
                return Err(format!("a `}}` on line {line} closes nothing"));
            }
            open.pop();
        }
        i += 1;
    }
    if let Some(first) = open.first() {
        return Err(format!(
            "{} block(s) never closed; the first opens on line {first}",
            open.len()
        ));
    }
    Ok(())
}

pub fn handles(command: &str) -> bool {
    command == "test-css-balance"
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
            "css balance original source changed; review its body before updating the pin",
        ));
    }
    let mut results = vec![];
    println!("\nthe checker itself (negative controls)\n");
    let eaten = "@media print {\n  .a { color: #000; }\n/* next section */\n.menu { border-radius: 10px; }\n";
    let r1 = balance(eaten);
    check(
        &mut results,
        r1.as_ref().is_err_and(|e| e.contains("line 1")),
        format!(
            "an unclosed @media print is caught, at the line it opens ({})",
            r1.as_ref().err().map(String::as_str).unwrap_or("balanced")
        ),
    );
    let r2 = balance(".a { color: red; }\n}\n");
    check(
        &mut results,
        r2.as_ref().is_err_and(|e| e.contains("line 2")),
        format!(
            "a stray `}}` is caught ({})",
            r2.as_ref().err().map(String::as_str).unwrap_or("balanced")
        ),
    );
    let r3 = balance(
        ".a::before { content: \"{\"; }\n.b { background: url(data:image/svg+xml;utf8,<svg>{</svg>); }\n/* { */\n",
    );
    check(
        &mut results,
        r3.is_ok(),
        "braces inside strings, url() and comments do not count",
    );

    println!("\nevery tracked stylesheet\n");
    let output = Command::new("git")
        .args(["ls-files", "*.css"])
        .current_dir(root)
        .output()?;
    if !output.status.success() {
        return Err(invalid("git ls-files '*.css' failed"));
    }
    let files: Vec<String> = String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter(|f| {
            !f.is_empty()
                && !f.split('/').skip(1).any(|segment| {
                    matches!(segment, "node_modules" | "dist" | "dist-single" | "vendor")
                })
        })
        .map(ToString::to_string)
        .collect();
    check(
        &mut results,
        files.len() >= 10,
        format!("found the app stylesheets ({})", files.len()),
    );
    for file in &files {
        let css = fs::read_to_string(root.join(file))?;
        let result = balance(&css);
        check(
            &mut results,
            result.is_ok(),
            match result {
                Ok(()) => format!("{file} balances"),
                Err(problem) => format!("{file}: {problem}"),
            },
        );
    }
    let passed = results.iter().filter(|(ok, _)| *ok).count();
    println!("\n{passed}/{} checks passed", results.len());
    if machine {
        println!(
            "{}",
            serde_json::json!({"command":"test-css-balance","passed":passed,"checks":results.len(),"failures":results.len()-passed})
        );
    }
    if passed != results.len() {
        return Err(invalid("css balance checks failed"));
    }
    Ok(())
}
