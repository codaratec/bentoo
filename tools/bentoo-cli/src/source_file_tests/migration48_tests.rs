// SPDX-License-Identifier: MIT
use super::*;
use std::{collections::BTreeSet, fmt::Write as _};

/// The two source-file rigs admitted in migration 48, with the assertion count
/// each printed under its original Node runtime (TZ=UTC).
const ADMITTED: [(&str, usize); 2] = [("roster", 1058), ("mail-grants", 90)];

const EXPECTED_AMBIENT: &[&[&str]] = &[&["ROSTER_FIXTURE"], &[]];

#[test]
fn previous_two_hundred_twenty_three_approval_tuples_order_and_measured_assertions_remain_exact() {
    let old = all().take(223).collect::<Vec<_>>();
    assert_eq!(old.len(), 223);
    assert_eq!(old.iter().map(|rig| rig.minimum).sum::<usize>(), 15633);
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
        "e9965a0752db1d2d399d58be8285c3354e2e7c01fd07f4b2648bf144490ac1e1"
    );
}

#[test]
fn two_rigs_keep_complete_original_graphs_and_their_reviewed_surfaces() {
    let names = all().map(|rig| rig.name).collect::<Vec<_>>();
    assert_eq!(names.len(), 225);
    assert_eq!(names.len(), names.iter().collect::<BTreeSet<_>>().len());
    assert_eq!(
        migration48::MIGRATION48
            .iter()
            .map(|r| r.name)
            .collect::<Vec<_>>(),
        ADMITTED.map(|(name, _)| name)
    );
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for (rig, ambient) in migration48::MIGRATION48.iter().zip(EXPECTED_AMBIENT) {
        let source = std::fs::read_to_string(root.join(super::super::entry_path(rig))).unwrap();
        super::super::approval(&source, rig.pin).unwrap();
        for (path, pin) in rig.modules {
            super::super::approval(&std::fs::read_to_string(root.join(path)).unwrap(), pin)
                .unwrap();
        }
        // roster calls the original process.exit(failures ? 1 : 0) in both
        // success and failure (a reviewed terminal-exit rig); mail-grants
        // leaves the success path to the driver's manual completion.
        assert_eq!(rig.terminal, rig.name == "roster");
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
        // Neither rig needs a timer.
        assert_eq!(event_loop(rig), None);
        assert_eq!(optional_reads(rig), &[] as &[&str]);
        assert!(declared_missing(rig).is_empty());
        assert!(source_adjustment(rig).is_none());
        assert_eq!(entry_adaptation(rig, &source).as_ref(), source.as_str());
        // Only mail-grants carries directory rules and the reviewed
        // node:assert bridge; roster's guarded ROSTER_FIXTURE read is the one
        // reviewed ambient env key. Both ride the reviewed byte-object
        // capability (Buffer from/concat + hex/latin1, roster plus the
        // createHash stand-in).
        assert_eq!(!directory_rules(rig).is_empty(), rig.name == "mail-grants");
        assert_eq!(assert_module(rig), rig.name == "mail-grants");
        assert_eq!(
            ambient_keys(rig).contains(&"ROSTER_FIXTURE"),
            rig.name == "roster"
        );
        assert!(byte_object(rig));
        assert!(!default_fs_namespace(rig));
        assert!(!cwd_context(rig));
        assert!(!cwd_required(rig));
        assert!(!utf8_buffer(rig));
        assert!(!jsdom_refusal(rig));
        assert!(reviewed_skip_note(rig).is_none());
        assert!(!observed_profile(rig));
        assert!(!strict_assertions(rig));
        assert!(named_counter_profile(rig).is_none());
    }
}

#[test]
fn migration48_minimums_match_the_original_node_trace() {
    // roster 1058, mail-grants 90.
    assert_eq!(
        migration48::MIGRATION48
            .iter()
            .map(|r| r.minimum)
            .sum::<usize>(),
        1148
    );
}
