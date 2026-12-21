// SPDX-License-Identifier: MIT
use super::*;
use std::{collections::BTreeSet, fmt::Write as _};

/// The 39 unchanged Playwright rigs admitted to the reviewed stand-in, with
/// the number of built shells each opens from the channel's own table.
const ADMITTED: [(&str, usize); 29] = [
    ("dash-fields-browser", 1),
    ("slides-audience-gate-browser", 1),
    ("slides-code-fence-browser", 1),
    ("slides-color-popover-browser", 1),
    ("slides-fields-browser", 1),
    ("slides-finish-browser", 1),
    ("slides-frames-browser", 1),
    ("slides-inspector-fixes-browser", 1),
    ("slides-inspector-look-browser", 1),
    ("slides-inspector-scrub-browser", 1),
    ("slides-laser-release-browser", 1),
    ("slides-press-handoff-browser", 1),
    ("slides-recovery-off-browser", 1),
    ("slides-segmented-browser", 1),
    ("slides-shift-select-browser", 1),
    ("slides-table-radius-browser", 1),
    ("type-find-browser", 1),
    ("draw-rust-routing-browser", 1),
    ("slides-empty-fold-browser", 1),
    ("slides-figma-paint-browser", 1),
    ("slides-handles-browser", 1),
    ("slides-help-sheet-browser", 1),
    ("slides-hover-steady-browser", 1),
    ("slides-steady-chrome-browser", 1),
    ("slides-ux-canvas-browser", 1),
    ("slides-ux-craft-browser", 1),
    ("slides-ux-inspector-browser", 1),
    ("slides-ux-morph-browser", 1),
    ("type-boot-browser", 1),
];

#[test]
fn previous_two_hundred_fifty_four_approval_tuples_order_and_measured_assertions_remain_exact() {
    let old = all().take(254).collect::<Vec<_>>();
    assert_eq!(old.len(), 254);
    assert_eq!(
        old.iter().map(|rig| rig.minimum).sum::<usize>(),
        35109 + 941
    );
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
    assert_eq!(
        super::super::hash(tuples),
        "fa5057361838d8425ddbcce5a0c295da0b0cf396036f1a12bc5cf03ae7e80448"
    );
}

#[test]
fn the_stand_in_rigs_keep_their_sources_and_channel_profiles_exactly() {
    let names = all().map(|rig| rig.name).collect::<Vec<_>>();
    assert_eq!(names.len(), 291);
    assert_eq!(names.len(), names.iter().collect::<BTreeSet<_>>().len());
    assert_eq!(
        migration60::MIGRATION60
            .iter()
            .map(|rig| rig.name)
            .collect::<Vec<_>>(),
        ADMITTED.map(|(name, _)| name)
    );
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut on_channel = BTreeSet::new();
    for rig in all() {
        if let Some(profile) = browser(rig) {
            on_channel.insert(rig.name);
            assert_eq!(profile.deadline_ms, 600_000, "{}", rig.name);
            assert!(!profile.shells.is_empty(), "{}", rig.name);
            assert!(
                profile
                    .shells
                    .iter()
                    .all(|shell| root.join(shell).is_file()),
                "{}",
                rig.name
            );
            // The channel is exclusive: no worker capability rides with it.
            assert!(!strict_assertions(rig), "{}", rig.name);
            assert!(!utf8_buffer(rig), "{}", rig.name);
            assert!(!byte_buffer(rig), "{}", rig.name);
            assert!(!byte_compare(rig), "{}", rig.name);
            assert!(!byte_object(rig), "{}", rig.name);
            assert!(observed_helper(rig).is_none(), "{}", rig.name);
            assert!(named_counter_profile(rig).is_none(), "{}", rig.name);
            assert_eq!(event_loop(rig), None, "{}", rig.name);
        }
    }
    // Migration 61 adds eight more rigs to the same channel; only the 29
    // admitted here are checked against this table.
    assert_eq!(on_channel.len(), 37);
    for (name, _) in ADMITTED {
        assert!(on_channel.contains(name), "{}", name);
    }
    for (at, rig) in migration60::MIGRATION60.iter().enumerate() {
        let source = std::fs::read_to_string(root.join(super::super::entry_path(rig))).unwrap();
        super::super::approval(&source, rig.pin).unwrap();
        for (path, pin) in rig.modules {
            super::super::approval(&std::fs::read_to_string(root.join(path)).unwrap(), pin)
                .unwrap();
        }
        let profile = browser(rig).unwrap();
        assert_eq!(profile.shells.len(), ADMITTED[at].1, "{}", rig.name);
        // The measured floor belongs to the channel's world verdict, not to
        // the worker's checked counter; the driver still requires one check.
        assert_eq!(rig.minimum, 0, "{}", rig.name);
        assert!(source.contains("chromium.launch("), "{}", rig.name);
        assert!(
            source.contains("process.env.PLAYWRIGHT_MODULE || 'playwright'"),
            "{}",
            rig.name
        );
    }
}

#[test]
fn migration60_minimum_is_zero_for_every_channel_rig() {
    assert_eq!(
        migration60::MIGRATION60
            .iter()
            .map(|rig| rig.minimum)
            .sum::<usize>(),
        0
    );
}
