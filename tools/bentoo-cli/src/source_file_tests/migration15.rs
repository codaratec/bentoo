// SPDX-License-Identifier: MIT
// Complete original bodies / actual native esbuild graphs reviewed at 58ebb9c8.
// Minimums measured from complete original runs, with the real performance clock.
use super::Rig;
pub(super) const MIGRATION15: &[Rig] = &[
    Rig {
        name: "type-chrome",
        extension: "ts",
        pin: "3cfaf3dd2fd3b49f5dbc589c536f16c6ad518508c82ee434341f980f1c991930",
        terminal: false,
        minimum: 54,
        // The original globs every direct .ts source through its directory
        // rule; it has no runtime imports. Do not replace that with a list.
        reads: &[],
        modules: &[],
    },
    Rig {
        name: "spaces-mentions",
        extension: "ts",
        pin: "1488cd30dcfb9eca8e9e76ae30b173efe098feae97fabe6eda06b7e1320841f9",
        terminal: true,
        minimum: 59,
        reads: &[],
        modules: &[
            (
                "spaces/src/mentions.ts",
                "ff1b901087db0f60c8b1811dcf8436d408ed3d5643c11a2555ec6822727001ed",
            ),
            (
                "spaces/src/marks.ts",
                "9e4929da9b6a95ce5fa7dd9299cb1499a078b523bfd996bcfc335d6ae9224e55",
            ),
            (
                "spaces/src/sanitize.ts",
                "34e35674c0ca3090f0d597b7f8fede8ca910117317001c17dfc97618f2624114",
            ),
            (
                "spaces/src/embed.ts",
                "0c24df6fd6c35c9de1120c418feb19f388b908ec4c5d0280e28e39cb9f0d7e9c",
            ),
            (
                "spaces/src/index-links.ts",
                "10f16992a4b2f75824807710e20c600b999ccddc9491fc161584ef3561d33cef",
            ),
            (
                "kernel/src/docfields.ts",
                "76cda4a200fd2b35305d7b4d0b4d31df6fb954c537768d5760794bc41cc53c69",
            ),
            (
                "kernel/src/runtime.ts",
                "1d0893a8dd49acf30db6270d9b0c68aa90b70b06986005da9dd6259d3148dbd2",
            ),
            (
                "spaces/src/runtime-bytes.generated.ts",
                "19166320f9d4e6068e5c088fa54ea5a1adee00fe7c7aff0d84cd96ec449db6ad",
            ),
            (
                "spaces/src/runtime.ts",
                "d24e34f6d23bf16014293830328137273af493086fdb90c31f7cc3a5c14c20e6",
            ),
            (
                "spaces/src/runtime-index.ts",
                "eae023e18e13cd48453352d32fde3bdb9e32ccd57913c829fe1d015996e8ad7d",
            ),
            (
                "spaces/src/docclass.ts",
                "d06164f7d33f3fe60da0473b6062c6de8c712e276b3361b8c57ae09cf5c0e578",
            ),
            (
                "spaces/src/docmaps.ts",
                "3f3a1d13230f704c136301544fa54fa66d513193ebd3a2defb395ade218ef0dd",
            ),
            (
                "spaces/src/model.ts",
                "ec935a5b55807bece3001688cfaf849130bab7ddb22a2d3823b13406e3ead645",
            ),
        ],
    },
];
