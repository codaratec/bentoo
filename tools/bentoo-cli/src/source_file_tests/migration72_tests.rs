// SPDX-License-Identifier: MIT
use super::*;

#[test]
fn migration72_admits_only_the_publish_deletion_gate_rig() {
    let names = all().map(|rig| rig.name).collect::<Vec<_>>();
    assert_eq!(names.len(), 326);
    assert_eq!(
        migration72::MIGRATION72
            .iter()
            .map(|rig| rig.name)
            .collect::<Vec<_>>(),
        vec!["publish-gate"]
    );
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for rig in migration72::MIGRATION72 {
        assert!(!css_hooks(rig));
        assert!(!ts_hooks(rig));
        assert!(!ts_hooks_double(rig));
        assert!(ambient_keys(rig).is_empty());
        assert_eq!(event_loop(rig), None);
        assert!(source_adjustment(rig).is_none());
        assert!(!binary_fs(rig));
        assert!(!byte_buffer(rig));
        assert!(!assert_module(rig));
        assert!(!fake_idb_helper(rig));
        assert!(!fake_idb_global(rig));
        assert!(!type_i18n_catalogs(rig));
        assert!(!argv_freeze(rig));
        assert!(named_counter_profile(rig).is_none());
        assert_eq!(counter_names(rig), None);
        assert_eq!(counter_contract(rig), "checks/failures");
        assert!(optional_reads(rig).is_empty());
        assert!(declared_missing(rig).is_empty());
        assert!(declared_missing_directories(rig).is_empty());
        assert!(directory_rules(rig).is_empty());
        assert!(!cwd_context(rig));
        assert!(!cwd_required(rig));
        // The bounded virtual temp filesystem is admitted for this rig alone.
        assert!(temp_fs(rig));
        let source = std::fs::read_to_string(root.join(super::super::entry_path(rig))).unwrap();
        super::super::approval(&source, rig.pin).unwrap();
        // The reviewed adaptation (the one pid-name fix) is verified inside;
        // this rig is never a borrowed-source pass-through.
        assert!(matches!(
            entry_adaptation(rig, &source),
            std::borrow::Cow::Owned(_)
        ));
        match rig.name {
            "publish-gate" => {
                assert_eq!(rig.extension, "mjs");
                assert!(!rig.terminal);
                assert!(rig.minimum > 1);
                assert!(rig.reads.is_empty());
                assert_eq!(rig.modules.len(), 1);
            }
            other => panic!("unreviewed migration72 rig {other}"),
        }
    }
}

#[test]
fn migration72_temp_capability_is_exact_pin_only() {
    let pin = "42d7c9612ed908070b54c31ded28dd4662e15ab22652d6c6ccea15714a1901f4";
    let publish_gate = all()
        .find(|rig| rig.name == "publish-gate")
        .expect("publish-gate registered");
    assert_eq!(publish_gate.pin, pin);
    assert!(temp_fs(publish_gate));
    // The virtual temp filesystem serves exactly two reviewed rigs: this one
    // and the People tiers mutant rig (whose blob-module capability is
    // asserted by its own migration73 tests).
    assert_eq!(
        all()
            .filter(|rig| temp_fs(rig))
            .map(|rig| rig.name)
            .collect::<Vec<_>>(),
        vec!["publish-gate", "slides-people-tiers", "disk-change"]
    );
}
