// SPDX-License-Identifier: MIT
//! Reviewed source-file rigs admitted in migration 57.
use super::*;

pub(super) const MIGRATION57: &[Rig] = &[Rig {
    name: "mail-grants",
    extension: "ts",
    pin: "ffe8585eacb33e7a713ca0e0e80182c86fc3ef79111cb1961722617ef7bd3c08",
    terminal: false,
    minimum: 90,
    reads: &[],
    modules: &[
        (
            "kernel/src/docfields.ts",
            "76cda4a200fd2b35305d7b4d0b4d31df6fb954c537768d5760794bc41cc53c69",
        ),
        (
            "kernel/src/runtime.ts",
            "1d0893a8dd49acf30db6270d9b0c68aa90b70b06986005da9dd6259d3148dbd2",
        ),
        (
            "mail/src/callayout.ts",
            "29bc80ea3b06e6de44f2fc8d9a0413a0a4d64b35fe627b452a7b39a5e2b5aa4d",
        ),
        (
            "mail/src/calstarter.ts",
            "3ba9fe5cc589c624bb2135927d63b31824ac8285a4a631ef5536d504e5117bdc",
        ),
        (
            "mail/src/grants.ts",
            "71fced14e25edf66950c50497a20c67a7d6ec3b80fb543514f18b50081375d4e",
        ),
        (
            "mail/src/ical.ts",
            "7c261efbd92a8bca4c14729b7d99181b006fc666509e0aab3a609694e95c016e",
        ),
        (
            "mail/src/mailstarter.ts",
            "915e105635af03de1afdd24534dcc4481e76748471b854a9894139f9cfe3b0c3",
        ),
        (
            "mail/src/mime-core.ts",
            "02b11f1d1e9b8999e9a9990c276e375f10f16aa17f3951af5a4ae701b004192b",
        ),
        (
            "mail/src/mime-reference.ts",
            "ced6f05c86571c6bae55aed01878c93cb88e923601adb3ac7a896d882f030441",
        ),
        (
            "mail/src/mime.ts",
            "b9c42f49c5f3ea60f1738fef7f928989f702a492523d04b59c21b715c3b48b77",
        ),
        (
            "mail/src/model.ts",
            "6a5108626e5081693f32ba4d6f237751abe5219d02ee08098bcea85c0fac0c3a",
        ),
        (
            "mail/src/outgoing.ts",
            "a3fce7d0064e4771b54f3bb736e8a6472910627f1947398e3af2029c630f2709",
        ),
        (
            "mail/src/runtime-bytes.generated.ts",
            "9a400f6bd2778aff282f2ac26ca5d42f2f9908ff777efd72452d4fc6c05a6946",
        ),
        (
            "mail/src/runtime.ts",
            "d24e34f6d23bf16014293830328137273af493086fdb90c31f7cc3a5c14c20e6",
        ),
        (
            "mail/src/starter.ts",
            "f5037697eabae42301397aeae14504e9338b1754d20a92260c7e4504d7c48b42",
        ),
    ],
}];
