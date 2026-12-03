// SPDX-License-Identifier: MIT
// Complete original entries and native esbuild runtime graphs reviewed at bb855fea.
// Fixed approvals; no assertions or original source files are rewritten.
use super::Rig;
pub(super) const MIGRATION11: &[Rig] = &[
    Rig {
        name: "spaces-reading",
        extension: "ts",
        pin: "f4f96c123e6e514c9d001d0e1484323b2de8965ccd8ac3d666b5afc328026253",
        terminal: false,
        minimum: 43,
        reads: &[],
        modules: &[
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
                "kernel/src/docstore.ts",
                "ec77d566ae551c8831164a5296446a74d33f6aa6870f3f3bf58e319d3e33137b",
            ),
            (
                "kernel/src/docstoreport.ts",
                "087367eaed1fd37aee07bb22fbbf8e86197ee52fb48cdda2104d17a9262a6662",
            ),
            (
                "kernel/src/i18n.ts",
                "f0aeb00813a48d11036de43b03ace84efd4e705ccd3529dd25b123d75c636423",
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
                "kernel/src/sync/blobs.ts",
                "814f041dda20ac386f3f8b5973c8502dd835f2ec4c5e5535c7744317a8b7a41b",
            ),
            (
                "kernel/src/sync/online.ts",
                "92c0e5afcda2145dacaf5f1deacdd6e54f3a60c808279edf5dfcf18a4c5eddaf",
            ),
            (
                "kernel/src/update.ts",
                "07807a7d15fc0cedf67c87fcbe22ec1260cbef01a7b1c27c557f1aa50a7fb48b",
            ),
            (
                "spaces/src/docclass.ts",
                "d06164f7d33f3fe60da0473b6062c6de8c712e276b3361b8c57ae09cf5c0e578",
            ),
            (
                "spaces/src/i18n.ts",
                "a02223b262abe1cee0a05f5b775c603846f1aeca4e00e1e007068b68862ed9fd",
            ),
            (
                "spaces/src/i18n/packed.ts",
                "d4af255aecac6a1069bb92625c27371e6843b62c600178e9c3d2a0036448264a",
            ),
            (
                "spaces/src/reading.ts",
                "8da4733607d0434a317318270eea342974499962168e815848697a0a758f82d5",
            ),
            (
                "spaces/src/share.ts",
                "d882be37f521b8417c210797ca526682f46ffda7410de6c49fcc5b809c5fe82a",
            ),
        ],
    },
    Rig {
        name: "slides-autolink",
        extension: "ts",
        pin: "dafebba17f7a3c8c4b0a8d8a366d6f5a109666fadca2b0c42633541de2075377",
        terminal: true,
        minimum: 18,
        reads: &[],
        modules: &[
            (
                "kernel/src/tokenize.ts",
                "c9492366e8378aff98f29948c3982b435d7fe94909a35e488f3f2e0b4b9b9ab2",
            ),
            (
                "slides/src/editor/codefence.ts",
                "129faca5a8d3447763a3634dfcb07cb6b68410d4f4889bbb7a8583248930df84",
            ),
            (
                "slides/src/editor/listindent.ts",
                "54c417a2def7e7668e1e94042a53bc7fa36d4075dcc424a46db86f8776d667a2",
            ),
            (
                "slides/src/editor/markdown.ts",
                "b09905ffdb95002cb4c69dbd1c1b5eeffc3fdb60596d94bca9d7c15a74789e9d",
            ),
            (
                "slides/src/editor/typedlist.ts",
                "802091bd2e8e610de2b903375c47f6e1fad1931fa64f88959b1391fd46343d2e",
            ),
            (
                "slides/src/model.ts",
                "00986ecabeb3e6b7b4308e5dc60518a4ff615125df16ee07e046a65a384588a9",
            ),
        ],
    },
    Rig {
        name: "slides-backslash",
        extension: "ts",
        pin: "39f34aceb21db622cc7f241e0068308b152ca0648dcab7b0d32b0c17e5d5a76c",
        terminal: true,
        minimum: 23,
        reads: &[],
        modules: &[
            (
                "kernel/src/tokenize.ts",
                "c9492366e8378aff98f29948c3982b435d7fe94909a35e488f3f2e0b4b9b9ab2",
            ),
            (
                "slides/src/editor/codefence.ts",
                "129faca5a8d3447763a3634dfcb07cb6b68410d4f4889bbb7a8583248930df84",
            ),
            (
                "slides/src/editor/listindent.ts",
                "54c417a2def7e7668e1e94042a53bc7fa36d4075dcc424a46db86f8776d667a2",
            ),
            (
                "slides/src/editor/markdown.ts",
                "b09905ffdb95002cb4c69dbd1c1b5eeffc3fdb60596d94bca9d7c15a74789e9d",
            ),
            (
                "slides/src/editor/typedlist.ts",
                "802091bd2e8e610de2b903375c47f6e1fad1931fa64f88959b1391fd46343d2e",
            ),
            (
                "slides/src/model.ts",
                "00986ecabeb3e6b7b4308e5dc60518a4ff615125df16ee07e046a65a384588a9",
            ),
        ],
    },
    Rig {
        name: "slides-paste-spaces",
        extension: "ts",
        pin: "e06857c948746a14724f7c0e0b5368a137753f7452afd334e15499c9ed69e171",
        terminal: true,
        minimum: 8,
        reads: &[],
        modules: &[
            (
                "convert/src/pptx-write/fonts.ts",
                "8b2f60d683c94e4b3cc7cc070632719fa6e1ca13f75932047e46869bd8847f72",
            ),
            (
                "convert/src/pptx-write/text.ts",
                "86a95ce1487d763af62b051e49fb5a538e1484d7f79c0fe68023be46a228448c",
            ),
            (
                "convert/src/types.ts",
                "e884d166fda718b53928507005bf37313903e50e6ace1af3511a3fbafb8cc966",
            ),
            (
                "convert/src/xmlout.ts",
                "29e14e52e8b2523ade756d332ece251f211906ae7546909a9ba1d35ad1ec9ebb",
            ),
            (
                "kernel/src/tokenize.ts",
                "c9492366e8378aff98f29948c3982b435d7fe94909a35e488f3f2e0b4b9b9ab2",
            ),
            (
                "slides/src/editor/codefence.ts",
                "129faca5a8d3447763a3634dfcb07cb6b68410d4f4889bbb7a8583248930df84",
            ),
            (
                "slides/src/editor/listindent.ts",
                "54c417a2def7e7668e1e94042a53bc7fa36d4075dcc424a46db86f8776d667a2",
            ),
            (
                "slides/src/editor/markdown.ts",
                "b09905ffdb95002cb4c69dbd1c1b5eeffc3fdb60596d94bca9d7c15a74789e9d",
            ),
            (
                "slides/src/editor/typedlist.ts",
                "802091bd2e8e610de2b903375c47f6e1fad1931fa64f88959b1391fd46343d2e",
            ),
            (
                "slides/src/model.ts",
                "00986ecabeb3e6b7b4308e5dc60518a4ff615125df16ee07e046a65a384588a9",
            ),
        ],
    },
];
