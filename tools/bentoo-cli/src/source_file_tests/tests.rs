// SPDX-License-Identifier: MIT
use super::*;
#[path = "capability_tests.rs"]
mod capability_tests;

#[test]
fn finite_cli_registry_never_admits_unknown_variants() {
    assert_eq!(RIGS.len(), 20);
    assert_eq!(RIGS.iter().map(|rig| rig.minimum).sum::<usize>(), 833);
    assert_eq!(
        available_sources().len(),
        62 + 7
            + 2
            + 2
            + 3
            + 3
            + 4
            + 3
            + 21
            + 5
            + 6
            + 5
            + 5
            + 5
            + 5
            + 5
            + 5
            + 5
            + 5
            + 5
            + 5
            + 5
            + 5
            + 5
            + 5
            + 5
            + 5
            + 5
            + 3
            + 3
            + 5
            + 2
            + 1
            + 1
            + 1
            + 7
            + 8
            + 5
            + 5
            + 5
            + 5
            + 5
            + 3
            + 4
            + 2
            + 1
            + 4
            + 5
            + 6
            + 3
            + 2
            + 14
            + 2
            + 2
            + 2
            + 1
            + 1
            + 1
            + 1
            + 1
            + 1
            + 1
            + 1
            + 1
            + 1
            + 1
            + 1
            + 1
            + 1
            + 1
            + 1
            + 1
            + 1
            + 1
            + 1
    );
    assert!(native_invocation(&["--all"]));
    for rig in registry::all() {
        assert!(native_invocation(&["--test", rig.name]));
        assert!(rig.minimum > 1);
        assert_eq!(rig.pin.len(), 64);
    }
    for args in [
        vec![],
        vec!["--test", "unknown"],
        vec!["--all", "--all"],
        vec!["--all", "--root", "elsewhere"],
        vec!["--test", "code-palette", "extra"],
    ] {
        assert!(!native_invocation(&args));
    }
    for args in [
        vec!["test-source-files"],
        vec!["test-source-files", "--all", "--test", "code-palette"],
        vec!["test-source-files", "--all", "--all"],
        vec!["test-source-files", "--test", "unknown"],
        vec!["test-source-files", "--list", "--list"],
    ] {
        assert!(run(
            &args.into_iter().map(String::from).collect::<Vec<_>>(),
            Path::new(".")
        )
        .is_err());
    }
}
#[test]
fn complete_source_pins_are_fixed_and_line_ending_explicit() {
    let source = "let checks=1;\nlet failures=0;\n";
    let pin = hash(source);
    approval(source, &pin).unwrap();
    approval(&source.replace('\n', "\r\n"), &pin).unwrap();
    assert!(approval(&format!("{source}// changed"), &pin).is_err());
    assert!(approval("let checks=999;let failures=0;", &pin).is_err());
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    for rig in registry::all() {
        approval(
            &fs::read_to_string(root.join(entry_path(rig))).unwrap(),
            rig.pin,
        )
        .unwrap();
        for (name, pin) in rig.modules {
            approval(&fs::read_to_string(root.join(name)).unwrap(), pin).unwrap();
        }
    }
}
#[test]
fn snapshot_normal_paths_links_and_budgets_are_explicit() {
    let stage = frontend::Stage::new().unwrap();
    fs::write(stage.path.join("source.txt"), "owned").unwrap();
    assert!(snapshot::safe_path(&stage.path, "source.txt").is_ok());
    for name in [
        "../source.txt",
        "./source.txt",
        "a//b",
        "a\\b",
        "C:/source.txt",
        "",
    ] {
        assert!(snapshot::safe_path(&stage.path, name).is_err());
    }
    assert!(snapshot::safe_path(&stage.path, "missing.txt").is_err());
    assert!(snapshot::safe_path(&stage.path, ".").is_err());
}
#[test]
fn audit_verifier_binds_order_input_hash_size_and_read_set() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let snapshot = Snapshot::capture(&root, vec!["scripts/test-code-palette.ts".into()]).unwrap();
    let name = "scripts/test-code-palette.ts";
    let source = &snapshot.files[name];
    let event =
        json!({"op":"read","path":name,"seq":1,"sha256":source.sha256,"bytes":source.bytes});
    let good = json!({"fileAudits":[event.clone()]});
    validate_audits(&good, &snapshot, &[name], &[]).unwrap();
    for (field, value) in [
        ("seq", json!(2)),
        ("path", json!("unknown")),
        ("sha256", json!("forged")),
        ("bytes", json!(0)),
        ("op", json!("write")),
        ("capability", json!("must never reach report")),
    ] {
        let mut changed = event.clone();
        changed[field] = value;
        assert!(
            validate_audits(&json!({"fileAudits":[changed]}), &snapshot, &[name], &[]).is_err(),
            "{field}"
        );
    }
    assert!(validate_audits(&json!({"fileAudits":[]}), &snapshot, &[name], &[]).is_err());
    assert!(validate_audits(
        &json!({"fileAudits":[event.clone(),event]}),
        &snapshot,
        &[name],
        &[]
    )
    .is_err());
}

fn control_bundle(
    esbuild: &Path,
    stage: &Path,
    capability: &Capability,
    windows: bool,
    body: &str,
) -> io::Result<String> {
    let mut allowed = BTreeMap::new();
    write(
        stage,
        "capabilities/core.mjs",
        &capability.adapter(windows, false, false, &serde_json::json!({}))?,
        &mut allowed,
    )?;
    for (name, exports) in [
        ("fs", "readFileSync, existsSync, readdirSync"),
        ("path", "join, dirname"),
        ("url", "fileURLToPath"),
    ] {
        write(
            stage,
            &format!("capabilities/{name}.mjs"),
            &format!("export {{ {exports} }} from './core.mjs';"),
            &mut allowed,
        )?;
    }
    let source = script_tests::source_entry(body, true, None)?;
    let entry = write(stage, "control.mjs", &source, &mut allowed)?;
    bundle(esbuild, stage, &entry, &allowed)
}
fn worker(
    browser: &Browser,
    stage: &Path,
    bundle: &str,
    capability: &Capability,
) -> (Value, io::Result<()>) {
    script_tests::execute_worker_with_terminal_audit(
        browser,
        stage,
        bundle,
        1,
        false,
        "UTC",
        script_tests::WorkerAudit {
            terminal_token: None,
            trusted_bootstrap: &capability.bootstrap,
            audit_token: Some(&capability.key),
        },
    )
    .unwrap()
}

#[test]
#[ignore = "requires native Chrome/esbuild; explicitly run the authenticated read-only source-file controls"]
fn source_file_capabilities_use_real_chrome_and_independent_utf8_path_expectations() {
    let root = crate::default_root().unwrap();
    let tools = deps::prepare(&root).unwrap();
    let browser = Browser::launch().unwrap();
    // Explicit byte expectations are independent of the adapter. UTF-8 BOM is
    // retained, malformed maximal subparts are replaced, NUL/astral text survive.
    let raw = [
        0xef, 0xbb, 0xbf, b'A', 0, b'\n', 0xf0, 0x9f, 0x98, 0x80, 0xc0, 0xaf, 0xe2, 0x82,
    ];
    let expected = "\u{feff}A\0\n😀���";
    assert_eq!(String::from_utf8_lossy(&raw), expected);
    let input_stage = frontend::Stage::new().unwrap();
    let git = std::env::var_os("BENTOO_GIT").unwrap_or_else(|| "git".into());
    assert!(Command::new(git)
        .arg("-C")
        .arg(&input_stage.path)
        .args(["init", "--quiet"])
        .status()
        .unwrap()
        .success());
    fs::write(input_stage.path.join("fixture.txt"), raw).unwrap();
    let actual = Snapshot::capture_with_missing(
        &input_stage.path,
        ["fixture.txt".into()],
        ["missing.txt".into()],
    )
    .unwrap();
    let actual_table = actual.table(&["fixture.txt"], &["missing.txt"]).unwrap();
    let mut actual_text = actual_table
        .as_object()
        .unwrap()
        .values()
        .find(|row| row["path"] == "fixture.txt")
        .unwrap()
        .clone();
    actual_text["path"] = json!("fixture");
    assert_eq!(actual_text["text"], expected);
    for windows in [false, true] {
        let stage = frontend::Stage::new().unwrap();
        let path = if windows {
            "C:\\source fixtures\\a #é.txt"
        } else {
            "/source fixtures/a #é.txt"
        };
        let missing = if windows {
            "C:\\source fixtures\\missing.txt"
        } else {
            "/source fixtures/missing.txt"
        };
        let table = json!({path:actual_text,missing:{"path":"declared-missing","missing":true}});
        let capability = Capability::new(table).unwrap();
        let path_literal = serde_json::to_string(path).unwrap();
        let expected_literal = serde_json::to_string(expected).unwrap();
        let missing_literal = serde_json::to_string(missing).unwrap();
        let url = if windows {
            "file:///C:/source%20fixtures/a%20%23%C3%A9.txt"
        } else {
            "file:///source%20fixtures/a%20%23%C3%A9.txt"
        };
        let parent = if windows {
            "C:\\source fixtures"
        } else {
            "/source fixtures"
        };
        let parent_literal = serde_json::to_string(parent).unwrap();
        let path_controls = if windows {
            r#"ok(fileURLToPath('file://server/share/a%20b')==='\\\\server\\share\\a b');ok(dirname('\\\\server\\share\\a b')==='\\\\server\\share\\');ok(join('\\\\server\\share\\dir','..','a b')==='\\\\server\\share\\a b');ok(join('a','b/')==='a\\b\\');ok(dirname('a\\\\b')==='a\\');"#
        } else {
            r#"ok(dirname('/a')==='/');ok(join('/a','..','b')==='/b');ok(fileURLToPath('file:///a%5Cb')==='/a\\b');ok(join('a','b/')==='a/b/');ok(dirname('a//b')==='a/');"#
        };
        let body = format!(
            r#"import {{readFileSync,existsSync}} from 'node:fs';import {{join,dirname}} from 'node:path';import {{fileURLToPath}} from 'node:url';
let checks=0,failures=0;function ok(c){{checks++;if(!c)failures++;}}
ok(readFileSync(new URL({url:?}),'utf8')==={expected_literal});
ok(existsSync({path_literal}));ok(!existsSync({missing_literal}));
try {{readFileSync({missing_literal},'utf8');ok(false)}} catch(error) {{ok(error.code==='ENOENT')}}
ok(fileURLToPath({url:?})==={path_literal});ok(dirname({path_literal})==={parent_literal});
ok(join({parent_literal},'nested','..','a #é.txt')==={path_literal});
ok(!readFileSync.toString().includes({key:?})&&!existsSync.toString().includes({key:?})&&!__bentooSourceFileAudit.toString().includes({key:?}));
ok(readFileSync({path_literal},'utf8').charCodeAt(0)===0xfeff);
{path_controls}
"#,
            key = capability.key
        );
        let bundle =
            control_bundle(&tools.esbuild, &stage.path, &capability, windows, &body).unwrap();
        let (result, verdict) = worker(&browser, &stage.path, &bundle, &capability);
        verdict.unwrap();
        assert_eq!(result["results"][0]["checks"], 14);
        assert_eq!(result["fileAudits"].as_array().unwrap().len(), 5);
        assert!(result["fileAudits"]
            .as_array()
            .unwrap()
            .iter()
            .all(|e| e.get("capability").is_none()));
        let mut broken_table = capability.table.clone();
        broken_table[path]["text"] = json!(expected.trim_start_matches('\u{feff}'));
        let broken = Capability::new(broken_table).unwrap();
        let bundle = control_bundle(&tools.esbuild, &stage.path, &broken, windows, &body).unwrap();
        assert!(
            worker(&browser, &stage.path, &bundle, &broken).1.is_err(),
            "BOM-stripping decode mutant passed"
        );
        for attack in [
            "try {readFileSync('/unknown','utf8')}catch{}",
            "try {existsSync('/unknown')}catch{}",
            "try {readFileSync(P)}catch{}",
            "try {readFileSync(P,{encoding:'utf8'})}catch{}",
            "try {fileURLToPath('file:///C:/a%2fb')}catch{}",
            "try {fileURLToPath('https://example.invalid/source')}catch{}",
            "try {fileURLToPath('file:///C:/a',{windows:false})}catch{}",
            "try {join('a',null)}catch{}",
            "try {globalThis.__bentooSourceFileAudit('forged',{op:'read'})}catch{}",
            "__bentooDone({kind:'source-file-audit',seq:1,op:'read',path:'fixture'})",
        ] {
            let body=format!("import {{readFileSync,existsSync}} from 'node:fs';import {{join}} from 'node:path';import {{fileURLToPath}} from 'node:url';let checks=1,failures=0;let P={path_literal};{attack}");
            let bundle =
                control_bundle(&tools.esbuild, &stage.path, &capability, windows, &body).unwrap();
            let (result, verdict) = worker(&browser, &stage.path, &bundle, &capability);
            assert!(
                verdict.is_err(),
                "caught/forged capability passed: {attack}: {result}"
            );
        }
        let denied="import {writeFileSync} from 'node:fs';let checks=1,failures=0;try {writeFileSync('/outside','bad')}catch{}";
        assert!(control_bundle(&tools.esbuild, &stage.path, &capability, windows, denied).is_err());
        for denied in [
            "import {statSync} from 'node:fs';statSync('/outside').isFile()",
            "import {openSync} from 'node:fs';openSync('/outside','r')",
            "import {spawn} from 'node:child_process';spawn('node',[])",
        ] {
            assert!(
                control_bundle(&tools.esbuild, &stage.path, &capability, windows, denied).is_err()
            );
        }
    }
}

#[test]
#[ignore = "requires native Chrome/esbuild; explicitly run all reviewed unchanged original source-file rigs"]
fn unchanged_original_source_file_rigs_all_execute() {
    run(
        &["test-source-files".into(), "--all".into()],
        &crate::default_root().unwrap(),
    )
    .unwrap();
}

#[test]
fn source_snapshot_uses_git_visibility_and_detects_drift() {
    let stage = frontend::Stage::new().unwrap();
    let git = std::env::var_os("BENTOO_GIT").unwrap_or_else(|| "git".into());
    let status = Command::new(git)
        .arg("-C")
        .arg(&stage.path)
        .args(["init", "--quiet"])
        .status()
        .unwrap();
    assert!(status.success());
    fs::write(stage.path.join("visible.txt"), "original").unwrap();
    fs::write(stage.path.join(".gitignore"), "ignored.txt\n").unwrap();
    fs::write(stage.path.join("ignored.txt"), "not an input").unwrap();
    let snapshot = Snapshot::capture(&stage.path, vec!["visible.txt".into()]).unwrap();
    snapshot.verify().unwrap();
    assert!(Snapshot::capture(&stage.path, vec!["ignored.txt".into()]).is_err());
    assert!(Snapshot::capture(&stage.path, vec!["missing.txt".into()]).is_err());
    let missing = Snapshot::capture_with_missing(&stage.path, [], ["missing.txt".into()]).unwrap();
    missing.verify().unwrap();
    let audit = json!({"fileAudits":[{"seq":1,"op":"read-missing","path":"missing.txt","missing":true,"bytes":0,"sha256":null}]});
    validate_audits(&audit, &missing, &[], &["missing.txt"]).unwrap();
    assert!(validate_audits(&audit, &missing, &[], &[]).is_err());
    fs::write(stage.path.join("missing.txt"), "appeared").unwrap();
    assert!(missing.verify().is_err());
    assert!(Snapshot::capture_with_missing(&stage.path, [], ["missing.txt".into()]).is_err());
    assert!(
        Snapshot::capture_with_missing(&stage.path, [], ["unknown/subtree.txt".into()]).is_err()
    );
    #[cfg(windows)]
    std::os::windows::fs::symlink_file("absent-target", stage.path.join("dangling.txt")).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink("absent-target", stage.path.join("dangling.txt")).unwrap();
    assert!(Snapshot::capture_with_missing(&stage.path, [], ["dangling.txt".into()]).is_err());
    fs::write(stage.path.join("visible.txt"), "changed").unwrap();
    assert!(snapshot.verify().is_err());
    let oversized = fs::File::create(stage.path.join("oversized.txt")).unwrap();
    oversized.set_len(4 * 1024 * 1024 + 1).unwrap();
    assert!(Snapshot::capture(&stage.path, vec!["oversized.txt".into()]).is_err());
}

#[test]
#[ignore = "requires native Chrome/esbuild; explicitly verify original per-module URLs through native AST transforms"]
fn every_transformed_module_keeps_its_original_url_and_literal_text() {
    let root = crate::default_root().unwrap();
    let tools = deps::prepare(&root).unwrap();
    let browser = Browser::launch().unwrap();
    let snapshot = Snapshot::capture(&root, vec!["scripts/test-code-palette.ts".into()]).unwrap();
    let stage = frontend::Stage::new().unwrap();
    let mut allowed = BTreeMap::new();
    let names = ["scripts/a.mjs", "slides/src/nested/b.mjs"];
    for name in names {
        transform(&tools.esbuild,&stage.path,&snapshot,name,"export const url = import.meta.url;export const folder=import.meta.dirname,file=import.meta.filename;export const literal = 'import.meta.url import.meta.dirname import.meta.filename'; // import.meta.url\n",&mut allowed,false,false,false,false,"warning").unwrap();
    }
    let files = names.map(|name| {
        let text = host_path(&snapshot.root)
            .join(name)
            .to_string_lossy()
            .into_owned();
        if cfg!(windows) {
            text.replace('/', "\\")
        } else {
            text
        }
    });
    let folders = files.each_ref().map(|file| {
        Path::new(file)
            .parent()
            .unwrap()
            .to_string_lossy()
            .into_owned()
    });
    let body=format!("import {{url as a,literal,folder as af,file as ax}} from './a.mjs';import {{url as b,folder as bf,file as bx}} from '../slides/src/nested/b.mjs';let checks=3,failures=0;if(a!=={}||b!=={}||a===b||af!=={}||bf!=={}||ax!=={}||bx!=={}||af===bf||ax===bx||literal!==['import.meta.','url import.meta.','dirname import.meta.','filename'].join(''))failures++;",serde_json::to_string(&snapshot.file_url(names[0]).unwrap()).unwrap(),serde_json::to_string(&snapshot.file_url(names[1]).unwrap()).unwrap(),serde_json::to_string(&folders[0]).unwrap(),serde_json::to_string(&folders[1]).unwrap(),serde_json::to_string(&files[0]).unwrap(),serde_json::to_string(&files[1]).unwrap());
    let entry = script_tests::source_entry(&body, true, None).unwrap();
    let entry = transform(
        &tools.esbuild,
        &stage.path,
        &snapshot,
        "scripts/control.mjs",
        &entry,
        &mut allowed,
        false,
        false,
        false,
        false,
        "warning",
    )
    .unwrap();
    let bundle = bundle(&tools.esbuild, &stage.path, &entry, &allowed).unwrap();
    script_tests::execute_worker_with_terminal(
        &browser,
        &stage.path,
        &bundle,
        3,
        false,
        "UTC",
        None,
    )
    .unwrap()
    .1
    .unwrap();
    let wrong = bundle.replace(
        &snapshot.file_url(names[1]).unwrap(),
        &snapshot.file_url(names[0]).unwrap(),
    );
    assert!(script_tests::execute_worker_with_terminal(
        &browser,
        &stage.path,
        &wrong,
        3,
        false,
        "UTC",
        None
    )
    .unwrap()
    .1
    .is_err());
    let wrong_folder = bundle.replace(
        &serde_json::to_string(&folders[1]).unwrap(),
        &serde_json::to_string(&folders[0]).unwrap(),
    );
    assert_ne!(
        wrong_folder, bundle,
        "folder negative control did not change the built module constants"
    );
    assert!(script_tests::execute_worker_with_terminal(
        &browser,
        &stage.path,
        &wrong_folder,
        3,
        false,
        "UTC",
        None
    )
    .unwrap()
    .1
    .is_err());
}
