// SPDX-License-Identifier: MIT
use super::*;
#[test]
fn migration10_nine_host_approval_tuples_remain_frozen() {
    let original = [
        (
            "webext-update",
            "ts",
            "3e3cb48ca508b1cb0fb81d12f5e8e122aade47d1701977ad04be45b15d5548a5",
            false,
            34,
        ),
        (
            "webext-route",
            "ts",
            "23ae559adbbfa4f3d5fa731aee0f7ce293247c79c3356810311c789b6fc9072e",
            false,
            14,
        ),
        (
            "storage",
            "ts",
            "d487420120025fba859d63cfecb5c386d6f27bbe358d6a109b0dc9fa57a1d18d",
            false,
            21,
        ),
        (
            "ui-toggle",
            "ts",
            "8ca08d6f01a0dc8964be3ce70183ed774d83654c087db45c3622ad2f7858aa12",
            true,
            61,
        ),
        (
            "ui-dialog",
            "ts",
            "2d257e7594188fed667ea6d9609447af2149d5fef3045a6c7cb447dfae73dd95",
            true,
            66,
        ),
        (
            "ui-menu",
            "ts",
            "a5e87a7d1d86739cb48214210ac138e276dccde0360b4caaeeb3d0190a9f7540",
            true,
            118,
        ),
        (
            "slides-schema",
            "ts",
            "fcecb093e23c404033efe5d929db7a4170e7b76b6d8a42bd947996b44c69389f",
            true,
            50,
        ),
        (
            "export-secrets",
            "ts",
            "8787d9f51b8d79a04c6f9c7fd2c58c8486e583e8b4665583470496ce0fd548f9",
            false,
            104,
        ),
        (
            "webauthn",
            "ts",
            "163dc8aa75d00c54756c7b601610cfbb7787f8fecf5f8f31ba5c3ffd3a9375bf",
            true,
            366,
        ),
    ];
    assert_eq!(original.len(), 9);
    assert_eq!(original.iter().map(|row| row.4).sum::<usize>(), 834);
    for (name, ext, pin, terminal, minimum) in original {
        let actual = all()
            .find(|rig| rig.name == name)
            .expect("old host source rig removed");
        assert_eq!(
            (
                actual.extension,
                actual.pin,
                actual.terminal,
                actual.minimum
            ),
            (ext, pin, terminal, minimum),
            "{name}"
        );
    }
}
#[test]
fn additional_source_suites_have_unique_names_and_do_not_shadow_old_approvals() {
    let mut names = std::collections::BTreeSet::new();
    for rig in all() {
        assert!(
            names.insert(rig.name),
            "duplicate original suite {}",
            rig.name
        );
    }
    for rig in migration11::MIGRATION11 {
        assert!(!RIGS
            .iter()
            .chain(extra::EXTRA)
            .chain(host::HOST)
            .any(|old| old.name == rig.name));
        assert!(ambient_keys(rig).is_empty());
    }
    assert_eq!(migration11::MIGRATION11.len(), 4);
    assert_eq!(
        migration11::MIGRATION11
            .iter()
            .map(|rig| rig.minimum)
            .sum::<usize>(),
        92
    );
    for (name, minimum, observed) in [
        ("spaces-reading", 43, false),
        ("slides-autolink", 18, true),
        ("slides-backslash", 23, true),
        ("slides-paste-spaces", 8, true),
    ] {
        let rig = migration11::MIGRATION11
            .iter()
            .find(|rig| rig.name == name)
            .unwrap();
        assert_eq!(
            rig.minimum, minimum,
            "unfrozen original assertion count for {name}"
        );
        assert_eq!(observed_helper(rig).is_some(), observed);
        assert_eq!(rig.terminal, observed);
    }
}

#[test]
fn observed_helper_audits_are_explicit_complete_and_final() {
    use serde_json::json;
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let snapshot =
        super::super::Snapshot::capture(&root, ["kernel/src/storage.ts".to_string()]).unwrap();
    let contract = super::super::ReadContract {
        required: &[],
        allowed: &[],
        missing: &[],
        missing_directories: &[],
        rules: &[],
        context: None,
        context_required: false,
        observed_helper: Some(crate::script_tests::ObservedHelper::Ok),
        temp_fs: false,
        stat_missing: false,
    };
    let good = json!({"results":[{"checks":3}],"fileAudits":[{"kind":"source-file-audit","op":"helper-consumed","path":"@observed/ok","helper":"ok","count":0,"seq":1},{"kind":"source-file-audit","op":"helper-finalized","path":"@observed/ok","helper":"ok","count":3,"seq":2}]});
    super::super::validate_audits_for(&good, &snapshot, &contract).unwrap();
    let mut bad = vec![json!({"results":[{"checks":3}],"fileAudits":[]})];
    for index in 0..2 {
        let mut value = good.clone();
        value["fileAudits"].as_array_mut().unwrap().remove(index);
        bad.push(value);
    }
    for (field, value) in [
        ("count", json!(4)),
        ("count", json!(0)),
        ("seq", json!(1)),
        ("helper", json!("other")),
        ("capability", json!("forged")),
    ] {
        let mut changed = good.clone();
        changed["fileAudits"][1][field] = value;
        bad.push(changed);
    }
    let mut repeated = good.clone();
    let item = repeated["fileAudits"][1].clone();
    repeated["fileAudits"].as_array_mut().unwrap().push(item);
    bad.push(repeated);
    for value in bad {
        assert!(
            super::super::validate_audits_for(&value, &snapshot, &contract).is_err(),
            "{value}"
        );
    }
    let old = super::super::ReadContract {
        observed_helper: None,
        ..contract
    };
    assert!(super::super::validate_audits_for(&good, &snapshot, &old).is_err());
    for rig in all().filter(|rig| {
        !matches!(
            rig.name,
            "slides-autolink" | "slides-backslash" | "slides-paste-spaces"
        )
    }) {
        assert!(observed_helper(rig).is_none());
    }
}
