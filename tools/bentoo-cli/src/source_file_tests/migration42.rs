// SPDX-License-Identifier: MIT
//! Complete original sources reviewed in migration 42; never generated at build time.
//!
//! Every entry was derived from the unchanged rig with a developer-side trace under
//! its original Node runtime (exit status, printed assertion count, the repository
//! files it reads) and is re-measured by the native driver once registered.
//! These five mail rigs import `node:assert` (or `node:assert/strict`) as their
//! only Node-specific surface beyond `process.exit`; the admitted bridge is the
//! already-reviewed script-rig assertion shim behind a pinned default-import
//! alias, and every call site stays inside the rig's own try/catch comparison
//! helpers feeding its original `checks`/`failures` counters.
use super::Rig;
pub(super) const MIGRATION42: &[Rig] = &[
    // scripts/test-mail-callayout.ts
    Rig {
        name: "mail-callayout",
        extension: "ts",
        pin: "f855d6065ac5c35e2becc777199bf58b7d3b96d8ac4dacb6a728328b4affcabb",
        terminal: false,
        minimum: 140,
        reads: &[],
        modules: &[
            (
                "mail/src/cal-edit.ts",
                "aa758f4d694d8ead125362e04c249d1ed9418fc5e74590e23caa850304c395f0",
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
                "mail/src/ical.ts",
                "7c261efbd92a8bca4c14729b7d99181b006fc666509e0aab3a609694e95c016e",
            ),
        ],
    },
    // scripts/test-mail-ical.ts
    Rig {
        name: "mail-ical",
        extension: "ts",
        pin: "3e80d60434f70a6765cc5961462a0bb3e546c945cf5e6b612699ef1d9e75043a",
        terminal: false,
        minimum: 221,
        reads: &[],
        modules: &[(
            "mail/src/ical.ts",
            "7c261efbd92a8bca4c14729b7d99181b006fc666509e0aab3a609694e95c016e",
        )],
    },
    // scripts/test-mail-mime.ts
    Rig {
        name: "mail-mime",
        extension: "ts",
        pin: "f5847df15ec9057b1eaeebabeb2cd2fde9915e7e92f3e01f9e1652dc392a0d87",
        terminal: false,
        minimum: 225,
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
                "mail/src/runtime-bytes.generated.ts",
                "9a400f6bd2778aff282f2ac26ca5d42f2f9908ff777efd72452d4fc6c05a6946",
            ),
            (
                "mail/src/runtime.ts",
                "d24e34f6d23bf16014293830328137273af493086fdb90c31f7cc3a5c14c20e6",
            ),
        ],
    },
    // scripts/test-mail-model.ts
    Rig {
        name: "mail-model",
        extension: "ts",
        pin: "d65a0806cd55107d3b881f93ea09107e6b03a79bbd0e3395415010952b5651e7",
        terminal: false,
        minimum: 173,
        reads: &[],
        modules: &[
            (
                "kernel/src/docfields.ts",
                "76cda4a200fd2b35305d7b4d0b4d31df6fb954c537768d5760794bc41cc53c69",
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
                "mail/src/model.ts",
                "6a5108626e5081693f32ba4d6f237751abe5219d02ee08098bcea85c0fac0c3a",
            ),
            (
                "mail/src/store.ts",
                "3c122979496f054c63c7c00f069b7b6f767dc1a7a34619d888c78379612d291e",
            ),
        ],
    },
    // scripts/test-mail-thread.ts
    Rig {
        name: "mail-thread",
        extension: "ts",
        pin: "f6bdbde7ae887145c935ce73ff49fcc253a8ea167b0a31caf6a732fd516f7c08",
        terminal: false,
        minimum: 93,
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
                "mail/src/runtime-bytes.generated.ts",
                "9a400f6bd2778aff282f2ac26ca5d42f2f9908ff777efd72452d4fc6c05a6946",
            ),
            (
                "mail/src/runtime.ts",
                "d24e34f6d23bf16014293830328137273af493086fdb90c31f7cc3a5c14c20e6",
            ),
            (
                "mail/src/search-core.ts",
                "f235e9413ff6a9631b0b4399332a783da5e913e4277bb766f20431cd3200b8e5",
            ),
            (
                "mail/src/search-reference.ts",
                "47ba5e14578ebde76ab56c2f095455d3503ae34c8605bcc55d5c393de5fd79e9",
            ),
            (
                "mail/src/search.ts",
                "704376a475754f1cb15b2931891408ea1b717f8d3b1165d36b2ac3e85fd99e19",
            ),
            (
                "mail/src/thread.ts",
                "0a920a28d6f8671a64671cfb5b60f62c7bab44e9eb6206d67aab592b177ba051",
            ),
        ],
    },
];
