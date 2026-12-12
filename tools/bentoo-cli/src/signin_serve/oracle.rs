// SPDX-License-Identifier: MIT
//! The complete original local adapter and actual worker execute in Chrome.
//! Only their finite stdlib IO boundaries are supplied, not their algorithms.
use super::*;
use serde_json::{json, Value};
use std::{fs, process::Command};
fn compiler(exe: &Path, input: &Path, output: &Path, args: &[String]) {
    let result = Command::new(exe)
        .arg(input)
        .args([
            "--bundle",
            "--format=esm",
            "--platform=browser",
            "--target=chrome120",
            "--log-level=error",
        ])
        .args(args)
        .arg(format!("--outfile={}", output.display()))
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
}
fn original(root: &Path, stage: &Path, exe: &Path) -> String {
    let raw = read(&at(root, SOURCE), 128 * 1024).unwrap();
    assert_eq!(
        hash(std::str::from_utf8(&raw).unwrap().replace("\r\n", "\n")),
        SOURCE_PIN
    );
    let original = stage.join("local.mjs");
    fs::write(&original, raw).unwrap();
    fs::write(stage.join("adapter.mjs"), include_str!("oracle_io.js")).unwrap();
    let modules=[("fs", "export const readFile=(...a)=>globalThis.__signinOracle.readFile(...a);"),
        ("http","export const createServer=(...a)=>globalThis.__signinOracle.createServer(...a);"),
        ("path","export const join=(...a)=>globalThis.__signinOracle.join(...a);"),
        ("url","export const fileURLToPath=(...a)=>globalThis.__signinOracle.fileURLToPath(...a),pathToFileURL=(...a)=>globalThis.__signinOracle.pathToFileURL(...a);")];
    for (name, text) in modules {
        fs::write(stage.join(format!("{name}.mjs")), text).unwrap();
    }
    let out = stage.join("original-local.mjs");
    let mut args = vec![
        format!("--inject={}", stage.join("adapter.mjs").display()),
        "--define:import.meta.url=\"file:///original/server/signin/local.mjs\"".into(),
    ];
    for (name, file) in [
        ("node:fs/promises", "fs"),
        ("node:http", "http"),
        ("node:path", "path"),
        ("node:url", "url"),
    ] {
        args.push(format!(
            "--alias:{name}={}",
            stage.join(format!("{file}.mjs")).display()
        ));
    }
    compiler(exe, &original, &out, &args);
    let program = fs::read_to_string(out).unwrap();
    program
        .strip_prefix("#!")
        .and_then(|_| program.split_once('\n').map(|(_, rest)| rest))
        .unwrap_or(&program)
        .to_string()
}
fn driver(browser: &crate::browser::Browser, stage: &Path) -> crate::browser::Page {
    let path = stage.join("driver.html");
    fs::write(
        &path,
        "<!doctype html><meta charset=utf-8><title>original sign-in local host oracle</title>",
    )
    .unwrap();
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
        json!({"url":reqwest::Url::from_file_path(&path).unwrap().as_str()}),
    )
    .unwrap();
    page.wait("document.readyState==='complete'").unwrap();
    page
}
fn execute(
    page: &mut crate::browser::Page,
    program: &str,
    worker: &str,
    files: &Value,
    cases: &Value,
    auto: Option<&str>,
) -> Value {
    let input = json!({"program":program,"worker":worker,"files":files,"cases":cases,"auto":auto,"missing":["/fixture/public/index.html"]});
    let script = format!("const input={input};\n{}", include_str!("oracle_driver.js"));
    let result = crate::home_web_build::bounded_worker(page, &script).unwrap();
    assert_eq!(result["ok"], true, "{}", result["error"]);
    assert_eq!(result["denied"], json!([]));
    result
}
fn compare_cases(
    page: &mut crate::browser::Page,
    program: &str,
    fixture: &tests::Fixture,
    cases: &Value,
) {
    let text = fs::read_to_string(at(&fixture.dir, "src/worker.js")).unwrap();
    let site = fixture.site();
    let mut files = serde_json::Map::new();
    fn collect(dir: &Path, prefix: &str, out: &mut serde_json::Map<String, Value>) {
        for e in fs::read_dir(dir).unwrap() {
            let e = e.unwrap();
            let name = format!("{prefix}/{}", e.file_name().to_str().unwrap());
            if e.file_type().unwrap().is_dir() {
                collect(&e.path(), &name, out)
            } else {
                out.insert(name, json!(fs::read(e.path()).unwrap()));
            }
        }
    }
    collect(&fixture.dir.join("public"), "/fixture/public", &mut files);
    let result = execute(page, program, &text, &Value::Object(files), cases, None);
    assert_eq!(result["listen"], json!([0, "127.0.0.1"]));
    assert_eq!(result["closed"], true);
    let actual = cases
        .as_array()
        .unwrap()
        .iter()
        .map(|case| {
            let method = case["method"].as_str().unwrap();
            let target = case["path"].as_str().unwrap();
            let r = site
                .response(method, &format!("http://signin.id.bento.page{target}"))
                .unwrap();
            json!({"status":r.status,"headers":r.headers,"body":r.body})
        })
        .collect::<Vec<_>>();
    assert_eq!(result["responses"], json!(actual));
}
#[test]
#[ignore = "requires native esbuild/Chrome; complete original local.mjs, actual worker and real Fetch Request/Response"]
fn signin_complete_original_worker_and_local_adapter_match_native() {
    let root = tests::root();
    let fixture = tests::Fixture::new();
    assert_eq!(
        hash(tests::worker()),
        "1f10082fca89bbfaf483a9cb0d474ae2bbcee791032e3bd5104fbaccb6e60948"
    );
    let stage =
        crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize().unwrap()).unwrap();
    let native = crate::deps::prepare(&root).unwrap();
    let program = original(&root, &stage.path, &native.esbuild);
    let browser =
        crate::browser::Browser::launch_with_proxy(&"127.0.0.1:9".parse().unwrap()).unwrap();
    let mut page = driver(&browser, &stage.path);
    let mut cases = vec![];
    for path in [
        "/",
        "/signin.js",
        "/directory-client.js",
        "/signin.css",
        "/setup",
        "/reset",
        "/account",
        "/link.js",
        "/account.js",
        "/account-client.js",
    ] {
        for method in ["GET", "HEAD"] {
            cases.push(json!({"method":method,"path":format!("{path}?t=enrol&W=AAAA")}));
        }
    }
    for path in [
        "/.well-known/webauthn",
        "/index.html",
        "/setup/",
        "/SIGNIN.JS",
        "/constructor",
        "/toString",
        "/%2e%2e/no-such-file",
        "/%73ignin.js",
        "/signin.js%2f",
    ] {
        cases.push(json!({"method":"GET","path":path}));
        cases.push(json!({"method":"HEAD","path":path}));
    }
    for method in ["POST", "PUT", "DELETE", "OPTIONS", "PATCH"] {
        cases.push(json!({"method":method,"path":"/setup","body":[0,1,2,255]}));
    }
    let cases = json!(cases);
    compare_cases(&mut page, &program, &fixture, &cases);
    // Data changes remain actual inputs. The native algorithm is not allowed
    // to reconstruct or massage the expected original worker's output.
    fixture.mutate(
        "'cache-control': 'no-cache'",
        "'X-Data': 'a', 'x-data': 'b', 'cache-control': 'hot'",
    );
    fixture.mutate(
        "'/signin.js': ['/signin.js',",
        "'/signin.js': ['https://outside.invalid/nested/literal%20name',",
    );
    fs::create_dir(at(&fixture.dir, "public/nested")).unwrap();
    fs::write(
        at(&fixture.dir, "public/nested/literal%20name"),
        [0, 255, 1],
    )
    .unwrap();
    compare_cases(&mut page, &program, &fixture, &cases);
    fs::rename(
        at(&fixture.dir, "public/index.html"),
        at(&fixture.dir, "public/index.saved"),
    )
    .unwrap();
    compare_cases(&mut page, &program, &fixture, &cases);
    // Execute the original CLI branch too: default and explicit ephemeral port.
    for (port, expected) in [("", 8789), ("0", 0), ("9012", 9012)] {
        let result = execute(
            &mut page,
            &program,
            &tests::worker(),
            &json!({}),
            &json!([]),
            Some(port),
        );
        assert_eq!(result["listen"], json!([expected, "127.0.0.1"]));
        assert!(result["logs"].as_array().unwrap().iter().any(|v| v
            .as_str()
            .is_some_and(|s| s.contains("sign-in host (local, headers only)"))));
    }
    let events = page.take_events();
    assert!(!events.iter().any(|e| e["method"] == "Fetch.requestPaused"));
}
