// SPDX-License-Identifier: MIT
//! Complete original sources reviewed in migration 48; never generated at build time.
//!
//! Every entry was derived from the unchanged rig with a developer-side trace under
//! its original Node runtime (exit status, printed assertion count, the repository
//! files it reads) and is re-measured by the native driver once registered.
//!
//! Both rigs ride the reviewed byte-object capability: the bytes bootstrap
//! presents a frozen `Buffer` namespace whose `from`/`concat` copy every input,
//! whose returned Uint8Array subclass carries exactly three audited methods
//! (`toString` over hex/latin1/base64url and `includes`), whose hex decoding is
//! strict, and whose byte budget is bounded; the crypto stand-in module admits
//! only `createHash("sha256")` with the update/digest chain the rigs use,
//! backed by the FIPS 180-4 compression function in plain JavaScript. Every
//! operation is audited with its input and output digest, and every operation
//! beyond the reviewed surface fails through the sticky refusal.
//!
//!   * `roster` drives the real kernel roster module over the same fixture it
//!     reads under Node. Its guarded `process.env.ROSTER_FIXTURE` override
//!     finds no such key in the worker's frozen environment, exactly as in the
//!     measured Node run without the variable set; the registry declares the
//!     ambient key and refuses any inherited value. It calls the original
//!     `process.exit(failures ? 1 : 0)` in both success and failure, so it is
//!     a reviewed terminal-exit rig.
//!   * `mail-grants` lists mail/src (non-recursively) through the reviewed
//!     directory snapshot and reads every top-level .ts file it lists (plus
//!     the grant graph it imports) as source text, auditing the grant rules
//!     across the whole module family. It ends with
//!     `if (failures) process.exit(1)`, so it is not a terminal rig.
use super::Rig;
pub(super) const MIGRATION48: &[Rig] = &[
    // scripts/test-roster.ts
    Rig {
        name: "roster",
        extension: "ts",
        pin: "17453f8ba3cb784bd500a07060e9ac65ce9bf6d5eb6fa6f1e9ab46ad5fcf8370",
        terminal: true,
        minimum: 1058,
        reads: &["kernel/fixtures/roster-v2.json"],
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
                "kernel/src/roster.ts",
                "aebfa5b3400f6e8dfedbf94480e4eae6367d7ec89943ec0bef42ad681829e208",
            ),
            (
                "kernel/src/statements.ts",
                "224f29ec843cb88b80501d00cd52e0c6bb6c5068aee3284b6ea033d49361a6e1",
            ),
            (
                "kernel/src/webauthn.ts",
                "bee355c84c4ea48992fbbd49cfb1b69eb041e9cb5e05db8bd2752643761e4a62",
            ),
        ],
    },
    // scripts/test-mail-grants.ts
    Rig {
        name: "mail-grants",
        extension: "ts",
        pin: "ffe8585eacb33e7a713ca0e0e80182c86fc3ef79111cb1961722617ef7bd3c08",
        terminal: false,
        minimum: 90,
        reads: &[
            "mail/src/cache.ts",
            "mail/src/cal-edit.ts",
            "mail/src/cal-editor.ts",
            "mail/src/cal-ui.ts",
            "mail/src/callayout.ts",
            "mail/src/calstarter.ts",
            "mail/src/calview.ts",
            "mail/src/chrome.ts",
            "mail/src/ctx.ts",
            "mail/src/frame.ts",
            "mail/src/grants.ts",
            "mail/src/i18n.ts",
            "mail/src/ical.ts",
            "mail/src/invite-core.ts",
            "mail/src/invite.ts",
            "mail/src/jmap.ts",
            "mail/src/mail-compose.ts",
            "mail/src/mail-import.ts",
            "mail/src/mail-reader.ts",
            "mail/src/mail-ui.ts",
            "mail/src/mailstarter.ts",
            "mail/src/mailview.ts",
            "mail/src/main.ts",
            "mail/src/mime-core.ts",
            "mail/src/mime-reference.ts",
            "mail/src/mime.ts",
            "mail/src/model.ts",
            "mail/src/outgoing.ts",
            "mail/src/runtime-bytes.generated.ts",
            "mail/src/runtime.ts",
            "mail/src/sanitize.ts",
            "mail/src/search-core.ts",
            "mail/src/search-reference.ts",
            "mail/src/search.ts",
            "mail/src/starter.ts",
            "mail/src/store.ts",
            "mail/src/thread.ts",
            "mail/src/views.ts",
        ],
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
                "mail/src/calstarter.ts",
                "3ba9fe5cc589c624bb2135927d63b31824ac8285a4a631ef5536d504e5117bdc",
            ),
            (
                "mail/src/callayout.ts",
                "29bc80ea3b06e6de44f2fc8d9a0413a0a4d64b35fe627b452a7b39a5e2b5aa4d",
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
    },
];
