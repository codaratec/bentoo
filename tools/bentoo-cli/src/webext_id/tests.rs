// SPDX-License-Identifier: MIT
use super::*;
fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}
fn at(root: &Path, relative: &str) -> PathBuf {
    snapshot::join(root, relative).unwrap()
}
fn fixture() -> crate::deck_assets::Stage {
    let stage =
        crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize().unwrap()).unwrap();
    for part in [
        "scripts",
        "kernel",
        "kernel/src",
        "home",
        "home/webext",
        "home/webext/src",
        "home/webext/src/id",
        "home/webext/src/id/gen",
    ] {
        fs::create_dir(snapshot::join(&stage.path, part).unwrap()).unwrap();
    }
    fs::write(
        stage.path.join("scripts").join("gen-webext-id.mjs"),
        snapshot::read(&snapshot::join(&root(), SOURCE).unwrap(), 128 * 1024)
            .unwrap()
            .unwrap(),
    )
    .unwrap();
    for name in ENTRY {
        fs::write(
            stage.path.join("kernel").join("src").join(name),
            format!(
                "export const {}: number = 1;\n",
                name.strip_suffix(".ts").unwrap().replace('-', "_")
            ),
        )
        .unwrap();
    }
    stage
}
#[test]
fn webext_id_current_nine_outputs_are_exact_legacy_bytes() {
    let artifacts = generate(&root()).unwrap();
    let expected = [
        "statements.js",
        "address.js",
        "recovery.js",
        "link.js",
        "gate1.js",
        "display-table.js",
        "devices.js",
        "roster.js",
        "webauthn.js",
    ]
    .map(str::to_string)
    .into_iter()
    .collect::<BTreeSet<_>>();
    assert_eq!(
        artifacts
            .files
            .iter()
            .map(|(n, _)| n.clone())
            .collect::<BTreeSet<_>>(),
        expected
    );
    let before = snapshot::Generated::capture(&root(), expected.iter().cloned()).unwrap();
    assert!(before.extras(&expected).is_empty());
    for (name, js) in &artifacts.files {
        let raw = before.bytes[name].as_deref().unwrap();
        assert_eq!(
            hash(raw),
            hash(js),
            "{name}: native SWC changed legacy bytes ({} vs {} bytes)",
            raw.len(),
            js.len()
        );
        assert!(!js.contains("from './statements.ts'"));
    }
    artifacts.verify_inputs().unwrap();
}
#[test]
fn webext_id_ast_erasure_preserves_runtime_text_and_refuses_nonerasable_syntax() {
    let input = "const value: string = 'type X = number; a: string';\n";
    let js = strip::erase(input, "input.ts").unwrap();
    assert_eq!(js, "const value         = 'type X = number; a: string';\n");
    assert_eq!(
        strip::erase("const emoji: '😀' = '😀';\n", "emoji.ts")
            .unwrap()
            .encode_utf16()
            .count(),
        "const emoji: '😀' = '😀';\n".encode_utf16().count()
    );
    for src in [
        "enum X {A}",
        "namespace N {export const a=1}",
        "class X {constructor(public a:number){}}",
        "import X = require('x')",
        "const x=1; export = x;",
        "const enum X {A}",
        "const x=<number>1;",
        "const broken: = 1;",
    ] {
        assert!(
            strip::erase(src, "hostile.ts").is_err(),
            "nonerasable or invalid source admitted: {src}"
        );
    }
    for source in [
        "declare enum X {A}",
        "declare namespace N {const x:number}",
        "declare class X {method():void}",
        "declare function x():void;",
        "declare const x:number;",
        "namespace N {export interface X {x:number}}",
    ] {
        let js = strip::erase(source, "ambient.ts")
            .unwrap_or_else(|e| panic!("valid erasable declaration rejected: {source}: {e}"));
        strip::audit_output(&js, "ambient.js", &BTreeSet::new()).unwrap();
    }
}
#[test]
fn webext_id_legacy_eraser_preserves_utf8_and_utf16_padding_without_blanket_semicolons() {
    let source = "type Label = '§→😀';\nexport const value=1;\n";
    let js = strip::erase(source, "layout.ts").unwrap();
    assert_eq!(js.len(), source.len());
    assert_eq!(js.encode_utf16().count(), source.encode_utf16().count());
    assert!(js.contains('\u{a0}') && js.contains('\u{2002}') && js.contains('\u{feff}'));
    assert!(!js.starts_with(';'));
    assert!(js.contains("export const value=1;"));
}
#[test]
fn webext_id_real_ast_closure_rejects_hidden_and_dynamic_dependencies() {
    for source in [
        "import { x } from \"./extra.ts\"; export {x};",
        "export {x} from './extra.ts';",
        "const x=import('./extra.ts');",
        "const x=require('./extra.ts');",
        "import x from 'external';",
    ] {
        assert!(
            strip::audit_imports(source, "entry.ts", &dependencies(source).unwrap()).is_err(),
            "unclosed runtime dependency admitted: {source}"
        );
    }
    let normal = "import {x, type T} from './extra.ts'\nexport const y:T=x;";
    assert_eq!(dependencies(normal).unwrap(), ["extra.ts"]);
    strip::audit_imports(normal, "entry.ts", &dependencies(normal).unwrap()).unwrap();
    let only_type = "import type {T} from './not-copied.ts'; export const a:number=1;";
    assert!(dependencies(only_type).unwrap().is_empty());
    strip::audit_imports(only_type, "entry.ts", &[]).unwrap();
    let external_type =
        "import type {T} from '../types.ts'\nimport {x} from './extra.ts'\nexport const y:T=x;";
    assert_eq!(dependencies(external_type).unwrap(), ["extra.ts"]);
    strip::audit_imports(
        external_type,
        "entry.ts",
        &dependencies(external_type).unwrap(),
    )
    .unwrap();
    for line_end in ['\n', '\r', '\u{2028}', '\u{2029}'] {
        let source=format!("// actual JS line terminator{line_end}import {{x}} from './extra.ts'{line_end}export const y=x;");
        assert_eq!(dependencies(&source).unwrap(), ["extra.ts"]);
        strip::audit_imports(&source, "entry.ts", &dependencies(&source).unwrap()).unwrap();
        assert_eq!(
            postprocess(&format!("import type T from './t.ts'{line_end}const x=1;")).unwrap(),
            format!("{line_end}const x=1;")
        );
    }
}
#[test]
fn webext_id_closure_is_real_bfs_and_source_or_output_drift_fails() {
    let stage = fixture();
    fs::write(
        at(&stage.path, "kernel/src/statements.ts"),
        "import { x } from './extra.ts'\nexport const a=x;",
    )
    .unwrap();
    fs::write(
        at(&stage.path, "kernel/src/extra.ts"),
        "export const x:number=7;\n",
    )
    .unwrap();
    let artifacts = generate(&stage.path).unwrap();
    assert_eq!(
        artifacts
            .files
            .iter()
            .map(|(n, _)| n.as_str())
            .collect::<Vec<_>>(),
        [
            "statements.js",
            "address.js",
            "recovery.js",
            "link.js",
            "gate1.js",
            "extra.js"
        ]
    );
    assert!(artifacts.files[0].1.contains("from './extra.js'"));
    assert!(!artifacts.files[5].1.contains(":number"));
    let current =
        snapshot::Generated::capture(&stage.path, artifacts.files.iter().map(|(n, _)| n.clone()))
            .unwrap();
    fs::write(
        at(&stage.path, "home/webext/src/id/gen/leftover.js"),
        "not imported",
    )
    .unwrap();
    assert!(current.verify().is_err());
    fs::write(
        at(&stage.path, "kernel/src/extra.ts"),
        "export const x:number=8;\n",
    )
    .unwrap();
    assert!(artifacts.verify_inputs().is_err());
    let fresh = generate(&stage.path).unwrap();
    assert!(
        fresh.files[5].1.contains("8;"),
        "generator silently read old generated output instead of source"
    );
    let authority = at(&stage.path, "scripts/gen-webext-id.mjs");
    let mut bytes = fs::read(&authority).unwrap();
    bytes.extend_from_slice(b"\n// recipe mutation\n");
    fs::write(authority, bytes).unwrap();
    assert!(generate(&stage.path).is_err());
}
#[test]
fn webext_id_check_is_read_only_and_explicit_workspace_never_replaces() {
    let root = root();
    let parent = snapshot::join(&root, "tools/bentoo-cli/.cache/webext-id").unwrap();
    let existed = parent.exists();
    let check = build(&root, &Options::default()).unwrap();
    assert!(check.check && check.problems.is_empty());
    assert!(check.output.is_none());
    assert_eq!(parent.exists(), existed);
    let name = format!(
        "test-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    );
    let options = Options {
        workspace: Some(name),
    };
    let report = build(&root, &options).unwrap();
    let output = report.output.unwrap();
    for file in &report.files {
        assert_eq!(
            hash(fs::read(output.join(&file.name)).unwrap()),
            file.sha256
        );
    }
    assert_eq!(
        fs::read_dir(&output).unwrap().count(),
        report.files.len(),
        "generated payload directory must contain no metadata leftovers"
    );
    fs::write(output.join("sentinel"), b"retain").unwrap();
    assert!(build(&root, &options).is_err());
    assert_eq!(fs::read(output.join("sentinel")).unwrap(), b"retain");
    assert!(build(
        &root,
        &Options {
            workspace: Some("../escape".into())
        }
    )
    .is_err());
}
#[test]
#[ignore = "requires Chrome; complete original generator body, both CLI paths and stale/missing refusals"]
fn webext_id_complete_original_program_has_identical_closure_bytes_and_check_behavior() {
    let root = root();
    let artifacts = generate(&root).unwrap();
    let stage =
        crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize().unwrap()).unwrap();
    let browser =
        crate::browser::Browser::launch_with_proxy(&"127.0.0.1:9".parse().unwrap()).unwrap();
    let mut page = oracle::driver(&browser, &stage.path);
    let current =
        snapshot::Generated::capture(&root, artifacts.files.iter().map(|(n, _)| n.clone()))
            .unwrap();
    oracle::compare(&mut page, &artifacts, &current.bytes, true);
    oracle::compare(&mut page, &artifacts, &current.bytes, false);
    let mut stale = current.bytes;
    let first = artifacts.files[0].0.clone();
    stale
        .get_mut(&first)
        .unwrap()
        .as_mut()
        .unwrap()
        .extend_from_slice(b"\n// stale\n");
    oracle::compare(&mut page, &artifacts, &stale, true);
    stale.insert(first, None);
    oracle::compare(&mut page, &artifacts, &stale, true);
    artifacts.verify_inputs().unwrap();
}
