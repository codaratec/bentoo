// SPDX-License-Identifier: MIT
use super::*;

#[test]
fn migration74_admits_only_the_disk_change_mutant_rig() {
    let names = all().map(|rig| rig.name).collect::<Vec<_>>();
    assert_eq!(names.len(), 328);
    assert_eq!(
        migration74::MIGRATION74
            .iter()
            .map(|rig| rig.name)
            .collect::<Vec<_>>(),
        vec!["disk-change"]
    );
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for rig in migration74::MIGRATION74 {
        assert!(!css_hooks(rig));
        assert!(!ts_hooks(rig));
        assert!(!ts_hooks_double(rig));
        assert!(ambient_keys(rig).is_empty());
        // The rig interleaves 5 ms settles and concurrent writes: the
        // reviewed Node event-loop profile is required.
        assert!(event_loop(rig).is_some());
        assert!(source_adjustment(rig).is_none());
        assert!(!binary_fs(rig));
        assert!(!byte_buffer(rig));
        assert!(!assert_module(rig));
        assert!(!fake_idb_helper(rig));
        assert!(!fake_idb_global(rig));
        assert!(!type_i18n_catalogs(rig));
        assert!(!argv_freeze(rig));
        assert_eq!(counter_names(rig), None);
        assert_eq!(
            named_counter_profile(rig),
            Some(crate::script_tests::NamedSourceCounters::DiskChange)
        );
        assert_eq!(
            counter_contract(rig),
            "observed suite tallies and mutants over failed"
        );
        assert!(optional_reads(rig).is_empty());
        assert!(declared_missing(rig).is_empty());
        assert!(declared_missing_directories(rig).is_empty());
        assert!(directory_rules(rig).is_empty());
        assert!(!cwd_context(rig));
        assert!(!cwd_required(rig));
        // The bounded virtual temp filesystem carries the mutant copies and
        // serves them (and their kernel dependency graph) as blob modules.
        assert!(temp_fs(rig));
        assert!(disk_change(rig));
        // The rig's fake handle stamps use Buffer.byteLength once.
        assert!(utf8_buffer(rig));
        assert!(audit_bytes_limit(rig) >= 4 * 1024 * 1024);
        let source = std::fs::read_to_string(root.join(super::super::entry_path(rig))).unwrap();
        super::super::approval(&source, rig.pin).unwrap();
        assert!(source.trim_end().ends_with(final_exit_suffix(rig)));
        assert_eq!(source.matches("process.exit(").count(), 1);
        assert!(matches!(
            entry_adaptation(rig, &source),
            std::borrow::Cow::Owned(_)
        ));
        match rig.name {
            "disk-change" => {
                assert_eq!(rig.extension, "ts");
                assert!(rig.terminal);
                assert!(rig.minimum > 1);
                assert_eq!(rig.reads, ["kernel/src/save.ts", "kernel/src/update.ts"]);
                assert_eq!(rig.modules.len(), 7);
            }
            other => panic!("unreviewed migration74 rig {other}"),
        }
    }
}

#[test]
fn migration74_mutant_capability_is_exact_pin_only() {
    let pin = "d1752951907fc1940c32d9a4a56ee194f96b27058af3c32030f89c4ce4e13ffd";
    assert_eq!(
        all()
            .filter(|rig| disk_change(rig))
            .map(|rig| (rig.name, rig.pin))
            .collect::<Vec<_>>(),
        vec![("disk-change", pin)]
    );
    // The virtual temp filesystem serves exactly three reviewed rigs.
    assert_eq!(
        all()
            .filter(|rig| temp_fs(rig))
            .map(|rig| rig.name)
            .collect::<Vec<_>>(),
        vec!["publish-gate", "slides-people-tiers", "disk-change"]
    );
}
