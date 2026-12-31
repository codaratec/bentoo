// SPDX-License-Identifier: MIT
use super::*;
use std::{collections::BTreeSet, fmt::Write as _};

/// The eighteen source-file rigs admitted in migration 20, with the assertion
/// count each printed both under its original Node runtime and natively.
const ADMITTED: [(&str, usize); 18] = [
    ("dash-share-dirty", 49),
    ("dash-autosave", 44),
    ("dash-entryparse", 156),
    ("dash-frontier", 38),
    ("dash-xshift", 18),
    ("dash-datavalid", 88),
    ("dash-entry", 17),
    ("dash-filterui", 64),
    ("dash-find", 76),
    ("dash-menu", 75),
    ("slides-alpha-refs", 38),
    ("slides-save-revisions", 25),
    ("slides-share", 25),
    ("slides-sync-allowlist", 11),
    ("type-fields", 80),
    ("type-move", 63),
    ("dash-dashboard", 85),
    ("dash-panelrhythm", 100),
];

#[test]
fn previous_eighty_six_approval_tuples_order_and_measured_assertions_remain_exact() {
    let old = all().take(86).collect::<Vec<_>>();
    assert_eq!(old.len(), 86);
    assert_eq!(old.iter().map(|rig| rig.minimum).sum::<usize>(), 6589);
    let mut tuples = String::new();
    for rig in old {
        writeln!(
            tuples,
            "{}\n{}\n{}\n{}\n{}",
            rig.name, rig.extension, rig.pin, rig.terminal, rig.minimum
        )
        .unwrap();
        for path in rig.reads {
            writeln!(tuples, "read:{path}").unwrap();
        }
        for (path, pin) in rig.modules {
            writeln!(tuples, "module:{path}:{pin}").unwrap();
        }
        writeln!(tuples, "--").unwrap();
    }
    assert_eq!(
        super::super::hash(tuples),
        "d0aa5199363006d75b8663dca1e7e358480751cecc2ac232c0f7c99f6159560c"
    );
}

#[test]
fn eighteen_rigs_keep_complete_original_graphs_and_their_reviewed_profiles() {
    let names = all().map(|rig| rig.name).collect::<Vec<_>>();
    assert_eq!(names.len(), 310);
    assert_eq!(names.len(), names.iter().collect::<BTreeSet<_>>().len());
    assert_eq!(
        migration20::MIGRATION20
            .iter()
            .map(|r| r.name)
            .collect::<Vec<_>>(),
        ADMITTED.map(|(name, _)| name)
    );
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for rig in migration20::MIGRATION20 {
        let source = std::fs::read_to_string(root.join(super::super::entry_path(rig))).unwrap();
        super::super::approval(&source, rig.pin).unwrap();
        for (path, pin) in rig.modules {
            super::super::approval(&std::fs::read_to_string(root.join(path)).unwrap(), pin)
                .unwrap();
        }
        assert_eq!(
            rig.minimum,
            ADMITTED
                .iter()
                .find(|(name, _)| *name == rig.name)
                .unwrap()
                .1
        );
        assert_eq!(rig.extension, "ts");
        assert_eq!(
            rig.terminal,
            matches!(
                rig.name,
                "dash-share-dirty"
                    | "dash-autosave"
                    | "slides-alpha-refs"
                    | "slides-save-revisions"
                    | "slides-share"
                    | "slides-sync-allowlist"
            )
        );
        if rig.terminal {
            assert_eq!(source.matches("process.exit(").count(), 1);
            assert!(source.trim_end().ends_with(final_exit_suffix(rig)));
        }
        // No profile is granted to a rig that does not use it.
        assert_eq!(
            css_hooks(rig),
            matches!(
                rig.name,
                "dash-share-dirty"
                    | "dash-autosave"
                    | "dash-entryparse"
                    | "dash-frontier"
                    | "dash-xshift"
                    | "dash-datavalid"
                    | "dash-entry"
                    | "dash-filterui"
                    | "dash-find"
                    | "dash-menu"
                    | "dash-dashboard"
                    | "dash-panelrhythm"
            )
        );
        assert_eq!(
            event_loop(rig),
            matches!(
                rig.name,
                "dash-share-dirty"
                    | "dash-entryparse"
                    | "dash-datavalid"
                    | "dash-entry"
                    | "dash-filterui"
                    | "dash-menu"
            )
            .then_some(15_000)
        );
        assert_eq!(
            ts_hooks(rig),
            matches!(
                rig.name,
                "slides-alpha-refs"
                    | "slides-save-revisions"
                    | "slides-share"
                    | "slides-sync-allowlist"
                    | "type-fields"
                    | "type-move"
            )
        );
        assert!(
            !(css_hooks(rig) && ts_hooks(rig)),
            "{} never combines the two hook contracts",
            rig.name
        );
        assert_eq!(
            counter_names(rig),
            matches!(rig.name, "type-fields" | "type-move").then_some(("checks", "bad"))
        );
        assert_eq!(
            counter_contract(rig),
            if counter_names(rig).is_some() {
                "checks/bad"
            } else {
                "checks/failures"
            }
        );
        // The directory rule belongs to the one rig that lists a directory.
        assert_eq!(
            directory_rules(rig).len(),
            usize::from(rig.name == "dash-panelrhythm")
        );
        assert!(ambient_keys(rig).is_empty());
        assert!(!cwd_context(rig));
        assert!(!utf8_buffer(rig));
        assert!(!default_fs_namespace(rig));
        assert!(!strict_assertions(rig));
        assert!(source_adjustment(rig).is_none());
        assert!(named_counter_profile(rig).is_none());
        assert!(observed_helper(rig).is_none());
        assert!(optional_reads(rig).is_empty());
        assert!(declared_missing(rig).is_empty());
    }
}

#[test]
fn the_directory_rule_is_the_reviewed_panel_scope_and_every_read_is_a_real_file() {
    let panel = migration20::MIGRATION20
        .iter()
        .find(|rig| rig.name == "dash-panelrhythm")
        .unwrap();
    let [rule] = directory_rules(panel) else {
        panic!("the panel rig has exactly one reviewed directory rule")
    };
    assert_eq!(rule.path, "dash/src");
    assert!(!rule.recursive);
    assert_eq!(rule.extensions, &["ts", "css"]);
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for rig in migration20::MIGRATION20 {
        let mut reads = BTreeSet::new();
        for path in rig.reads {
            assert!(reads.insert(path), "{} lists {path} once", rig.name);
            assert!(
                std::fs::metadata(root.join(path)).unwrap().is_file(),
                "{path}"
            );
        }
        // Reads come from a trace of the unchanged rig, never a wildcard.
        assert!(rig.reads.len() <= 85, "{}", rig.name);
        if rig.name == "dash-panelrhythm" {
            assert_eq!(rig.reads.len(), 85);
        }
    }
}

#[test]
fn the_typescript_resolve_hook_is_pinned_and_only_its_registration_is_acknowledged() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let hook = std::fs::read_to_string(root.join(super::super::ts_hooks::HOOK)).unwrap();
    assert_eq!(
        super::super::hash(hook.replace("\r\n", "\n")),
        super::super::ts_hooks::PIN
    );
    // The reviewed body only resolves extensionless relative specifiers and
    // transforms TypeScript through esbuild; the native bundler does both.
    assert!(hook.contains("export async function resolve("));
    assert!(hook.contains("export async function load("));
    assert!(hook.contains("esbuild.transform("));

    let contract = super::super::ts_hooks::Contract {
        sha256: "a".repeat(64),
        bytes: 7,
        url: "file:///reviewed/scripts/lib/ts-resolve-hooks.mjs".into(),
        max_registrations: 1,
    };
    let audit = serde_json::json!({
        "kind":"source-file-audit","op":"ts-hook-registered","path":"@ts-hook",
        "sha256":"a".repeat(64),"bytes":7,"seq":1
    });
    contract.audit(&audit, 0).unwrap();
    // The registration is the rig's first audited operation, exactly once.
    assert!(contract.audit(&audit, 1).is_err());
    let double = super::super::ts_hooks::Contract {
        sha256: "a".repeat(64),
        bytes: 7,
        url: "file:///reviewed/scripts/lib/ts-resolve-hooks.mjs".into(),
        max_registrations: 2,
    };
    let second = serde_json::json!({
        "kind":"source-file-audit","op":"ts-hook-registered","path":"@ts-hook",
        "sha256":"a".repeat(64),"bytes":7,"seq":2
    });
    double.audit(&audit, 0).unwrap();
    double.audit(&second, 1).unwrap();
    assert!(double.audit(&second, 2).is_err());
    assert!(double.audit(&audit, 1).is_err());
    let mut changed = audit.clone();
    changed["sha256"] = serde_json::json!("b".repeat(64));
    assert!(contract.audit(&changed, 0).is_err());
    let mut changed = audit.clone();
    changed["bytes"] = serde_json::json!(8);
    assert!(contract.audit(&changed, 0).is_err());
    let mut changed = audit.clone();
    changed["seq"] = serde_json::json!(2);
    assert!(contract.audit(&changed, 0).is_err());
    let mut changed = audit.clone();
    changed["path"] = serde_json::json!("@css-hook");
    assert!(contract.audit(&changed, 0).is_err());
    let mut changed = audit.clone();
    changed["extra"] = serde_json::json!(1);
    assert!(contract.audit(&changed, 0).is_err());
    let mut changed = audit.clone();
    changed["kind"] = serde_json::json!("result");
    assert!(contract.audit(&changed, 0).is_err());

    let module = contract.module("key", false).unwrap();
    assert!(module.contains("export function register(specifier,parentURL)"));
    assert!(module.contains("'./lib/ts-resolve-hooks.mjs'"));
    assert!(module.contains("file:///reviewed/scripts/lib/ts-resolve-hooks.mjs"));
    // The acknowledged hook is neither imported nor evaluated, and nothing
    // else crosses the module boundary.
    assert_eq!(module.matches("export ").count(), 1);
    for absent in ["import(", "import ", "eval(", "Function("] {
        assert!(!module.contains(absent), "{absent}");
    }
    let with_helper = contract.module("key", true).unwrap();
    assert_eq!(with_helper.matches("export ").count(), 2);
    assert!(with_helper.contains("export function createRequire(parent)"));
    assert!(with_helper.contains("'fake-indexeddb'"));
    assert!(with_helper.contains("require.resolve"));
    for absent in ["import(", "eval(", "Function(", "fetch("] {
        assert!(!with_helper.contains(absent), "{absent}");
    }
}
