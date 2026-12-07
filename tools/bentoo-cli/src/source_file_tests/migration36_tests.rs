// SPDX-License-Identifier: MIT
use super::*;
use std::{collections::BTreeSet, fmt::Write as _};

/// The five source-file rigs admitted in migration 36, with the assertion
/// count each printed under its original Node runtime.
const ADMITTED: [(&str, usize); 5] = [
    ("convert/inherit", 49),
    ("convert/pptx-code-embed", 17),
    ("convert/pptx-links", 46),
    ("dash-canvasformula", 66),
    ("convert/pptx-states", 14),
];

const EXPECTED_AMBIENT: &[&[&str]] = &[&[], &[], &[], &[], &[]];

#[test]
fn previous_one_hundred_eighty_approval_tuples_order_and_measured_assertions_remain_exact() {
    let old = all().take(180).collect::<Vec<_>>();
    assert_eq!(old.len(), 180);
    assert_eq!(old.iter().map(|rig| rig.minimum).sum::<usize>(), 11722);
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
        "dd52137d7ee8e59d01cf41547e6aaec4f56c03449163cab5179dfd235a19d7ac"
    );
}

#[test]
fn five_rigs_keep_complete_original_graphs_and_their_reviewed_profiles() {
    let names = all().map(|rig| rig.name).collect::<Vec<_>>();
    assert_eq!(names.len(), 200);
    assert_eq!(names.len(), names.iter().collect::<BTreeSet<_>>().len());
    assert_eq!(
        migration36::MIGRATION36
            .iter()
            .map(|r| r.name)
            .collect::<Vec<_>>(),
        ADMITTED.map(|(name, _)| name)
    );
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for (rig, ambient) in migration36::MIGRATION36.iter().zip(EXPECTED_AMBIENT) {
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
    }
}

#[test]
fn migration36_minimums_match_the_original_node_trace() {
    // convert/inherit 49, convert/pptx-code-embed 17, convert/pptx-links 46,
    // dash-canvasformula 66, convert/pptx-states 14.
    assert_eq!(
        migration36::MIGRATION36
            .iter()
            .map(|r| r.minimum)
            .sum::<usize>(),
        192
    );
}
