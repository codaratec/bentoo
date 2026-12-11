// SPDX-License-Identifier: MIT
//! Complete original sources reviewed in migration 47; never generated at build time.
//!
//! Every entry was derived from the unchanged rig with a developer-side trace under
//! its original Node runtime (exit status, printed assertion count, the repository
//! files it reads) and is re-measured by the native driver once registered.
//!
//! Both rigs call the original `process.exit(failures ? 1 : 0)` in both success
//! and failure, so both are reviewed terminal-exit rigs, and both await real
//! timers through their own settle promises, so both run under the reviewed
//! event-loop profile (an approved terminal exit stays immediate there).
//!
//!   * `file-handle` drives the kernel save module's file-handle abstraction
//!     over its own in-process fakes and reads the pinned save and editor
//!     sources as text.
//!   * `webext-saveas` audits the extension save-as flow's background and
//!     window sources as text and drives the real saveas module over its own
//!     in-process fake window.
//!
//! Deferred with reasons: `spaces-agent` runs its non-terminating-walk guard
//! through `node:child_process` (execFileSync with a hard timeout), which is
//! the guard's whole point and cannot be emulated; `webext-bridge` and
//! `webext-store` evaluate sources through `node:vm`
//! (createContext/runInContext), a capability the worker does not have and CSP
//! would not admit; `mail-grants` concatenates `Buffer` bytes and reads
//! hex/latin1 (outside the UTF-8 byte bridge); `roster` imports `node:crypto`
//! (createHash) and concatenates `Buffer` too; `webext-library` probes a
//! `dist-single` build artifact through `existsSync`, which admits only
//! Git-visible inputs; `mail-rust-search` spawns a child Node process
//! (`spawnSync`) for its engine oracle; `webext-assistant` imports a
//! query-variant module path (`background.js?restart=1`) the registration
//! shape does not cover; `webext-filegrant` needs `node:vm` as well;
//! `disk-change` counts through member expressions (`real.checks`) that the
//! reviewed counter-name closure does not admit; `roster-mutants` fails under
//! its original Node runtime (45/219) and is not a valid trace.
use super::Rig;
pub(super) const MIGRATION47: &[Rig] = &[
    // scripts/test-file-handle.ts
    Rig {
        name: "file-handle",
        extension: "ts",
        pin: "0ec4aec9f7ad13ef6522e8425d3f809aca32e888f9e2da7245213f8e5744dce0",
        terminal: true,
        minimum: 58,
        reads: &["kernel/src/save.ts", "slides/src/editor/editor.ts"],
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
    // scripts/test-webext-saveas.ts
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
