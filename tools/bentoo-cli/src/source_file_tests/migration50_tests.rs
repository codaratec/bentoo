// SPDX-License-Identifier: MIT
use super::*;
use std::{collections::BTreeSet, fmt::Write as _};

/// The one source-file rig admitted in migration 50, with the assertion count
/// it printed under its original Node runtime (TZ=UTC).
const ADMITTED: [(&str, usize); 1] = [("type-canon", 180)];

const EXPECTED_AMBIENT: &[&[&str]] = &[&[]];

#[test]
fn previous_two_hundred_twenty_eight_approval_tuples_order_and_measured_assertions_remain_exact() {
    let old = all().take(228).collect::<Vec<_>>();
    assert_eq!(old.len(), 228);
    assert_eq!(old.iter().map(|rig| rig.minimum).sum::<usize>(), 28078);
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
        "47c55309cfe992cc55067b4dea958a045189b0a697a03bd759952f687c98b7df"
    );
}

#[test]
fn the_type_canon_rig_keeps_its_complete_graph_and_reviewed_surfaces() {
    let names = all().map(|rig| rig.name).collect::<Vec<_>>();
    assert_eq!(names.len(), 229);
    assert_eq!(names.len(), names.iter().collect::<BTreeSet<_>>().len());
    assert_eq!(
        migration50::MIGRATION50
            .iter()
            .map(|r| r.name)
            .collect::<Vec<_>>(),
        ADMITTED.map(|(name, _)| name)
    );
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for (rig, ambient) in migration50::MIGRATION50.iter().zip(EXPECTED_AMBIENT) {
        let source = std::fs::read_to_string(root.join(super::super::entry_path(rig))).unwrap();
        super::super::approval(&source, rig.pin).unwrap();
        for (path, pin) in rig.modules {
            super::super::approval(&std::fs::read_to_string(root.join(path)).unwrap(), pin)
                .unwrap();
        }
        // The rig is not terminal: its single exit call is failure-only (the
        // driver's manual completion publishes the success path).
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
        assert!(directory_rules(rig).is_empty());
        assert!(!assert_module(rig));
        assert!(!default_fs_namespace(rig));
        assert!(!cwd_context(rig));
        assert!(!cwd_required(rig));
        // type-canon rides the reviewed byte-object bridge with its
        // latin1/base64url decode additions.
        assert!(byte_object(rig));
        assert!(!utf8_buffer(rig));
        assert!(!jsdom_refusal(rig));
        assert!(reviewed_skip_note(rig).is_none());
        assert!(!observed_profile(rig));
        assert!(!strict_assertions(rig));
        assert!(named_counter_profile(rig).is_none());
        assert!(!checks_only(rig));
    }
}

#[test]
fn migration50_minimums_match_the_original_node_trace() {
    // type-canon 180.
    assert_eq!(
        migration50::MIGRATION50
            .iter()
            .map(|r| r.minimum)
            .sum::<usize>(),
        180
    );
}
