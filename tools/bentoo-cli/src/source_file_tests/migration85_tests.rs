// SPDX-License-Identifier: MIT
use super::*;

#[test]
fn migration85_admits_only_the_blobcache_rig() {
    let names = all().map(|rig| rig.name).collect::<Vec<_>>();
    assert_eq!(
        names.len(),
        names
            .iter()
            .collect::<std::collections::BTreeSet<_>>()
            .len()
    );
    assert_eq!(
        migration85::MIGRATION85
            .iter()
            .map(|rig| rig.name)
            .collect::<Vec<_>>(),
        vec!["blobcache"]
    );
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for rig in migration85::MIGRATION85 {
        assert!(!css_hooks(rig));
        assert!(!ts_hooks(rig));
        assert!(!ts_hooks_double(rig));
        assert!(!type_font_jsdom(rig));
        assert!(!offline_stat_missing(rig));
        assert!(!css_balance(rig));
        assert!(!slides_links_probe(rig));
        assert!(blobcache(rig));
        assert!(fake_idb_helper(rig));
        assert!(fake_idb_factory(rig));
        assert!(!fake_idb_global(rig));
        assert_eq!(event_loop(rig), Some(60_000));
        assert_eq!(counter_names(rig), None);
        assert!(named_counter_profile(rig).is_none());
        assert_eq!(counter_contract(rig), "checks/failures");
        assert!(ambient_keys(rig).is_empty());
        assert!(declared_missing(rig).is_empty());
        assert!(optional_reads(rig).is_empty());
        assert!(directory_rules(rig).is_empty());
        assert!(!cwd_context(rig));
        assert!(!temp_fs(rig));
        assert!(!binary_fs(rig));
        assert!(!byte_buffer(rig));
        assert!(!assert_module(rig));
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
        assert_eq!(rig.modules.len(), 3);
        assert!(matches!(
            entry_adaptation(rig, &source),
            std::borrow::Cow::Owned(_)
        ));
        let adjustment = source_adjustment(rig).unwrap();
        assert_eq!(adjustment["replaced_statements"], 5);
        assert_eq!(adjustment["kind"], "reviewed-fake-indexeddb-bridge-and-tab-copies");
        assert!(tab_query_copies(rig));
        let bridge = super::super::ts_hooks::fake_idb_module();
        assert!(bridge.contains("export function createRequire(parent)"));
        assert!(bridge.contains("name !== 'fake-indexeddb'"));
        assert!(!bridge.contains("export function register"));
        let worker = include_str!("../script_tests/worker.js");
        // A fresh profile resets the same in-memory shape from inside the
        // returned factory object, after every opener has been defined.
        assert!(worker.contains("  return {
    __reset() { databases.clear(); },
    open(name, version) {"));
        assert_eq!(worker.matches("__reset()").count(), 1);
    }
}
