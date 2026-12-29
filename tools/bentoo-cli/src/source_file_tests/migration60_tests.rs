// SPDX-License-Identifier: MIT
use super::*;

#[test]
fn migration60_admits_only_the_four_reviewed_rigs() {
    let names = all().map(|rig| rig.name).collect::<Vec<_>>();
    assert_eq!(names.len(), 284);
    assert_eq!(
        migration60::MIGRATION60
            .iter()
            .map(|rig| rig.name)
            .collect::<Vec<_>>(),
        vec!["form-seal", "clipboard", "validate", "spaces-undo"]
    );
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for rig in migration60::MIGRATION60 {
        assert_eq!(rig.extension, "ts");
        assert!(rig.reads.is_empty());
        assert_eq!(ambient_keys(rig), &[] as &[&str]);
        assert!(declared_missing(rig).is_empty());
        assert!(directory_rules(rig).is_empty());
        assert!(named_counter_profile(rig).is_none());
        assert_eq!(counter_contract(rig), "checks/failures");
        assert!(source_adjustment(rig).is_none());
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
            "form-seal" => {
                assert!(rig.terminal);
                assert_eq!(rig.minimum, 132);
                assert_eq!(rig.modules.len(), 4);
                assert!(seal_buffer(rig));
                assert!(!byte_buffer(rig));
                assert_eq!(final_exit_suffix(rig), "process.exit(failures ? 1 : 0)");
                assert!(source
                    .trim_end()
                    .ends_with("process.exit(failures ? 1 : 0)"));
            }
            "clipboard" => {
                assert!(!rig.terminal);
                assert_eq!(rig.minimum, 98);
                assert_eq!(rig.modules.len(), 39);
                assert!(!byte_buffer(rig));
                assert_eq!(final_exit_suffix(rig), "if (failures) process.exit(1)");
                assert!(source.trim_end().ends_with("if (failures) process.exit(1)"));
            }
            "validate" => {
                assert!(!rig.terminal);
                assert_eq!(rig.minimum, 57);
                assert_eq!(rig.modules.len(), 44);
                assert!(!byte_buffer(rig));
                assert_eq!(final_exit_suffix(rig), "if (failures) process.exit(1)");
                assert!(source.trim_end().ends_with("if (failures) process.exit(1)"));
            }
            "spaces-undo" => {
                assert!(!rig.terminal);
                assert_eq!(rig.minimum, 49);
                assert_eq!(rig.modules.len(), 35);
                assert_eq!(event_loop(rig), Some(15_000));
                assert!(!byte_buffer(rig));
                assert_eq!(final_exit_suffix(rig), "if (failures) process.exit(1)");
                assert!(source.trim_end().ends_with("if (failures) process.exit(1)"));
            }
            other => panic!("unreviewed migration60 rig {other}"),
        }
    }
}

#[test]
fn migration60_capabilities_are_exact_pin_only() {
    assert_eq!(
        all()
            .filter(|rig| rig.name == "form-seal")
            .map(|rig| rig.pin)
            .collect::<Vec<_>>(),
        vec!["60f3a8800aabb90aa879fb4c87f9f5a41746d8ecb4850bf2187d30a833f54b41"]
    );
    assert_eq!(
        all()
            .filter(|rig| seal_buffer(rig))
            .map(|rig| rig.name)
            .collect::<Vec<_>>(),
        vec!["form-seal"]
    );
    assert_eq!(
        all()
            .filter(|rig| byte_buffer(rig))
            .filter(|rig| rig.name == "form-seal")
            .count(),
        0
    );
}
