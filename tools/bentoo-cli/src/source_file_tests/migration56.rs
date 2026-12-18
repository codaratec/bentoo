// SPDX-License-Identifier: MIT
//! Complete original sources admitted in migration 56; never generated at build time.
//!
//! No original Node trace was taken for this migration. The rig was read, its
//! import closure was bundled with the pinned native esbuild to find the modules
//! to stage and pin, and the native driver alone measured it: the unchanged rig
//! runs to its own success summary, and `minimum` is the count of that run.
//!
//!   * `dash-save-revisions` drives the real `dash/src/saving.ts` queue and
//!     `dash/src/writeback.ts` with writes held open on a gate, so each window
//!     is entered on purpose. Its real `setTimeout(0)` ticks ride the reviewed
//!     Node event-loop profile, and it registers the reviewed CSS-only hook;
//!     the two stylesheets stay pinned in the staged graph. It reads
//!     `dash/src/saveui.ts` once, inside a block that imports `node:fs`
//!     dynamically. Not terminal: `if (failures) process.exit(1)` only runs on
//!     failure, so the driver's manual completion publishes `checks`/`failures`.
//!
//! Admitted and then withdrawn in this migration: none.
//!
//! Screened by reading and not attempted: `apphash` (its `scripts/lib/payload.mjs`
//! imports `node:zlib`, which no reviewed bundle provides),
//! `dash-xlsx-style-overlay`, `dash-xlsx-package` and `dash-xlsx-edits` (they
//! compare bytes with `Buffer.from(...).equals(...)`, a method outside the
//! reviewed Buffer surfaces), `dash-xlsx-drawings` (it replaces
//! `globalThis.fetch` and uses the same Buffer surface).
use super::Rig;
pub(super) const MIGRATION56: &[Rig] = &[Rig {
    name: "dash-save-revisions",
    extension: "ts",
    pin: "315fd53cb020a0661cb07c576808f8e9d7f6d9c3febb0c31a0123c022d47c3e4",
    terminal: false,
    minimum: 41,
    reads: &["dash/src/saveui.ts"],
    modules: &[
        (
            "dash/src/a1.ts",
            "08c7c49162654d4dde7b5f33d42400b9997da9432f8d9f046930fd27d4e14ea4",
        ),
        (
            "dash/src/about.css",
            "fd9a30ec23cff78e19e7ba456f20fb555bf6ebc9132fb94f9efe397875466447",
        ),
        (
            "dash/src/about.ts",
            "70edeb6a27fc8c903d6e3325c7883e2b84a84bc48427d68c1c34178659bf7ea8",
        ),
        (
            "dash/src/datetime.ts",
            "94fac4aff76f058b0a56a8e88d84e73b080d558c8bb8060766a61171efedef7c",
        ),
        (
            "dash/src/dialog.ts",
            "6472c86a7c8369af61f6478b24c7593eb0886dcc4da824a550b310c0f837c5a3",
        ),
        (
            "dash/src/filter-recovery.ts",
            "c75eaa4be0ad164b69d9a86148fa8519a444525ed70ad7a95fa30b46bbd39654",
        ),
        (
            "dash/src/filter-reference.ts",
            "36b0162819defd1aaf3c9fffa045faba5fb1f193b21f418a0a753158a10897c7",
        ),
        (
            "dash/src/filter.ts",
            "ae9b054b35c0882ed0be0050419409e3c600b27fb1fc2d1948563388b26496c3",
        ),
        (
            "dash/src/format.ts",
            "18f5dc8420c430c7ad0eb3f6557279fdb9b1510d044aaffc3fe339ae105bf7fa",
        ),
        (
            "dash/src/formula-reference.ts",
            "7c013fee5c34ebb719ed3cdb00cb1837fdfa324dc37d208c97d1479827875d1b",
        ),
        (
            "dash/src/formula.ts",
            "09b0bbc1d441441582019d9240da31ec0c9daede856563d9f350cfe1bc19e442",
        ),
        (
            "dash/src/i18n.ts",
            "68c3b61ad1e02e14a5162bc383d5cef2fe3eb9a333f486bf3bc7d902afa9d397",
        ),
        (
            "dash/src/i18n/packed.ts",
            "52bab4a1ca026241e0aeaabc629100c5aafdaa3b0eb8a5423dfaa411af17707c",
        ),
        (
            "dash/src/import.ts",
            "1964ebb0db5bc9a9d75421f7347fb16770b4fb00c59171d30fa24df36071e40d",
        ),
        (
            "dash/src/model.ts",
            "a448ca26e05c725b30f96b1b0fa69969cd2d1a6bf6851b54539b37019f1f92a1",
        ),
        (
            "dash/src/placement.ts",
            "9d61aa1f9b1f303aa7300150aa6123445caa9811ad0614f15ce65d0a03b819af",
        ),
        (
            "dash/src/recovery.css",
            "513e1f30783df7ec2ac970a25acba8005579cd0cf6ec616119a4ceb96a3356e5",
        ),
        (
            "dash/src/recovery.ts",
            "6d17dc0598ee16e30ca32879ae16ef81c5fc787e8c853dbfbde38df4f457fb7b",
        ),
        (
            "dash/src/rowcol.ts",
            "bfea522ba31bf4504479a1aa4dea20d0d96802d73d9c76728278933b6442c524",
        ),
        (
            "dash/src/runtime-bytes.generated.ts",
            "a0dd3c026cc85fe9504932454680c7f3d0f082c1b389e20b0548c5d828fb5be1",
        ),
        (
            "dash/src/runtime.ts",
            "d24e34f6d23bf16014293830328137273af493086fdb90c31f7cc3a5c14c20e6",
        ),
        (
            "dash/src/saving.ts",
            "7dfdf91c7abe14d0853110534d5bb52ec0d2e66dd4c95b7327c8ffc9e60155ae",
        ),
        (
            "dash/src/settings.ts",
            "108bf8594234c0229b401a99416c81df4bf4f6f0acd925d322c81c15b9072f23",
        ),
        (
            "dash/src/steps.ts",
            "b15765b4e927f09dc84f58bb272542b4b2cb977631fb4aa625d88538c7cf3373",
        ),
        (
            "dash/src/store.ts",
            "6c797bd418e060b7a5d5b8bc7770f647a349daca70d52ff936676a6033497bc1",
        ),
        (
            "dash/src/sync/online.ts",
            "22e538c37567dbbe30f0847e23402959b7bb7ce609964334665c94230d4f757a",
        ),
        (
            "dash/src/tocolumns.ts",
            "753d9a85c73daab039446257b7ec86c35757c622502ff2f50bd873a1ffea2887",
        ),
        (
            "dash/src/writeback.ts",
            "1a3fdc3f4a5aaefcd2aaa760d0c6a470f7029d91fddc5001bcab67ebbc5e42f2",
        ),
        (
            "kernel/src/app.ts",
            "6f6afb2172a963200d9eaa7bbf7f81e0d56245f3730f9ea9134d557a6ebdb75d",
        ),
        (
            "kernel/src/autosave.ts",
            "1d44be21c6a25e81e1d77d51c2a24c84348504a19eebb3c1b2ae884b443d34c7",
        ),
        (
            "kernel/src/brand.ts",
            "d42745b86a08c07ef8848945f504d62884b3d8a1d6a166902e57528f2a8f0d86",
        ),
        (
            "kernel/src/docfields.ts",
            "76cda4a200fd2b35305d7b4d0b4d31df6fb954c537768d5760794bc41cc53c69",
        ),
        (
            "kernel/src/docstore.ts",
            "ec77d566ae551c8831164a5296446a74d33f6aa6870f3f3bf58e319d3e33137b",
        ),
        (
            "kernel/src/docstoreport.ts",
            "087367eaed1fd37aee07bb22fbbf8e86197ee52fb48cdda2104d17a9262a6662",
        ),
        (
            "kernel/src/documentvalue.ts",
            "7b180bff677fc31327c47ba3a4c14d9cd22d31239d7699d6b13cd97c25dd719a",
        ),
        (
            "kernel/src/i18n.ts",
            "f0aeb00813a48d11036de43b03ace84efd4e705ccd3529dd25b123d75c636423",
        ),
        (
            "kernel/src/net.ts",
            "7bd2d3121623730f4d2d2284757f365db637219df1d61a41b8fb53e09bb0b22a",
        ),
        (
            "kernel/src/runtime.ts",
            "1d0893a8dd49acf30db6270d9b0c68aa90b70b06986005da9dd6259d3148dbd2",
        ),
        (
            "kernel/src/save.ts",
            "e091df8c5df49ad7ecfd1029a7f39a33ae4f41079f9c8720b060f92feb2659ba",
        ),
        (
            "kernel/src/savequeue.ts",
            "3a8820354d901d0b08ab8eed86b5bacfe1f74ab39e5bbe44e04899a035e2688f",
        ),
        (
            "kernel/src/storage.ts",
            "a9032f01240ee24ca2ba968d8373def1dfe30978cd76e5f57c1f0f7de50a0a77",
        ),
        (
            "kernel/src/theme.ts",
            "bfdda43d1b59dd8539c1fc79b09248b5be9c3aee90d78ac07056ee553bb76274",
        ),
        (
            "kernel/src/update.ts",
            "07807a7d15fc0cedf67c87fcbe22ec1260cbef01a7b1c27c557f1aa50a7fb48b",
        ),
    ],
}];
