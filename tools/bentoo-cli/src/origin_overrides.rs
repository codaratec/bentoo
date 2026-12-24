// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native counterpart of the boot-read dev origin-trust rig.
//! Reimplements `sharedStorageOrigin` and pins the kernel override read sites.
use regex::Regex;
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path};

const SOURCE: &str = "scripts/test-origin-overrides.ts";
const PIN: &str = "8d70f84a0536747f79ab94db83c7b11e8d9177be691c8aff77b6dcb6850fa205";
const NET: &str = "kernel/src/net.ts";
const NET_PIN: &str = "7bd2d3121623730f4d2d2284757f365db637219df1d61a41b8fb53e09bb0b22a";
const UPDATE: &str = "kernel/src/update.ts";
const UPDATE_PIN: &str = "07807a7d15fc0cedf67c87fcbe22ec1260cbef01a7b1c27c557f1aa50a7fb48b";
const ONLINE: &str = "kernel/src/sync/online.ts";
const ONLINE_PIN: &str = "92c0e5afcda2145dacaf5f1deacdd6e54f3a60c808279edf5dfcf18a4c5eddaf";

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

/// Exact Rust equivalent of `sharedStorageOrigin()` for the rig's `setOrigin`
/// states: `location` is present iff `protocol` is Some.
fn shared_storage_origin(
    protocol: Option<&str>,
    location_origin: Option<&str>,
    self_origin: Option<&str>,
) -> bool {
    if protocol == Some("file:") {
        return true;
    }
    let o = match self_origin {
        Some(o) => o,
        None => location_origin.unwrap_or("null"),
    };
    o == "null"
}

pub fn handles(command: &str) -> bool {
    command == "test-origin-overrides"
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
        (NET, NET_PIN),
        (UPDATE, UPDATE_PIN),
        (ONLINE, ONLINE_PIN),
    ] {
        let source = fs::read_to_string(root.join(file))?;
        if pin(&source) != want {
            return Err(invalid(format!(
                "{file} changed; review its body before updating the pin"
            )));
        }
    }
    let mut results = vec![];
    check(
        &mut results,
        shared_storage_origin(Some("file:"), Some("null"), Some("null")),
        "file:// is shared storage (overrides ignored)",
    );
    check(
        &mut results,
        shared_storage_origin(Some("file:"), Some("file://"), Some("file://")),
        "file:// is shared even when its origin is not the string \"null\"",
    );
    check(
        &mut results,
        !shared_storage_origin(
            Some("https:"),
            Some("https://bento.page"),
            Some("https://bento.page"),
        ),
        "a real https origin is trusted (overrides honoured)",
    );
    check(
        &mut results,
        !shared_storage_origin(
            Some("http:"),
            Some("http://localhost:5199"),
            Some("http://localhost:5199"),
        ),
        "localhost dev is trusted",
    );
    check(
        &mut results,
        shared_storage_origin(Some("https:"), Some("null"), Some("null")),
        "an opaque origin is shared storage",
    );
    check(
        &mut results,
        shared_storage_origin(None, None, None),
        "origin undeterminable → treated as shared (fail safe)",
    );
    let upd = fs::read_to_string(root.join(UPDATE))?;
    check(
        &mut results,
        Regex::new(r"sharedStorageOrigin\(\)\s*\?\s*null\s*:\s*lsGet\('bento-update-url'\)")
            .map_err(invalid)?
            .is_match(&upd),
        "update.ts honours bento-update-url only from a non-shared origin",
    );
    let onl = fs::read_to_string(root.join(ONLINE))?;
    check(
        &mut results,
        Regex::new(r"sharedStorageOrigin\(\)\s*\?\s*''\s*:\s*lsGet\('bento-sync-url'\)")
            .map_err(invalid)?
            .is_match(&onl),
        "online.ts honours bento-sync-url only from a non-shared origin",
    );
    let passed = results.iter().filter(|(ok, _)| *ok).count();
    println!("\n{passed}/{} checks passed", results.len());
    if machine {
        println!(
            "{}",
            serde_json::json!({"command":"test-origin-overrides","passed":passed,"checks":results.len(),"failures":results.len()-passed})
        );
    }
    if passed != results.len() {
        return Err(invalid("origin override checks failed"));
    }
    Ok(())
}
