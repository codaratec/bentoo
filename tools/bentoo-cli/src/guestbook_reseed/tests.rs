// SPDX-License-Identifier: MIT
use super::*;
use base64::{engine::general_purpose::STANDARD, Engine};
use std::{fs, io::Write, path::PathBuf};

#[path = "http_tests.rs"]
mod http_tests;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}
fn deflated(text: &str) -> String {
    let mut out = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
    out.write_all(text.as_bytes()).unwrap();
    STANDARD.encode(out.finish().unwrap())
}
fn shell(doc: &Value, version: &str) -> String {
    let close = concat!("</scr", "ipt>");
    let rt = deflated(&format!(
        "const transient='[data-bento-transient]';const version={version:?};"
    ));
    let css = deflated("body{color:#123456}");
    format!("<!doctype html><html><head><meta charset=\"utf-8\"></head><body><script type=\"application/bento+json\" id=\"bento-doc\">{}{close}<script type=\"bento/deflate-b64\" id=\"bento-rt\">{rt}{close}<script type=\"bento/deflate-b64\" id=\"bento-rt-css\">{css}{close}<script>const id='bento-rt-css';style.setAttribute('data-bento-transient','');{close}</body></html>", crate::release_artifacts::payload_json(doc).unwrap().replace('<', "\\u003c"))
}
fn doc() -> Value {
    json!({"format":"bento/slides","version":1,"docId":"owned-reseed-fixture-18","collab":{"room":"ws://127.0.0.1:9/d/owned-fixture-room","key":"owned-room-secret","on":true,"sync":{"clock":37}},"guestbookEpoch":18,"slides":[{"id":"wall-1","elements":[{"id":"note-1","type":"text","html":"the wall stays <exact> 中文"}]}],"unknown":{"later":true,"numeric":{"10":"ten","2":"two"}}})
}
#[test]
fn reseed_authorities_and_payload_fingerprints_are_exact() {
    source::Authorities::capture(&root())
        .unwrap()
        .verify()
        .unwrap();
    assert!(document::app_hash("no payload").is_none());
    assert!(document::app_hash("type=\"bento/unknown\">a<").is_none());
    for kind in ["bento/deflate-b64", "bento/deflate-b86", "bento/lzma-b91"] {
        let html = format!("type=\"{kind}\" id=\"one\">A\n<type=\"{kind}\"> B <");
        assert_eq!(document::app_hash(&html), Some(hash("A\n B ")));
    }
    assert_ne!(
        document::app_hash(&shell(&doc(), "old")),
        document::app_hash(&shell(&doc(), "new"))
    );
}

#[test]
fn reseed_missing_or_changed_authority_is_a_hard_refusal_before_input_or_http() {
    for changed in [false, true] {
        let stage =
            crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize().unwrap()).unwrap();
        if changed {
            let authority = "scripts/reseed-guestbook.mjs";
            let target = stage.path.join(authority);
            fs::create_dir_all(target.parent().unwrap()).unwrap();
            let mut bytes = fs::read(root().join(authority)).unwrap();
            bytes.extend_from_slice(b"\n// owned authority drift fixture\n");
            fs::write(target, bytes).unwrap();
        }
        // No credential or shell bytes exist. Even a regression past source
        // admission encounters a directory, never a secret or HTTP operation.
        let unread = stage.path.join("not-an-input-file");
        fs::create_dir(&unread).unwrap();
        let options = options::Options {
            root: stage.path.clone(),
            base: reqwest::Url::parse("http://127.0.0.1:0/").unwrap(),
            key: unread.clone(),
            shell: unread.clone(),
            dry: false,
            json: true,
        };
        let Err(failure) = execute(&stage.path, &options, &mut Hooks::default()) else {
            panic!("authority refusal must use the hard Err/CLI exit-1 path, never a best-effort exit-0 skip");
        };
        assert_eq!(failure.report.outcome, Outcome::Refused);
        assert!(!failure.report.operation_complete);
        assert!(!failure.report.put_attempted);
        assert!(!failure.report.seed_acknowledged);
        assert!(!failure.report.release_eligible);
        assert_eq!(failure.report.get_status, None);
        assert_eq!(failure.report.put_status, None);
        assert_eq!(failure.report.current_bytes, 0);
        assert_eq!(failure.report.reshelled_bytes, 0);
        assert_eq!(failure.report.response_bytes, 0);
        assert_eq!(failure.report.warning, None);
        assert!(failure.report.sources.is_empty());
        assert_eq!(
            failure.message,
            "guestbook reseed original authorities are missing or changed"
        );
        assert_eq!(fs::read_dir(unread).unwrap().count(), 0);
    }
}
#[test]
fn reseed_original_splice_preserves_full_document_and_rejects_dollar_damage() {
    let fresh = shell(&json!({"format":"bento/slides","docId":"starter"}), "new");
    document::gate(&root(), &fresh).unwrap();
    let original = doc();
    let out = document::splice_original(&fresh, &original).unwrap();
    document::verify_preserved(&fresh, &out, &original).unwrap();
    document::gate(&root(), &out).unwrap();
    assert_eq!(document::extract(&out).unwrap(), original);
    assert_eq!(document::app_hash(&fresh), document::app_hash(&out));
    assert!(!out.contains("the wall stays <exact>"));
    for marker in ["$$", "$&", "$`", "$'"] {
        let mut hostile = original.clone();
        hostile["unknown"]["dollar"] = json!(marker);
        let result = document::splice_original(&fresh, &hostile);
        assert!(
            result.as_ref().is_err()
                || document::verify_preserved(&fresh, result.as_ref().unwrap(), &hostile).is_err()
        );
    }
    let mut literal = original;
    literal["unknown"]["dollar"] = json!("$1 $2 $0 $x");
    let out = document::splice_original(&fresh, &literal).unwrap();
    document::verify_preserved(&fresh, &out, &literal).unwrap();
    assert_eq!(
        document::response_text(b"\xef\xbb\xbftext\xff"),
        "text\u{fffd}"
    );
    for malformed in [
        Value::Null,
        json!({"collab":{"room":7}}),
        json!({"guestbookEpoch":{"toString":"not callable"}}),
        json!({"guestbookEpoch":[{"toString":null}]}),
    ] {
        assert!(!document::diagnostic_fields_admitted(&malformed));
    }
    for admitted in [
        json!({"collab":{"room":null},"guestbookEpoch":{}}),
        json!({"collab":7,"guestbookEpoch":[null,1,{"valueOf":false}]}),
        json!("primitive legacy document"),
    ] {
        assert!(document::diagnostic_fields_admitted(&admitted));
    }
    assert!(document::gate(&root(), &fresh.replace("bento-doc", "different-doc")).is_err());
}
#[test]
fn reseed_requires_explicit_inputs_and_refuses_unknown_duplicate_or_unsafe_options() {
    let root = root();
    for argv in [
        vec!["guestbook-reseed"],
        vec!["guestbook-reseed", "--dry", "--dry"],
        vec!["guestbook-reseed", "--unknown"],
        vec!["guestbook-reseed", "--base", "http://example.invalid"],
        vec!["guestbook-reseed", "--base", "https://example.invalid/path"],
        vec![
            "guestbook-reseed",
            "--base",
            "https://secret@example.invalid",
        ],
        vec!["guestbook-reseed", "--shell"],
    ] {
        assert!(options::Options::parse(
            &argv.into_iter().map(str::to_owned).collect::<Vec<_>>(),
            &root
        )
        .is_err());
    }
    for origin in [
        "http://127.0.0.1:18",
        "http://[::1]:18",
        "https://example.invalid",
    ] {
        assert!(options::origin(origin).is_ok());
    }
    for origin in [
        "http://localhost:18",
        "https://example.invalid/?q=x",
        "https://example.invalid/#fragment",
        "https://u:p@example.invalid",
        "file:///tmp/fixture",
    ] {
        assert!(options::origin(origin).is_err());
    }
}
#[test]
fn reseed_explicit_inputs_are_distinct_stable_direct_files() {
    let stage =
        crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize().unwrap()).unwrap();
    let key = stage.path.join("key.txt");
    let file = stage.path.join("shell.html");
    fs::write(&key, "\u{feff}\u{00a0}owned-fixture-token-18\r\n").unwrap();
    fs::write(&file, shell(&doc(), "new")).unwrap();
    let inputs = source::Inputs::capture(&file, &key).unwrap().unwrap();
    assert!(!inputs.key_empty());
    assert_eq!(
        inputs.header().unwrap().to_str().unwrap(),
        "Bearer owned-fixture-token-18"
    );
    inputs.verify().unwrap();
    fs::write(&file, "changed").unwrap();
    assert!(inputs.verify().is_err());
    drop(inputs);
    assert!(source::Inputs::capture(&key, &key).is_err());
    let alias = stage.path.join("key-alias.html");
    fs::hard_link(&key, &alias).unwrap();
    assert!(source::Inputs::capture(&alias, &key).is_err());
    assert!(source::Inputs::capture(&stage.path.join("missing"), &key)
        .unwrap()
        .is_none());
    fs::write(&key, "\n \t").unwrap();
    assert!(source::Inputs::capture(&file, &key)
        .unwrap()
        .unwrap()
        .key_empty());
}
