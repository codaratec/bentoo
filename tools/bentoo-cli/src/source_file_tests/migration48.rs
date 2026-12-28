// SPDX-License-Identifier: MIT
//! Reviewed source-file rigs admitted in migration 48.
use super::*;

pub(super) const MIGRATION48: &[Rig] = &[
    Rig {
        name: "audience-embed",
        extension: "ts",
        pin: "4c55055454acf22ef64f15934ff3fcc5075c08e71a1addf0db6ae53c48dfc0bc",
        terminal: true,
        minimum: 46,
        reads: &["slides/src/editor/editor.ts"],
        modules: &[
            (
                "kernel/src/sync/crdt.ts",
                "577e538a0c856d15bfde67deb57e4e3b58920b55a0860254a1f0e08978fdf6ea",
            ),
            (
                "slides/src/audience.ts",
                "12d83d69f11da7edbb09fd6982c5da95d8e69858badfb834238fc5a43a145267",
            ),
            (
                "slides/src/docclass.ts",
                "1d1d32e0be7e129c7b95e52b8b61ef1d437cb6abd48892b9f05de1d49cae1edf",
            ),
            (
                "slides/src/envelope.ts",
                "fdb4645d7388c35276568339535ad4a4f374cbae1865085ce984dad5af63dd2b",
            ),
            (
                "slides/src/sync/crdt.ts",
                "06cefe63c42020f4b48b2b8cfc338ce3d20c511a9261907caa1a4c89521936a1",
            ),
        ],
    },
    Rig {
        name: "dash-xlsx-style-overlay",
        extension: "ts",
        pin: "eb7344fd7dd6449c35e62a04d65da69a4a73c678191dc3c9ab64afe2e455c41c",
        terminal: false,
        minimum: 49,
        reads: &["scripts/fixtures/dash-excel-independent.xlsx"],
        modules: &[
            (
                "dash/src/xlsx-package.ts",
                "1a84102499f8ec595b27368efb8f846316ff04fdb02ed21ad232fa527d2f9276",
            ),
            (
                "dash/src/zip.ts",
                "8664b4dbe55b5af788faa068903e9c54a54d6a52d4bcc9c56b9c7cd9f1be7527",
            ),
            (
                "kernel/src/convert/zip.ts",
                "bf4b8023c29752a7a72f54c620d94939ac5512c0eeedb4f4ede153774ad121b9",
            ),
        ],
    },
    Rig {
        name: "webext-saveas",
        extension: "ts",
        pin: "0f4deba7d7dfd5deade530474b69dfef90d8368daae1c636afd526e6dcf8cb32",
        terminal: true,
        minimum: 58,
        reads: &[
            "home/webext/src/background.js",
            "home/webext/src/saveas-window.js",
        ],
        modules: &[(
            "home/webext/src/saveas.js",
            "1b74871b447292774503e6fa0365095bd872631ffd84e2edf0084aa195af7953",
        )],
    },
];
