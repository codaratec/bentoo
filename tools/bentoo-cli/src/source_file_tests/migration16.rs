// SPDX-License-Identifier: MIT
// Complete original sources/native esbuild graphs reviewed at 650d2951.
// Complete source-reviewed counts: 38 manual / 13 and 49 real assertions.
// Require complete actual runs before claiming these new entries passed.
// body-seal differs from baseline e182762a3b0ae06127dbb13fa1d395618d61a0e8b8cb8c4dd733548298fd1b95
// ONLY in the two neutral filename expectations: Bento_Test -> bentoo_Test.
// No assertion/body logic, encryption, identity, suffix or extension changed.
use super::Rig;
pub(super) const MIGRATION16: &[Rig] = &[
    Rig {
        name: "body-seal",
        extension: "ts",
        pin: "3f660cb597e5b1db35c00280abd6df71a9854c504ed75953ca5faa2790ea824e",
        terminal: true,
        minimum: 38,
        reads: &[],
        modules: &[
            (
                "kernel/src/brand.ts",
                "d42745b86a08c07ef8848945f504d62884b3d8a1d6a166902e57528f2a8f0d86",
            ),
            (
                "kernel/src/app.ts",
                "6f6afb2172a963200d9eaa7bbf7f81e0d56245f3730f9ea9134d557a6ebdb75d",
            ),
            (
                "kernel/src/storage.ts",
                "a9032f01240ee24ca2ba968d8373def1dfe30978cd76e5f57c1f0f7de50a0a77",
            ),
            (
                "kernel/src/net.ts",
                "7bd2d3121623730f4d2d2284757f365db637219df1d61a41b8fb53e09bb0b22a",
            ),
            (
                "kernel/src/save.ts",
                "e091df8c5df49ad7ecfd1029a7f39a33ae4f41079f9c8720b060f92feb2659ba",
            ),
        ],
    },
    Rig {
        name: "bentoo-brand",
        extension: "ts",
        pin: "e1b226b5b0cdb91ad0618861fa34fb7de0fced6059a9521f0d9f7b01c19ae18e",
        terminal: false,
        minimum: 13,
        reads: &[],
        modules: &[
            (
                "kernel/src/docfields.ts",
                "76cda4a200fd2b35305d7b4d0b4d31df6fb954c537768d5760794bc41cc53c69",
            ),
            (
                "kernel/src/runtime.ts",
                "1d0893a8dd49acf30db6270d9b0c68aa90b70b06986005da9dd6259d3148dbd2",
            ),
            (
                "slides/src/runtime-view.ts",
                "b97fb147a3a7c9259afb57abaf12776866087415cd35004e0551e6fb6b9b17e0",
            ),
            (
                "slides/src/runtime-bytes.generated.ts",
                "5554c47d1de9fe0d78c0272695b40fcda7680574abea31f92ec3cb83a725a020",
            ),
            (
                "slides/src/runtime.ts",
                "e4dc13056ba45f7a502b79e8bb0be9c27b638ac1dd7f5318dd6eb503bc0e7048",
            ),
            (
                "kernel/src/brand.ts",
                "d42745b86a08c07ef8848945f504d62884b3d8a1d6a166902e57528f2a8f0d86",
            ),
            (
                "kernel/src/app.ts",
                "6f6afb2172a963200d9eaa7bbf7f81e0d56245f3730f9ea9134d557a6ebdb75d",
            ),
            (
                "kernel/src/storage.ts",
                "a9032f01240ee24ca2ba968d8373def1dfe30978cd76e5f57c1f0f7de50a0a77",
            ),
            (
                "kernel/src/i18n.ts",
                "f0aeb00813a48d11036de43b03ace84efd4e705ccd3529dd25b123d75c636423",
            ),
        ],
    },
    Rig {
        name: "rust-runtime",
        extension: "ts",
        pin: "4ed74e707af6aad13c78748f110a3e15be9155cc3d5b9a7a813e16049800decb",
        terminal: false,
        minimum: 49,
        reads: &["runtime/core/src/lib.rs"],
        modules: &[
            (
                "kernel/src/docfields.ts",
                "76cda4a200fd2b35305d7b4d0b4d31df6fb954c537768d5760794bc41cc53c69",
            ),
            (
                "kernel/src/runtime.ts",
                "1d0893a8dd49acf30db6270d9b0c68aa90b70b06986005da9dd6259d3148dbd2",
            ),
            (
                "slides/src/runtime-view.ts",
                "b97fb147a3a7c9259afb57abaf12776866087415cd35004e0551e6fb6b9b17e0",
            ),
            (
                "slides/src/runtime-bytes.generated.ts",
                "5554c47d1de9fe0d78c0272695b40fcda7680574abea31f92ec3cb83a725a020",
            ),
            (
                "slides/src/runtime.ts",
                "e4dc13056ba45f7a502b79e8bb0be9c27b638ac1dd7f5318dd6eb503bc0e7048",
            ),
        ],
    },
];
