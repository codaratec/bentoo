// SPDX-License-Identifier: MIT
//! Chrome oracle for the original receipt assembly in `scripts/sweep.mjs`.
//! The real `countOf`, `summaryLine` and inline `main()` assembly expressions
//! run in the browser with frozen caller inputs; no check runs and no receipt
//! is written by the oracle or by the native reader.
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
        return Err(invalid(
            "original sweep authority changed; review the receipt oracle before updating the pin",
        ));
    }
    Ok(normalized)
}

fn slice<'a>(source: &'a str, start: &str, end: &str, what: &str) -> io::Result<&'a str> {
    let from = source
        .find(start)
        .ok_or_else(|| invalid(format!("missing original {what}")))?;
    let to = source
        .find(end)
        .ok_or_else(|| invalid(format!("missing end of original {what}")))?;
    if to <= from {
        return Err(invalid(format!("reversed original {what}")));
    }
    Ok(&source[from..to])
}

#[test]
#[ignore = "requires Chrome; original sweep receipt assembly is advisory oracle only"]
fn chrome_original_sweep_receipt_assembly_matches_native_reader() {
    let source = pure_source().unwrap();
    let summary = slice(
        &source,
        "/** One line for a result. */",
        "/** Is the full check of",
        "summary helper",
    )
    .unwrap();
    let count = slice(
        &source,
        "const countOf = (results) => {",
        "async function main(argv)",
        "count helper",
    )
    .unwrap();
    let assembly = slice(
        &source,
        "  const results = r.result?.results ?? []",
        "  writeJson(resultFile(sha, SWEEPS, scope), result)",
        "receipt assembly",
    )
    .unwrap();
    let helpers = format!(
        "{}\n{}\nexport {{summaryLine, countOf}};",
        summary.replace("export ", ""),
        count
    );
    let sha = "a".repeat(40);
    let finished = "2026-12-09T00:00:00.000Z";
    let cases = json!([
        {
            "check": {"result":{"results":[{"status":"ok","id":"a"},{"status":"cached","id":"b"}],"left":[]}},
            "sha": sha, "scope": "all", "base": null, "subject": "", "logs": null,
            "seconds": 125, "finished": finished, "code": 0
        },
        {
            "check": {"result":{"results":[
                {"status":"ok","id":"a"},
                {"status":"FAIL","id":"f","label":"format","note":"fmt","log":"l","flaky":true},
                {"status":"SKIP","id":"s","label":"skip"},
                {"status":"not here","id":"n","label":"absent"},
                {"status":7}
            ],"left":[{"id":"x","reason":"no toolchain"}]}},
            "sha": sha, "scope": "release-slides", "base": "v1.2.3", "subject": "slide subject", "logs": "logs/x",
            "seconds": 60, "finished": finished, "code": 1
        },
        {
            "check": {"result":{}},
            "sha": sha, "scope": "all", "base": null, "subject": "", "logs": null,
            "seconds": 0, "finished": finished, "code": 3
        },
        {
            "check": {"result":{"results":[{"status":"FAIL"},{"status":"SKIP"},{"status":"not here"}]}},
            "sha": sha, "scope": "all", "base": null, "subject": "", "logs": null,
            "seconds": 1, "finished": finished, "code": 0
        },
    ]);
    let expression = format!(
        r#"(async()=>{{
const src={helpers};
const url=URL.createObjectURL(new Blob([src],{{type:'text/javascript'}}));
const mod=await import(url);URL.revokeObjectURL(url);
const countOf=mod.countOf;
const build=(c)=>{{
  const Date=class{{static now(){{return c.seconds*1000}} toISOString(){{return c.finished}}}};
  const r={{...c.check, code:c.code}};
  const sha=c.sha, scope=c.scope, base=c.base, subject=c.subject, logs=c.logs, t0=0;
{assembly}
  return {{result, summary:mod.summaryLine(result)}};
}};
return {cases}.map(build);
}})()"#,
        helpers = serde_json::to_string(&helpers).unwrap(),
        assembly = assembly,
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
        let params = Params {
            sha: case["sha"].as_str().unwrap().to_owned(),
            scope: case["scope"].as_str().unwrap().to_owned(),
            base: case["base"].as_str().map(str::to_owned),
            subject: case["subject"].as_str().unwrap().to_owned(),
            seconds: case["seconds"].as_i64().unwrap(),
            finished: case["finished"].as_str().unwrap().to_owned(),
            logs: case["logs"].as_str().map(str::to_owned),
            code: case["code"].as_u64().unwrap(),
        };
        let receipt = assemble(&case["check"], &params).unwrap();
        let typed: crate::sweep_status::Receipt = serde_json::from_value(receipt.clone()).unwrap();
        let native = json!({
            "ok": receipt["ok"],
            "counts": receipt["counts"],
            "failures": receipt["failures"],
            "skipped": receipt["skipped"],
            "notHere": receipt["notHere"],
            "notRun": receipt["notRun"],
            "seconds": receipt["seconds"],
            "finished": receipt["finished"],
            "summary": crate::sweep_status::summary_line(Some(&typed), &params.sha),
        });
        for field in [
            "ok", "counts", "failures", "skipped", "notHere", "notRun", "seconds", "finished",
            "summary",
        ] {
            let original = if field == "summary" {
                expected[field].clone()
            } else {
                expected["result"][field].clone()
            };
            if native[field] != original {
                failures.push(format!(
                    "case {}/{}: native {} != original {}",
                    params.scope, field, native[field], original
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert_eq!(cases.as_array().unwrap().len(), 4);
}
