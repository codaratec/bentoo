// SPDX-License-Identifier: MIT
//! The entire original generators execute without a Node runtime. Before their
//! process-version guard is supplied, actual browser General_Category regexes
//! must agree with every code point in the separately parsed official data.
use super::*;
use serde_json::json;
use std::process::Command;
fn original(root: &Path, stage: &Path, exe: &Path, kind: &str) -> String {
    let (name, pin) = if kind == "kernel" {
        (KERNEL_SOURCE, KERNEL_PIN)
    } else {
        (DESKTOP_SOURCE, DESKTOP_PIN)
    };
    let mut inputs = crate::home_signing::InputSnapshot::new();
    let raw = inputs.text(&path(root, name), 128 << 10).unwrap();
    assert_eq!(hash(raw.replace("\r\n", "\n")), pin);
    let entry = stage.join(if kind == "kernel" {
        "original.ts"
    } else {
        "original.mjs"
    });
    fs::write(&entry, raw).unwrap();
    let inject = stage.join("inject.mjs");
    fs::write(
        &inject,
        "export const process=globalThis.__displayOracle.process;",
    )
    .unwrap();
    let modules = [
        ("fs", "readFileSync,writeFileSync"),
        ("path", "join,dirname"),
        ("url", "fileURLToPath"),
    ];
    let output = stage.join("original-bundle.mjs");
    let mut cmd = Command::new(exe);
    cmd.arg(entry).args([
        "--bundle",
        "--format=esm",
        "--platform=browser",
        "--target=chrome120",
        "--log-level=error",
    ]);
    for (name, exports) in modules {
        let shim = stage.join(format!("node-{name}.mjs"));
        fs::write(
            &shim,
            format!("export const {{{exports}}}=globalThis.__displayOracle;"),
        )
        .unwrap();
        cmd.arg(format!("--alias:node:{name}={}", shim.display()));
    }
    cmd.arg(format!("--inject:{}", inject.display()))
        .arg(format!(
            "--define:import.meta.url={}",
            serde_json::to_string(&format!("file:///repo/{name}")).unwrap()
        ))
        .arg(format!("--outfile={}", output.display()));
    let result = cmd
        .env_remove("NODE_OPTIONS")
        .env_remove("NODE_PATH")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(result.stderr.is_empty());
    inputs.verify().unwrap();
    let text = fs::read_to_string(output).unwrap();
    text.strip_prefix("#!")
        .and_then(|_| text.split_once('\n').map(|(_, rest)| rest))
        .unwrap_or(&text)
        .to_string()
}
fn driver(browser: &crate::browser::Browser, stage: &Path) -> crate::browser::Page {
    let file = stage.join("driver.html");
    fs::write(&file,"<!doctype html><meta charset=utf-8><title>complete original Unicode generator oracle</title>").unwrap();
    let mut page = browser.page().unwrap();
    for method in ["Page.enable", "Runtime.enable", "Network.enable"] {
        page.command(method, json!({})).unwrap();
    }
    page.command(
        "Fetch.enable",
        json!({"patterns":[{"urlPattern":"http://*"},{"urlPattern":"https://*"}]}),
    )
    .unwrap();
    page.command(
        "Page.navigate",
        json!({"url":reqwest::Url::from_file_path(file).unwrap().as_str()}),
    )
    .unwrap();
    page.wait("document.readyState==='complete'").unwrap();
    page
}
fn execute(
    page: &mut crate::browser::Page,
    program: &str,
    kind: &str,
    unicode: &str,
    fixture: &Value,
    ucd: &str,
) -> io::Result<Value> {
    let input = json!({"program":program,"kind":kind,"unicode":unicode,"fixture":serde_json::to_string(fixture).unwrap(),"ucd":ucd});
    crate::home_web_build::bounded_worker(
        page,
        &format!("const input={input};\n{}", include_str!("oracle_driver.js")),
    )
}
#[test]
#[ignore = "requires native esbuild/Chrome; all1,114,112 actual native Unicode classifications plus both unchanged complete original generators"]
fn display_table_complete_original_builders_and_actual_unicode17_match() {
    let root = tests::root();
    let native = crate::deps::prepare(&root).unwrap();
    let stage =
        crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize().unwrap()).unwrap();
    let browser =
        crate::browser::Browser::launch_with_proxy(&"127.0.0.1:9".parse().unwrap()).unwrap();
    let mut page = driver(&browser, &stage.path);
    let mut input = crate::home_signing::InputSnapshot::new();
    let packed = input.read(&path(&root, DATA), 128 << 10).unwrap();
    let ucd = ucd::unpack(&packed).unwrap();
    let fixture = input.json(&path(&root, FIXTURE), 16 << 20).unwrap();
    let ranges = ucd::ranges(&ucd::parse(&ucd).unwrap());
    let mut programs = Vec::new();
    for kind in ["kernel", "desktop"] {
        let dir = stage.path.join(kind);
        fs::create_dir(&dir).unwrap();
        let program = original(&root, &dir, &native.esbuild, kind);
        let result = execute(&mut page, &program, kind, "17.0", &fixture, &ucd).unwrap();
        assert_eq!(
            result["ok"], true,
            "browser Unicode17 is required; no equivalence credit: {}",
            result
        );
        assert_eq!(result["status"], 0);
        assert_eq!(result["points"], 0x110000);
        assert_eq!(result["categories"], 30);
        assert_eq!(result["writes"].as_array().unwrap().len(), 1);
        let expected = if kind == "kernel" {
            render::kernel(&ranges)
        } else {
            render::desktop(&ranges)
        };
        assert_eq!(
            result["writes"][0]["text"].as_str().unwrap().as_bytes(),
            expected.as_bytes(),
            "whole unchanged original {kind} output"
        );
        programs.push(program);
    }
    for unicode in ["16.0", "18.0", ""] {
        let result = execute(&mut page, &programs[0], "kernel", unicode, &fixture, &ucd).unwrap();
        assert_eq!(result["ok"], true);
        assert_eq!(result["status"], 1);
        assert_eq!(result["writes"], json!([]));
        assert!(result["logs"].as_array().unwrap().iter().any(|row| row[1]
            .as_str()
            .is_some_and(|message| message.contains("refusing: this runtime has Unicode"))));
    }
    // An assigned control character is not Unassigned. The independent native
    // property test must expose this changed EXPECTATION, never use it as a
    // replacement lookup to make the original generator appear Unicode17.
    let bad = ucd.replace("0000..001F    ; Cc", "0000..001F    ; Cn");
    assert_ne!(bad, ucd);
    let result = execute(&mut page, &programs[0], "kernel", "17.0", &fixture, &bad).unwrap();
    assert_eq!(result["ok"], false);
    assert_eq!(result["unsupported"], true);
    assert_eq!(result["mismatch"]["point"], 0);
    // A missing finite IO binding or unexpected imported exception is not a
    // successful original-generator refusal.
    let result = execute(
        &mut page,
        "throw new TypeError('unexpected generator failure')",
        "kernel",
        "17.0",
        &fixture,
        &ucd,
    )
    .unwrap();
    assert_eq!(result["ok"], false);
    assert!(result["error"]
        .as_str()
        .unwrap()
        .contains("unexpected original generator exception"));
    let error=execute(&mut page,"try{globalThis.__displayOracle.writeFileSync('/outside','denied')}catch{};globalThis.__displayOracle.process.exit(0)","kernel","17.0",&fixture,&ucd).unwrap_err();
    assert!(error
        .to_string()
        .contains("attempted an undeclared capability"));
    input.verify().unwrap();
    assert!(!page
        .take_events()
        .iter()
        .any(|event| event["method"] == "Fetch.requestPaused"));
    println!("DISPLAY_TABLE_ORIGINAL both complete original programs match all generated bytes; all1,114,112 native classifications/30categories checked before Unicode17 guard; wrong versions/category/IO/exception controls refused");
}
