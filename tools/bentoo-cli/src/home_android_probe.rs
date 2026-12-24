// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native counterpart of the Android passkey-origin-probe exclusion gate.
//! Reimplements the pinned `checkDeps` / `checkDex` rules in Rust over
//! deterministic synthetic classpath and dex fixtures, including the fail-closed
//! controls that prove each check can go red.
use regex::Regex;
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path};

const SOURCE: &str = "scripts/test-home-android-probe-excluded.mjs";
const PIN: &str = "4433fd6daed1c211006470188755e556f172d57688884db91c78638d57b509fa";
const MARKS: [&str; 4] = [
    "page/bento/probe",
    "OriginProbe",
    "android:apk-key-hash:",
    "androidx.credentials.TYPE_PUBLIC_KEY_CREDENTIAL",
];
const KNOWN_DEP: &str = "androidx.webkit:webkit";
const KNOWN_CLASS: &str = "page/bento/home/DocumentsActivity";

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}
fn pin(source: &str) -> String {
    format!(
        "{:x}",
        Sha256::digest(source.replace("\r\n", "\n").as_bytes())
    )
}

fn check_deps(text: &str, project_re: &Regex, credentials_re: &Regex) -> Vec<String> {
    let mut problems = vec![];
    if !text.contains(KNOWN_DEP) {
        problems.push(format!(
            "the classpath listing does not name {KNOWN_DEP}: not a listing of :app's release classpath"
        ));
    }
    if project_re.is_match(text) {
        problems.push("the release classpath includes project :originprobe".into());
    }
    if credentials_re.is_match(text) {
        problems.push("the release classpath includes androidx.credentials".into());
    }
    problems
}

fn check_dex(buffers: &[Vec<u8>], require_known_class: bool) -> Vec<String> {
    let mut problems = vec![];
    if buffers.is_empty() {
        return vec!["no dex files found".into()];
    }
    let all: Vec<u8> = buffers.iter().flatten().copied().collect();
    if require_known_class
        && !all
            .windows(KNOWN_CLASS.len())
            .any(|w| w == KNOWN_CLASS.as_bytes())
    {
        problems.push(format!(
            "the dex does not contain {KNOWN_CLASS}: not the release app's dex"
        ));
    }
    for mark in MARKS {
        if all.windows(mark.len()).any(|w| w == mark.as_bytes()) {
            problems.push(format!("the dex contains \"{mark}\""));
        }
    }
    problems
}

pub fn handles(command: &str) -> bool {
    command == "test-home-android-probe-excluded"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(invalid(format!("unexpected argument: {other}"))),
        }
    }
    let src = fs::read_to_string(root.join(SOURCE))?;
    if pin(&src) != PIN {
        return Err(invalid(format!(
            "{SOURCE} changed; review its body before updating the pin"
        )));
    }
    // The constants and regexes are pinned with the source above.
    for literal in MARKS.into_iter().chain([KNOWN_DEP, KNOWN_CLASS]) {
        if !src.contains(literal) {
            return Err(invalid(format!(
                "{SOURCE} no longer contains pinned literal {literal:?}"
            )));
        }
    }
    let project_re = Regex::new(r"project :originprobe\b").map_err(invalid)?;
    let credentials_re = Regex::new(r"androidx\.credentials:").map_err(invalid)?;

    let deps = format!("+--- {KNOWN_DEP}:1.12.1\n\\--- com.example.other:lib:1.0\n");
    let release_dex = vec![format!("dex\n035\0{KNOWN_CLASS}\0some-release-strings\n").into_bytes()];
    let probe_dex = vec![format!(
        "dex\n035\0{}\0{}\0{}\0{}\0\n",
        MARKS[0], MARKS[1], MARKS[2], MARKS[3]
    )
    .into_bytes()];

    let mut results = vec![];
    let mut report = |ok: bool, name: &str, detail: &str| {
        let message = if ok {
            name.to_string()
        } else {
            format!("{name} ({detail})")
        };
        println!("  {}    {}", if ok { "ok  " } else { "FAIL" }, message);
        results.push((ok, message));
    };

    let d = check_deps(&deps, &project_re, &credentials_re);
    report(
        d.is_empty(),
        "release classpath of :app is free of the probe",
        &d.join("; "),
    );
    let x = check_dex(&release_dex, true);
    report(
        x.is_empty(),
        &format!(
            "release dex: {} dex file(s), none of the probe's {} marks",
            release_dex.len(),
            MARKS.len()
        ),
        &x.join("; "),
    );
    let hits = check_dex(&probe_dex, false);
    report(
        hits.len() == MARKS.len(),
        &format!(
            "control: the probe's own dex shows {}/{} marks",
            hits.len(),
            MARKS.len()
        ),
        &hits.join("; "),
    );
    let lines: Vec<&str> = deps.lines().collect();
    let i = lines
        .iter()
        .position(|l| l.contains(KNOWN_DEP))
        .unwrap_or(0);
    for (what, line) in [
        ("project :originprobe", "+--- project :originprobe"),
        (
            "androidx.credentials",
            "+--- androidx.credentials:credentials:1.5.0",
        ),
    ] {
        let mut mutated = lines[..i].to_vec();
        mutated.push(line);
        mutated.extend_from_slice(&lines[i..]);
        let mutated = mutated.join("\n");
        let caught = check_deps(&mutated, &project_re, &credentials_re)
            .iter()
            .any(|p| p.contains(what));
        report(
            caught,
            &format!("control: a classpath with {what} added is refused"),
            "mutation NOT caught",
        );
    }
    report(
        !check_deps("", &project_re, &credentials_re).is_empty(),
        "control: an empty classpath listing is refused",
        "empty classpath passed",
    );
    report(
        !check_dex(&[b"nothing here".to_vec()], true).is_empty(),
        "control: a dex without the app's classes is refused",
        "unrecognised dex passed",
    );

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    println!("\n{passed}/{} checks passed", results.len());
    if machine {
        println!(
            "{}",
            serde_json::json!({"command":"test-home-android-probe-excluded","passed":passed,"checks":results.len(),"failures":results.len()-passed})
        );
    }
    if passed != results.len() {
        return Err(invalid("Android probe exclusion checks failed"));
    }
    Ok(())
}
