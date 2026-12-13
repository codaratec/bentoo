// SPDX-License-Identifier: MIT
//! Explicit Chrome oracle for the original pure `sweep.mjs` bisect helper.
//! The helper executes from pinned source bytes; no check, checkout, receipt
//! write or release decision is performed.
#![cfg(test)]
use super::*;
use crate::browser::Browser;
use sha2::{Digest, Sha256};
use std::{fs, path::Path};

const PIN: &str = "167c9508db420c131486dfb77cb59345af6664913af6a8014492f22a02dd6a78";

fn commits(count: usize, digit: char) -> Vec<String> {
    (0..count)
        .map(|index| format!("{digit}{index:039}"))
        .collect()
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
        return Err(invalid("original sweep authority changed; review the pure bisect oracle before updating the pin"));
    }
    Ok(normalized)
}

fn module_source(source: &str) -> io::Result<String> {
    let start = source
        .find("/** The first bad commit")
        .ok_or_else(|| invalid("missing original bisect helper"))?;
    let end = source[start..]
        .find("// ---------------------------------------------------------------- the worktree")
        .ok_or_else(|| invalid("missing end of original bisect helper"))?;
    let body = source[start..start + end].replace("export ", "");
    Ok(format!("{body}\nexport {{bisect}};\n"))
}

#[test]
#[ignore = "requires Chrome; original pure bisect helper is advisory only"]
fn chrome_original_sweep_bisect_matches_native_replay() {
    let source = pure_source().unwrap();
    let module = module_source(&source).unwrap();
    let seven = commits(7, 'a');
    let cases = json!([
        {"commits": seven, "bad": [seven[4], seven[5], seven[6]]},
        {"commits": seven, "bad": []},
        {"commits": commits(1, 'b'), "bad": []},
    ]);
    let expression = format!(
        r#"(async()=>{{
const url=URL.createObjectURL(new Blob([{source}],{{type:'text/javascript'}}));
const mod=await import(url);URL.revokeObjectURL(url);
return Promise.all({cases}.map(c=>mod.bisect(c.commits, sha=>new Set(c.bad).has(sha))));
}})()"#,
        source = serde_json::to_string(&module).unwrap(),
        cases = serde_json::to_string(&cases).unwrap()
    );

    let browser = Browser::launch().unwrap();
    let mut page = browser.page().unwrap();
    let actual = page.evaluate(&expression).unwrap();
    let mut failures = Vec::new();
    for (case, expected) in cases
        .as_array()
        .unwrap()
        .iter()
        .zip(actual.as_array().unwrap())
    {
        let range = case["commits"]
            .as_array()
            .unwrap()
            .iter()
            .map(|value| value.as_str().unwrap().to_owned())
            .collect::<Vec<_>>();
        let bad = case["bad"]
            .as_array()
            .unwrap()
            .iter()
            .map(|value| value.as_str().unwrap().to_owned())
            .collect::<Vec<_>>();
        let native = replay(&range, &bad).unwrap();
        if native != *expected {
            failures.push(format!(
                "{} commits: native {native} != original {expected}",
                range.len()
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert_eq!(actual.as_array().unwrap().len(), 3);
}
