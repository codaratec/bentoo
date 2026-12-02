// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
#[path = "../src/pack.rs"]
mod pack;
use std::{fs, path::PathBuf};
fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}
fn fixture() -> String {
    let html = r#"<!doctype html><html><head><meta name="generator" content="bento-type"><script type="application/bento+json" id="bento-doc">{"format":"bento/type","docId":"stable"}</script><style rel="stylesheet">body{color:red}</style></head><body><div id="app"></div><script type="module">window.bento={strip:'[data-bento-transient]'};</script></body></html>"#;
    pack::pack_html(&root(), "type", html).unwrap()
}
#[test]
fn test_seal_every_raw_location_and_compressed_runtime_is_refused() {
    let good = fixture();
    for marker in [
        "<script>window.__bentoTestSeal={}</script>",
        "<!-- __bentoTestSeal -->",
    ] {
        assert!(pack::gate_html(&good.replace("</head>", &format!("{marker}</head>"))).is_err())
    }
    let html = r#"<!doctype html><html><head><meta name="generator" content="bento-type"><script type="application/bento+json" id="bento-doc"></script><style rel="stylesheet">body{color:red}</style></head><body><script type="module">window.__bentoTestSeal={strip:'[data-bento-transient]'};</script></body></html>"#;
    assert!(pack::pack_html(&root(), "type", html).is_err());
    pack::gate_html(&good).unwrap();
}
#[test]
fn preview_language_and_frozen_splice_negative_controls_reject_after_every_failure() {
    let good = fixture();
    let controls=[
        good.replace("</head>","<script type=\"application/bento+lang\" id=\"bento-lang-unsafe\">{\"x\":\"<tag>\"}</script></head>"),
        good.replace("</head>","<script type=\"application/bento+lang\" id=\"bento-lang-x\">{</script></head>"),
        good.replace("</head>","<script type=\"application/bento+lang\" id=\"bento-doc\">{}</script></head>"),
        good.replace("</body>","<div data-bento-preview=\"1\"></script><script type=\"application/bento+json\" id=\"bento-doc\">{}</script></div></body>"),
        good.replace("\"format\":\"bento/type\"","\"format\":\"bento/enc\"").replace("</body>","<div data-bento-preview=\"1\">plaintext secret</div></body>"),
        good.replacen("</script>","</SCRIPT>",1),
        good.replace("setAttribute('data-bento-transient'","setAttribute('irrelevant'"),
    ];
    for bad in controls {
        assert!(pack::gate_html(&bad).is_err());
        pack::gate_html(&good).unwrap()
    }
}
#[test]
fn source_guards_reject_each_removed_save_invariant() {
    let path = std::env::temp_dir().join(format!("bentoo-shell-source-{}", std::process::id()));
    assert!(!path.exists());
    fs::create_dir_all(path.join("kernel/src")).unwrap();
    let source = fs::read_to_string(root().join("kernel/src/save.ts")).unwrap();
    let result = std::panic::catch_unwind(|| {
        fs::write(path.join("kernel/src/save.ts"), &source).unwrap();
        pack::check_source_contract(&path).unwrap();
        for value in [
            "replace(/</g, '\\\\u003c')",
            "previewAllowed(body)",
            "parseEnvelope(body) === null",
            "!encrypted",
            "previewIsSafe(host.innerHTML)",
            "PREVIEW_REMOVER",
            "removeChild",
            "insertBefore(remover, host.nextSibling)",
        ] {
            assert!(
                source.contains(value),
                "fixture source must contain {value}"
            );
            fs::write(
                path.join("kernel/src/save.ts"),
                source.replace(value, "REMOVED_SAVE_GUARD"),
            )
            .unwrap();
            assert!(
                pack::check_source_contract(&path).is_err(),
                "missing guard {value}"
            );
        }
    });
    fs::remove_dir_all(&path).unwrap();
    result.unwrap();
}
