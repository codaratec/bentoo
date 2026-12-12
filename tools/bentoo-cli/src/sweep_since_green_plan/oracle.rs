// SPDX-License-Identifier: MIT
//! Explicit Chrome oracle for the original pure `sinceGreen()` helper. The
//! original function executes with an injected rev-list and receipt map; no
//! git, check, receipt write or release decision is performed.
#![cfg(test)]
use super::*;
use crate::browser::Browser;
use sha2::{Digest, Sha256};
use std::{env, path::Path};

const PIN: &str = "167c9508db420c131486dfb77cb59345af6664913af6a8014492f22a02dd6a78";

fn pure_source() -> io::Result<String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let raw = fs::read_to_string(root.join("scripts/sweep.mjs"))?;
    let normalized = raw.replace("\r\n", "\n");
    let hash = Sha256::digest(normalized.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    if hash != PIN {
        return Err(invalid("original sweep authority changed; review the sinceGreen oracle before updating the pin"));
    }
    Ok(normalized)
}

fn module_source(source: &str) -> io::Result<String> {
    let start = source
        .find("/** First-parent commits")
        .ok_or_else(|| invalid("missing original sinceGreen helper"))?;
    let end = source
        .find("/** The first bad commit")
        .ok_or_else(|| invalid("missing end of original sinceGreen helper"))?;
    let body = source[start..end].replace("export ", "");
    Ok(format!("{body}\nexport {{sinceGreen}};\n"))
}

#[test]
#[ignore = "requires Chrome; original pure sinceGreen helper is advisory only"]
fn chrome_original_since_green_matches_native_replay() {
    let source = pure_source().unwrap();
    let module = module_source(&source).unwrap();
    let commit = |digit: char, index: usize| format!("{digit}{index:039}");
    let target = commit('a', 0);
    let range = (0..5).map(|index| commit('a', index)).collect::<Vec<_>>();
    let cases = json!([
        {
            "sha": target.clone(),
            "commits": range.clone(),
            "receipts": {
                target.clone(): {"ok": true, "sha": target.clone()},
                range[2].clone(): {"ok": true, "sha": "mismatch"}
            }
        },
        {
            "sha": target.clone(),
            "commits": range.clone(),
            "receipts": { target.clone(): {"ok": true, "sha": target.clone()} }
        },
        {
            "sha": target.clone(),
            "commits": [target.clone()],
            "receipts": { target.clone(): {"ok": true, "sha": target.clone()} }
        }
    ]);

    let browser = Browser::launch().unwrap();
    let mut page = browser.page().unwrap();
    let mut failures = Vec::new();
    for (index, case) in cases.as_array().unwrap().iter().enumerate() {
        let expression = format!(
            r#"(async()=>{{
globalThis.readResult=(commit)=>({receipts})[commit]??null;
globalThis.git=()=>'';
const url=URL.createObjectURL(new Blob([{source}],{{type:'text/javascript'}}));
const mod=await import(url);URL.revokeObjectURL(url);
return mod.sinceGreen({sha},{{limit:200,dir:'unused',revList:()=>({commits}).join('\n')}});
}})()"#,
            receipts = serde_json::to_string(&case["receipts"]).unwrap(),
            source = serde_json::to_string(&module).unwrap(),
            sha = serde_json::to_string(&case["sha"]).unwrap(),
            commits = serde_json::to_string(&case["commits"]).unwrap()
        );
        let expected = page.evaluate(&expression).unwrap();

        let dir = env::temp_dir().join(format!(
            "bentoo-since-green-oracle-{}-{index}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        for (key, receipt) in case["receipts"].as_object().unwrap() {
            fs::write(
                dir.join(format!("{key}.json")),
                serde_json::to_string(receipt).unwrap(),
            )
            .unwrap();
        }
        let lines = case["commits"]
            .as_array()
            .unwrap()
            .iter()
            .map(|value| value.as_str().unwrap().to_owned())
            .collect::<Vec<_>>();
        let native = replay(case["sha"].as_str().unwrap(), &lines, &dir).unwrap();
        fs::remove_dir_all(&dir).unwrap();
        if native != expected {
            failures.push(format!(
                "case {index}: native {native} != original {expected}"
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert_eq!(cases.as_array().unwrap().len(), 3);
}
