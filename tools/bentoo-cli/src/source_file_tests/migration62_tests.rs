// SPDX-License-Identifier: MIT
use super::*;

#[test]
fn migration62_admits_only_the_six_reviewed_rigs() {
    let names = all().map(|rig| rig.name).collect::<Vec<_>>();
    assert_eq!(names.len(), 325);
    assert_eq!(
        migration62::MIGRATION62
            .iter()
            .map(|rig| rig.name)
            .collect::<Vec<_>>(),
        vec![
            "spaces-trail",
            "sync-type",
            "sync",
            "dash-sync",
            "dash-canvassync",
            "draw-svg"
        ]
    );
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for rig in migration62::MIGRATION62 {
        assert_eq!(rig.extension, "ts");
        assert!(rig.reads.is_empty());
        assert!(named_counter_profile(rig).is_none());
        assert_eq!(counter_contract(rig), "checks/failures");
        let source = std::fs::read_to_string(root.join(super::super::entry_path(rig))).unwrap();
        if rig.name == "sync-type" {
            assert!(source_adjustment(rig).is_some());
            assert_eq!(
                entry_adaptation(rig, &source),
                std::borrow::Cow::<str>::Owned(source.replace("export { TYPE_SHAPE };", ""))
            );
        } else {
            assert!(source_adjustment(rig).is_none());
            assert!(matches!(
                entry_adaptation(rig, "source"),
                std::borrow::Cow::Borrowed("source")
            ));
        }
        super::super::approval(&source, rig.pin).unwrap();
        for (path, pin) in rig.modules {
            super::super::approval(&std::fs::read_to_string(root.join(path)).unwrap(), pin)
                .unwrap();
        }
        match rig.name {
            "spaces-trail" => {
                assert!(!rig.terminal);
                assert_eq!(rig.minimum, 175);
                assert_eq!(rig.modules.len(), 39);
                assert_eq!(ambient_keys(rig), &["TZ"]);
                assert_eq!(event_loop(rig), Some(15_000));
                assert!(spaces_css_loader(rig));
                assert_eq!(final_exit_suffix(rig), "if (failures) process.exit(1)");
            }
            "sync-type" => {
                assert!(!rig.terminal);
                assert_eq!(rig.minimum, 26);
                assert_eq!(rig.modules.len(), 40);
                assert_eq!(ambient_keys(rig), &["SEEDS", "STEPS", "ACTORS", "STRICT"]);
                assert_eq!(event_loop(rig), None);
                assert!(!spaces_css_loader(rig));
                assert_eq!(final_exit_suffix(rig), "if (failures) process.exit(1);");
            }
            "sync" => {
                assert!(rig.terminal);
                assert_eq!(rig.minimum, 45370);
                assert_eq!(rig.modules.len(), 4);
                assert_eq!(
                    ambient_keys(rig),
                    &["SEEDS", "SEED_ONLY", "DBG_EL", "STEPS", "ACTORS"]
                );
                assert_eq!(event_loop(rig), None);
                assert_eq!(final_exit_suffix(rig), "process.exit(failures ? 1 : 0)");
            }
            "dash-sync" => {
                assert!(rig.terminal);
                assert_eq!(rig.minimum, 23107);
                assert_eq!(rig.modules.len(), 25);
                assert_eq!(
                    ambient_keys(rig),
                    &[
                        "SEEDS",
                        "SEED_ONLY",
                        "DBG_NODE",
                        "DIFF_WIDTH",
                        "STEPS",
                        "ACTORS",
                        "TRACE_ORDER",
                        "TRACE_SHAPE"
                    ]
                );
                assert_eq!(event_loop(rig), None);
                assert_eq!(final_exit_suffix(rig), "process.exit(failures ? 1 : 0)");
            }
            "dash-canvassync" => {
                assert!(!rig.terminal);
                assert_eq!(rig.minimum, 284);
                assert_eq!(rig.modules.len(), 25);
                assert_eq!(
                    ambient_keys(rig),
                    &["SEEDS", "SEED_ONLY", "STEPS", "DIFF_WIDTH", "ACTORS"]
                );
                assert_eq!(event_loop(rig), None);
                assert_eq!(final_exit_suffix(rig), "if (failures) process.exit(1)");
            }
            "draw-svg" => {
                assert!(!rig.terminal);
                assert_eq!(rig.minimum, 318);
                assert_eq!(rig.modules.len(), 5);
                assert_eq!(ambient_keys(rig), &["PAGES", "SEED"]);
                assert_eq!(event_loop(rig), None);
                assert_eq!(final_exit_suffix(rig), "if (failures) process.exit(1);");
            }
            other => panic!("unreviewed migration62 rig {other}"),
        }
    }
}

#[test]
fn migration62_capabilities_are_exact_pin_only() {
    assert_eq!(
        all()
            .filter(|rig| rig.name == "spaces-trail")
            .map(|rig| rig.pin)
            .collect::<Vec<_>>(),
        vec!["a24e8212033d91a91c6ca0ea6260f176dcc93e2c7aa8624b7a99dd9a9f4dd6f4"]
    );
}
