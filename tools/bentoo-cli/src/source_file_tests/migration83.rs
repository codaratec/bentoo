// SPDX-License-Identifier: MIT
use super::*;

pub(super) const MIGRATION83: &[Rig] = &[Rig {
    name: "mail-rust-search",
    extension: "ts",
    pin: "1c40599e6dc9fd4cf2e160b7f768a19deb33dae1e67e2b367b476d2e48554590",
    terminal: false,
    minimum: 17494,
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
            "mail/src/runtime-bytes.generated.ts",
            "9a400f6bd2778aff282f2ac26ca5d42f2f9908ff777efd72452d4fc6c05a6946",
        ),
        (
            "mail/src/runtime.ts",
            "d24e34f6d23bf16014293830328137273af493086fdb90c31f7cc3a5c14c20e6",
        ),
        (
            "mail/src/search-core.ts",
            "f235e9413ff6a9631b0b4399332a783da5e913e4277bb766f20431cd3200b8e5",
        ),
        (
            "mail/src/search-reference.ts",
            "47ba5e14578ebde76ab56c2f095455d3503ae34c8605bcc55d5c393de5fd79e9",
        ),
        (
            "mail/src/search.ts",
            "704376a475754f1cb15b2931891408ea1b717f8d3b1165d36b2ac3e85fd99e19",
        ),
    ],
}];
