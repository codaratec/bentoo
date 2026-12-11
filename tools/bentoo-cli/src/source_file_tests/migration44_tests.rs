// SPDX-License-Identifier: MIT
use super::*;
use std::{collections::BTreeSet, fmt::Write as _};

/// The two source-file rigs admitted in migration 44, with the assertion count
/// each printed under its original Node runtime (TZ=UTC).
const ADMITTED: [(&str, usize); 2] = [("origin-overrides", 8), ("ui-tooltip", 34)];

const EXPECTED_AMBIENT: &[&[&str]] = &[&[], &[]];

#[test]
fn previous_two_hundred_thirteen_approval_tuples_order_and_measured_assertions_remain_exact() {
    let old = all().take(213).collect::<Vec<_>>();
    assert_eq!(old.len(), 213);
    assert_eq!(old.iter().map(|rig| rig.minimum).sum::<usize>(), 14741);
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
        "70a1ae8cbda19d992788064244b27514bca317a814d1613405792e4d8b51fd7c"
    );
}

#[test]
fn two_rigs_keep_complete_original_graphs_and_their_reviewed_reads() {
    let names = all().map(|rig| rig.name).collect::<Vec<_>>();
    assert_eq!(names.len(), 218);
    assert_eq!(names.len(), names.iter().collect::<BTreeSet<_>>().len());
    assert_eq!(
        migration44::MIGRATION44
            .iter()
            .map(|r| r.name)
            .collect::<Vec<_>>(),
        ADMITTED.map(|(name, _)| name)
    );
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for (rig, ambient) in migration44::MIGRATION44.iter().zip(EXPECTED_AMBIENT) {
        let source = std::fs::read_to_string(root.join(super::super::entry_path(rig))).unwrap();
        super::super::approval(&source, rig.pin).unwrap();
        for (path, pin) in rig.modules {
            super::super::approval(&std::fs::read_to_string(root.join(path)).unwrap(), pin)
                .unwrap();
        }
        // Both rigs call the original `process.exit(failures ? 1 : 0)` in both
        // success and failure, so both are reviewed terminal-exit rigs and the
        // driver waits for their terminal exit instead of manual completion.
        assert!(rig.terminal);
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
        assert_eq!(counter_names(rig), None);
        assert_eq!(counter_contract(rig), "checks/failures");
        assert!(!ts_hooks(rig));
        assert!(!css_hooks(rig));
        // `ui-tooltip` runs under the reviewed event-loop profile because the
        // real kernel tooltip module schedules its auto-dismiss through real
        // `setTimeout` inside `show()`; origin-overrides needs no runtime
        // surface beyond the reviewed read bridge.
        if rig.name == "ui-tooltip" {
            assert_eq!(event_loop(rig), Some(15_000));
        } else {
            assert_eq!(event_loop(rig), None);
        }
        assert_eq!(optional_reads(rig), &[] as &[&str]);
        assert!(declared_missing(rig).is_empty());
        assert!(source_adjustment(rig).is_none());
        assert_eq!(entry_adaptation(rig, &source).as_ref(), source.as_str());
        // Both rigs read repository files; the fs surface is the reviewed named
        // readFileSync bridge (no default namespace, no directory listing, no
        // cwd).
        assert!(!rig.reads.is_empty());
        assert!(!default_fs_namespace(rig));
        assert!(!cwd_context(rig));
        assert!(!cwd_required(rig));
        assert!(directory_rules(rig).is_empty());
        assert!(!assert_module(rig));
        assert!(!utf8_buffer(rig));
        assert!(!strict_assertions(rig));
        assert!(named_counter_profile(rig).is_none());
        assert!(observed_helper(rig).is_none());
    }
}

#[test]
fn migration44_minimums_match_the_original_node_trace() {
    // origin-overrides 8, ui-tooltip 34.
    assert_eq!(
        migration44::MIGRATION44
            .iter()
            .map(|r| r.minimum)
            .sum::<usize>(),
        42
    );
}
