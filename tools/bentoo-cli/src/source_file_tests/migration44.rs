// SPDX-License-Identifier: MIT
//! Complete original sources reviewed in migration 44; never generated at build time.
//!
//! Every entry was derived from the unchanged rig with a developer-side trace under
//! its original Node runtime (exit status, printed assertion count, the repository
//! files it reads) and is re-measured by the native driver once registered.
//!
//!   Both rigs exit through the original `process.exit(failures ? 1 : 0)` in
//!   both success and failure, so both are reviewed terminal-exit rigs: the
//!   driver waits for the terminal exit and publishes the original
//!   `checks`/`failures` from its completion evidence.
//!
//!   * `origin-overrides` audits the override behaviour of the two kernel modules
//!     whose sources it reads (`kernel/src/update.ts`, `kernel/src/sync/online.ts`)
//!     through the reviewed UTF-8 read bridge; its import graph is kernel storage
//!     and net. It ends with the driver's default final suffix.
//!   * `ui-tooltip` drives the real kernel tooltip module over its own in-process
//!     fake `document`, exactly as it does under Node, and audits themed CSS
//!     chains read through the reviewed bridge: the four app stylesheets plus the
//!     module's own stylesheet. Its import graph is the shared ui-theme-guard lib
//!     plus `kernel/src/ui/tooltip.ts`; neither imports a stylesheet, so no CSS
//!     hook is involved.
use super::Rig;
pub(super) const MIGRATION44: &[Rig] = &[
    // scripts/test-origin-overrides.ts
    Rig {
        name: "origin-overrides",
        extension: "ts",
        pin: "8d70f84a0536747f79ab94db83c7b11e8d9177be691c8aff77b6dcb6850fa205",
        terminal: true,
        minimum: 8,
        reads: &["kernel/src/update.ts", "kernel/src/sync/online.ts"],
        modules: &[
            (
                "kernel/src/net.ts",
                "7bd2d3121623730f4d2d2284757f365db637219df1d61a41b8fb53e09bb0b22a",
            ),
            (
                "kernel/src/storage.ts",
                "a9032f01240ee24ca2ba968d8373def1dfe30978cd76e5f57c1f0f7de50a0a77",
            ),
        ],
    },
    // scripts/test-ui-tooltip.ts
    Rig {
        name: "ui-tooltip",
        extension: "ts",
        pin: "7d88b4f8999073a24b40a41eb0595de7d2753840250e667f638df2775cea6aa7",
        terminal: true,
        minimum: 34,
        reads: &[
            "dash/src/styles.css",
            "kernel/src/ui/tooltip.css",
            "slides/src/styles.css",
            "spaces/src/styles.css",
            "type/src/styles.css",
        ],
        modules: &[
            (
                "kernel/src/ui/tooltip.ts",
                "35b11c7cde78e5d2fe944de015e296448f9c4d499a6762f8a24aee0fdb5d25cc",
            ),
            (
                "scripts/lib/ui-theme-guard.ts",
                "cd44ff7eaf3e6ded6a84e940323905695b876c453d641985b2c6621d4ec2f5ca",
            ),
        ],
    },
];
