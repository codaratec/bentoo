// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
#[path = "../src/pack.rs"]
mod pack;
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}
fn frontend(app: &str) -> String {
    // Script-like strings are intentional: stylesheet extraction must scan HTML
    // rawtext, rather than interpreting markup inside the runtime as real tags.
    let js = r#"(()=>{var fake='<style>not CSS</style>'; window.__nativePackRuns=(window.__nativePackRuns||0)+1; window.__nativePackBeforeReady=document.readyState==='loading'; window.bento={doc:JSON.parse(document.getElementById('bento-doc').textContent),strip:'[data-bento-transient]',fake}; document.getElementById('app').textContent='native packed app mounted';})();"#;
    format!("<!doctype html><html lang=\"en\"><head><meta name=\"generator\" content=\"bento-{app}\"><title>bentoo/{app}</title><!-- NOTICE independent MIT test --><script type=\"application/bento+json\" id=\"bento-doc\">{{\"format\":\"bento/{app}\",\"docId\":\"identity-must-stay\",\"unknown\":\"\\u003ctag> 🎌 مرحبا\"}}</script><script type=\"application/bento+lang\" id=\"bento-lang-zz\">{{\"label\":\"\\u003c/SCRIPT> & \\\" שלום\"}}</script><style rel=\"stylesheet\">body{{color:#123456}}.pack-test{{display:block}}</style></head><body class=\"keep-body\"><style>#bento-splash{{color:red}}</style><div id=\"bento-splash\"><div>Loading</div></div><div data-bento-preview=\"1\">&lt;script&gt; harmless preview 🎌</div><script data-bento-preview=\"1\">document.querySelector('[data-bento-preview]').remove()</script><div id=\"app\"></div><script type=\"module\">{js}</script></body></html>")
}

#[test]
fn native_pack_preserves_all_eight_app_identities_plaintext_docs_and_shell_parts() {
    for app in [
        "slides", "spaces", "dash", "type", "draw", "form", "talk", "mail",
    ] {
        let input = frontend(app);
        let output = pack::pack_html(&root(), app, &input).unwrap();
        pack::gate_html(&output).unwrap();
        assert!(pack::runtime_javascript(&output)
            .unwrap()
            .contains("__nativePackRuns"));
        for expected in [
            format!("content=\"bento-{app}\""),
            format!("<title>bentoo/{app}</title>"),
            "identity-must-stay".into(),
            "unknown\":\"\\u003ctag> 🎌 مرحبا".into(),
            "<!-- NOTICE independent MIT test -->".into(),
            "class=\"keep-body\"".into(),
            "&lt;script&gt; harmless preview 🎌".into(),
            "id=\"bento-lang-zz\"".into(),
        ] {
            assert!(output.contains(&expected), "lost {expected}");
        }
        assert_eq!(output.matches("type=\"bento/deflate-b86\"").count(), 2);
        assert!(!output.contains("body{color:#123456}"));
        assert!(!output.contains("var fake='<style>not CSS</style>'"));
        assert!(!output.contains("type=\"module\""));
        assert!(output.find("NOTICE").unwrap() < output.find("AI AGENTS / TOOLING").unwrap());
        assert!(
            output.find("AI AGENTS / TOOLING").unwrap() < output.find("id=\"bento-doc\"").unwrap()
        );
        assert!(output.find("bento-splash").unwrap() < output.find("id=\"bento-rt\"").unwrap());
    }
}

#[test]
fn packing_is_deterministic_and_handles_stylesheet_in_body_and_rawtext_literals() {
    let html = frontend("type");
    let first = pack::pack_html(&root(), "type", &html).unwrap();
    assert_eq!(first, pack::pack_html(&root(), "type", &html).unwrap());
    let css = "<style rel=\"stylesheet\">body{color:#123456}.pack-test{display:block}</style>";
    let moved = html.replace(css, "").replace(
        "<body class=\"keep-body\">",
        &format!("<body class=\"keep-body\">{css}"),
    );
    let packed = pack::pack_html(&root(), "type", &moved).unwrap();
    pack::gate_html(&packed).unwrap();
    assert!(!packed.contains("body{color:#123456}"));
}

#[test]
fn gate_rejects_negative_controls_for_frozen_splice_data_payload_and_transient_rules() {
    let shell = pack::pack_html(&root(), "type", &frontend("type")).unwrap();
    let controls = [
        shell.replace("identity-must-stay", "bad<value"),
        shell.replace("id=\"bento-lang-zz\"", "id=\"bento-doc\""),
        shell.replace("id=\"bento-doc\"", "id='bento-doc'"),
        shell.replacen("</script>", "</SCRIPT>", 1),
        shell.replace("bento/deflate-b86", "bento/lzma-b91"),
        shell.replace(
            "setAttribute('data-bento-transient'",
            "setAttribute('wrong-marker'",
        ),
        shell.replace(
            "</head>",
            "<style>body{color:#123456}.pack-test{display:block}</style></head>",
        ),
        shell.replace("type=\"bento/deflate-b86\"", "type=\"text/plain\""),
        shell.replace("<div id=\"app\">", "<div id=\"bento-rt\">"),
        shell.replace("\"format\":\"bento/type\"", "\"format\":\"bento/enc\""),
        shell.replace("</body>", "</script></body>"),
    ];
    for (at, control) in controls.iter().enumerate() {
        assert!(
            pack::gate_html(control).is_err(),
            "negative control {at} passed"
        );
    }
}

#[test]
fn pack_refuses_stale_external_mismatched_and_unsafe_frontend_inputs() {
    let html = frontend("type");
    let controls = [
        html.replace(
            "<script type=\"module\">",
            "<script type=\"module\" src=\"/not-inline.js\">",
        ),
        html.replace("<style rel=\"stylesheet\">", "<style>"),
        html.replace("[data-bento-transient]", "wrong transient selector"),
        html.replace("bento-type", "bento-dash"),
        html.replace("\\u003ctag>", "<tag>"),
        html.replace("<div id=\"app\">", "<div id=\"bento-rt\">"),
        html.replace(
            "</head>",
            "<link rel=\"stylesheet\" href=\"/external.css\"></head>",
        ),
    ];
    for (at, control) in controls.iter().enumerate() {
        assert!(
            pack::pack_html(&root(), "type", control).is_err(),
            "negative frontend control {at} passed"
        );
    }
    assert!(pack::pack_html(&root(), "unknown", &html).is_err());
    let no_title = html.replace("<title>bentoo/type</title>", "");
    assert!(pack::pack_html(&root(), "type", &no_title)
        .unwrap()
        .contains("<title>bentoo/type</title>"));
}

#[test]
fn writes_browser_smoke_fixture_when_explicitly_requested() {
    if let Ok(path) = std::env::var("BENTOO_NATIVE_PACK_FIXTURE") {
        std::fs::write(
            path,
            pack::pack_html(&root(), "type", &frontend("type")).unwrap(),
        )
        .unwrap();
    }
}
