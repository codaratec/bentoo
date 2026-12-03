// SPDX-License-Identifier: MIT
//! Differential tests execute the COMPLETE pinned writer modules. Only the
//! synchronous Node standard-library boundary is supplied by finite vectors;
//! Chrome WebCrypto independently verifies every successful native signature.
use super::tests::*;
use super::*;
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use std::fs;
use std::process::Command;

pub(super) fn esbuild(tool: &Path, input: &Path, output: &Path, args: &[String]) {
    let out = Command::new(tool)
        .arg(input)
        .args(args)
        .arg(format!("--outfile={}", output.display()))
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}
pub(super) fn original_bundles(root: &Path, stage: &Path, tool: &Path) -> (String, String, String) {
    fs::create_dir_all(stage.join("scripts/lib")).unwrap();
    fs::write(stage.join("adapter.mjs"), include_str!("oracle_adapter.js")).unwrap();
    for name in ["fs", "path", "url", "os", "crypto"] {
        let exports = match name {
            "fs" => {
                "fs as default,readFileSync,existsSync,readdirSync,statSync,mkdirSync,writeFileSync"
            }
            "path" => "path as default,join,dirname",
            "url" => "fileURLToPath",
            "os" => "homedir",
            _ => "createHash,createPrivateKey,createPublicKey,sign,verify",
        };
        fs::write(
            stage.join(format!("{name}.mjs")),
            format!("export {{{exports}}} from './adapter.mjs';"),
        )
        .unwrap();
    }
    for name in [
        "scripts/sign-home-status.mjs",
        "scripts/sign-home-web-served.mjs",
        "scripts/sign-payload.mjs",
        "scripts/lib/home-web-served.mjs",
    ] {
        let out = stage.join(name);
        esbuild(
            tool,
            &root.join(name),
            &out,
            &[
                "--format=esm".into(),
                "--platform=browser".into(),
                "--log-level=warning".into(),
                format!(
                    "--define:import.meta.url={}",
                    json!(format!("file:///original/{name}"))
                ),
                "--define:process=__originalProcess".into(),
                "--define:Buffer=__originalBuffer".into(),
                "--define:Date=__originalDate".into(),
            ],
        );
        let adapter = if name.contains("/lib/") {
            "../../adapter.mjs"
        } else {
            "../adapter.mjs"
        };
        let text = fs::read_to_string(&out).unwrap();
        // A hashbang is a host launcher directive, not JS. esbuild keeps it
        // when transforming a source entry, so remove that first line before
        // adding the finite capability import (as source_entry does).
        let text = text
            .strip_prefix("#!")
            .and_then(|_| text.split_once('\n').map(|(_, rest)| rest))
            .unwrap_or(&text);
        fs::write(out,format!("import {{oracleProcess as __originalProcess,OracleBuffer as __originalBuffer,OracleDate as __originalDate}} from '{adapter}';\n{text}")).unwrap();
    }
    let mut args = vec![
        "--bundle".into(),
        "--format=esm".into(),
        "--platform=browser".into(),
        "--tree-shaking=false".into(),
        "--log-level=warning".into(),
    ];
    for n in ["fs", "path", "url", "os", "crypto"] {
        args.push(format!(
            "--alias:node:{n}={}",
            stage.join(format!("{n}.mjs")).display()
        ));
    }
    let bundle = |name: &str| {
        let output = stage.join(format!("{name}.bundle.mjs"));
        esbuild(
            tool,
            &stage.join(format!("scripts/{name}.mjs")),
            &output,
            &args,
        );
        fs::read_to_string(output).unwrap()
    };
    let status = bundle("sign-home-status");
    let served = bundle("sign-home-web-served");
    let gate = stage.join("gate.bundle.mjs");
    esbuild(
        tool,
        &root.join("kernel/src/gate1.ts"),
        &gate,
        &[
            "--bundle".into(),
            "--format=esm".into(),
            "--platform=browser".into(),
            "--log-level=warning".into(),
        ],
    );
    (status, served, fs::read_to_string(gate).unwrap())
}
pub(super) fn add_tree(
    path: &Path,
    virtual_path: &str,
    files: &mut serde_json::Map<String, Value>,
    dirs: &mut serde_json::Map<String, Value>,
) {
    let mut entries = fs::read_dir(path)
        .unwrap()
        .map(Result::unwrap)
        .collect::<Vec<_>>();
    entries.sort_by_key(|e| e.file_name());
    dirs.insert(
        virtual_path.into(),
        json!(entries
            .iter()
            .map(|e| e.file_name().into_string().unwrap())
            .collect::<Vec<_>>()),
    );
    for e in entries {
        let name = e.file_name().into_string().unwrap();
        let p = format!("{virtual_path}/{name}");
        if e.file_type().unwrap().is_dir() {
            add_tree(&e.path(), &p, files, dirs)
        } else {
            files.insert(p, json!(fs::read(e.path()).unwrap()));
        }
    }
}
fn expected(result: Result<Artifacts, ToolError>) -> Value {
    match result {
        Ok(a) => json!({"status":0,"envelope":a.envelope,"scripts":a.scripts}),
        Err(e) => json!({"status":e.exit_code,"error":e.message}),
    }
}
pub(super) fn run_worker(root: &Path, stage: &Path, entry: &str, minimum: usize) -> Value {
    let tools = crate::deps::prepare(root).unwrap();
    let output = stage.join("worker.bundle.mjs");
    let input = stage.join("entry.mjs");
    fs::write(&input, entry).unwrap();
    esbuild(
        &tools.esbuild,
        &input,
        &output,
        &[
            "--bundle".into(),
            "--format=esm".into(),
            "--platform=browser".into(),
            "--log-level=warning".into(),
        ],
    );
    let browser = crate::browser::Browser::launch().unwrap();
    let (result, verdict) = crate::script_tests::execute_worker_with_terminal(
        &browser,
        stage,
        &fs::read_to_string(output).unwrap(),
        minimum,
        false,
        "UTC",
        None,
    )
    .unwrap();
    assert!(verdict.is_ok(), "{result:#}\n{verdict:?}");
    result
}

#[test]
#[ignore = "requires native esbuild and Chrome; complete original signing sources and independent WebCrypto"]
fn complete_original_signer_modules_match_native_artifacts_and_refusals() {
    let root = root();
    io_guard::Inputs::authorities(&root).unwrap();
    let f = Fixture::new();
    let stage = crate::frontend::Stage::new().unwrap();
    let tools = crate::deps::prepare(&root).unwrap();
    let (status, served, gate) = original_bundles(&root, &stage.path, &tools.esbuild);
    let consumer_path = stage.path.join("actual-consumer.bundle.mjs");
    esbuild(
        &tools.esbuild,
        &root.join("home/webext/src/tripwire-judge.js"),
        &consumer_path,
        &[
            "--bundle".into(),
            "--format=esm".into(),
            "--platform=browser".into(),
            "--log-level=warning".into(),
        ],
    );
    let consumer = fs::read_to_string(consumer_path).unwrap();
    let mut inputs = io_guard::Inputs::new();
    let anchor = inputs.public_anchor(&root).unwrap();
    let other = key_json(9);
    let lookalike = json!({"public":anchor,"private":other["private"]});
    let look_path = f.stage.path.join("lookalike.json");
    fs::write(&look_path, lookalike.to_string()).unwrap();
    let a = release(&"a".repeat(64), "2026-11-01T00:00:00.000Z");
    let b = release(&"b".repeat(64), "2026-11-02T00:00:00.000Z");
    let l1 = next_served(None, &a, T, &[]).unwrap();
    let l2 = next_served(Some(&l1), &b, T, &[]).unwrap();
    let l2w = next_served(Some(&l1), &b, T, &[a["at"].as_str().unwrap().into()]).unwrap();
    let one = f.write("one.json", &l1);
    let two = f.write("two.json", &l2);
    let withdrawn = f.write("withdrawn.json", &l2w);
    let prev = f.write(
        "prev.json",
        &json!({"app":"bento-home-status","seq":7,"at":T,"withdrawn":["a".repeat(64)]}),
    );
    let bad = f.stage.path.join("bad.json");
    fs::write(
        &bad,
        crate::release_artifacts::sign_payload_key_json(
            &crate::release_artifacts::payload_json(&l2w).unwrap(),
            &other,
        )
        .unwrap(),
    )
    .unwrap();
    let held_artifacts = sign_served(&root, &f.served()).unwrap();
    let held = f.stage.path.join("held.json");
    fs::write(&held, &held_artifacts.envelope).unwrap();
    let mut cases = vec![];
    let mut status_case = |name: &str,
                           args: Vec<String>,
                           key: &Path,
                           from: Option<&Path>,
                           served: Option<&Path>,
                           first: bool,
                           w: &[String]| {
        let o = StatusOptions {
            key,
            from,
            served,
            first,
            seq: None,
            withdraw: w,
            at: T,
        };
        let mut full = vec![
            "--key".into(),
            if key == look_path {
                "/fixture/lookalike.json".into()
            } else {
                "/fixture/throwaway.json".into()
            },
            "--out".into(),
            "/output/envelope.json".into(),
        ];
        full.extend(args);
        cases.push(json!({"name":name,"kind":"status","args":full,"files":{},"dirs":{},"public":f.public,"expected":expected(sign_status(&root,&o))}));
    };
    status_case("own-key-empty", vec![], &f.key, None, None, false, &[]);
    status_case(
        "disagreement",
        vec!["--served".into(), "/fixture/withdrawn.json".into()],
        &f.key,
        None,
        Some(&withdrawn),
        false,
        &[],
    );
    status_case(
        "agrees",
        vec![
            "--served".into(),
            "/fixture/withdrawn.json".into(),
            "--withdraw".into(),
            "a".repeat(64),
        ],
        &f.key,
        None,
        Some(&withdrawn),
        false,
        &["a".repeat(64)],
    );
    status_case(
        "from",
        vec![
            "--served".into(),
            "/fixture/withdrawn.json".into(),
            "--from".into(),
            "/fixture/prev.json".into(),
        ],
        &f.key,
        Some(&prev),
        Some(&withdrawn),
        false,
        &[],
    );
    status_case(
        "current",
        vec![
            "--served".into(),
            "/fixture/one.json".into(),
            "--withdraw".into(),
            "a".repeat(64),
        ],
        &f.key,
        None,
        Some(&one),
        false,
        &["a".repeat(64)],
    );
    status_case(
        "unmarked",
        vec![
            "--served".into(),
            "/fixture/two.json".into(),
            "--withdraw".into(),
            "a".repeat(64),
        ],
        &f.key,
        None,
        Some(&two),
        false,
        &["a".repeat(64)],
    );
    status_case(
        "foreign-signature",
        vec!["--served".into(), "/fixture/bad.json".into()],
        &f.key,
        None,
        Some(&bad),
        false,
        &[],
    );
    status_case(
        "release-requires-from",
        vec![],
        &look_path,
        None,
        None,
        false,
        &[],
    );
    status_case(
        "release-requires-list",
        vec!["--first".into()],
        &look_path,
        None,
        None,
        true,
        &[],
    );

    for (name, first, held_arg, dev, w) in [
        ("served-first", true, None, true, vec![]),
        (
            "served-append-same-source",
            false,
            Some(held.as_path()),
            true,
            vec![],
        ),
        (
            "served-withdraw",
            false,
            Some(held.as_path()),
            true,
            vec![T.into()],
        ),
        ("served-no-held", false, None, true, vec![]),
        (
            "served-first-with-held",
            true,
            Some(held.as_path()),
            true,
            vec![],
        ),
        ("served-first-withdraw", true, None, true, vec![T.into()]),
        ("served-dev-refused", true, None, false, vec![]),
    ] {
        let o = ServedOptions {
            key: &f.key,
            build: &f.build,
            held: held_arg,
            first,
            dev,
            withdraw: &w,
            at: T,
        };
        let mut args = vec![
            "--build".into(),
            "/fixture/build".into(),
            "--out".into(),
            "/output/envelope.json".into(),
            "--key".into(),
            "/fixture/throwaway.json".into(),
        ];
        if first {
            args.push("--first".into())
        }
        if dev {
            args.push("--dev".into())
        }
        if held_arg.is_some() {
            args.extend(["--held".into(), "/fixture/held.json".into()])
        }
        for x in &w {
            args.extend(["--withdraw".into(), x.clone()])
        }
        cases.push(json!({"name":name,"kind":"served","args":args,"files":{},"dirs":{},"public":f.public,"expected":expected(sign_served(&root,&o))}));
    }
    let mut files = serde_json::Map::new();
    let mut dirs = serde_json::Map::new();
    add_tree(&f.stage.path, "/fixture", &mut files, &mut dirs);
    files.insert(
        "/original/kernel/src/update.ts".into(),
        json!(fs::read(root.join("kernel/src/update.ts")).unwrap()),
    );
    let mut envelopes = vec![];
    for v in files.values() {
        if let Ok(raw) = String::from_utf8(serde_json::from_value::<Vec<u8>>(v.clone()).unwrap()) {
            if let Ok(e) = serde_json::from_str::<Value>(&raw) {
                if e["payload"].is_string() && e["sig"].is_string() {
                    envelopes.push(e)
                }
            }
        }
    }
    let mut signatures = vec![];
    for c in &cases {
        if c["expected"]["status"] == 0 {
            let e: Value =
                serde_json::from_str(c["expected"]["envelope"].as_str().unwrap()).unwrap();
            signatures.push(
                json!({"payload":e["payload"],"sig":e["sig"],"d":f.key_json["private"]["d"]}),
            );
            envelopes.push(e)
        }
    }
    let mut verifies = vec![];
    for e in &envelopes {
        for public in [&f.public, &other["public"], &anchor] {
            let key = json!([public["kty"], public["crv"], public["x"], public["y"]]).to_string();
            let valid = crate::release_artifacts::verify_envelope(&e.to_string(), public).is_ok();
            verifies.push(json!({"payload":e["payload"],"sig":e["sig"],"key":key,"ok":valid}));
        }
    }
    let mut digests = serde_json::Map::new();
    for bytes in files.values() {
        let bytes: Vec<u8> = serde_json::from_value(bytes.clone()).unwrap();
        digests.insert(STANDARD.encode(&bytes), json!(hash(bytes)));
    }
    for text in held_artifacts.scripts.values() {
        digests.insert(STANDARD.encode(text.as_bytes()), json!(hash(text)));
    }
    fs::write(stage.path.join("data.mjs"),format!("export default {};",json!({"status":status,"served":served,"gate":gate,"consumer":consumer,"cases":cases,"files":files,"dirs":dirs,"missing":[],"at":T,"signatures":signatures,"verifies":verifies,"digests":digests,"otherPublic":other["public"]}))).unwrap();
    let result = run_worker(&root, &stage.path, include_str!("oracle_harness.js"), 101);
    eprintln!(
        "complete original signing-source oracle: {} checks",
        result["results"][0]["checks"]
    );
    io_guard::Inputs::authorities(&root).unwrap();
}
