// SPDX-License-Identifier: MIT
//! Complete original sources reviewed in migration 46; never generated at build time.
//!
//! Every entry was derived from the unchanged rig with a developer-side trace under
//! its original Node runtime (exit status, printed assertion count, the repository
//! files it reads) and is re-measured by the native driver once registered.
//!
//!   * `anim-inline` audits the pinned kernel animation module's inline-style
//!     exemptions through its own `check(name, cond)` helper — byte-identical in
//!     shape to the tokenize profile, so the same reviewed const-arrow observer
//!     counts its calls and the original `FAILS.length` gates the terminal
//!     capture. It reads the module's source text through the reviewed bridge.
//!   * `audience-projection` reads no repository file and reads only
//!     `process.argv.includes('--mutate')`: the worker's reviewed argv shape is
//!     the driver's own default invocation (no flags), exactly what the
//!     measured Node run saw, so the control pass runs and the mutant mode
//!     stays out of scope. It calls the original `process.exit(failures ?
//!     1 : 0)` in both success and failure, so it is a reviewed terminal-exit
//!     rig.
//!   * `audience-embed` adds one guarded relative read: the original rig opens
//!     `slides/src/editor/editor.ts` by the bare relative path Node resolves
//!     against its process.cwd(), and only that pinned spelling is aliased to
//!     the captured entry (no wildcard, no second path).
//!
//! `type-i18n` stays unported: it evaluates catalog modules through `Function`,
//! and the worker's CSP refuses string evaluation (no unsafe-eval), exactly as
//! migration 14 recorded. `dash-i18n` (a one-parameter const-arrow ok helper,
//! which the observer audit's 2..=params call-shape does not admit) and the
//! node:crypto identity rigs (`recovery`/`link`, Node 24 Argon2 included)
//! remain unported.
use super::Rig;
pub(super) const MIGRATION46: &[Rig] = &[
    // scripts/test-anim-inline.ts
    Rig {
        name: "anim-inline",
        extension: "ts",
        pin: "fe49df844f5a91a41f7f5475c39290740d0226e6477d6b8cd8767794379b395f",
        terminal: true,
        minimum: 14,
        reads: &["kernel/src/anim.ts"],
        modules: &[],
    },
    // scripts/test-audience-projection.ts
    Rig {
        name: "audience-projection",
        extension: "ts",
        pin: "d1ad2d28b8cf57763c1e662b2a441c1243dc3597cd1eb76510939a704a57efa2",
        terminal: true,
        minimum: 69,
        reads: &[],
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
    // scripts/test-audience-embed.ts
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
];
