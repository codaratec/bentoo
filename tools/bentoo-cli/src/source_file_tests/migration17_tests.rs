// SPDX-License-Identifier: MIT
use super::*;
use std::{collections::BTreeSet, fmt::Write as _};

#[test]
fn previous_seventy_six_full_approvals_order_and_counts_remain_exact() {
    let previous = all().take(76).collect::<Vec<_>>();
    assert_eq!(previous.len(), 76);
    assert_eq!(previous.iter().map(|rig| rig.minimum).sum::<usize>(), 5754);
    let mut tuples = String::new();
    for rig in previous {
        writeln!(
            tuples,
            "{}\n{}\n{}\n{}\n{}",
            rig.name, rig.extension, rig.pin, rig.terminal, rig.minimum
        )
        .unwrap();
        for read in rig.reads {
            writeln!(tuples, "read:{read}").unwrap();
        }
        for (path, pin) in rig.modules {
            writeln!(tuples, "module:{path}:{pin}").unwrap();
        }
        writeln!(tuples, "--").unwrap();
    }
    assert_eq!(
        super::super::hash(tuples),
        "495b058ac9e312951d73fc63c441e534a94562afc817576d61180f6df344bb20"
    );
}
#[test]
fn migration17_retains_complete_source_graphs_and_all_actual_fixture_reads() {
    let all_names = all().take(79).map(|rig| rig.name).collect::<Vec<_>>();
    assert_eq!(all_names.len(), 79);
    assert_eq!(
        all_names.len(),
        all_names.iter().collect::<BTreeSet<_>>().len()
    );
    assert_eq!(
        migration17::MIGRATION17
            .iter()
            .map(|rig| rig.name)
            .collect::<Vec<_>>(),
        ["webext-release", "webext-serve", "devices"]
    );
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for rig in migration17::MIGRATION17 {
        assert!(rig.minimum > 1);
        assert_eq!(
            rig.minimum,
            match rig.name {
                "webext-release" => 43,
                "webext-serve" => 69,
                "devices" => 430,
                _ => unreachable!(),
            }
        );
        let source = std::fs::read_to_string(root.join(super::super::entry_path(rig))).unwrap();
        super::super::approval(&source, rig.pin).unwrap();
        for (path, pin) in rig.modules {
            super::super::approval(&std::fs::read_to_string(root.join(path)).unwrap(), pin)
                .unwrap();
        }
        for path in rig.reads {
            std::fs::read_to_string(root.join(path)).unwrap();
        }
        assert!(!cwd_context(rig));
        assert!(!utf8_buffer(rig));
        assert!(!default_fs_namespace(rig));
        assert!(!css_hooks(rig));
        assert!(observed_helper(rig).is_none());
        assert!(named_counter_profile(rig).is_none());
        assert!(!strict_assertions(rig));
        assert!(source_adjustment(rig).is_none());
        assert!(directory_rules(rig).is_empty());
        assert!(optional_reads(rig).is_empty());
        assert!(declared_missing(rig).is_empty());
        assert_eq!(counter_contract(rig), "checks/failures");
        let (modules, reads, terminal, ambient) = match rig.name {
            "webext-release" => (7, 2, false, &[][..]),
            "webext-serve" => (6, 142, true, &[][..]),
            "devices" => (8, 1, true, &["DEVICE_FIXTURE"][..]),
            _ => unreachable!(),
        };
        assert_eq!(rig.modules.len(), modules);
        assert_eq!(rig.reads.len(), reads);
        assert_eq!(rig.terminal, terminal);
        assert_eq!(ambient_keys(rig), ambient);
    }
    let served = migration17::MIGRATION17
        .iter()
        .find(|rig| rig.name == "webext-serve")
        .unwrap();
    let fixture: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(root.join("home/fixtures/gate1/expected.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(fixture["served"].as_array().unwrap().len(), 135);
    for row in fixture["served"].as_array().unwrap() {
        let path = format!("home/fixtures/gate1/{}", row["case"].as_str().unwrap());
        assert!(
            served.reads.contains(&path.as_str()),
            "missing complete corpus member: {path}"
        );
    }
}
