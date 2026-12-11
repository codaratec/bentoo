// SPDX-License-Identifier: MIT
use super::*;

#[test]
fn whole_assertion_sources_and_ast_shapes_are_closed_not_text_guesses() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let key = "a".repeat(64);
    for rig in registry::all().take(73) {
        assert!(Contract::capture(rig, "previous original path", &key)
            .unwrap()
            .is_none());
    }
    for (name, profile) in [
        ("bentoo-brand", Profile::Brand),
        ("rust-runtime", Profile::Runtime),
    ] {
        let rig = registry::all().find(|rig| rig.name == name).unwrap();
        let source = fs::read_to_string(root.join(entry_path(rig))).unwrap();
        let contract = Contract::capture(rig, &source, &key).unwrap().unwrap();
        assert!(contract.call_sites >= 2);
        let wrapped = contract.entry(&source).unwrap();
        assert_eq!(
            wrapped.matches(source.split_once('\n').unwrap().1).count(),
            1
        );
        assert_eq!(
            wrapped
                .matches(";__bentooCompleteSourceAssertions(")
                .count(),
            1
        );
        assert!(!contract.bootstrap.contains("process."));
        assert!(Contract::capture(rig, &format!("{source}\n// changed"), &key).is_err());
        assert!(structural_audit(&format!("{source}\nconst alias=assert;"), profile).is_err());
        for bad in [
            source.replace(
                "import assert from 'node:assert/strict'",
                "import { default as assert } from 'node:assert/strict'",
            ),
            source.replace("assert.equal(", "assert['equal']("),
            format!("{source}\nimport extra from 'node:crypto';"),
            format!("{source}\nassert.strict.equal(1,1);"),
        ] {
            assert!(
                structural_audit(&bad, profile).is_err(),
                "unreviewed import/member shape passed"
            );
        }
        if profile == Profile::Runtime {
            for bad in [
                source.replace("/disposed/", "/disposed/i"),
                source.replace("/disposed/", "Error"),
                source.replace("other.read()", "other.read(1)"),
                source.replace("() => other.read()", "async () => other.read()"),
            ] {
                assert!(structural_audit(&bad, profile).is_err());
            }
        }
    }
}
#[test]
fn assertion_finalization_is_mandatory_unique_last_and_matches_real_calls() {
    let contract = Contract::new(Profile::Runtime, 2, &"a".repeat(64)).unwrap();
    let marker = json!({"kind":"source-file-audit","op":"assertions-finalized","path":contract.name(),"count":3,"seq":2});
    let read = json!({"kind":"source-file-audit","op":"read","path":"file","seq":1});
    let valid = json!({"results":[{"kind":"result","checks":3,"nodeAssertions":3,"failures":0}],"fileAudits":[read,marker]});
    let filtered = contract.validate(&valid).unwrap();
    assert_eq!(
        filtered["fileAudits"],
        json!([valid["fileAudits"][0].clone()])
    );
    assert_eq!(
        valid["fileAudits"].as_array().unwrap().len(),
        2,
        "never mutate retained evidence"
    );
    for (field, value) in [
        ("op", json!("read")),
        ("path", json!(Profile::Brand.name())),
        ("count", json!(4)),
        ("seq", json!(1)),
        ("capability", json!("forged")),
    ] {
        let mut bad = valid.clone();
        bad["fileAudits"][1][field] = value;
        assert!(contract.validate(&bad).is_err(), "{field}");
    }
    for bad in [
        json!({"results":[],"fileAudits":valid["fileAudits"]}),
        json!({"results":[valid["results"][0].clone(),valid["results"][0].clone()],"fileAudits":valid["fileAudits"]}),
        json!({"results":valid["results"],"fileAudits":[]}),
        json!({"results":valid["results"],"fileAudits":[valid["fileAudits"][1].clone(),valid["fileAudits"][1].clone()]}),
        json!({"results":valid["results"],"fileAudits":[valid["fileAudits"][1].clone(),valid["fileAudits"][0].clone()]}),
    ] {
        assert!(contract.validate(&bad).is_err());
    }
    for field in ["checks", "nodeAssertions", "failures"] {
        let mut bad = valid.clone();
        bad["results"][0][field] = json!(9);
        assert!(contract.validate(&bad).is_err(), "{field}");
    }
}

enum Footer {
    Normal,
    Duplicate,
    WrongKey,
    Missing,
}
fn fixture(
    tools: &deps::NativeDeps,
    browser: &Browser,
    profile: Profile,
    body: &str,
    footer: Footer,
) -> (Value, io::Result<()>) {
    let stage = frontend::Stage::new().unwrap();
    let capability = Capability::new(json!({})).unwrap();
    let contract = Contract::new(profile, 2, &capability.key).unwrap();
    let mut allowed = BTreeMap::new();
    contract.prepare(&stage.path, &mut allowed).unwrap();
    let source = match footer {
        Footer::Normal => contract.wrap(body),
        Footer::Duplicate => {
            let mut text = contract.wrap(body);
            text.push_str(&format!(
                "__bentooCompleteSourceAssertions({});",
                json!(contract.token)
            ));
            text
        }
        Footer::WrongKey => format!("{body}\n__bentooCompleteSourceAssertions('forged');"),
        Footer::Missing => body.to_string(),
    };
    let entry = write(&stage.path, "entry.mjs", &source, &mut allowed).unwrap();
    let bundle = bundle_configured(
        &tools.esbuild,
        &stage.path,
        &entry,
        &allowed,
        None,
        Some(&contract),
    )
    .unwrap();
    let bootstrap = format!("{}\n{}", capability.bootstrap, contract.bootstrap);
    let (result, verdict) = script_tests::execute_worker_with_terminal_audit(
        browser,
        &stage.path,
        &bundle,
        2,
        false,
        "UTC",
        script_tests::WorkerAudit {
            terminal_token: None,
            trusted_bootstrap: &bootstrap,
            audit_token: Some(&capability.key),
            reviewed_skip_note: None,
        },
    )
    .unwrap();
    let verdict = verdict.and_then(|_| contract.validate(&result).map(|_| ()));
    assert!(!serde_json::to_string(&result)
        .unwrap()
        .contains(&contract.token));
    assert!(!serde_json::to_string(&result)
        .unwrap()
        .contains(&capability.key));
    (result, verdict)
}
#[test]
#[ignore = "requires native esbuild/Chrome; real assertion counts, one-shot finalization, narrow throws and import refusals"]
fn chrome_closed_assertion_profiles_preserve_execution_and_refuse_counter_or_throws_forgery() {
    let tools = deps::prepare(&crate::default_root().unwrap()).unwrap();
    let browser = Browser::launch().unwrap();
    let prefix = "import assert from 'node:assert/strict';assert.equal(1,1);assert.equal(2,2);";
    for profile in [Profile::Brand, Profile::Runtime] {
        let (result, verdict) = fixture(&tools, &browser, profile, prefix, Footer::Normal);
        assert!(verdict.is_ok(), "{result:#}: {verdict:?}");
        assert_eq!(result["results"][0]["checks"], 2);
        for footer in [Footer::Duplicate, Footer::WrongKey] {
            let (result, verdict) = fixture(&tools, &browser, profile, prefix, footer);
            assert!(verdict.is_err(), "{result:#}");
        }
        // Even a publicly forged completion with the right real assertion
        // count lacks the private authenticated final audit marker.
        let (result, verdict) = fixture(
            &tools,
            &browser,
            profile,
            &format!("{prefix}__bentooDone({{checks:2,failures:0}});"),
            Footer::Missing,
        );
        assert!(verdict.is_err(), "{result:#}");
    }
    for body in [
        format!(
            "{prefix}let calls=0;const other={{read(){{calls++;throw new Error('disposed')}}}};assert.throws(()=>other.read(),/disposed/);assert.equal(calls,1);"
        ),
        format!(
            "{prefix}const error=new Error('active');error.name='disposed';assert.throws(()=>{{throw error}},/disposed/);"
        ),
    ] {
        let (result, verdict) = fixture(&tools, &browser, Profile::Runtime, &body, Footer::Normal);
        assert!(verdict.is_ok(), "{result:#}: {verdict:?}");
    }
    for body in [
        format!("{prefix}assert.throws(()=>1,/disposed/);"),
        format!("{prefix}assert.throws(()=>{{throw new Error('active')}},/disposed/);"),
        format!(
            "{prefix}try{{assert.throws(()=>{{throw new Error('disposed')}},/disposed/i)}}catch{{}}"
        ),
        format!("{prefix}try{{assert.throws(()=>{{throw new Error('disposed')}},Error)}}catch{{}}"),
        format!("{prefix}try{{assert.throws(()=>{{throw new Error('disposed')}})}}catch{{}}"),
        format!("{prefix}try{{assert.throws=()=>{{}}}}catch{{}}"),
    ] {
        let (result, verdict) = fixture(&tools, &browser, Profile::Runtime, &body, Footer::Normal);
        assert!(verdict.is_err(), "{result:#}");
    }
    let (result, verdict) = fixture(
        &tools,
        &browser,
        Profile::Brand,
        &format!(
            "{prefix}try{{assert.throws(()=>{{throw new Error('disposed')}},/disposed/)}}catch{{}}"
        ),
        Footer::Normal,
    );
    assert!(
        verdict.is_err(),
        "unreviewed brand profile widened: {result:#}"
    );
    let stage = frontend::Stage::new().unwrap();
    let contract = Contract::new(Profile::Runtime, 2, &"a".repeat(64)).unwrap();
    let mut allowed = BTreeMap::new();
    contract.prepare(&stage.path, &mut allowed).unwrap();
    for body in [
        "import {throws} from 'node:assert/strict';throws(()=>{},/disposed/);",
        "import assert from 'node:assert';assert(true);",
        "import fs from 'node:fs/promises';await fs.readFile('/unknown');",
    ] {
        let entry = write(&stage.path, "entry.mjs", body, &mut allowed).unwrap();
        assert!(
            bundle_configured(
                &tools.esbuild,
                &stage.path,
                &entry,
                &allowed,
                None,
                Some(&contract)
            )
            .is_err(),
            "unreviewed import resolved: {body}"
        );
    }
}
