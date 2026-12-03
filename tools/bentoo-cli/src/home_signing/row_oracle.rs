// SPDX-License-Identifier: MIT
//! All unchanged ROWS assertion bodies from test-home-status-sign.mjs, executed
//! against freshly produced native results and four REAL native home builds.
//! This does not claim to migrate that rig's Node process/mutation supervisor.
use super::oracle::{add_tree, esbuild, original_bundles, run_worker};
use super::tests::*;
use super::*;

use std::fs;

fn build(root: &Path, stage: &Path, name: &str, library: &str, frame: &str) -> PathBuf {
    let artifacts = crate::home_web_build::compile(
        root,
        &crate::home_web_build::Options {
            dev: true,
            library_origin: Some(library.into()),
            frame_origin: Some(frame.into()),
            release_base: Some("http://127.0.0.1:9/releases/".into()),
            ..Default::default()
        },
    )
    .unwrap();
    let dir = stage.join(name);
    fs::create_dir(&dir).unwrap();
    for (path, bytes) in artifacts.files {
        let out = dir.join(path);
        fs::create_dir_all(out.parent().unwrap()).unwrap();
        fs::write(out, bytes).unwrap();
    }
    dir
}
fn write(f: &Fixture, name: &str, value: &Value, key: &Value) -> PathBuf {
    let p = f.stage.path.join(name);
    let e = crate::release_artifacts::sign_payload_key_json(
        &crate::release_artifacts::payload_json(value).unwrap(),
        key,
    )
    .unwrap();
    fs::write(&p, e).unwrap();
    p
}
fn public_key_id(public: &Value) -> String {
    json!([public["kty"], public["crv"], public["x"], public["y"]]).to_string()
}
#[test]
#[ignore = "requires native esbuild/Chrome; four real home builds and every unchanged original status ROWS assertion"]
fn original_status_rows_use_real_builds_and_fresh_native_signer_results() {
    assert!(
        std::env::var_os("BENTO_MUTANT_ANCHORS").is_none(),
        "this test admits the original baseline rows; mutation supervisor remains unported"
    );
    let root = root();
    io_guard::Inputs::authorities(&root).unwrap();
    let original = fs::read_to_string(root.join("scripts/test-home-status-sign.mjs"))
        .unwrap()
        .replace("\r\n", "\n");
    assert_eq!(
        hash(&original),
        "611202fa6d09e3bfbb3fd48f65e48877d287c8b51ca3bfc74049b8a0012d9d26",
        "whole original rig source drift"
    );
    let start = original.find("const ROWS = {").unwrap();
    let end = original[start..].find("\n}\n\nif (!process.argv").unwrap() + start + 2;
    let rows = &original[start..end];
    let f = Fixture::new();
    let mut rels = vec![];
    let mut ids = vec![];
    let mut build_dirs = vec![];
    for (name, library, frame, time) in [
        (
            "A",
            "http://127.0.0.1:1",
            "http://localhost:1",
            "2026-11-23T00:00:00.000Z",
        ),
        (
            "B",
            "http://127.0.0.1:1",
            "http://localhost:2",
            "2026-11-28T00:00:00.000Z",
        ),
        (
            "A2",
            "http://127.0.0.1:2",
            "http://localhost:1",
            "2026-12-02T00:00:00.000Z",
        ),
        ("C", "http://127.0.0.1:1", "http://localhost:3", T),
    ] {
        let dir = build(&root, &f.stage.path, name, library, frame);
        let info: Value =
            serde_json::from_slice(&fs::read(dir.join("build.json")).unwrap()).unwrap();
        ids.push(info["offline"]["build"].as_str().unwrap().to_string());
        rels.push(describe_build(&dir, time).unwrap().release);
        build_dirs.push(dir);
    }
    let (a, b, a2, c) = (&rels[0], &rels[1], &rels[2], &rels[3]);
    let list1 = next_served(None, a, T, &[]).unwrap();
    let list2 = next_served(Some(&list1), b, T, &[]).unwrap();
    let list2w = next_served(Some(&list1), b, T, &[a["at"].as_str().unwrap().into()]).unwrap();
    let list3 = next_served(
        Some(&list2),
        a2,
        T,
        &[
            a["at"].as_str().unwrap().into(),
            b["at"].as_str().unwrap().into(),
        ],
    )
    .unwrap();
    let list4 = next_served(
        Some(&next_served(Some(&list2), a2, T, &[]).unwrap()),
        c,
        T,
        &[
            a["at"].as_str().unwrap().into(),
            b["at"].as_str().unwrap().into(),
        ],
    )
    .unwrap();
    let mut two = list2w.clone();
    let origins = two["releases"][1]["origins"].as_object_mut().unwrap();
    let lib = origins
        .values_mut()
        .find(|v| v["role"] == "library")
        .unwrap();
    lib["files"]["/"]["scripts"]
        .as_array_mut()
        .unwrap()
        .push(json!({"sha256":"e".repeat(64)}));
    let evil = key_json(9);
    let evil_path = f.stage.path.join("evil.json");
    fs::write(&evil_path, evil.to_string()).unwrap();
    let mut source = io_guard::Inputs::new();
    let anchor = source.public_anchor(&root).unwrap();
    let look = json!({"public":anchor,"private":evil["private"]});
    let look_path = f.stage.path.join("release-lookalike.json");
    fs::write(&look_path, look.to_string()).unwrap();
    for (name, value, key) in [
        ("list1.json", &list1, &f.key_json),
        ("list2.json", &list2, &f.key_json),
        ("list2w.json", &list2w, &f.key_json),
        ("list2w-evil.json", &list2w, &evil),
        ("list3-shared.json", &list3, &f.key_json),
        ("list4-shared-older.json", &list4, &f.key_json),
        ("list2w-two-scripts.json", &two, &f.key_json),
        (
            "not-a-list.json",
            &json!({"app":"bento-home-status","seq":1,"withdrawn":[]}),
            &f.key_json,
        ),
    ] {
        write(&f, name, value, key);
    }
    let prev = json!({"app":"bento-home-status","seq":7,"at":T,"withdrawn":[ids[0]]});
    let forged = json!({"app":"bento-home-status","seq":900,"at":T,"withdrawn":[]});
    write(&f, "prev.json", &prev, &f.key_json);
    write(&f, "prev-evil.json", &forged, &evil);
    let vpath = |name: &str| format!("/fixture/{name}");
    let w = |s: &str| s.to_string();
    let mut requests: Vec<(Vec<String>, PathBuf)> = vec![];
    let mut add = |args: Vec<String>, key: &Path| requests.push((args, key.into()));
    add(vec![w("--served"), vpath("list2w.json")], &f.key);
    add(
        vec![
            w("--served"),
            vpath("list2w.json"),
            w("--withdraw"),
            ids[0].clone(),
        ],
        &f.key,
    );
    add(
        vec![
            w("--served"),
            vpath("list2w-evil.json"),
            w("--withdraw"),
            ids[0].clone(),
        ],
        &f.key,
    );
    add(vec![w("--served"), vpath("list2.json")], &f.key);
    add(
        vec![
            w("--served"),
            vpath("list2w.json"),
            w("--from"),
            vpath("prev.json"),
        ],
        &f.key,
    );
    add(
        vec![
            w("--served"),
            vpath("list1.json"),
            w("--withdraw"),
            ids[0].clone(),
        ],
        &f.key,
    );
    add(
        vec![
            w("--served"),
            vpath("list2.json"),
            w("--withdraw"),
            ids[0].clone(),
        ],
        &f.key,
    );
    add(
        vec![
            w("--served"),
            vpath("list2w.json"),
            w("--withdraw"),
            ids[0].clone(),
            w("--withdraw"),
            "c".repeat(64),
        ],
        &f.key,
    );
    add(
        vec![w("--first"), w("--withdraw"), ids[0].clone()],
        &look_path,
    );
    add(
        vec![
            w("--first"),
            w("--served"),
            vpath("list2w.json"),
            w("--withdraw"),
            ids[0].clone(),
        ],
        &look_path,
    );
    add(
        vec![
            w("--served"),
            vpath("list3-shared.json"),
            w("--withdraw"),
            ids[1].clone(),
        ],
        &f.key,
    );
    add(vec![w("--served"), vpath("list3-shared.json")], &f.key);
    add(
        vec![
            w("--served"),
            vpath("list3-shared.json"),
            w("--withdraw"),
            ids[1].clone(),
            w("--withdraw"),
            ids[0].clone(),
        ],
        &f.key,
    );
    add(
        vec![
            w("--served"),
            vpath("list4-shared-older.json"),
            w("--withdraw"),
            ids[1].clone(),
        ],
        &f.key,
    );
    add(
        vec![
            w("--served"),
            vpath("list4-shared-older.json"),
            w("--withdraw"),
            ids[1].clone(),
            w("--withdraw"),
            ids[0].clone(),
        ],
        &f.key,
    );
    add(
        vec![
            w("--served"),
            vpath("list2w.json"),
            w("--withdraw"),
            ids[0].clone(),
        ],
        &look_path,
    );
    add(
        vec![
            w("--first"),
            w("--served"),
            vpath("list2w.json"),
            w("--withdraw"),
            ids[0].clone(),
        ],
        &look_path,
    );
    add(
        vec![
            w("--first"),
            w("--from"),
            vpath("prev.json"),
            w("--served"),
            vpath("list2w.json"),
            w("--withdraw"),
            ids[0].clone(),
        ],
        &f.key,
    );
    add(
        vec![
            w("--served"),
            vpath("list2w.json"),
            w("--withdraw"),
            ids[0].clone(),
        ],
        &f.key,
    );
    add(
        vec![
            w("--served"),
            vpath("list2w.json"),
            w("--withdraw"),
            ids[0].clone(),
            w("--from"),
            vpath("prev-evil.json"),
        ],
        &f.key,
    );
    add(vec![w("--served"), vpath("not-a-list.json")], &f.key);
    add(
        vec![
            w("--served"),
            vpath("list2w-two-scripts.json"),
            w("--withdraw"),
            ids[0].clone(),
        ],
        &f.key,
    );

    let mut cases = vec![];
    let mut envelopes = vec![];
    for (args, key) in requests {
        let opt = |name: &str| args.windows(2).find(|a| a[0] == name).map(|a| a[1].clone());
        let resolve = |s: String| f.stage.path.join(s.strip_prefix("/fixture/").unwrap());
        let from = opt("--from").map(resolve);
        let served = opt("--served").map(resolve);
        let withdraw = args
            .windows(2)
            .filter(|a| a[0] == "--withdraw")
            .map(|a| a[1].clone())
            .collect::<Vec<_>>();
        let result = sign_status(
            &root,
            &StatusOptions {
                key: &key,
                from: from.as_deref(),
                served: served.as_deref(),
                first: args.iter().any(|a| a == "--first"),
                seq: None,
                withdraw: &withdraw,
                at: T,
            },
        );
        let response = match result {
            Ok(a) => {
                let out = f
                    .stage
                    .path
                    .join(format!("native-output-{}.json", cases.len()));
                use std::io::Write;
                let mut file = fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&out)
                    .unwrap();
                file.write_all(a.envelope.as_bytes()).unwrap();
                file.sync_all().unwrap();
                let text = fs::read_to_string(out).unwrap();
                assert!(crate::release_artifacts::verify_envelope(&text, &f.public).is_ok());
                envelopes.push(serde_json::from_str::<Value>(&text).unwrap());
                json!({"status":0,"out":text,"err":a.warnings.join("\n")})
            }
            Err(e) => json!({"status":e.exit_code,"out":null,"err":e.message}),
        };
        cases.push(json!({"args":args,"key":if key==look_path{vpath("release-lookalike.json")}else{vpath("throwaway.json")},"response":response}));
    }
    let stage = crate::frontend::Stage::new().unwrap();
    let tools = crate::deps::prepare(&root).unwrap();
    let _ = original_bundles(&root, &stage.path, &tools.esbuild);
    let mut files = serde_json::Map::new();
    let mut dirs = serde_json::Map::new();
    add_tree(&f.stage.path, "/fixture", &mut files, &mut dirs);
    files.insert(
        "/original/kernel/src/update.ts".into(),
        json!(fs::read(root.join("kernel/src/update.ts")).unwrap()),
    );
    for name in ["prev.json", "prev-evil.json"] {
        let e: Value = serde_json::from_slice(&fs::read(f.stage.path.join(name)).unwrap()).unwrap();
        envelopes.push(e);
    }
    let mut signatures = vec![];
    let mut verifies = vec![];
    for e in &envelopes {
        for key in [&f.key_json, &evil] {
            let raw = e.to_string();
            if crate::release_artifacts::verify_envelope(&raw, &key["public"]).is_ok() {
                signatures
                    .push(json!({"payload":e["payload"],"sig":e["sig"],"d":key["private"]["d"]}));
            }
            verifies.push(json!({"payload":e["payload"],"sig":e["sig"],"key":public_key_id(&key["public"]),"ok":crate::release_artifacts::verify_envelope(&raw,&key["public"]).is_ok()}));
        }
    }
    let fixtures = json!({"relA":a,"relB":b,"relA2":a2,"relC":c,"idA":ids[0],"idB":ids[1],"idA2":ids[2],"idC":ids[3],"list1":list1,"list2":list2,"list2w":list2w,"list3":list3,"list4":list4,"KEY":vpath("throwaway.json"),"EVIL":vpath("evil.json"),"RELEASE_LOOKALIKE":vpath("release-lookalike.json"),"L1":vpath("list1.json"),"L2":vpath("list2.json"),"L2W":vpath("list2w.json"),"L2W_EVIL":vpath("list2w-evil.json"),"L3":vpath("list3-shared.json"),"L4":vpath("list4-shared-older.json"),"L2W_TWO":vpath("list2w-two-scripts.json"),"NOT_A_LIST":vpath("not-a-list.json")});
    fs::write(stage.path.join("data.mjs"),format!("export default {};",json!({"files":files,"dirs":dirs,"signatures":signatures,"verifies":verifies,"missing":[],"fixtures":fixtures,"cases":cases,"at":T}))).unwrap();
    let declarations = fixtures
        .as_object()
        .unwrap()
        .keys()
        .map(|k| format!("const {k}=config.fixtures.{k};"))
        .collect::<String>();
    let harness = format!(
        "{}\n{declarations}\n{rows}\n{}",
        include_str!("row_harness_start.js"),
        include_str!("row_harness_end.js")
    );
    // This harness imports the original sign-payload module, whose transformed
    // standard-library specifiers still need the same finite aliases.
    let entry = stage.path.join("rows.mjs");
    fs::write(&entry, harness).unwrap();
    let output = stage.path.join("rows.bundle.mjs");
    let mut args = vec![
        "--bundle".into(),
        "--format=esm".into(),
        "--platform=browser".into(),
        "--log-level=warning".into(),
    ];
    for n in ["fs", "path", "url", "os", "crypto"] {
        args.push(format!(
            "--alias:node:{n}={}",
            stage.path.join(format!("{n}.mjs")).display()
        ));
    }
    esbuild(&tools.esbuild, &entry, &output, &args);
    let source = fs::read_to_string(output).unwrap();
    let result = run_worker(&root, &stage.path, &source, 30);
    eprintln!("unchanged original home-status ROWS: {} checks,22 fresh native executions,4 real home builds",result["results"][0]["checks"]);
    io_guard::Inputs::authorities(&root).unwrap();
    let _ = build_dirs;
}
