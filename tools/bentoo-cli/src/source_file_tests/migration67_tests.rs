// SPDX-License-Identifier: MIT
use super::*;
use sha2::{Digest, Sha256};

#[test]
fn migration67_admits_only_the_two_reviewed_rigs() {
    let names = all().map(|rig| rig.name).collect::<Vec<_>>();
    assert_eq!(names.len(), 313);
    assert_eq!(
        migration67::MIGRATION67
            .iter()
            .map(|rig| rig.name)
            .collect::<Vec<_>>(),
        vec!["type-i18n", "i18n-coverage"]
    );
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for rig in migration67::MIGRATION67 {
        assert!(rig.reads.is_empty());
        assert!(!css_hooks(rig));
        assert!(!ts_hooks(rig));
        assert!(ambient_keys(rig).is_empty());
        assert_eq!(event_loop(rig), None);
        assert!(source_adjustment(rig).is_some());
        let source = std::fs::read_to_string(root.join(super::super::entry_path(rig))).unwrap();
        super::super::approval(&source, rig.pin).unwrap();
        for (path, pin) in rig.modules {
            super::super::approval(&std::fs::read_to_string(root.join(path)).unwrap(), pin)
                .unwrap();
        }
        // The reviewed adaptation is verified inside (both pins asserted);
        // these rigs are never borrowed-source pass-throughs.
        assert!(matches!(
            entry_adaptation(rig, &source),
            std::borrow::Cow::Owned(_)
        ));
        match rig.name {
            "type-i18n" => {
                assert_eq!(rig.extension, "ts");
                assert_eq!(rig.minimum, 77);
                assert!(!rig.terminal);
                assert!(rig.modules.is_empty());
                assert!(type_i18n_catalogs(rig));
                assert!(!argv_freeze(rig));
                assert!(named_counter_profile(rig).is_none());
                assert_eq!(counter_names(rig), None);
                assert_eq!(counter_contract(rig), "checks/failures");
                let rules = directory_rules(rig);
                assert_eq!(rules.len(), 1);
                assert_eq!(rules[0].path, "type/src");
                assert!(rules[0].recursive);
                assert_eq!(rules[0].extensions, &["ts"]);
            }
            "i18n-coverage" => {
                assert_eq!(rig.extension, "mjs");
                assert_eq!(rig.minimum, 30);
                assert!(!rig.terminal);
                assert_eq!(rig.modules.len(), 23);
                assert!(argv_freeze(rig));
                assert!(!type_i18n_catalogs(rig));
                assert!(matches!(
                    named_counter_profile(rig),
                    Some(crate::script_tests::NamedSourceCounters::I18nCoverage)
                ));
                assert_eq!(
                    counter_contract(rig),
                    "observed locale/pack coverage gates over failed"
                );
                let rules = directory_rules(rig);
                assert_eq!(rules.len(), 1);
                assert_eq!(rules[0].path, "slides/src/i18n/packs");
                assert!(!rules[0].recursive);
                assert_eq!(rules[0].extensions, &["ts"]);
            }
            other => panic!("unreviewed migration67 rig {other}"),
        }
    }
}

#[test]
fn migration67_capabilities_are_exact_pin_only() {
    assert_eq!(
        all()
            .filter(|rig| type_i18n_catalogs(rig))
            .map(|rig| (rig.name, rig.pin))
            .collect::<Vec<_>>(),
        vec![(
            "type-i18n",
            "0d70e1a4c5492968953e855f0155c4feacdea9ef493077fcf00550f72cc7918d"
        )]
    );
    assert_eq!(
        all()
            .filter(|rig| argv_freeze(rig))
            .map(|rig| (rig.name, rig.pin))
            .collect::<Vec<_>>(),
        vec![(
            "i18n-coverage",
            "5991b893b6cb54ebb15997e684e556af480ebd1b71058d302796463a4fc6e8e1"
        )]
    );
}

#[test]
fn migration67_adapted_bodies_keep_their_reviewed_pins() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for (name, adapted_sha) in [
        (
            "type-i18n",
            "1436a0bcc3742ed7c408bd6863848ac621aa8f5b280b7b76bd6b0bfc52037956",
        ),
        (
            "i18n-coverage",
            "19950eaa3bde05d9f4404aabf2cc795f9034be149f72db8835fbbc8e9382af7f",
        ),
    ] {
        let rig = all().find(|candidate| candidate.name == name).unwrap();
        let source = std::fs::read_to_string(root.join(super::super::entry_path(rig))).unwrap();
        let adapted = entry_adaptation(rig, &source).into_owned();
        assert_eq!(
            format!("{:x}", Sha256::digest(adapted.as_bytes())),
            adapted_sha
        );
    }
}
