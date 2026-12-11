// SPDX-License-Identifier: MIT
//! Complete original sources reviewed in migration 45; never generated at build time.
//!
//! Every entry was derived from the unchanged rig with a developer-side trace under
//! its original Node runtime (exit status, printed assertion count, the repository
//! files it reads) and is re-measured by the native driver once registered.
//!
//!   * `statements` drives the real kernel identity-statement module over the
//!     same fixture it reads under Node, through the reviewed UTF-8 read
//!     bridge. Its `process.versions.unicode` check runs the frozen display-
//!     refusal table's full differential against the platform's own property
//!     expression, which the worker presents as the pinned table revision; a
//!     platform whose tables disagree fails that check. It calls the original
//!     `process.exit(failures ? 1 : 0)` in both success and failure, so it is a
//!     reviewed terminal-exit rig.
//!   * `enc-title` audits `kernel/src/save.ts`'s title rules by reading the
//!     module's source text and importing it (the file is declared as both a
//!     read and a module). Its counters are the original `checks`/`bad` pair
//!     and it exits through `process.exit(bad ? 1 : 0)` in both branches, so it
//!     is a reviewed terminal-exit rig under the reviewed `checks/bad` counter
//!     contract, with its own final-suffix arm. Its guarded
//!     `await import('jsdom')` resolves to the reviewed refusing stand-in, so
//!     the worker copy takes exactly the no-jsdom branch the original rig
//!     takes under Node without the package, and the printed note is the one
//!     reviewed byte-pinned skip exemption.
//!   * `return-gate` reads no repository file and installs its own in-process
//!     `localStorage` fake before importing `kernel/src/returngate.ts`, exactly
//!     as it does under Node: the worker presents the original Node 24 global
//!     shape, so plain assignment creates the binding the kernel module sees.
//!     It ends with `if (failures) process.exit(1)`, so it is not a terminal
//!     rig.
//!
//! The identity rigs `recovery` and `link` stay unported: both import
//! `node:crypto` (webcrypto, hkdf, ECDH and Node 24's native Argon2), which
//! needs a reviewed crypto capability the worker does not have.
use super::Rig;
pub(super) const MIGRATION45: &[Rig] = &[
    // scripts/test-statements.ts
    Rig {
        name: "statements",
        extension: "ts",
        pin: "4ac54474e8658b05cdcb425784c29457ba16e5c5b6f189fa2049f31e20edc6ce",
        terminal: true,
        minimum: 582,
        reads: &["kernel/fixtures/identity-v1.json"],
        modules: &[
            (
                "kernel/src/address.ts",
                "1f1e030bd1292ab6c2eaa9a76814a44914c401accfd86ff271e729a429b3f048",
            ),
            (
                "kernel/src/display-table.ts",
                "9e8c47ac559274ce4d92534bf60695623351a3c83a11a3e3017a784afc9f28c5",
            ),
            (
                "kernel/src/statements.ts",
                "224f29ec843cb88b80501d00cd52e0c6bb6c5068aee3284b6ea033d49361a6e1",
            ),
        ],
    },
    // scripts/test-enc-title.ts
    Rig {
        name: "enc-title",
        extension: "ts",
        pin: "b39ba396f0db505f0946263a8d699ddfd599ddb21358ffb0297998b2843e9b13",
        terminal: true,
        minimum: 2,
        reads: &["kernel/src/save.ts"],
        modules: &[
            (
                "kernel/src/app.ts",
                "6f6afb2172a963200d9eaa7bbf7f81e0d56245f3730f9ea9134d557a6ebdb75d",
            ),
            (
                "kernel/src/brand.ts",
                "d42745b86a08c07ef8848945f504d62884b3d8a1d6a166902e57528f2a8f0d86",
            ),
            (
                "kernel/src/net.ts",
                "7bd2d3121623730f4d2d2284757f365db637219df1d61a41b8fb53e09bb0b22a",
            ),
            (
                "kernel/src/save.ts",
                "e091df8c5df49ad7ecfd1029a7f39a33ae4f41079f9c8720b060f92feb2659ba",
            ),
            (
                "kernel/src/storage.ts",
                "a9032f01240ee24ca2ba968d8373def1dfe30978cd76e5f57c1f0f7de50a0a77",
            ),
        ],
    },
    // scripts/test-return-gate.ts
    Rig {
        name: "return-gate",
        extension: "ts",
        pin: "be06600dadd2e45fa62ae60d66e3e08ac650fe31865b3e2499056d610f78325a",
        terminal: false,
        minimum: 21,
        reads: &[],
        modules: &[
            (
                "kernel/src/returngate.ts",
                "6df1bd316d1ba09f6a6d34441a348f2c4c76759bc2bd50bef51fcfbff42e2653",
            ),
            (
                "kernel/src/storage.ts",
                "a9032f01240ee24ca2ba968d8373def1dfe30978cd76e5f57c1f0f7de50a0a77",
            ),
        ],
    },
];
