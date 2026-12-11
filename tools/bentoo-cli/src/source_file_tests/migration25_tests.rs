// SPDX-License-Identifier: MIT
use super::*;
use std::{collections::BTreeSet, fmt::Write as _};

/// The five source-file rigs admitted in migration 25, with the assertion
/// count each printed under its original Node runtime.
const ADMITTED: [(&str, usize); 5] = [
    ("dash-canvascells", 14),
    ("dash-chartbind", 26),
    ("dash-placement", 33),
    ("dash-fill", 26),
    ("dash-model", 42),
];

const TERMINAL: &[&str] = &["dash-placement", "dash-fill"];

#[test]
fn previous_one_hundred_twenty_five_approval_tuples_order_and_measured_assertions_remain_exact() {
    let old = all().take(125).collect::<Vec<_>>();
    assert_eq!(old.len(), 125);
    assert_eq!(old.iter().map(|rig| rig.minimum).sum::<usize>(), 8127);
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
        "7ad7404817f02a7396e36288f1dd0154d4cff671c77606bbc50186f9826cc7a3"
    );
}

#[test]
fn five_rigs_keep_complete_original_graphs_and_require_no_new_profile() {
    let names = all().map(|rig| rig.name).collect::<Vec<_>>();
    assert_eq!(names.len(), 218);
    assert_eq!(names.len(), names.iter().collect::<BTreeSet<_>>().len());
    assert_eq!(
        migration25::MIGRATION25
            .iter()
            .map(|r| r.name)
            .collect::<Vec<_>>(),
        ADMITTED.map(|(name, _)| name)
    );
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for rig in migration25::MIGRATION25 {
        let source = std::fs::read_to_string(root.join(super::super::entry_path(rig))).unwrap();
        super::super::approval(&source, rig.pin).unwrap();
        for (path, pin) in rig.modules {
            super::super::approval(&std::fs::read_to_string(root.join(path)).unwrap(), pin)
                .unwrap();
        }
        assert_eq!(rig.terminal, TERMINAL.contains(&rig.name));
        assert_eq!(source.matches("process.exit(").count(), 1);
        assert!(source.trim_end().ends_with(final_exit_suffix(rig)));
        assert_eq!(
            rig.minimum,
            ADMITTED
                .iter()
                .find(|(name, _)| *name == rig.name)
                .unwrap()
                .1
        );
        assert!(rig.reads.is_empty());
        assert!(!ts_hooks(rig));
        assert!(!css_hooks(rig));
        assert!(event_loop(rig).is_none());
        assert!(ambient_keys(rig).is_empty());
        assert!(optional_reads(rig).is_empty());
        assert!(declared_missing(rig).is_empty());
        assert!(source_adjustment(rig).is_none());
    }
}

#[test]
fn migration25_minimums_match_the_original_node_trace() {
    // canvascells 14, chartbind 26, placement 33, fill 26, model 42.
    assert_eq!(
        migration25::MIGRATION25
            .iter()
            .map(|r| r.minimum)
            .sum::<usize>(),
        141
    );
}
