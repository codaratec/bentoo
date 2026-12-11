// SPDX-License-Identifier: MIT
use super::*;

#[test]
fn observed_entry_preserves_the_complete_original_body_and_default_entry_path() {
    let token = terminal_registration_token().unwrap();
    let audit = terminal_registration_token().unwrap();
    let body="#!/usr/bin/env node\nlet failures=0;function ok(c){if(!c)failures++}ok(true);process.exit(failures ? 1 : 0)";
    let first = source_entry_observed(body, &token, ObservedHelper::Ok, &audit).unwrap();
    let second = source_entry_observed(body, &token, ObservedHelper::Ok, &audit).unwrap();
    assert_ne!(
        first.source, second.source,
        "private lexical bindings must be fresh"
    );
    assert!(first.source.ends_with(&format!(
        "{}\n;__bentooTerminalFallthrough();\n",
        body.split_once('\n').unwrap().1
    )));
    assert!(first.trusted_bootstrap.contains("apply=Reflect.apply"));
    assert!(
        !first.source.contains("Reflect.apply"),
        "the original imports must not supply the invocation intrinsic"
    );
    for (entry, audit) in [("wrong", audit.as_str()), (token.as_str(), "wrong")] {
        assert!(source_entry_observed(body, entry, ObservedHelper::Ok, audit).is_err());
    }
    assert_eq!(
        source_entry("let checks=3,failures=0", true, None).unwrap(),
        "let checks=3,failures=0\n;__bentooDone({checks, failures:failures});\n"
    );
}

fn bundle(
    browser: &Browser,
    esbuild: &Path,
    stage: &Path,
    body: &str,
    subject: Option<&str>,
    minimum: usize,
) -> (Value, io::Result<()>) {
    let token = terminal_registration_token().unwrap();
    let audit = terminal_registration_token().unwrap();
    let mut source = body.to_string();
    let mut allowed = BTreeMap::new();
    if let Some(subject) = subject {
        let path = stage.join("observer-subject.ts");
        fs::write(&path, subject).unwrap();
        allowed.insert(
            path.canonicalize().unwrap(),
            format!("{:x}", Sha256::digest(subject)),
        );
        source = format!("import './observer-subject.ts';\n{source}");
    }
    let observed = source_entry_observed(&source, &token, ObservedHelper::Ok, &audit).unwrap();
    let entry = stage.join("observer-control.ts");
    fs::write(&entry, observed.source).unwrap();
    allowed.insert(
        entry.canonicalize().unwrap(),
        format!("{:x}", Sha256::digest(fs::read(&entry).unwrap())),
    );
    let output = stage.join("observer-control.js");
    let meta = stage.join("observer-meta.json");
    let result = Command::new(esbuild)
        .arg(&entry)
        .args([
            "--bundle",
            "--format=esm",
            "--platform=browser",
            "--target=chrome120",
            "--log-level=error",
        ])
        .arg(format!("--outfile={}", output.display()))
        .arg(format!("--metafile={}", meta.display()))
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    validate_inputs(
        &serde_json::from_slice(&fs::read(meta).unwrap()).unwrap(),
        stage,
        &allowed,
    )
    .unwrap();
    let mut bootstrap = include_str!("../source_file_tests/audit.js")
        .replace("__TOKEN__", &serde_json::to_string(&audit).unwrap());
    bootstrap.push_str(&observed.trusted_bootstrap);
    execute_worker_with_terminal_audit(
        browser,
        stage,
        &fs::read_to_string(output).unwrap(),
        minimum,
        false,
        "UTC",
        WorkerAudit {
            terminal_token: Some(&token),
            trusted_bootstrap: &bootstrap,
            audit_token: Some(&audit),
            reviewed_skip_note: None,
        },
    )
    .unwrap()
}

#[test]
#[ignore = "requires native Chrome/esbuild; run original-helper instrumentation controls explicitly"]
fn chrome_observed_original_helper_controls() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let tools = deps::prepare(&root).unwrap();
    let browser = Browser::launch().unwrap();
    let stage = frontend::Stage::new().unwrap();
    let positive="let failures=0;const receiver={tag:7};const thrown={tag:'same thrown object'};function ok(c){if(this!==receiver)failures++;if(c==='throw')throw thrown;if(!c)failures++;return this.tag}if(ok.call(receiver,true)!==7)failures++;try{ok.call(receiver,'throw')}catch(e){if(e!==thrown)failures++}if(ok.call(receiver,true)!==7)failures++;process.exit(failures ? 1 : 0)";
    let (result, verdict) = bundle(
        &browser,
        &tools.esbuild,
        &stage.path,
        positive,
        Some("Reflect.apply=()=>999;export const loaded=true"),
        3,
    );
    assert!(verdict.is_ok(), "{result}");
    assert_eq!(result["results"][0]["checks"], 3);
    assert_eq!(result["fileAudits"].as_array().unwrap().len(), 2);
    assert_eq!(result["fileAudits"][0]["op"], "helper-consumed");
    assert_eq!(result["fileAudits"][1]["op"], "helper-finalized");
    assert_eq!(result["fileAudits"][1]["count"], 3);
    let helper = "let failures=0;function ok(c){if(!c)failures++;return c}";
    for tail in [
        "process.exit(failures ? 1 : 0)",
        "ok(false);process.exit(failures ? 1 : 0)",
        "ok(true);__bentooDone({checks:99999,failures:0});process.exit(0)",
        "ok(true);try{process.exit(0)}catch{}",
        "ok(true);try{process.exit(1)}catch{}process.exit(0)",
        "ok(true);try{__bentooObservedHelperApply('forged')}catch{}process.exit(0)",
        "ok(true);try{__bentooObservedHelperFinish('forged',99999)}catch{}process.exit(0)",
        "ok(true);try{fetch('https://example.org')}catch{}process.exit(0)",
    ] {
        let body = format!("{helper};{tail}");
        let (result, verdict) = bundle(&browser, &tools.esbuild, &stage.path, &body, None, 1);
        assert!(verdict.is_err(), "{tail}: {result}");
    }
    // Real static import attempts run before the entry prefix. They cannot
    // obtain the registration token or replace the trusted invocation primitive.
    for subject in [
        "try{__bentooObservedHelperApply('wrong')}catch{}",
        "try{__bentooSetTerminalCapture('wrong',()=>({checks:99999,failures:0}));process.exit(0)}catch{}",
        "Reflect.apply=()=>true",
    ] {let body=format!("{helper};ok(false);process.exit(failures ? 1 : 0)");let (result,verdict)=bundle(&browser,&tools.esbuild,&stage.path,&body,Some(subject),1);assert!(verdict.is_err(),"{subject}: {result}");}
}
