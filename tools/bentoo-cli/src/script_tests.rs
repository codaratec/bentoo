// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Run original pure TypeScript rigs using native esbuild and isolated Chrome workers.
//! No Node process, filesystem polyfill, or rewritten assertion body.
use crate::{browser::Browser, deps, frontend};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, fs, io, path::Path, process::Command};

const TESTS: &[(&str, usize)] = &[
    ("spaces-calc", 90),
    ("dash-formula", 55),
    ("dash-filter", 110),
    ("dash-pivot", 107),
    ("type-math", 97),
    ("type-layout", 88),
    ("type-blocks", 38),
    ("type-toc", 49),
    ("type-cite", 143),
    ("preview", 28),
];
pub fn available_sources() -> Vec<String> {
    TESTS
        .iter()
        .map(|(name, _)| format!("scripts/test-{name}.ts"))
        .collect()
}
fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}

pub fn run(args: &[String]) -> io::Result<()> {
    let mut root = crate::default_root()?;
    let mut selected = None;
    let mut all = false;
    let mut list = false;
    let mut at = 1;
    while at < args.len() {
        match args[at].as_str() {
            "--root" | "--test" => {
                let value = args
                    .get(at + 1)
                    .filter(|s| !s.starts_with("--"))
                    .ok_or_else(|| invalid("option needs a value"))?;
                if args[at] == "--root" {
                    root = value.into();
                } else if selected.replace(value.clone()).is_some() {
                    return Err(invalid("choose one --test or --all"));
                }
                at += 2;
            }
            "--all" => {
                all = true;
                at += 1;
            }
            "--list" => {
                list = true;
                at += 1;
            }
            flag => return Err(invalid(format!("unknown test-scripts option {flag}"))),
        }
    }
    if all && selected.is_some() {
        return Err(invalid("choose --test or --all"));
    }
    if list {
        if all || selected.is_some() {
            return Err(invalid("--list cannot execute tests"));
        }
        for (name, _) in TESTS {
            println!("{name}");
        }
        return Ok(());
    }
    let tests: Vec<_> = TESTS
        .iter()
        .copied()
        .filter(|(name, _)| selected.as_deref().is_none_or(|id| id == *name))
        .collect();
    if tests.is_empty() {
        return Err(invalid(
            "unsupported source rig; use --list (unported rigs are never skipped or marked passed)",
        ));
    }
    let root = crate::canonical_root(root)?;
    let tools = deps::prepare(&root)?;
    let stage = frontend::Stage::new()?;
    let mut copied = BTreeMap::new();
    for app in ["spaces", "dash", "type", "kernel"] {
        frontend::copy_tree(
            &root.join(app).join("src"),
            &stage.path.join(app).join("src"),
            &mut copied,
        )?;
    }
    fs::create_dir(stage.path.join("scripts"))?;
    let module = stage.path.join("module.ts");
    fs::write(&module, include_str!("script_tests/module.ts"))?;
    let mut allowed = BTreeMap::new();
    for (source, hash) in &copied {
        allowed.insert(
            stage
                .path
                .join(source.strip_prefix(&root).map_err(invalid)?)
                .canonicalize()?,
            hash.clone(),
        );
    }
    allowed.insert(
        module.canonicalize()?,
        format!(
            "{:x}",
            Sha256::digest(include_bytes!("script_tests/module.ts"))
        ),
    );
    let browser = Browser::launch()?;
    let mut report = vec![];
    let mut failed = false;
    for (name, minimum) in tests {
        let source_path = root.join(format!("scripts/test-{name}.ts"));
        let source = fs::read_to_string(&source_path)?;
        let source_hash = format!("{:x}", Sha256::digest(source.as_bytes()));
        copied.insert(source_path, source_hash.clone());
        let source = source
            .strip_prefix("#!")
            .and_then(|_| source.split_once('\n').map(|(_, rest)| rest))
            .unwrap_or(&source);
        let entry = stage.path.join(format!("scripts/test-{name}.ts"));
        fs::write(
            &entry,
            format!("{source}\n;__bentooDone({{checks, failures}});\n"),
        )?;
        allowed.insert(
            entry.canonicalize()?,
            format!("{:x}", Sha256::digest(fs::read(&entry)?)),
        );
        let output = stage.path.join("bundle.js");
        let meta = stage.path.join("meta.json");
        let result = Command::new(&tools.esbuild)
            .current_dir(&stage.path)
            .arg(&entry)
            .args([
                "--bundle",
                "--format=esm",
                "--platform=browser",
                "--target=chrome120",
                "--loader:.css=empty",
                "--log-level=warning",
            ])
            .arg(format!("--alias:node:module={}", module.display()))
            .arg(format!("--outfile={}", output.display()))
            .arg(format!("--metafile={}", meta.display()))
            .env_remove("NODE_OPTIONS")
            .env_remove("NODE_PATH")
            .output()?;
        if !result.status.success() {
            return Err(invalid(format!(
                "native bundling of {name}: {}",
                String::from_utf8_lossy(&result.stderr)
            )));
        }
        let metadata: Value = serde_json::from_slice(&fs::read(&meta)?).map_err(invalid)?;
        validate_metadata(&metadata)?;
        validate_inputs(&metadata, &stage.path, &allowed)?;
        let bundle = fs::read_to_string(output)?;
        let (result, verdict) = execute_worker(&browser, &stage.path, &bundle, minimum)?;
        let error = verdict.as_ref().err().map(ToString::to_string);
        let checks = result["results"][0]["checks"].as_u64().unwrap_or(0);
        println!(
            "{name}: {} ({checks} original assertions)",
            if error.is_some() { "FAILED" } else { "passed" }
        );
        if let Some(error) = &error {
            eprintln!("{name}: {error}\n{}", result["results"][0]["logs"]);
            failed = true;
        }
        report.push(json!({"test":name,"source":format!("scripts/test-{name}.ts"),"sha256":source_hash,"checks":checks,"result":result,"error":error}));
    }
    // Tests execute the copied bytes; a different final source tree invalidates the evidence.
    for (path, hash) in &copied {
        if format!("{:x}", Sha256::digest(fs::read(path)?)) != *hash {
            return Err(invalid(format!(
                "source changed during regression run: {}",
                path.display()
            )));
        }
    }
    let path = root.join("tools/bentoo-cli/.cache/source-test-report.json");
    fs::write(
        &path,
        serde_json::to_vec_pretty(
            &json!({"driver":"rust-cdp-chrome-worker","tests":report,"passed":!failed}),
        )
        .map_err(invalid)?,
    )?;
    if failed {
        return Err(invalid(format!(
            "original source regression failed; evidence: {}",
            path.display()
        )));
    }
    Ok(())
}
fn validate_inputs(
    metadata: &Value,
    stage: &Path,
    allowed: &BTreeMap<std::path::PathBuf, String>,
) -> io::Result<()> {
    let inputs = metadata["inputs"]
        .as_object()
        .filter(|m| !m.is_empty())
        .ok_or_else(|| invalid("missing source bundle inputs"))?;
    let stage = stage.canonicalize()?;
    for input in inputs.keys() {
        let path = stage.join(input).canonicalize().map_err(invalid)?;
        if !path.starts_with(&stage) {
            return Err(invalid(format!(
                "source test import escaped isolated inputs: {input}"
            )));
        }
        let expected = allowed.get(&path).ok_or_else(|| {
            invalid(format!(
                "source test import was not copied or authored by the native driver: {input}"
            ))
        })?;
        if format!("{:x}", Sha256::digest(fs::read(path)?)) != *expected {
            return Err(invalid(format!(
                "source test staged bytes changed: {input}"
            )));
        }
    }
    Ok(())
}
fn execute_worker(
    browser: &Browser,
    stage: &Path,
    bundle: &str,
    minimum: usize,
) -> io::Result<(Value, io::Result<()>)> {
    let worker = format!("{}\ntry {{\n{bundle}\n}} catch(error) {{ __bentooEmit({{kind:'failure', error:String(error?.stack || error),logs:__bentooLogs}}); }}", include_str!("script_tests/worker.js"));
    let mut page = browser.page()?;
    page.command("Runtime.enable", json!({}))?;
    page.command("Network.enable", json!({}))?;
    // Pure rigs cannot create timers or networking. This delay drains error events, not outstanding work.
    let html = stage.join("test.html");
    fs::write(&html, "<!doctype html><meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; script-src 'unsafe-inline' 'wasm-unsafe-eval' blob:; worker-src blob:; connect-src 'none'\"><title>bentoo native regression rig</title>")?;
    let url = reqwest::Url::from_file_path(&html).map_err(|_| invalid("test file URL"))?;
    page.command("Page.navigate", json!({"url":url.as_str()}))?;
    page.wait("document.readyState === 'complete'")?;
    page.command("Emulation.setTimezoneOverride", json!({"timezoneId":"UTC"}))?;
    let js = serde_json::to_string(&worker).map_err(invalid)?;
    page.evaluate(&format!("window.__rigResults=[]; window.__rigErrors=[];window.__rigWorker=new Worker(URL.createObjectURL(new Blob([{js}],{{type:'text/javascript'}})),{{type:'module'}});__rigWorker.onmessage=e=>__rigResults.push(e.data);__rigWorker.onerror=e=>__rigErrors.push(String(e.message));true"))?;
    let waited = page.wait("__rigResults.length>0 || __rigErrors.length>0");
    page.evaluate("new Promise(resolve=>setTimeout(()=>resolve(true),100))")?;
    let result = page.evaluate("({results:__rigResults, errors:__rigErrors})")?;
    page.evaluate("__rigWorker.terminate();true")?;
    let events = page.take_events();
    let verdict = waited.and_then(|_| validate_result(&result, minimum, &events));
    page.command("Page.close", json!({}))?;
    Ok((result, verdict))
}
fn validate_metadata(metadata: &Value) -> io::Result<()> {
    if metadata["outputs"].as_object().is_none_or(|m| m.len() != 1) {
        return Err(invalid("expected exactly one native test bundle"));
    }
    for (_, entry) in metadata["outputs"]
        .as_object()
        .ok_or_else(|| invalid("missing bundle metadata outputs"))?
    {
        if entry["imports"]
            .as_array()
            .is_none_or(|imports| !imports.is_empty())
        {
            return Err(invalid("pure source test bundle has an unresolved import"));
        }
        if entry["exports"]
            .as_array()
            .is_none_or(|exports| !exports.is_empty())
        {
            return Err(invalid(
                "pure source test entry unexpectedly exports a module",
            ));
        }
    }
    Ok(())
}
fn validate_result(result: &Value, minimum: usize, events: &[Value]) -> io::Result<()> {
    if result["errors"].as_array().is_none_or(|e| !e.is_empty())
        || result["results"].as_array().is_none_or(|r| r.len() != 1)
    {
        return Err(invalid(format!(
            "missing, repeated, or exceptional worker completion: {result}"
        )));
    }
    let r = &result["results"][0];
    if r["kind"] != "result"
        || r["failures"] != 0
        || r["checks"]
            .as_u64()
            .is_none_or(|n| n < minimum.max(1) as u64)
    {
        return Err(invalid(format!(
            "original assertions failed or completion was vacuous: {r}"
        )));
    }
    if events.iter().any(|e| {
        e["method"] == "Runtime.exceptionThrown"
            || e["method"] == "Page.javascriptDialogOpening"
            || (e["method"] == "Network.requestWillBeSent"
                && e["params"]["request"]["url"]
                    .as_str()
                    .is_some_and(|url| url.starts_with("http:") || url.starts_with("https:")))
    }) {
        return Err(invalid(
            "pure regression attempted a network, raised an uncaught exception, or opened a dialog",
        ));
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn source_rigs_require_nonvacuous_single_success() {
        let good = json!({"errors":[],"results":[{"kind":"result","checks":90,"failures":0}]});
        assert!(validate_result(&good, 90, &[]).is_ok());
        for bad in [
            json!({"errors":[],"results":[]}),
            json!({"errors":[],"results":[{"kind":"result","checks":0,"failures":0}]}),
            json!({"errors":[],"results":[{"kind":"result","checks":89,"failures":0}]}),
            json!({"errors":[],"results":[{"kind":"result","checks":90,"failures":1}]}),
            json!({"errors":[],"results":[{"kind":"failure","error":"exit(1)"}]}),
        ] {
            assert!(validate_result(&bad, 90, &[]).is_err());
        }
        assert!(
            validate_result(&good, 90, &[json!({"method":"Runtime.exceptionThrown"})]).is_err()
        );
        assert!(validate_result(&good,90,&[json!({"method":"Network.requestWillBeSent","params":{"request":{"url":"https://example.org/"}}})]).is_err());
    }
    #[test]
    fn no_external_import_or_export_can_escape_bundle() {
        assert!(validate_metadata(&json!({"outputs":{"x":{"imports":[],"exports":[]}}})).is_ok());
        assert!(validate_metadata(
            &json!({"outputs":{"x":{"imports":[{"path":"node:fs"}],"exports":[]}}})
        )
        .is_err());
        assert!(
            validate_metadata(&json!({"outputs":{"x":{"imports":[],"exports":["ok"]}}})).is_err()
        );
    }
    #[test]
    fn source_bundle_inputs_must_be_exact_owned_stage_bytes() {
        let stage = frontend::Stage::new().unwrap();
        let outer = frontend::Stage::new().unwrap();
        let source = stage.path.join("owned.ts");
        let outside = outer.path.join("outside.ts");
        fs::write(&source, "good").unwrap();
        fs::write(&outside, "external").unwrap();
        let allowed = BTreeMap::from([(
            source.canonicalize().unwrap(),
            format!("{:x}", Sha256::digest(b"good")),
        )]);
        let good = json!({"inputs":{"owned.ts":{}}});
        assert!(validate_inputs(&good, &stage.path, &allowed).is_ok());
        let bad = json!({"inputs":{outside.to_str().unwrap():{}}});
        assert!(validate_inputs(&bad, &stage.path, &allowed).is_err());
        fs::write(stage.path.join("unowned.ts"), "unexpected").unwrap();
        assert!(
            validate_inputs(&json!({"inputs":{"unowned.ts":{}}}), &stage.path, &allowed).is_err()
        );
        fs::write(source, "changed").unwrap();
        assert!(validate_inputs(&good, &stage.path, &allowed).is_err());
    }
    #[test]
    #[ignore = "requires native Chrome; explicitly run the worker failure controls"]
    fn chrome_worker_failure_controls() {
        let stage = frontend::Stage::new().unwrap();
        let browser = Browser::launch().unwrap();
        let cases = [
            ("__bentooDone({checks:1,failures:0})",true),
            ("__bentooDone({checks:0,failures:0})",false),
            ("let checks=0,failures=0;function ok(c){checks++;if(!c)failures++}ok(false);if(failures)process.exit(1);__bentooDone({checks,failures})",false),
            ("throw new Error('intentional regression')",false),
            ("try{fetch('https://example.org/')}catch{};__bentooDone({checks:1,failures:0})",false),
            ("Promise.reject(new Error('uncaught async regression'));__bentooDone({checks:1,failures:0})",false),
            ("try{setTimeout(()=>{throw Error('late')},250)}catch{};__bentooDone({checks:1,failures:0})",false),
            ("try{new EventSource('https://example.org/')}catch{};__bentooDone({checks:1,failures:0})",false),
            ("__bentooDone({checks:1,failures:0});__bentooDone({checks:1,failures:0})",false),
        ];
        for (code, expected) in cases {
            let (result, verdict) = execute_worker(&browser, &stage.path, code, 1).unwrap();
            assert_eq!(verdict.is_ok(), expected, "{code}: {result}");
        }
    }
}
