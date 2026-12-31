// SPDX-License-Identifier: MIT
use super::*;

#[test]
fn migration71_admits_only_the_apphash_fingerprint_rig() {
    let names = all().map(|rig| rig.name).collect::<Vec<_>>();
    assert_eq!(names.len(), 311);
    assert_eq!(
        migration71::MIGRATION71
            .iter()
            .map(|rig| rig.name)
            .collect::<Vec<_>>(),
        vec!["apphash"]
    );
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for rig in migration71::MIGRATION71 {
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
        // The CWD context is provided (the rig reads CWD-relative script
        // sources) but the rig never reads process.cwd() itself.
        assert!(cwd_context(rig));
        assert!(!cwd_required(rig));
        // The closed SHA-256 bridge is admitted for this rig alone, besides
        // form-box.
        assert!(apphash_hash(rig));
        let source = std::fs::read_to_string(root.join(super::super::entry_path(rig))).unwrap();
        super::super::approval(&source, rig.pin).unwrap();
        // The entry ends on the reviewed conditional failure exit and never
        // exits zero.
        assert!(source.trim_end().ends_with("if (failures) process.exit(1)"));
        assert_eq!(source.matches("process.exit(0)").count(), 0);
        assert!(matches!(
            entry_adaptation(rig, &source),
            std::borrow::Cow::Borrowed(_)
        ));
        match rig.name {
            "apphash" => {
                assert_eq!(rig.extension, "ts");
                assert!(!rig.terminal);
                assert!(rig.minimum > 1);
                assert_eq!(
                    rig.reads,
                    ["scripts/publish-site.mjs", "scripts/reseed-guestbook.mjs"]
                );
                assert_eq!(rig.modules.len(), 6);
            }
            other => panic!("unreviewed migration71 rig {other}"),
        }
    }
}

#[test]
fn migration71_closed_sha256_is_exact_pin_only() {
    let pin = "91864cdbfdf2e14d55e709b5ec2de2b26a67b5860cdc42d33ae571d99af06d23";
    assert_eq!(
        all()
            .filter(|rig| apphash_hash(rig))
            .map(|rig| (rig.name, rig.pin))
            .collect::<Vec<_>>(),
        vec![("apphash", pin)]
    );
    // form-box keeps its own gate; the two never overlap.
    assert!(all()
        .filter(|rig| formbox_hash(rig))
        .all(|rig| rig.name == "form-box"));
}
