// SPDX-License-Identifier: MIT
//! Complete original sources admitted in migration 61; never generated at build time.
//!
//! TRIAL TABLE for the browser channel: unchanged Playwright browser rigs that
//! run on the reviewed stand-in (see `browser_rig.rs`). Each opens the built
//! slides shell named on the channel table in `registry.rs`.
use super::Rig;
pub(super) const MIGRATION61: &[Rig] = &[
    Rig {
        name: "slides-components-browser",
        extension: "mjs",
        pin: "344d94ac6f3341427227e0a3e71b0ddbb40adeed568a0208876f5b2e4e3c67c2",
        terminal: true,
        minimum: 0,
        reads: &[],
        modules: &[],
    },
    Rig {
        name: "slides-layer-groups-browser",
        extension: "mjs",
        pin: "1008530817c4d490264015344703e5ed5aa00d4bf9ce9cced7855859649a3a13",
        terminal: false,
        minimum: 0,
        reads: &[],
        modules: &[],
    },
    Rig {
        name: "slides-booleans-browser",
        extension: "mjs",
        pin: "e3bcd1960122e3eb1394641da14b0d315322dbe09f0b03bd59315279ebc8ee2e",
        terminal: true,
        minimum: 0,
        reads: &[],
        modules: &[],
    },
    Rig {
        name: "slides-bullet-indent-browser",
        extension: "mjs",
        pin: "f8ee3f7ad623a2040466b6f0a961f2c0fc675176aad637d44d1f6909b34b4713",
        terminal: true,
        minimum: 0,
        reads: &[],
        modules: &[],
    },
    Rig {
        name: "slides-typed-list-browser",
        extension: "mjs",
        pin: "03fa4eada57a9b4705a6824498ff3d1054e6e6d0511863efc8adaab0e67802c1",
        terminal: true,
        minimum: 0,
        reads: &[],
        modules: &[],
    },
    Rig {
        name: "slides-paint-browser",
        extension: "mjs",
        pin: "ae59a77797395d05cc5a061e741560dd3d5065ee75ad043402cec5424a367488",
        terminal: true,
        minimum: 0,
        reads: &[],
        modules: &[],
    },
    Rig {
        name: "slides-pick-layer-browser",
        extension: "mjs",
        pin: "1d69208a3176dbd6c13be9cb90f6dd18f49550f139dd8c233e01ba80becac3a9",
        terminal: false,
        minimum: 0,
        reads: &[],
        modules: &[],
    },
    Rig {
        name: "slides-topbar-stable-browser",
        extension: "mjs",
        pin: "1b915401c5d51d777d59f61a7fcf81949dd07e2d2aae192c1c74120ce5813578",
        terminal: true,
        minimum: 0,
        reads: &[],
        modules: &[],
    },
];
