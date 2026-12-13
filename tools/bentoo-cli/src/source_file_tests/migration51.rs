// SPDX-License-Identifier: MIT
//! Migration 51: byte-capable rigs. Both run the closed base64 Buffer bridge;
//! `slides-font-weight` additionally reads five font fixtures as binary bytes
//! (no encoding argument). Neither uses the UTF-8 buffer or assertion bridges.
//!
//! Developed on a parallel line as that line's migration 43 and renumbered
//! when the two lines were united on main: 43 is `blobs` and `spaces-undo` here.
use super::*;

pub(super) const MIGRATION51: &[Rig] = &[
    Rig {
        name: "convert/media",
        extension: "ts",
        pin: "9ea9994cda3f89ed9b25d43ca6a02ab4bc90993d3dde94812e1a457895fc4f37",
        terminal: false,
        minimum: 58,
        reads: &[],
        modules: &[
            (
                "convert/src/media.ts",
                "e3a4ffb39aa8d9872ecfcb3169debcae3666ff08114e64d1e5de2c113538360b",
            ),
            (
                "convert/src/report.ts",
                "58ddce50d997046bb254d148b168708ca6d0677f8ec6741d2e8992fd2da8e468",
            ),
            (
                "convert/src/types.ts",
                "e884d166fda718b53928507005bf37313903e50e6ace1af3511a3fbafb8cc966",
            ),
            (
                "convert/src/xml.ts",
                "4e80c894c7d37595ac629d34d111c966386be046ac578ae87cc67b77111b6ace",
            ),
            (
                "kernel/src/convert/zip.ts",
                "bf4b8023c29752a7a72f54c620d94939ac5512c0eeedb4f4ede153774ad121b9",
            ),
        ],
    },
    Rig {
        name: "slides-font-weight",
        extension: "ts",
        pin: "359723b0e049b5ecf41413e3feb6566db3857681081a999ee55a4d8efffed8c7",
        terminal: false,
        minimum: 12,
        reads: &[
            "scripts/fixtures/fonts/BentoWeightStatic.ttf",
            "scripts/fixtures/fonts/BentoWeightStatic.woff2",
            "scripts/fixtures/fonts/BentoWeightVar.ttf",
            "scripts/fixtures/fonts/BentoWeightVar.woff",
            "scripts/fixtures/fonts/BentoWeightVar.woff2",
        ],
        modules: &[
            (
                "slides/src/fontdata.ts",
                "dc03aee6d312d13be30d9eee818a8915c2b0e24bd281187b2cb787ba2604c82f",
            ),
            (
                "slides/src/fontmeta.ts",
                "7ffc0d0666cfe4635560b5fe5113ab2a4e11257d73ece694cdb4733cad554fb3",
            ),
        ],
    },
];
