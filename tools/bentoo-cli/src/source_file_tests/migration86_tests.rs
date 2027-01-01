// SPDX-License-Identifier: MIT
use super::*;

#[test]
fn migration86_admits_only_the_home_inspector_rig() {
    let names = all().map(|rig| rig.name).collect::<Vec<_>>();
    assert_eq!(
        names.len(),
        names
            .iter()
            .collect::<std::collections::BTreeSet<_>>()
            .len()
    );
    assert_eq!(
        migration86::MIGRATION86
            .iter()
            .map(|rig| rig.name)
            .collect::<Vec<_>>(),
        vec!["home-inspector"]
    );
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let [rig] = migration86::MIGRATION86 else {
        panic!("one reviewed rig");
    };
    assert!(home_inspector(rig));
    assert!(!blobcache(rig));
    assert!(!css_hooks(rig));
    assert!(!ts_hooks(rig));
    assert!(!type_font_jsdom(rig));
    assert!(!offline_stat_missing(rig));
    assert!(!css_balance(rig));
    assert!(!slides_links_probe(rig));
    assert_eq!(event_loop(rig), Some(60_000));
    assert_eq!(counter_names(rig), Some(("pass", "fail")));
    assert_eq!(counter_contract(rig), "pass/fail");
    assert!(named_counter_profile(rig).is_none());
    assert!(ambient_keys(rig).is_empty());
    assert!(declared_missing(rig).is_empty());
    assert!(optional_reads(rig).is_empty());
    assert!(directory_rules(rig).is_empty());
    assert!(!cwd_context(rig));
    assert!(!temp_fs(rig));
    assert!(!byte_buffer(rig));
    assert!(!assert_module(rig));
    assert_eq!(guarded_exit_branches(rig), None);
    let source = std::fs::read_to_string(root.join(super::super::entry_path(rig))).unwrap();
    assert!(matches!(
        entry_adaptation(rig, &source),
        std::borrow::Cow::Owned(_)
    ));
    let adjustment = source_adjustment(rig).unwrap();
    assert_eq!(adjustment["replaced_statements"], 1);
    assert_eq!(adjustment["kind"], "reviewed-function-bridge");
    super::super::approval(&source, rig.pin).unwrap();
    for path in rig.reads {
        let text = std::fs::read_to_string(root.join(path)).unwrap();
        super::super::approval(
            &text,
            "30cf0ddd1f2a535de76ea6d04286010b80e327088e355e818968053c3fe664d2",
        )
        .unwrap();
    }
    assert!(rig.terminal);
    assert!(rig.minimum > 1);
    assert_eq!(rig.modules.len(), 0);
    assert_eq!(rig.extension, "mjs");
    assert_eq!(final_exit_suffix(rig), "process.exit(fail ? 1 : 0)");
}
