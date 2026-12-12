// SPDX-License-Identifier: MIT
use super::*;
use std::{collections::BTreeSet, fmt::Write as _};
#[test]
fn all_previous_sixty_two_complete_approval_tuples_remain_exact() {
    let old = all().take(62).collect::<Vec<_>>();
    assert_eq!(old.len(), 62);
    assert_eq!(old.iter().map(|rig| rig.minimum).sum::<usize>(), 3412);
    // Bind every previous name, entry pin, counter, read and full runtime/CSS
    // pin in its approved order, independently of the new registry entries.
    let mut text = String::new();
    for rig in old {
        writeln!(
            text,
            "{}\n{}\n{}\n{}\n{}",
            rig.name, rig.extension, rig.pin, rig.terminal, rig.minimum
        )
        .unwrap();
        for read in rig.reads {
            writeln!(text, "read:{read}").unwrap();
        }
        for (path, pin) in rig.modules {
            writeln!(text, "module:{path}:{pin}").unwrap();
        }
        writeln!(text, "--").unwrap();
    }
    assert_eq!(
        super::super::hash(text),
        "68a580d5b14130ad2dbad50a1be8eb5f49aa7bf98c41d066585dfdd4ae7594ae"
    );
}
#[test]
fn new_original_office_contracts_are_unique_explicit_and_do_not_add_ambient_keys() {
    let names = all().map(|rig| rig.name).collect::<Vec<_>>();
    assert_eq!(
        names.len(),
        names.iter().copied().collect::<BTreeSet<_>>().len()
    );
    let expected = [
        ("dash-starter", false, true),
        ("dash-tocolumns", true, true),
        ("dash-pastespecial", true, true),
        ("dash-xlsx-carry", false, false),
        ("dash-condfmtui", false, true),
        ("dash-names", true, true),
        ("dash-surface", false, true),
    ];
    assert_eq!(migration13::MIGRATION13.len(), expected.len());
    for (rig, (name, terminal, css)) in migration13::MIGRATION13.iter().zip(expected) {
        assert_eq!(
            (rig.name, rig.terminal, css_hooks(rig)),
            (name, terminal, css)
        );
        assert_eq!(rig.extension, "ts");
        assert_eq!(rig.pin.len(), 64);
        assert!(rig.minimum > 1);
        assert!(ambient_keys(rig).is_empty());
        assert!(observed_helper(rig).is_none());
        assert!(!names[..62].contains(&rig.name));
        if terminal {
            let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
            let source = std::fs::read_to_string(root.join(super::super::entry_path(rig))).unwrap();
            assert_eq!(source.matches("process.exit(").count(), 1);
            assert!(source
                .trim_end()
                .ends_with("process.exit(failures ? 1 : 0)"));
        }
    }
}
#[test]
fn complete_native_office_counts_are_frozen_and_the_timer_rig_is_whole() {
    let actual = migration13::MIGRATION13
        .iter()
        .map(|rig| (rig.name, rig.minimum))
        .collect::<Vec<_>>();
    assert_eq!(
        actual,
        vec![
            ("dash-starter", 31),
            ("dash-tocolumns", 77),
            ("dash-pastespecial", 55),
            ("dash-xlsx-carry", 75),
            ("dash-condfmtui", 39),
            ("dash-names", 48),
            ("dash-surface", 60)
        ]
    );
    assert_eq!(actual.iter().map(|(_, count)| count).sum::<usize>(), 385);
    // The complete pre-migration14 prefix remains frozen as later entries grow.
    assert_eq!(all().take(69).count(), 69);
    assert_eq!(all().take(69).map(|rig| rig.minimum).sum::<usize>(), 3797);
    // Its complete original editor case calls Store.runEdit and the real timer.
    // No partial credit was taken before the whole port: it runs unchanged in
    // migration 20 with the Node event-loop profile, at its original count.
    let entryparse = all().find(|rig| rig.name == "dash-entryparse").unwrap();
    assert_eq!(entryparse.minimum, 156);
    assert_eq!(event_loop(entryparse), Some(15_000));
    assert!(super::super::native_invocation(&[
        "--test",
        "dash-entryparse"
    ]));
}
