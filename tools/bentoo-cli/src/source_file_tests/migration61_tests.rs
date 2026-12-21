// SPDX-License-Identifier: MIT
use super::*;
use std::{collections::BTreeSet, fmt::Write as _};

/// The 18 unchanged Playwright rigs admitted to the reviewed stand-in in
/// migration 61, with the number of built shells each opens.
const ADMITTED: [(&str, usize); 8] = [
    ("slides-components-browser", 1),
    ("slides-layer-groups-browser", 1),
    ("slides-booleans-browser", 1),
    ("slides-bullet-indent-browser", 1),
    ("slides-typed-list-browser", 1),
    ("slides-paint-browser", 1),
    ("slides-pick-layer-browser", 1),
    ("slides-topbar-stable-browser", 1),
];

#[test]
fn previous_two_hundred_eighty_three_approval_tuples_order_and_measured_assertions_remain_exact() {
    let old = all().take(283).collect::<Vec<_>>();
    assert_eq!(old.len(), 283);
    assert_eq!(old.iter().map(|rig| rig.minimum).sum::<usize>(), 36050);
    let mut tuples = String::new();
    for rig in &old {
        writeln!(
            tuples,
            "{}
{}
{}
{}
{}",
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
        "db6c4a69990b4c055f7cb73ec8de0ee19f968093e1f09d2d8d3ce31026112ca9"
    );
}

#[test]
fn the_migration61_rigs_keep_their_sources_and_channel_profiles_exactly() {
    let names = all().map(|rig| rig.name).collect::<Vec<_>>();
    assert_eq!(names.len(), 291);
    assert_eq!(names.len(), names.iter().collect::<BTreeSet<_>>().len());
    assert_eq!(
        migration61::MIGRATION61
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
    assert_eq!(on_channel.len(), 37);
    for (at, rig) in migration61::MIGRATION61.iter().enumerate() {
        let source = std::fs::read_to_string(root.join(super::super::entry_path(rig))).unwrap();
        super::super::approval(&source, rig.pin).unwrap();
        for (path, pin) in rig.modules {
            super::super::approval(&std::fs::read_to_string(root.join(path)).unwrap(), pin)
                .unwrap();
        }
        let profile = browser(rig).unwrap();
        assert_eq!(profile.shells.len(), ADMITTED[at].1, "{}", rig.name);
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
fn migration61_minimum_is_zero_for_every_channel_rig() {
    assert_eq!(
        migration61::MIGRATION61
            .iter()
            .map(|rig| rig.minimum)
            .sum::<usize>(),
        0
    );
}
