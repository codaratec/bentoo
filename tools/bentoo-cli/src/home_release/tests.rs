// SPDX-License-Identifier: MIT
use super::*;
use std::fs;
pub(super) fn root() -> PathBuf {
    crate::default_root().unwrap().canonicalize().unwrap()
}
pub(super) fn fixture() -> crate::deck_assets::Stage {
    crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize().unwrap()).unwrap()
}
pub(super) fn options() -> Options {
    Options {
        frame_origin: "https://frame.example".into(),
        library_origin: Some(LIBRARY_ORIGIN.into()),
        out: PathBuf::from("/owned/output"),
        dev: false,
        first: true,
        identity: false,
        dev_key: None,
    }
}
pub(super) fn key(byte: u8) -> Value {
    use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
    use p256::ecdsa::SigningKey;
    let scalar = [byte; 32];
    let k = SigningKey::from_slice(&scalar).unwrap();
    let point = k.verifying_key().to_encoded_point(false);
    let public = json!({"kty":"EC","crv":"P-256","x":URL_SAFE_NO_PAD.encode(point.x().unwrap()),"y":URL_SAFE_NO_PAD.encode(point.y().unwrap())});
    let mut private = public.clone();
    private["d"] = json!(URL_SAFE_NO_PAD.encode(scalar));
    json!({"kind":"bento-release-key-THROWAWAY","public":public,"private":private})
}
pub(super) fn write(path: &Path, value: &Value) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, serde_json::to_vec(value).unwrap()).unwrap()
}
#[test]
fn home_release_options_keys_args_and_no_implicit_private_key() {
    let f = fixture();
    let site = f.path.join("site");
    assert!(home_web_options(&[], &site).unwrap().is_none());
    assert!(home_web_options(&["--home-web-dev".into()], &site)
        .unwrap_err()
        .to_string()
        .contains("only mean something"));
    assert!(home_web_options(&["--home-web".into()], &site)
        .unwrap_err()
        .to_string()
        .contains("--frame-origin"));
    let opts = home_web_options(
        &[
            "--home-web".into(),
            "--frame-origin".into(),
            "https://frame.example".into(),
        ],
        &site,
    )
    .unwrap()
    .unwrap();
    assert_eq!(opts.out, f.path.join("site.home-web"));
    let empty_out = home_web_options(
        &[
            "--home-web".into(),
            "--frame-origin".into(),
            "https://frame.example".into(),
            "--home-web-out".into(),
            String::new(),
        ],
        &site,
    )
    .unwrap()
    .unwrap();
    assert_eq!(
        empty_out.out,
        paths::absolute(&std::env::current_dir().unwrap()).unwrap()
    );
    let fake = key(3);
    assert!(home_web_key(None, &fake["public"], false)
        .unwrap()
        .is_none());
    assert!(home_web_key(Some(&fake), &fake["public"], false)
        .unwrap()
        .is_none());
    assert!(home_web_key(Some(&key(4)), &fake["public"], false).is_err());
    let dev = home_web_key(Some(&key(4)), &fake["public"], true)
        .unwrap()
        .unwrap();
    assert!(!dev.as_object().unwrap().contains_key("d"));
    let a = home_web_build_args(&root(), &opts, &[], None, true);
    assert!(a.contains(&"--check".into()));
    assert!(!a.contains(&"--key".into()));
    assert_eq!(
        served_list_path(&site),
        site.join("releases/home-web/served.json")
    );
}
#[test]
fn home_release_prepare_refuses_containment_and_never_creates_or_removes() {
    let f = fixture();
    let site = f.path.join("site");
    let p = prepare_home_web_out(&site, &f.path.join("outside"), None).unwrap();
    assert!(!p.site_exists && !p.out_exists && !p.writes_performed);
    assert!(!site.exists());
    for out in [
        site.clone(),
        site.join("hw"),
        site.join("..hw"),
        f.path.clone(),
    ] {
        assert!(prepare_home_web_out(&site, &out, None).is_err());
    }
    let out = f.path.join("older");
    write(
        &out.join("build.json"),
        &json!({"frameOrigin":"x","libraryOrigin":"y","dev":true,"testKey":true,"histories":[]}),
    );
    fs::write(out.join("CANARY"), "keep").unwrap();
    assert!(holds_earlier_build(&out));
    let p = prepare_home_web_out(&site, &out, None).unwrap();
    assert!(p.earlier_build && p.retained_required);
    assert_eq!(fs::read(out.join("CANARY")).unwrap(), b"keep");
    write(&out.join("build.json"), &json!({}));
    assert!(prepare_home_web_out(&site, &out, None).is_err());
    assert!(out.join("CANARY").is_file());
    let published = f.path.join("published");
    fs::create_dir(&published).unwrap();
    assert!(prepare_home_web_out(&site, &published.join("hw"), Some(&published)).is_err());
}
#[test]
fn home_release_histories_are_ordered_complete_and_pending_is_not_silently_skipped() {
    let f = fixture();
    for p in [
        "slides/manifest.json",
        "slides/history.json",
        "spaces/manifest.json",
    ] {
        write(&f.path.join("releases").join(p), &json!({}));
    }
    let apps = registered_apps();
    assert!(published_histories(&root(), &f.path, &apps, None)
        .unwrap_err()
        .to_string()
        .contains("bento-spaces is published"));
    let h = published_histories(&root(), &f.path, &apps, Some("spaces")).unwrap();
    assert_eq!(h.len(), 1);
    assert_eq!(h[0].app_id, "bento-slides");
    write(&f.path.join("releases/spaces/history.json"), &json!({}));
    assert_eq!(
        published_histories(&root(), &f.path, &apps, None)
            .unwrap()
            .iter()
            .map(|h| h.app_id.as_str())
            .collect::<Vec<_>>(),
        vec!["bento-slides", "bento-spaces"]
    );
}
#[test]
fn home_release_held_served_verifies_exact_type_key_first_and_safe_serial() {
    let k = key(5);
    let other = key(6);
    let mut opts = options();
    let payload =
        json!({"type":"bento/home-web/served","v":1,"serial":-1,"releases":[]}).to_string();
    let signed = crate::release_artifacts::sign_payload_key_json(&payload, &k).unwrap();
    assert!(served_list_check(None, &opts, &k["public"])
        .unwrap()
        .is_none());
    assert!(served_list_check(Some(&signed), &opts, &k["public"])
        .unwrap_err()
        .to_string()
        .contains("already published"));
    opts.first = false;
    opts.dev_key = Some(Value::Null);
    assert!(
        served_list_check(Some(&signed), &opts, &k["public"]).is_ok(),
        "nullish devKey uses production anchor"
    );
    opts.dev_key = None;
    for number in ["1.0", "1e0"] {
        let raw = format!(
            "{{\"type\":\"bento/home-web/served\",\"v\":{number},\"serial\":3,\"releases\":[]}}"
        );
        let envelope = crate::release_artifacts::sign_payload_key_json(&raw, &k).unwrap();
        assert!(served_list_check(Some(&envelope), &opts, &k["public"]).is_ok());
    }
    assert_eq!(
        served_list_check(Some(&signed), &opts, &k["public"])
            .unwrap()
            .unwrap()["serial"],
        -1
    );
    assert!(served_list_check(Some(&signed), &opts, &other["public"])
        .unwrap_err()
        .to_string()
        .contains("does not verify"));
    opts.dev = true;
    for falsy in [json!(false), json!(0), json!("")] {
        let mut first = opts.clone();
        first.first = true;
        first.dev_key = Some(falsy);
        assert!(served_list_check(None, &first, &k["public"])
            .unwrap_err()
            .to_string()
            .contains("throwaway key only"));
    }
    assert!(served_list_check(Some(&signed), &opts, &k["public"])
        .unwrap_err()
        .to_string()
        .contains("throwaway key only"));
    opts.dev_key = Some(k["public"].clone());
    assert!(served_list_check(Some(&signed), &opts, &other["public"]).is_ok());
    let wrong = crate::release_artifacts::sign_payload_key_json(
        &json!({"type":"other","v":1,"serial":2,"releases":[]}).to_string(),
        &k,
    )
    .unwrap();
    assert!(served_list_check(Some(&wrong), &opts, &k["public"])
        .unwrap_err()
        .to_string()
        .contains("not a v1"));
}
#[test]
fn home_release_identity_shape_preserves_helper_scope_and_original_absence_reasons() {
    let mut opts = options();
    assert!(identity_data_check(Some(&opts), None, false)
        .unwrap()
        .is_none());
    opts.identity = true;
    assert!(identity_data_check(Some(&opts), None, false)
        .unwrap_err()
        .to_string()
        .contains("does not exist yet"));
    assert!(identity_data_check(Some(&opts), None, true)
        .unwrap_err()
        .to_string()
        .contains("exports no"));
    assert!(identity_data_check(Some(&opts), Some(&json!({})), true)
        .unwrap_err()
        .to_string()
        .contains("pins no key"));
    assert!(
        identity_data_check(Some(&opts), Some(&json!({"bad kid":"A".repeat(87)})), true).is_err()
    );
    assert_eq!(
        identity_data_check(Some(&opts), Some(&json!({"test-1":"A".repeat(87)})), true)
            .unwrap()
            .unwrap(),
        vec!["test-1"]
    );
}
#[test]
fn home_release_plan_is_read_only_and_input_drift_is_rejected() {
    let f = fixture();
    let fake = key(7);
    let key_path = f.path.join("throwaway.json");
    write(&key_path, &fake);
    let site = f.path.join("missing-site");
    let args = vec![
        "home-web-release-plan".into(),
        "--site".into(),
        site.to_string_lossy().into_owned(),
        "--home-web".into(),
        "--home-web-dev".into(),
        "--home-web-first".into(),
        "--frame-origin".into(),
        "https://frame.example".into(),
        "--key".into(),
        key_path.to_string_lossy().into_owned(),
        "--pending".into(),
        "slides".into(),
    ];
    let plan = plan(&args, &root()).unwrap();
    assert!(plan.read_only && !plan.signed && !plan.published && !plan.release_eligible);
    assert!(!site.exists());
    assert!(!plan.preparation.as_ref().unwrap().out.exists());
    assert!(plan.verify_inputs().is_ok());
    fs::write(&key_path, "{}").unwrap();
    assert!(plan.verify_inputs().is_err());
}
#[test]
fn home_release_containment_follows_real_alias_identity_and_refuses_dangling() {
    let f = fixture();
    let site = f.path.join("site");
    let aliases = f.path.join("elsewhere");
    fs::create_dir(&site).unwrap();
    fs::create_dir(&aliases).unwrap();
    let link = aliases.join("link");
    let dangling = aliases.join("dangling");
    #[cfg(windows)]
    {
        std::os::windows::fs::symlink_dir(&site, &link).unwrap();
        std::os::windows::fs::symlink_dir(site.join("not-created"), &dangling).unwrap();
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&site, &link).unwrap();
        std::os::unix::fs::symlink(site.join("not-created"), &dangling).unwrap();
    }
    assert!(within(&link.join("hw"), &site).unwrap());
    assert!(prepare_home_web_out(&site, &link.join("hw"), None).is_err());
    assert!(within(&dangling.join("hw"), &site)
        .unwrap_err()
        .to_string()
        .contains("symlink to nothing"));
}
#[cfg(windows)]
#[test]
fn home_release_missing_unicode_case_alias_never_receives_safe_preparation() {
    let f = fixture();
    let site = f.path.join("Ä");
    let out = f.path.join("ä/child");
    let error = prepare_home_web_out(&site, &out, None).unwrap_err();
    assert!(error.to_string().contains("unproven non-ASCII missing"));
    assert!(!site.exists() && !out.exists());
    // Once a Unicode directory exists its actual identity, rather than an
    // invented Unicode folding table, supports an unrelated ASCII destination.
    fs::create_dir(&site).unwrap();
    assert!(prepare_home_web_out(&site, &f.path.join("outside"), None).is_ok());
}
