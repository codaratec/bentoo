// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native counterpart of the pinned-CSP boot refusal rig (security K4 §36).
//! Serves doctored copies of the real slides shell under a real CSP response
//! header and checks that only the pinned loader's own two designed fallbacks
//! are excused; any injected script or wrong loader pin is refused.
use crate::{pins_browser, release_pins::Pins};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::{Path, PathBuf},
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const SOURCE: &str = "scripts/test-csp-boot-browser.mjs";
const PIN: &str = "07a4f6b2ed79fc4a635d7d241e53cb53246b5f7cda099f12de9a8cc4b2c36dd6";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}

struct Work {
    path: PathBuf,
}
impl Work {
    fn new() -> io::Result<Self> {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(invalid)?
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "bentoo-native-cspboot-{}-{nonce}",
            std::process::id()
        ));
        fs::create_dir(&path)?;
        Ok(Self {
            path: path.canonicalize()?,
        })
    }
}
impl Drop for Work {
    fn drop(&mut self) {
        if self.path.parent() == std::env::temp_dir().canonicalize().ok().as_deref()
            && self
                .path
                .file_name()
                .is_some_and(|s| s.to_string_lossy().starts_with("bentoo-native-cspboot-"))
        {
            for _ in 0..20 {
                if fs::remove_dir_all(&self.path).is_ok() {
                    break;
                }
                thread::sleep(Duration::from_millis(50));
            }
        }
    }
}

fn approve(root: &Path) -> io::Result<PathBuf> {
    let source = fs::read_to_string(root.join(SOURCE))?;
    let pin = format!(
        "{:x}",
        Sha256::digest(source.replace("\r\n", "\n").as_bytes())
    );
    if pin != PIN {
        return Err(invalid(
            "pinned-CSP boot original source changed; review its complete body before updating the pin",
        ));
    }
    root.join(SHELL).canonicalize().map_err(|_| {
        invalid("slides packaged shell is missing; build it with bentoo build --app slides")
    })
}

fn check(results: &mut Vec<(bool, String)>, condition: bool, message: impl Into<String>) {
    let message = message.into();
    println!("  {}    {}", if condition { "ok" } else { "FAIL" }, message);
    results.push((condition, message));
}

fn find16(haystack: &[u16], needle: &[u16], from: usize) -> Option<usize> {
    if needle.is_empty() || from + needle.len() > haystack.len() {
        return None;
    }
    haystack[from..]
        .windows(needle.len())
        .position(|w| w == needle)
        .map(|offset| from + offset)
}

fn rfind16(haystack: &[u16], needle: &[u16], before: usize) -> Option<usize> {
    let end = before.min(haystack.len());
    if needle.is_empty() || needle.len() > end {
        return None;
    }
    haystack[..end]
        .windows(needle.len())
        .rposition(|w| w == needle)
}

fn line_col(text: &[u16], offset: usize) -> (usize, usize) {
    let mut line = 1;
    let mut start = 0;
    for (i, &unit) in text.iter().enumerate().take(offset) {
        if unit == 10 {
            line += 1;
            start = i + 1;
        }
    }
    (line, offset + 1 - start)
}

fn offset_of(text: &[u16], line: usize, column: usize) -> usize {
    let mut offset = 0;
    for _ in 1..line {
        let Some(relative) = text[offset..].iter().position(|&u| u == 10) else {
            return 0;
        };
        offset += relative + 1;
    }
    offset + column.saturating_sub(1)
}

fn from16(units: &[u16]) -> io::Result<String> {
    String::from_utf16(units).map_err(|_| invalid("doctored shell split a UTF16 surrogate pair"))
}

pub fn handles(command: &str) -> bool {
    command == "test-csp-boot-browser"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(invalid(format!("unexpected argument: {other}"))),
        }
    }
    let shell = approve(root)?;
    let work = Work::new()?;
    let html = fs::read_to_string(&shell)?;
    let derivation = pins_browser::derive(&shell, false)?;
    let pins: Pins = derivation.pins;
    let mut results = vec![];

    check(
        &mut results,
        derivation.boot.expected.len() == 2 && derivation.boot.unexpected.is_empty(),
        format!(
            "genuine: exactly the loader's two fallbacks ({} expected, {} unexpected)",
            derivation.boot.expected.len(),
            derivation.boot.unexpected.len()
        ),
    );

    let script = "scr".to_string() + "ipt";
    let evil = format!("<{script}>window.__evil = 1</{script}>");
    let open_tag = format!("<{script}");
    let evil16: Vec<u16> = evil.encode_utf16().collect();
    let open_tag16: Vec<u16> = open_tag.encode_utf16().collect();
    let html16: Vec<u16> = html.encode_utf16().collect();
    let blocks = crate::release_pins::scan_blocks(&html);
    let loader = crate::release_pins::executable_scripts(&blocks)
        .into_iter()
        .find(|b| !b.preview)
        .ok_or_else(|| invalid("shell has no executable loader script"))?;
    let loader16: Vec<u16> = loader.text.encode_utf16().collect();
    let open_at = rfind16(&html16, &open_tag16, loader.start_utf16)
        .ok_or_else(|| invalid("cannot locate the loader's opening tag"))?;
    let close_from = loader.start_utf16 + loader16.len();
    let close_at = html16[close_from..]
        .iter()
        .position(|&u| u == b'>' as u16)
        .map(|offset| close_from + offset + 1)
        .ok_or_else(|| invalid("cannot locate the loader's closing tag"))?;

    let cases: Vec<(String, String, usize)> = vec![
        (
            "a <script> injected in <head>".into(),
            from16(&html16[..])?.replacen("</head>", &format!("{evil}</head>"), 1),
            0,
        ),
        (
            "a <script> on the loader's opening line, before it".into(),
            format!(
                "{}{evil}{}",
                from16(&html16[..open_at])?,
                from16(&html16[open_at..])?
            ),
            open_at.saturating_sub(1),
        ),
        (
            "a <script> on the loader's closing line, after it".into(),
            format!(
                "{}{evil}{}",
                from16(&html16[..close_at])?,
                from16(&html16[close_at..])?
            ),
            open_at.saturating_sub(1),
        ),
    ];
    for (name, text, search_from) in cases {
        let slug: String = name
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect();
        let path = work.path.join(format!("{slug}.html"));
        fs::write(&path, &text)?;
        let report = pins_browser::boot_under_pins_wait(&path, &pins, 2000)?;
        let text16: Vec<u16> = text.encode_utf16().collect();
        let at = find16(&text16, &loader16, 0)
            .ok_or_else(|| invalid("doctored shell lost its pinned loader text"))?;
        let stop = at + loader16.len();
        let in_loader_text = |line: usize, column: usize| {
            let offset = offset_of(&text16, line, column);
            offset >= at && offset <= stop
        };
        // Refusal columns vary across Chrome versions (149 reports the injected
        // script at column 0), so identify it by its own line, with its column
        // either matching or 0, never by an exact column.
        let inj_at = find16(&text16, &evil16, search_from)
            .ok_or_else(|| invalid("injected script is missing from its doctored shell"))?;
        let (inj_line, inj_col) = line_col(&text16, inj_at);
        let is_injected = |v: &Value| {
            v["directive"] == "script-src-elem"
                && v["line"].as_u64() == Some(inj_line as u64)
                && v["column"].as_u64().is_some_and(|c| {
                    c == 0 || (c >= inj_col as u64 && c <= (inj_col + evil16.len()) as u64)
                })
        };
        let excused_are_loaders = report.expected.iter().all(|v| {
            let line = v["line"].as_u64().unwrap_or(0) as usize;
            let column = v["column"].as_u64().unwrap_or(0) as usize;
            in_loader_text(line, column) && !is_injected(v)
        });
        let injected_reported = report.unexpected.iter().any(is_injected);
        check(
            &mut results,
            excused_are_loaders && injected_reported,
            format!(
                "refused and reported: {name} (excused only the loader's own: {excused_are_loaders}; the injected one reported: {injected_reported})"
            ),
        );
    }

    let mut wrong = pins.clone();
    if wrong.script_src.is_empty() {
        return Err(invalid("derived pins have no script hashes"));
    }
    wrong.script_src[0] = format!("sha256-{}=", "A".repeat(43));
    let refused = pins_browser::boot_under_pins_wait(&shell, &wrong, 2000).is_err();
    check(
        &mut results,
        refused,
        "a wrong loader pin: the app never boots",
    );

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let total = results.len();
    if machine {
        println!(
            "{}",
            json!({"command":"test-csp-boot-browser","passed":passed,"checks":total,"failures":total-passed})
        );
    }
    println!("\n{passed}/{total} checks passed");
    if passed != total {
        return Err(invalid(format!("{} checks failed", total - passed)));
    }
    Ok(())
}
