// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native counterpart of the inline-transform tripwire.
//! Reimplements the pinned `warnIfUntransformable` decision and checks the
//! kernel source still carries the guard.
use regex::Regex;
use sha2::{Digest, Sha256};
use std::{collections::HashSet, fs, io, path::Path};

const SOURCE: &str = "scripts/test-anim-inline.ts";
const PIN: &str = "fe49df844f5a91a41f7f5475c39290740d0226e6477d6b8cd8767794379b395f";
const ANIM: &str = "kernel/src/anim.ts";
const ANIM_PIN: &str = "07ee321f5a4d48c48ffa9b766625f40bf187f6aa46525b248d60826f283afd33";
const REPLACED: [&str; 7] = ["IMG", "VIDEO", "CANVAS", "IFRAME", "EMBED", "OBJECT", "SVG"];
const WARN: &str = "[bento/anim] display:inline";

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

struct Guard {
    warned: HashSet<usize>,
    warnings: usize,
    messages: Vec<String>,
}
impl Guard {
    fn new() -> Self {
        Self {
            warned: HashSet::new(),
            warnings: 0,
            messages: Vec::new(),
        }
    }
    fn reset(&mut self) {
        self.warned.clear();
        self.warnings = 0;
        self.messages.clear();
    }
    fn warn_if_untransformable(&mut self, id: usize, is_svg: bool, tag_name: &str, display: &str) {
        if self.warnings >= 5 || self.warned.contains(&id) {
            return;
        }
        self.warned.insert(id);
        if is_svg
            || REPLACED.contains(&tag_name.to_ascii_uppercase().as_str())
            || display != "inline"
        {
            return;
        }
        self.warnings += 1;
        self.messages.push(WARN.to_string());
    }
}

pub fn handles(command: &str) -> bool {
    command == "test-anim-inline"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(invalid(format!("unexpected argument: {other}"))),
        }
    }
    for (file, want) in [(SOURCE, PIN), (ANIM, ANIM_PIN)] {
        let source = fs::read_to_string(root.join(file))?;
        if pin(&source) != want {
            return Err(invalid(format!(
                "{file} changed; review its body before updating the pin"
            )));
        }
    }
    let mut results = vec![];
    let mut guard = Guard::new();
    guard.warn_if_untransformable(1, false, "SPAN", "inline");
    check(&mut results, guard.messages == [WARN], "inline span warns");
    for (i, (tag, display, why)) in [
        ("SPAN", "inline-block", "inline-block span"),
        ("DIV", "block", "block div"),
        ("MI", "block math", "MathML token (display: block math)"),
        ("IMG", "inline", "replaced <img> — inline but transformable"),
        ("VIDEO", "inline", "replaced <video>"),
        ("TD", "table-cell", "table cell"),
    ]
    .iter()
    .enumerate()
    {
        guard.reset();
        guard.warn_if_untransformable(i + 10, false, tag, display);
        check(
            &mut results,
            guard.messages.is_empty(),
            format!("silent for {why}"),
        );
    }
    guard.reset();
    guard.warn_if_untransformable(100, true, "path", "inline");
    check(
        &mut results,
        guard.messages.is_empty(),
        "silent for SVG child",
    );
    guard.reset();
    for _ in 0..200 {
        guard.warn_if_untransformable(200, false, "SPAN", "inline");
    }
    check(
        &mut results,
        guard.messages.len() == 1,
        "warns once per element, not once per frame",
    );
    guard.reset();
    for i in 0..50 {
        guard.warn_if_untransformable(300 + i, false, "SPAN", "inline");
    }
    check(
        &mut results,
        guard.messages.len() <= 5,
        "total warnings capped",
    );
    let src = fs::read_to_string(root.join(ANIM))?;
    for (pattern, message) in [
        (
            r"function warnIfUntransformable",
            "guard exists in kernel/src/anim.ts",
        ),
        (
            r"if \(parts\.length\) warnIfUntransformable\(el\)",
            "writeXform calls it",
        ),
        (r"instanceof SVGElement\) return", "SVG exemption intact"),
        (r"REPLACED\.has\(", "replaced-element exemption intact"),
    ] {
        check(
            &mut results,
            Regex::new(pattern).map_err(invalid)?.is_match(&src),
            message,
        );
    }
    let passed = results.iter().filter(|(ok, _)| *ok).count();
    println!(
        "\n{}",
        if passed == results.len() {
            "all passed".to_string()
        } else {
            format!("{} FAILED", results.len() - passed)
        }
    );
    if machine {
        println!(
            "{}",
            serde_json::json!({"command":"test-anim-inline","passed":passed,"checks":results.len(),"failures":results.len()-passed})
        );
    }
    if passed != results.len() {
        return Err(invalid("inline transform tripwire checks failed"));
    }
    Ok(())
}
