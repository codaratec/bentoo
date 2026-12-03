// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
use super::*;
use crate::browser::Browser;
use serde_json::{json, Value};
use std::{collections::BTreeMap, fs, path::PathBuf};
fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}
fn driver(browser: &Browser, stage: &Path) -> crate::browser::Page {
    let file = stage.join("driver.html");
    fs::write(
        &file,
        "<!doctype html><meta charset=utf-8><title>owned native home policy</title>",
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
#[test]
fn home_template_and_inline_byte_contract() {
    assert_eq!(inputs::canonical_template(b"a\r\nb").unwrap(), "a\nb");
    assert!(inputs::canonical_template(b"a\rb").is_err());
    assert_eq!(
        compiler::inline_javascript("  '</ScRiPt><!--<SCRIPT'  \n").unwrap(),
        "'<\\/ScRiPt>\\x3C!--\\x3CSCRIPT'"
    );
    let value = json!({"a":[1e20,1e-7,"\u{4e2d}\u{6587} 😀",{},[]]});
    assert_eq!(
        serde_json::from_str::<Value>(&render::pretty(&value).unwrap()).unwrap(),
        value
    );
}
#[test]
#[ignore = "requires native Chrome and verified native Go esbuild, no Node"]
fn home_actual_ten_output_core() {
    let options = Options {
        dev: true,
        frame_origin: Some("https://frame.example.org".into()),
        ..Options::default()
    };
    let mut prepared = build::Prepared::new(&root(), &options, false).unwrap();
    let rendered = prepared.render(false).unwrap();
    assert_eq!(rendered.files.len(), 10);
    oracle::compare(
        &mut prepared,
        &rendered,
        &[
            "--dev".into(),
            "--frame-origin".into(),
            "https://frame.example.org".into(),
        ],
    )
    .unwrap();
    for path in ["library/index.html", "library/sw.js"] {
        let mut mutant = render::Rendered {
            files: rendered.files.clone(),
            info: rendered.info.clone(),
            bundles: rendered.bundles.clone(),
        };
        mutant
            .files
            .get_mut(path)
            .unwrap()
            .extend_from_slice(if path.ends_with(".html") {
                b"\n<!-- valid markup outside all document data -->\n"
            } else {
                b"\n// extra worker bytes\n"
            });
        assert!(
            oracle::compare(
                &mut prepared,
                &mutant,
                &[
                    "--dev".into(),
                    "--frame-origin".into(),
                    "https://frame.example.org".into()
                ]
            )
            .is_err(),
            "whole-byte oracle accepted an outside-body artifact mutation at {path}"
        );
    }
    assert!(rendered.info["libraryPolicy"]
        .as_str()
        .unwrap()
        .contains("trusted-types bento-sw"));
    for item in rendered.info["offline"]["precache"].as_array().unwrap() {
        let path = item["path"].as_str().unwrap();
        let file = if path == "/" {
            "library/index.html".to_string()
        } else {
            format!("library{path}")
        };
        assert_eq!(
            inputs::hash(&rendered.files[&file]),
            item["sha256"].as_str().unwrap()
        );
    }
    prepared.recheck().unwrap();
}
#[test]
#[ignore = "requires native Chrome and verified native Go esbuild; full identity/live/savecap original output parity"]
fn home_all_reviewed_development_modes_original_bytes() {
    let root = root();
    let stage =
        crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize().unwrap()).unwrap();
    let key = p256::ecdsa::SigningKey::random(&mut p256::elliptic_curve::rand_core::OsRng);
    let point = key.verifying_key().to_encoded_point(false);
    use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
    let pins = json!({"native-test":URL_SAFE_NO_PAD.encode(point.as_bytes())});
    let file = stage.path.join("directory-public.json");
    fs::write(&file, pins.to_string()).unwrap();
    let options = Options {
        dev: true,
        identity: true,
        directory_keys: Some(file),
        live: true,
        sync_origin: Some("ws://127.0.0.1:9".into()),
        save_cap: Some("0x1000".into()),
        frame_origin: Some("https://frame.example.org".into()),
        ..Options::default()
    };
    let mut prepared = build::Prepared::new(&root, &options, false).unwrap();
    assert_eq!(prepared.model["identityPort"], true);
    assert_eq!(prepared.model["saveCap"], 4096);
    let rendered = prepared.render(false).unwrap();
    oracle::compare(
        &mut prepared,
        &rendered,
        &[
            "--dev",
            "--identity",
            "--directory-keys",
            "/inputs/directory",
            "--live",
            "--sync-origin",
            "ws://127.0.0.1:9",
            "--save-cap",
            "0x1000",
            "--frame-origin",
            "https://frame.example.org",
        ]
        .map(String::from),
    )
    .unwrap();
    assert!(rendered.info["libraryPolicy"]
        .as_str()
        .unwrap()
        .contains("https://id.bento.page"));
    assert!(!rendered.info["framePolicy"]
        .as_str()
        .unwrap()
        .contains("id.bento.page"));
    assert!(rendered.info["framePolicy"]
        .as_str()
        .unwrap()
        .contains("ws://127.0.0.1:9 http://127.0.0.1:9"));
    // The actual native Go compiler consumes this real generated public-data
    // module; the full original pin helper then exercises production identity
    // conditions, including origin and test/production collision refusals.
    let entry = prepared
        .compiler
        .generated(
            "native-public-directory.ts",
            &format!("export const DIRECTORY_KEYS={pins};"),
        )
        .unwrap();
    let module = prepared.compiler.bundle(&entry, &json!({}), true).unwrap();
    let safe = policy::directory_data_module(&mut prepared.page, &module.javascript).unwrap();
    let fixture = "home/fixtures/gate1/real/slides-1.2.10/history.json";
    let mut data = policy::Data {
        args: vec![
            "--frame-origin".into(),
            "https://frame.example.org".into(),
            "--history".into(),
            format!("/repo/{fixture}"),
            "--identity".into(),
        ],
        files: BTreeMap::from([
            (
                format!("/repo/{fixture}"),
                prepared.model["historyTexts"][0].as_str().unwrap().into(),
            ),
            (
                "/repo/home/webext/src/release.js".into(),
                prepared
                    .snapshot
                    .source("home/webext/src/release.js")
                    .unwrap(),
            ),
        ]),
        directory_present: true,
    };
    let prod = policy::evaluate(
        &mut prepared.page,
        &prepared.snapshot,
        &data,
        Some(&prepared.verifier),
        Some(&safe),
        policy::Phase::Complete,
    )
    .unwrap();
    assert_eq!(prod["model"]["identityPort"], false);
    assert_eq!(
        prod["model"]["directoryKeySource"],
        "kernel/src/directory-keys.ts"
    );
    build::directory_points(&prod["model"]["directoryKeys"]).unwrap();
    data.args
        .extend(["--library-origin".into(), "https://other.example".into()]);
    assert!(policy::evaluate(
        &mut prepared.page,
        &prepared.snapshot,
        &data,
        Some(&prepared.verifier),
        Some(&safe),
        policy::Phase::IdentityOptions
    )
    .is_err());
    data.args.truncate(5);
    data.args.extend([
        "--identity".into(),
        "--dev".into(),
        "--directory-keys".into(),
        "/inputs/directory".into(),
    ]);
    data.files
        .insert("/inputs/directory".into(), pins.to_string());
    assert!(
        policy::evaluate(
            &mut prepared.page,
            &prepared.snapshot,
            &data,
            Some(&prepared.verifier),
            Some(&safe),
            policy::Phase::Complete
        )
        .is_err(),
        "production directory key was accepted by the identity port"
    );
    prepared.recheck().unwrap();
}
#[test]
#[ignore = "requires native Chrome and verified native Go esbuild; real owned CLI build/rebuild/check"]
fn home_public_owned_build_repeat_and_readonly_check() {
    let root = root();
    let name = format!(
        "test-public-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    );
    let mut options = Options {
        workspace: Some(name),
        dev: true,
        frame_origin: Some("https://frame.example.org".into()),
        check: true,
        ..Options::default()
    };
    let check = super::build(&root, &options).unwrap();
    let target = PathBuf::from(check.output.unwrap());
    assert!(!target.exists());
    assert!(check.files.is_empty());
    options.check = false;
    let fresh = super::build(&root, &options).unwrap();
    assert_eq!(fresh.files.len(), 10);
    assert_eq!(fresh.publication["mode"], "fresh-directory-no-replace");
    let before = output::FILES
        .iter()
        .map(|p| {
            (
                p.to_string(),
                inputs::hash(inputs::read(&target.join(p), 128 * 1024 * 1024).unwrap()),
            )
        })
        .collect::<BTreeMap<_, _>>();
    options.workspace = None;
    options.out = Some(target.clone());
    let repeated = super::build(&root, &options).unwrap();
    assert_eq!(repeated.files.len(), 10);
    assert_eq!(
        repeated.publication["mode"],
        if cfg!(windows) {
            "windows-pinned-in-place/1"
        } else {
            "linux-retaining-exchange/1"
        }
    );
    options.check = true;
    let checked = super::build(&root, &options).unwrap();
    assert!(checked.files.is_empty());
    assert_eq!(checked.publication["mode"], "read-only-check");
    for (p, want) in before {
        assert_eq!(
            inputs::hash(inputs::read(&target.join(p), 128 * 1024 * 1024).unwrap()),
            want
        )
    }
}
#[test]
fn home_source_graph_membership_controls() {
    let parent = std::env::temp_dir().canonicalize().unwrap();
    let stage = crate::deck_assets::owned_stage(&parent).unwrap();
    fs::write(stage.path.join("foo.js"), b"export const v=1").unwrap();
    let before = inputs::test_directory_manifest(&stage.path).unwrap();
    fs::write(stage.path.join("foo.ts"), b"export const v=2").unwrap();
    assert_ne!(
        before,
        inputs::test_directory_manifest(&stage.path).unwrap()
    );
    fs::remove_file(stage.path.join("foo.ts")).unwrap();
    assert_eq!(
        before,
        inputs::test_directory_manifest(&stage.path).unwrap()
    );
    let source = stage.path.join("source");
    fs::create_dir(&source).unwrap();
    fs::write(source.join("entry.ts"), "import './foo';").unwrap();
    fs::write(source.join("foo.js"), "export const n=1;").unwrap();
    let snapshot = inputs::test_tree(&stage.path).unwrap();
    snapshot.recheck().unwrap();
    fs::write(source.join("foo.ts"), "export const n=2;").unwrap();
    assert!(
        snapshot.recheck().is_err(),
        "extension-priority insertion escaped source snapshot recheck"
    );
    fs::remove_file(source.join("foo.ts")).unwrap();
    snapshot.recheck().unwrap();
    fs::remove_file(source.join("foo.js")).unwrap();
    assert!(
        snapshot.recheck().is_err(),
        "removed dependency escaped snapshot recheck"
    );
    fs::create_dir(stage.path.join(".ignored")).unwrap();
    assert_ne!(
        before,
        inputs::test_directory_manifest(&stage.path).unwrap()
    );
}
#[test]
#[ignore = "requires native Chrome and verified native Go esbuild, no Node"]
fn home_policy_real_signatures_and_transport_controls() {
    let root = root();
    let mut snapshot = inputs::Snapshot::capture(&root).unwrap();
    let native = crate::deps::verify_installed(&root).unwrap();
    let stage =
        crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize().unwrap()).unwrap();
    let mut compiler = compiler::Compiler::new(&snapshot, &native, &stage.path, false).unwrap();
    let entry=compiler.generated("native-policy.ts","export {Histories} from './home/web/src/verify.ts'; export {scanBlocks,markupProblems,startTags} from './kernel/src/gate1.ts';").unwrap();
    let verifier = compiler.bundle(&entry, &json!({}), true).unwrap();
    let vector = compiler
        .generated("native-vector.ts", "globalThis.vector=__VECTOR__;")
        .unwrap();
    let defs = json!({"__VECTOR__":["中文 </script><!--",1e20,1e-7,true,null,{"a":[1,2]}]});
    let service = compiler.bundle(&vector, &defs, false).unwrap();
    let cli = compiler.bundle_cli(&vector, &defs, false).unwrap();
    assert_eq!(
        service.original_compiler_text, cli.original_compiler_text,
        "native service/CLI emitted different bytes"
    );
    let browser = Browser::launch_with_proxy(&"127.0.0.1:9".parse().unwrap()).unwrap();
    let mut page = driver(&browser, &stage.path);
    let mut data = policy::Data {
        args: vec![
            "--dev".into(),
            "--frame-origin".into(),
            "https://frame.example.org".into(),
        ],
        files: BTreeMap::new(),
        directory_present: false,
    };
    let arguments = policy::evaluate(
        &mut page,
        &snapshot,
        &data,
        None,
        None,
        policy::Phase::Arguments,
    )
    .unwrap();
    assert_eq!(arguments["model"]["saveCap"], 0);
    let fixture = "home/fixtures/gate1/real/slides-1.2.10/history.json";
    let bytes = snapshot.take(fixture, 4 * 1024 * 1024).unwrap();
    data.files
        .insert(format!("/repo/{fixture}"), inputs::text(&bytes).unwrap());
    data.files.insert(
        "/repo/home/webext/src/release.js".into(),
        snapshot.source("home/webext/src/release.js").unwrap(),
    );
    let complete = policy::evaluate(
        &mut page,
        &snapshot,
        &data,
        Some(&verifier.javascript),
        None,
        policy::Phase::Complete,
    )
    .unwrap();
    assert_eq!(complete["model"]["identity"], false);
    let base = data.args.clone();
    for (extra, expected) in [
        (vec!["--save-cap", "0x1000"], 4096),
        (vec!["--save-cap", "1e3"], 1000),
    ] {
        data.args = base.clone();
        data.args.extend(extra.into_iter().map(String::from));
        assert_eq!(
            policy::evaluate(
                &mut page,
                &snapshot,
                &data,
                None,
                None,
                policy::Phase::Arguments
            )
            .unwrap()["model"]["saveCap"],
            expected
        );
    }
    for extra in [
        vec!["--save-cap", "0"],
        vec!["--save-cap", "1.5"],
        vec!["--save-cap", "NaN"],
        vec!["--save-cap", "Infinity"],
        vec!["--frame-origin", "https://run.bento.page"],
        vec!["--frame-origin", "https://frame.example.org/path"],
    ] {
        data.args = base.clone();
        data.args.extend(extra.into_iter().map(String::from));
        assert!(
            policy::evaluate(
                &mut page,
                &snapshot,
                &data,
                None,
                None,
                policy::Phase::Arguments
            )
            .is_err(),
            "invalid original argument accepted: {:?}",
            data.args
        );
    }
    for extra in [
        vec!["--identity"],
        vec!["--directory-keys", "/missing/unused"],
        vec!["--sync-origin", "wss://relay.example"],
        vec!["--live", "--sync-origin", "wss://user@relay.example"],
        vec!["--live", "--sync-origin", "wss://*.example"],
        vec!["--live", "--sync-origin", "wss://relay.example/path"],
        vec!["--live", "--sync-origin", "https://relay.example"],
    ] {
        data.args = base.clone();
        data.args.extend(extra.into_iter().map(String::from));
        assert!(
            policy::evaluate(
                &mut page,
                &snapshot,
                &data,
                Some(&verifier.javascript),
                None,
                policy::Phase::Complete
            )
            .is_err(),
            "original identity/live refusal accepted: {:?}",
            data.args
        );
    }
    data.args = base.clone();
    data.args.extend([
        "--live".into(),
        "--sync-origin".into(),
        "ws://127.0.0.1:9".into(),
    ]);
    let live = policy::evaluate(
        &mut page,
        &snapshot,
        &data,
        Some(&verifier.javascript),
        None,
        policy::Phase::Complete,
    )
    .unwrap();
    assert_eq!(
        live["model"]["syncOrigins"],
        json!({"ws":"ws://127.0.0.1:9","http":"http://127.0.0.1:9"})
    );
    data.args = base.clone();
    data.args.extend([
        "--history".into(),
        format!("/repo/{fixture}"),
        "--history".into(),
        format!("/repo/{fixture}"),
    ]);
    assert!(
        policy::evaluate(
            &mut page,
            &snapshot,
            &data,
            Some(&verifier.javascript),
            None,
            policy::Phase::Histories
        )
        .is_err(),
        "duplicate app histories accepted"
    );
    data.args = base;
    let mut envelope: Value = serde_json::from_slice(&bytes).unwrap();
    envelope["sig"] = json!("A".repeat(86));
    data.files
        .insert(format!("/repo/{fixture}"), envelope.to_string());
    assert!(policy::evaluate(
        &mut page,
        &snapshot,
        &data,
        Some(&verifier.javascript),
        None,
        policy::Phase::Histories
    )
    .is_err());
    for source in [
        "Object.getPrototypeOf(self).postMessage.call(self,{ok:true,denied:[],state:'value',value:{fake:'x'}});await new Promise(()=>{});export const DIRECTORY_KEYS={};",
        "try{Object.getPrototypeOf(self).postMessage.call(self,{ok:true,denied:[],state:'none'})}catch{}export const DIRECTORY_KEYS={};",
        "try{self.postMessage({ok:true,denied:[],state:'none'})}catch{}export const DIRECTORY_KEYS={};",
    ].into_iter().enumerate() { let result=policy::directory_data_module(&mut page,source.1); assert!(result.is_err(),"forged module completion {} was accepted: {:?}",source.0,result); }
    assert_eq!(
        policy::directory_data_module(&mut page, "export const DIRECTORY_KEYS=null;").unwrap(),
        "export {};"
    );
    snapshot.recheck().unwrap();
}
