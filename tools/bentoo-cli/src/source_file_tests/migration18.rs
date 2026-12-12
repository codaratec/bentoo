// SPDX-License-Identifier: MIT
// Complete original entries and native-esbuild graphs reviewed at 2a204d50.
// Source-reviewed trial counts; freeze after actual complete original runs.
use super::Rig;
pub(super) const MIGRATION18: &[Rig] = &[
    Rig {
        name: "doc-layout",
        extension: "ts",
        pin: "751919338773d2255cf8fa26f90885eed95412fcbaaa6b1bae6c21f2501f2803",
        terminal: true,
        minimum: 12,
        reads: &["kernel/src/save.ts"],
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
            (
                "kernel/src/docfields.ts",
                "76cda4a200fd2b35305d7b4d0b4d31df6fb954c537768d5760794bc41cc53c69",
            ),
        ],
    },
    Rig {
        name: "tokenize",
        extension: "ts",
        pin: "d6b128885369830767435ec8aaa281ced8ca2c1b74a192ec6c370fccf01ca3fd",
        terminal: true,
        minimum: 95,
        reads: &[],
        modules: &[(
            "kernel/src/tokenize.ts",
            "c9492366e8378aff98f29948c3982b435d7fe94909a35e488f3f2e0b4b9b9ab2",
        )],
    },
    Rig {
        name: "codediff",
        extension: "ts",
        pin: "48e909368b7521d02019d261e3eef2fcd99d4181aa0153d3239d932652999b25",
        terminal: true,
        minimum: 16,
        reads: &[],
        modules: &[
            (
                "kernel/src/tokenize.ts",
                "c9492366e8378aff98f29948c3982b435d7fe94909a35e488f3f2e0b4b9b9ab2",
            ),
            (
                "slides/src/diff.ts",
                "f5997eacc292e15c276fa50b29a0667ec527fc1418744dc36ba94bd450f724b2",
            ),
        ],
    },
    Rig {
        name: "locale-resolve",
        extension: "ts",
        pin: "99f2aaab4b932b5989cf06a3e8b480af926b16005e0daf758caefc21ed898c0b",
        terminal: false,
        minimum: 12,
        reads: &[],
        modules: &[
            (
                "kernel/src/storage.ts",
                "a9032f01240ee24ca2ba968d8373def1dfe30978cd76e5f57c1f0f7de50a0a77",
            ),
            (
                "kernel/src/brand.ts",
                "d42745b86a08c07ef8848945f504d62884b3d8a1d6a166902e57528f2a8f0d86",
            ),
            (
                "kernel/src/i18n.ts",
                "f0aeb00813a48d11036de43b03ace84efd4e705ccd3529dd25b123d75c636423",
            ),
        ],
    },
];
