// SPDX-License-Identifier: MIT
use super::*;
use std::{collections::BTreeSet, fmt::Write as _};

/// The five source-file rigs admitted in migration 32, with the assertion
/// count each printed under its original Node runtime.
const ADMITTED: [(&str, usize); 5] = [
    ("form-results", 65),
    ("form-dashdoc", 75),
    ("dash-a11y", 50),
    ("type-track", 55),
    ("type-store", 48),
];

const EXPECTED_AMBIENT: &[&[&str]] = &[&[], &[], &[], &[], &[]];

#[test]
fn previous_one_hundred_sixty_approval_tuples_order_and_measured_assertions_remain_exact() {
    let old = all().take(160).collect::<Vec<_>>();
    assert_eq!(old.len(), 160);
    assert_eq!(old.iter().map(|rig| rig.minimum).sum::<usize>(), 10117);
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
        "30776e4fb1df31951e6a27f01abcc05975eb88a1ece2bb83b38c64ed3150d25a"
    );
}

#[test]
fn five_rigs_keep_complete_original_graphs_and_their_reviewed_profiles() {
    let names = all().map(|rig| rig.name).collect::<Vec<_>>();
    assert_eq!(names.len(), 229);
    assert_eq!(names.len(), names.iter().collect::<BTreeSet<_>>().len());
    assert_eq!(
        migration32::MIGRATION32
            .iter()
            .map(|r| r.name)
            .collect::<Vec<_>>(),
        ADMITTED.map(|(name, _)| name)
    );
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for (rig, ambient) in migration32::MIGRATION32.iter().zip(EXPECTED_AMBIENT) {
        let source = std::fs::read_to_string(root.join(super::super::entry_path(rig))).unwrap();
        super::super::approval(&source, rig.pin).unwrap();
        for (path, pin) in rig.modules {
            super::super::approval(&std::fs::read_to_string(root.join(path)).unwrap(), pin)
                .unwrap();
        }
        assert_eq!(
            rig.terminal,
            matches!(rig.name, "form-results" | "form-dashdoc")
        );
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
        assert_eq!(ambient_keys(rig), *ambient);
        let bad_counter = rig.name == "type-track";
        assert_eq!(counter_names(rig), bad_counter.then_some(("checks", "bad")));
        assert_eq!(
            counter_contract(rig),
            if bad_counter {
                "checks/bad"
            } else {
                "checks/failures"
            }
        );
        assert_eq!(
            ts_hooks(rig),
            matches!(rig.name, "type-track" | "type-store")
        );
        assert_eq!(css_hooks(rig), rig.name == "dash-a11y");
        assert_eq!(event_loop(rig), None);
        assert_eq!(optional_reads(rig), &[] as &[&str]);
        assert!(declared_missing(rig).is_empty());
        assert!(source_adjustment(rig).is_none());
        assert_eq!(entry_adaptation(rig, &source).as_ref(), source.as_str());
        assert!(rig.reads.is_empty());
    }
}

#[test]
fn migration32_minimums_match_the_original_node_trace() {
    // form-results 65, form-dashdoc 75, dash-a11y 50, type-track 55,
    // type-store 48.
    assert_eq!(
        migration32::MIGRATION32
            .iter()
            .map(|r| r.minimum)
            .sum::<usize>(),
        293
    );
}
