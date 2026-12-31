// SPDX-License-Identifier: MIT
use super::*;
use sha2::{Digest, Sha256};

#[test]
fn migration69_admits_only_the_two_reviewed_rigs() {
    let names = all().map(|rig| rig.name).collect::<Vec<_>>();
    assert_eq!(names.len(), 309);
    assert_eq!(
        migration69::MIGRATION69
            .iter()
            .map(|rig| rig.name)
            .collect::<Vec<_>>(),
        vec!["autosave", "store-backstop"]
    );
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for rig in migration69::MIGRATION69 {
        assert!(rig.reads.is_empty());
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
        assert!(fake_idb_global(rig));
        assert!(!type_i18n_catalogs(rig));
        assert!(!argv_freeze(rig));
        assert!(named_counter_profile(rig).is_none());
        assert_eq!(counter_names(rig), None);
        assert_eq!(counter_contract(rig), "checks/failures");
        assert!(directory_rules(rig).is_empty());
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
            "autosave" => {
                assert_eq!(rig.extension, "ts");
                assert_eq!(rig.minimum, 25);
                assert!(!rig.terminal);
                assert_eq!(rig.modules.len(), 10);
            }
            "store-backstop" => {
                assert_eq!(rig.extension, "ts");
                assert_eq!(rig.minimum, 30);
                assert!(rig.terminal);
                assert_eq!(rig.modules.len(), 10);
            }
            other => panic!("unreviewed migration69 rig {other}"),
        }
    }
}

#[test]
fn migration69_capabilities_are_exact_pin_only() {
    assert_eq!(
        all()
            .filter(|rig| fake_idb_global(rig))
            .map(|rig| (rig.name, rig.pin))
            .collect::<Vec<_>>(),
        vec![
            (
                "autosave",
                "66ee8f2c56c04395d2d9538ba32381e77a38cd8e6c411556c56494c91b61dc26"
            ),
            (
                "store-backstop",
                "e6d1cf8ff04f8fa78cadd6e1dff575cf87393792968692c5775403ee6e46438a"
            ),
        ]
    );
}

#[test]
fn migration69_adapted_bodies_keep_their_reviewed_pins() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for (name, adapted_sha) in [
        (
            "autosave",
            "f036f7f124d6f91c956369f8d38357668a9a28addff5a0a5227c64990b1faa68",
        ),
        (
            "store-backstop",
            "36fa688a47626f1ce1b852182e970624767b1e33225f6d1a36cd933602a6ddb5",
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
