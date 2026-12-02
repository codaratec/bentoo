// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Read-only native CI catalog and local browser release proofs. Never publishes.
use crate::{ci_catalog, pins_browser, release_pins};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
};

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}
pub fn handles(command: &str) -> bool {
    matches!(command, "ci-catalog" | "derive-pins" | "pins-check")
}
pub fn run(args: &[String]) -> io::Result<()> {
    let command = &args[0];
    if args.len() == 2 && matches!(args[1].as_str(), "--help" | "-h") {
        println!("{}", match command.as_str() {
            "ci-catalog"=>"bentoo ci-catalog [--check] [--json] [--out PATH] [--root PATH]\nReads CI files and checks registration/tier contracts; does not execute historical rigs.",
            "derive-pins"=>"bentoo derive-pins --shell PATH [--out PATH] [--historic] [--root PATH]\nProves real save/reopen and pinned-CSP UI boot before writing pins. Historic allowances are only for old-release backfills.",
            _=>"bentoo pins-check --file PATH --pins PATH [--root PATH]\nChecks every code and executable block against one complete pin set.",
        });
        return Ok(());
    }
    let mut root = crate::default_root()?;
    let mut values = BTreeMap::new();
    let mut flags = BTreeMap::new();
    let mut at = 1;
    while at < args.len() {
        let key = args[at].as_str();
        let value_key = key == "--root"
            || key == "--out" && command != "pins-check"
            || key == "--shell" && command == "derive-pins"
            || matches!(key, "--file" | "--pins") && command == "pins-check";
        let flag_key = matches!(key, "--check" | "--json") && command == "ci-catalog"
            || key == "--historic" && command == "derive-pins";
        if value_key {
            let value = args
                .get(at + 1)
                .filter(|s| !s.starts_with("--"))
                .ok_or_else(|| invalid(format!("{key} needs a value")))?;
            if values.insert(key.to_string(), value.clone()).is_some() {
                return Err(invalid(format!("duplicate {key}")));
            }
            if key == "--root" {
                root = PathBuf::from(value);
            }
            at += 2;
        } else if flag_key {
            if flags.insert(key.to_string(), true).is_some() {
                return Err(invalid(format!("duplicate {key}")));
            }
            at += 1;
        } else {
            return Err(invalid(format!("unknown {command} option {key}")));
        }
    }
    let root = crate::canonical_root(root)?;
    let path = |key: &str| -> io::Result<PathBuf> {
        let value = values
            .get(key)
            .ok_or_else(|| invalid(format!("{command} requires {key}")))?;
        Ok(root.join(value))
    };
    let output = values.get("--out").map(|p| root.join(p));
    match command.as_str() {
        "ci-catalog" => {
            if flags.contains_key("--check") {
                let report = ci_catalog::check(&root)?;
                let value = serde_json::to_value(&report).map_err(invalid)?;
                if flags.contains_key("--json") || output.is_some() {
                    emit(&value, output.as_deref())?;
                } else {
                    println!("CI registration: {} assertions, {} failures; catalog only, historical rigs not executed",report.checks,report.failures.len());
                }
                if !report.passed() {
                    return Err(invalid(format!(
                        "CI registration failed: {}",
                        serde_json::to_string(&report.failures).map_err(invalid)?
                    )));
                }
            } else {
                let catalog = ci_catalog::load(&root)?;
                emit(
                    &serde_json::to_value(catalog).map_err(invalid)?,
                    output.as_deref(),
                )?;
            }
        }
        "derive-pins" => {
            let shell = path("--shell")?;
            let proof = pins_browser::derive(&shell, flags.contains_key("--historic"))?;
            eprintln!("Native pins proof: {} saved bytes, docId {:?}, {} UI clicks, {} expected loader refusals, {} unexpected refusals, {} page errors",proof.saved_bytes,proof.saved_doc_id,proof.boot.clicked,proof.boot.expected.len(),proof.boot.unexpected.len(),proof.boot.errors.len());
            // No output is created or overwritten until every requested gate succeeds.
            emit(&proof.pins.to_json(), output.as_deref())?;
        }
        "pins-check" => {
            let pins: Value =
                serde_json::from_str(&read(&path("--pins")?, 1024 * 1024)?).map_err(invalid)?;
            let pins = release_pins::Pins::from_json(&pins).map_err(invalid)?;
            let html = read(&path("--file")?, 128 * 1024 * 1024)?;
            let problems = release_pins::check_against_pins(&html, &pins);
            if !problems.is_empty() {
                return Err(invalid(problems.join("; ")));
            }
            println!("Native release pins: every block matched");
        }
        _ => unreachable!(),
    }
    Ok(())
}
fn read(path: &Path, limit: u64) -> io::Result<String> {
    let file = fs::File::open(path)?;
    if !file.metadata()?.is_file() || file.metadata()?.len() > limit {
        return Err(invalid("gate input is not a bounded regular file"));
    }
    let mut text = String::new();
    file.take(limit + 1).read_to_string(&mut text)?;
    if text.len() as u64 > limit {
        return Err(invalid("gate input grew beyond its budget"));
    }
    Ok(text)
}
fn emit(value: &Value, path: Option<&Path>) -> io::Result<()> {
    let text = serde_json::to_string_pretty(value).map_err(invalid)? + "\n";
    if let Some(path) = path {
        fs::write(path, text)?;
    } else {
        print!("{text}");
    }
    Ok(())
}
