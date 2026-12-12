// SPDX-License-Identifier: MIT
use super::*;
use std::{collections::BTreeSet, fmt::Write as _};

/// The three source-file rigs admitted in migration 49, with the assertion
/// count each printed under its original Node runtime (TZ=UTC).
const ADMITTED: [(&str, usize); 3] = [
    ("form-rust-runtime", 11172),
    ("dash-spill", 57),
    ("dash-sync-inbound", 68),
];

const EXPECTED_AMBIENT: &[&[&str]] = &[&[], &[], &[]];

#[test]
fn previous_two_hundred_twenty_five_approval_tuples_order_and_measured_assertions_remain_exact() {
    let old = all().take(225).collect::<Vec<_>>();
    assert_eq!(old.len(), 225);
    assert_eq!(old.iter().map(|rig| rig.minimum).sum::<usize>(), 16781);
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
        "6a7f0a1493c635a513d9438e59c0568a20a34d795dac8ff4d33b8226f21c3b49"
    );
}

#[test]
fn three_rigs_keep_complete_original_graphs_and_their_reviewed_surfaces() {
    let names = all().map(|rig| rig.name).collect::<Vec<_>>();
    assert_eq!(names.len(), 228);
    assert_eq!(names.len(), names.iter().collect::<BTreeSet<_>>().len());
    assert_eq!(
        migration49::MIGRATION49
            .iter()
            .map(|r| r.name)
            .collect::<Vec<_>>(),
        ADMITTED.map(|(name, _)| name)
    );
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for (rig, ambient) in migration49::MIGRATION49.iter().zip(EXPECTED_AMBIENT) {
        let source = std::fs::read_to_string(root.join(super::super::entry_path(rig))).unwrap();
        super::super::approval(&source, rig.pin).unwrap();
        for (path, pin) in rig.modules {
            super::super::approval(&std::fs::read_to_string(root.join(path)).unwrap(), pin)
                .unwrap();
        }
        // dash-spill and dash-sync-inbound call the original
        // process.exit(failures ? 1 : 0) in both success and failure (reviewed
        // terminal-exit rigs); form-rust-runtime never exits — the empty final
        // suffix pins that, and its manual completion publishes its
        // checks-only counter with failures: 0 literally.
        assert_eq!(rig.terminal, rig.name != "form-rust-runtime");
        assert_eq!(
            source.matches("process.exit(").count(),
            if rig.name == "form-rust-runtime" {
                0
            } else {
                1
            }
        );
        assert!(source.trim_end().ends_with(final_exit_suffix(rig)));
        assert_eq!(checks_only(rig), rig.name == "form-rust-runtime");
        assert_eq!(
            rig.minimum,
            ADMITTED
                .iter()
                .find(|(name, _)| *name == rig.name)
                .unwrap()
                .1
        );
        assert_eq!(ambient_keys(rig), *ambient);
        assert_eq!(counter_names(rig), None);
        assert_eq!(counter_contract(rig), "checks/failures");
        assert!(!ts_hooks(rig));
        // dash-spill imports three stylesheets and dash-sync-inbound carries
        // the same preventive CSS-only hook registration with an empty set;
        // both ride the reviewed CSS-only loader contract.
        assert_eq!(
            css_hooks(rig),
            matches!(rig.name, "dash-spill" | "dash-sync-inbound")
        );
        // Only dash-sync-inbound awaits real heartbeat timers.
        assert_eq!(
            event_loop(rig),
            if rig.name == "dash-sync-inbound" {
                Some(15_000)
            } else {
                None
            }
        );
        assert_eq!(optional_reads(rig), &[] as &[&str]);
        assert!(declared_missing(rig).is_empty());
        assert!(source_adjustment(rig).is_none());
        assert_eq!(entry_adaptation(rig, &source).as_ref(), source.as_str());
        assert!(directory_rules(rig).is_empty());
        assert_eq!(assert_module(rig), rig.name == "form-rust-runtime");
        assert!(!default_fs_namespace(rig));
        assert!(!cwd_context(rig));
        assert!(!cwd_required(rig));
        assert!(!utf8_buffer(rig));
        assert!(!byte_object(rig));
        assert!(!jsdom_refusal(rig));
        assert!(reviewed_skip_note(rig).is_none());
        assert!(!observed_profile(rig));
        assert!(!strict_assertions(rig));
        assert!(named_counter_profile(rig).is_none());
    }
}

#[test]
fn migration49_minimums_match_the_original_node_trace() {
    // form-rust-runtime 11172, dash-spill 57, dash-sync-inbound 68.
    assert_eq!(
        migration49::MIGRATION49
            .iter()
            .map(|r| r.minimum)
            .sum::<usize>(),
        11297
    );
}
