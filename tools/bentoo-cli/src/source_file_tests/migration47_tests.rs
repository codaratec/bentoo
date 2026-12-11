// SPDX-License-Identifier: MIT
use super::*;
use std::{collections::BTreeSet, fmt::Write as _};

/// The two source-file rigs admitted in migration 47, with the assertion count
/// each printed under its original Node runtime (TZ=UTC).
const ADMITTED: [(&str, usize); 2] = [("file-handle", 58), ("webext-saveas", 58)];

const EXPECTED_AMBIENT: &[&[&str]] = &[&[], &[]];

#[test]
fn previous_two_hundred_twenty_one_approval_tuples_order_and_measured_assertions_remain_exact() {
    let old = all().take(221).collect::<Vec<_>>();
    assert_eq!(old.len(), 221);
    assert_eq!(old.iter().map(|rig| rig.minimum).sum::<usize>(), 15517);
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
        "c2c1ad6f9cc17eb258a8e2e78e2174dab6b04bdb97bdd60e03833b496039d903"
    );
}

#[test]
fn two_rigs_keep_complete_original_graphs_and_their_reviewed_surfaces() {
    let names = all().map(|rig| rig.name).collect::<Vec<_>>();
    assert_eq!(names.len(), 223);
    assert_eq!(names.len(), names.iter().collect::<BTreeSet<_>>().len());
    assert_eq!(
        migration47::MIGRATION47
            .iter()
            .map(|r| r.name)
            .collect::<Vec<_>>(),
        ADMITTED.map(|(name, _)| name)
    );
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for (rig, ambient) in migration47::MIGRATION47.iter().zip(EXPECTED_AMBIENT) {
        let source = std::fs::read_to_string(root.join(super::super::entry_path(rig))).unwrap();
        super::super::approval(&source, rig.pin).unwrap();
        for (path, pin) in rig.modules {
            super::super::approval(&std::fs::read_to_string(root.join(path)).unwrap(), pin)
                .unwrap();
        }
        // Both rigs call the original process.exit(failures ? 1 : 0) in both
        // success and failure, so both are reviewed terminal-exit rigs.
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
        // Both rigs await a real timer (their own settle promises), so both run
        // under the reviewed event-loop profile.
        assert_eq!(event_loop(rig), Some(15_000));
        assert_eq!(optional_reads(rig), &[] as &[&str]);
        assert!(declared_missing(rig).is_empty());
        assert!(source_adjustment(rig).is_none());
        assert_eq!(entry_adaptation(rig, &source).as_ref(), source.as_str());
        assert!(directory_rules(rig).is_empty());
        assert!(!default_fs_namespace(rig));
        assert!(!cwd_context(rig));
        assert!(!cwd_required(rig));
        assert!(!assert_module(rig));
        assert!(!utf8_buffer(rig));
        assert!(!jsdom_refusal(rig));
        assert!(reviewed_skip_note(rig).is_none());
        assert!(!observed_profile(rig));
        assert!(!strict_assertions(rig));
        assert!(named_counter_profile(rig).is_none());
    }
}

#[test]
fn migration47_minimums_match_the_original_node_trace() {
    // file-handle 58, webext-saveas 58.
    assert_eq!(
        migration47::MIGRATION47
            .iter()
            .map(|r| r.minimum)
            .sum::<usize>(),
        116
    );
}
