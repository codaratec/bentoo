// SPDX-License-Identifier: MIT
use super::*;

#[test]
fn migration82_admits_only_the_spaces_rust_calc_rig() {
    let names = all().map(|rig| rig.name).collect::<Vec<_>>();
    assert_eq!(
        names.len(),
        names
            .iter()
            .collect::<std::collections::BTreeSet<_>>()
            .len()
    );
    assert_eq!(
        migration82::MIGRATION82.iter().map(|rig| rig.name).collect::<Vec<_>>(),
        vec!["spaces-rust-calc"]
    );
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for rig in migration82::MIGRATION82 {
        assert!(!css_hooks(rig));
        assert!(ts_hooks(rig));
        assert_eq!(ambient_keys(rig), &["TZ"]);
        assert!(!ts_hooks_double(rig));
        assert!(!type_font_jsdom(rig));
        assert!(!offline_stat_missing(rig));
        assert!(!css_balance(rig));
        assert!(!slides_links_probe(rig));
        assert!(!spaces_rust_runtime(rig));
        assert!(!talk_rust_text(rig));
        assert!(spaces_rust_calc(rig));
        assert_eq!(counter_names(rig), None);
        assert!(named_counter_profile(rig).is_some());
        assert_eq!(counter_contract(rig), "observed checks and node assertions");
        assert!(event_loop(rig).is_none());
        assert!(source_adjustment(rig).is_some());
        assert!(!binary_fs(rig));
        assert!(!byte_buffer(rig));
        assert!(assert_module(rig));
        assert!(assert_throws(rig));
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
        for (path, pin) in rig.modules {
            super::super::approval(&std::fs::read_to_string(root.join(path)).unwrap(), pin)
                .unwrap();
        }
        assert_eq!(rig.extension, "ts");
        assert!(!rig.terminal);
        assert!(rig.minimum > 1);
        assert!(rig.reads.is_empty());
        assert_eq!(rig.modules.len(), 7);
        assert!(matches!(
            entry_adaptation(rig, &source),
            std::borrow::Cow::Owned(_)
        ));
        let adjustment = source_adjustment(rig).unwrap();
        assert_eq!(adjustment["original_sha256"], rig.pin);
        assert_eq!(adjustment["replaced_statements"], 2);
    }
}
