// SPDX-License-Identifier: MIT
use super::*;

#[test]
fn migration61_admits_only_the_five_reviewed_rigs() {
    let names = all().map(|rig| rig.name).collect::<Vec<_>>();
    assert_eq!(names.len(), 305);
    assert_eq!(
        migration61::MIGRATION61
            .iter()
            .map(|rig| rig.name)
            .collect::<Vec<_>>(),
        vec![
            "dash-xlsx-canvas",
            "spaces-gantt",
            "spaces-journal",
            "spaces-md-strict",
            "spaces-roundtrip"
        ]
    );
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for rig in migration61::MIGRATION61 {
        assert_eq!(rig.extension, "ts");
        assert!(rig.reads.is_empty());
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
            "dash-xlsx-canvas" => {
                assert!(!rig.terminal);
                assert_eq!(rig.minimum, 30);
                assert_eq!(rig.modules.len(), 39);
                assert_eq!(ambient_keys(rig), &[] as &[&str]);
                assert_eq!(event_loop(rig), None);
                assert!(!spaces_css_loader(rig));
                assert_eq!(final_exit_suffix(rig), "if (failures) process.exitCode = 1");
                assert!(source
                    .trim_end()
                    .ends_with("if (failures) process.exitCode = 1"));
            }
            "spaces-gantt" => {
                assert!(!rig.terminal);
                assert_eq!(rig.minimum, 114);
                assert_eq!(rig.modules.len(), 26);
                assert_eq!(ambient_keys(rig), &["TZ"]);
                assert_eq!(event_loop(rig), Some(15_000));
                assert!(!spaces_css_loader(rig));
            }
            "spaces-journal" => {
                assert!(!rig.terminal);
                assert_eq!(rig.minimum, 45);
                assert_eq!(rig.modules.len(), 13);
                assert_eq!(ambient_keys(rig), &["TZ"]);
                assert_eq!(event_loop(rig), Some(15_000));
                assert!(!spaces_css_loader(rig));
            }
            "spaces-md-strict" => {
                assert!(!rig.terminal);
                assert_eq!(rig.minimum, 163);
                assert_eq!(rig.modules.len(), 46);
                assert_eq!(ambient_keys(rig), &[] as &[&str]);
                assert_eq!(event_loop(rig), Some(15_000));
                assert!(spaces_css_loader(rig));
            }
            "spaces-roundtrip" => {
                assert!(rig.terminal);
                assert_eq!(rig.minimum, 34);
                assert_eq!(rig.modules.len(), 48);
                assert_eq!(ambient_keys(rig), &[] as &[&str]);
                assert_eq!(event_loop(rig), Some(15_000));
                assert!(spaces_css_loader(rig));
                assert!(source
                    .trim_end()
                    .ends_with("process.exit(failures ? 1 : 0)"));
            }
            other => panic!("unreviewed migration61 rig {other}"),
        }
    }
}

#[test]
fn migration61_capabilities_are_exact_pin_only() {
    assert_eq!(
        all()
            .filter(|rig| spaces_css_loader(rig))
            .map(|rig| rig.name)
            .collect::<Vec<_>>(),
        vec!["spaces-md-strict", "spaces-roundtrip", "spaces-trail"]
    );
}
