// SPDX-License-Identifier: MIT
//! Reviewed source-file rigs admitted in migration 49.
use super::*;

pub(super) const MIGRATION49: &[Rig] = &[
    Rig {
        name: "blobs",
        extension: "ts",
        pin: "4e1eaa79c072c70a200441d64a83ff5f5611adf1cd8ffb029adbc9a7bbdb7b30",
        terminal: false,
        minimum: 7,
        reads: &[],
        modules: &[
            (
                "kernel/src/net.ts",
                "7bd2d3121623730f4d2d2284757f365db637219df1d61a41b8fb53e09bb0b22a",
            ),
            (
                "kernel/src/storage.ts",
                "a9032f01240ee24ca2ba968d8373def1dfe30978cd76e5f57c1f0f7de50a0a77",
            ),
            (
                "kernel/src/sync/blobs.ts",
                "814f041dda20ac386f3f8b5973c8502dd835f2ec4c5e5535c7744317a8b7a41b",
            ),
            (
                "slides/src/sync/blobs.ts",
                "5e8a06d192ca4d58832c2baf1185241302d719e210c0016df549f70d6a7eebb9",
            ),
        ],
    },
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
    Rig {
        name: "dash-excel-functions",
        extension: "ts",
        pin: "cb2f76ddce928771a244d7f49e1800224d1da25d44e19e42cbf1dc3911cf2e6c",
        terminal: false,
        minimum: 71,
        reads: &[],
        modules: &[
            (
                "dash/src/a1.ts",
                "08c7c49162654d4dde7b5f33d42400b9997da9432f8d9f046930fd27d4e14ea4",
            ),
            (
                "dash/src/cellformula.ts",
                "a6f07805b8a0b253a1bc0b13b517a0f71f81bde4bcef59d7f12bd665ba0bff6c",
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
                "dash/src/placedsource.ts",
                "68b4f7ca0f86163166b1e2dbbbe370b327d0fe7c8ce4b29f72ddd5043fa5c6dd",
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
        ],
    },
    Rig {
        name: "anim-inline",
        extension: "ts",
        pin: "fe49df844f5a91a41f7f5475c39290740d0226e6477d6b8cd8767794379b395f",
        terminal: true,
        minimum: 14,
        reads: &["kernel/src/anim.ts"],
        modules: &[],
    },
    Rig {
        name: "dash-share",
        extension: "ts",
        pin: "62668257643be90bb65695b519c89a6e0b0c5124b86e5d87dc17ae2d7c29595b",
        terminal: false,
        minimum: 23,
        reads: &[],
        modules: &[
            (
                "dash/src/docclass.ts",
                "abcb336782e5fcc6341c8a15d2855759519a89f2234721421e10c71db6011051",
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
                "dash/src/share.ts",
                "ecd7e586e2c8c813ce98d6daaff04b2faadb31878b930c8c0c52e9bd477f80ff",
            ),
            (
                "dash/src/starter.ts",
                "64f2fca254c105eaa0ea319fd8ed95db1c040110be13433ee5bb12c4d4a68a86",
            ),
            (
                "dash/src/sync/online.ts",
                "22e538c37567dbbe30f0847e23402959b7bb7ce609964334665c94230d4f757a",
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
            (
                "kernel/src/update.ts",
                "07807a7d15fc0cedf67c87fcbe22ec1260cbef01a7b1c27c557f1aa50a7fb48b",
            ),
        ],
    },
];
