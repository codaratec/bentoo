// SPDX-License-Identifier: MIT
use super::*;
use std::{collections::BTreeSet, fmt::Write as _};

/// The one source-file rig admitted in migration 52, with the assertion count
/// printed under its original Node runtime (TZ=UTC).
const ADMITTED: [(&str, usize); 1] = [("anim-elements", 10)];

const EXPECTED_AMBIENT: &[&[&str]] = &[&[]];

#[test]
fn previous_two_hundred_twenty_nine_approval_tuples_order_and_measured_assertions_remain_exact() {
    let old = all().take(229).collect::<Vec<_>>();
    assert_eq!(old.len(), 229);
    assert_eq!(old.iter().map(|rig| rig.minimum).sum::<usize>(), 28258);
    let mut tuples = String::new();
    for rig in &old {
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
    // The parallel line pinned the 213 tuples before `anim-elements`. On the
    // united main, the eighteen that follow the shared 211 are the main line's
    // own migrations 43–50; they are named here so the hash below is checked,
    // not taken from a failing run.
    let names = old.iter().map(|rig| rig.name).collect::<Vec<_>>();
    assert_eq!(
        &names[211..],
        [
            "blobs",
            "spaces-undo",
            "origin-overrides",
            "ui-tooltip",
            "statements",
            "enc-title",
            "return-gate",
            "anim-inline",
            "audience-projection",
            "audience-embed",
            "file-handle",
            "webext-saveas",
            "roster",
            "mail-grants",
            "form-rust-runtime",
            "dash-spill",
            "dash-sync-inbound",
            "type-canon",
        ]
    );
    assert_eq!(
        super::super::hash(tuples),
        "de298394787172a78512ef3308907bbe66dc9968c500d89ecd417a00222df98c"
    );
}

#[test]
fn one_mathml_rig_keeps_its_complete_graph_and_reviewed_profiles() {
    let names = all().map(|rig| rig.name).collect::<Vec<_>>();
    assert_eq!(names.len(), 254);
    assert_eq!(names.len(), names.iter().collect::<BTreeSet<_>>().len());
    assert_eq!(
        migration52::MIGRATION52
            .iter()
            .map(|r| r.name)
            .collect::<Vec<_>>(),
        ADMITTED.map(|(name, _)| name)
    );
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for (rig, ambient) in migration52::MIGRATION52.iter().zip(EXPECTED_AMBIENT) {
        let source = std::fs::read_to_string(root.join(super::super::entry_path(rig))).unwrap();
        super::super::approval(&source, rig.pin).unwrap();
        for (path, pin) in rig.modules {
            super::super::approval(&std::fs::read_to_string(root.join(path)).unwrap(), pin)
                .unwrap();
        }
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
        assert_eq!(counter_contract(rig), "observed check/FAILS.length");
        assert!(!ts_hooks(rig));
        assert!(!css_hooks(rig));
        assert_eq!(event_loop(rig), Some(15_000));
        assert_eq!(optional_reads(rig), &[] as &[&str]);
        assert!(declared_missing(rig).is_empty());
        assert!(source_adjustment(rig).is_none());
        assert_eq!(entry_adaptation(rig, &source).as_ref(), source.as_str());
        assert!(!assert_module(rig));
        assert!(!utf8_buffer(rig));
        assert!(!byte_buffer(rig));
        assert!(!binary_fs(rig));
        assert!(binary_reads(rig).is_empty());
    }
}

#[test]
fn migration52_minimums_match_the_original_node_trace() {
    assert_eq!(
        migration52::MIGRATION52
            .iter()
            .map(|r| r.minimum)
            .sum::<usize>(),
        10
    );
}
