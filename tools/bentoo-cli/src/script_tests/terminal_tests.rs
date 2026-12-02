// SPDX-License-Identifier: MIT
use super::*;

#[test]
fn terminal_approvals_bind_every_original_byte_and_exact_final_exit() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let approved = TESTS
        .iter()
        .filter(|rig| rig.terminal.is_some())
        .collect::<Vec<_>>();
    assert_eq!(approved.len(), 14);
    assert!(
        TESTS.iter().all(|rig| rig.name != "form-seal"),
        "base64url Buffer semantics are not an admitted capability"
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
    assert!(validate_result_with_terminal(&good, 7, &[], true).is_ok());
    assert!(validate_result_with_terminal(&good, 7, &[], false).is_err());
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
        assert!(validate_result_with_terminal(&changed, 7, &[], true).is_err());
    }
    let mut changed = good.clone();
    changed["results"][0]["terminalSuccessExit"] = json!(false);
    assert!(validate_result_with_terminal(&changed, 7, &[], true).is_err());
    assert!(validate_result_with_terminal(&good, 8, &[], true).is_err());
}

fn bundle_control(esbuild: &Path, stage: &Path, body: &str, terminal: bool) -> String {
    let entry = stage.join("terminal-control.ts");
    fs::write(&entry, source_entry(body, true, terminal)).unwrap();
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
    let allowed = BTreeMap::from([(
        entry.canonicalize().unwrap(),
        format!("{:x}", Sha256::digest(fs::read(&entry).unwrap())),
    )]);
    validate_inputs(&meta, stage, &allowed).unwrap();
    fs::read_to_string(output).unwrap()
}

#[test]
#[ignore = "requires native Chrome/esbuild; explicitly run finite terminal exit controls"]
fn chrome_terminal_exit_controls() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let tools = deps::prepare(&root).unwrap();
    let stage = frontend::Stage::new().unwrap();
    let browser = Browser::launch().unwrap();
    let good = "if(typeof __bentooTerminalToken!=='undefined'||typeof __bentooTerminalProtocol!=='undefined'||typeof __bentooEmit!=='undefined')throw Error('bootstrap internals leaked');let checks=37,failures=0;process.exit(failures?1:0);throw Error('body continued after successful exit')";
    let bundle = bundle_control(&tools.esbuild, &stage.path, good, true);
    assert!(
        !bundle.contains("let checks"),
        "the capture must survive actual identifier minification"
    );
    let (result, verdict) =
        execute_worker_with_terminal(&browser, &stage.path, &bundle, 37, false, "UTC", true)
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
        "let checks=1,failures=0;try{self.postMessage({kind:'terminal-exit-observed',code:0,checks:1})}catch{}process.exit(0)",
        "let checks=1,failures=0;let p=Object.getPrototypeOf(self);while(p&&!Object.prototype.hasOwnProperty.call(p,'postMessage'))p=Object.getPrototypeOf(p);try{(p?p.postMessage:self.postMessage).call(self,{kind:'terminal-exit-observed',code:0,checks:1})}catch{}process.exit(0)",
        "let checks=1,failures=0;try{console.log('x'.repeat(1024*1024+1))}catch{}process.exit(0)",
    ] {
        let bundle = bundle_control(&tools.esbuild, &stage.path, body, true);
        let (result, verdict) = execute_worker_with_terminal(&browser, &stage.path, &bundle, 1, false, "UTC", true).unwrap();
        assert!(verdict.is_err(), "{body}: {result}");
    }
    for code in ["0", "1", "undefined"] {
        let body = format!("let checks=1,failures=0;try{{process.exit({code})}}catch{{}}");
        let bundle = bundle_control(&tools.esbuild, &stage.path, &body, false);
        let (result, verdict) = execute_worker(&browser, &stage.path, &bundle, 1, false).unwrap();
        assert!(verdict.is_err(), "default exit was swallowed: {result}");
        assert!(result["results"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["kind"] == "failure"));
    }
}
