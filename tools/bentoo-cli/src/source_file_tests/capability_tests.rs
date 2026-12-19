// SPDX-License-Identifier: MIT
use super::*;
const RULES: &[directories::Rule] = &[directories::Rule {
    path: "data",
    recursive: false,
    extensions: &["ts"],
}];
fn fixture() -> frontend::Stage {
    let stage = frontend::Stage::new().unwrap();
    let git = std::env::var_os("BENTOO_GIT").unwrap_or_else(|| "git".into());
    assert!(Command::new(git)
        .arg("-C")
        .arg(&stage.path)
        .args(["init", "--quiet"])
        .status()
        .unwrap()
        .success());
    fs::create_dir(stage.path.join("data")).unwrap();
    fs::create_dir(stage.path.join("data/folder")).unwrap();
    fs::write(stage.path.join(".gitignore"), "*.tmp\nignored.ts\n").unwrap();
    for name in [
        "z.ts",
        "a.ts",
        "B.ts",
        "\u{e000}.ts",
        "😀.ts",
        ".visible.tmp",
    ] {
        fs::write(stage.path.join("data").join(name), name).unwrap();
    }
    stage
}
#[test]
fn actual_directory_snapshot_retains_entries_order_and_refuses_hidden_content_or_links() {
    let stage = fixture();
    let snapshot = Snapshot::capture_with_rules(&stage.path, [], [], RULES).unwrap();
    let directory = &snapshot.directories["data"];
    let actual = directory
        .entries
        .iter()
        .map(|entry| entry.name.clone())
        .collect::<Vec<_>>();
    #[cfg(windows)]
    let expected = fs::read_dir(stage.path.join("data"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect::<Vec<_>>();
    #[cfg(target_os = "linux")]
    let expected = [
        ".visible.tmp",
        "B.ts",
        "a.ts",
        "folder",
        "z.ts",
        "\u{e000}.ts",
        "😀.ts",
    ]
    .map(String::from)
    .to_vec();
    assert_eq!(actual, expected);
    assert!(
        actual.contains(&".visible.tmp".into()),
        "ignored names must never disappear from the directory view"
    );
    assert!(!snapshot.files.contains_key("data/.visible.tmp"));
    snapshot.verify().unwrap();
    fs::write(stage.path.join("data/ignored.ts"), "must not be hidden").unwrap();
    assert!(snapshot.verify().is_err());
    assert!(
        Snapshot::capture_with_rules(&stage.path, [], [], RULES).is_err(),
        "ignored matching content must fail closed, never filter"
    );
    fs::remove_file(stage.path.join("data/ignored.ts")).unwrap();
    #[cfg(windows)]
    std::os::windows::fs::symlink_file("missing-target", stage.path.join("data/dangling.tmp"))
        .unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink("missing-target", stage.path.join("data/dangling.tmp")).unwrap();
    assert!(Snapshot::capture_with_rules(&stage.path, [], [], RULES).is_err());
}
fn table(snapshot: &Snapshot) -> Value {
    snapshot
        .table_with_directories(
            &snapshot
                .files
                .keys()
                .map(String::as_str)
                .collect::<Vec<_>>(),
            &[],
            RULES,
        )
        .unwrap()
}
#[test]
fn directory_and_cwd_marker_evidence_cannot_be_forged_or_omitted() {
    let stage = fixture();
    let snapshot = Snapshot::capture_with_rules(&stage.path, [], [], RULES).unwrap();
    let capability = Capability::new(table(&snapshot))
        .unwrap()
        .with_cwd(&snapshot.root)
        .unwrap();
    let ctx = capability.context.as_ref().unwrap();
    let dir = &snapshot.directories["data"];
    let good = json!({"fileAudits":[{"op":"cwd","path":".","seq":1,"sha256":ctx["sha256"],"bytes":ctx["bytes"]},{"op":"readdir","path":"data","seq":2,"sha256":dir.sha256,"count":dir.entries.len(),"order_mode":dir.order_mode,"with_file_types":true}]});
    let contract = ReadContract {
        required: &[],
        allowed: &[],
        missing: &[],
        rules: RULES,
        context: Some(ctx),
        context_required: true,
        observed_helper: None,
    };
    validate_audits_for(&good, &snapshot, &contract).unwrap();
    for (row, field, value) in [
        (0, "sha256", json!("wrong")),
        (0, "bytes", json!(0)),
        (1, "count", json!(0)),
        (1, "order_mode", json!("sorted-by-javascript")),
        (1, "with_file_types", json!("true")),
        (1, "path", json!("unknown")),
    ] {
        let mut bad = good.clone();
        bad["fileAudits"][row][field] = value;
        assert!(validate_audits_for(&bad, &snapshot, &contract).is_err());
    }
    assert!(validate_audits_for(
        &json!({"fileAudits":[good["fileAudits"][0].clone()]}),
        &snapshot,
        &contract
    )
    .is_err());
}
fn ast_bundle(
    esbuild: &Path,
    stage: &Path,
    snapshot: &Snapshot,
    capability: &Capability,
    body: &str,
) -> String {
    let mut allowed = BTreeMap::new();
    write(
        stage,
        "capabilities/core.mjs",
        &capability.adapter(cfg!(windows), false).unwrap(),
        &mut allowed,
    )
    .unwrap();
    write(
        stage,
        "capabilities/cwd-inject.mjs",
        "export { originalCwd as __bentooOriginalCwd } from '__bentoo_source_cwd_core';",
        &mut allowed,
    )
    .unwrap();
    write(
        stage,
        "capabilities/fs.mjs",
        "export { readFileSync,existsSync,readdirSync } from './core.mjs';",
        &mut allowed,
    )
    .unwrap();
    let source = script_tests::source_entry(body, true, None).unwrap();
    let entry = transform(
        esbuild,
        stage,
        snapshot,
        "scripts/context.mjs",
        &source,
        &mut allowed,
        true,
    )
    .unwrap();
    bundle(esbuild, stage, &entry, &allowed).unwrap()
}
#[test]
#[ignore = "requires native Chrome/esbuild; validate finite directory/CWD/metadata capabilities and Unicode/collision negative controls"]
fn chrome_directory_context_and_collision_controls() {
    let root = crate::default_root().unwrap();
    let tools = deps::prepare(&root).unwrap();
    let browser = Browser::launch().unwrap();
    let inputs = fixture();
    let snapshot = Snapshot::capture_with_rules(&inputs.path, [], [], RULES).unwrap();
    let capability = Capability::new(table(&snapshot))
        .unwrap()
        .with_cwd(&snapshot.root)
        .unwrap();
    let native_data = host_path(&snapshot.root)
        .join("data")
        .to_string_lossy()
        .into_owned();
    let names = snapshot.directories["data"]
        .entries
        .iter()
        .map(|entry| entry.name.clone())
        .collect::<Vec<_>>();
    let expected = serde_json::to_string(&names).unwrap();
    let cwd = serde_json::to_string(&capability.context.as_ref().unwrap()["root"]).unwrap();
    let file = host_path(&snapshot.root)
        .join("scripts/context.mjs")
        .to_string_lossy()
        .into_owned();
    #[cfg(windows)]
    let file = file.replace('/', "\\");
    let parent = Path::new(&file)
        .parent()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    let body = format!(
        r#"import {{readdirSync,existsSync}} from 'node:fs';let checks=0,failures=0;const ok=c=>{{checks++;if(!c)failures++}};const P={path:?};ok(JSON.stringify(readdirSync(P))===JSON.stringify({expected}));const entries=readdirSync(P,{{withFileTypes:true}});ok(entries.every(e=>typeof e.isFile==='function'&&typeof e.isDirectory==='function'&&typeof e.isSymbolicLink==='function'));ok(entries.find(e=>e.name==='folder').isDirectory());ok(entries.find(e=>e.name==='a.ts').isFile());ok(entries.every(e=>!e.isSymbolicLink()));ok(existsSync(P));ok(process.cwd()==={cwd});ok(import.meta.filename==={file:?}&&import.meta.dirname==={parent:?});ok('process.cwd() import.meta.dirname'==='process.cwd() import.meta.dirname');"#,
        path = native_data
    );
    let stage = frontend::Stage::new().unwrap();
    let bundle = ast_bundle(&tools.esbuild, &stage.path, &snapshot, &capability, &body);
    let (result, verdict) = worker(&browser, &stage.path, &bundle, &capability);
    verdict.unwrap();
    assert_eq!(result["results"][0]["checks"], 9);
    validate_audits_for(
        &result,
        &snapshot,
        &ReadContract {
            required: &[],
            allowed: &[],
            missing: &[],
            rules: RULES,
            context: capability.context.as_ref(),
            context_required: true,
            observed_helper: None,
        },
    )
    .unwrap();
    for attack in [
        "try{readdirSync(P,{recursive:true})}catch{}",
        "try{readdirSync(P,'buffer')}catch{}",
        "try{readdirSync(P,undefined)}catch{}",
        "try{readdirSync('/unknown')}catch{}",
        "try{readdirSync(P,{withFileTypes:true})[0].isSocket()}catch{}",
        "try{readdirSync(P,{withFileTypes:true})[0].name='forged'}catch{}",
        "try{process.cwd('outside')}catch{}",
    ] {
        let code = format!("{body}\n{attack}");
        let bundle = ast_bundle(&tools.esbuild, &stage.path, &snapshot, &capability, &code);
        assert!(
            worker(&browser, &stage.path, &bundle, &capability)
                .1
                .is_err(),
            "{attack}"
        );
    }
    let mut reversed = table(&snapshot);
    reversed[&native_data]["entries"]
        .as_array_mut()
        .unwrap()
        .reverse();
    let wrong = Capability::new(reversed)
        .unwrap()
        .with_cwd(&snapshot.root)
        .unwrap();
    let bundle = ast_bundle(&tools.esbuild, &stage.path, &snapshot, &wrong, &body);
    assert!(
        worker(&browser, &stage.path, &bundle, &wrong).1.is_err(),
        "directory-order mutant passed"
    );
    for second in [
        json!({"path":"a","text":"bad","sha256":"b","bytes":3}),
        json!({"path":"a","directory":true,"entries":[],"sha256":"b","order_mode":"node-libuv-native-windows"}),
    ] {
        let collision=Capability::new(json!({"C:\\case\\A.css":{"path":"A","text":"good","sha256":"a","bytes":4},"C:\\case\\a.css":second})).unwrap();
        let bundle = control_bundle(
        &tools.esbuild,
        &stage.path,
        &collision,
        true,
        r#"import {readFileSync} from 'node:fs';let checks=1,failures=0;readFileSync('C:\\case\\A.css','utf8');"#,
    )
    .unwrap();
        assert!(
            worker(&browser, &stage.path, &bundle, &collision)
                .1
                .is_err(),
            "Windows path-key collision silently hid an input"
        );
    }
    let marker_cap=Capability::new(json!({"C:\\__CWD__\\a":{"path":"marker","text":"__WINDOWS__ __KEY_JSON__ __TABLE__ __CWD__","sha256":"marker","bytes":48}})).unwrap().with_cwd(Path::new("C:/__TABLE__")).unwrap();
    let marker_body = r#"import {readFileSync} from 'node:fs';import {originalCwd} from './capabilities/core.mjs';let checks=2,failures=0;if(readFileSync('C:\\__CWD__\\a','utf8')!=='__WINDOWS__ __KEY_JSON__ __TABLE__ __CWD__'||originalCwd()!=='C:/__TABLE__')failures++;"#;
    let bundle =
        control_bundle(&tools.esbuild, &stage.path, &marker_cap, true, marker_body).unwrap();
    worker(&browser, &stage.path, &bundle, &marker_cap)
        .1
        .unwrap();
}

#[test]
#[ignore = "requires native esbuild; independently audit executable process reads in every pinned entry/runtime module"]
fn pinned_process_contract_is_ast_checked_not_string_grep() {
    let root = crate::default_root().unwrap();
    let tools = deps::prepare(&root).unwrap();
    let mut paths = BTreeSet::new();
    let mut entries = BTreeMap::new();
    let mut exit_code_writes = BTreeSet::new();
    for rig in registry::all() {
        let path = entry_path(rig);
        if registry::exit_code_write(rig) {
            exit_code_writes.insert(path.clone());
        }
        entries.insert(
            path.clone(),
            (
                registry::cwd_context(rig),
                registry::ambient_keys(rig),
                // A rig that publishes its own counters and ends, that never
                // exits at all (the empty final suffix), or that ends by
                // writing the exit code, has no approved exit call.
                !registry::strict_assertions(rig)
                    && !registry::checks_only(rig)
                    && !never_exits(rig)
                    && !registry::exit_code_write(rig)
                    && !migration19_relay::is_relay(rig),
            ),
        );
        paths.insert(path);
        paths.extend(rig.modules.iter().map(|(path, _)| path.to_string()));
    }
    // Only the three complete pinned relay graphs have a process exit in a
    // runtime module: the unchanged original finish() checks its own tally.
    // This explicit module exception grants no env/CWD/other process reads.
    if registry::all().any(migration19_relay::is_relay) {
        entries.insert(
            migration19_relay::HARNESS.to_string(),
            (false, &[][..], true),
        );
    }
    let snapshot = Snapshot::capture(&root, paths.iter().cloned()).unwrap();
    let stage = frontend::Stage::new().unwrap();
    let marker = format!(
        "__bentoo_process_audit_{}",
        script_tests::terminal_registration_token().unwrap()
    );
    // Test the actual compiler's emitted AST chains, including syntax which
    // would look similar to a dot read in a textual source search.
    let fixture_keys = &["WEBAUTHN_FIXTURE"][..];
    let timezone_keys = &["TZ"][..];
    for (index, (expression, keys, accepted)) in [
        (
            "process.env.WEBAUTHN_FIXTURE || 'default'",
            fixture_keys,
            true,
        ),
        ("process.env.OTHER || 'default'", fixture_keys, false),
        (
            "process.env.WEBAUTHN_FIXTURE_OTHER || 'default'",
            fixture_keys,
            false,
        ),
        ("process.env.WEBAUTHN_FIXTURE()", fixture_keys, false),
        ("process.env.WEBAUTHN_FIXTURE?.x", fixture_keys, false),
        ("process?.env.WEBAUTHN_FIXTURE", fixture_keys, false),
        ("process.env['WEBAUTHN_FIXTURE']", fixture_keys, false),
        ("process['env'].WEBAUTHN_FIXTURE", fixture_keys, false),
        ("`TZ=${process.env.TZ ?? 'system'}`", timezone_keys, true),
        (
            "`TZ=${process.env.TZ ?? Intl.DateTimeFormat().resolvedOptions().timeZone}`",
            timezone_keys,
            true,
        ),
        (
            "`TZ=${process.env.OTHER ?? 'system'}`",
            timezone_keys,
            false,
        ),
        (
            "`TZ=${process.env.TZ_OTHER ?? 'system'}`",
            timezone_keys,
            false,
        ),
        (
            "`TZ=${process.env['TZ'] ?? 'system'}`",
            timezone_keys,
            false,
        ),
        (
            "`TZ=${process['env'].TZ ?? 'system'}`",
            timezone_keys,
            false,
        ),
        ("`TZ=${process.env.TZ() ?? 'system'}`", timezone_keys, false),
        ("`TZ=${process.env[key] ?? 'system'}`", timezone_keys, false),
        ("`TZ=${process?.env.TZ ?? 'system'}`", timezone_keys, false),
        ("`TZ=${process.env.TZ ?? 'UTC'}`", timezone_keys, false),
        (
            "`TZ=${process.env.TZ ?? Intl.DateTimeFormat().resolvedOptions.timeZone}`",
            timezone_keys,
            false,
        ),
        (
            "`TZ=${process.env.TZ ?? Intl.DateTimeFormat().resolvedOptions().timeZone()}`",
            timezone_keys,
            false,
        ),
        ("`TZ=${process.env.TZ || 'system'}`", timezone_keys, false),
        ("process.env.TZ ?? 'system'", timezone_keys, false),
        ("`TZ=${process.env.TZ ?? 'system'}`", fixture_keys, false),
        (
            "`TZ=${process.env.WEBAUTHN_FIXTURE ?? 'system'}`",
            fixture_keys,
            false,
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let input = stage.path.join(format!("env-control-{index}.ts"));
        let output = stage.path.join(format!("env-control-{index}.js"));
        fs::write(&input, format!("void ({expression});")).unwrap();
        let mut command = Command::new(&tools.esbuild);
        command
            .arg(input)
            .args([
                "--format=esm",
                "--platform=neutral",
                "--tree-shaking=false",
                "--log-level=warning",
            ])
            .arg(format!("--define:process={marker}"))
            .arg(format!("--outfile={}", output.display()));
        native_output(&mut command, "independent environment AST negative control").unwrap();
        let code = fs::read_to_string(output).unwrap();
        let reads = code
            .match_indices(&marker)
            .map(|(at, _)| &code[at + marker.len()..])
            .collect::<Vec<_>>();
        assert_eq!(reads.len(), 1, "AST control was vacuous: {expression}");
        assert_eq!(
            approved_environment_read(reads[0], keys).is_some(),
            accepted,
            "{expression}: {code}"
        );
    }
    // The one reviewed argv read is admitted by its exact compiled shape;
    // every other argv read stays unreviewed.
    for (expression, accepted) in [
        ("process.argv.includes('--mutate')", true),
        ("process.argv.includes(`--mutate`)", true),
        ("process.argv[2]", false),
        ("process.argv.length", false),
        ("process.argv.find(() => true)", false),
        ("process?.argv.includes('--mutate')", false),
        ("process.argv?.includes('--mutate')", false),
        ("process['argv'].includes('--mutate')", false),
    ] {
        let input = stage.path.join("argv-control.ts");
        let output = stage.path.join("argv-control.js");
        fs::write(
            &input,
            format!(
                "{expression};
{expression};"
            ),
        )
        .unwrap();
        let mut command = Command::new(&tools.esbuild);
        command
            .arg(&input)
            .args([
                "--format=esm",
                "--platform=neutral",
                "--tree-shaking=false",
                "--log-level=warning",
            ])
            .arg(format!("--define:process={marker}"))
            .arg(format!("--outfile={}", output.display()));
        native_output(&mut command, "independent argv AST control").unwrap();
        let code = fs::read_to_string(&output).unwrap();
        let reads = code
            .match_indices(&marker)
            .map(|(at, _)| &code[at + marker.len()..])
            .collect::<Vec<_>>();
        assert_eq!(reads.len(), 2, "AST control was vacuous: {expression}");
        assert!(
            reads
                .iter()
                .all(|read| approved_argv_read(read) == accepted),
            "{expression}: {code}"
        );
    }
    // The one reviewed `process.versions` read is admitted by its exact compiled
    // shape; every other version field stays unreviewed.
    for (expression, accepted) in [
        (
            "process.versions.unicode === DISPLAY_FORBIDDEN_UNICODE",
            true,
        ),
        ("process.versions.unicode", true),
        ("process.versions.unicodeExtra", false),
        ("process.versions.node", false),
        ("process.versions", false),
        ("process.versions?.unicode", false),
        ("process['versions'].unicode", false),
    ] {
        let input = stage.path.join("versions-control.ts");
        let output = stage.path.join("versions-control.js");
        fs::write(
            &input,
            format!(
                "{expression};
{expression};"
            ),
        )
        .unwrap();
        let mut command = Command::new(&tools.esbuild);
        command
            .arg(&input)
            .args([
                "--format=esm",
                "--platform=neutral",
                "--tree-shaking=false",
                "--log-level=warning",
            ])
            .arg(format!("--define:process={marker}"))
            .arg(format!("--outfile={}", output.display()));
        native_output(&mut command, "independent versions AST control").unwrap();
        let code = fs::read_to_string(&output).unwrap();
        let reads = code
            .match_indices(&marker)
            .map(|(at, _)| &code[at + marker.len()..])
            .collect::<Vec<_>>();
        assert_eq!(reads.len(), 2, "AST control was vacuous: {expression}");
        assert!(
            reads
                .iter()
                .all(|read| approved_versions_read(read) == accepted),
            "{expression}: {code}"
        );
    }
    for (at, path) in paths.iter().enumerate() {
        assert!(!snapshot.text(path).unwrap().contains(&marker));
        let output = stage.path.join(format!("{at}.js"));
        let mut command = Command::new(&tools.esbuild);
        command
            .arg(root.join(path))
            .args([
                "--format=esm",
                "--platform=neutral",
                "--tree-shaking=false",
                "--legal-comments=none",
                "--log-level=warning",
            ])
            .arg(format!("--outfile={}", output.display()));
        for global in [
            "process",
            "globalThis.process",
            "global.process",
            "self.process",
            "window.process",
        ] {
            command.arg(format!("--define:{global}={marker}"));
        }
        native_output(
            &mut command,
            "independent executable process capability audit",
        )
        .unwrap();
        let code = fs::read_to_string(output).unwrap();
        let mut saw_exit = false;
        let mut saw_exit_code = false;
        let mut saw_cwd = false;
        let mut saw_environment = BTreeSet::new();
        for (at, _) in code.match_indices(&marker) {
            let tail = &code[at + marker.len()..];
            saw_exit |= tail.starts_with(".exit(");
            saw_cwd |= tail.starts_with(".cwd(");
            let allowed = entries.get(path).is_some_and(|(cwd, keys, _)| {
                if let Some(key) = approved_environment_read(tail, keys) {
                    saw_environment.insert(key);
                    true
                } else if exit_code_writes.contains(path) && approved_exit_code_write(tail) {
                    saw_exit_code = true;
                    true
                } else {
                    tail.starts_with(".exit(")
                        || (*cwd && tail.starts_with(".cwd("))
                        || approved_argv_read(tail)
                        || approved_versions_read(tail)
                }
            });
            assert!(
                allowed,
                "unreviewed executable process read in {path}: {tail}"
            );
        }
        if let Some((cwd, keys, expected_exit)) = entries.get(path) {
            assert_eq!(
                saw_exit, *expected_exit,
                "entry process-exit contract drift: {path}"
            );
            assert_eq!(saw_cwd, *cwd, "entry CWD contract drift: {path}");
            assert_eq!(
                saw_environment,
                keys.iter().copied().collect(),
                "entry environment contract drift: {path}"
            );
        }
        assert_eq!(
            saw_exit_code,
            exit_code_writes.contains(path),
            "entry exit-code write contract drift: {path}"
        );
    }
    snapshot.verify().unwrap();
}

/// The exit-code write the process contract admits is matched on the compiled
/// tail, so the controls are compiled by the same esbuild as the entries.
#[test]
#[ignore = "requires native esbuild; compiles the reviewed exit-code write and its refusals"]
fn exit_code_write_is_admitted_by_its_exact_compiled_shape() {
    let root = crate::default_root().unwrap();
    let tools = deps::prepare(&root).unwrap();
    let stage = frontend::Stage::new().unwrap();
    let marker = "__bentoo_exit_code_audit__";
    for (expression, accepted) in [
        ("process.exitCode = 1", true),
        ("if (failures) process.exitCode = 1", true),
        ("process.exitCode = 0", false),
        ("process.exitCode = 2", false),
        ("process.exitCode = failures ? 1 : 0", false),
        ("process.exitCode = failures", false),
        ("process.exitCode", false),
        ("process.exitCode ?? 0", false),
        ("process.exitCode++", false),
        ("process.exitCode += 1", false),
        ("process['exitCode'] = 1", false),
        ("process.exitCodes = 1", false),
    ] {
        let input = stage.path.join("exit-code-control.ts");
        let output = stage.path.join("exit-code-control.js");
        fs::write(&input, format!("{expression};\n{expression};\n")).unwrap();
        let mut command = Command::new(&tools.esbuild);
        command
            .arg(input)
            .args([
                "--format=esm",
                "--platform=neutral",
                "--tree-shaking=false",
                "--log-level=warning",
            ])
            .arg(format!("--define:process={marker}"))
            .arg(format!("--outfile={}", output.display()));
        native_output(&mut command, "independent exit-code AST control").unwrap();
        let code = fs::read_to_string(output).unwrap();
        let reads = code
            .match_indices(&marker)
            .map(|(at, _)| &code[at + marker.len()..])
            .collect::<Vec<_>>();
        assert_eq!(reads.len(), 2, "AST control was vacuous: {expression}");
        assert!(
            reads
                .iter()
                .all(|read| approved_exit_code_write(read) == accepted),
            "{expression}: {code}"
        );
    }
}

/// Rigs whose reviewed final suffix is empty: the original body ends without
/// `process.exit`, and the driver's manual completion publishes its counters.
/// Such a rig must not exit anywhere, so the contract pins the absence.
fn never_exits(rig: &super::super::Rig) -> bool {
    registry::final_exit_suffix(rig).is_empty()
}
/// The one reviewed `process.versions` read (migration 45): the worker presents
/// the Unicode revision the frozen display-refusal table was built from, and a
/// rig that compares it runs the platform's own property expression against that
/// table. Every other field, and every optional or computed spelling, stays
/// unreviewed.
fn approved_versions_read(tail: &str) -> bool {
    tail.strip_prefix(".versions.unicode").is_some_and(|rest| {
        !rest.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_' || c == '$')
    })
}
/// The one reviewed executable `process.argv` read (migration 46). The worker's
/// `process.argv` is the frozen empty default invocation, so `.includes()`
/// answers exactly what the measured Node run answered; a rig that required a
/// flag is refused by its own minimum instead. Positional, length, method,
/// computed and optional-chained reads stay unreviewed and fail the contract.
fn approved_argv_read(tail: &str) -> bool {
    tail.starts_with(".argv.includes(")
}
/// The one reviewed exit-code write (migration 57). Under Node
/// `process.exitCode = 1` sets the exit code and lets the script finish, which
/// is why the four rigs that end with `if (failures) process.exitCode = 1` are
/// not terminal. Exactly that compiled tail is admitted, and only for the
/// entries `registry::exit_code_write` names: another value, a computed value,
/// a read, an increment or a computed member stays unreviewed.
fn approved_exit_code_write(tail: &str) -> bool {
    tail.starts_with(".exitCode = 1;")
}
fn approved_environment_read<'a>(tail: &str, keys: &[&'a str]) -> Option<&'a str> {
    // Native nonminifying esbuild preserves optional/computed/call syntax.
    // Every admitted expression is an exact compiled tail tied to a key that
    // registry::ambient_keys declares for that rig. No arbitrary nullish
    // default, computed env, call, or wrapper is admitted.
    keys.iter().copied().find(|key| {
        tail.strip_prefix(&format!(".env.{key}"))
            .is_some_and(|rest| {
                let rest = rest.trim_start();
                match *key {
                    "TZ" => {
                        rest.starts_with("?? \"system\"}")
                            || rest
                                .starts_with("?? Intl.DateTimeFormat().resolvedOptions().timeZone}")
                    }
                    "SEEDS" => rest.starts_with("?? \"120\", 10);"),
                    "STEPS" => rest.starts_with("?? \"60\", 10);"),
                    "ACTORS" => rest.starts_with("?? \"3\", 10);"),
                    "STRICT" => rest.starts_with("=== \"1\";"),
                    _ => {
                        (rest.starts_with("||") && !rest.starts_with("||="))
                            || rest.starts_with([';', ')', ',', ']', '}'])
                    }
                }
            })
    })
}

#[test]
fn process_environment_audit_accepts_only_the_exact_declared_plain_read() {
    let keys = &["WEBAUTHN_FIXTURE"];
    assert_eq!(
        approved_environment_read(".env.WEBAUTHN_FIXTURE || fallback", keys),
        Some(keys[0])
    );
    for tail in [
        ".env.WEBAUTHN_FIXTURE_OTHER || fallback",
        ".env.OTHER || fallback",
        ".env.WEBAUTHN_FIXTURE()",
        ".env.WEBAUTHN_FIXTURE.call(x)",
        ".env.WEBAUTHN_FIXTURE?.x",
        ".env?.WEBAUTHN_FIXTURE || fallback",
        ".env[\"WEBAUTHN_FIXTURE\"] || fallback",
        "[\"env\"].WEBAUTHN_FIXTURE || fallback",
        ".env || fallback",
        ".env.WEBAUTHN_FIXTURE = forged",
        ".env.WEBAUTHN_FIXTURE ||= forged",
    ] {
        assert_eq!(approved_environment_read(tail, keys), None, "{tail}");
    }
    assert_eq!(
        approved_environment_read(".env.WEBAUTHN_FIXTURE || fallback", &[]),
        None
    );
}

#[test]
fn timezone_diagnostic_audit_is_an_exact_per_registry_key_template_read() {
    let keys = &["TZ"];
    let admitted = ".env.TZ ?? \"system\"})`";
    assert_eq!(approved_environment_read(admitted, keys), Some("TZ"));
    assert_eq!(approved_environment_read(admitted, &[]), None);
    assert_eq!(
        approved_environment_read(admitted, &["WEBAUTHN_FIXTURE"]),
        None
    );
    for tail in [
        ".env.OTHER ?? \"system\"}",
        ".env.TZ_OTHER ?? \"system\"}",
        ".env[\"TZ\"] ?? \"system\"}",
        "[\"env\"].TZ ?? \"system\"}",
        ".env[key] ?? \"system\"}",
        ".env.TZ() ?? \"system\"}",
        ".env.TZ?.x ?? \"system\"}",
        ".env.TZ ?? fallback}",
        ".env.TZ ?? \"UTC\"}",
        ".env.TZ ?? \"system\")",
        ".env.TZ || \"system\"}",
        ".env.TZ ??= \"system\"}",
        ".env.TZ = forged",
    ] {
        assert_eq!(approved_environment_read(tail, keys), None, "{tail}");
    }
}

#[test]
fn migration30_environment_profiles_accept_only_exact_compiled_tails() {
    let tz = &["TZ"][..];
    let spaces_calc = ".env.TZ ?? Intl.DateTimeFormat().resolvedOptions().timeZone}`";
    assert_eq!(approved_environment_read(spaces_calc, tz), Some("TZ"));

    let seeds = &["SEEDS"][..];
    assert_eq!(
        approved_environment_read(".env.SEEDS ?? \"120\", 10);", seeds),
        Some("SEEDS")
    );
    for tail in [
        ".env.SEEDS ?? \"60\", 10);",
        ".env.SEEDS ?? \"120\")",
        ".env.SEEDS ?? \"120\", 10) + 1",
        ".env.OTHER ?? \"120\", 10);",
    ] {
        assert_eq!(approved_environment_read(tail, seeds), None, "{tail}");
    }

    let steps = &["STEPS"][..];
    assert_eq!(
        approved_environment_read(".env.STEPS ?? \"60\", 10);", steps),
        Some("STEPS")
    );
    assert_eq!(
        approved_environment_read(".env.STEPS ?? \"120\", 10);", steps),
        None
    );

    let actors = &["ACTORS"][..];
    assert_eq!(
        approved_environment_read(".env.ACTORS ?? \"3\", 10);", actors),
        Some("ACTORS")
    );
    assert_eq!(
        approved_environment_read(".env.ACTORS ?? \"2\", 10);", actors),
        None
    );

    let strict = &["STRICT"][..];
    assert_eq!(
        approved_environment_read(".env.STRICT === \"1\";", strict),
        Some("STRICT")
    );
    for tail in [
        ".env.STRICT === \"0\";",
        ".env.STRICT == \"1\";",
        ".env.STRICT === \"1\" || true",
    ] {
        assert_eq!(approved_environment_read(tail, strict), None, "{tail}");
    }
}
