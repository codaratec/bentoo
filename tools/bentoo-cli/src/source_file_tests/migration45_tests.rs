// SPDX-License-Identifier: MIT
use super::*;
use std::{collections::BTreeSet, fmt::Write as _};

/// The three source-file rigs admitted in migration 45, with the assertion count
/// each printed under its original Node runtime (TZ=UTC).
const ADMITTED: [(&str, usize); 3] = [("statements", 582), ("enc-title", 2), ("return-gate", 21)];

const EXPECTED_AMBIENT: &[&[&str]] = &[&[], &[], &[]];

#[test]
fn previous_two_hundred_fifteen_approval_tuples_order_and_measured_assertions_remain_exact() {
    let old = all().take(215).collect::<Vec<_>>();
    assert_eq!(old.len(), 215);
    assert_eq!(old.iter().map(|rig| rig.minimum).sum::<usize>(), 14783);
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
        "1b6a57bfa229b7d93887a542e48d1833802606c4180595507f57eff28d2e4219"
    );
}

#[test]
fn three_rigs_keep_complete_original_graphs_and_their_reviewed_reads() {
    let names = all().map(|rig| rig.name).collect::<Vec<_>>();
    assert_eq!(names.len(), 223);
    assert_eq!(names.len(), names.iter().collect::<BTreeSet<_>>().len());
    assert_eq!(
        migration45::MIGRATION45
            .iter()
            .map(|r| r.name)
            .collect::<Vec<_>>(),
        ADMITTED.map(|(name, _)| name)
    );
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for (rig, ambient) in migration45::MIGRATION45.iter().zip(EXPECTED_AMBIENT) {
        let source = std::fs::read_to_string(root.join(super::super::entry_path(rig))).unwrap();
        super::super::approval(&source, rig.pin).unwrap();
        for (path, pin) in rig.modules {
            super::super::approval(&std::fs::read_to_string(root.join(path)).unwrap(), pin)
                .unwrap();
        }
        assert!(source.matches("process.exit(").count() == 1);
        assert!(source.trim_end().ends_with(final_exit_suffix(rig)));
        assert_eq!(
            rig.terminal,
            rig.name != "return-gate",
            "only return-gate leaves the success path to the driver's manual completion"
        );
        assert_eq!(
            rig.minimum,
            ADMITTED
                .iter()
                .find(|(name, _)| *name == rig.name)
                .unwrap()
                .1
        );
        assert_eq!(ambient_keys(rig), *ambient);
        // enc-title keeps its original checks/bad counter pair under the
        // reviewed checks/bad contract; the other two use checks/failures.
        if rig.name == "enc-title" {
            assert_eq!(counter_names(rig), Some(("checks", "bad")));
            assert_eq!(counter_contract(rig), "checks/bad");
        } else {
            assert_eq!(counter_names(rig), None);
            assert_eq!(counter_contract(rig), "checks/failures");
        }
        assert!(!ts_hooks(rig));
        assert!(!css_hooks(rig));
        // None of these rigs needs a timer: the kernel modules they drive reach
        // their deferred work only through calls the rigs never await.
        assert_eq!(event_loop(rig), None);
        assert_eq!(optional_reads(rig), &[] as &[&str]);
        assert!(declared_missing(rig).is_empty());
        assert!(source_adjustment(rig).is_none());
        assert_eq!(entry_adaptation(rig, &source).as_ref(), source.as_str());
        // Only return-gate reads no repository file; statements reads the same
        // fixture it reads under Node, and enc-title audits the pinned save
        // module's own text. The fs surface is the reviewed named readFileSync
        // bridge (no default namespace, no directory listing, no cwd).
        assert_eq!(rig.reads.is_empty(), rig.name == "return-gate");
        assert!(!default_fs_namespace(rig));
        assert!(!cwd_context(rig));
        assert!(!cwd_required(rig));
        assert!(directory_rules(rig).is_empty());
        assert!(!assert_module(rig));
        assert!(!utf8_buffer(rig));
        // Only enc-title carries the reviewed optional-jsdom refusal: its
        // guarded `await import('jsdom')` must resolve at bundle time, and the
        // refusing stand-in sends its own try/catch down the same no-jsdom
        // branch the original rig takes under Node without the package.
        assert_eq!(jsdom_refusal(rig), rig.name == "enc-title");
        // Its printed skip note is the one reviewed byte-pinned exemption; any
        // other skip-like line still fails the run.
        assert_eq!(
            reviewed_skip_note(rig),
            if rig.name == "enc-title" {
                Some("— skipped: jsdom is not installed —")
            } else {
                None
            }
        );
        assert!(!strict_assertions(rig));
        assert!(named_counter_profile(rig).is_none());
        assert!(observed_helper(rig).is_none());
    }
}

#[test]
fn migration45_minimums_match_the_original_node_trace() {
    // statements 582, enc-title 2, return-gate 21.
    assert_eq!(
        migration45::MIGRATION45
            .iter()
            .map(|r| r.minimum)
            .sum::<usize>(),
        605
    );
}
