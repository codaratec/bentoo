// SPDX-License-Identifier: MIT
//! Complete original sources admitted in migration 55; never generated at build time.
//!
//! No original Node trace was taken for this migration. The rig was read, its
//! import closure was bundled with the pinned native esbuild to find the modules
//! to stage and pin, and the native driver alone measured it: the unchanged rig
//! runs to its own success summary, and `minimum` is the count of that run.
//!
//!   * `dash-recovery` proves the content key, the three refusals and the drop
//!     routing of `dash/src/recovery.ts` and `dash/src/dropopen.ts`, and checks
//!     both restore call sites against the source of `dash/src/about.ts`. Its
//!     three reads resolve to those fixed files. It registers the reviewed
//!     CSS-only hook, which the native bundler replaces with its empty module;
//!     the three stylesheets stay pinned in the staged graph. Terminal,
//!     `checks`/`failures`.
//!
//! Admitted and then withdrawn in this migration: none.
//!
//! Screened by reading and not attempted: `identity` (it walks five source
//! trees with `statSync`, which the reviewed read-only surface does not
//! export), `dash-dates` (it writes `process.env.TZ`) and `packs` (it imports
//! `webcrypto` from `node:crypto`, which the reviewed hash stand-in does not
//! export).
use super::Rig;
pub(super) const MIGRATION55: &[Rig] = &[Rig {
    name: "dash-recovery",
    extension: "ts",
    pin: "bbc64009e9f66665535b49c5d457ca5a59337b86384e3ebb42856a27bee6deb8",
    terminal: true,
    minimum: 93,
    reads: &[
        "dash/src/about.ts",
        "dash/src/recovery.ts",
        "dash/src/dropopen.ts",
    ],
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
            "dash/src/cellformula.ts",
            "a6f07805b8a0b253a1bc0b13b517a0f71f81bde4bcef59d7f12bd665ba0bff6c",
        ),
        (
            "dash/src/chart.ts",
            "12401f3c54beb96c143081efd7d206543bbdc92f15af693235b3ecc03894a8b2",
        ),
        (
            "dash/src/color.ts",
            "24ab93480f063454fc089a7805c35a2e1fc0d26a4dc7ae0ae9c514b44e82a732",
        ),
        (
            "dash/src/datavalid.ts",
            "fe851d39c99556c681c70c72700d590726a264af9e375bc10549b5e9cf726841",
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
            "dash/src/dropopen.ts",
            "b8003eabefe9de13f1101dfa8119c64bd18935e1efa68e37eee9546ffbced511",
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
            "dash/src/icons.ts",
            "1920b0334cf11e5a87a49a4eb3413064782e585da7b0e91daacc1559d60d69f9",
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
            "dash/src/placedsource.ts",
            "68b4f7ca0f86163166b1e2dbbbe370b327d0fe7c8ce4b29f72ddd5043fa5c6dd",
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
            "dash/src/saveui.css",
            "ee6da9dc36a355c954c4d7edf595c6ceedb14b7270dde03128124879bc45cd7e",
        ),
        (
            "dash/src/saveui.ts",
            "a35cbae29f991f0fa5742ef46eab6593e7703f9ddfd3ab722ab43f9a54a8f52b",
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
            "dash/src/structured.ts",
            "da6643319204124190d61cebd3b6ef19724aac3b33fd72de5d978220ab0f5356",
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
            "dash/src/xlsx-drawing.ts",
            "6fdba0ce6df84320396a75ce270ab34d535294efb9bb02f86e25392b9721086d",
        ),
        (
            "dash/src/xlsx-error.ts",
            "ec0dfb3533d7cd3a334c7c536b36446e339f3da4fff7b26a809e15db52e49dce",
        ),
        (
            "dash/src/xlsx-metadata.ts",
            "c334ed37fa092231172d60075b9b55955f147d79920dd063ae1a8dd27ff163b4",
        ),
        (
            "dash/src/xlsx-package.ts",
            "1a84102499f8ec595b27368efb8f846316ff04fdb02ed21ad232fa527d2f9276",
        ),
        (
            "dash/src/xlsx-roundtrip.ts",
            "bf03b589e2d9ce3af7d9819a41f1f2a233317961a1e960a537510923202b19fd",
        ),
        (
            "dash/src/xlsx.ts",
            "2dec768290b91bf92b352b5b6686a77c08caf1c2f93556fb8f765a2c177d7b29",
        ),
        (
            "dash/src/zip.ts",
            "8664b4dbe55b5af788faa068903e9c54a54d6a52d4bcc9c56b9c7cd9f1be7527",
        ),
        (
            "kernel/src/anim.ts",
            "07ee321f5a4d48c48ffa9b766625f40bf187f6aa46525b248d60826f283afd33",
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
            "kernel/src/charts.ts",
            "f9fcf639bba40d01c22b0797d570216e69277a6880ace0dad70cf4bf71956e24",
        ),
        (
            "kernel/src/convert/zip.ts",
            "bf4b8023c29752a7a72f54c620d94939ac5512c0eeedb4f4ede153774ad121b9",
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
