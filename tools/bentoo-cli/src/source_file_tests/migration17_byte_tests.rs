// SPDX-License-Identifier: MIT
use super::*;

#[test]
fn byte_profiles_require_exact_whole_entries_and_one_closed_ast_site() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let old = Snapshot::capture(&root, Vec::<String>::new()).unwrap();
    for rig in registry::all().take(76) {
        assert!(Contract::capture(rig, &old, &"a".repeat(64))
            .unwrap()
            .is_none());
    }
    for name in ["webext-release", "webext-serve", "devices"] {
        let rig = registry::all().find(|rig| rig.name == name).unwrap();
        let snapshot = Snapshot::capture(&root, manifest(rig)).unwrap();
        let contract = Contract::capture(rig, &snapshot, &"a".repeat(64))
            .unwrap()
            .unwrap();
        assert!(contract.evidence()["storage"] == "copied");
        let mut changed = Rig {
            pin: "changed",
            ..*rig
        };
        assert!(Contract::capture(&changed, &snapshot, &"a".repeat(64)).is_err());
        changed.pin = rig.pin;
        changed.terminal = !rig.terminal;
        assert!(Contract::capture(&changed, &snapshot, &"a".repeat(64)).is_err());
        let profile = Profile::for_name(name).unwrap();
        assert_eq!(profile.uint8_view, name == "webext-serve");
        assert_eq!(contract.evidence()["uint8_view"], profile.uint8_view);
        let source = snapshot.text(profile.byte_source).unwrap();
        assert_eq!(audit_source(source, profile.encoding).unwrap(), 1);
        assert!(audit_source(
            &source.replace("Buffer.from(", "Buffer['from']("),
            profile.encoding
        )
        .is_err());
        assert!(
            audit_source(&format!("{source}\nconst stolen=Buffer;"), profile.encoding).is_err()
        );
    }
    for (source, accepted) in [
        ("Buffer.from(data).toString('base64')", true),
        (
            "// Buffer.from(data).toString('hex')\nconst s='Buffer.alloc(1)';",
            true,
        ),
        ("Buffer.from(data).toString('hex')", false),
        ("Buffer.from(data,0).toString('base64')", false),
        ("Buffer.from(...data).toString('base64')", false),
        ("Buffer.from(data).toString(encoding)", false),
        ("Buffer.from(data)?.toString('base64')", false),
        ("new Buffer(data)", false),
        ("Buffer.alloc(3)", false),
    ] {
        assert_eq!(audit_source(source, "base64").is_ok(), accepted, "{source}");
    }
}
fn event(profile: Profile, sequence: u64) -> Value {
    json!({"kind":"source-file-audit","op":"byte-encoded","path":profile.name,"encoding":"base64","bytes":3,"input_hex":"00ff80","output":"AP+A","seq":sequence})
}
#[test]
fn byte_encoding_projection_authenticates_order_fields_values_and_does_not_hide_other_operations() {
    let profile = Profile::for_name("webext-release").unwrap();
    let contract = Contract::new(profile, &"a".repeat(64)).unwrap();
    let original = json!({"fileAudits":[{"kind":"source-file-audit","op":"read","path":"one","seq":1},event(profile,2),{"kind":"source-file-audit","op":"read","path":"two","seq":3}]});
    let projected = contract.validate(&original).unwrap();
    assert_eq!(original["fileAudits"].as_array().unwrap().len(), 3);
    assert_eq!(original["fileAudits"][2]["seq"], 3);
    assert_eq!(projected["fileAudits"].as_array().unwrap().len(), 2);
    assert_eq!(projected["fileAudits"][1]["seq"], 2);
    for (field, value) in [
        ("kind", json!("result")),
        ("seq", json!(1)),
        ("path", json!("other")),
        ("encoding", json!("hex")),
        ("bytes", json!(-1)),
        ("bytes", json!(LIMIT + 1)),
        ("bytes", json!(4)),
        ("input_hex", json!("00FF80")),
        ("input_hex", json!("00ff8z")),
        ("output", json!("AP-A")),
        ("extra", json!(true)),
        ("capability", json!("forged")),
    ] {
        let mut bad = original.clone();
        bad["fileAudits"][1][field] = value;
        assert!(contract.validate(&bad).is_err(), "{field}");
    }
    assert!(contract.validate(&json!({"fileAudits":[]})).is_err());
    let mut unknown = original.clone();
    unknown["fileAudits"][2]["op"] = json!("write");
    let filtered = contract.validate(&unknown).unwrap();
    assert_eq!(
        filtered["fileAudits"][1]["op"], "write",
        "unknown operations must reach the original rejecting FS validator"
    );
}
fn worker_fixture(
    tools: &deps::NativeDeps,
    browser: &Browser,
    profile: Profile,
    body: &str,
) -> (Value, io::Result<()>) {
    let stage = frontend::Stage::new().unwrap();
    let capability = Capability::new(json!({})).unwrap();
    let contract = Contract::new(profile, &capability.key).unwrap();
    let mut allowed = BTreeMap::new();
    let entry = write(
        &stage.path,
        "entry.mjs",
        &script_tests::source_entry(body, true, None).unwrap(),
        &mut allowed,
    )
    .unwrap();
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
            terminal_token: None,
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
                Err(invalid(
                    "unexpected non-byte audit in closed byte-only fixture",
                ))
            }
        });
    assert!(!serde_json::to_string(&result)
        .unwrap()
        .contains(&capability.key));
    (result, verdict)
}
#[test]
#[ignore = "requires native esbuild/Chrome; actual ArrayBuffer copies, independent Rust encoding and caught-capability refusals"]
fn chrome_closed_signature_bytes_encode_actual_non_ascii_and_reject_caught_unknown_capabilities() {
    let tools = deps::prepare(&crate::default_root().unwrap()).unwrap();
    let browser = Browser::launch().unwrap();
    let vectors = (0..=8)
        .map(|length| {
            (0..length)
                .map(|n| [0, 127, 128, 255, 251, 239, 191, 188][n % 8])
                .collect::<Vec<u8>>()
        })
        .chain([vec![255; 64], (0..=255).collect::<Vec<u8>>()])
        .collect::<Vec<_>>();
    for name in ["webext-release", "webext-serve", "devices"] {
        let profile = Profile::for_name(name).unwrap();
        let expected = vectors
            .iter()
            .map(|bytes| {
                json!([
                    bytes,
                    general_purpose::STANDARD.encode(bytes),
                    general_purpose::URL_SAFE_NO_PAD.encode(bytes)
                ])
            })
            .collect::<Vec<_>>();
        let body = format!(
            r#"let checks=0,failures=0;for(const [input,base,url]of {}){{const bytes=Uint8Array.from(input),wrapped=Buffer.from(bytes.buffer);if(bytes.length)bytes[0]^=255;if(wrapped.toString('base64')!==base||wrapped.toString('base64url')!==url)failures++;checks++;}}const backing=Uint8Array.from([0,1,127,128,255,9,10]);const sliced=backing.buffer.slice(2,5);if(Buffer.from(sliced).toString('base64')!=='f4D/')failures++;checks++;const view=new Uint8Array(backing.buffer,2,3);if(Buffer.from(view.buffer).toString('base64')!=='AAF/gP8JCg==')failures++;checks++;"#,
            json!(expected)
        );
        let (result, verdict) = worker_fixture(&tools, &browser, profile, &body);
        assert!(verdict.is_ok(), "{result:#}: {verdict:?}");
        if profile.uint8_view {
            let expected = [
                vec![0u8, 1, 127, 128, 255, 9, 10],
                vec![1, 127, 128, 255],
                vec![127, 128],
                vec![],
            ]
            .iter()
            .map(|bytes| {
                json!([
                    general_purpose::STANDARD.encode(bytes),
                    general_purpose::URL_SAFE_NO_PAD.encode(bytes)
                ])
            })
            .collect::<Vec<_>>();
            let body = format!(
                r#"let checks=0,failures=0;const expected={};const backing=Uint8Array.from([0,1,127,128,255,9,10]);const part=new Uint8Array(backing.buffer,1,4);const views=[backing,part,part.subarray(1,3),new Uint8Array(backing.buffer,backing.length,0)];const copies=views.map(view=>Buffer.from(view));backing.fill(42);for(let at=0;at<copies.length;at++){{if(copies[at].toString('base64')!==expected[at][0]||copies[at].toString('base64url')!==expected[at][1])failures++;checks++;}}"#,
                json!(expected)
            );
            let (result, verdict) = worker_fixture(&tools, &browser, profile, &body);
            assert!(
                verdict.is_ok(),
                "actual visible/subview/mutation copy: {result:#}: {verdict:?}"
            );
        }
        let prefix = "let checks=2,failures=0;const ab=new Uint8Array([0,255,128]).buffer;Buffer.from(ab).toString('base64');";
        if !profile.uint8_view {
            let body = format!("{prefix}try{{Buffer.from(new Uint8Array(ab))}}catch{{}}");
            let (result, verdict) = worker_fixture(&tools, &browser, profile, &body);
            assert!(
                verdict.is_err(),
                "ArrayBuffer-only profile accepted Uint8Array: {result:#}"
            );
        }
        for mutation in [
            "Buffer.from('text')",
            "Buffer.from('')",
            "Buffer.from(new String('text'))",
            "Buffer.from(new Int8Array(ab))",
            "Buffer.from(new Uint8ClampedArray(ab))",
            "Buffer.from(new Uint16Array(2))",
            "Buffer.from(new DataView(ab))",
            "Buffer.from([0,255,128])",
            "Buffer.from(new Proxy(new Uint8Array(ab),{}))",
            "Buffer.from(new Uint8Array(ab),'utf8')",
            "Buffer.from(new Proxy(ab,{}))",
            "Buffer.from(ab,0)",
            "Buffer.from()",
            "new Buffer(ab)",
            "Buffer(ab)",
            "Buffer.alloc(3)",
            "Buffer.from(ab).toString('hex')",
            "Buffer.from(ab).toString('BASE64')",
            "Buffer.from(ab).toString()",
            "Buffer.from(ab).toString('base64',0,1)",
            "Buffer.from(ab).length",
            "Buffer.from(ab).buffer",
            "Buffer.from(ab).toJSON()",
            "Buffer.from(ab).x=1",
            "Buffer.from=()=>null",
            "Object.keys(Buffer)",
            "Object.getPrototypeOf(Buffer)",
            "Object.isExtensible(Buffer)",
            "Object.preventExtensions(Buffer)",
            "Object.keys(Buffer.from(ab))",
            "Object.getPrototypeOf(Buffer.from(ab))",
            "Object.isExtensible(Buffer.from(ab))",
            "Object.preventExtensions(Buffer.from(ab))",
            "Buffer.from(new ArrayBuffer(8*1024*1024+1))",
            "Buffer.from(new Uint8Array(8*1024*1024+1))",
        ] {
            let body = format!("{prefix}try{{{mutation}}}catch{{}}");
            let (result, verdict) = worker_fixture(&tools, &browser, profile, &body);
            assert!(
                verdict.is_err(),
                "caught unknown operation passed: {mutation}: {result:#}"
            );
        }
    }
}

#[test]
#[ignore = "requires native esbuild; actual compiler AST defines independently audit all 23 complete entry/runtime sources"]
fn pinned_migration17_full_graph_host_reads_are_exact_not_string_guesses() {
    let root = crate::default_root().unwrap();
    let tools = deps::prepare(&root).unwrap();
    let mut paths = BTreeSet::new();
    for rig in registry::all().skip(76).take(3) {
        paths.insert(entry_path(rig));
        paths.extend(rig.modules.iter().map(|(path, _)| path.to_string()));
    }
    assert_eq!(paths.len(), 23);
    let snapshot = Snapshot::capture(&root, paths.iter().cloned()).unwrap();
    let stage = frontend::Stage::new().unwrap();
    let token = script_tests::terminal_registration_token().unwrap();
    let globals = [
        "process",
        "Buffer",
        "Function",
        "eval",
        "require",
        "module",
        "setTimeout",
        "setInterval",
        "setImmediate",
        "document",
        "window",
        "navigator",
        "chrome",
        "indexedDB",
        "fetch",
        "globalThis",
        "self",
    ];
    for (index, path) in paths.iter().enumerate() {
        let source = snapshot.text(path).unwrap();
        assert!(!source.contains(&token));
        let input = stage.path.join(format!(
            "captured-{index}.{}",
            if path.ends_with(".ts") { "ts" } else { "js" }
        ));
        let output = stage.path.join(format!("compiled-{index}.js"));
        // Compile the captured bytes, never a live root input susceptible to
        // a transient edit/undo between admission and compiler observation.
        fs::write(&input, source).unwrap();
        let mut command = Command::new(&tools.esbuild);
        command
            .arg(&input)
            .args([
                "--format=esm",
                "--platform=neutral",
                "--tree-shaking=false",
                "--legal-comments=none",
                "--log-level=warning",
            ])
            .arg(format!("--outfile={}", output.display()));
        for global in globals {
            command.arg(format!("--define:{global}=__bentoo_{global}_{token}"));
        }
        native_output(&mut command, "complete migration17 graph host AST audit").unwrap();
        let emitted = fs::read_to_string(output).unwrap();
        for global in globals {
            let expected = match (path.as_str(), global) {
                ("home/webext/src/db.js", "indexedDB") => 1,
                ("home/webext/src/i18n.js", "document") => 2,
                ("home/webext/src/i18n.js", "chrome") => 3,
                (
                    "home/webext/src/i18n.js"
                    | "home/webext/src/library.js"
                    | "home/webext/src/update.js",
                    "fetch",
                ) => 1,
                ("home/webext/src/serve/gate.js" | "home/webext/src/update.js", "chrome") => 2,
                ("home/webext/src/status.js", "chrome") => 21,
                (
                    "scripts/lib/release-sign.ts"
                    | "scripts/test-devices.ts"
                    | "scripts/test-webext-serve.ts",
                    "Buffer",
                ) => 1,
                ("scripts/test-devices.ts", "process") => 2,
                ("scripts/test-webext-release.ts" | "scripts/test-webext-serve.ts", "process") => 1,
                _ => 0,
            };
            assert_eq!(
                emitted
                    .matches(&format!("__bentoo_{global}_{token}"))
                    .count(),
                expected,
                "unreviewed executable host read: {path}: {global}"
            );
        }
    }
    snapshot.verify().unwrap();
}
