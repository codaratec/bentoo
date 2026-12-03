// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Test-only full, unmodified original build/offline program in a bounded
//! browser realm. Native capabilities implement only I/O, compiler invocation
//! and SHA-256 primitives; expected rendering is performed by the legacy source.
use super::{
    build::Prepared,
    inputs::{hash, invalid},
    policy,
    render::Rendered,
};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use std::{collections::BTreeMap, io};
fn original_module(source: &str) -> String {
    source
        .replace("\r\n", "\n")
        .lines()
        .filter(|s| !s.starts_with("import ") && !s.starts_with("#!"))
        .collect::<Vec<_>>()
        .join("\n")
}
pub fn compare(prepared: &mut Prepared, actual: &Rendered, args: &[String]) -> io::Result<()> {
    let mut files = BTreeMap::<String, Value>::new();
    for (path, bytes) in &prepared.snapshot.files {
        files.insert(
            format!("/repo/{path}"),
            if super::inputs::HTML_TEMPLATES.contains(&path.as_str()) {
                json!(prepared.snapshot.template(path)?)
            } else {
                json!(bytes)
            },
        );
    }
    for (i, text) in prepared.model["historyTexts"]
        .as_array()
        .ok_or_else(|| invalid("oracle missing histories"))?
        .iter()
        .enumerate()
    {
        files.insert(format!("/inputs/history-{i}"), text.clone());
    }
    files.insert(
        "/inputs/key".into(),
        json!(super::render::pretty(&prepared.model["key"])?),
    );
    if prepared.model["identity"] == true {
        files.insert(
            "/inputs/directory".into(),
            json!(super::render::pretty(&prepared.model["directoryKeys"])?),
        );
    }
    let mut digests = BTreeMap::<String, String>::new();
    let mut add = |bytes: &[u8]| {
        digests.insert(STANDARD.encode(bytes), hash(bytes));
    };
    for bytes in actual.files.values() {
        add(bytes)
    }
    for bundle in &actual.bundles {
        add(bundle.javascript.as_bytes())
    }
    let lib = String::from_utf8(actual.files["library/index.html"].clone()).map_err(invalid)?;
    let from = lib
        .find("<style>")
        .ok_or_else(|| invalid("oracle actual missing style"))?
        + 7;
    let to = lib[from..]
        .find(concat!("</sty", "le>"))
        .ok_or_else(|| invalid("oracle actual missing style close"))?
        + from;
    add(&lib.as_bytes()[from..to]);
    add(actual.info["offline"]["precache"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            format!(
                "{} {}\n",
                p["path"].as_str().unwrap(),
                p["sha256"].as_str().unwrap()
            )
        })
        .collect::<String>()
        .as_bytes());
    let bundles=actual.bundles.iter().map(|b|json!({"entry":b.entry.strip_prefix("home/web/src/").unwrap_or(&b.entry),"defines":b.defines,"raw":b.original_compiler_text})).collect::<Vec<_>>();
    let input = json!({"args":args,"files":files,"digests":digests,"bundles":bundles,"verifier":prepared.verifier,"historyPaths":prepared.history_paths,"pathSeparator":if cfg!(windows){"\\"}else{"/"}});
    let mut script = format!("const input={};\n", input);
    script.push_str(include_str!("oracle_io.js"));
    for path in [
        "scripts/lib/id-origins.mjs",
        "scripts/lib/directory-keys-pin.mjs",
        "home/web/offline.mjs",
    ] {
        script.push_str(&original_module(&prepared.snapshot.source(path)?));
        script.push('\n');
    }
    let original = original_module(&prepared.snapshot.source("home/web/build.mjs")?)
        .replace(
            "await import('./src/verify.ts')",
            "await import(verifierUrl)",
        )
        .replace(
            "await import('../../kernel/src/gate1.ts')",
            "await import(verifierUrl)",
        );
    script.push_str("try{\n");
    script.push_str(&original);
    script.push_str("\nif(bundleIndex!==input.bundles.length)throw Error('original builder skipped a compiler request');const outputs={};for(const[path,bytes]of written){if(path.startsWith('/out/'))outputs[path.slice(5)]=Array.from(bytes)};__homeSend({ok:true,denied,outputs});}catch(e){__homeSend({ok:false,denied,error:String(e.message??e)})}");
    let result = policy::execute(&mut prepared.page, &script)?;
    if result["ok"] != true {
        return Err(invalid(format!(
            "complete original home builder oracle: {}",
            result["error"]
        )));
    }
    let outputs = result["outputs"]
        .as_object()
        .ok_or_else(|| invalid("original builder produced no typed file tree"))?;
    if outputs.len() != actual.files.len() {
        return Err(invalid("whole original builder output set differs"));
    }
    for (path, bytes) in &actual.files {
        let expected: Vec<u8> = serde_json::from_value(
            outputs
                .get(path)
                .cloned()
                .ok_or_else(|| invalid(format!("original builder did not write {path}")))?,
        )
        .map_err(invalid)?;
        if expected != *bytes {
            return Err(invalid(format!(
                "whole original builder bytes differ at {path}: original {} actual {}",
                hash(expected),
                hash(bytes)
            )));
        }
    }
    Ok(())
}
