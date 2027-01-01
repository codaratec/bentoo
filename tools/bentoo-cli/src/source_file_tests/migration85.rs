// SPDX-License-Identifier: MIT
use super::*;

pub(super) const MIGRATION85: &[Rig] = &[Rig {
    name: "blobcache",
    extension: "ts",
    pin: "73bbc2febe2dae32aadefb7ec9fbb9168751ab0f3621a7a284a618ecfb9af820",
    terminal: false,
    minimum: 27,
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
    ],
}];
