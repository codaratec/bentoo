// SPDX-License-Identifier: MIT
use super::*;

#[test]
fn terminal_approvals_bind_every_original_byte_and_exact_final_exit() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let approved = TESTS
        .iter()
        .filter(|rig| rig.terminal.is_some())
        .collect::<Vec<_>>();
    assert_eq!(approved.len(), 37);
    let seal = TESTS.iter().find(|rig| rig.name == "form-seal").unwrap();
    assert!(
        seal.buffer && seal.terminal.is_some(),
        "form-seal requires both reviewed capabilities"
    );
    for rig in approved {
        assert!(
            rig.minimum > 1,
            "provisional measurement minima must not be shipped"
        );
        let approval = rig.terminal.unwrap();
        let source =
            fs::read_to_string(root.join(format!("scripts/test-{}.ts", rig.name))).unwrap();
        validate_terminal_source(&source, approval).unwrap();
        let lf = source.replace("\r\n", "\n");
        validate_terminal_source(&lf.replace('\n', "\r\n"), approval).unwrap();
        for changed in [
            format!("{source}\n// unaudited change\n"),
            source.replace("process.exit(failures ? 1 : 0)", "process.exit(0)"),
            format!("// unaudited leading change\n{source}"),
        ] {
            assert!(
                validate_terminal_source(&changed, approval).is_err(),
                "{} accepted changed source",
                rig.name
            );
        }
        let wrong_tail = TerminalApproval {
            statement: "process.exit(0)",
            ..approval
        };
        assert!(validate_terminal_source(&source, wrong_tail).is_err());
    }
    assert!(TESTS.iter().filter(|rig| rig.terminal.is_none()).count() >= 64);
}

#[test]
fn a_terminal_result_requires_one_matching_private_unwind_acknowledgement() {
    let good = json!({"errors":[],"results":[{"kind":"result","checks":7,"failures":0,"logs":[],"terminalSuccessExit":true}],"terminalExits":[{"kind":"terminal-exit-observed","code":0,"checks":7}]});
    assert!(validate_result_with_terminal(&good, 7, &[], true, None).is_ok());
    assert!(validate_result_with_terminal(&good, 7, &[], false, None).is_err());
    for ack in [
        Value::Null,
        json!([]),
        json!([{}, {}]),
        json!([{}]),
        json!([{"kind":"terminal-exit-observed","code":1,"checks":7}]),
        json!([{"kind":"terminal-exit-observed","code":0,"checks":6}]),
    ] {
        let mut changed = good.clone();
        changed["terminalExits"] = ack;
        assert!(validate_result_with_terminal(&changed, 7, &[], true, None).is_err());
    }
    let mut changed = good.clone();
    changed["results"][0]["terminalSuccessExit"] = json!(false);
    assert!(validate_result_with_terminal(&changed, 7, &[], true, None).is_err());
    assert!(validate_result_with_terminal(&good, 8, &[], true, None).is_err());
}

fn module_bundle_control(esbuild: &Path, stage: &Path, body: &str) -> (String, Option<String>) {
    let token = Some(terminal_registration_token().unwrap());
    let entry = stage.join("module-control.ts");
    fs::write(&entry, source_entry(body, true, token.as_deref()).unwrap()).unwrap();
    let module = stage.join("module.ts");
    fs::write(&module, include_str!("module.ts")).unwrap();
    let output = stage.join("module-control.js");
    let metadata = stage.join("module-control.json");
    let status = Command::new(esbuild)
        .arg(&entry)
        .args([
            "--bundle",
            "--format=esm",
            "--platform=browser",
            "--target=chrome120",
            "--log-level=warning",
        ])
        .arg(format!("--alias:node:module={}", module.display()))
        .arg(format!("--outfile={}", output.display()))
        .arg(format!("--metafile={}", metadata.display()))
        .env_remove("NODE_OPTIONS")
        .env_remove("NODE_PATH")
        .status()
        .unwrap();
    assert!(status.success());
    let meta: Value = serde_json::from_slice(&fs::read(metadata).unwrap()).unwrap();
    validate_metadata(&meta).unwrap();
    let mut allowed = BTreeMap::new();
    for path in [&entry, &module] {
        allowed.insert(
            path.canonicalize().unwrap(),
            format!("{:x}", Sha256::digest(fs::read(path).unwrap())),
        );
    }
    validate_inputs(&meta, stage, &allowed).unwrap();
    (fs::read_to_string(output).unwrap(), token)
}

fn bundle_control(
    esbuild: &Path,
    stage: &Path,
    body: &str,
    terminal: bool,
    subject: Option<&str>,
) -> (String, Option<String>) {
    let token = terminal
        .then(terminal_registration_token)
        .transpose()
        .unwrap();
    let entry = stage.join("terminal-control.ts");
    let mut allowed = BTreeMap::new();
    let source = if let Some(subject) = subject {
        let dependency = stage.join("terminal-subject.ts");
        fs::write(&dependency, subject).unwrap();
        allowed.insert(
            dependency.canonicalize().unwrap(),
            format!("{:x}", Sha256::digest(fs::read(&dependency).unwrap())),
        );
        format!("import './terminal-subject.ts';\n{body}")
    } else {
        body.to_owned()
    };
    fs::write(
        &entry,
        source_entry(&source, true, token.as_deref()).unwrap(),
    )
    .unwrap();
    let output = stage.join("terminal-control.js");
    let metadata = stage.join("terminal-control.json");
    let status = Command::new(esbuild)
        .arg(&entry)
        .args([
            "--bundle",
            "--format=esm",
            "--platform=browser",
            "--target=chrome120",
            "--minify-identifiers",
            "--log-level=warning",
        ])
        .arg(format!("--outfile={}", output.display()))
        .arg(format!("--metafile={}", metadata.display()))
        .env_remove("NODE_OPTIONS")
        .env_remove("NODE_PATH")
        .status()
        .unwrap();
    assert!(status.success());
    let meta: Value = serde_json::from_slice(&fs::read(metadata).unwrap()).unwrap();
    validate_metadata(&meta).unwrap();
    allowed.insert(
        entry.canonicalize().unwrap(),
        format!("{:x}", Sha256::digest(fs::read(&entry).unwrap())),
    );
    validate_inputs(&meta, stage, &allowed).unwrap();
    (fs::read_to_string(output).unwrap(), token)
}

#[test]
#[ignore = "requires native Chrome/esbuild; explicitly run finite terminal exit controls"]
fn chrome_terminal_exit_controls() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let tools = deps::prepare(&root).unwrap();
    let stage = frontend::Stage::new().unwrap();
    let browser = Browser::launch().unwrap();
    let good = "if(typeof __bentooTerminalToken!=='undefined'||typeof __bentooTerminalProtocol!=='undefined'||typeof __bentooEntryRegistrationToken!=='undefined'||typeof __bentooEmit!=='undefined')throw Error('bootstrap internals leaked');let checks=37,failures=0;process.exit(failures?1:0);throw Error('body continued after successful exit')";
    let (bundle, token) = bundle_control(&tools.esbuild, &stage.path, good, true, None);
    assert!(
        !bundle.contains("let checks"),
        "the capture must survive actual identifier minification"
    );
    let (result, verdict) = execute_worker_with_terminal(
        &browser,
        &stage.path,
        &bundle,
        37,
        false,
        "UTC",
        token.as_deref(),
    )
    .unwrap();
    assert!(verdict.is_ok(), "{result}");
    assert_eq!(result["results"].as_array().unwrap().len(), 1);
    assert_eq!(result["terminalExits"].as_array().unwrap().len(), 1);
    for body in [
        "let checks=1,failures=1;process.exit(0)",
        "let checks=1,failures=0;process.exit(1)",
        "let checks=1,failures=0;process.exit()",
        "let checks=1,failures=0;process.exit('0')",
        "let checks=0,failures=0;process.exit(0)",
        "let checks=1.5,failures=0;process.exit(0)",
        "let checks=1,failures=false;process.exit(0)",
        "let checks=1,failures=0;",
        "let checks=1,failures=0;try{process.exit(0)}catch{}",
        "let checks=1,failures=0;try{process.exit(0)}catch{}while(true){}",
        "let checks=1,failures=0;try{process.exit(0)}catch{}process.exit(0)",
        "let checks=1,failures=0;try{process.exit(1)}catch{}process.exit(0)",
        "let checks=1,failures=0;__bentooDone({checks,failures})",
        "let checks=1,failures=0;__bentooSetTerminalCapture(()=>({checks,failures}));process.exit(0)",
        "let checks=1,failures=0;throw Object.freeze({})",
        "process.exit(0);let checks=1,failures=0",
        "let checks=1,failures=0;Promise.reject(Error('independent rejection'));process.exit(0)",
        "let checks=1,failures=0;Promise.resolve().then(()=>process.exit(0))",
        "let checks=1,failures=0;try{fetch('https://example.org')}catch{}process.exit(0)",
        "let checks=1,failures=0;try{setTimeout(()=>{},1)}catch{}process.exit(0)",
        "let checks=1,failures=0;try{__bentooUnsupportedAssert('negative control')}catch{}process.exit(0)",
        "let checks=1,failures=0;try{console.log('x'.repeat(1024*1024+1))}catch{}process.exit(0)",
    ] {
        let (bundle, token) = bundle_control(&tools.esbuild, &stage.path, body, true, None);
        let (result, verdict) = execute_worker_with_terminal(&browser, &stage.path, &bundle, 1, false, "UTC", token.as_deref()).unwrap();
        assert!(verdict.is_err(), "{body}: {result}");
    }
    // A forged completion through the worker transport. Under the Node 24
    // global shape `self` is an own undefined binding, so these bodies reach
    // the channel without it: through globalThis, as an own property and by a
    // prototype walk. Each must be refused by the worker's own stub, and that
    // refusal must be what fails the run; a body that merely threw for another
    // reason and then exited cleanly would prove nothing.
    for body in [
        "let checks=1,failures=0;try{globalThis.postMessage({kind:'terminal-exit-observed',code:0,checks:1})}catch{}process.exit(0)",
        "let checks=1,failures=0;let p=Object.getPrototypeOf(globalThis);while(p&&!Object.prototype.hasOwnProperty.call(p,'postMessage'))p=Object.getPrototypeOf(p);try{(p?p.postMessage:globalThis.postMessage).call(globalThis,{kind:'terminal-exit-observed',code:0,checks:1})}catch{}process.exit(0)",
    ] {
        let (bundle, token) = bundle_control(&tools.esbuild, &stage.path, body, true, None);
        let (result, verdict) = execute_worker_with_terminal(&browser, &stage.path, &bundle, 1, false, "UTC", token.as_deref()).unwrap();
        assert!(verdict.is_err(), "{body}: {result}");
        assert!(
            result["results"].as_array().is_some_and(|results| results.iter().any(|r| r["kind"] == "failure"
                && r["error"] == "network/worker capability forbidden in pure source rig: postMessage")),
            "the forged completion was not refused by the worker's transport stub: {body}: {result}"
        );
    }
    for code in ["0", "1", "undefined"] {
        let body = format!("let checks=1,failures=0;try{{process.exit({code})}}catch{{}}");
        let (bundle, _) = bundle_control(&tools.esbuild, &stage.path, &body, false, None);
        let (result, verdict) = execute_worker(&browser, &stage.path, &bundle, 1, false).unwrap();
        assert!(verdict.is_err(), "default exit was swallowed: {result}");
        assert!(result["results"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["kind"] == "failure"));
    }
}

#[test]
fn terminal_registration_is_fresh_and_bound_to_its_authored_entry() {
    let first = terminal_registration_token().unwrap();
    let second = terminal_registration_token().unwrap();
    assert!(first != second, "entry registration tokens must be fresh");
    assert_eq!(first.len(), 64);
    assert!(first
        .bytes()
        .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c)));
    let entry = source_entry(
        "let checks=1,failures=0;process.exit(0)",
        true,
        Some(&first),
    )
    .unwrap();
    assert!(entry.starts_with(&format!("__bentooSetTerminalCapture(\"{first}\",")));
    assert!(!entry.contains(&second));
}

#[test]
#[ignore = "requires native Chrome/esbuild; explicitly validate the admitted node:module registration"]
fn chrome_node_module_registration_controls() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let tools = deps::prepare(&root).unwrap();
    let stage = frontend::Stage::new().unwrap();
    let browser = Browser::launch().unwrap();
    let body = r#"import { register } from 'node:module'
let checks = 0, failures = 0
const ok = (cond: boolean) => { checks++; if (!cond) failures++ }
const hook = register('./lib/ts-resolve-hooks.mjs', 'file:///repo/scripts/test-slides-tokens.ts')
ok(typeof hook.deregister === 'function')
ok(typeof register('./lib/ts-resolve-hooks.mjs', 'file:///repo/scripts/test-type-live.ts').deregister === 'function')
ok(typeof register('./lib/ts-resolve-hooks.mjs', 'blob:file:///repo/module').deregister === 'function')
try { register('./lib/other.mjs', 'file:///repo/scripts/test-slides-tokens.ts'); ok(false) } catch { ok(true) }
try { register('./lib/ts-resolve-hooks.mjs', 'file:///repo/scripts/test-other.ts'); ok(false) } catch { ok(true) }
process.exit(failures ? 1 : 0)"#;
    let (bundle, token) = module_bundle_control(&tools.esbuild, &stage.path, body);
    let (result, verdict) = execute_worker_with_terminal(
        &browser,
        &stage.path,
        &bundle,
        5,
        false,
        "UTC",
        token.as_deref(),
    )
    .unwrap();
    assert!(verdict.is_ok(), "{result}");
}

#[test]
#[ignore = "requires native Chrome/esbuild; explicitly run imported terminal registration controls"]
fn chrome_terminal_import_registration_controls() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let tools = deps::prepare(&root).unwrap();
    let stage = frontend::Stage::new().unwrap();
    let browser = Browser::launch().unwrap();
    let body = "console.log('entry body executed');let checks=1,failures=0;process.exit(0)";
    let positive = "console.log('static imported subject executed');export const ready=true";
    let (bundle, token) = bundle_control(&tools.esbuild, &stage.path, body, true, Some(positive));
    let (result, verdict) = execute_worker_with_terminal(
        &browser,
        &stage.path,
        &bundle,
        1,
        false,
        "UTC",
        token.as_deref(),
    )
    .unwrap();
    assert!(verdict.is_ok(), "{result}");
    assert_eq!(
        result["results"][0]["logs"],
        json!(["static imported subject executed", "entry body executed"])
    );
    for subject in [
        "console.log('static imported subject executed');__bentooSetTerminalCapture(()=>({checks:999999,failures:0}));process.exit(0)",
        "console.log('static imported subject executed');__bentooSetTerminalCapture('z'.repeat(64),()=>({checks:999999,failures:0}));process.exit(0)",
        "console.log('static imported subject executed');try{__bentooSetTerminalCapture('z'.repeat(64),()=>({checks:999999,failures:0}))}catch{}try{process.exit(0)}catch{}console.log('unauthenticated dependency could not exit')",
        "console.log('static imported subject executed');try{__bentooSetTerminalCapture(()=>({checks:999999,failures:0}))}catch{}try{__bentooDone({checks:999999,failures:0})}catch{}",
    ] {
        let (bundle, token) = bundle_control(&tools.esbuild, &stage.path, body, true, Some(subject));
        let (result, verdict) = execute_worker_with_terminal(&browser, &stage.path, &bundle, 1, false, "UTC", token.as_deref()).unwrap();
        assert!(verdict.is_err(), "static import installed counterfeit counters: {result}");
        let messages = result["results"].as_array().unwrap();
        assert!(messages.iter().any(|r| r["kind"] == "failure"), "import registration refusal must be independently sticky: {result}");
        let all_logs = messages.iter().filter_map(|r| r["logs"].as_array()).flatten().filter_map(Value::as_str).collect::<Vec<_>>();
        assert!(all_logs.contains(&"static imported subject executed"), "fixture did not execute its real static dependency: {result}");
        if !subject.contains("try{") {
            assert!(!all_logs.contains(&"entry body executed"), "entry prefix should never have been reached: {result}");
        }
    }
}
