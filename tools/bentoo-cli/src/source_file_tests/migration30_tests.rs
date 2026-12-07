// SPDX-License-Identifier: MIT
use super::*;
use std::{collections::BTreeSet, fmt::Write as _};

/// The five source-file rigs admitted in migration 30, with the assertion
/// count each printed under its original Node runtime.
const ADMITTED: [(&str, usize); 5] = [
    ("sync-parent-text", 15),
    ("spaces-calc", 90),
    ("sync-spaces", 16),
    ("type-find", 51),
    ("type-comments", 105),
];

const EXPECTED_AMBIENT: &[&[&str]] = &[
    &[],
    &["TZ"],
    &["SEEDS", "STEPS", "ACTORS", "STRICT"],
    &[],
    &[],
];

#[test]
fn previous_one_hundred_fifty_approval_tuples_order_and_measured_assertions_remain_exact() {
    let old = all().take(150).collect::<Vec<_>>();
    assert_eq!(old.len(), 150);
    assert_eq!(old.iter().map(|rig| rig.minimum).sum::<usize>(), 9343);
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
        "190797213a58150bdad374e5fe1c2fde47507893ba5e7da8872550327560ab29"
    );
}

#[test]
fn five_rigs_keep_complete_original_graphs_and_their_reviewed_profiles() {
    let names = all().map(|rig| rig.name).collect::<Vec<_>>();
    assert_eq!(names.len(), 200);
    assert_eq!(names.len(), names.iter().collect::<BTreeSet<_>>().len());
    assert_eq!(
        migration30::MIGRATION30
            .iter()
            .map(|r| r.name)
            .collect::<Vec<_>>(),
        ADMITTED.map(|(name, _)| name)
    );
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for (rig, ambient) in migration30::MIGRATION30.iter().zip(EXPECTED_AMBIENT) {
        let source = std::fs::read_to_string(root.join(super::super::entry_path(rig))).unwrap();
        super::super::approval(&source, rig.pin).unwrap();
        for (path, pin) in rig.modules {
            super::super::approval(&std::fs::read_to_string(root.join(path)).unwrap(), pin)
                .unwrap();
        }
        assert!(!rig.terminal);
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
        assert_eq!(ambient_keys(rig), *ambient);
        assert_eq!(counter_names(rig), None);
        assert_eq!(counter_contract(rig), "checks/failures");
        assert!(!ts_hooks(rig));
        assert!(!css_hooks(rig));
        assert_eq!(event_loop(rig), None);
        assert_eq!(optional_reads(rig), &[] as &[&str]);
        assert!(declared_missing(rig).is_empty());
        let adapted = entry_adaptation(rig, &source);
        if rig.name == "sync-spaces" {
            assert_eq!(
                source_adjustment(rig).unwrap()["kind"],
                "reviewed-entry-reexport-stripped"
            );
            assert!(!adapted.contains("export { SPACES_SHAPE }"));
            assert!(adapted.trim_end().ends_with(final_exit_suffix(rig)));
        } else {
            assert!(source_adjustment(rig).is_none());
            assert_eq!(adapted.as_ref(), source.as_str());
        }
    }
}

#[test]
fn migration30_minimums_match_the_original_node_trace() {
    // sync-parent-text 15, spaces-calc 90, sync-spaces 16, type-find 51, type-comments 105.
    assert_eq!(
        migration30::MIGRATION30
            .iter()
            .map(|r| r.minimum)
            .sum::<usize>(),
        277
    );
}
