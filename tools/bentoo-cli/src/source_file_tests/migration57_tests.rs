// SPDX-License-Identifier: MIT
use super::*;

#[test]
fn migration57_admits_only_the_reviewed_mail_grants_custody_rig() {
    let names = all().map(|rig| rig.name).collect::<Vec<_>>();
    assert_eq!(names.len(), 324);
    assert_eq!(
        migration57::MIGRATION57
            .iter()
            .map(|rig| rig.name)
            .collect::<Vec<_>>(),
        vec!["mail-grants"]
    );
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let rig = &migration57::MIGRATION57[0];
    assert_eq!(rig.minimum, 90);
    assert!(!rig.terminal);
    assert_eq!(super::super::entry_path(rig), "scripts/test-mail-grants.ts");
    let source = std::fs::read_to_string(root.join(super::super::entry_path(rig))).unwrap();
    super::super::approval(&source, rig.pin).unwrap();
    for (path, pin) in rig.modules {
        super::super::approval(&std::fs::read_to_string(root.join(path)).unwrap(), pin).unwrap();
    }
    assert!(source
        .trim_end()
        .ends_with("if (failures) process.exit(1);"));
    assert_eq!(rig.reads, &[] as &[&str]);
    assert_eq!(ambient_keys(rig), &[] as &[&str]);
    assert!(declared_missing(rig).is_empty());
    assert_eq!(
        directory_rules(rig)
            .iter()
            .map(|rule| (rule.path, rule.recursive, rule.extensions))
            .collect::<Vec<_>>(),
        vec![("mail/src", false, &["ts"][..])]
    );
    assert!(source_adjustment(rig).is_none());
    assert!(assert_module(rig));
    assert!(grants_buffer(rig));
    assert!(!byte_buffer(rig));
    assert!(!css_hooks(rig));
    assert!(!ts_hooks(rig));
    assert_eq!(event_loop(rig), None);
    assert_eq!(counter_contract(rig), "checks/failures");
    assert!(named_counter_profile(rig).is_none());
}

#[test]
fn grants_buffer_declaration_is_exact_pin_only() {
    assert_eq!(
        all()
            .filter(|rig| grants_buffer(rig))
            .map(|rig| rig.name)
            .collect::<Vec<_>>(),
        vec!["mail-grants"]
    );
}
