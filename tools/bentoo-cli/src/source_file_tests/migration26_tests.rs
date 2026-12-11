// SPDX-License-Identifier: MIT
use super::*;
use std::{collections::BTreeSet, fmt::Write as _};

/// The five source-file rigs admitted in migration 26, with the assertion
/// count each printed under its original Node runtime.
const ADMITTED: [(&str, usize); 5] = [
    ("slides-math-delims", 62),
    ("type-blocks", 38),
    ("type-toc", 49),
    ("type-layout", 88),
    ("dash-store", 126),
];

const TERMINAL: &[&str] = &["slides-math-delims"];

#[test]
fn previous_one_hundred_thirty_approval_tuples_order_and_measured_assertions_remain_exact() {
    let old = all().take(130).collect::<Vec<_>>();
    assert_eq!(old.len(), 130);
    assert_eq!(old.iter().map(|rig| rig.minimum).sum::<usize>(), 8268);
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
        "95bb0366b9d9d3ce0113b934d55ed7708c4c6d804493d8cb3585ca01b9a5fad9"
    );
}

#[test]
fn five_rigs_keep_complete_original_graphs_and_require_no_new_profile() {
    let names = all().map(|rig| rig.name).collect::<Vec<_>>();
    assert_eq!(names.len(), 221);
    assert_eq!(names.len(), names.iter().collect::<BTreeSet<_>>().len());
    assert_eq!(
        migration26::MIGRATION26
            .iter()
            .map(|r| r.name)
            .collect::<Vec<_>>(),
        ADMITTED.map(|(name, _)| name)
    );
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for rig in migration26::MIGRATION26 {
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
        // dash-store's Store.runEdit uses real timer debouncing.
        assert_eq!(
            event_loop(rig),
            (rig.name == "dash-store").then_some(15_000)
        );
        assert!(ambient_keys(rig).is_empty());
        assert!(optional_reads(rig).is_empty());
        assert!(declared_missing(rig).is_empty());
        assert!(source_adjustment(rig).is_none());
    }
}

#[test]
fn migration26_minimums_match_the_original_node_trace() {
    // math-delims 62, type-blocks 38, type-toc 49, type-layout 88, dash-store 126.
    assert_eq!(
        migration26::MIGRATION26
            .iter()
            .map(|r| r.minimum)
            .sum::<usize>(),
        363
    );
}
