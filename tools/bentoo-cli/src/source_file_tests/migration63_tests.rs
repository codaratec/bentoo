// SPDX-License-Identifier: MIT
use super::*;

#[test]
fn migration63_admits_only_the_three_reviewed_rigs() {
    let names = all().map(|rig| rig.name).collect::<Vec<_>>();
    assert_eq!(names.len(), 312);
    assert_eq!(
        migration63::MIGRATION63
            .iter()
            .map(|rig| rig.name)
            .collect::<Vec<_>>(),
        vec!["docstore-port", "identityport", "type-docx-import-fixtures"]
    );
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for rig in migration63::MIGRATION63 {
        assert_eq!(rig.extension, "ts");
        assert!(named_counter_profile(rig).is_none());
        assert_eq!(counter_contract(rig), "checks/failures");
        assert!(source_adjustment(rig).is_some());
        let source = std::fs::read_to_string(root.join(super::super::entry_path(rig))).unwrap();
        super::super::approval(&source, rig.pin).unwrap();
        let adapted = entry_adaptation(rig, &source);
        assert!(matches!(adapted, std::borrow::Cow::Owned(_)));
        assert!(!adapted.contains("process.env.BENTO_KERNEL_SRC"));
        assert!(!adapted.contains("process.env.DOCX_FIXTURE_SOURCE_ROOT"));
        for (path, pin) in rig.modules {
            super::super::approval(&std::fs::read_to_string(root.join(path)).unwrap(), pin)
                .unwrap();
        }
        match rig.name {
            "docstore-port" => {
                assert!(!rig.terminal);
                assert_eq!(rig.minimum, 71);
                assert_eq!(rig.modules.len(), 2);
                assert_eq!(rig.reads, &["kernel/src/docstoreport.ts"]);
                assert_eq!(ambient_keys(rig), &["BENTO_KERNEL_SRC"]);
                assert_eq!(event_loop(rig), Some(15_000));
                assert!(!byte_buffer(rig));
                assert!(binary_reads(rig).is_empty());
                assert_eq!(final_exit_suffix(rig), "if (failures) process.exit(1)");
            }
            "identityport" => {
                assert!(!rig.terminal);
                assert_eq!(rig.minimum, 205);
                assert_eq!(rig.modules.len(), 10);
                assert_eq!(
                    rig.reads,
                    &[
                        "kernel/src/identity.ts",
                        "kernel/src/identityport.ts",
                        "kernel/fixtures/lever-v1.json",
                        "kernel/src/devices.ts",
                        "kernel/src/roster.ts",
                    ]
                );
                assert_eq!(ambient_keys(rig), &["BENTO_KERNEL_SRC"]);
                assert_eq!(event_loop(rig), Some(15_000));
                assert!(byte_buffer(rig));
                assert!(binary_reads(rig).is_empty());
                assert_eq!(final_exit_suffix(rig), "if (failures) process.exit(1)");
            }
            "type-docx-import-fixtures" => {
                assert!(!rig.terminal);
                assert_eq!(rig.minimum, 51);
                assert_eq!(rig.modules.len(), 66);
                assert_eq!(rig.reads, &["scripts/fixtures/type-docx-python.docx"]);
                assert_eq!(ambient_keys(rig), &["DOCX_FIXTURE_SOURCE_ROOT"]);
                assert_eq!(event_loop(rig), Some(15_000));
                assert_eq!(
                    binary_reads(rig),
                    &["scripts/fixtures/type-docx-python.docx"]
                );
                assert_eq!(final_exit_suffix(rig), "if (failures) process.exitCode = 1");
            }
            other => panic!("unreviewed migration63 rig {other}"),
        }
    }
}

#[test]
fn migration63_capabilities_are_exact_pin_only() {
    assert_eq!(
        all()
            .filter(|rig| matches!(
                rig.name,
                "docstore-port" | "identityport" | "type-docx-import-fixtures"
            ))
            .map(|rig| (rig.name, rig.pin))
            .collect::<Vec<_>>(),
        vec![
            (
                "docstore-port",
                "49d7830a2794dd1885c44100eaa453f5e931aa91789ff20380800cc1a3cc2ab3"
            ),
            (
                "identityport",
                "60eb222770ab04bf322676c2833423727cb28d22d7414a1b0d944c423e527860"
            ),
            (
                "type-docx-import-fixtures",
                "f0c5cf9aa8623e01617de8c88dd41778c0f4eaa26ac30d6eb8a03b540f25df90"
            ),
        ]
    );
}
