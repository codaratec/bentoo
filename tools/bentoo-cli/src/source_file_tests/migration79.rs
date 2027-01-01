// SPDX-License-Identifier: MIT
use super::*;

pub(super) const MIGRATION79: &[Rig] = &[Rig {
    name: "spaces-rust-runtime",
    extension: "ts",
    pin: "973ea0b8dfb66895efeca88de157c7c8f0edd33c17230f5f81c77bd4fe040098",
    terminal: false,
    minimum: 10267,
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
            "spaces/src/docclass.ts",
            "d06164f7d33f3fe60da0473b6062c6de8c712e276b3361b8c57ae09cf5c0e578",
        ),
        (
            "spaces/src/docmaps.ts",
            "3f3a1d13230f704c136301544fa54fa66d513193ebd3a2defb395ade218ef0dd",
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
            "spaces/src/marks.ts",
            "9e4929da9b6a95ce5fa7dd9299cb1499a078b523bfd996bcfc335d6ae9224e55",
        ),
        (
            "spaces/src/model.ts",
            "ec935a5b55807bece3001688cfaf849130bab7ddb22a2d3823b13406e3ead645",
        ),
        (
            "spaces/src/runtime-bytes.generated.ts",
            "19166320f9d4e6068e5c088fa54ea5a1adee00fe7c7aff0d84cd96ec449db6ad",
        ),
        (
            "spaces/src/runtime-index.ts",
            "eae023e18e13cd48453352d32fde3bdb9e32ccd57913c829fe1d015996e8ad7d",
        ),
        (
            "spaces/src/runtime.ts",
            "d24e34f6d23bf16014293830328137273af493086fdb90c31f7cc3a5c14c20e6",
        ),
        (
            "spaces/src/sanitize.ts",
            "34e35674c0ca3090f0d597b7f8fede8ca910117317001c17dfc97618f2624114",
        ),
    ],
}];
