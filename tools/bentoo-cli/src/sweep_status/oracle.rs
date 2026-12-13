// SPDX-License-Identifier: MIT
//! Explicit Chrome oracle: the original pure sweep receipt helpers execute in
//! the browser; no sweep is run, no receipt is written by the oracle itself.
#![cfg(test)]
use super::*;
use crate::browser::Browser;
use sha2::{Digest, Sha256};
use std::path::Path;

const PIN: &str = "167c9508db420c131486dfb77cb59345af6664913af6a8014492f22a02dd6a78";
fn green_all(commit: &str) -> Value {
    json!({"sha":commit,"scope":"all","ok":true,"seconds":125,
        "counts":{"ok":44,"cached":3,"SKIP":1,"not here":2},"notRun":[{"id":"x"}],"failures":[]})
}
fn pure_source() -> io::Result<String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let raw = fs::read_to_string(root.join("scripts/sweep.mjs"))?;
    let normalized = raw.replace("\r\n", "\n");
    let hash = Sha256::digest(normalized.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    if hash != PIN {
        return Err(invalid(
            "original sweep authority changed; review pure helpers before updating the pin",
        ));
    }
    let start = normalized
        .find("/** A result's file:")
        .ok_or_else(|| invalid("missing original result helpers"))?;
    let end = normalized
        .find("/** First-parent commits")
        .ok_or_else(|| invalid("missing end of original result helpers"))?;
    Ok(format!(
        "{}\nexport {{resultFile, readResult, summaryLine, isGreen}};",
        normalized[start..end].replace("export ", "")
    ))
}
#[test]
#[ignore = "requires Chrome; original sweep summary/green/file helpers are advisory oracle only"]
fn chrome_original_sweep_receipt_helpers_match_native_reader() {
    let source = pure_source().unwrap();
    let sha = |digit: &str| digit.repeat(40);
    let a = sha("a");
    let b = sha("b");
    let c = sha("c");
    let d = sha("d");
    let dir = env::temp_dir().join(format!("bentoo-sweep-oracle-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let cases = json!([
        {"sha":a,"scope":"all","app":null,"receipt":green_all(&a)},
        {"sha":b,"scope":"release-slides","app":"slides","receipt":{
            "sha":b,"scope":"release-slides","base":"v1.2.3","ok":true,"counts":{"ok":12,"cached":1},"notRun":[]}},
        {"sha":c,"scope":"release-draw","app":"draw","receipt":{
            "sha":a,"scope":"release-draw","ok":true,"counts":{},"notRun":[]}},
        {"sha":d,"scope":"all","app":"slides","receipt":null},
    ]);
    let mut map = serde_json::Map::new();
    for case in cases.as_array().unwrap() {
        if let Some(receipt) = case["receipt"].as_object() {
            let path = result_file(
                &dir,
                case["sha"].as_str().unwrap(),
                case["scope"].as_str().unwrap(),
            );
            fs::write(&path, Value::Object(receipt.clone()).to_string()).unwrap();
            map.insert(
                path.to_string_lossy().replace('\\', "/"),
                Value::Object(receipt.clone()),
            );
        }
    }
    let posix_dir = dir.to_string_lossy().replace('\\', "/");
    let expression = format!(
        r#"(async()=>{{
globalThis.join=(...p)=>p.filter(Boolean).join('/');
globalThis.readJson=p=>({map})[p]??null;
const SWEEPS={dir};
const url=URL.createObjectURL(new Blob([{source}],{{type:'text/javascript'}}));
const mod=await import(url);URL.revokeObjectURL(url);
return {cases}.map(c=>({{
  summary:mod.summaryLine(mod.readResult(c.sha,SWEEPS,c.scope)),
  green:mod.isGreen(c.sha,SWEEPS,c.app),
  file:mod.resultFile(c.sha,SWEEPS,c.scope).split('/').at(-1)
}}));
}})()"#,
        map = serde_json::to_string(&Value::Object(map)).unwrap(),
        dir = serde_json::to_string(&posix_dir).unwrap(),
        source = serde_json::to_string(&source).unwrap(),
        cases = serde_json::to_string(&cases).unwrap()
    );
    let browser = Browser::launch().unwrap();
    let mut page = browser.page().unwrap();
    let actual = page.evaluate(&expression).unwrap();
    let mut assertions = 0usize;
    let mut failures = Vec::new();
    for (case, expected) in cases
        .as_array()
        .unwrap()
        .iter()
        .zip(actual.as_array().unwrap())
    {
        let commit = case["sha"].as_str().unwrap();
        let app = case["app"].as_str();
        let run_scope = case["scope"].as_str().unwrap();
        let native_receipt = read_receipt(&dir, commit, run_scope).unwrap();
        let mut native = vec![
            ("green", json!(is_green(&dir, commit, app).unwrap())),
            (
                "file",
                json!(result_file(&dir, commit, run_scope)
                    .file_name()
                    .unwrap()
                    .to_string_lossy()),
            ),
        ];
        // The original `--status` branch has its own "none yet" line; the
        // extracted pure `summaryLine(null)` stays "sweep: none" and is not
        // compared here.
        if let Some(receipt) = &native_receipt {
            native.push(("summary", json!(summary_line(Some(receipt), commit))));
        }
        for (field, value) in native {
            assertions += 1;
            if value != expected[field] {
                failures.push(format!(
                    "{commit}/{field}: native {value} != original {}",
                    expected[field]
                ));
            }
        }
    }
    fs::remove_dir_all(&dir).unwrap();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert_eq!(assertions, 11);
}
