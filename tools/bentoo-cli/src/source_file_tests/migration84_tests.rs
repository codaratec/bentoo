// SPDX-License-Identifier: MIT
use super::*;

#[test]
fn migration84_admits_only_the_spaces_agent_rig() {
    let names = all().map(|rig| rig.name).collect::<Vec<_>>();
    assert_eq!(
        names.len(),
        names
            .iter()
            .collect::<std::collections::BTreeSet<_>>()
            .len()
    );
    assert_eq!(
        migration84::MIGRATION84
            .iter()
            .map(|rig| rig.name)
            .collect::<Vec<_>>(),
        vec!["spaces-agent"]
    );
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for rig in migration84::MIGRATION84 {
        assert!(!css_hooks(rig));
        assert!(!ts_hooks(rig));
        assert!(!ts_hooks_double(rig));
        assert!(!type_font_jsdom(rig));
        assert!(!offline_stat_missing(rig));
        assert!(!css_balance(rig));
        assert!(!slides_links_probe(rig));
        assert!(spaces_agent(rig));
        assert_eq!(counter_names(rig), None);
        assert!(named_counter_profile(rig).is_none());
        assert_eq!(counter_contract(rig), "checks/failures");
        assert!(ambient_keys(rig).is_empty());
        assert!(event_loop(rig).is_none());
        assert!(declared_missing_directories(rig).is_empty());
        assert!(directory_rules(rig).is_empty());
        assert!(!cwd_context(rig));
        assert!(!cwd_required(rig));
        assert!(!temp_fs(rig));
        assert!(!binary_fs(rig));
        assert!(!byte_buffer(rig));
        assert!(!assert_module(rig));
        assert!(!assert_throws(rig));
        assert!(!fake_idb_helper(rig));
        assert!(!fake_idb_global(rig));
        assert!(!type_i18n_catalogs(rig));
        assert!(!argv_freeze(rig));
        assert!(optional_reads(rig).is_empty());
        assert!(declared_missing(rig).is_empty());
        let source = std::fs::read_to_string(root.join(super::super::entry_path(rig))).unwrap();
        super::super::approval(&source, rig.pin).unwrap();
        for (path, pin) in rig.modules {
            super::super::approval(&std::fs::read_to_string(root.join(path)).unwrap(), pin)
                .unwrap();
        }
        for path in rig.reads {
            let text = std::fs::read_to_string(root.join(path)).unwrap();
            assert_eq!(super::super::hash(text.replace("\r\n", "\n")).len(), 64);
        }
        assert_eq!(rig.extension, "ts");
        assert!(!rig.terminal);
        assert!(rig.minimum > 1);
        assert_eq!(rig.reads, &["spaces/src/main.ts", "spaces/src/editor.ts"]);
        assert_eq!(rig.modules.len(), 32);
        assert!(matches!(
            entry_adaptation(rig, &source),
            std::borrow::Cow::Owned(_)
        ));
        let adjustment = source_adjustment(rig).unwrap();
        assert_eq!(adjustment["replaced_statements"], 4);
        assert_eq!(
            adjustment["kind"],
            "reviewed-subprocess-timeout-probe-inlined"
        );
    }
}
