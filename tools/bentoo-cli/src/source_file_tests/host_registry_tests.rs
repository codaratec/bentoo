// SPDX-License-Identifier: MIT
use super::*;

// Independent frozen pre-migration10 approvals at bbb22fcc. New admissions
// must never weaken, drop or replace any previous entry, counter or source pin.
#[test]
fn original_forty_five_approvals_are_preserved() {
    let originals = [
        (
            "slides-accent-contrast",
            "ts",
            "fcd188b0f75ee5ed77e127b1416f9e909f0d89d925a975bbe8f37d0fe18417ea",
            true,
            44,
        ),
        (
            "slides-edit-listeners",
            "ts",
            "17f99272a347aa2ad90aaf92d7fa77b88dfadbf2bfb8463d2855a053f8827b50",
            true,
            8,
        ),
        (
            "slides-pt-br",
            "mjs",
            "a9e52e9a896754bd5baa4dfb7e3b8936b7d99734ee687c27a958878895d9445b",
            true,
            29,
        ),
        (
            "slides-theme",
            "mjs",
            "9ad5cf222697db4199486807bc8f1475b0d7214c97e5768947bec31d978a3ff2",
            false,
            10,
        ),
        (
            "type-theme",
            "mjs",
            "3675b08064a4a7b7325f4e8066c016cfd145849565d55152992423a4a0e2a370",
            false,
            8,
        ),
        (
            "slides-inspector-math",
            "ts",
            "127234def0fbbf59a93123019964e305fd9ad3566ffaded7378e6e3891e2fdc7",
            true,
            53,
        ),
        (
            "slides-math-href",
            "ts",
            "c0a7900d09d3d96df48608b0eee2f91fa1ffe38663de165fd5cef609c417fd0a",
            true,
            12,
        ),
        (
            "code-palette",
            "ts",
            "8023592297bba2278df4db4874b9d159fbc788bc2e3c5dc70f159276102de461",
            true,
            19,
        ),
        (
            "slides-fields",
            "ts",
            "e10f7ccce0182e0cee4377686d17c6ac04294dbba25e48a18c104d3194fcd536",
            true,
            43,
        ),
        (
            "release-apps",
            "mjs",
            "a443b2454e1c6e8b25bec720691e5f78ddf5edffeb16adcdaa807b55120601d4",
            false,
            50,
        ),
        (
            "slides-bullets",
            "ts",
            "5f7a2adff9cc86b5bcd3baedccfade0e1adad9fd9ec2a7ffc2d51e46cded49ec",
            true,
            29,
        ),
        (
            "slides-assets",
            "ts",
            "b66b2026b7603a3ceee1c46e6c977fe50c764a54fbf95ad18c3e01a81520bca1",
            false,
            31,
        ),
        (
            "slides-pagination",
            "ts",
            "e46d47848750762d2d80b6d052a31f46a617d98c5bb54d2eb035fd9b384acc7b",
            true,
            21,
        ),
        (
            "slides-reveal-ui",
            "ts",
            "880cf23484679b22b9d6712355134cd2d2829bc43b8ee8f90a8cdc54ea03d354",
            true,
            33,
        ),
        (
            "slides-shrink",
            "ts",
            "23db9b8d3970097cb8cee6c587ef818dfdda3520f34c48743c27efb35bf2f492",
            true,
            34,
        ),
        (
            "slides-steps",
            "ts",
            "99ef189ec780a201ec248e768a6821d7bbab75edc2312f45bfac9c842169d317",
            true,
            30,
        ),
        (
            "slides-compress-deck",
            "ts",
            "b3df04e500587ce5387597ac96c9835db1598e2a474ee47248eb66ab7877684c",
            true,
            21,
        ),
        (
            "dash-select",
            "ts",
            "fd5c55c9428b0567a5bc02e10a825c9b1837319d0a08b89a1111c113082d84dc",
            false,
            220,
        ),
        (
            "type-inline",
            "ts",
            "7247a703a2e7a83dbb4d6c4a72e7e52b6a0f81ee6f623f14edc84d6b5e60c919",
            false,
            52,
        ),
        (
            "ui-panel",
            "ts",
            "2a1564417f61163c54a2e7b22569e2aba0d6e883fa8c3c7882e5f9e5e65ac477",
            true,
            86,
        ),
        (
            "dash-stopsharing",
            "ts",
            "3537676fc6bc514b025a96d622a9e66913ce9279308cafdaae3024a621694397",
            false,
            7,
        ),
        (
            "dash-theme",
            "ts",
            "3eebae89148ff52dac07f7e59dadb79e0d152d77db1ab3128a03b2ff6d3c72c9",
            false,
            79,
        ),
        (
            "dash-xsheet",
            "ts",
            "cd223f62626631cec2c37be43bd11349f05727f6582da79a384b16d76076ac88",
            false,
            33,
        ),
        (
            "maths-lite",
            "ts",
            "ada1863f294db1f661b89eb4006225cf1e4d6f87e2e4eef194c525dff63659c4",
            true,
            172,
        ),
        (
            "relay-protocol",
            "ts",
            "8c2b53a4ae403efbcbde21d787f3719a6f1fed0e44fb6987aa445e9aef1ff0c1",
            false,
            19,
        ),
        (
            "savepurpose",
            "ts",
            "e03210cfe3295491e2c545a2a7a570df732901db8702b411edba640611e76277",
            false,
            16,
        ),
        (
            "slides-agent-decks",
            "ts",
            "84fa6df21343ef7ee24823065d3a91d92aac2abd450442d7a5ed4cec65ce426f",
            true,
            48,
        ),
        (
            "slides-aspect-lock",
            "ts",
            "5ea626a607f813b59056e28d19c0b6aaaa04149c99f0d43446d566f7f003e21e",
            true,
            27,
        ),
        (
            "slides-code-font",
            "ts",
            "1b03645b772e834dc3fe80438a8be92c878d8ec5695cab4d742b8661dc18ae48",
            false,
            22,
        ),
        (
            "slides-compact",
            "ts",
            "9f798a7ad585481ff2927266a7f9d481cbe595230cc2d3f5ea504e3f54f451bc",
            true,
            68,
        ),
        (
            "slides-connectors",
            "ts",
            "01da4ac720ae9f924bc83c3cebd26b297d582e95cdb074eb5e0131acd077893a",
            true,
            90,
        ),
        (
            "slides-crop",
            "ts",
            "59705e6e953ee89d4f6798c6a79d342d838a87d01480fd2ff3ae1356bebfb115",
            true,
            32,
        ),
        (
            "slides-export-images",
            "ts",
            "e677613c85d041abfdf1bea13528c465e554fb325caee828944094acf5bc2fad",
            true,
            24,
        ),
        (
            "slides-fonts",
            "ts",
            "678cd59bfda19d5d71899eb35412abf2d08245459628b324d432a91f785bed77",
            true,
            25,
        ),
        (
            "slides-layers",
            "ts",
            "457507e87ef8e686126a6759161554dd6a82ad8ad6ee2de993c536b063bf0500",
            true,
            49,
        ),
        (
            "slides-restore-gate",
            "ts",
            "594331d8ca49e967f0508269a2119051964adea495b2762a043a247756ee6d68",
            true,
            25,
        ),
        (
            "slides-sync-notice",
            "ts",
            "9b2e0ebe18b42c694bad10456289cc220d98536bf3f63cc245c4cf5e337c7cd4",
            true,
            21,
        ),
        (
            "spaces-history",
            "ts",
            "aa5a111bf9194b4f4d7624104dacfa2d97a8b530db415eb8526c0141f437f6f7",
            false,
            99,
        ),
        (
            "spaces-restore",
            "ts",
            "9d8dd8aa3b2e8fbe9027423116659f781e7006115069a1be304537f62fd3c767",
            true,
            166,
        ),
        (
            "spaces-restore-gate",
            "ts",
            "f9875bc884e52af97f4c1becbede92c2645f6f600c596d7a2e272976790c77f1",
            true,
            60,
        ),
        (
            "type-autosave",
            "ts",
            "c4b279ddcf79481be5e6b656e0068c06c70f89f190dffdbeeb2e879573a45dd0",
            false,
            100,
        ),
        (
            "webext-background",
            "ts",
            "c62b0621b0d50b8fbe7fdb5b83e42548840335b24da0aea6f4100bbe5a3ae69b",
            false,
            83,
        ),
        (
            "webext-i18n",
            "ts",
            "12cde7d02e21e700b91917912dc11631a98d71d1a54f9a63e952c3b4ff574262",
            false,
            100,
        ),
        (
            "webext-place",
            "ts",
            "e6288c1be70bd0f227907f1c8bfcb450d59233ebffafa90c2399ffb64d36a77c",
            true,
            44,
        ),
        (
            "slides-compact-layouts",
            "ts",
            "ba80acfd4fdc08a0b8eb66e0e787b77bab09669db8ac25e8262f00363c56cc1c",
            true,
            54,
        ),
    ];
    assert_eq!(originals.len(), 45);
    for (name, extension, pin, terminal, minimum) in originals {
        let rig = all()
            .find(|rig| rig.name == name)
            .expect("old source rig was removed");
        assert_eq!(
            (rig.extension, rig.pin, rig.terminal, rig.minimum),
            (extension, pin, terminal, minimum),
            "{name}"
        );
    }
}

#[test]
fn only_the_reviewed_webauthn_fixture_override_is_declared() {
    for rig in all().take(69) {
        assert_eq!(
            ambient_keys(rig),
            if rig.name == "webauthn" {
                &["WEBAUTHN_FIXTURE"][..]
            } else {
                &[][..]
            },
            "{}",
            rig.name
        );
    }
}

#[test]
fn genuinely_empty_read_contracts_do_not_require_fake_reads_but_still_reject_missing_or_forged_evidence(
) {
    use serde_json::json;
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let snapshot =
        super::super::Snapshot::capture(&root, ["kernel/src/storage.ts".to_string()]).unwrap();
    let empty = super::super::ReadContract {
        required: &[],
        allowed: &[],
        missing: &[],
        missing_directories: &[],
        rules: &[],
        context: None,
        context_required: false,
        observed_helper: None,
        temp_fs: false,
        stat_missing: false,
    };
    super::super::validate_audits_for(&json!({"fileAudits":[]}), &snapshot, &empty).unwrap();
    for bad in [
        json!({}),
        json!({"fileAudits":null}),
        json!({"fileAudits":{}}),
        json!({"fileAudits":[{"op":"denied"}]}),
        json!({"fileAudits":[{"op":"read","path":"kernel/src/storage.ts","seq":1,"sha256":"forged","bytes":0}]}),
    ] {
        assert!(
            super::super::validate_audits_for(&bad, &snapshot, &empty).is_err(),
            "{bad}"
        );
    }
    let required = super::super::ReadContract {
        required: &["kernel/src/storage.ts"],
        allowed: &["kernel/src/storage.ts"],
        ..empty
    };
    assert!(
        super::super::validate_audits_for(&json!({"fileAudits":[]}), &snapshot, &required).is_err()
    );
    for name in ["webext-update", "webext-route", "storage"] {
        let rig = all().find(|rig| rig.name == name).unwrap();
        assert!(rig.reads.is_empty() && !rig.modules.is_empty());
        assert!(
            declared_missing(rig).is_empty()
                && optional_reads(rig).is_empty()
                && directory_rules(rig).is_empty()
        );
        assert!(!cwd_context(rig));
    }
}
