// SPDX-License-Identifier: MIT
use super::*;

#[test]
fn whole_source_const_helpers_only_wrap_the_exact_initializer_and_preserve_original_assertions() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let audit_key = "a".repeat(64);
    let terminal = "b".repeat(64);
    for rig in registry::all().take(79) {
        assert!(Contract::capture(rig, "old profile path", &audit_key)
            .unwrap()
            .is_none());
    }
    for name in [
        "anim-elements",
        "doc-layout",
        "tokenize",
        "codediff",
        "locale-resolve",
        "slides-starterdeck",
    ] {
        let rig = registry::all().find(|rig| rig.name == name).unwrap();
        let source = fs::read_to_string(root.join(entry_path(rig))).unwrap();
        let profile = Profile::for_name(name).unwrap();
        let contract = Contract::capture(rig, &source, &audit_key)
            .unwrap()
            .unwrap();
        assert_eq!(
            contract.call_sites,
            match name {
                "anim-elements" => 9,
                "doc-layout" => 12,
                "tokenize" => 19,
                "codediff" => 16,
                "locale-resolve" => 8,
                "slides-starterdeck" => 19,
                _ => unreachable!(),
            }
        );
        let selected = profile.terminal.then_some(terminal.as_str());
        let entry = contract.entry(&source, selected).unwrap();
        let (start, end) = contract.initializer;
        let wrapper = format!(
            "__bentooSourceConstHelperWrap({}, {})",
            json!(contract.key),
            &source[start..end]
        );
        assert_eq!(entry.matches(&wrapper).count(), 1);
        let restored = entry.replacen(&wrapper, &source[start..end], 1);
        let original = source
            .strip_prefix("#!")
            .and_then(|_| source.split_once('\n').map(|(_, rest)| rest))
            .unwrap_or(&source);
        assert_eq!(
            restored.matches(original).count(),
            1,
            "the complete original body must survive restoring only the outer initializer call"
        );
        assert_eq!(
            entry.matches(&source[start..end]).count(),
            1,
            "the original arrow expression is byte-exact and appears once"
        );
        assert!(contract
            .entry(&format!("{source}\n//changed"), selected)
            .is_err());
        assert!(contract
            .entry(
                &source,
                if selected.is_some() {
                    None
                } else {
                    Some(terminal.as_str())
                }
            )
            .is_err());
        let changed = Rig {
            pin: "changed",
            ..*rig
        };
        assert!(Contract::capture(&changed, &source, &audit_key).is_err());
        for mutant in [
            format!("{source}\nconst alias={};", profile.helper),
            format!("{source}\n{}.name;", profile.helper),
            source.replacen(
                &format!("const {} =", profile.helper),
                &format!("let {} =", profile.helper),
                1,
            ),
            source.replacen(
                &format!("const {} =", profile.helper),
                &format!("const {} = async", profile.helper),
                1,
            ),
            format!("{source}\nconst {}=()=>true;", profile.helper),
            format!("{source}\nnew {}(true,'wrong');", profile.helper),
            format!("{source}\n{}?.(true,'wrong');", profile.helper),
            format!("{source}\n{}.call(null,true,'wrong');", profile.helper),
        ] {
            assert!(
                structural_audit(&mutant, profile).is_err(),
                "unreviewed helper shape: {name}"
            );
        }
    }
}
fn marker(profile: Profile, op: &str, count: usize, seq: usize) -> Value {
    json!({"kind":"source-file-audit","op":op,"path":profile.name,"helper":profile.helper,"count":count,"failures":0,"seq":seq})
}
#[test]
fn source_helper_audits_require_unique_first_init_last_final_and_original_failure_agreement() {
    let profile = Profile::for_name("doc-layout").unwrap();
    let contract = Contract::new(profile, &"a".repeat(64)).unwrap();
    let original = json!({"results":[{"kind":"result","checks":12,"failures":0}],"fileAudits":[marker(profile,"source-helper-initialized",0,1),{"kind":"source-file-audit","op":"read","path":"save.ts","seq":2},marker(profile,"source-helper-finalized",12,3)]});
    let projected = contract.validate(&original).unwrap();
    assert_eq!(
        projected["fileAudits"],
        json!([{"kind":"source-file-audit","op":"read","path":"save.ts","seq":1}])
    );
    assert_eq!(original["fileAudits"].as_array().unwrap().len(), 3);
    for (index, field, value) in [
        (0, "count", json!(1)),
        (0, "path", json!("other")),
        (0, "helper", json!("check")),
        (0, "failures", json!(1)),
        (0, "seq", json!(2)),
        (2, "count", json!(11)),
        (2, "failures", json!(1)),
        (2, "capability", json!("forged")),
    ] {
        let mut bad = original.clone();
        bad["fileAudits"][index][field] = value;
        assert!(contract.validate(&bad).is_err(), "{index}/{field}");
    }
    for bad in [
        json!({"results":[],"fileAudits":original["fileAudits"]}),
        json!({"results":[original["results"][0].clone(),original["results"][0].clone()],"fileAudits":original["fileAudits"]}),
        json!({"results":original["results"],"fileAudits":[]}),
        json!({"results":original["results"],"fileAudits":[original["fileAudits"][0].clone(),original["fileAudits"][0].clone(),original["fileAudits"][2].clone()]}),
        json!({"results":original["results"],"fileAudits":[original["fileAudits"][1].clone(),original["fileAudits"][0].clone(),original["fileAudits"][2].clone()]}),
        json!({"results":original["results"],"fileAudits":[original["fileAudits"][0].clone(),original["fileAudits"][2].clone(),original["fileAudits"][1].clone()]}),
    ] {
        assert!(contract.validate(&bad).is_err());
    }
    let mut unknown = original.clone();
    unknown["fileAudits"][1]["op"] = json!("write");
    let projected = contract.validate(&unknown).unwrap();
    assert_eq!(
        projected["fileAudits"][0]["op"], "write",
        "unknown operations must reach the existing rejecting FS validator"
    );
}
fn fixture(
    tools: &deps::NativeDeps,
    browser: &Browser,
    profile: Profile,
    extra: &str,
) -> (Value, io::Result<()>) {
    let stage = frontend::Stage::new().unwrap();
    let capability = Capability::new(json!({})).unwrap();
    let mut contract = Contract::new(profile, &capability.key).unwrap();
    let terminal = profile
        .terminal
        .then(script_tests::terminal_registration_token)
        .transpose()
        .unwrap();
    // A rig's failure counter is either a plain binding or the length of
    // an array of failures.
    let counter = (profile.failures != "FAILS.length").then_some(profile.failures);
    let binding = if let Some(name) = counter {
        format!("let {name}=0;")
    } else {
        "const FAILS=[];".to_owned()
    };
    let fail = if let Some(name) = counter {
        format!("{name}++;")
    } else {
        "FAILS.push('failed');".to_owned()
    };
    let params = profile.params.join(",");
    let cond = profile.params[profile.condition];
    let calls = if profile.condition == 0 {
        format!(
            "{}(true,'one');{}(true,'two');",
            profile.helper, profile.helper
        )
    } else {
        format!(
            "{}('one',true);{}('two',true);",
            profile.helper, profile.helper
        )
    };
    let exit = if profile.terminal {
        "process.exit(FAILS.length ? 1 : 0);"
    } else {
        ""
    };
    let source = format!(
        "{binding}const {}=({params})=>{{if(!{cond}){{{fail}}}}};{calls}{extra}{exit}",
        profile.helper
    );
    let (start, end, calls) = structural_audit(&source, profile).unwrap();
    contract.initializer = (start, end);
    contract.call_sites = calls;
    let wrapped = contract.wrap(&source, terminal.as_deref());
    let mut allowed = BTreeMap::new();
    let entry = write(&stage.path, "entry.mjs", &wrapped, &mut allowed).unwrap();
    let bundle = bundle(&tools.esbuild, &stage.path, &entry, &allowed).unwrap();
    let bootstrap = format!("{}\n{}", capability.bootstrap, contract.bootstrap);
    let (result, verdict) = script_tests::execute_worker_with_terminal_audit(
        browser,
        &stage.path,
        &bundle,
        2,
        false,
        "UTC",
        script_tests::WorkerAudit {
            terminal_token: terminal.as_deref(),
            trusted_bootstrap: &bootstrap,
            audit_token: Some(&capability.key),
            reviewed_skip_note: None,
        },
    )
    .unwrap();
    let verdict = verdict
        .and_then(|_| contract.validate(&result))
        .and_then(|projected| {
            if projected["fileAudits"] == json!([]) {
                Ok(())
            } else {
                Err(invalid("unexpected read in helper-only fixture"))
            }
        });
    let serialized = serde_json::to_string(&result).unwrap();
    assert!(!serialized.contains(&contract.key));
    assert!(!serialized.contains(&capability.key));
    (result, verdict)
}
#[test]
#[ignore = "requires native esbuild/Chrome; real original-helper calls, private bad/lexical agreement and authenticated lifecycle failures"]
fn chrome_source_const_helper_observation_preserves_real_calls_and_refuses_counter_and_registration_forgery(
) {
    let tools = deps::prepare(&crate::default_root().unwrap()).unwrap();
    let browser = Browser::launch().unwrap();
    for name in [
        "anim-elements",
        "doc-layout",
        "tokenize",
        "codediff",
        "locale-resolve",
        "slides-starterdeck",
    ] {
        let profile = Profile::for_name(name).unwrap();
        let (result, verdict) = fixture(&tools, &browser, profile, "");
        assert!(verdict.is_ok(), "{name}: {result:#}: {verdict:?}");
        assert_eq!(result["results"][0]["checks"], 2);
        let original_fail = if profile.condition == 0 {
            format!("{}(false,'failure');", profile.helper)
        } else {
            format!("{}('failure',false);", profile.helper)
        };
        let erase = if profile.failures == "FAILS.length" {
            "FAILS.length=0;".to_owned()
        } else {
            format!("{}=0;", profile.failures)
        };
        for extra in [
            original_fail.clone(),
            format!("{original_fail}{erase}"),
            "try{__bentooSourceConstHelperWrap('forged',()=>{})}catch{}".into(),
            "try{__bentooSourceConstHelperFinish('forged',0)}catch{}".into(),
            "__bentooDone({checks:2,failures:0});".into(),
        ] {
            let (result, verdict) = fixture(&tools, &browser, profile, &extra);
            assert!(verdict.is_err(), "{name}: {result:#}");
        }
    }
}

#[test]
fn one_hook_registration_may_lead_the_source_helper_events_and_nothing_else_may() {
    let profile = Profile::for_name("slides-starterdeck").unwrap();
    let contract = Contract::new(profile, &"a".repeat(64)).unwrap();
    let hook = |op: &str| json!({"kind":"source-file-audit","op":op,"path":"@ts-hook","sha256":"b".repeat(64),"bytes":3558,"seq":1});
    let mut led = json!({"results":[{"kind":"result","checks":941,"failures":0}],"fileAudits":[
        hook("ts-hook-registered"),
        marker(profile,"source-helper-initialized",0,2),
        marker(profile,"source-helper-finalized",941,3)
    ]});
    // The one registration leads, survives projection with its own sequence
    // number restored, and reaches the hook contract that audits it.
    let projected = contract.validate(&led).unwrap();
    assert_eq!(
        projected["fileAudits"],
        json!([{"kind":"source-file-audit","op":"ts-hook-registered","path":"@ts-hook",
            "sha256":"b".repeat(64),"bytes":3558,"seq":1}])
    );
    led["fileAudits"][0]["op"] = json!("css-hook-registered");
    assert!(contract.validate(&led).is_ok());
    // Whether the registration ran at all is the hook contract's audit:
    // the helper audit accepts the lifecycle without it and renumbers.
    let unhooked = json!({"results":led["results"],"fileAudits":[
        marker(profile,"source-helper-initialized",0,1),
        marker(profile,"source-helper-finalized",941,2)
    ]});
    let projected = contract.validate(&unhooked).unwrap();
    assert_eq!(projected["fileAudits"], json!([]));
    // Two registrations, a registration after the helper, an ordinary read
    // before the helper, or an unreviewed leading operation are all refused.
    for bad in [
        json!({"results":led["results"],"fileAudits":[hook("ts-hook-registered"),hook("css-hook-registered"),marker(profile,"source-helper-initialized",0,3),marker(profile,"source-helper-finalized",941,4)]}),
        json!({"results":led["results"],"fileAudits":[marker(profile,"source-helper-initialized",0,1),hook("ts-hook-registered"),marker(profile,"source-helper-finalized",941,3)]}),
        json!({"results":led["results"],"fileAudits":[{"kind":"source-file-audit","op":"read","path":"save.ts","seq":1},marker(profile,"source-helper-initialized",0,2),marker(profile,"source-helper-finalized",941,3)]}),
        json!({"results":led["results"],"fileAudits":[{"kind":"source-file-audit","op":"write","path":"save.ts","seq":1},marker(profile,"source-helper-initialized",0,2),marker(profile,"source-helper-finalized",941,3)]}),
        json!({"results":led["results"],"fileAudits":[hook("ts-hook-registered"),marker(profile,"source-helper-initialized",1,2),marker(profile,"source-helper-finalized",941,3)]}),
        json!({"results":led["results"],"fileAudits":[hook("ts-hook-registered"),marker(profile,"source-helper-initialized",0,2)]}),
    ] {
        assert!(contract.validate(&bad).is_err(), "{bad}");
    }
    // A rig reviewed without a hook is held to the earlier rule: its
    // helper's initialization is still the very first event, and a leading
    // registration is refused rather than tolerated.
    let plain = Profile::for_name("doc-layout").unwrap();
    let plain_contract = Contract::new(plain, &"a".repeat(64)).unwrap();
    let good = json!({"results":[{"kind":"result","checks":12,"failures":0}],"fileAudits":[
        marker(plain,"source-helper-initialized",0,1),
        {"kind":"source-file-audit","op":"read","path":"save.ts","seq":2},
        marker(plain,"source-helper-finalized",12,3)
    ]});
    assert!(plain_contract.validate(&good).is_ok());
    let mut led_plain = good.clone();
    led_plain["fileAudits"] = json!([
        hook("ts-hook-registered"),
        marker(plain,"source-helper-initialized",0,2),
        {"kind":"source-file-audit","op":"read","path":"save.ts","seq":3},
        marker(plain,"source-helper-finalized",12,4)
    ]);
    assert!(plain_contract.validate(&led_plain).is_err());
}
