// SPDX-License-Identifier: MIT
use super::*;
use crate::script_tests::NamedSourceCounters;

const ADMITTED: [(&str, usize); 2] = [("dash-rust-pivot", 100), ("rust-apps", 1000)];

#[test]
fn migration56_admits_only_two_complete_original_rigs() {
    let names = all().map(|rig| rig.name).collect::<Vec<_>>();
    assert_eq!(names.len(), 318);
    assert_eq!(
        migration56::MIGRATION56
            .iter()
            .map(|rig| rig.name)
            .collect::<Vec<_>>(),
        ADMITTED.map(|(name, _)| name)
    );
    assert_eq!(
        migration56::MIGRATION56
            .iter()
            .map(|rig| rig.minimum)
            .sum::<usize>(),
        1100
    );
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for (rig, minimum) in migration56::MIGRATION56.iter().zip(ADMITTED) {
        let source = std::fs::read_to_string(root.join(super::super::entry_path(rig))).unwrap();
        super::super::approval(&source, rig.pin).unwrap();
        for (path, pin) in rig.modules {
            super::super::approval(&std::fs::read_to_string(root.join(path)).unwrap(), pin)
                .unwrap();
        }
        assert_eq!(rig.minimum, minimum.1);
        assert!(!rig.terminal);
        assert_eq!(ambient_keys(rig), &[] as &[&str]);
        assert!(declared_missing(rig).is_empty());
        assert!(source_adjustment(rig).is_none());
        assert_eq!(entry_adaptation(rig, &source).as_ref(), source.as_str());
        assert!(assert_module(rig));
        assert_eq!(
            named_counter_profile(rig).map(|p| match p {
                NamedSourceCounters::DashRustPivot => "dash-rust-pivot",
                NamedSourceCounters::RustApps => "rust-apps",
                _ => "other",
            }),
            Some(rig.name)
        );
        assert_eq!(counter_contract(rig), "observed node assertions");
        assert_eq!(event_loop(rig), None);
        assert!(!byte_buffer(rig));
        assert!(!binary_fs(rig));
    }
}

#[test]
fn css_resolve_declaration_and_ts_hook_are_exact_pin_only() {
    let pivot = migration56::MIGRATION56
        .iter()
        .find(|rig| rig.name == "dash-rust-pivot")
        .unwrap();
    let apps = migration56::MIGRATION56
        .iter()
        .find(|rig| rig.name == "rust-apps")
        .unwrap();
    assert_eq!(css_hooks(pivot), true);
    assert_eq!(ts_hooks(pivot), false);
    assert_eq!(resolve_css_hook(pivot), true);
    assert_eq!(css_hooks(apps), false);
    assert_eq!(ts_hooks(apps), true);
    assert_eq!(resolve_css_hook(apps), false);
    assert_eq!(
        all()
            .filter(|rig| resolve_css_hook(rig))
            .map(|rig| rig.name)
            .collect::<Vec<_>>(),
        vec!["dash-rust-pivot"]
    );
}
