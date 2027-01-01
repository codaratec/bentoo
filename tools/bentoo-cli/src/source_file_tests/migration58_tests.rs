// SPDX-License-Identifier: MIT
use super::*;

#[test]
fn migration58_admits_only_the_reviewed_form_box_and_formula_rigs() {
    let names = all().map(|rig| rig.name).collect::<Vec<_>>();
    assert_eq!(names.len(), 326);
    assert_eq!(
        migration58::MIGRATION58
            .iter()
            .map(|rig| rig.name)
            .collect::<Vec<_>>(),
        vec!["form-box", "dash-rust-formula"]
    );
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for rig in migration58::MIGRATION58 {
        assert_eq!(rig.reads, &[] as &[&str]);
        assert_eq!(ambient_keys(rig), &[] as &[&str]);
        assert!(declared_missing(rig).is_empty());
        let source = std::fs::read_to_string(root.join(super::super::entry_path(rig))).unwrap();
        super::super::approval(&source, rig.pin).unwrap();
        for (path, pin) in rig.modules {
            super::super::approval(&std::fs::read_to_string(root.join(path)).unwrap(), pin)
                .unwrap();
        }
    }
    assert!(assert_module(&migration58::MIGRATION58[0]) == false);
    assert!(assert_module(&migration58::MIGRATION58[1]));
    assert!(formbox_hash(&migration58::MIGRATION58[0]));
    assert!(guarded_browser_branch(&migration58::MIGRATION58[1]));
    assert!(!grants_buffer(&migration58::MIGRATION58[0]));
    assert!(!byte_buffer(&migration58::MIGRATION58[0]));
    assert!(byte_buffer(&migration58::MIGRATION58[1]));
    assert!(combined_buffer_assert(&migration58::MIGRATION58[1]));
    assert_eq!(
        counter_contract(&migration58::MIGRATION58[0]),
        "checks/failures"
    );
    assert_eq!(
        counter_contract(&migration58::MIGRATION58[1]),
        "checks/failures"
    );
}

#[test]
fn migration58_capabilities_are_exact_pin_only() {
    assert_eq!(
        all()
            .filter(|rig| formbox_hash(rig))
            .map(|rig| rig.name)
            .collect::<Vec<_>>(),
        vec!["form-box"]
    );
    assert_eq!(
        all()
            .filter(|rig| guarded_browser_branch(rig))
            .map(|rig| rig.name)
            .collect::<Vec<_>>(),
        vec!["dash-rust-formula"]
    );
}
