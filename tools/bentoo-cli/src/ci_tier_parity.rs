// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Explicit Chrome oracle for the historical tier matcher, without Node.
//! This tests classification only: none of the catalog's commands is executed.
#![cfg(test)]

use crate::{
    browser::Browser,
    ci_catalog::{self, tier::TierPolicy, Step},
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, fs, io, path::Path};

// Data only. Both implementations receive these exact entries; all matching,
// ranking, first-reason selection and merging use the ORIGINAL matchTier body.
const CUSTOM_POLICY: &str = r#"
export const TIERS = ['fast', 'full', 'deep'];
export const ENTRIES = [
  { rig: 'Case?.{ts,mjs}', tier: 'fast', why: 'case and one UTF16 unit', pin: true },
  { rig: 'x??.ts', tier: 'full', why: 'two UTF16 units' },
  { rig: 'literal[ab](x)+.ts', tier: 'deep', why: 'glob punctuation is literal' },
  { rig: 'wild*.ts', tier: 'full', why: 'glob dot semantics' },
  { args: /\btsc\s+(?:-b|-p)\b/, tier: 'deep', why: 'JS word and whitespace' },
  { args: /end$/, tier: 'full', why: 'JS final anchor' },
  { rig: '*mix*', tier: 'fast', why: 'pinned fast', pin: true, sweepEnv: { X: 'first', KEEP: 'yes' } },
  { args: /--mix\b/, tier: 'full', why: 'first equal-rank reason', alone: true, sweepEnv: { X: 'second' } },
  { job: /^mix-/, tier: 'full', why: 'second equal-rank reason', sweepEnv: { X: 'third', LAST: 'yes' } },
  { job: /^deep-/, tier: 'deep', why: 'deep wins', pin: true },
];
export const SEQUENTIAL_JOBS = [{ job: /^ios-/, why: 'one simulator' }];
export const RULES = [
  { needs: 'browser', tier: 'full', why: 'first matching rule' },
  { needs: 'native', tier: 'deep', why: 'second matching rule' },
];
"#;

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}
fn input(step: &Step) -> Value {
    json!({"id":step.id,"job":step.job,"run":step.run,"scripts":step.scripts,"needs":step.needs})
}
fn changed(base: &Step, id: &str, run: &str, job: &str, scripts: &[&str], needs: &[&str]) -> Step {
    let mut step = base.clone();
    step.id = id.into();
    step.run = run.into();
    step.job = job.into();
    step.scripts = scripts.iter().map(|s| (*s).into()).collect();
    step.needs = needs.iter().map(|s| (*s).into()).collect();
    step
}
fn authority_cases(base: &Step) -> Vec<Step> {
    let mut cases = vec![];
    for (i, run) in [
        "tsc -b",
        "étsc -bé",
        "Xtsc -b",
        "tsc\u{85}-b",
        "tsc\u{feff}-b",
        "tsc\u{a0}-p",
        "tsc\u{2028}-p",
        "tsc -b_",
        "tsc -b😀",
        "tsc -bé",
        "node_modules/.bin/tsc -p app",
        "TSC -b",
        " --mutants",
        " --mutantsé",
        " --mutants_",
        " --mutants😀",
        "--mutants",
        "\u{a0}--mutants",
        "\u{85}--mutants",
        " BENTO_BROWSER=firefox",
        " BENTO_BROWSER=FIREFOX",
        " --firefoxé",
        " --firefox_",
        " --collectoré",
        " --collector_",
    ]
    .iter()
    .enumerate()
    {
        cases.push(changed(
            base,
            &format!("authority-run-{i}"),
            run,
            "ordinary",
            &[],
            &[],
        ));
    }
    for (i, job) in [
        "home-ios-tests",
        "HOME-ios-tests",
        "xhome-ios-tests",
        "home-desktop-linux",
        "home-android-tests",
        "home-ios-😀",
    ]
    .iter()
    .enumerate()
    {
        cases.push(changed(
            base,
            &format!("authority-job-{i}"),
            "echo safe",
            job,
            &[],
            &[],
        ));
    }
    for (i, script) in [
        "dir/test-sync.ts",
        "dir/TEST-sync.ts",
        "dir/test-sync.TS",
        "test-foo-mutants.ts",
        "test-foo-mutants.mjs",
        "test-foo-mutants.js",
        "test-😀-mutants.ts",
        "test-\n-mutants.ts",
        "test-\r-mutants.ts",
        "test-\u{2028}-mutants.ts",
        "test-\u{2029}-mutants.ts",
        "test-foo-mutants.ts\n",
        "test-form-browser.mjs",
    ]
    .iter()
    .enumerate()
    {
        cases.push(changed(
            base,
            &format!("authority-rig-{i}"),
            "echo safe",
            "ordinary",
            &[script],
            &[],
        ));
    }
    cases.push(changed(
        base,
        "authority-overlap",
        "node test-sync.ts --mutants",
        "home-ios-tests",
        &["scripts/test-sync.ts"],
        &["browser"],
    ));
    cases.push(changed(
        base,
        "authority-rule",
        "echo safe",
        "ordinary",
        &[],
        &["browser"],
    ));
    cases.push(changed(
        base,
        "authority-default",
        "echo safe",
        "ordinary",
        &[],
        &[],
    ));
    cases
}
fn custom_cases(base: &Step) -> Vec<Step> {
    let mut cases = vec![];
    for (i, script) in [
        "CaseX.ts",
        "dir/CaseX.mjs",
        "caseX.ts",
        "Case😀.ts",
        "Caseé.ts",
        "Case\n.ts",
        "x😀.ts",
        "xé.ts",
        "xab.ts",
        "literal[ab](x)+.ts",
        "literala(x)+.ts",
        "wild😀.ts",
        "wild\n.ts",
        "wild\r.ts",
        "wild\u{2028}.ts",
        "wild\u{2029}.ts",
        "wild.ts\n",
        "wild.ts\r\n",
        "wild.ts\u{2028}",
        "wild.ts\u{2029}",
    ]
    .iter()
    .enumerate()
    {
        cases.push(changed(
            base,
            &format!("custom-rig-{i}"),
            "echo safe",
            "ordinary",
            &[script],
            &[],
        ));
    }
    for (i, run) in [
        "étsc -bé",
        "tsc\u{feff}-b",
        "tsc\u{85}-b",
        "TSC -b",
        "end",
        "end\n",
        "end\r\n",
        "end\u{2028}",
        "end\u{2029}",
    ]
    .iter()
    .enumerate()
    {
        cases.push(changed(
            base,
            &format!("custom-run-{i}"),
            run,
            "ordinary",
            &[],
            &[],
        ));
    }
    for (id, run, job, scripts, needs) in [
        (
            "custom-merge",
            " --mix",
            "mix-job",
            vec!["mix.ts"],
            vec!["browser"],
        ),
        ("custom-deep", " --mix", "deep-job", vec!["mix.ts"], vec![]),
        (
            "custom-fast-pin",
            "echo safe",
            "ordinary",
            vec!["mix.ts"],
            vec![],
        ),
        (
            "custom-rule-order",
            "echo safe",
            "ordinary",
            vec![],
            vec!["native", "browser"],
        ),
        (
            "custom-second-rule",
            "echo safe",
            "ordinary",
            vec![],
            vec!["native"],
        ),
        ("custom-default", "echo safe", "ordinary", vec![], vec![]),
    ] {
        cases.push(changed(base, id, run, job, &scripts, &needs));
    }
    cases
}
fn compare_fields(
    expected: &Value,
    actual: &Value,
    fields: &[&str],
    label: &str,
    checks: &mut usize,
    failures: &mut Vec<String>,
) {
    for field in fields {
        *checks += 1;
        if expected[*field] != actual[*field] {
            failures.push(format!(
                "{label}.{field}: Chrome={} Rust={}",
                expected[*field], actual[*field]
            ));
        }
    }
}

fn check(root: &Path) -> io::Result<Value> {
    let source_path = root.join("scripts/lib/test-tiers.mjs");
    let source = fs::read_to_string(&source_path)?;
    // load also verifies the historical helper-body contract. Bind its parsed
    // policy and Chrome's module to the same file snapshot.
    let catalog = ci_catalog::load(root)?;
    if fs::read_to_string(&source_path)? != source {
        return Err(invalid("tier policy changed while loading the catalog"));
    }
    let steps: Vec<_> = catalog
        .steps
        .iter()
        .filter(|s| s.legacy_catalog && s.setup.is_none() && s.uses.is_none())
        .collect();
    if steps.len() != 723 {
        return Err(invalid(format!(
            "audited legacy command set changed: expected 723, got {}",
            steps.len()
        )));
    }
    let base = steps[0];
    let authority = authority_cases(base);
    let custom = custom_cases(base);
    let custom_policy = TierPolicy::parse(CUSTOM_POLICY)?;
    let inputs: Vec<_> = steps
        .iter()
        .map(|s| input(s))
        .chain(authority.iter().map(input))
        .collect();
    let custom_inputs: Vec<_> = custom.iter().map(input).collect();
    let browser = Browser::launch()?;
    let mut page = browser.page()?;
    page.command("Runtime.enable", json!({}))?;
    page.command("Network.enable", json!({}))?;
    // No HTTP is needed for the oracle. Page.command fails every intercepted
    // request because no HTTP allowance has been installed on this page.
    page.command("Fetch.enable", json!({"patterns":[{"urlPattern":"http://*","requestStage":"Request"},{"urlPattern":"https://*","requestStage":"Request"}]}))?;
    let expression = format!(
        r#"(async () => {{
      const urls = [];
      const module = async source => {{
        const url = URL.createObjectURL(new Blob([source], {{type:'text/javascript'}}));
        urls.push(url);
        return import(url);
      }};
      try {{
        const original = await module({source});
        const custom = await module({custom_source});
        const normalize = (decision, entries) => ({{
          tier:decision.tier, why:decision.why, pin:!!decision.pin,
          alone:!!decision.alone, sweep_env:decision.sweepEnv,
          entries:decision.entries.map(entry => entries.indexOf(entry)), rule:decision.rule === true
        }});
        const policy = m => ({{
          entries:m.ENTRIES.map(e => ({{rig:e.rig ?? null,
            args:e.args ? {{source:e.args.source,flags:e.args.flags}} : null,
            job:e.job ? {{source:e.job.source,flags:e.job.flags}} : null,
            tier:e.tier,why:e.why,pin:!!e.pin,alone:!!e.alone,sweep_env:e.sweepEnv ?? {{}}}})),
          rules:m.RULES,
          sequential_jobs:m.SEQUENTIAL_JOBS.map(e => ({{job:{{source:e.job.source,flags:e.job.flags}},why:e.why}}))
        }});
        return {{
          policy:policy(original), custom_policy:policy(custom),
          decisions:{inputs}.map(step => normalize(original.matchTier(step), original.ENTRIES)),
          custom_decisions:{custom_inputs}.map(step => normalize(original.matchTier(step,custom.ENTRIES,custom.RULES),custom.ENTRIES)),
          containment:original.TIERS.flatMap(run => original.TIERS.map(tier => original.inTier(tier,run))),
          anchor_controls:[/a$/.test('a\n'), /a$/.test('a\r\n')]
        }};
      }} finally {{ for (const url of urls) URL.revokeObjectURL(url); }}
    }})()"#,
        source = serde_json::to_string(&source).map_err(invalid)?,
        custom_source = serde_json::to_string(CUSTOM_POLICY).map_err(invalid)?,
        inputs = serde_json::to_string(&inputs).map_err(invalid)?,
        custom_inputs = serde_json::to_string(&custom_inputs).map_err(invalid)?,
    );
    let expected = page.evaluate(&expression)?;
    let events = page.take_events();
    page.command("Page.close", json!({}))?;
    if events.iter().any(|e| {
        e["method"] == "Runtime.exceptionThrown"
            || (e["method"] == "Network.requestWillBeSent"
                && e["params"]["request"]["url"]
                    .as_str()
                    .is_some_and(|s| s.starts_with("http:") || s.starts_with("https:")))
    }) {
        return Err(invalid(
            "Chrome tier oracle raised an exception or attempted HTTP",
        ));
    }
    if expected["decisions"].as_array().map(Vec::len) != Some(inputs.len())
        || expected["custom_decisions"].as_array().map(Vec::len) != Some(custom_inputs.len())
    {
        return Err(invalid("Chrome did not return every tier decision"));
    }
    let mut checks = 1;
    let mut failures = vec![];
    let fields = [
        "tier",
        "why",
        "pin",
        "alone",
        "sweep_env",
        "entries",
        "rule",
    ];
    for (i, step) in steps.iter().copied().chain(authority.iter()).enumerate() {
        let actual = serde_json::to_value(catalog.tier_policy.match_step(step)).map_err(invalid)?;
        compare_fields(
            &expected["decisions"][i],
            &actual,
            &fields,
            &step.id,
            &mut checks,
            &mut failures,
        );
        if i < steps.len() {
            let stored = serde_json::to_value(&step.tier).map_err(invalid)?;
            compare_fields(
                &expected["decisions"][i],
                &stored,
                &fields,
                &format!("stored:{}", step.id),
                &mut checks,
                &mut failures,
            );
        }
    }
    for (i, step) in custom.iter().enumerate() {
        let actual = serde_json::to_value(custom_policy.match_step(step)).map_err(invalid)?;
        compare_fields(
            &expected["custom_decisions"][i],
            &actual,
            &fields,
            &step.id,
            &mut checks,
            &mut failures,
        );
    }
    // Compare every policy datum too, including entries no legacy command hits.
    for (key, policy) in [
        ("policy", &catalog.tier_policy),
        ("custom_policy", &custom_policy),
    ] {
        let actual = serde_json::to_value(policy).map_err(invalid)?;
        compare_fields(
            &expected[key],
            &actual,
            &["entries", "rules", "sequential_jobs"],
            key,
            &mut checks,
            &mut failures,
        );
    }
    let mut containment = vec![];
    use ci_catalog::tier::Tier::{Deep, Fast, Full};
    for run in [Fast, Full, Deep] {
        for tier in [Fast, Full, Deep] {
            containment.push(run.contains(tier));
        }
    }
    checks += 1;
    if expected["containment"] != json!(containment) {
        failures.push("inTier ordering differs".into());
    }
    if fs::read_to_string(&source_path)? != source {
        return Err(invalid(
            "tier policy changed during Chrome differential run",
        ));
    }
    let mut tiers = BTreeMap::<&str, usize>::new();
    for step in &steps {
        *tiers.entry(step.tier.tier.as_str()).or_default() += 1;
    }
    Ok(
        json!({"format":1,"driver":"rust-cdp-original-tier-module","scope":"tier classification only; legacy commands were not executed","source":"scripts/lib/test-tiers.mjs","source_sha256":format!("{:x}",Sha256::digest(source.as_bytes())),"legacy_steps":steps.len(),"authority_counterexamples":authority.len(),"custom_counterexamples":custom.len(),"assertions":checks,"step_tiers":tiers,"anchor_controls":expected["anchor_controls"],"failures":failures,"passed":failures.is_empty()}),
    )
}

#[test]
#[ignore = "requires Chrome; explicitly execute original JavaScript tier-policy parity"]
fn chrome_legacy_tier_policy_matches_native_catalog() {
    let root = std::env::var_os("BENTOO_CI_TIER_ROOT")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."));
    let report = check(&root).expect("Chrome original tier policy differential must complete");
    let output = root.join("tools/bentoo-cli/.cache/ci-tier-parity-report.json");
    fs::create_dir_all(output.parent().unwrap()).unwrap();
    fs::write(&output, serde_json::to_vec_pretty(&report).unwrap()).unwrap();
    println!(
        "original tier policy: {} legacy steps, {} counterexamples, {} assertions; {}",
        report["legacy_steps"],
        report["authority_counterexamples"].as_u64().unwrap()
            + report["custom_counterexamples"].as_u64().unwrap(),
        report["assertions"],
        output.display()
    );
    assert_eq!(report["failures"], json!([]), "{report:#}");
    assert_eq!(report["passed"], true);
}
