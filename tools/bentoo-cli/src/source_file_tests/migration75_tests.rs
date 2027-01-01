// SPDX-License-Identifier: MIT
use super::*;

#[test]
fn migration75_admits_only_the_type_font_rig() {
    let names = all().map(|rig| rig.name).collect::<Vec<_>>();
    assert_eq!(
        names.len(),
        names
            .iter()
            .collect::<std::collections::BTreeSet<_>>()
            .len()
    );
    assert_eq!(
        migration75::MIGRATION75
            .iter()
            .map(|rig| rig.name)
            .collect::<Vec<_>>(),
        vec!["type-font"]
    );
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for rig in migration75::MIGRATION75 {
        assert!(!css_hooks(rig));
        assert!(ts_hooks(rig));
        assert!(!ts_hooks_double(rig));
        assert!(type_font_jsdom(rig));
        assert_eq!(counter_names(rig), Some(("checks", "bad")));
        assert_eq!(counter_contract(rig), "checks/bad");
        assert!(ambient_keys(rig).is_empty());
        assert!(event_loop(rig).is_none());
        assert!(source_adjustment(rig).is_some());
        assert!(!binary_fs(rig));
        assert!(!byte_buffer(rig));
        assert!(!assert_module(rig));
        assert!(!fake_idb_helper(rig));
        assert!(!fake_idb_global(rig));
        assert!(!type_i18n_catalogs(rig));
        assert!(!argv_freeze(rig));
        assert!(optional_reads(rig).is_empty());
        assert!(declared_missing(rig).is_empty());
        assert!(declared_missing_directories(rig).is_empty());
        assert!(directory_rules(rig).is_empty());
        assert!(!cwd_context(rig));
        assert!(!cwd_required(rig));
        assert!(!temp_fs(rig));
        let source = std::fs::read_to_string(root.join(super::super::entry_path(rig))).unwrap();
        super::super::approval(&source, rig.pin).unwrap();
        assert_eq!(rig.extension, "ts");
        assert!(!rig.terminal);
        assert!(rig.minimum > 1);
        assert!(rig.reads.is_empty());
        assert_eq!(rig.modules.len(), 37);
        assert!(matches!(
            entry_adaptation(rig, &source),
            std::borrow::Cow::Owned(_)
        ));
    }
}
