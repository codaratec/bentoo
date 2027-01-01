// SPDX-License-Identifier: MIT
use super::*;

#[test]
fn migration65_admits_only_the_fourteen_reviewed_rigs() {
    let names = all().map(|rig| rig.name).collect::<Vec<_>>();
    assert_eq!(names.len(), 326);
    assert_eq!(
        migration65::MIGRATION65
            .iter()
            .map(|rig| rig.name)
            .collect::<Vec<_>>(),
        vec![
            "dash-about",
            "dash-canvas",
            "dash-cellprops",
            "dash-chart",
            "dash-comments",
            "dash-filter",
            "dash-functions",
            "dash-panels",
            "dash-pivot",
            "dash-pivotfields",
            "dash-print",
            "dash-sql",
            "dash-story",
            "dash-tabs",
        ]
    );
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for rig in migration65::MIGRATION65 {
        assert_eq!(rig.extension, "ts");
        assert!(!rig.terminal);
        assert!(rig.reads.is_empty());
        assert!(named_counter_profile(rig).is_none());
        assert_eq!(counter_contract(rig), "checks/failures");
        assert!(source_adjustment(rig).is_none());
        assert!(css_hooks(rig));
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
            "dash-about" => {
                assert_eq!(rig.minimum, 21);
                assert_eq!(rig.modules.len(), 26);
                assert_eq!(
                    rig.modules
                        .iter()
                        .filter(|(p, _)| p.ends_with(".css"))
                        .count(),
                    2
                );
                assert_eq!(final_exit_suffix(rig), "if (failures) process.exit(1)");
            }
            "dash-canvas" => {
                assert_eq!(rig.minimum, 83);
                assert_eq!(rig.modules.len(), 41);
                assert_eq!(
                    rig.modules
                        .iter()
                        .filter(|(p, _)| p.ends_with(".css"))
                        .count(),
                    3
                );
                assert_eq!(final_exit_suffix(rig), "process.exit(1)\n}");
            }
            "dash-cellprops" => {
                assert_eq!(rig.minimum, 123);
                assert_eq!(rig.modules.len(), 30);
                assert_eq!(
                    rig.modules
                        .iter()
                        .filter(|(p, _)| p.ends_with(".css"))
                        .count(),
                    1
                );
                assert_eq!(final_exit_suffix(rig), "if (failures) process.exit(1)");
            }
            "dash-chart" => {
                assert_eq!(rig.minimum, 52);
                assert_eq!(rig.modules.len(), 29);
                assert_eq!(
                    rig.modules
                        .iter()
                        .filter(|(p, _)| p.ends_with(".css"))
                        .count(),
                    0
                );
                assert_eq!(final_exit_suffix(rig), "if (failures) process.exit(1)");
            }
            "dash-comments" => {
                assert_eq!(rig.minimum, 60);
                assert_eq!(rig.modules.len(), 31);
                assert_eq!(
                    rig.modules
                        .iter()
                        .filter(|(p, _)| p.ends_with(".css"))
                        .count(),
                    1
                );
                assert_eq!(final_exit_suffix(rig), "if (failures) process.exit(1)");
            }
            "dash-filter" => {
                assert_eq!(rig.minimum, 110);
                assert_eq!(rig.modules.len(), 40);
                assert_eq!(
                    rig.modules
                        .iter()
                        .filter(|(p, _)| p.ends_with(".css"))
                        .count(),
                    3
                );
                assert_eq!(final_exit_suffix(rig), "if (failures) process.exit(1)");
            }
            "dash-functions" => {
                assert_eq!(rig.minimum, 177);
                assert_eq!(rig.modules.len(), 40);
                assert_eq!(
                    rig.modules
                        .iter()
                        .filter(|(p, _)| p.ends_with(".css"))
                        .count(),
                    3
                );
                assert_eq!(final_exit_suffix(rig), "if (failures) process.exit(1)");
            }
            "dash-panels" => {
                assert_eq!(rig.minimum, 40);
                assert_eq!(rig.modules.len(), 59);
                assert_eq!(
                    rig.modules
                        .iter()
                        .filter(|(p, _)| p.ends_with(".css"))
                        .count(),
                    7
                );
                assert_eq!(final_exit_suffix(rig), "if (failures) process.exit(1)");
            }
            "dash-pivot" => {
                assert_eq!(rig.minimum, 107);
                assert_eq!(rig.modules.len(), 28);
                assert_eq!(
                    rig.modules
                        .iter()
                        .filter(|(p, _)| p.ends_with(".css"))
                        .count(),
                    1
                );
                assert_eq!(final_exit_suffix(rig), "if (failures) process.exit(1)");
            }
            "dash-pivotfields" => {
                assert_eq!(rig.minimum, 53);
                assert_eq!(rig.modules.len(), 30);
                assert_eq!(
                    rig.modules
                        .iter()
                        .filter(|(p, _)| p.ends_with(".css"))
                        .count(),
                    2
                );
                assert_eq!(final_exit_suffix(rig), "if (failures) process.exit(1)");
            }
            "dash-print" => {
                assert_eq!(rig.minimum, 88);
                assert_eq!(rig.modules.len(), 42);
                assert_eq!(
                    rig.modules
                        .iter()
                        .filter(|(p, _)| p.ends_with(".css"))
                        .count(),
                    4
                );
                assert_eq!(final_exit_suffix(rig), "if (failures) process.exit(1)");
            }
            "dash-sql" => {
                assert_eq!(rig.minimum, 154);
                assert_eq!(rig.modules.len(), 25);
                assert_eq!(
                    rig.modules
                        .iter()
                        .filter(|(p, _)| p.ends_with(".css"))
                        .count(),
                    0
                );
                assert_eq!(final_exit_suffix(rig), "if (failures) process.exit(1)");
            }
            "dash-story" => {
                assert_eq!(rig.minimum, 106);
                assert_eq!(rig.modules.len(), 32);
                assert_eq!(
                    rig.modules
                        .iter()
                        .filter(|(p, _)| p.ends_with(".css"))
                        .count(),
                    1
                );
                assert_eq!(
                    final_exit_suffix(rig),
                    "if (failures || survived) process.exit(1)\nconsole.log('data story: ok')"
                );
            }
            "dash-tabs" => {
                assert_eq!(rig.minimum, 112);
                assert_eq!(rig.modules.len(), 26);
                assert_eq!(
                    rig.modules
                        .iter()
                        .filter(|(p, _)| p.ends_with(".css"))
                        .count(),
                    1
                );
                assert_eq!(final_exit_suffix(rig), "if (failures) process.exit(1)");
            }
            other => panic!("unreviewed migration65 rig {other}"),
        }
    }
}

#[test]
fn migration65_capabilities_are_exact_pin_only() {
    assert_eq!(
        all()
            .filter(|rig| migration65::MIGRATION65
                .iter()
                .any(|item| item.name == rig.name))
            .map(|rig| (rig.name, rig.pin))
            .collect::<Vec<_>>(),
        vec![
            (
                "dash-about",
                "eabfeef81bd8c212f558775e1a4ddab3ab1229d73c9d6b585b29e4a3ce419afb"
            ),
            (
                "dash-canvas",
                "691b1d40a07504f5f9a49b8fdf1b29dab45889f300a8ca24ef1ac09c27f791a0"
            ),
            (
                "dash-cellprops",
                "12f6abd3a5fd824b727ab5f5f71da7293528feed82306c3e4befb5685b1a81ef"
            ),
            (
                "dash-chart",
                "8188eaf8deff875e3a5edda0ca7821ca91c2ad9985256add5c027a86f06d9f80"
            ),
            (
                "dash-comments",
                "4c5be4e4efc28216b82ef8901ac012767d3318d8f9a4d42c5f5acb79756cfd8e"
            ),
            (
                "dash-filter",
                "3cde881d2c43e3a788693c15ddd914e2f1545c8a159ff5c8e8f293b34e4c8887"
            ),
            (
                "dash-functions",
                "8b7aa65a6aab189269e82293da346356f9d1162f39efeac8a675f58ffbdfead0"
            ),
            (
                "dash-panels",
                "f9318eff99b6b70e9187c8adf682f054e8a7d48c05526b61d069b7bbba4115bb"
            ),
            (
                "dash-pivot",
                "4578398abc133f46de9bf3b411cff8919303f5e05ad734537860545c52584e60"
            ),
            (
                "dash-pivotfields",
                "df2122223bb346fa7f9f8da188a6c9326663caad36806f6d3d99dae7d034d31f"
            ),
            (
                "dash-print",
                "77c0fe06646cc14744d24d2726e2f05243f1bc0ac464fee615bb97a42df7d45f"
            ),
            (
                "dash-sql",
                "e3344593c61ba3f9ee3917d8fa0d035216bc4255d7da59f6c36027f6358e5752"
            ),
            (
                "dash-story",
                "74b81bd63cdfc0139f2e1dd4835dd63b67a6812ff5ce71ac031205c39beb5ae3"
            ),
            (
                "dash-tabs",
                "de479b463a68dc3f0d497246778299c8ea095ba508d86e640560bdf9f373023f"
            ),
        ]
    );
}
