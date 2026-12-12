// SPDX-License-Identifier: AGPL-3.0-only
//! Complete original main's entrypoint guard and original real-crypto minting.
use super::*;
use serde_json::{json, Value};
use std::collections::BTreeSet;

const URL: &str = r#"export function pathToFileURL(path){if(path!=='/owned/logkeys.mjs')return __dvDeny('logkeys CLI URL');return Object.freeze({href:__lkEntryUrl})}"#;
fn bundle(root: &Path, stage: &Path) -> String {
    let body = crate::directory_devvars::bundle_original_logkeys(
        root,
        stage,
        include_str!("oracle_entry.js"),
        include_str!("oracle_fs.js"),
        URL,
    );
    let metadata: Value =
        serde_json::from_slice(&fs::read(stage.join("meta.json")).unwrap()).unwrap();
    let names = metadata["inputs"]
        .as_object()
        .unwrap()
        .keys()
        .cloned()
        .collect::<BTreeSet<_>>();
    let expected = include_str!("oracle_inputs.txt")
        .lines()
        .map(str::to_owned)
        .collect::<BTreeSet<_>>();
    assert_eq!(
        names, expected,
        "exact actual logkeys closure, never credit unused copied graph files"
    );
    body
}
fn script(bundle: &str, input: &Value, tail: &str) -> String {
    format!(
        r#"
const denied=[],push=Array.prototype.push.bind(denied),logs=[];
const deny=name=>{{push(String(name));throw Error('logkeys oracle undeclared capability: '+name)}};
Object.defineProperty(self,'__dvDeny',{{value:deny,writable:false,configurable:false}});
Object.defineProperty(self,'__lkInput',{{value:{},writable:false,configurable:false}});
let exitCode=null,exitAssignments=0;
const process=Object.freeze({{argv:Object.freeze(['native','/owned/logkeys.mjs',...__lkInput.args]),get exitCode(){{return exitCode}},set exitCode(value){{if(!Number.isInteger(value)||value<0||value>2||exitAssignments++)return deny('exitCode shape/sequence');exitCode=value}}}});
Object.defineProperty(self,'process',{{value:process,writable:false,configurable:false}});
Object.defineProperty(self,'console',{{value:Object.freeze({{log:message=>{{if(typeof message!=='string')return deny('log shape');logs.push(message)}}}}),writable:false,configurable:false}});
for(const name of ['fetch','importScripts','setTimeout','setInterval'])Object.defineProperty(self,name,{{value:()=>deny(name)}});
for(const name of ['Worker','WebSocket','XMLHttpRequest','EventSource','WebTransport'])Object.defineProperty(self,name,{{value:class{{constructor(){{deny(name)}}}}}});
const moduleUrl=URL.createObjectURL(new Blob([{}],{{type:'text/javascript'}}));
Object.defineProperty(self,'__lkEntryUrl',{{value:moduleUrl,writable:false,configurable:false}});
const original=await import(moduleUrl);
if(exitAssignments!==1||exitCode===null)throw Error('whole original CLI main did not execute exactly once');
{tail}
"#,
        input,
        json!(bundle)
    )
}
fn compare_material(capture: &Value, name: &str, logs: &[Value]) {
    let text = capture["text"].as_str().unwrap();
    let secret: Value = serde_json::from_str(text).unwrap();
    let jwk: Value = serde_json::from_str(secret["LOG_KEY_JWK"].as_str().unwrap()).unwrap();
    let seed: [u8; 32] = bytes(jwk["d"].as_str().unwrap()).try_into().unwrap();
    let material = keys::Material {
        seed: Zeroizing::new(seed),
        vrf: SecretKey::from_slice(&bytes(secret["VRF_KEY"].as_str().unwrap())).unwrap(),
    };
    let native = material.output(name).unwrap();
    assert!(
        native.secrets.as_slice() == text.as_bytes(),
        "whole original pretty secret file differs from native format"
    );
    if !logs.is_empty() {
        assert_eq!(logs[1], format!("log vkey: {}", native.vkey));
        assert_eq!(logs[2], format!("VRF public key: {}", native.vrf_public));
        let public = serde_json::to_string(logs).unwrap();
        assert!(!public.contains(jwk["d"].as_str().unwrap()));
        assert!(!public.contains(secret["VRF_KEY"].as_str().unwrap()));
    }
}
#[test]
#[ignore = "requires native Go bundler and Chrome; full original logkeys CLI and crypto graph"]
fn directory_logkeys_complete_original_cli_and_real_crypto() {
    let stage =
        crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize().unwrap()).unwrap();
    let body = bundle(&root(), &stage.path);
    let browser =
        crate::browser::Browser::launch_with_proxy(&"127.0.0.1:9".parse().unwrap()).unwrap();
    let driver = stage.path.join("oracle.html");
    fs::write(
        &driver,
        "<!doctype html><meta charset=utf-8><title>owned logkeys original oracle</title>",
    )
    .unwrap();
    let mut page = browser.page().unwrap();
    for method in ["Page.enable", "Runtime.enable", "Network.enable"] {
        page.command(method, json!({})).unwrap();
    }
    page.command(
        "Page.navigate",
        json!({"url":reqwest::Url::from_file_path(driver).unwrap().as_str()}),
    )
    .unwrap();
    page.wait("document.readyState==='complete'").unwrap();
    let cases = [
        (
            vec!["keygen", "--out", "/owned/logkeys.json"],
            false,
            false,
            0,
            DEFAULT_NAME,
        ),
        (
            vec![
                "keygen",
                "--out",
                "/owned/logkeys.json",
                "--name",
                "日志+public name",
            ],
            false,
            false,
            0,
            "日志+public name",
        ),
        (
            vec!["keygen", "--out", "/owned/logkeys.json", "--name", ""],
            false,
            false,
            0,
            "",
        ),
        (
            vec!["keygen", "--out", "/owned/logkeys.json", "--name"],
            false,
            false,
            0,
            DEFAULT_NAME,
        ),
        (
            vec!["keygen", "--name", "--out", "/owned/logkeys.json"],
            false,
            false,
            0,
            "--out",
        ),
        (
            vec![
                "keygen",
                "--out",
                "/owned/logkeys.json",
                "--out",
                "/owned/other.json",
                "--name",
                "first",
                "--name",
                "second",
            ],
            false,
            false,
            0,
            "first",
        ),
        (
            vec!["keygen", "--out", "/owned/logkeys.json"],
            true,
            false,
            1,
            DEFAULT_NAME,
        ),
        (
            vec!["keygen", "--out", "/owned/logkeys.json"],
            false,
            true,
            1,
            DEFAULT_NAME,
        ),
        (vec![], false, false, 2, DEFAULT_NAME),
        (
            vec!["other", "--out", "/owned/logkeys.json"],
            false,
            false,
            2,
            DEFAULT_NAME,
        ),
        (vec!["keygen", "--out"], false, false, 2, DEFAULT_NAME),
        (
            vec!["keygen", "--out", "--name", "unused"],
            false,
            false,
            2,
            DEFAULT_NAME,
        ),
    ];
    for (args, taken, unwritable, expected, name) in cases {
        let input = json!({"args":args,"taken":taken,"unwritable":unwritable});
        let result = crate::home_web_build::bounded_worker(
            &mut page,
            &script(
                &body,
                &input,
                "__homeSend({ok:true,denied,exitCode,logs,result:original.result()});",
            ),
        )
        .unwrap();
        assert_eq!(result["exitCode"], expected);
        assert_eq!(result["denied"], json!([]));
        let captures = result["result"]["captures"].as_array().unwrap();
        if expected == 0 {
            assert_eq!(captures.len(), 1);
            assert_eq!(result["logs"].as_array().unwrap().len(), 3);
            assert_eq!(captures[0]["path"], "/owned/logkeys.json");
            assert_eq!(captures[0]["mode"], 0o600);
            compare_material(&captures[0], name, result["logs"].as_array().unwrap());
        } else {
            assert!(captures.is_empty());
            assert_eq!(result["logs"].as_array().unwrap().len(), 1);
            assert!(result["logs"][0]
                .as_str()
                .unwrap()
                .starts_with(if expected == 1 { "refused:" } else { "usage:" }));
            if taken {
                assert_eq!(
                    result["result"]["files"]["/owned/logkeys.json"],
                    "owned existing sentinel"
                );
            }
        }
        let native_args = args.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        match options(&native_args) {
            Ok(options) => {
                assert_ne!(expected, 2);
                assert_eq!(options.name, name);
            }
            Err(outcome) => assert_eq!(outcome.code, expected as u8),
        }
    }
    // Check the native production generator's actual fresh file through the
    // original VRF math/vkey helpers and genuine independent Chrome Ed25519.
    let out = stage.path.join("native-secret.json");
    let name = "独立+native public";
    let generated = generate(
        &root(),
        &Options {
            out: out.clone(),
            name: name.into(),
        },
    )
    .unwrap();
    assert_eq!(generated.code, 0);
    let secret: Value = serde_json::from_slice(&fs::read(out).unwrap()).unwrap();
    let jwk: Value = serde_json::from_str(secret["LOG_KEY_JWK"].as_str().unwrap()).unwrap();
    let native = keys::Material {
        seed: Zeroizing::new(bytes(jwk["d"].as_str().unwrap()).try_into().unwrap()),
        vrf: SecretKey::from_slice(&bytes(secret["VRF_KEY"].as_str().unwrap())).unwrap(),
    }
    .output(name)
    .unwrap();
    let input =
        json!({"args":["keygen","--out","/owned/logkeys.json"],"taken":false,"unwritable":false});
    let tail = format!(
        "const value=await original.checkNative({},{},{},{});__homeSend({{ok:true,denied,value}});",
        secret,
        json!(native.vkey),
        json!(native.vrf_public),
        json!(name)
    );
    let result =
        crate::home_web_build::bounded_worker(&mut page, &script(&body, &input, &tail)).unwrap();
    assert_eq!(result["value"]["signature"], true);
    assert_eq!(result["value"]["vkey"], result["value"]["expectedVkey"]);
    assert_eq!(result["value"]["vrfPub"], result["value"]["expectedVrf"]);
    let control = script(
        &body,
        &input,
        "try{await original.rejectUnknown()}catch{}__homeSend({ok:true,denied});",
    );
    let refusal = crate::home_web_build::bounded_worker(&mut page, &control)
        .expect_err("caught unknown filesystem operation must remain sticky");
    assert!(
        refusal.to_string().contains("undeclared capability"),
        "{refusal}"
    );
    println!("whole original logkeys:12 complete CLI cases; full file bytes/vkey/VRF math, native fresh secret independently verified by Chrome Ed25519; unknown IO caught but refused");
}
