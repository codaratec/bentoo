// SPDX-License-Identifier: MIT
use super::*;
use std::{collections::BTreeSet, fmt::Write as _};
#[test]
fn all_previous_seventy_three_complete_approvals_remain_exact() {
    let previous = all().take(73).collect::<Vec<_>>();
    assert_eq!(previous.len(), 73);
    assert_eq!(previous.iter().map(|rig| rig.minimum).sum::<usize>(), 5654);
    let mut tuples = String::new();
    for rig in previous {
        assert!(!strict_assertions(rig));
        assert!(source_adjustment(rig).is_none());
        writeln!(
            tuples,
            "{}\n{}\n{}\n{}\n{}",
            rig.name, rig.extension, rig.pin, rig.terminal, rig.minimum
        )
        .unwrap();
        for read in rig.reads {
            writeln!(tuples, "read:{read}").unwrap();
        }
        for (path, pin) in rig.modules {
            writeln!(tuples, "module:{path}:{pin}").unwrap();
        }
        writeln!(tuples, "--").unwrap();
    }
    assert_eq!(
        super::super::hash(tuples),
        "b5af61e39162964a7873eb0c27f69790bba2b1c49f089110796692c7ee5902a2"
    );
}
#[test]
fn migration16_keeps_three_whole_entries_and_no_extra_host_profiles() {
    let names = all().take(76).map(|rig| rig.name).collect::<Vec<_>>();
    assert_eq!(names.len(), 76);
    assert_eq!(names.len(), names.iter().collect::<BTreeSet<_>>().len());
    assert_eq!(
        migration16::MIGRATION16
            .iter()
            .map(|rig| rig.name)
            .collect::<Vec<_>>(),
        ["body-seal", "bentoo-brand", "rust-runtime"]
    );
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for rig in migration16::MIGRATION16 {
        assert_eq!(rig.extension, "ts");
        assert!(rig.minimum > 1);
        assert_eq!(
            rig.minimum,
            match rig.name {
                "body-seal" => 38,
                "bentoo-brand" => 13,
                "rust-runtime" => 49,
                _ => unreachable!(),
            }
        );
        assert!(ambient_keys(rig).is_empty());
        assert!(!cwd_context(rig));
        assert!(!default_fs_namespace(rig));
        assert!(!utf8_buffer(rig));
        assert!(!css_hooks(rig));
        assert!(observed_helper(rig).is_none());
        assert!(named_counter_profile(rig).is_none());
        assert!(directory_rules(rig).is_empty());
        assert!(optional_reads(rig).is_empty());
        assert!(declared_missing(rig).is_empty());
        let source = std::fs::read_to_string(root.join(super::super::entry_path(rig))).unwrap();
        super::super::approval(&source, rig.pin).unwrap();
        for (path, pin) in rig.modules {
            super::super::approval(&std::fs::read_to_string(root.join(path)).unwrap(), pin)
                .unwrap();
        }
        assert_eq!(strict_assertions(rig), rig.name != "body-seal");
        if rig.name == "body-seal" {
            let restored = source
                .replace("'bentoo_Test.bento.html'", "'Bento_Test.bento.html'")
                .replace(
                    "'bentoo_Test-copy.bento.html'",
                    "'Bento_Test-copy.bento.html'",
                );
            super::super::approval(
                &restored,
                "e182762a3b0ae06127dbb13fa1d395618d61a0e8b8cb8c4dd733548298fd1b95",
            )
            .unwrap();
            assert_eq!(
                source_adjustment(rig).unwrap()["changed_filename_expectations"],
                2
            );
            assert!(rig.terminal);
            assert_eq!(rig.modules.len(), 5);
            assert!(rig.reads.is_empty());
            assert_eq!(counter_contract(rig), "checks/failures");
            assert!(source.trim_end().ends_with(final_exit_suffix(rig)));
        } else {
            assert!(source_adjustment(rig).is_none());
            assert!(!rig.terminal);
            assert_eq!(counter_contract(rig), "nodeAssertions");
            assert_eq!(
                rig.modules.len(),
                if rig.name == "bentoo-brand" { 9 } else { 5 }
            );
            assert_eq!(
                rig.reads,
                if rig.name == "rust-runtime" {
                    &["runtime/core/src/lib.rs"][..]
                } else {
                    &[][..]
                }
            );
        }
    }
}
