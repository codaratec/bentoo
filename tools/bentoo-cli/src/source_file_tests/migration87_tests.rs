// SPDX-License-Identifier: MIT
use super::*;

#[test]
fn migration87_admits_only_the_reviewed_timezone_rigs() {
    let names = all().map(|rig| rig.name).collect::<Vec<_>>();
    assert_eq!(
        names.len(),
        names
            .iter()
            .collect::<std::collections::BTreeSet<_>>()
            .len()
    );
    assert_eq!(
        migration87::MIGRATION87
            .iter()
            .map(|rig| rig.name)
            .collect::<Vec<_>>(),
        vec!["dash-dates", "spaces-rust-query"]
    );
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let [dates, query] = migration87::MIGRATION87 else {
        panic!("two reviewed timezone rigs");
    };
    for rig in [dates, query] {
        assert!(mutable_timezone(rig));
        assert!(!home_inspector(rig));
        assert!(!blobcache(rig));
        assert!(!fake_idb_factory(rig));
        assert!(!fake_idb_global(rig));
        assert!(!type_font_jsdom(rig));
        assert!(!offline_stat_missing(rig));
        assert!(!css_balance(rig));
        assert!(!slides_links_probe(rig));
        assert!(event_loop(rig).is_none());
        assert!(named_counter_profile(rig).is_none());
        assert!(counter_names(rig).is_none());
        assert!(ambient_keys(rig).is_empty());
        assert!(declared_missing(rig).is_empty());
        assert!(optional_reads(rig).is_empty());
        assert!(directory_rules(rig).is_empty());
        assert!(!cwd_context(rig));
        assert!(!temp_fs(rig));
        assert!(!byte_buffer(rig));
        assert_eq!(guarded_exit_branches(rig), None);
        assert!(!rig.terminal);
        assert!(rig.minimum > 1);
        assert_eq!(rig.extension, "ts");
        assert!(matches!(
            entry_adaptation(rig, &std::fs::read_to_string(root.join(super::super::entry_path(rig))).unwrap()),
            std::borrow::Cow::Borrowed(_)
        ));
        super::super::approval(
            &std::fs::read_to_string(root.join(super::super::entry_path(rig))).unwrap(),
            rig.pin,
        )
        .unwrap();
        for (path, pin) in rig.modules {
            super::super::approval(&std::fs::read_to_string(root.join(path)).unwrap(), pin).unwrap();
        }
    }
    assert!(css_hooks(dates));
    assert!(!ts_hooks(dates));
    assert!(!assert_module(dates));
    assert_eq!(dates.modules.len(), 51);
    assert!(!css_hooks(query));
    assert!(ts_hooks(query));
    assert!(assert_module(query));
    assert!(strict_assert_counter(query));
    assert!(!strict_assert_counter(dates));
    assert_eq!(query.modules.len(), 24);
    let wrong_pin = Rig {
        name: "dash-dates",
        extension: "ts",
        pin: "0000000000000000000000000000000000000000000000000000000000000000",
        terminal: false,
        minimum: dates.minimum,
        reads: &[],
        modules: &[],
    };
    assert!(!mutable_timezone(&wrong_pin));
    let worker = include_str!("../script_tests/worker.js");
    assert!(worker.contains("__bentooMutableTimezone"));
    assert!(worker.contains("class TimezoneDate extends NativeDate"));
}
