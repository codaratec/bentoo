// SPDX-License-Identifier: MIT
use super::*;

#[test]
fn migration73_admits_only_the_people_tiers_mutant_rig() {
    let names = all().map(|rig| rig.name).collect::<Vec<_>>();
    assert_eq!(names.len(), 323);
    assert_eq!(
        migration73::MIGRATION73
            .iter()
            .map(|rig| rig.name)
            .collect::<Vec<_>>(),
        vec!["slides-people-tiers"]
    );
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for rig in migration73::MIGRATION73 {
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
        assert_eq!(counter_names(rig), None);
        // The rig counts only its module-level failures; the named profile
        // observes the pinned row and mutant exercise instead.
        assert_eq!(
            named_counter_profile(rig),
            Some(crate::script_tests::NamedSourceCounters::PeopleTiers)
        );
        assert_eq!(
            counter_contract(rig),
            "observed rows and mutants over failures"
        );
        assert!(optional_reads(rig).is_empty());
        assert!(declared_missing(rig).is_empty());
        assert!(declared_missing_directories(rig).is_empty());
        assert!(directory_rules(rig).is_empty());
        assert!(!cwd_context(rig));
        assert!(!cwd_required(rig));
        // The bounded virtual temp filesystem carries the mutant copies and
        // serves them as pre-transformed blob modules.
        assert!(temp_fs(rig));
        assert!(people_tiers(rig));
        assert!(audit_bytes_limit(rig) >= 4 * 1024 * 1024);
        let source = std::fs::read_to_string(root.join(super::super::entry_path(rig))).unwrap();
        super::super::approval(&source, rig.pin).unwrap();
        // The reviewed adaptation (the LF-normalized read and the conditional
        // failure exit) is verified inside; never a pass-through.
        assert!(matches!(
            entry_adaptation(rig, &source),
            std::borrow::Cow::Owned(_)
        ));
        match rig.name {
            "slides-people-tiers" => {
                assert_eq!(rig.extension, "ts");
                assert!(!rig.terminal);
                assert!(rig.minimum > 1);
                assert_eq!(rig.reads, ["slides/src/editor/vouchstate.ts"]);
                assert_eq!(rig.modules.len(), 2);
            }
            other => panic!("unreviewed migration73 rig {other}"),
        }
    }
}

#[test]
fn migration73_mutant_capability_is_exact_pin_only() {
    let pin = "ead3ff6f60d788ed10247206cab39ff4f1907bbc2a52753856f846de6a243ca9";
    assert_eq!(
        all()
            .filter(|rig| people_tiers(rig))
            .map(|rig| (rig.name, rig.pin))
            .collect::<Vec<_>>(),
        vec![("slides-people-tiers", pin)]
    );
    // The virtual temp filesystem serves both reviewed rigs.
    assert_eq!(
        all()
            .filter(|rig| temp_fs(rig))
            .map(|rig| rig.name)
            .collect::<Vec<_>>(),
        vec!["publish-gate", "slides-people-tiers", "disk-change"]
    );
}
