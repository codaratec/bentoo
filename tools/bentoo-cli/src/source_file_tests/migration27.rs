// SPDX-License-Identifier: MIT
//! Complete original sources reviewed in migration 27; never generated at build time.
//!
//! Every entry was derived from the unchanged rig with a developer-side trace under
//! its original Node runtime (exit status, printed assertion count, the repository
//! files it reads) and is re-measured by the native driver once registered.
use super::Rig;
pub(super) const MIGRATION27: &[Rig] = &[
    // scripts/test-crdt-delprop.ts
    Rig {
        name: "crdt-delprop",
        extension: "ts",
        pin: "3cef5cf95a49751ac92383d4075352537a09daff7c00ae794b782c469b261fce",
        terminal: false,
        minimum: 22,
        reads: &[],
        modules: &[
            (
                "kernel/src/docfields.ts",
                "76cda4a200fd2b35305d7b4d0b4d31df6fb954c537768d5760794bc41cc53c69",
            ),
            (
                "kernel/src/sync/crdt.ts",
                "577e538a0c856d15bfde67deb57e4e3b58920b55a0860254a1f0e08978fdf6ea",
            ),
            (
                "slides/src/docclass.ts",
                "1d1d32e0be7e129c7b95e52b8b61ef1d437cb6abd48892b9f05de1d49cae1edf",
            ),
            (
                "slides/src/model.ts",
                "00986ecabeb3e6b7b4308e5dc60518a4ff615125df16ee07e046a65a384588a9",
            ),
            (
                "slides/src/sync/crdt.ts",
                "06cefe63c42020f4b48b2b8cfc338ce3d20c511a9261907caa1a4c89521936a1",
            ),
        ],
    },
    // scripts/test-field-class.ts
    Rig {
        name: "field-class",
        extension: "ts",
        pin: "10e8d5fbcfbf559489faf0e98fa6f7ab996472a5435a71c8656e2d57f9fdf345",
        terminal: true,
        minimum: 73,
        reads: &[],
        modules: &[(
            "kernel/src/docfields.ts",
            "76cda4a200fd2b35305d7b4d0b4d31df6fb954c537768d5760794bc41cc53c69",
        )],
    },
    // scripts/test-restore.ts
    Rig {
        name: "restore",
        extension: "ts",
        pin: "a8b4908f8a963abedd3ee8cbb737a1d7e6cd2e3cfe2576b607be370a78abcfed",
        terminal: true,
        minimum: 54,
        reads: &[],
        modules: &[(
            "kernel/src/docfields.ts",
            "76cda4a200fd2b35305d7b4d0b4d31df6fb954c537768d5760794bc41cc53c69",
        )],
    },
    // scripts/test-sync-allowlist.ts
    Rig {
        name: "sync-allowlist",
        extension: "ts",
        pin: "b9de82ca8fedebabf679ac518e46abb67ea06314d475790ea73a65fe5d2d435b",
        terminal: true,
        minimum: 28,
        reads: &[],
        modules: &[
            (
                "kernel/src/docfields.ts",
                "76cda4a200fd2b35305d7b4d0b4d31df6fb954c537768d5760794bc41cc53c69",
            ),
            (
                "kernel/src/sync/crdt.ts",
                "577e538a0c856d15bfde67deb57e4e3b58920b55a0860254a1f0e08978fdf6ea",
            ),
            (
                "slides/src/docclass.ts",
                "1d1d32e0be7e129c7b95e52b8b61ef1d437cb6abd48892b9f05de1d49cae1edf",
            ),
            (
                "slides/src/model.ts",
                "00986ecabeb3e6b7b4308e5dc60518a4ff615125df16ee07e046a65a384588a9",
            ),
            (
                "slides/src/sync/crdt.ts",
                "06cefe63c42020f4b48b2b8cfc338ce3d20c511a9261907caa1a4c89521936a1",
            ),
        ],
    },
    // scripts/test-sync-flat.ts
    Rig {
        name: "sync-flat",
        extension: "ts",
        pin: "7aba13ff8f4aaa797a4e8f779103af0a01cf16dea02a91d8d9c56b61991e8da8",
        terminal: false,
        minimum: 21,
        reads: &[],
        modules: &[
            (
                "kernel/src/docfields.ts",
                "76cda4a200fd2b35305d7b4d0b4d31df6fb954c537768d5760794bc41cc53c69",
            ),
            (
                "kernel/src/sync/crdt.ts",
                "577e538a0c856d15bfde67deb57e4e3b58920b55a0860254a1f0e08978fdf6ea",
            ),
            (
                "slides/src/docclass.ts",
                "1d1d32e0be7e129c7b95e52b8b61ef1d437cb6abd48892b9f05de1d49cae1edf",
            ),
            (
                "slides/src/model.ts",
                "00986ecabeb3e6b7b4308e5dc60518a4ff615125df16ee07e046a65a384588a9",
            ),
            (
                "slides/src/sync/crdt.ts",
                "06cefe63c42020f4b48b2b8cfc338ce3d20c511a9261907caa1a4c89521936a1",
            ),
        ],
    },
];
