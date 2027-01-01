// SPDX-License-Identifier: MIT
use super::*;

#[test]
fn migration88_admits_only_the_reviewed_extension_i18n_rig() {
    let names = all().map(|rig| rig.name).collect::<Vec<_>>();
    assert_eq!(
        names.len(),
        names
            .iter()
            .collect::<std::collections::BTreeSet<_>>()
            .len()
    );
    assert_eq!(
        migration88::MIGRATION88
            .iter()
            .map(|rig| rig.name)
            .collect::<Vec<_>>(),
        vec!["webext-i18n-runtime"]
    );
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let [rig] = migration88::MIGRATION88 else {
        panic!("one reviewed rig");
    };
    assert!(fetch_replaceable(rig));
    assert!(assert_only_completion(rig));
    assert!(assert_module(rig));
    assert!(!strict_assert_counter(rig));
    assert!(!mutable_timezone(rig));
    assert!(!css_hooks(rig));
    assert!(!ts_hooks(rig));
    assert!(event_loop(rig).is_none());
    assert!(named_counter_profile(rig).is_none());
    assert!(counter_names(rig).is_none());
    assert!(ambient_keys(rig).is_empty());
    assert!(declared_missing(rig).is_empty());
    assert!(optional_reads(rig).is_empty());
    assert!(!cwd_context(rig));
    assert!(!temp_fs(rig));
    assert!(!byte_buffer(rig));
    assert_eq!(guarded_exit_branches(rig), None);
    assert!(!rig.terminal);
    assert!(rig.minimum > 1);
    assert_eq!(rig.extension, "mjs");
    assert!(rig.modules.is_empty());
    assert_eq!(rig.reads.len(), 4);
    assert!(directory_rules(rig).is_empty());
    let source = std::fs::read_to_string(root.join(super::super::entry_path(rig))).unwrap();
    super::super::approval(&source, rig.pin).unwrap();
    assert!(matches!(
        entry_adaptation(rig, &source),
        std::borrow::Cow::Owned(_)
    ));
    let adjustment = source_adjustment(rig).unwrap();
    assert_eq!(adjustment["kind"], "reviewed-blob-module-import");
    assert_eq!(adjustment["replaced_statements"], 1);
    assert_eq!(
        adjustment["original_sha256"],
        "a5444ec07f793e2e60980e65f5e046d720e75587cf9b675a0a5188d5b6d60024"
    );
    assert_eq!(
        adjustment["adapted_sha256"],
        "ce6562ebd0e85e3e8d817f13f752918c0a0d9b29234cba0243c4f0aa6cd3a6eb"
    );
    let wrong_pin = Rig {
        name: "webext-i18n-runtime",
        extension: "mjs",
        pin: "0000000000000000000000000000000000000000000000000000000000000000",
        terminal: false,
        minimum: rig.minimum,
        reads: &[],
        modules: &[],
    };
    assert!(!fetch_replaceable(&wrong_pin));
    assert!(!assert_only_completion(&wrong_pin));
    assert!(include_str!("../script_tests/worker.js").contains("__bentooFetchReplaceable"));
}
