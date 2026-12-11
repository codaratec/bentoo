// SPDX-License-Identifier: MIT
use super::*;
use std::{collections::BTreeSet, fmt::Write as _};

/// The six source-file rigs admitted in migration 22, with the assertion count
/// each printed under its original Node runtime (or bundled Node, for gate-keys).
const ADMITTED: [(&str, usize); 6] = [
    ("slides-hint-keys", 10),
    ("slides-presence-toasts", 12),
    ("slides-derive", 6),
    ("slides-multiselect", 22),
    ("slides-measure-geom", 32),
    ("slides-gate-keys", 51),
];

#[test]
fn previous_one_hundred_nine_approval_tuples_order_and_measured_assertions_remain_exact() {
    let old = all().take(109).collect::<Vec<_>>();
    assert_eq!(old.len(), 109);
    assert_eq!(old.iter().map(|rig| rig.minimum).sum::<usize>(), 7749);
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
        "8f5c37dbd3f70640b57368aa31c82f1701ddfe240db8d85505aa588232298a93"
    );
}

#[test]
fn six_rigs_keep_complete_original_graphs_and_require_no_new_profile() {
    let names = all().map(|rig| rig.name).collect::<Vec<_>>();
    assert_eq!(names.len(), 223);
    assert_eq!(names.len(), names.iter().collect::<BTreeSet<_>>().len());
    assert_eq!(
        migration22::MIGRATION22
            .iter()
            .map(|r| r.name)
            .collect::<Vec<_>>(),
        ADMITTED.map(|(name, _)| name)
    );
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for rig in migration22::MIGRATION22 {
        let source = std::fs::read_to_string(root.join(super::super::entry_path(rig))).unwrap();
        super::super::approval(&source, rig.pin).unwrap();
        for (path, pin) in rig.modules {
            super::super::approval(&std::fs::read_to_string(root.join(path)).unwrap(), pin)
                .unwrap();
        }
        // measure-geom's reviewed final exit is conditional: success completes
        // manually; every other admission ends in the terminal exit protocol.
        assert_eq!(rig.terminal, rig.name != "slides-measure-geom");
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
fn migration22_minimums_match_the_original_node_trace() {
    // hint-keys 10, presence-toasts 12, derive 6, multiselect 22,
    // measure-geom 32, gate-keys 51 (bundled per its documented command).
    assert_eq!(
        migration22::MIGRATION22
            .iter()
            .map(|r| r.minimum)
            .sum::<usize>(),
        133
    );
}
