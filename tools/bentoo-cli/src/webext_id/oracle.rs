// SPDX-License-Identifier: MIT
//! Complete unchanged original generator logic, with bounded original stdlib
//! boundaries. SWC is an explicit stripping primitive; legacy committed bytes
//! independently establish its present byte compatibility in the ordinary test.
use super::*;
use serde_json::Value;
pub(super) fn driver(browser: &crate::browser::Browser, dir: &Path) -> crate::browser::Page {
    let file = dir.join("driver.html");
    fs::write(
        &file,
        "<!doctype html><meta charset=utf-8><title>identity generator oracle</title>",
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
        json!({"url":reqwest::Url::from_file_path(&file).unwrap().as_str()}),
    )
    .unwrap();
    page.wait("document.readyState==='complete'").unwrap();
    page
}
pub(super) fn program(
    page: &mut crate::browser::Page,
    artifacts: &Artifacts,
    current: &BTreeMap<String, Option<Vec<u8>>>,
    check: bool,
) -> Value {
    let mut files = artifacts.source.vectors();
    for (name, bytes) in current {
        if let Some(bytes) = bytes {
            files.insert(
                format!("/repo/home/webext/src/id/gen/{name}"),
                String::from_utf8(bytes.clone()).unwrap(),
            );
        }
    }
    let allowed_missing = current
        .iter()
        .filter(|(_, v)| v.is_none())
        .map(|(n, _)| format!("/repo/home/webext/src/id/gen/{n}"))
        .collect::<Vec<_>>();
    let input =
        json!({"files":files,"erased":artifacts.erased,"missing":allowed_missing,"check":check});
    let original = artifacts.source.authority().replace("\r\n", "\n");
    assert_eq!(hash(&original), SOURCE_PIN);
    let original = original
        .lines()
        .filter(|s| !s.starts_with("import ") && !s.starts_with("#!"))
        .collect::<Vec<_>>()
        .join("\n");
    assert_eq!(original.matches("export function generate()").count(), 1);
    let original = original.replacen("export function generate()", "function generate()", 1);
    let marker = "if (process.argv[1] === fileURLToPath(import.meta.url)) {";
    assert_eq!(original.matches(marker).count(), 1);
    let original = original.replacen(marker, &format!("capture=()=>generate();\n{marker}"), 1);
    let mut script = format!("const input={input};\n");
    script.push_str(include_str!("oracle_io.js"));
    script.push_str("\ntry{\n");
    script.push_str(&original);
    script.push_str("\n__homeSend({ok:true,denied,exit:0,writes:[...writes],logs,files:capture()});}catch(e){__homeSend({ok:e instanceof NativeExit,denied,exit:e instanceof NativeExit?e.code:1,error:String(e.message??e),writes:[...writes],logs,files:capture?capture():null});}");
    let result = crate::home_web_build::bounded_worker(page, &script).unwrap();
    assert_eq!(result["ok"], true, "{}", result["error"]);
    result
}
pub(super) fn compare(
    page: &mut crate::browser::Page,
    artifacts: &Artifacts,
    current: &BTreeMap<String, Option<Vec<u8>>>,
    check: bool,
) {
    let result = program(page, artifacts, current, check);
    let expected_files = artifacts
        .files
        .iter()
        .map(|(name, text)| (name.clone(), json!(text)))
        .collect::<serde_json::Map<String, Value>>();
    assert_eq!(result["files"], json!(expected_files));
    if check {
        let stale = artifacts
            .files
            .iter()
            .filter(|(name, js)| current[name].as_deref() != Some(js.as_bytes()))
            .map(|(n, _)| format!("stale: home/webext/src/id/gen/{n}"))
            .collect::<Vec<_>>();
        assert_eq!(result["exit"], if stale.is_empty() { 0 } else { 1 });
        assert_eq!(result["writes"], json!([]));
        let logs = result["logs"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect::<Vec<_>>();
        for line in &stale {
            assert!(logs.contains(&line.as_str()));
        }
    } else {
        assert_eq!(result["exit"], 0);
        let expected = artifacts
            .files
            .iter()
            .map(|(n, s)| json!([format!("/repo/home/webext/src/id/gen/{n}"), s]))
            .collect::<Vec<_>>();
        assert_eq!(result["writes"], json!(expected));
    }
}
