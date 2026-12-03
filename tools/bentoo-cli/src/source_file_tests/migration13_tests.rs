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
        ("dash-entryparse", false, true),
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
