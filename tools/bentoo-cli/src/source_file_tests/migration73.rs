// SPDX-License-Identifier: MIT
use super::*;

pub(super) const MIGRATION73: &[Rig] = &[Rig {
    name: "slides-people-tiers",
    extension: "ts",
    pin: "ead3ff6f60d788ed10247206cab39ff4f1907bbc2a52753856f846de6a243ca9",
    terminal: false,
    minimum: 128,
    reads: &["slides/src/editor/vouchstate.ts"],
    modules: &[
        (
            "slides/src/editor/vouchstate.ts",
            "c812ecc939f21bf349679b32c839523b59a25858b021399fcd17fbc39aac0244",
        ),
        (
            "kernel/src/identity.ts",
            "c2c2e8836e93066ff6a0ea5f016d8e97d99900cd1c76aa14f1af012c8560c4fd",
        ),
    ],
}];
