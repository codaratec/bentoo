// SPDX-License-Identifier: MIT
//! Complete original sources reviewed in migration 49; never generated at build time.
//!
//! Every entry was derived from the unchanged rig with a developer-side trace under
//! its original Node runtime (exit status, printed assertion count, the repository
//! files it reads) and is re-measured by the native driver once registered.
//!
//!   * `form-rust-runtime` drives the real form WASM facade against its
//!     original fallback through 11,172 differential checks over its own
//!     in-process fakes. It keeps only a `checks` counter and throws through
//!     its original node:assert/strict import (the reviewed default-import
//!     bridge), so it is a reviewed checks-only rig: the driver's manual
//!     completion publishes `failures: 0` literally, a failing run is a thrown
//!     original assertion, and the empty final suffix pins that the original
//!     body never exits.
//!   * `dash-spill` audits the real spill pipeline over the dash-dom fake and
//!     reads the pinned grid source as text. It calls the original
//!     `process.exit(failures ? 1 : 0)` in both success and failure, so it is
//!     a reviewed terminal-exit rig.
//!   * `dash-sync-inbound` drives the real inbound sync session, whose
//!     heartbeat waits need the reviewed event-loop profile (its own comment
//!     exits explicitly so a clean run is not a hang, and an approved terminal
//!     exit stays immediate there). It is a reviewed terminal-exit rig.
//!
//! Deferred with reasons: `draw-rust-routing` and `spaces-rust-runtime` run
//! their differential oracles in child Node processes (spawnSync/execFileSync)
//! and stay behind the child_process capability, like `spaces-agent` and
//! `mail-rust-search`; `dash-recovery` and `dash-surfaces` import stylesheets
//! through the graph and need the reviewed CSS-only loader extended to their
//! contracts; `dash-recovery` also reads dash/src paths through a template,
//! which needs the directory scope reviewed against its walk.
use super::Rig;
pub(super) const MIGRATION49: &[Rig] = &[
    // scripts/test-form-rust-runtime.ts
    Rig {
        name: "form-rust-runtime",
        extension: "ts",
        pin: "e3b5b04af8fd04861e3a4a721e58b3f7198fcbfa3cab330288e72811f889177e",
        terminal: false,
        minimum: 11172,
        reads: &[],
        modules: &[
            (
                "form/src/logic-fallback.ts",
                "560b8c4ab53273389f8705f76a039d3695f34ac32a4614dbe48ef134747701b7",
            ),
            (
                "form/src/logic.ts",
                "078dc164bb7157916b08ecc475d9183b48e9fe84260084df70225e0458a2f40d",
            ),
            (
                "form/src/model.ts",
                "c136b8871c349fd2639a841a935611e4a23a5a31421de545f2e7fa18398edc98",
            ),
            (
                "form/src/runtime-bytes.generated.ts",
                "4a799f57e60729d2e99a2c38a66894a431c9f036176ad3bd3ea413d6ee8ef4f0",
            ),
            (
                "form/src/runtime-core.ts",
                "ccf651cecd64596de8e31bb1a1c4757d40f0c3ffa731c69cb0fcad5f25384286",
            ),
            (
                "form/src/runtime.ts",
                "d24e34f6d23bf16014293830328137273af493086fdb90c31f7cc3a5c14c20e6",
            ),
            (
                "kernel/src/docfields.ts",
                "76cda4a200fd2b35305d7b4d0b4d31df6fb954c537768d5760794bc41cc53c69",
            ),
            (
                "kernel/src/runtime.ts",
                "1d0893a8dd49acf30db6270d9b0c68aa90b70b06986005da9dd6259d3148dbd2",
            ),
        ],
    },
    // scripts/test-dash-spill.ts
    Rig {
        name: "dash-spill",
        extension: "ts",
        pin: "ad5850a28e69dfa07a774c561d5840571a93cbb1587d179d1d0cc73b7b291da4",
        terminal: true,
        minimum: 57,
        reads: &["dash/src/grid.ts"],
        modules: &[
            (
                "dash/src/a1.ts",
                "08c7c49162654d4dde7b5f33d42400b9997da9432f8d9f046930fd27d4e14ea4",
            ),
            (
                "dash/src/cellcontents.ts",
                "5060a8da22c99c887634a35c0a7491bdb4322194a1793891e1f4054766c92321",
            ),
            (
                "dash/src/cellfmt.ts",
                "f54b9bbf8dd5f7cabeb1a87621ff701728cbc8d2e791b204c73dca0d9d919f9f",
            ),
            (
                "dash/src/cellformula.ts",
                "a6f07805b8a0b253a1bc0b13b517a0f71f81bde4bcef59d7f12bd665ba0bff6c",
            ),
            (
                "dash/src/cellprops.css",
                "13d5756b517347449e511d5683505e0c07213684d36a3ffa29f785363a43d7f8",
            ),
            (
                "dash/src/cellprops.ts",
                "fbea3f66ecad2e6c698193183524ecd5855ff823724aa33354e145d9efe7a138",
            ),
            (
                "dash/src/color.ts",
                "24ab93480f063454fc089a7805c35a2e1fc0d26a4dc7ae0ae9c514b44e82a732",
            ),
            (
                "dash/src/condfmt.ts",
                "d34326579e792ade83e85789e0a284896afb4078d64b926ec5be86812381844f",
            ),
            (
                "dash/src/datavalid.css",
                "97d214f9a14722338beb3782331a0e0ab13787031bdccf0462098b9fa2e937ec",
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
                "dash/src/find.css",
                "a98e99dbc95557d88140074246f468a10c1f2c8b72414616f0a545e863cac0ab",
            ),
            (
                "dash/src/find.ts",
                "f5fbbf9f0e1b1048dd85c82d44d1fa407dd64df2c618192ab1e2c6e00f078f25",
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
                "dash/src/grid.ts",
                "16c25367ef7945f87f78a56a8b2a5ad978bab8bf40db2cd365b143d5a7c0722c",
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
                "dash/src/placedsource.ts",
                "68b4f7ca0f86163166b1e2dbbbe370b327d0fe7c8ce4b29f72ddd5043fa5c6dd",
            ),
            (
                "dash/src/placement.ts",
                "9d61aa1f9b1f303aa7300150aa6123445caa9811ad0614f15ce65d0a03b819af",
            ),
            (
                "dash/src/pointref.ts",
                "0cdbc59f8e93dc0e118e38f6105c54d99f871e0ab669cb33294cea946c3ebc6e",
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
                "dash/src/select.ts",
                "2e59293628317a97c1ed13619f1d5ba92699485a87753de803b6f45e4248056d",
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
                "dash/src/tocolumns.ts",
                "753d9a85c73daab039446257b7ec86c35757c622502ff2f50bd873a1ffea2887",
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
                "kernel/src/i18n.ts",
                "f0aeb00813a48d11036de43b03ace84efd4e705ccd3529dd25b123d75c636423",
            ),
            (
                "kernel/src/runtime.ts",
                "1d0893a8dd49acf30db6270d9b0c68aa90b70b06986005da9dd6259d3148dbd2",
            ),
            (
                "kernel/src/storage.ts",
                "a9032f01240ee24ca2ba968d8373def1dfe30978cd76e5f57c1f0f7de50a0a77",
            ),
            (
                "scripts/lib/dash-dom.ts",
                "9b946af52100fdf3f05a2d384e59bb343b8446aab0e58e2a9356f54dc39d932b",
            ),
        ],
    },
    // scripts/test-dash-sync-inbound.ts
    Rig {
        name: "dash-sync-inbound",
        extension: "ts",
        pin: "0a61410051a46c786df801af656f46d46a35af9069ae0f7114484b3c7e6744c5",
        terminal: true,
        minimum: 68,
        reads: &[],
        modules: &[
            (
                "dash/src/a1.ts",
                "08c7c49162654d4dde7b5f33d42400b9997da9432f8d9f046930fd27d4e14ea4",
            ),
            (
                "dash/src/datetime.ts",
                "94fac4aff76f058b0a56a8e88d84e73b080d558c8bb8060766a61171efedef7c",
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
                "dash/src/steps.ts",
                "b15765b4e927f09dc84f58bb272542b4b2cb977631fb4aa625d88538c7cf3373",
            ),
            (
                "dash/src/store.ts",
                "6c797bd418e060b7a5d5b8bc7770f647a349daca70d52ff936676a6033497bc1",
            ),
            (
                "dash/src/sync/crdt.ts",
                "428b54a44e9a4261b826eb4d9dc2169415571cf67093128633a2ff7772bd9d4e",
            ),
            (
                "dash/src/sync/online.ts",
                "22e538c37567dbbe30f0847e23402959b7bb7ce609964334665c94230d4f757a",
            ),
            (
                "dash/src/sync/session.ts",
                "cf88ff9be72863fd227e09a8848d2848293f733274e621e9962351d7774cb82e",
            ),
            (
                "dash/src/tocolumns.ts",
                "753d9a85c73daab039446257b7ec86c35757c622502ff2f50bd873a1ffea2887",
            ),
            (
                "kernel/src/app.ts",
                "6f6afb2172a963200d9eaa7bbf7f81e0d56245f3730f9ea9134d557a6ebdb75d",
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
                "kernel/src/storage.ts",
                "a9032f01240ee24ca2ba968d8373def1dfe30978cd76e5f57c1f0f7de50a0a77",
            ),
            (
                "kernel/src/update.ts",
                "07807a7d15fc0cedf67c87fcbe22ec1260cbef01a7b1c27c557f1aa50a7fb48b",
            ),
        ],
    },
];
