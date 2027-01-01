// SPDX-License-Identifier: MIT
use super::*;

pub(super) const MIGRATION74: &[Rig] = &[Rig {
    name: "disk-change",
    extension: "ts",
    pin: "d1752951907fc1940c32d9a4a56ee194f96b27058af3c32030f89c4ce4e13ffd",
    terminal: true,
    minimum: 31,
    reads: &["kernel/src/save.ts", "kernel/src/update.ts"],
    modules: &[
        (
            "kernel/src/save.ts",
            "e091df8c5df49ad7ecfd1029a7f39a33ae4f41079f9c8720b060f92feb2659ba",
        ),
        (
            "kernel/src/app.ts",
            "6f6afb2172a963200d9eaa7bbf7f81e0d56245f3730f9ea9134d557a6ebdb75d",
        ),
        (
            "kernel/src/net.ts",
            "7bd2d3121623730f4d2d2284757f365db637219df1d61a41b8fb53e09bb0b22a",
        ),
        (
            "kernel/src/brand.ts",
            "d42745b86a08c07ef8848945f504d62884b3d8a1d6a166902e57528f2a8f0d86",
        ),
        (
            "kernel/src/storage.ts",
            "a9032f01240ee24ca2ba968d8373def1dfe30978cd76e5f57c1f0f7de50a0a77",
        ),
        (
            "kernel/src/doc.ts",
            "fc6279d51367071afb03279e92c50b765c44321ee4f3b3084ab5c405148fa537",
        ),
        (
            "kernel/src/update.ts",
            "07807a7d15fc0cedf67c87fcbe22ec1260cbef01a7b1c27c557f1aa50a7fb48b",
        ),
    ],
}];
