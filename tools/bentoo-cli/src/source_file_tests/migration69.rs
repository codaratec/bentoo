// SPDX-License-Identifier: MIT
use super::*;

pub(super) const MIGRATION69: &[Rig] = &[
    Rig {
        name: "autosave",
        extension: "ts",
        pin: "66ee8f2c56c04395d2d9538ba32381e77a38cd8e6c411556c56494c91b61dc26",
        terminal: false,
        minimum: 25,
        reads: &[],
        modules: &[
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
                "kernel/src/doc.ts",
                "fc6279d51367071afb03279e92c50b765c44321ee4f3b3084ab5c405148fa537",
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
        ],
    },
    Rig {
        name: "store-backstop",
        extension: "ts",
        pin: "e6d1cf8ff04f8fa78cadd6e1dff575cf87393792968692c5775403ee6e46438a",
        terminal: true,
        minimum: 30,
        reads: &[],
        modules: &[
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
                "kernel/src/doc.ts",
                "fc6279d51367071afb03279e92c50b765c44321ee4f3b3084ab5c405148fa537",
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
        ],
    },
];
