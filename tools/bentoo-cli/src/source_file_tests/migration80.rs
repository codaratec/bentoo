// SPDX-License-Identifier: MIT
use super::*;

pub(super) const MIGRATION80: &[Rig] = &[Rig {
    name: "talk-rust-text",
    extension: "ts",
    pin: "d5356f9ae4470c74c800b3fb54b6cb027ba0298e16f03e13b4f72cdfad6d4a78",
    terminal: false,
    minimum: 12197,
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
            "talk/src/docclass.ts",
            "8ba03835138c329a47ce855bf530b3f5ee70d489324f28cb6a7d1adbcb419cc3",
        ),
        (
            "talk/src/md-reference.ts",
            "ec88dff266abe7dd941a80607d695ae570379e7de06a3770d3272d974df6c72a",
        ),
        (
            "talk/src/md.ts",
            "14e1dce93ab1b34ba9b84848dca510daf0cede89cdcda82bd256b1136c4ca427",
        ),
        (
            "talk/src/model.ts",
            "e170fd27f44e0d552de689d1377e0576dbbd7ca07d43ac3133755f7bdab23ccc",
        ),
        (
            "talk/src/runtime-bytes.generated.ts",
            "bf1f2e339f96a96811629732a726e0762effcb990182625d147fd24eb85c7ccf",
        ),
        (
            "talk/src/runtime-core.ts",
            "238bf03f3d15dfaf860aef775d3d855a16438a9b26bf6d51e5ef368d4fa09970",
        ),
        (
            "talk/src/runtime.ts",
            "d24e34f6d23bf16014293830328137273af493086fdb90c31f7cc3a5c14c20e6",
        ),
        (
            "talk/src/text-core.ts",
            "69766d8fd1a3d880788305e74d5c36eb7d33c651488ecbe6b3f747a31e5e69da",
        ),
        (
            "talk/src/text-reference.ts",
            "db175e2bc9312fd66c642047badd3c4987018398d6d7c0b0030d311a6b6a7309",
        ),
    ],
}];
