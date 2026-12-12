// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
#[path = "../src/release_pins.rs"]
mod release_pins;
use release_pins::*;
use serde_json::{json, Value};
use std::{fs, path::PathBuf};
fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}
fn fixture(path: &str) -> String {
    fs::read_to_string(root().join("home/fixtures/gate1").join(path)).unwrap()
}
fn expected() -> Value {
    serde_json::from_str(&fixture("expected.json")).unwrap()
}
fn history(path: &str) -> Value {
    let envelope: Value = serde_json::from_str(&fixture(path)).unwrap();
    if let Some(payload) = envelope["payload"].as_str() {
        serde_json::from_str(payload).unwrap()
    } else {
        envelope
    }
}
fn matches(html: &str, history: &Value) -> Vec<String> {
    history["releases"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| check_against_pins(html, &Pins::from_json(&e["pins"]).unwrap()).is_empty())
        .map(|e| e["version"].as_str().unwrap().into())
        .collect()
}
#[test]
fn every_declared_served_and_ambiguous_gate1_corpus_row() {
    let expected = expected();
    let hist = history("history.json");
    let rows = expected["served"].as_array().unwrap();
    assert!(rows.len() >= 135, "the security corpus unexpectedly shrank");
    for row in rows {
        let name = row["case"].as_str().unwrap();
        let found = matches(&fixture(name), &hist);
        let want = if row["verdict"] == "genuine" {
            vec![row["release"].as_str().unwrap().to_string()]
        } else {
            vec![]
        };
        assert_eq!(found, want, "{name}: {}", row["why"])
    }
    for row in expected["ambiguous"].as_array().unwrap() {
        let found = matches(&fixture(row["case"].as_str().unwrap()), &row["history"]);
        assert_eq!(found.len(), 2, "two matching releases must stay ambiguous");
    }
}
#[test]
fn every_held_history_case_and_frozen_real_release_uses_one_complete_match() {
    let expected = expected();
    let mut rows = 0;
    for row in expected["held"].as_array().unwrap() {
        let html = fixture(row["case"].as_str().unwrap());
        let mut found = vec![];
        for key in row["held"].as_array().unwrap() {
            let spec = &expected["histories"][key.as_str().unwrap()];
            let hist = history(spec["history"].as_str().unwrap());
            let versions = matches(&html, &hist);
            if versions.len() == 1 {
                found.push((
                    hist["app"].as_str().unwrap().to_owned(),
                    versions[0].clone(),
                ))
            }
        }
        if row["verdict"] == "genuine" {
            assert_eq!(
                found,
                vec![(
                    row["app"].as_str().unwrap().into(),
                    row["release"].as_str().unwrap().into()
                )],
                "{}",
                row["name"]
            )
        } else {
            assert_ne!(found.len(), 1, "{}", row["name"])
        }
        rows += 1;
    }
    assert_eq!(rows, 6);
    let hist = history("real/slides-1.2.10/history.json");
    assert_eq!(
        matches(
            &fixture("real/slides-1.2.10/Bento_Slides.bento.html"),
            &hist
        ),
        vec!["1.2.10"]
    );
    let oracle = history("oracle-failures/history.json");
    for file in fs::read_dir(root().join("home/fixtures/gate1/oracle-failures")).unwrap() {
        let file = file.unwrap().path();
        if file.extension().is_some_and(|e| e == "html") {
            // Archived oracle failures were network-check false alarms:
            // img/srcset are governed by host CSP and are allowed markup.
            assert_eq!(
                matches(&fs::read_to_string(file).unwrap(), &oracle),
                vec!["1.0.0"]
            )
        }
    }
}
#[test]
fn derived_pins_match_the_existing_exact_signed_pin_values() {
    let (shell, saved) = (
        fixture("served/genuine-1.0.0-shell.html"),
        fixture("served/genuine-1.0.0.html"),
    );
    let hist = history("history.json");
    let expected = hist["releases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["version"] == "1.0.0")
        .unwrap();
    let pins = derive_pins(&shell, &saved, false).unwrap();
    assert_eq!(pins.to_json(), expected["pins"]);
    assert!(
        pins.to_json()
            .to_string()
            .starts_with("{\"v\":1,\"blocks\":{\"loader\":"),
        "preserve derivePins JSON assignment order for signed payloads"
    );
    assert_eq!(Pins::from_json(&pins.to_json()).unwrap(), pins);
    assert!(check_against_pins(&saved, &pins).is_empty());
    let historic = fixture("served/genuine-0.9.0-no-remover.html");
    assert!(derive_pins(&historic, &historic, false).is_err());
    let p = derive_pins(&historic, &historic, true).unwrap();
    assert!(p.remover.is_none());
    assert_eq!(p.script_src.len(), 1);
    let policy = host_policy(&pins, "'none'").unwrap();
    assert!(policy.contains("'wasm-unsafe-eval'"));
    assert!(!policy.contains("'unsafe-eval'"));
    assert!(policy.contains("worker-src 'none'"));
    for h in &pins.script_src {
        assert!(policy.contains(&format!("'{h}'")))
    }
}
#[test]
fn derivation_refuses_every_changed_duplicate_executable_or_ambiguous_block() {
    let (shell, saved) = (
        fixture("served/genuine-1.0.0-shell.html"),
        fixture("served/genuine-1.0.0.html"),
    );
    for changed in [
        saved.replace("RT1", "RT2"),
        saved.replace("CSS1", "CSS2"),
        saved.replace("load1()", "load2()"),
        saved.replace("</body>", "<script>extra()</script></body>"),
        saved.replace(
            "</body>",
            "<script type=\"bento/deflate-b86\" id=\"bento-rt\">RT1</script></body>",
        ),
        saved
            .replace(
                "data-bento-preview=\"1\">(function",
                "data-bento-preview=\"1\">foreign();(function",
            )
            .replace(
                "</body>",
                "<script data-bento-preview=\"1\">second()</script></body>",
            ),
        saved.replace(
            "</head>",
            "<meta http-equiv=\"&#114;efresh\" content=\"0;url=evil\"></head>",
        ),
    ] {
        assert!(derive_pins(&shell, &changed, false).is_err())
    }
    assert!(derive_pins(&saved, &saved, false).is_err());
    assert!(derive_pins(&shell, &shell, false).is_err());
    let p = derive_pins(&shell, &saved, false).unwrap();
    for value in [
        json!({}),
        json!({"v":2}),
        json!({"v":1,"blocks":{"bento-rt":"x","bento-rt-css":"y","loader":"z","remover":null},"scriptSrc":[1]}),
    ] {
        assert!(Pins::from_json(&value).is_err())
    }
    assert!(check_against_pins(&saved, &p).is_empty());
}
#[test]
fn source_bytes_and_javascript_utf16_offsets_and_lengths_are_distinct_and_exact() {
    let html = "İ😀𐐷<script TYPE='module'>Σ😀</SCRIPT a='>'>suffix<style id=x>p{color:red}</style>";
    let blocks = scan_blocks(html);
    assert_eq!(blocks.len(), 2);
    assert_eq!(blocks[0].text, "Σ😀");
    assert_eq!(
        blocks[0].start_utf16,
        html[..blocks[0].start].encode_utf16().count()
    );
    for b in &blocks {
        assert_eq!(
            b.tag_start_utf16,
            html[..b.tag_start].encode_utf16().count()
        );
        assert_eq!(b.end_utf16, html[..b.end].encode_utf16().count());
        assert_eq!(&html[b.tag_start..b.start], b.attrs)
    }
    assert_eq!(blocks[0].tag_start_utf16, 5);
    assert_eq!(blocks[0].tag_start, 10);
    let p = Pins {
        rt: "".into(),
        rt_css: "".into(),
        loader: "".into(),
        remover: None,
        script_src: vec![],
    };
    assert!(check_against_pins("<script>😀</script>", &p)
        .iter()
        .any(|p| p.ends_with("(2B)")));
    // A 256-unit tag-name window may split an astral character: the ASCII
    // prefix must never turn that malformed name into accepted ordinary HTML.
    assert!(!markup_problems(&format!("<{}😀>", "a".repeat(255))).is_empty());
    assert!(markup_problems(&format!("<{}😀>", "a".repeat(256))).is_empty());
    let tag = parse_start_tag("<script/type='module' type='application/bento+json'>", 0).unwrap();
    assert!(tag.slash && tag.duplicate);
    assert_eq!(tag.get("type"), Some("module"));
    let blocks = scan_blocks("<script/type='module' type='application/bento+json'>body</script>");
    assert!(blocks[0].duplicate && blocks[0].slash);
    assert_eq!(ascii_lower("İABC"), "İabc");
    assert_eq!(
        decode_numeric_refs("&#0; &#xD800; &#x110000; &#x62;ento"),
        "� � � bento"
    );
}
#[test]
fn all_strict_fixture_files_remain_safe_to_scan_and_every_block_span_is_exact() {
    // Strict skeleton acceptance is a separate API, not redefined by this
    // release-pins module. Its adversarial files still exercise this scanner.
    let expected = expected();
    let rows = expected["strict"].as_array().unwrap();
    assert_eq!(rows.len(), 19);
    for row in rows {
        let html = fixture(row["case"].as_str().unwrap());
        let _ = markup_problems(&html);
        for b in scan_blocks(&html) {
            assert_eq!(&html[b.tag_start..b.start], b.attrs);
            assert_eq!(b.end_utf16, html[..b.end].encode_utf16().count())
        }
    }
}

#[test]
fn all_eight_real_built_shells_are_scanned_when_explicitly_supplied() {
    if let Some(path) = std::env::var_os("BENTOO_RELEASE_SHELLS_ROOT") {
        for app in [
            "slides", "spaces", "dash", "type", "draw", "form", "talk", "mail",
        ] {
            let file =
                PathBuf::from(&path).join(format!("{app}/dist-single/bentoo_{app}.bento.html"));
            let html = fs::read_to_string(file).unwrap();
            assert!(
                markup_problems(&html).is_empty(),
                "{app}: {:?}",
                markup_problems(&html)
            );
            let blocks = scan_blocks(&html);
            assert_eq!(executable_scripts(&blocks).len(), 1, "{app}");
            for id in CODE_IDS {
                assert_eq!(
                    blocks
                        .iter()
                        .filter(|b| b.id.as_deref() == Some(id))
                        .count(),
                    1,
                    "{app}/{id}"
                )
            }
        }
    }
}

#[test]
fn raw_text_crlf_attributes_and_every_injected_execution_position_are_preserved_or_refused() {
    let shell = fixture("served/genuine-1.0.0-shell.html");
    let saved = fixture("served/genuine-1.0.0.html");
    let pins = derive_pins(&shell, &saved, false).unwrap();
    let blocks = scan_blocks(&saved);
    let attacks = [
        "<script>foreign()</script>",
        "<script src='data:text/javascript,foreign()'>load1()</script>",
        "<script/type=module>foreign()</script>",
        "<img src=x onerror='foreign()'>",
        "<svg><title><iframe></iframe></title></svg>",
        "<meta http-equiv='&#114;efresh' content=0>",
        "<form></form>",
        "<svg><use href='https://foreign/'></use></svg>",
    ];
    for block in &blocks {
        for at in [block.tag_start, block.end] {
            for attack in attacks {
                let mut changed = saved.clone();
                changed.insert_str(at, attack);
                assert!(
                    !check_against_pins(&changed, &pins).is_empty(),
                    "{at}: {attack}"
                )
            }
        }
    }
    let crlf = shell.replace("load1()", "load1()\r\n");
    let crlf_saved = saved.replace("load1()", "load1()\r\n");
    let changed = derive_pins(&crlf, &crlf_saved, false).unwrap();
    assert_ne!(changed.loader, pins.loader);
    assert_eq!(changed.rt, pins.rt);
    assert!(derive_pins(&shell, &crlf_saved, false).is_err());
    assert!(
        scan_blocks("<script>const x='</scriptx>';load1()</script>")[0]
            .text
            .contains("</scriptx>")
    );
    assert!(check_against_pins(&saved, &pins).is_empty());
}

#[test]
fn external_pins_cannot_inject_or_desynchronize_csp_hashes() {
    let pins = derive_pins(
        &fixture("served/genuine-1.0.0-shell.html"),
        &fixture("served/genuine-1.0.0.html"),
        false,
    )
    .unwrap();
    assert!(pins.validate().is_ok());
    assert_eq!(Pins::from_json(&pins.to_json()).unwrap(), pins);
    for attack in [
        "sha256-x' 'unsafe-eval",
        "sha256-AAAA",
        "",
        "sha256-AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=",
    ] {
        let mut changed = pins.clone();
        changed.script_src[0] = attack.into();
        assert!(changed.validate().is_err());
        assert!(Pins::from_json(&changed.to_json()).is_err());
        assert!(host_policy(&changed, "'none'").is_err());
    }
    let mut changed = pins.clone();
    changed.loader = changed.loader.to_ascii_uppercase();
    assert!(Pins::from_json(&changed.to_json()).is_err());
    let mut changed = pins.clone();
    changed.script_src.reverse();
    assert!(Pins::from_json(&changed.to_json()).is_err());
    let mut changed = pins;
    changed.remover = None;
    assert!(Pins::from_json(&changed.to_json()).is_err());
}
