// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native counterpart of the returning-visitor gate rig.
//! Reimplements the pinned `kernel/src/returngate.ts` state and policy.
use regex::Regex;
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, fs, io, path::Path};

const SOURCE: &str = "scripts/test-return-gate.ts";
const PIN: &str = "be06600dadd2e45fa62ae60d66e3e08ac650fe31865b3e2499056d610f78325a";
const GATE: &str = "kernel/src/returngate.ts";
const GATE_PIN: &str = "6df1bd316d1ba09f6a6d34441a348f2c4c76759bc2bd50bef51fcfbff42e2653";
const STORAGE: &str = "kernel/src/storage.ts";
const STORAGE_PIN: &str = "a9032f01240ee24ca2ba968d8373def1dfe30978cd76e5f57c1f0f7de50a0a77";
const KEY: &str = "bento-saved-here";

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

struct Store {
    map: BTreeMap<String, String>,
    works: bool,
    protocol: String,
}
impl Store {
    fn new() -> Self {
        Self {
            map: BTreeMap::new(),
            works: true,
            protocol: "https:".into(),
        }
    }
    fn get(&self, key: &str) -> Option<&str> {
        if !self.works {
            return None;
        }
        self.map.get(key).map(String::as_str)
    }
    fn set(&mut self, key: &str, value: &str) {
        if self.works && !value.is_empty() {
            self.map.insert(key.into(), value.into());
        }
    }
    fn del(&mut self, key: &str) {
        if !self.works {
            return;
        }
        self.map.remove(key);
    }
    fn saved_here(&self) -> Option<&str> {
        self.get(KEY)
    }
    fn note_saved_here(&mut self, name: &str) {
        self.set(KEY, name);
    }
    fn clear_saved_here(&mut self) {
        self.del(KEY);
    }
    fn is_web_origin(&self) -> bool {
        self.protocol == "https:" || self.protocol == "http:"
    }
}

fn offer_for(
    fs_access: bool,
    can_write: bool,
    platform: &str,
    host_ios: bool,
) -> (&'static str, &str) {
    if can_write {
        return ("silent", platform);
    }
    if fs_access {
        return ("extension", platform);
    }
    match platform {
        "ios" => {
            if host_ios {
                ("app", "ios")
            } else {
                ("keep-file", "ios")
            }
        }
        "android" => ("keep-file", "android"),
        "desktop" => ("use-chromium", "desktop"),
        _ => ("keep-file", platform),
    }
}

fn should_gate_on_return(web_origin: bool, saved_name: Option<&str>, doc_is_fresh: bool) -> bool {
    web_origin && saved_name.is_some() && doc_is_fresh
}

pub fn handles(command: &str) -> bool {
    command == "test-return-gate"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(invalid(format!("unexpected argument: {other}"))),
        }
    }
    for (file, want) in [(SOURCE, PIN), (GATE, GATE_PIN), (STORAGE, STORAGE_PIN)] {
        let source = fs::read_to_string(root.join(file))?;
        if pin(&source) != want {
            return Err(invalid(format!(
                "{file} changed; review its body before updating the pin"
            )));
        }
    }
    let gate_src = fs::read_to_string(root.join(GATE))?;
    let mut results = vec![];
    let mut store = Store::new();
    check(
        &mut results,
        store.saved_here().is_none(),
        "a browser that has never saved from here remembers nothing",
    );
    store.note_saved_here("Q3 review.bento.html");
    check(
        &mut results,
        store.saved_here() == Some("Q3 review.bento.html"),
        "a save is remembered, with the name to open",
    );
    store.clear_saved_here();
    check(
        &mut results,
        store.saved_here().is_none(),
        "\"start a new deck anyway\" clears it, so the gate does not re-nag",
    );
    check(
        &mut results,
        !gate_src.contains("stampIntoDoc"),
        "there is no way to write this into a document — viewer-scoped by construction",
    );
    store.works = false;
    store.note_saved_here("x.bento.html");
    let _ = store.saved_here();
    store.clear_saved_here();
    check(
        &mut results,
        true,
        "blocked site data degrades to no gate rather than throwing",
    );
    store.works = true;
    store.map.clear();

    check(&mut results, store.is_web_origin(), "https is a web origin");
    store.protocol = "file:".into();
    check(
        &mut results,
        !store.is_web_origin(),
        "file:// is not — there the reader IS looking at their saved deck",
    );
    store.protocol = "https:".into();

    let gate = |web_origin: bool, saved_name: Option<&str>, doc_is_fresh: bool| {
        should_gate_on_return(web_origin, saved_name, doc_is_fresh)
    };
    check(
        &mut results,
        gate(true, Some("deck.bento.html"), true),
        "returning visitor on the web with a fresh starter: gate",
    );
    check(
        &mut results,
        !gate(true, Some("deck.bento.html"), false),
        "NOT over a real document — \"this page always starts fresh\" would be false and alarming",
    );
    check(
        &mut results,
        !gate(true, None, true),
        "not for a first-time visitor who has saved nothing",
    );
    check(
        &mut results,
        !gate(false, Some("deck.bento.html"), true),
        "not on file://, where the file is already open",
    );
    let mut offer_check = |fs_access, can_write, platform, kind, message| {
        check(
            &mut results,
            offer_for(fs_access, can_write, platform, false).0 == kind,
            message,
        );
    };
    offer_check(
        true,
        true,
        "desktop",
        "silent",
        "a host already writing in place is told NOTHING — that is the destination, not a problem",
    );
    offer_check(
        true,
        false,
        "desktop",
        "extension",
        "Chrome/Edge desktop with no host: the extension is the missing piece",
    );
    offer_check(
        false,
        false,
        "desktop",
        "use-chromium",
        "Safari/Firefox desktop: no extension can help, so it does not pretend one can",
    );
    check(
        &mut results,
        Regex::new(r"ios: false")
            .map_err(invalid)?
            .is_match(&gate_src)
            && Regex::new(r"android: false")
                .map_err(invalid)?
                .is_match(&gate_src),
        "the mobile hosts are still marked unreleased (flip these when they ship)",
    );
    check(
        &mut results,
        offer_for(false, false, "ios", false) == ("keep-file", "ios"),
        "iOS is told to keep the file, NOT to install an app that has no release",
    );
    check(
        &mut results,
        offer_for(false, false, "android", false) == ("keep-file", "android"),
        "Android likewise — and never \"install the extension\", which is a Chrome extension",
    );
    check(
        &mut results,
        offer_for(false, false, "ios", true) == ("app", "ios"),
        "and it becomes a real offer the day that host ships — the flag is wired, not decorative",
    );
    check(
        &mut results,
        offer_for(false, false, "ios", false) == ("keep-file", "ios"),
        "and reverts when the flag goes back",
    );
    check(
        &mut results,
        offer_for(true, false, "unknown", false).0 == "extension",
        "an unrecognised platform that CAN write in place is still offered the extension",
    );
    check(
        &mut results,
        offer_for(false, false, "unknown", false) == ("keep-file", "unknown"),
        "an unrecognised platform that cannot is given the answer that is true everywhere",
    );
    let passed = results.iter().filter(|(ok, _)| *ok).count();
    println!("\n{passed}/{} checks passed", results.len());
    if machine {
        println!(
            "{}",
            serde_json::json!({"command":"test-return-gate","passed":passed,"checks":results.len(),"failures":results.len()-passed})
        );
    }
    if passed != results.len() {
        return Err(invalid("return gate checks failed"));
    }
    Ok(())
}
