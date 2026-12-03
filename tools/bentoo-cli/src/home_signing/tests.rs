// SPDX-License-Identifier: MIT
use super::*;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use p256::ecdsa::SigningKey;
use std::fs;
pub(super) const T: &str = "2026-12-03T00:00:00.000Z";
pub(super) fn root() -> PathBuf {
    crate::default_root().unwrap().canonicalize().unwrap()
}
pub(super) struct Fixture {
    pub(super) stage: crate::frontend::Stage,
    pub(super) key: PathBuf,
    pub(super) public: Value,
    pub(super) key_json: Value,
    pub(super) build: PathBuf,
}
impl Fixture {
    pub(super) fn new() -> Self {
        let stage = crate::frontend::Stage::new().unwrap();
        let key_json = key_json(7);
        let public = key_json["public"].clone();
        let key = stage.path.join("throwaway.json");
        fs::write(&key, key_json.to_string()).unwrap();
        let build = stage.path.join("build");
        fs::create_dir(&build).unwrap();
        for site in ["library", "frame"] {
            fs::create_dir(build.join(site)).unwrap();
        }
        fs::write(build.join("build.json"),json!({"dev":true,"testKey":false,"libraryOrigin":"http://127.0.0.1:5310","frameOrigin":"http://localhost:5311","serviceWorkers":["/sw.js"]}).to_string()).unwrap();
        fs::write(build.join("library/index.html"),"<!doctype html><html><head><title>😀</title><script>window.native='A';\r\n\0</script></head><body><template><b>hidden</b><template><p>also hidden</p></template></template><p data-x='>'>visible</p></body></html>").unwrap();
        fs::write(
            build.join("frame/frame.html"),
            "<!doctype html><main><script>window.native='frame'</script></main>",
        )
        .unwrap();
        fs::write(build.join("library/_headers"),"/*\n  Content-Security-Policy: first\n/\n  Content-Security-Policy: second\n  Cache-Control: no-store\n").unwrap();
        fs::write(build.join("frame/_headers"),"/frame.html\n  Content-Security-Policy: frame-only\n/frame\n  Cache-Control: no-cache\n").unwrap();
        fs::write(build.join("library/sw.js"), [0, 255, 13, 10]).unwrap();
        fs::write(build.join("library/_excluded"), "must not describe").unwrap();
        Self {
            stage,
            key,
            public,
            key_json,
            build,
        }
    }
    fn sign(&self, value: &Value) -> String {
        crate::release_artifacts::sign_payload_key_json(
            &crate::release_artifacts::payload_json(value).unwrap(),
            &self.key_json,
        )
        .unwrap()
    }
    fn status(&self) -> StatusOptions<'_> {
        StatusOptions {
            key: &self.key,
            from: None,
            served: None,
            first: false,
            seq: None,
            withdraw: &[],
            at: T,
        }
    }
    pub(super) fn served(&self) -> ServedOptions<'_> {
        ServedOptions {
            key: &self.key,
            build: &self.build,
            held: None,
            first: true,
            dev: true,
            withdraw: &[],
            at: T,
        }
    }
    pub(super) fn write(&self, name: &str, value: &Value) -> PathBuf {
        let p = self.stage.path.join(name);
        fs::write(&p, self.sign(value)).unwrap();
        p
    }
}
pub(super) fn key_json(n: u8) -> Value {
    let secret = [n; 32];
    let signing = SigningKey::from_slice(&secret).unwrap();
    let point = signing.verifying_key().to_encoded_point(false);
    let public = json!({"kty":"EC","crv":"P-256","x":URL_SAFE_NO_PAD.encode(point.x().unwrap()),"y":URL_SAFE_NO_PAD.encode(point.y().unwrap())});
    let mut private = public.clone();
    private["d"] = json!(URL_SAFE_NO_PAD.encode(secret));
    json!({"public":public,"private":private})
}
pub(super) fn release(id: &str, at: &str) -> Value {
    json!({"at":at,"workers":[],"origins":{"https://home.example":{"role":"library","files":{"/":{"sha256":"a".repeat(64),"bytes":10,"kind":"document","scripts":[{"sha256":id}],"elements":["script"]}}},"https://frame.example":{"role":"frame","files":{"/frame.html":{"sha256":"b".repeat(64),"bytes":4,"kind":"document","scripts":[],"elements":[]}}}}})
}
fn payload(raw: &str) -> Value {
    serde_json::from_str::<Value>(raw).unwrap()["payload"]
        .as_str()
        .map(|s| serde_json::from_str(s).unwrap())
        .unwrap()
}

#[test]
fn description_hashes_exact_bytes_normalizes_only_inline_scripts_and_keeps_alias_rules() {
    let f = Fixture::new();
    let d = describe_build(&f.build, T).unwrap();
    let lib = &d.release["origins"]["http://127.0.0.1:5310"]["files"];
    let frm = &d.release["origins"]["http://localhost:5311"]["files"];
    assert_eq!(
        lib["/"]["sha256"],
        hash(fs::read(f.build.join("library/index.html")).unwrap())
    );
    assert_eq!(lib["/"]["csp"], "first, second");
    assert_eq!(lib["/index.html"]["csp"], "first");
    assert_eq!(lib["/"]["cacheControl"], "no-store");
    assert!(lib.get("/_headers").is_none() && lib.get("/_excluded").is_none());
    assert_eq!(lib["/sw.js"]["bytes"], 4);
    assert_eq!(lib["/sw.js"]["kind"], "asset");
    assert!(frm.get("/frame").is_some() && frm.get("/").is_none());
    let text = "window.native='A';\n�";
    assert_eq!(lib["/"]["scripts"][0]["sha256"], hash(text));
    assert_eq!(d.inline_scripts[&hash(text)], text);
    assert_eq!(
        lib["/"]["elements"],
        json!(["title", "script", "template", "p"])
    );
    let mut seen = d.inputs.iter().map(|i| i.path.clone()).collect::<Vec<_>>();
    seen.sort();
    assert!(seen.contains(&f.build.join("library/_headers")));
    // A JS UTF-16 slice may split a surrogate inside a malformed, oversized
    // tag name. Rust JSON cannot represent that lone surrogate; never replace
    // it and sign a different element sequence silently.
    assert!(document_elements(&format!("<ab{}>", "😀".repeat(40))).is_err());
}
#[test]
fn append_withdraw_retention_duplicate_times_and_safe_serials_are_explicit() {
    let a = release(&"a".repeat(64), "2026-11-01T00:00:00.000Z");
    let b = release(&"b".repeat(64), T);
    let one = next_served(None, &a, T, &[]).unwrap();
    let two = next_served(Some(&one), &b, T, &[a["at"].as_str().unwrap().into()]).unwrap();
    assert_eq!(two["serial"], 2);
    assert_eq!(two["releases"][1]["withdrawn"], true);
    assert!(one["releases"][0].get("withdrawn").is_none());
    assert!(next_served(Some(&one), &b, T, &["missing".into()]).is_err());
    let mut duplicated = one.clone();
    duplicated["releases"] = json!([a.clone(), a.clone()]);
    assert!(next_served(
        Some(&duplicated),
        &b,
        T,
        &[a["at"].as_str().unwrap().into()]
    )
    .is_err());
    let mut held = one;
    for i in 0..30 {
        held = next_served(
            Some(&held),
            &release(&"c".repeat(64), &format!("at-{i}")),
            T,
            &[],
        )
        .unwrap();
    }
    assert_eq!(held["releases"].as_array().unwrap().len(), KEEP);
    assert_eq!(held["serial"], 31);
    held["serial"] = json!(SAFE);
    assert!(next_served(Some(&held), &b, T, &[]).is_err());
    held["type"] = json!("bento/id-signin/served");
    assert!(next_served(Some(&held), &b, T, &[]).is_err());
}
#[test]
fn status_append_sort_monotonicity_and_shared_builds_never_unwithdraw() {
    let (a, b, c) = ("a".repeat(64), "b".repeat(64), "c".repeat(64));
    let mut old = release(&a, "A");
    old["withdrawn"] = json!(true);
    let mut unrelated = release(&b, "B");
    unrelated["withdrawn"] = json!(true);
    let shared = release(&a, "A2");
    let current = release(&c, "C");
    let list =
        json!({"type":SERVED_TYPE,"v":1,"serial":4,"releases":[current,shared,unrelated,old]});
    let build = |w: &[String]| {
        status_payload(&StatusPolicy {
            from: None,
            served: Some(&list),
            seq: None,
            withdraw: w,
            at: T,
        })
    };
    let signed = build(std::slice::from_ref(&b)).unwrap();
    assert_eq!(signed.payload["withdrawn"], json!([b.clone()]));
    assert_eq!(signed.warnings.len(), 1);
    assert!(signed.warnings[0].contains("cannot withdraw it"));
    assert!(build(&[a.clone(), b.clone()])
        .unwrap_err()
        .message
        .contains("carries but does not withdraw"));
    assert!(build(&[]).unwrap_err().message.contains(&b));
    assert!(build(&[b.clone(), c])
        .unwrap_err()
        .message
        .contains("serves as current"));
    let prev = json!({"app":"bento-home-status","seq":7,"withdrawn":[b.clone()]});
    let o = StatusPolicy {
        from: Some(&prev),
        served: Some(&list),
        seq: None,
        withdraw: &[],
        at: T,
    };
    assert_eq!(status_payload(&o).unwrap().payload["seq"], 8);
    assert_eq!(
        status_payload(&StatusPolicy {
            seq: Some("0x10"),
            ..o
        })
        .unwrap()
        .payload["seq"],
        16
    );
    assert!(status_payload(&StatusPolicy {
        seq: Some("7"),
        ..o
    })
    .is_err());
    let overflow = json!({"app":"bento-home-status","seq":SAFE,"withdrawn":[]});
    assert!(status_payload(&StatusPolicy {
        from: Some(&overflow),
        served: None,
        seq: None,
        withdraw: &[],
        at: T
    })
    .is_err());
}
#[test]
fn real_p256_envelopes_and_all_production_guards_use_only_thrown_away_keys() {
    let f = Fixture::new();
    let root = root();
    let raw = sign_status(&root, &f.status()).unwrap();
    assert_eq!(
        crate::release_artifacts::verify_envelope(&raw.envelope, &f.public).unwrap()["seq"],
        1
    );
    let prev = f.write(
        "previous.json",
        &json!({"app":"bento-home-status","seq":7,"withdrawn":[]}),
    );
    let mut status = f.status();
    status.from = Some(&prev);
    assert_eq!(
        payload(&sign_status(&root, &status).unwrap().envelope)["seq"],
        8
    );
    let mut bad: Value = serde_json::from_str(&fs::read_to_string(&prev).unwrap()).unwrap();
    bad["sig"] = json!("AAAA");
    fs::write(&prev, bad.to_string()).unwrap();
    assert_eq!(sign_status(&root, &status).unwrap_err().exit_code, 2);
    let err = status_with_test_anchor(&root, &f.status(), &f.public).unwrap_err();
    assert_eq!(err.exit_code, 2);
    assert!(err.message.contains("--from"));
    let mut first = f.status();
    first.first = true;
    assert!(status_with_test_anchor(&root, &first, &f.public)
        .unwrap_err()
        .message
        .contains("--served"));
    let description = describe_build(&f.build, T).unwrap();
    let held = next_served(None, &description.release, T, &[]).unwrap();
    let held_path = f.write("held.json", &held);
    let mut first = f.status();
    first.first = true;
    first.served = Some(&held_path);
    let production = status_with_test_anchor(&root, &first, &f.public).unwrap();
    assert_eq!(payload(&production.envelope)["seq"], 1);
    let served = sign_served(&root, &f.served()).unwrap();
    assert_eq!(
        crate::release_artifacts::verify_envelope(&served.envelope, &f.public).unwrap()["serial"],
        1
    );
    assert!(!served.scripts.is_empty());
    let mut production = f.served();
    production.dev = false;
    assert!(served_with_test_anchor(&root, &production, &f.public)
        .unwrap_err()
        .message
        .contains("development"));
    let mut info: Value =
        serde_json::from_slice(&fs::read(f.build.join("build.json")).unwrap()).unwrap();
    info["dev"] = json!(false);
    info["libraryOrigin"] = json!("https://home.bento.page");
    fs::write(f.build.join("build.json"), info.to_string()).unwrap();
    assert_eq!(
        payload(
            &served_with_test_anchor(&root, &production, &f.public)
                .unwrap()
                .envelope
        )["serial"],
        1
    );
    assert!(served_with_test_anchor(&root, &f.served(), &f.public)
        .unwrap_err()
        .message
        .contains("throwaway"));
}
#[test]
fn wrong_keys_missing_held_and_links_fail_before_any_output() {
    let f = Fixture::new();
    let root = root();
    let description = describe_build(&f.build, T).unwrap();
    let held = next_served(None, &description.release, T, &[]).unwrap();
    let held_path = f.write("held.json", &held);
    let other = key_json(9);
    fs::write(
        &held_path,
        crate::release_artifacts::sign_payload_key_json(
            &crate::release_artifacts::payload_json(&held).unwrap(),
            &other,
        )
        .unwrap(),
    )
    .unwrap();
    let mut o = f.served();
    o.first = false;
    o.held = Some(&held_path);
    assert!(sign_served(&root, &o).is_err());
    let absent = f.stage.path.join("absent-held.json");
    o.held = Some(&absent);
    assert_eq!(sign_served(&root, &o).unwrap_err().exit_code, 2);
    assert!(plan(
        &[
            "sign-home-status".into(),
            "--out".into(),
            f.stage.path.join("never.json").display().to_string()
        ],
        &root
    )
    .unwrap_err()
    .message
    .contains("--key"));
    assert!(!f.stage.path.join("never.json").exists());
    let link = f.build.join("library/linked.js");
    #[cfg(windows)]
    std::os::windows::fs::symlink_file(f.build.join("library/sw.js"), &link).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(f.build.join("library/sw.js"), &link).unwrap();
    assert!(describe_build(&f.build, T).is_err());
}

#[test]
fn whole_authority_drift_and_input_changes_are_not_laundered_into_signatures() {
    let root = root();
    let f = Fixture::new();
    let copy = f.stage.path.join("authority-root");
    for name in [
        "scripts/sign-home-status.mjs",
        "scripts/sign-home-web-served.mjs",
        "scripts/lib/home-web-served.mjs",
        "scripts/sign-payload.mjs",
        "kernel/src/gate1.ts",
        "home/webext/src/tripwire-judge.js",
        "home/webext/src/release.js",
    ] {
        let path = copy.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, fs::read(root.join(name)).unwrap()).unwrap();
    }
    io_guard::Inputs::authorities(&copy).unwrap();
    fs::write(
        copy.join("scripts/sign-home-status.mjs"),
        "// changed complete source\n",
    )
    .unwrap();
    assert!(io_guard::Inputs::authorities(&copy).is_err());
    let mut snapshot = io_guard::Inputs::new();
    snapshot.read(&f.key, 64 * 1024).unwrap();
    fs::write(&f.key, "changed after held read").unwrap();
    assert!(snapshot.verify().is_err());
    let mut directory_snapshot = io_guard::Inputs::new();
    directory_snapshot
        .directory(&f.build.join("library"))
        .unwrap();
    fs::write(
        f.build.join("library/added-after-description.js"),
        "new unlisted file",
    )
    .unwrap();
    assert!(directory_snapshot.verify().is_err());
}
