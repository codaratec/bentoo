// SPDX-License-Identifier: MIT
use super::*;
use std::{collections::BTreeSet, fmt::Write as _};

/// The five source-file rigs admitted in migration 42, with the assertion
/// count each printed under its original Node runtime (TZ=UTC).
const ADMITTED: [(&str, usize); 5] = [
    ("mail-callayout", 140),
    ("mail-ical", 221),
    ("mail-mime", 225),
    ("mail-model", 173),
    ("mail-thread", 93),
];

const EXPECTED_AMBIENT: &[&[&str]] = &[&[], &[], &[], &[], &[]];

#[test]
fn previous_two_hundred_six_approval_tuples_order_and_measured_assertions_remain_exact() {
    let old = all().take(206).collect::<Vec<_>>();
    assert_eq!(old.len(), 206);
    assert_eq!(old.iter().map(|rig| rig.minimum).sum::<usize>(), 13833);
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
        "1882efde5a7192ae33bab159c5dea0c31555600b1300e3aacdfc07443aefcdeb"
    );
}

#[test]
fn five_rigs_keep_complete_original_graphs_and_their_reviewed_profiles() {
    let names = all().map(|rig| rig.name).collect::<Vec<_>>();
    assert_eq!(names.len(), 221);
    assert_eq!(names.len(), names.iter().collect::<BTreeSet<_>>().len());
    assert_eq!(
        migration42::MIGRATION42
            .iter()
            .map(|r| r.name)
            .collect::<Vec<_>>(),
        ADMITTED.map(|(name, _)| name)
    );
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for (rig, ambient) in migration42::MIGRATION42.iter().zip(EXPECTED_AMBIENT) {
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
        assert_eq!(ambient_keys(rig), *ambient);
        assert_eq!(counter_names(rig), None);
        assert_eq!(counter_contract(rig), "checks/failures");
        assert!(!ts_hooks(rig));
        assert!(!css_hooks(rig));
        assert_eq!(event_loop(rig), None);
        assert_eq!(optional_reads(rig), &[] as &[&str]);
        assert!(declared_missing(rig).is_empty());
        assert!(source_adjustment(rig).is_none());
        assert_eq!(entry_adaptation(rig, &source).as_ref(), source.as_str());
        assert!(rig.reads.is_empty());
        assert!(assert_module(rig));
        assert_eq!(utf8_buffer(rig), rig.name == "mail-ical");
    }
    for rig in all().take(206) {
        assert!(
            !assert_module(rig),
            "assert alias is new in migration 42: {}",
            rig.name
        );
    }
}

#[test]
fn migration42_minimums_match_the_original_node_trace() {
    // mail-callayout 140, mail-ical 221, mail-mime 225, mail-model 173,
    // mail-thread 93.
    assert_eq!(
        migration42::MIGRATION42
            .iter()
            .map(|r| r.minimum)
            .sum::<usize>(),
        852
    );
}
