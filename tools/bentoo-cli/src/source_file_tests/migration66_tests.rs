// SPDX-License-Identifier: MIT
use super::*;

#[test]
fn migration66_admits_only_the_two_reviewed_rigs() {
    let names = all().map(|rig| rig.name).collect::<Vec<_>>();
    assert_eq!(names.len(), 324);
    assert_eq!(
        migration66::MIGRATION66
            .iter()
            .map(|rig| rig.name)
            .collect::<Vec<_>>(),
        vec!["type-live", "slides-tokens"]
    );
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for rig in migration66::MIGRATION66 {
        assert_eq!(rig.extension, "ts");
        assert!(rig.reads.is_empty());
        assert!(named_counter_profile(rig).is_none());
        assert!(source_adjustment(rig).is_none());
        assert!(ts_hooks(rig));
        assert!(ambient_keys(rig).is_empty());
        assert_eq!(event_loop(rig), None);
        assert!(matches!(
            entry_adaptation(rig, "source"),
            std::borrow::Cow::Borrowed("source")
        ));
        let source = std::fs::read_to_string(root.join(super::super::entry_path(rig))).unwrap();
        super::super::approval(&source, rig.pin).unwrap();
        for (path, pin) in rig.modules {
            super::super::approval(&std::fs::read_to_string(root.join(path)).unwrap(), pin)
                .unwrap();
        }
        match rig.name {
            "type-live" => {
                assert_eq!(rig.minimum, 30);
                assert!(!rig.terminal);
                assert!(benign_esbuild_warning(rig));
                assert_eq!(rig.modules.len(), 50);
                assert_eq!(counter_names(rig), Some(("checks", "bad")));
                assert_eq!(counter_contract(rig), "checks/bad");
                assert_eq!(final_exit_suffix(rig), "if (bad) process.exit(1)");
                assert!(!ts_hooks_double(rig));
            }
            "slides-tokens" => {
                assert_eq!(rig.minimum, 57);
                assert!(rig.terminal);
                assert!(!benign_esbuild_warning(rig));
                assert_eq!(rig.modules.len(), 12);
                assert_eq!(counter_contract(rig), "checks/failures");
                assert_eq!(final_exit_suffix(rig), "process.exit(failures ? 1 : 0)");
                assert!(ts_hooks_double(rig));
            }
            other => panic!("unreviewed migration66 rig {other}"),
        }
    }
}

#[test]
fn migration66_capabilities_are_exact_pin_only() {
    assert_eq!(
        all()
            .filter(|rig| ts_hooks_double(rig))
            .map(|rig| (rig.name, rig.pin))
            .collect::<Vec<_>>(),
        vec![(
            "slides-tokens",
            "ebc137efea86c851fcb994cbc6369e67ac7c52ebf40a7e57eb0b9db8497dd46a"
        )]
    );
}
