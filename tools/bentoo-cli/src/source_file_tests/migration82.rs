// SPDX-License-Identifier: MIT
use super::*;

pub(super) const MIGRATION82: &[Rig] = &[Rig {
    name: "spaces-rust-calc",
    extension: "ts",
    pin: "cc9a532765c5f57107f0c66a5677d57bb2e9da69b457594047b41c76d8db52cf",
    terminal: false,
    minimum: 6314,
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
            "spaces/src/calc-compat.ts",
            "9dd088dd8545dba2843ad28fcfd695ba4a715e4cce55359fb3a77ae7a091ddc2",
        ),
        (
            "spaces/src/calc-runtime.ts",
            "abd0ccf0a29d6206f38cdcf0fb18f2c7ecbce1002c6babcda060bf280846d6d4",
        ),
        (
            "spaces/src/calc.ts",
            "6c97e7e287b97b276ffbfe3e70d1b60b392dae03aece64380e60c19f870c45ae",
        ),
        (
            "spaces/src/runtime-bytes.generated.ts",
            "19166320f9d4e6068e5c088fa54ea5a1adee00fe7c7aff0d84cd96ec449db6ad",
        ),
        (
            "spaces/src/runtime.ts",
            "d24e34f6d23bf16014293830328137273af493086fdb90c31f7cc3a5c14c20e6",
        ),
    ],
}];
