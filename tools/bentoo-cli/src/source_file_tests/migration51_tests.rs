// SPDX-License-Identifier: MIT
use super::*;
use std::{collections::BTreeSet, fmt::Write as _};

/// The two source-file rigs admitted in migration 51, with the assertion
/// count each printed under its original Node runtime (TZ=UTC).
const ADMITTED: [(&str, usize); 2] = [("convert/media", 58), ("slides-font-weight", 12)];

const EXPECTED_AMBIENT: &[&[&str]] = &[&[], &[]];

#[test]
fn previous_two_hundred_eleven_approval_tuples_order_and_measured_assertions_remain_exact() {
    let old = all().take(211).collect::<Vec<_>>();
    assert_eq!(old.len(), 211);
    assert_eq!(old.iter().map(|rig| rig.minimum).sum::<usize>(), 14685);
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
        "30740005c5ccf90cdbc3d4e7d65d05f3e96a65047137e3f863be817e60ea60c0"
    );
}

#[test]
fn two_rigs_keep_complete_original_graphs_and_their_reviewed_profiles() {
    let names = all().map(|rig| rig.name).collect::<Vec<_>>();
    assert_eq!(names.len(), 254);
    assert_eq!(names.len(), names.iter().collect::<BTreeSet<_>>().len());
    assert_eq!(
        migration51::MIGRATION51
            .iter()
            .map(|r| r.name)
            .collect::<Vec<_>>(),
        ADMITTED.map(|(name, _)| name)
    );
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for (rig, ambient) in migration51::MIGRATION51.iter().zip(EXPECTED_AMBIENT) {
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
        assert!(!assert_module(rig));
        assert!(!utf8_buffer(rig));
        assert!(byte_buffer(rig));
        if rig.name == "slides-font-weight" {
            assert!(binary_fs(rig));
            for path in binary_reads(rig) {
                assert!(rig.reads.contains(path));
            }
            assert_eq!(binary_reads(rig).len(), 5);
        } else {
            assert!(!binary_fs(rig));
            assert!(binary_reads(rig).is_empty());
        }
    }
    for rig in all().take(229) {
        assert!(
            !byte_buffer(rig),
            "Buffer bridge is new in migration 51: {}",
            rig.name
        );
        assert!(
            !binary_fs(rig),
            "binary reads are new in migration 51: {}",
            rig.name
        );
    }
}

#[test]
fn migration51_minimums_match_the_original_node_trace() {
    // convert/media 58, slides-font-weight 12.
    assert_eq!(
        migration51::MIGRATION51
            .iter()
            .map(|r| r.minimum)
            .sum::<usize>(),
        70
    );
}
