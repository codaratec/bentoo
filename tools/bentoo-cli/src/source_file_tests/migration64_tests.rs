// SPDX-License-Identifier: MIT
use super::*;

#[test]
fn migration64_admits_only_the_two_reviewed_rigs() {
    let names = all().map(|rig| rig.name).collect::<Vec<_>>();
    assert_eq!(names.len(), 318);
    assert_eq!(
        migration64::MIGRATION64
            .iter()
            .map(|rig| rig.name)
            .collect::<Vec<_>>(),
        vec!["gate1", "roster"]
    );
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for rig in migration64::MIGRATION64 {
        let source = std::fs::read_to_string(root.join(super::super::entry_path(rig))).unwrap();
        super::super::approval(&source, rig.pin).unwrap();
        for (path, pin) in rig.modules {
            super::super::approval(&std::fs::read_to_string(root.join(path)).unwrap(), pin)
                .unwrap();
        }
        assert!(rig.terminal);
        assert!(named_counter_profile(rig).is_none());
        assert_eq!(counter_contract(rig), "checks/failures");
        assert!(source_adjustment(rig).is_none());
        assert_eq!(event_loop(rig), None);
        match rig.name {
            "gate1" => {
                assert!(ambient_keys(rig).is_empty());
                assert_eq!(rig.minimum, 225);
                assert_eq!(rig.modules.len(), 1);
                assert_eq!(super::gate1_crypto(rig), true);
                assert_eq!(super::roster_crypto(rig), false);
            }
            "roster" => {
                assert_eq!(rig.minimum, 1058);
                assert_eq!(rig.modules.len(), 5);
                assert_eq!(super::gate1_crypto(rig), false);
                assert_eq!(super::roster_crypto(rig), true);
                assert_eq!(ambient_keys(rig), &["ROSTER_FIXTURE"]);
            }
            other => panic!("unreviewed migration64 rig {other}"),
        }
    }
}

#[test]
fn migration64_capabilities_are_exact_pin_only() {
    assert_eq!(
        all()
            .filter(|rig| matches!(rig.name, "gate1" | "roster"))
            .map(|rig| (rig.name, rig.pin))
            .collect::<Vec<_>>(),
        vec![
            (
                "gate1",
                "dbbc8a7f078a5c4811f76547b800ccbce98146cb768e367b03e6ed23ddd043cb"
            ),
            (
                "roster",
                "17453f8ba3cb784bd500a07060e9ac65ce9bf6d5eb6fa6f1e9ab46ad5fcf8370"
            ),
        ]
    );
}
