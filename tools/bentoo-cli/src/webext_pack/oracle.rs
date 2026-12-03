// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! The complete original program owns expected validation and ZIP serialization.
//! The compression capability is explicitly the reviewed Rust encoder, not a
//! claim that miniz emits the same compressed bits as the former Node zlib.
use super::{
    archive,
    inputs::{hash, Tree},
    invalid, validate, SOURCE_PIN,
};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use std::{collections::BTreeMap, io};
pub fn original(page: &mut crate::browser::Page, tree: &Tree, check: bool) -> io::Result<Value> {
    if hash(tree.authority.replace("\r\n", "\n")) != SOURCE_PIN {
        return Err(invalid("original extension oracle authority changed"));
    }
    let native = validate::validate(tree)?;
    let mut compressed = BTreeMap::new();
    for name in &native.payload {
        let b = tree.bytes(name)?;
        compressed.insert(STANDARD.encode(b), STANDARD.encode(archive::deflate(b)?));
    }
    let entries = native
        .payload
        .iter()
        .map(|n| Ok((n.as_str(), tree.bytes(n)?)))
        .collect::<io::Result<Vec<_>>>()?;
    let zip = archive::zip(&entries)?;
    let input = json!({"all":tree.all,"files":tree.files,"compressed":compressed,"check":check,"hashes":{STANDARD.encode(&zip):hash(&zip)}});
    let mut script = format!("const input={};\n", input);
    script.push_str(include_str!("oracle_io.js"));
    let original = tree
        .authority
        .replace("\r\n", "\n")
        .lines()
        .filter(|s| !s.starts_with("import ") && !s.starts_with("#!"))
        .collect::<Vec<_>>()
        .join("\n");
    let marker = "// ---- report";
    if original.matches(marker).count() != 1 {
        return Err(invalid("original packer report boundary changed"));
    }
    let original = original.replacen(
        marker,
        "capture=()=>({problems:[...problems],payload:[...payload],manifest});\n// ---- report",
        1,
    );
    script.push_str("\ntry{\n");
    script.push_str(&original);
    script.push_str("\n__homeSend({ok:true,denied,exit:0,...capture(),writes:Object.fromEntries([...writes].map(([p,b])=>[p,Array.from(b)])),reads});\n}catch(e){__homeSend({ok:e instanceof NativeExit,denied,exit:e instanceof NativeExit?e.code:1,error:e instanceof NativeExit?null:String(e.message??e),...(capture?capture():{}),writes:Object.fromEntries([...writes].map(([p,b])=>[p,Array.from(b)])),reads});}");
    crate::home_web_build::bounded_worker(page, &script)
}
fn normalize_problem(s: &str) -> String {
    // Node/V8 and Rust/serde use different parser/OS wording. The legacy check
    // category, affected file and count must still be identical.
    if let Some((prefix, _)) = s.split_once(" does not parse:") {
        format!("{prefix} does not parse")
    } else if s.starts_with("cannot read icon ") {
        s.split_once(':')
            .map_or_else(|| s.to_string(), |(prefix, _)| prefix.to_string())
    } else {
        s.to_string()
    }
}
pub fn compare(page: &mut crate::browser::Page, tree: &Tree, check: bool) -> io::Result<()> {
    let native = validate::validate(tree)?;
    let legacy = original(page, tree, check)?;
    if legacy["ok"] != true {
        return Err(invalid(format!(
            "original extension packer failed unexpectedly: {}",
            legacy["error"]
        )));
    }
    let payload: Vec<String> =
        serde_json::from_value(legacy["payload"].clone()).map_err(invalid)?;
    if payload != native.payload {
        return Err(invalid(
            "original extension payload traversal/allow-list differs",
        ));
    }
    let problems: Vec<String> =
        serde_json::from_value(legacy["problems"].clone()).map_err(invalid)?;
    if problems
        .iter()
        .map(|s| normalize_problem(s))
        .collect::<Vec<_>>()
        != native
            .problems
            .iter()
            .map(|s| normalize_problem(s))
            .collect::<Vec<_>>()
    {
        return Err(invalid(format!(
            "original extension refusal differs: original {problems:?}; native {:?}",
            native.problems
        )));
    }
    if check || !problems.is_empty() {
        if legacy["writes"] != json!({}) {
            return Err(invalid("original --check/refusal wrote output"));
        }
        if legacy["exit"] != if problems.is_empty() { 0 } else { 1 } {
            return Err(invalid("original extension refusal/check status differs"));
        }
        return Ok(());
    }
    let version = native.manifest.as_ref().unwrap()["version"]
        .as_str()
        .ok_or_else(|| invalid("oracle version is not text"))?;
    let path = format!("/repo/dist/bento-home-{version}.zip");
    let expected: Vec<u8> =
        serde_json::from_value(legacy["writes"][&path].clone()).map_err(invalid)?;
    let entries = native
        .payload
        .iter()
        .map(|p| Ok((p.as_str(), tree.bytes(p)?)))
        .collect::<io::Result<Vec<_>>>()?;
    let actual = archive::zip(&entries)?;
    if expected != actual {
        return Err(invalid(format!(
            "complete original ZIP serialization differs: expected {} actual {}",
            hash(expected),
            hash(&actual)
        )));
    }
    let release: Vec<u8> =
        serde_json::from_value(legacy["writes"]["/repo/dist/tray-release.json"].clone())
            .map_err(invalid)?;
    let value = json!({"version":version,"url":format!("https://github.com/nyblnet/bento/releases/tag/tray-v{version}"),"sha256":hash(&actual)});
    if release
        != format!(
            "{}\n",
            serde_json::to_string_pretty(&value).map_err(invalid)?
        )
        .as_bytes()
    {
        return Err(invalid("complete original release manifest bytes differ"));
    }
    if legacy["writes"].as_object().is_none_or(|m| m.len() != 2) {
        return Err(invalid("original extension packer output set changed"));
    }
    Ok(())
}
