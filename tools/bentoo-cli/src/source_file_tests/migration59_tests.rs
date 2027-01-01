// SPDX-License-Identifier: MIT
use super::*;

#[test]
fn migration59_admits_only_the_reviewed_doc_index_rig() {
    let names = all().map(|rig| rig.name).collect::<Vec<_>>();
    assert_eq!(names.len(), 325);
    assert_eq!(
        migration59::MIGRATION59
            .iter()
            .map(|rig| rig.name)
            .collect::<Vec<_>>(),
        vec!["doc-index"]
    );
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for rig in migration59::MIGRATION59 {
        assert!(!rig.terminal);
        assert_eq!(rig.minimum, 80);
        assert_eq!(rig.reads, &["home/fixtures/expected.json"]);
        assert_eq!(ambient_keys(rig), &[] as &[&str]);
        assert!(declared_missing(rig).is_empty());
        let source = std::fs::read_to_string(root.join(super::super::entry_path(rig))).unwrap();
        super::super::approval(&source, rig.pin).unwrap();
        for (path, pin) in rig.modules {
            super::super::approval(&std::fs::read_to_string(root.join(path)).unwrap(), pin)
                .unwrap();
        }
        assert!(docindex_hash(rig));
        assert!(!formbox_hash(rig));
        assert!(!assert_module(rig));
        assert!(named_counter_profile(rig)
            .is_some_and(|p| p == crate::script_tests::NamedSourceCounters::DocIndex));
        assert_eq!(counter_contract(rig), "observed 89 checks / failed");
        assert_eq!(
            directory_rules(rig)
                .iter()
                .map(|rule| (rule.path, rule.recursive, rule.extensions))
                .collect::<Vec<_>>(),
            vec![("home/fixtures/cases", false, &["html"][..])]
        );
        assert!(entry_adaptation(rig, &source)
            .trim_end()
            .ends_with("if (failed) process.exit(1)"));
        assert!(source_adjustment(rig).is_some());
    }
}

#[test]
fn migration59_capabilities_are_exact_pin_only() {
    assert_eq!(
        all()
            .filter(|rig| docindex_hash(rig))
            .map(|rig| rig.name)
            .collect::<Vec<_>>(),
        vec!["doc-index"]
    );
    assert_eq!(
        all()
            .filter(|rig| named_counter_profile(rig)
                == Some(crate::script_tests::NamedSourceCounters::DocIndex))
            .map(|rig| rig.name)
            .collect::<Vec<_>>(),
        vec!["doc-index"]
    );
}
