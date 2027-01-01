// SPDX-License-Identifier: MIT
use super::*;

pub(super) const MIGRATION76: &[Rig] = &[Rig {
    name: "offline",
    extension: "ts",
    pin: "096e613d409e66893322b2b91eab82fc43cbd1886511f1c879f4a65d6e5b2d33",
    terminal: false,
    minimum: 33,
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
    ],
}];
