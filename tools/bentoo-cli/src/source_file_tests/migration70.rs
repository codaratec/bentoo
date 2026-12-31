// SPDX-License-Identifier: MIT
use super::*;

pub(super) const MIGRATION70: &[Rig] = &[Rig {
    name: "identity",
    extension: "ts",
    pin: "1bf8a82393f4dd63ed73cbf5ceac5a2fb4bd69096e4afa93ba5dd0bef0b933c5",
    terminal: true,
    minimum: 111,
    reads: &["docs/DECISIONS.md"],
    modules: &[
        (
            "kernel/src/identity.ts",
            "c2c2e8836e93066ff6a0ea5f016d8e97d99900cd1c76aa14f1af012c8560c4fd",
        ),
        (
            "kernel/src/devices.ts",
            "5fea33531f37d9e5ee43ea42b1333e03cc54e613e3f7d538edf9843233969ddb",
        ),
        (
            "kernel/src/roster.ts",
            "aebfa5b3400f6e8dfedbf94480e4eae6367d7ec89943ec0bef42ad681829e208",
        ),
        (
            "kernel/src/address.ts",
            "1f1e030bd1292ab6c2eaa9a76814a44914c401accfd86ff271e729a429b3f048",
        ),
        (
            "kernel/src/statements.ts",
            "224f29ec843cb88b80501d00cd52e0c6bb6c5068aee3284b6ea033d49361a6e1",
        ),
        (
            "kernel/src/webauthn.ts",
            "bee355c84c4ea48992fbbd49cfb1b69eb041e9cb5e05db8bd2752643761e4a62",
        ),
        (
            "kernel/src/display-table.ts",
            "9e8c47ac559274ce4d92534bf60695623351a3c83a11a3e3017a784afc9f28c5",
        ),
    ],
}];
