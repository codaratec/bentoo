// SPDX-License-Identifier: MIT
use super::*;

fn snapshot(root: &Path, rig: &Rig) -> Snapshot {
    Snapshot::capture(root, manifest(rig)).unwrap()
}
#[test]
fn relay_observer_keeps_whole_original_bytes_and_import_order_with_closed_source_admission() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let audit = "a".repeat(64);
    let terminal = "b".repeat(64);
    for rig in registry::all().take(83) {
        assert!(!is_relay(rig));
    }
    for name in ["relay-auth", "relay-broadcast", "relay-blob-errors"] {
        let rig = registry::all().find(|r| r.name == name).unwrap();
        let captured = snapshot(&root, rig);
        let source = captured.text(&entry_path(rig)).unwrap();
        let harness = captured.text(HARNESS).unwrap();
        let contract = Contract::capture(rig, &captured, &audit).unwrap().unwrap();
        let entry = contract.entry(source, Some(&terminal)).unwrap();
        let original = source
            .strip_prefix("#!")
            .and_then(|_| source.split_once('\n').map(|(_, s)| s))
            .unwrap_or(source);
        assert_eq!(entry.matches(original).count(), 1);
        assert_eq!(
            entry.matches("import ").count(),
            original.matches("import ").count(),
            "no extra imports may move harness side effects"
        );
        let wrapped = contract.module(HARNESS, harness).unwrap();
        assert!(wrapped.starts_with(harness));
        assert_eq!(wrapped.matches(harness).count(), 1);
        assert!(wrapped[harness.len()..].starts_with("\n;ok = __bentooRelayObserve("));
        assert_eq!(
            contract
                .module(WORKER, captured.text(WORKER).unwrap())
                .unwrap(),
            captured.text(WORKER).unwrap()
        );
        assert!(contract.entry(source, None).is_err());
        assert!(contract.entry(source, Some("wrong")).is_err());
        assert!(contract
            .entry(&format!("{source}\n// changed"), Some(&terminal))
            .is_err());
        assert!(contract
            .module(HARNESS, &format!("{harness}\n// changed"))
            .is_err());
        let drift = Rig {
            pin: "changed",
            ..*rig
        };
        assert!(Contract::capture(&drift, &captured, &audit).is_err());
        assert!(Contract::capture(rig, &captured, "wrong").is_err());
        let evidence = contract.evidence().to_string();
        assert!(!evidence.contains(&contract.key));
    }
}
#[test]
fn relay_ast_contract_rejects_aliases_missing_duplicate_and_widened_calls_or_runtime_process_reads()
{
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for name in ["relay-auth", "relay-broadcast", "relay-blob-errors"] {
        let profile = Profile::for_name(name).unwrap();
        let source = fs::read_to_string(root.join(format!("scripts/test-{name}.ts"))).unwrap();
        entry_audit(&source, profile).unwrap();
        let last = format!("finish('{}')", profile.final_name);
        for mutant in [
            format!("{source}\nconst alias=ok;"),
            format!("{source}\nok.name;"),
            format!("{source}\nfinish.call(null,'wrong');"),
            source.replacen(&last, "void 0", 1),
            source.replacen(&last, &format!("{last};{last}"), 1),
            source.replacen(&last, "finish('wrong')", 1),
            source.replacen(&last, &format!("process.exit(0);{last}"), 1),
            source.replacen("ok(", "new ok(", 1),
            source.replacen("ok(", "ok?.(", 1),
            source.replacen("ok(", "ok.call(null,", 1),
            source.replacen("./lib/relay-harness.ts", "./lib/unapproved-harness.ts", 1),
        ] {
            assert!(
                entry_audit(&mutant, profile).is_err(),
                "{name} accepted changed helper shape"
            );
        }
    }
    let harness = fs::read_to_string(root.join(HARNESS)).unwrap();
    harness_audit(&harness).unwrap();
    for mutant in [
        harness.replacen("export function ok(", "function ok(", 1),
        harness.replacen(
            "export function finish(",
            "export async function finish(",
            1,
        ),
        harness.replacen("process.exit(tally.failures ? 1 : 0)", "process.exit(0)", 1),
        format!("{harness}\nprocess.env.EXTRA;"),
        format!("{harness}\nprocess.exit(tally.failures ? 1 : 0);"),
    ] {
        assert!(harness_audit(&mutant).is_err());
    }
    assert!(Profile::for_name("unknown").is_none());
}
fn marker(profile: Profile, op: &str, count: u64, seq: u64) -> Value {
    json!({"kind":"source-file-audit","op":op,"path":profile.name,"helper":"ok/tally","count":count,"failures":0,"seq":seq})
}
fn receipt(profile: Profile) -> Value {
    json!({"results":[{"kind":"result","checks":2,"failures":0}],"fileAudits":[marker(profile,"relay-helper-initialized",0,1),marker(profile,"relay-helper-finalized",2,2)]})
}
#[test]
fn relay_audit_validates_private_lifecycle_full_sequence_closed_fields_and_only_projects_known_events(
) {
    let profile = Profile::for_name("relay-auth").unwrap();
    let contract = Contract::new(profile, &"a".repeat(64)).unwrap();
    let good = receipt(profile);
    assert_eq!(contract.validate(&good).unwrap()["fileAudits"], json!([]));
    for (field, value) in [
        ("op", json!("forged")),
        ("path", json!("relay-broadcast")),
        ("helper", json!("forged")),
        ("count", json!(0)),
        ("failures", json!(1)),
        ("seq", json!(1)),
        ("kind", json!("result")),
    ] {
        let mut bad = good.clone();
        bad["fileAudits"][1][field] = value;
        assert!(contract.validate(&bad).is_err(), "{field}");
    }
    let mut bad = good.clone();
    bad["fileAudits"][1]["extra"] = json!(true);
    assert!(contract.validate(&bad).is_err());
    for events in [
        json!([]),
        json!([good["fileAudits"][0]]),
        json!([good["fileAudits"][1], good["fileAudits"][0]]),
        json!([
            good["fileAudits"][0],
            marker(profile, "relay-helper-initialized", 0, 2),
            marker(profile, "relay-helper-finalized", 2, 3)
        ]),
    ] {
        let mut bad = good.clone();
        bad["fileAudits"] = events;
        assert!(contract.validate(&bad).is_err());
    }
    let mut unknown = good.clone();
    unknown["fileAudits"] = json!([marker(profile,"relay-helper-initialized",0,1),{"kind":"source-file-audit","op":"write","path":"not-allowed","seq":2},marker(profile,"relay-helper-finalized",2,3)]);
    let projected = contract.validate(&unknown).unwrap();
    assert_eq!(
        projected["fileAudits"],
        json!([{"kind":"source-file-audit","op":"write","path":"not-allowed","seq":1}])
    );
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let rig = registry::all().find(|r| r.name == "relay-auth").unwrap();
    let snapshot = snapshot(&root, rig);
    assert!(
        validate_audits(&projected, &snapshot, &[], &[]).is_err(),
        "unknown operations must reach the original FS refusal"
    );
}
fn fixture(
    tools: &deps::NativeDeps,
    browser: &Browser,
    body: &str,
    finish: bool,
    register: bool,
) -> (Value, io::Result<()>) {
    let stage = frontend::Stage::new().unwrap();
    let capability = Capability::new(json!({})).unwrap();
    let contract =
        Contract::new(Profile::for_name("relay-auth").unwrap(), &capability.key).unwrap();
    let terminal = script_tests::terminal_registration_token().unwrap();
    let footer = if finish {
        "process.exit(tally.failures ? 1 : 0);"
    } else {
        ""
    };
    let registration = if register {
        format!(
            "ok=__bentooRelayObserve({},ok,()=>tally);",
            json!(contract.key)
        )
    } else {
        String::new()
    };
    let source = format!(
        "__bentooSetTerminalCapture({},()=>__bentooRelayFinalize({}));\nconst tally={{checks:0,failures:0}};function ok(cond){{tally.checks++;if(!cond)tally.failures++;if(this?.tag==='throw')throw this;return this;}}\n{registration}\n{body}\n{footer}\n__bentooTerminalFallthrough();",
        json!(terminal),
        json!(contract.key)
    );
    // Synthetic controls alone may refer to the capability; registry execution
    // never accepts arbitrary scripts or configurable observer expressions.
    let source = source.replace("__PRIVATE_KEY__", &json!(contract.key).to_string());
    let mut allowed = BTreeMap::new();
    let entry = write(&stage.path, "entry.mjs", &source, &mut allowed).unwrap();
    let bundled = bundle(&tools.esbuild, &stage.path, &entry, &allowed).unwrap();
    let (result, verdict) = script_tests::execute_worker_with_terminal_audit(
        browser,
        &stage.path,
        &bundled,
        2,
        false,
        "UTC",
        script_tests::WorkerAudit {
            terminal_token: Some(&terminal),
            trusted_bootstrap: &format!("{}\n{}", capability.bootstrap, contract.bootstrap),
            audit_token: Some(&capability.key),
            reviewed_skip_note: None,
        },
    )
    .unwrap();
    let verdict = verdict
        .and_then(|_| contract.validate(&result))
        .and_then(|r| {
            if r["fileAudits"] == json!([]) {
                Ok(())
            } else {
                Err(invalid("unexpected fixture audit"))
            }
        });
    let printed = result.to_string();
    assert!(!printed.contains(&contract.key));
    assert!(!printed.contains(&capability.key));
    (result, verdict)
}
#[test]
#[ignore = "requires native esbuild/Chrome; genuine exported calls and private tally/lifecycle/host refusal controls"]
fn chrome_relay_observer_forwards_real_calls_and_refuses_fake_zero_missing_finish_and_caught_denials(
) {
    let tools = deps::prepare(&crate::default_root().unwrap()).unwrap();
    let browser = Browser::launch().unwrap();
    let positive = "const a={tag:'return'},b={tag:'throw'};if(ok.call(a,true)!==a)throw Error('return/this changed');let same=false;try{ok.call(b,true)}catch(e){same=e===b}if(!same)throw Error('genuine exception changed');";
    let (result, verdict) = fixture(&tools, &browser, positive, true, true);
    assert!(verdict.is_ok(), "{result:#} {verdict:?}");
    assert_eq!(result["results"][0]["checks"], 2);
    for body in [
        "tally.checks=2;",
        "ok(true);ok(true);tally.checks=0;",
        "ok(true);ok(false);tally.failures=0;",
        "ok(true);ok(true);try{__bentooRelayObserve(__PRIVATE_KEY__,ok,()=>tally)}catch{}",
        "ok(true);ok(true);try{__bentooRelayFinalize('forged')}catch{}",
        "ok(true);ok(true);try{__bentooRelayObserve('forged',()=>{},()=>tally)}catch{}",
        "ok(true);ok(true);try{fetch('https://forbidden.invalid')}catch{}",
        "ok(true);ok(true);try{setTimeout(()=>{},1)}catch{}",
        "ok(true);ok(true);try{new ok(true)}catch{}",
        "ok(true);ok(true);__bentooDone({checks:2,failures:0});",
        "ok(true);ok(true);__bentooRelayFinalize(__PRIVATE_KEY__);try{ok(true)}catch{}",
    ] {
        let (result, verdict) = fixture(&tools, &browser, body, true, true);
        assert!(verdict.is_err(), "{body}: {result:#}");
    }
    let (result, verdict) = fixture(&tools, &browser, "ok(true);ok(true);", false, true);
    assert!(verdict.is_err(), "missing original finish: {result:#}");
    let (result, verdict) = fixture(&tools, &browser, "ok(true);ok(true);", true, false);
    assert!(verdict.is_err(), "missing private observer: {result:#}");
}

#[test]
#[ignore = "requires native esbuild; full original graphs and executable forbidden-host reads over pinned captured bytes"]
fn original_relay_graphs_have_no_external_or_new_host_capability_and_keep_native_esm_order() {
    let root = crate::default_root().unwrap();
    let tools = deps::prepare(&root).unwrap();
    let stage = frontend::Stage::new().unwrap();
    let rigs = registry::all().filter(|r| is_relay(r)).collect::<Vec<_>>();
    let paths = rigs
        .iter()
        .flat_map(|rig| manifest(rig))
        .collect::<BTreeSet<_>>();
    let snapshot = Snapshot::capture(&root, paths.iter().cloned()).unwrap();
    let mut allowed = BTreeMap::new();
    for path in &paths {
        write(
            &stage.path,
            path,
            snapshot.text(path).unwrap(),
            &mut allowed,
        )
        .unwrap();
    }
    let dangerous = [
        "process",
        "globalThis.process",
        "self.process",
        "fetch",
        "WebSocket",
        "Buffer",
        "setTimeout",
        "setInterval",
        "requestAnimationFrame",
        "requestIdleCallback",
        "Function",
        "eval",
        "require",
        "Worker",
        "XMLHttpRequest",
        "EventSource",
        "WebTransport",
        "importScripts",
        "global",
        "window",
        "document",
        "navigator",
        "location",
        "self",
        "globalThis",
    ];
    for (at, path) in paths.iter().enumerate() {
        let output = format!("audit-{at}.mjs");
        let mut command = Command::new(&tools.esbuild);
        command
            .current_dir(&stage.path)
            .arg(path)
            .args([
                "--format=esm",
                "--platform=neutral",
                "--tree-shaking=false",
                "--target=es2022",
                "--log-level=warning",
            ])
            .arg(format!("--outfile={output}"));
        for global in dangerous {
            let marker = format!("__M19_{}", global.replace('.', "_"));
            assert!(!snapshot.text(path).unwrap().contains(&marker));
            command.arg(format!("--define:{global}={marker}"));
        }
        native_output(&mut command, "native relay host-global AST audit").unwrap();
        let compiled = fs::read_to_string(stage.path.join(output)).unwrap();
        let actual = compiled
            .lines()
            .filter(|line| line.contains("__M19_"))
            .map(str::trim)
            .collect::<Vec<_>>();
        let expected = match path.as_str() {
            HARNESS => vec![
                "__M19_globalThis.Response = FakeResponse;",
                "__M19_globalThis.WebSocketPair = function() {",
                "__M19_process.exit(tally.failures ? 1 : 0);",
            ],
            "scripts/test-relay-blob-errors.ts" => vec![
                "const NativeResponse = __M19_globalThis.Response;",
                "__M19_globalThis.Response = NativeResponse;",
            ],
            _ => vec![],
        };
        assert_eq!(actual, expected, "{path}: {compiled}");
    }
    for rig in rigs {
        let entry = entry_path(rig);
        let meta = format!("{}-graph.json", rig.name);
        native_output(
            Command::new(&tools.esbuild)
                .current_dir(&stage.path)
                .arg(&entry)
                .args([
                    "--bundle",
                    "--platform=browser",
                    "--format=esm",
                    "--target=es2022",
                    "--log-level=warning",
                ])
                .arg(format!("--outfile={}-graph.mjs", rig.name))
                .arg(format!("--metafile={meta}")),
            "native original relay graph audit",
        )
        .unwrap();
        let meta: Value =
            serde_json::from_slice(&fs::read(stage.path.join(meta)).unwrap()).unwrap();
        let actual = meta["inputs"]
            .as_object()
            .unwrap()
            .keys()
            .cloned()
            .collect::<BTreeSet<_>>();
        assert_eq!(actual, manifest(rig).into_iter().collect());
        for output in meta["outputs"].as_object().unwrap().values() {
            assert_eq!(
                output["imports"],
                json!([]),
                "original relay graph gained an external capability"
            );
        }
    }
    snapshot.verify().unwrap();
}
