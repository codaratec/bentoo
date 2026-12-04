// SPDX-License-Identifier: MIT
use super::*;
use std::{collections::BTreeSet, fmt::Write as _};

#[test]
fn all_previous_seventy_one_whole_source_contracts_remain_byte_exact() {
    let previous = all().take(71).collect::<Vec<_>>();
    assert_eq!(previous.len(), 71);
    assert_eq!(previous.iter().map(|rig| rig.minimum).sum::<usize>(), 5541);
    let mut tuples = String::new();
    for rig in previous {
        assert!(named_counter_profile(rig).is_none());
        assert_eq!(counter_contract(rig), "checks/failures");
        writeln!(
            tuples,
            "{}\n{}\n{}\n{}\n{}",
            rig.name, rig.extension, rig.pin, rig.terminal, rig.minimum
        )
        .unwrap();
        for read in rig.reads {
            writeln!(tuples, "read:{read}").unwrap();
        }
        for (module, pin) in rig.modules {
            writeln!(tuples, "module:{module}:{pin}").unwrap();
        }
        writeln!(tuples, "--").unwrap();
    }
    assert_eq!(
        super::super::hash(tuples),
        "bab6a031a7f494606a27ad7f37d48675b373611b3f921a50522544b80e9477be"
    );
}

#[test]
fn migration15_has_only_two_pinned_counter_profiles_and_existing_capabilities() {
    let names = all().map(|rig| rig.name).collect::<Vec<_>>();
    assert_eq!(names.len(), names.iter().collect::<BTreeSet<_>>().len());
    assert_eq!(all().take(73).count(), 73);
    assert_eq!(all().take(73).map(|rig| rig.minimum).sum::<usize>(), 5654);
    assert_eq!(
        migration15::MIGRATION15
            .iter()
            .map(|rig| rig.name)
            .collect::<Vec<_>>(),
        ["type-chrome", "spaces-mentions"]
    );
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let token = "c".repeat(64);
    for rig in migration15::MIGRATION15 {
        assert_eq!(rig.extension, "ts");
        assert!(rig.minimum > 1);
        assert!(rig.reads.is_empty());
        assert!(ambient_keys(rig).is_empty());
        assert!(!cwd_context(rig));
        assert!(!default_fs_namespace(rig));
        assert!(!utf8_buffer(rig));
        assert!(!css_hooks(rig));
        assert!(observed_helper(rig).is_none());
        assert!(declared_missing(rig).is_empty());
        assert!(optional_reads(rig).is_empty());
        let source = std::fs::read_to_string(root.join(super::super::entry_path(rig))).unwrap();
        super::super::approval(&source, rig.pin).unwrap();
        let profile = named_counter_profile(rig).unwrap();
        let wrapped = crate::script_tests::source_entry_with_named_counters(
            &source,
            profile,
            rig.terminal.then_some(token.as_str()),
        )
        .unwrap();
        let body = source.split_once('\n').unwrap().1;
        assert_eq!(
            wrapped.matches(body).count(),
            1,
            "whole original body must remain intact"
        );
        if rig.name == "type-chrome" {
            assert!(!rig.terminal);
            assert!(rig.modules.is_empty());
            assert_eq!(counter_contract(rig), "checks/bad");
            assert!(wrapped.ends_with(";__bentooDone({checks:checks, failures:bad});\n"));
            let rules = directory_rules(rig);
            assert_eq!(rules.len(), 1);
            assert_eq!(rules[0].path, "type/src");
            assert!(!rules[0].recursive);
            assert_eq!(rules[0].extensions, ["ts"]);
        } else {
            assert!(rig.terminal);
            assert_eq!(rig.modules.len(), 13);
            assert!(directory_rules(rig).is_empty());
            assert_eq!(counter_contract(rig), "ran/failed");
            assert!(wrapped.contains("() => ({checks:ran, failures:failed})"));
            assert!(source.trim_end().ends_with(final_exit_suffix(rig)));
            // Real timing and all three sizes/200ms assertions stay in place.
            assert!(source.contains("for (const n of [100, 500, 1000])"));
            assert!(source.contains("ok(perPage < 200,"));
            assert_eq!(source.matches("performance.now()").count(), 6);
        }
        for (module, pin) in rig.modules {
            let content = std::fs::read_to_string(root.join(module)).unwrap();
            super::super::approval(&content, pin).unwrap();
        }
    }
}
