// SPDX-License-Identifier: MIT
use super::*;

#[test]
fn migration70_admits_only_the_identity_contract_rig() {
    let names = all().map(|rig| rig.name).collect::<Vec<_>>();
    assert_eq!(names.len(), 328);
    assert_eq!(
        migration70::MIGRATION70
            .iter()
            .map(|rig| rig.name)
            .collect::<Vec<_>>(),
        vec!["identity"]
    );
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for rig in migration70::MIGRATION70 {
        assert_eq!(rig.reads, ["docs/DECISIONS.md"]);
        assert!(!css_hooks(rig));
        assert!(!ts_hooks(rig));
        assert!(!ts_hooks_double(rig));
        assert!(ambient_keys(rig).is_empty());
        assert_eq!(event_loop(rig), None);
        assert!(source_adjustment(rig).is_none());
        assert!(!binary_fs(rig));
        assert!(!byte_buffer(rig));
        assert!(!assert_module(rig));
        assert!(!fake_idb_helper(rig));
        assert!(!fake_idb_global(rig));
        assert!(!type_i18n_catalogs(rig));
        assert!(!argv_freeze(rig));
        assert!(named_counter_profile(rig).is_none());
        assert_eq!(counter_names(rig), None);
        assert_eq!(counter_contract(rig), "checks/failures");
        assert!(optional_reads(rig).is_empty());
        assert!(declared_missing(rig).is_empty());
        assert!(declared_missing_directories(rig).is_empty());
        assert!(!cwd_required(rig));
        assert!(!default_fs_namespace(rig));
        // The bounded statSync is admitted for this sweep alone.
        assert_eq!(
            super::super::migration14_caps::fs_exports_for(rig),
            "readFileSync, existsSync, readdirSync, statSync"
        );
        let rules = directory_rules(rig);
        let expected: &[(&str, bool, &[&str])] = &[
            ("kernel/src", true, &["ts", "tsx", "js", "mjs", "css"]),
            ("slides/src", true, &["ts", "tsx", "js", "mjs", "css"]),
            ("spaces/src", true, &["ts", "tsx", "js", "mjs", "css"]),
            ("type/src", true, &["ts", "tsx", "js", "mjs", "css"]),
            ("dash/src", true, &["ts", "tsx", "js", "mjs", "css"]),
        ];
        assert_eq!(
            rules
                .iter()
                .map(|rule| (rule.path, rule.recursive, rule.extensions))
                .collect::<Vec<_>>(),
            expected
        );
        let source = std::fs::read_to_string(root.join(super::super::entry_path(rig))).unwrap();
        super::super::approval(&source, rig.pin).unwrap();
        assert!(source.trim_end().ends_with(final_exit_suffix(rig)));
        assert_eq!(source.matches("process.exit(").count(), 1);
        // The reviewed adaptation (the one Windows path-key normalization) is
        // verified inside; this rig is never a borrowed-source pass-through.
        assert!(matches!(
            entry_adaptation(rig, &source),
            std::borrow::Cow::Owned(_)
        ));
        for (path, pin) in rig.modules {
            super::super::approval(&std::fs::read_to_string(root.join(path)).unwrap(), pin)
                .unwrap();
        }
        match rig.name {
            "identity" => {
                assert_eq!(rig.extension, "ts");
                assert!(rig.terminal);
                assert!(rig.minimum > 1);
                assert_eq!(rig.modules.len(), 7);
            }
            other => panic!("unreviewed migration70 rig {other}"),
        }
    }
}

#[test]
fn migration70_sweep_capability_is_exact_pin_only() {
    let pin = "1bf8a82393f4dd63ed73cbf5ceac5a2fb4bd69096e4afa93ba5dd0bef0b933c5";
    assert_eq!(
        all()
            .filter(|rig| super::super::migration14_caps::fs_exports_for(rig).contains("statSync"))
            .map(|rig| (rig.name, rig.pin))
            .collect::<Vec<_>>(),
        vec![
            ("identity", pin),
            (
                "offline",
                "096e613d409e66893322b2b91eab82fc43cbd1886511f1c879f4a65d6e5b2d33",
            ),
        ]
    );
    assert_eq!(
        all()
            .filter(|rig| !directory_rules(rig).is_empty())
            .filter(|rig| directory_rules(rig).len() == 5)
            .map(|rig| rig.name)
            .collect::<Vec<_>>(),
        vec!["identity"]
    );
}

#[test]
fn migration70_adapted_body_keeps_its_reviewed_pin() {
    use sha2::{Digest, Sha256};
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let rig = all()
        .find(|candidate| candidate.name == "identity")
        .unwrap();
    let source = std::fs::read_to_string(root.join(super::super::entry_path(rig))).unwrap();
    let adapted = entry_adaptation(rig, &source).into_owned();
    assert_eq!(
        format!("{:x}", Sha256::digest(adapted.as_bytes())),
        "7719d124dabab3bbbf2f7a875841f66a3b5dacde3fbe61396d0f5c5b51d6eb9b"
    );
}
