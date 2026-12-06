// SPDX-License-Identifier: MIT
use super::*;
use std::{collections::BTreeSet, fmt::Write as _};

#[test]
fn previous_eighty_three_approval_tuples_order_and_measured_assertions_remain_exact() {
    let old = all().take(83).collect::<Vec<_>>();
    assert_eq!(old.len(), 83);
    assert_eq!(old.iter().map(|rig| rig.minimum).sum::<usize>(), 6431);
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
        "67839ec5a3172590ac1a2fa8f08950a6313c58c4ab047d86e898a5cd9ed76bb0"
    );
}
#[test]
fn three_relay_rigs_keep_complete_original_graphs_and_require_no_new_host_capability() {
    let names = all().map(|rig| rig.name).collect::<Vec<_>>();
    assert_eq!(names.len(), 160);
    assert_eq!(names.len(), names.iter().collect::<BTreeSet<_>>().len());
    assert_eq!(
        migration19::MIGRATION19
            .iter()
            .map(|r| r.name)
            .collect::<Vec<_>>(),
        ["relay-auth", "relay-broadcast", "relay-blob-errors"]
    );
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for rig in migration19::MIGRATION19 {
        let source = std::fs::read_to_string(root.join(super::super::entry_path(rig))).unwrap();
        super::super::approval(&source, rig.pin).unwrap();
        for (path, pin) in rig.modules {
            super::super::approval(&std::fs::read_to_string(root.join(path)).unwrap(), pin)
                .unwrap();
        }
        assert!(rig.terminal);
        assert!(source.trim_end().ends_with(final_exit_suffix(rig)));
        assert_eq!(source.matches("process.exit(").count(), 0);
        assert_eq!(
            rig.minimum,
            match rig.name {
                "relay-auth" => 49,
                "relay-broadcast" => 100,
                "relay-blob-errors" => 9,
                _ => unreachable!(),
            }
        );
        assert_eq!(rig.modules.len(), 2);
        assert!(rig.reads.is_empty());
        assert!(ambient_keys(rig).is_empty());
        assert!(!cwd_context(rig));
        assert!(!utf8_buffer(rig));
        assert!(!default_fs_namespace(rig));
        assert!(!css_hooks(rig));
        assert!(!strict_assertions(rig));
        assert!(source_adjustment(rig).is_none());
        assert!(named_counter_profile(rig).is_none());
        assert!(observed_helper(rig).is_none());
        assert!(directory_rules(rig).is_empty());
        assert!(optional_reads(rig).is_empty());
        assert!(declared_missing(rig).is_empty());
        assert_eq!(counter_contract(rig), "observed exported ok/tally");
    }
}
