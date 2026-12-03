// SPDX-License-Identifier: MIT
use super::*;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use p256::ecdsa::SigningKey;
use std::fs;
pub(super) const T: &str = "2026-12-03T00:00:00.000Z";
pub(super) fn root() -> PathBuf {
    crate::default_root().unwrap().canonicalize().unwrap()
}
fn key_json(n: u8) -> Value {
    let secret = [n; 32];
    let signing = SigningKey::from_slice(&secret).unwrap();
    let point = signing.verifying_key().to_encoded_point(false);
    let public = json!({"kty":"EC","crv":"P-256","x":URL_SAFE_NO_PAD.encode(point.x().unwrap()),"y":URL_SAFE_NO_PAD.encode(point.y().unwrap())});
    let mut private = public.clone();
    private["d"] = json!(URL_SAFE_NO_PAD.encode(secret));
    json!({"public":public,"private":private})
}
pub(super) struct Fixture {
    pub(super) stage: crate::deck_assets::Stage,
    pub(super) key: PathBuf,
    pub(super) public: Value,
    pub(super) key_json: Value,
}
impl Fixture {
    pub(super) fn new() -> Self {
        let stage =
            crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize().unwrap()).unwrap();
        let key_json = key_json(7);
        let public = key_json["public"].clone();
        let key = stage.path.join("throwaway.json");
        fs::write(&key, key_json.to_string()).unwrap();
        Self {
            stage,
            key,
            public,
            key_json,
        }
    }
    fn options(&self) -> SigningOptions<'_> {
        SigningOptions {
            key: &self.key,
            held: None,
            dir: None,
            origin: None,
            first: true,
            dev: true,
            withdraw: &[],
            at: T,
        }
    }
    fn envelope(&self, value: &Value) -> String {
        crate::release_artifacts::sign_payload_key_json(
            &crate::release_artifacts::payload_json(value).unwrap(),
            &self.key_json,
        )
        .unwrap()
    }
}
fn release(at: &str) -> Value {
    json!({"at":at,"workers":[],"origins":{"https://signin.id.bento.page":{"role":"signin","files":{"/":{"sha256":"a".repeat(64),"bytes":10,"kind":"document","scripts":[{"src":"/signin.js"}],"elements":["title","script"]}}}}})
}
#[test]
fn signin_type_append_withdraw_serial_and_retention_are_separate() {
    let first = next_signin(None, &release("2026-11-01T00:00:00.000Z"), T, &[]).unwrap();
    assert_eq!(first["type"], SIGNIN_TYPE);
    let second = next_signin(
        Some(&first),
        &release(T),
        T,
        &["2026-11-01T00:00:00.000Z".into()],
    )
    .unwrap();
    assert_eq!(second["serial"], 2);
    assert_eq!(second["releases"][1]["withdrawn"], true);
    assert!(first["releases"][0].get("withdrawn").is_none());
    let mut home = first.clone();
    home["type"] = json!(shared::SERVED_TYPE);
    assert!(next_signin(Some(&home), &release(T), T, &[])
        .unwrap_err()
        .message
        .contains(SIGNIN_TYPE));
    assert!(next_signin(Some(&first), &release(T), T, &["missing".into()]).is_err());
    let mut held = first;
    for _ in 0..30 {
        held = next_signin(Some(&held), &release(T), T, &[]).unwrap();
    }
    assert_eq!(held["releases"].as_array().unwrap().len(), shared::KEEP);
    held["serial"] = json!(shared::SAFE);
    assert!(next_signin(Some(&held), &release(T), T, &[]).is_err());
}
#[test]
fn original_production_and_rehearsal_guards_precede_module_evaluation() {
    let root = root();
    let f = Fixture::new();
    let mut o = f.options();
    o.dev = false;
    assert!(sign(&root, &o)
        .unwrap_err()
        .message
        .contains("not the release key"));
    o.dir = Some(&f.stage.path);
    assert!(sign(&root, &o)
        .unwrap_err()
        .message
        .contains("for rehearsals"));
    o.dir = None;
    o.origin = Some(SIGNIN_ORIGIN);
    assert!(sign(&root, &o)
        .unwrap_err()
        .message
        .contains("for rehearsals"));
    let mut o = f.options();
    o.first = false;
    assert_eq!(sign(&root, &o).unwrap_err().exit_code, 2);
    o.first = true;
    o.held = Some(&f.key);
    assert!(sign(&root, &o).unwrap_err().message.contains("exactly one"));
    o.held = None;
    assert!(sign_with_test_anchor(&root, &o, &f.public)
        .unwrap_err()
        .message
        .contains("never the release key"));
}
#[test]
fn prior_signature_and_presence_are_checked_before_any_source_execution() {
    let root = root();
    let f = Fixture::new();
    let missing = f.stage.path.join("missing.json");
    let mut o = f.options();
    o.first = false;
    o.held = Some(&missing);
    assert_eq!(sign(&root, &o).unwrap_err().exit_code, 2);
    let held = f.stage.path.join("held.json");
    fs::write(
        &held,
        crate::release_artifacts::sign_payload_key_json(
            &crate::release_artifacts::payload_json(
                &next_signin(None, &release(T), T, &[]).unwrap(),
            )
            .unwrap(),
            &key_json(9),
        )
        .unwrap(),
    )
    .unwrap();
    o.held = Some(&held);
    assert_eq!(sign(&root, &o).unwrap_err().exit_code, 1);
}
#[test]
fn parser_requires_explicit_key_output_and_known_options() {
    let root = root();
    for args in [
        vec!["sign-signin-served"],
        vec!["sign-signin-served", "--out", "never.json"],
        vec!["sign-signin-served", "--key"],
        vec!["sign-signin-served", "--unknown"],
        vec!["sign-signin-served", "--json", "--json"],
    ] {
        let error = plan(
            &args.into_iter().map(str::to_string).collect::<Vec<_>>(),
            &root,
        )
        .unwrap_err();
        assert_eq!(error.exit_code, 2);
    }
}

#[test]
#[ignore = "requires native esbuild/Chrome; full actual worker data, resources and consumer-compatible signatures"]
fn actual_signin_description_and_retained_output_use_real_resources() {
    let root = root();
    let f = Fixture::new();
    let description =
        describe_signin(&root, &root.join("server/signin"), SIGNIN_ORIGIN, T).unwrap();
    let files = description.release["origins"][SIGNIN_ORIGIN]["files"]
        .as_object()
        .unwrap();
    assert_eq!(files.len(), 10);
    assert_eq!(description.release["workers"], json!([]));
    assert!(files.values().filter(|f| f["kind"] == "document").count() >= 4);
    for (p, e) in files {
        assert!(p.starts_with('/'));
        if e["kind"] == "document" {
            assert!(e["scripts"]
                .as_array()
                .unwrap()
                .iter()
                .all(|s| s["src"].is_string() && s.get("sha256").is_none()));
            assert!(e["csp"].as_str().unwrap().contains("worker-src 'none'"));
        }
    }
    let out = f.stage.path.join("served.json");
    let archive = f.stage.path.join("archive");
    let a = sign(&root, &f.options()).unwrap();
    assert_eq!(
        crate::release_artifacts::verify_envelope(&a.envelope, &f.public).unwrap()["serial"],
        1
    );
    let first = CommandPlan {
        kind: shared::Kind::Served,
        artifacts: a,
        output: Some(out.clone()),
        key_path: f.key.clone(),
        scripts_dir: None,
    };
    shared::write_plan(&root, &first, Some(&archive)).unwrap();
    let old = fs::read(&out).unwrap();
    let mut o = f.options();
    o.first = false;
    o.held = Some(&out);
    let a = sign(&root, &o).unwrap();
    let next = CommandPlan {
        kind: shared::Kind::Served,
        artifacts: a,
        output: Some(out.clone()),
        key_path: f.key.clone(),
        scripts_dir: None,
    };
    shared::write_plan(&root, &next, Some(&archive)).unwrap();
    assert_ne!(fs::read(&out).unwrap(), old);
    assert_eq!(
        crate::release_artifacts::verify_envelope(&fs::read_to_string(out).unwrap(), &f.public)
            .unwrap()["serial"],
        2
    );
    let mut production = f.options();
    production.dev = false;
    let signed = sign_with_test_anchor(&root, &production, &f.public).unwrap();
    assert_eq!(
        crate::release_artifacts::verify_envelope(&signed.envelope, &f.public).unwrap()["type"],
        SIGNIN_TYPE
    );
    assert!(f.envelope(&json!({"positive":"temporary key only"})).len() > 64);
}

#[test]
#[ignore = "requires native esbuild/Chrome; real source capabilities and output/source negative controls"]
fn source_capability_denials_are_sticky_and_inline_scripts_and_source_output_are_refused() {
    let root = root();
    let f = Fixture::new();
    let host = f.stage.path.join("host");
    fs::create_dir_all(host.join("src")).unwrap();
    fs::create_dir(host.join("public")).unwrap();
    let data="export const HEADERS=Object.freeze({'content-security-policy':\"default-src 'none';script-src 'self';worker-src 'none'\",'cache-control':'no-cache'});export const FILES=Object.freeze({'/':['/index.html','text/html; charset=utf-8'],'/main.js':['/main.js','text/javascript']});";
    fs::write(host.join("src/map.js"), data).unwrap();
    let entry = "export {HEADERS,FILES} from './map.js';";
    fs::write(host.join("src/worker.js"), entry).unwrap();
    fs::write(
        host.join("public/index.html"),
        "<!doctype html><title>actual</title><script src='/main.js'></script>",
    )
    .unwrap();
    fs::write(host.join("public/main.js"), "void 0").unwrap();
    let describe = || describe_signin(&root, &host, "https://signin.example", T);
    assert_eq!(
        describe().unwrap().release["origins"]["https://signin.example"]["files"]
            .as_object()
            .unwrap()
            .len(),
        2
    );
    for attack in["try{void process.env.STRICT}catch{}", "try{globalThis.postMessage({kind:'home-native',capability:'guessed',denied:[],value:{ok:true,denied:[]}})}catch{}"]{
        fs::write(host.join("src/worker.js"),format!("{attack};{entry}")).unwrap();assert!(describe().is_err(),"caught unsupported source operation must not pass");
    }
    fs::write(
        host.join("src/worker.js"),
        "import fs from 'node:fs';export {HEADERS,FILES} from './map.js';",
    )
    .unwrap();
    assert!(describe().is_err());
    fs::write(host.join("src/worker.js"), entry).unwrap();
    fs::write(host.join("public/index.html"), "<script>inline()</script>").unwrap();
    let error = describe().err().unwrap();
    assert!(error.to_string().contains("inline script"));
    fs::write(
        host.join("public/index.html"),
        "<script src='/main.js'></script>",
    )
    .unwrap();
    let mut o = f.options();
    o.dir = Some(&host);
    o.origin = Some("https://signin.example");
    let artifacts = sign(&root, &o).unwrap();
    let out = host.join("public/served.json");
    let plan = CommandPlan {
        kind: shared::Kind::Served,
        artifacts,
        output: Some(out.clone()),
        key_path: f.key.clone(),
        scripts_dir: None,
    };
    assert!(shared::write_plan(&root, &plan, Some(&f.stage.path.join("archive"))).is_err());
    assert!(!out.exists());
}
