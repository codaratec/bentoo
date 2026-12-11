// SPDX-License-Identifier: MIT
//! Complete original sources reviewed in migration 34; never generated at build time.
//!
//! Every entry was derived from the unchanged rig with a developer-side trace under
//! its original Node runtime (exit status, printed assertion count, the repository
//! files it reads) and is re-measured by the native driver once registered.
use super::Rig;
pub(super) const MIGRATION34: &[Rig] = &[
    // scripts/test-mail-invite.ts
    Rig {
        name: "mail-invite",
        extension: "ts",
        pin: "56397c04695c43f35a84a2388ca8d7e803818ad962ea4032312047cd3aae8159",
        terminal: false,
        minimum: 41,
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
                "mail/src/grants.ts",
                "71fced14e25edf66950c50497a20c67a7d6ec3b80fb543514f18b50081375d4e",
            ),
            (
                "mail/src/ical.ts",
                "7c261efbd92a8bca4c14729b7d99181b006fc666509e0aab3a609694e95c016e",
            ),
            (
                "mail/src/invite-core.ts",
                "f42eaee8ad18de1ab788513eb052af43b8fef79b1eb173dfd289d368b23c225a",
            ),
            (
                "mail/src/mime-core.ts",
                "02b11f1d1e9b8999e9a9990c276e375f10f16aa17f3951af5a4ae701b004192b",
            ),
            (
                "mail/src/mime-reference.ts",
                "ced6f05c86571c6bae55aed01878c93cb88e923601adb3ac7a896d882f030441",
            ),
            (
                "mail/src/mime.ts",
                "b9c42f49c5f3ea60f1738fef7f928989f702a492523d04b59c21b715c3b48b77",
            ),
            (
                "mail/src/model.ts",
                "6a5108626e5081693f32ba4d6f237751abe5219d02ee08098bcea85c0fac0c3a",
            ),
            (
                "mail/src/runtime-bytes.generated.ts",
                "9a400f6bd2778aff282f2ac26ca5d42f2f9908ff777efd72452d4fc6c05a6946",
            ),
            (
                "mail/src/runtime.ts",
                "d24e34f6d23bf16014293830328137273af493086fdb90c31f7cc3a5c14c20e6",
            ),
        ],
    },
    // scripts/test-dash-formula.ts
    Rig {
        name: "dash-formula",
        extension: "ts",
        pin: "25cfb31e39932a016ee36d608d493927d8f620e8c70d78cfe10ef4a8484416fe",
        terminal: false,
        minimum: 55,
        reads: &[],
        modules: &[
            (
                "dash/src/a1.ts",
                "08c7c49162654d4dde7b5f33d42400b9997da9432f8d9f046930fd27d4e14ea4",
            ),
            (
                "dash/src/chart.ts",
                "12401f3c54beb96c143081efd7d206543bbdc92f15af693235b3ecc03894a8b2",
            ),
            (
                "dash/src/color.ts",
                "24ab93480f063454fc089a7805c35a2e1fc0d26a4dc7ae0ae9c514b44e82a732",
            ),
            (
                "dash/src/datetime.ts",
                "94fac4aff76f058b0a56a8e88d84e73b080d558c8bb8060766a61171efedef7c",
            ),
            (
                "dash/src/filter-recovery.ts",
                "c75eaa4be0ad164b69d9a86148fa8519a444525ed70ad7a95fa30b46bbd39654",
            ),
            (
                "dash/src/filter-reference.ts",
                "36b0162819defd1aaf3c9fffa045faba5fb1f193b21f418a0a753158a10897c7",
            ),
            (
                "dash/src/filter.ts",
                "ae9b054b35c0882ed0be0050419409e3c600b27fb1fc2d1948563388b26496c3",
            ),
            (
                "dash/src/format.ts",
                "18f5dc8420c430c7ad0eb3f6557279fdb9b1510d044aaffc3fe339ae105bf7fa",
            ),
            (
                "dash/src/formula-reference.ts",
                "7c013fee5c34ebb719ed3cdb00cb1837fdfa324dc37d208c97d1479827875d1b",
            ),
            (
                "dash/src/formula.ts",
                "09b0bbc1d441441582019d9240da31ec0c9daede856563d9f350cfe1bc19e442",
            ),
            (
                "dash/src/gl.ts",
                "3714cd53f99a2fc4b333850515203134a5c659f01552720347555c46ac312441",
            ),
            (
                "dash/src/i18n.ts",
                "68c3b61ad1e02e14a5162bc383d5cef2fe3eb9a333f486bf3bc7d902afa9d397",
            ),
            (
                "dash/src/i18n/packed.ts",
                "52bab4a1ca026241e0aeaabc629100c5aafdaa3b0eb8a5423dfaa411af17707c",
            ),
            (
                "dash/src/import.ts",
                "1964ebb0db5bc9a9d75421f7347fb16770b4fb00c59171d30fa24df36071e40d",
            ),
            (
                "dash/src/model.ts",
                "a448ca26e05c725b30f96b1b0fa69969cd2d1a6bf6851b54539b37019f1f92a1",
            ),
            (
                "dash/src/placement.ts",
                "9d61aa1f9b1f303aa7300150aa6123445caa9811ad0614f15ce65d0a03b819af",
            ),
            (
                "dash/src/rowcol.ts",
                "bfea522ba31bf4504479a1aa4dea20d0d96802d73d9c76728278933b6442c524",
            ),
            (
                "dash/src/runtime-bytes.generated.ts",
                "a0dd3c026cc85fe9504932454680c7f3d0f082c1b389e20b0548c5d828fb5be1",
            ),
            (
                "dash/src/runtime.ts",
                "d24e34f6d23bf16014293830328137273af493086fdb90c31f7cc3a5c14c20e6",
            ),
            (
                "dash/src/steps.ts",
                "b15765b4e927f09dc84f58bb272542b4b2cb977631fb4aa625d88538c7cf3373",
            ),
            (
                "dash/src/store.ts",
                "6c797bd418e060b7a5d5b8bc7770f647a349daca70d52ff936676a6033497bc1",
            ),
            (
                "dash/src/tocolumns.ts",
                "753d9a85c73daab039446257b7ec86c35757c622502ff2f50bd873a1ffea2887",
            ),
            (
                "dash/src/viz3d.ts",
                "3de4fa1b9e3cc83d5bf79ffc24ab7f6675fb9e89cbfa64f75861e0b69de61287",
            ),
            (
                "kernel/src/anim.ts",
                "07ee321f5a4d48c48ffa9b766625f40bf187f6aa46525b248d60826f283afd33",
            ),
            (
                "kernel/src/brand.ts",
                "d42745b86a08c07ef8848945f504d62884b3d8a1d6a166902e57528f2a8f0d86",
            ),
            (
                "kernel/src/charts.ts",
                "f9fcf639bba40d01c22b0797d570216e69277a6880ace0dad70cf4bf71956e24",
            ),
            (
                "kernel/src/docfields.ts",
                "76cda4a200fd2b35305d7b4d0b4d31df6fb954c537768d5760794bc41cc53c69",
            ),
            (
                "kernel/src/i18n.ts",
                "f0aeb00813a48d11036de43b03ace84efd4e705ccd3529dd25b123d75c636423",
            ),
            (
                "kernel/src/runtime.ts",
                "1d0893a8dd49acf30db6270d9b0c68aa90b70b06986005da9dd6259d3148dbd2",
            ),
            (
                "kernel/src/storage.ts",
                "a9032f01240ee24ca2ba968d8373def1dfe30978cd76e5f57c1f0f7de50a0a77",
            ),
        ],
    },
    // scripts/test-dash-a1.ts
    Rig {
        name: "dash-a1",
        extension: "ts",
        pin: "06f2212e348b7415c7099b05721ed507b270b1e903cb0d6e79d430c3a3b94930",
        terminal: false,
        minimum: 114,
        reads: &[],
        modules: &[(
            "dash/src/a1.ts",
            "08c7c49162654d4dde7b5f33d42400b9997da9432f8d9f046930fd27d4e14ea4",
        )],
    },
    // scripts/test-dash-gl.ts
    Rig {
        name: "dash-gl",
        extension: "ts",
        pin: "bea3f3d62ecb313926afd3cf12a17f14b5959206ed98a79d8e6d749658b265a1",
        terminal: false,
        minimum: 73,
        reads: &[],
        modules: &[(
            "dash/src/gl.ts",
            "3714cd53f99a2fc4b333850515203134a5c659f01552720347555c46ac312441",
        )],
    },
    // scripts/test-dash-import.ts
    Rig {
        name: "dash-import",
        extension: "ts",
        pin: "285fd342d6a140f7690c85966e43a6ebb81080a9a6c804f903338e609a7ba787",
        terminal: false,
        minimum: 52,
        reads: &[],
        modules: &[
            (
                "dash/src/a1.ts",
                "08c7c49162654d4dde7b5f33d42400b9997da9432f8d9f046930fd27d4e14ea4",
            ),
            (
                "dash/src/chart.ts",
                "12401f3c54beb96c143081efd7d206543bbdc92f15af693235b3ecc03894a8b2",
            ),
            (
                "dash/src/color.ts",
                "24ab93480f063454fc089a7805c35a2e1fc0d26a4dc7ae0ae9c514b44e82a732",
            ),
            (
                "dash/src/datetime.ts",
                "94fac4aff76f058b0a56a8e88d84e73b080d558c8bb8060766a61171efedef7c",
            ),
            (
                "dash/src/filter-recovery.ts",
                "c75eaa4be0ad164b69d9a86148fa8519a444525ed70ad7a95fa30b46bbd39654",
            ),
            (
                "dash/src/filter-reference.ts",
                "36b0162819defd1aaf3c9fffa045faba5fb1f193b21f418a0a753158a10897c7",
            ),
            (
                "dash/src/filter.ts",
                "ae9b054b35c0882ed0be0050419409e3c600b27fb1fc2d1948563388b26496c3",
            ),
            (
                "dash/src/format.ts",
                "18f5dc8420c430c7ad0eb3f6557279fdb9b1510d044aaffc3fe339ae105bf7fa",
            ),
            (
                "dash/src/formula-reference.ts",
                "7c013fee5c34ebb719ed3cdb00cb1837fdfa324dc37d208c97d1479827875d1b",
            ),
            (
                "dash/src/formula.ts",
                "09b0bbc1d441441582019d9240da31ec0c9daede856563d9f350cfe1bc19e442",
            ),
            (
                "dash/src/gl.ts",
                "3714cd53f99a2fc4b333850515203134a5c659f01552720347555c46ac312441",
            ),
            (
                "dash/src/i18n.ts",
                "68c3b61ad1e02e14a5162bc383d5cef2fe3eb9a333f486bf3bc7d902afa9d397",
            ),
            (
                "dash/src/i18n/packed.ts",
                "52bab4a1ca026241e0aeaabc629100c5aafdaa3b0eb8a5423dfaa411af17707c",
            ),
            (
                "dash/src/import.ts",
                "1964ebb0db5bc9a9d75421f7347fb16770b4fb00c59171d30fa24df36071e40d",
            ),
            (
                "dash/src/model.ts",
                "a448ca26e05c725b30f96b1b0fa69969cd2d1a6bf6851b54539b37019f1f92a1",
            ),
            (
                "dash/src/placement.ts",
                "9d61aa1f9b1f303aa7300150aa6123445caa9811ad0614f15ce65d0a03b819af",
            ),
            (
                "dash/src/rowcol.ts",
                "bfea522ba31bf4504479a1aa4dea20d0d96802d73d9c76728278933b6442c524",
            ),
            (
                "dash/src/runtime-bytes.generated.ts",
                "a0dd3c026cc85fe9504932454680c7f3d0f082c1b389e20b0548c5d828fb5be1",
            ),
            (
                "dash/src/runtime.ts",
                "d24e34f6d23bf16014293830328137273af493086fdb90c31f7cc3a5c14c20e6",
            ),
            (
                "dash/src/steps.ts",
                "b15765b4e927f09dc84f58bb272542b4b2cb977631fb4aa625d88538c7cf3373",
            ),
            (
                "dash/src/store.ts",
                "6c797bd418e060b7a5d5b8bc7770f647a349daca70d52ff936676a6033497bc1",
            ),
            (
                "dash/src/tocolumns.ts",
                "753d9a85c73daab039446257b7ec86c35757c622502ff2f50bd873a1ffea2887",
            ),
            (
                "dash/src/viz3d.ts",
                "3de4fa1b9e3cc83d5bf79ffc24ab7f6675fb9e89cbfa64f75861e0b69de61287",
            ),
            (
                "kernel/src/anim.ts",
                "07ee321f5a4d48c48ffa9b766625f40bf187f6aa46525b248d60826f283afd33",
            ),
            (
                "kernel/src/brand.ts",
                "d42745b86a08c07ef8848945f504d62884b3d8a1d6a166902e57528f2a8f0d86",
            ),
            (
                "kernel/src/charts.ts",
                "f9fcf639bba40d01c22b0797d570216e69277a6880ace0dad70cf4bf71956e24",
            ),
            (
                "kernel/src/docfields.ts",
                "76cda4a200fd2b35305d7b4d0b4d31df6fb954c537768d5760794bc41cc53c69",
            ),
            (
                "kernel/src/i18n.ts",
                "f0aeb00813a48d11036de43b03ace84efd4e705ccd3529dd25b123d75c636423",
            ),
            (
                "kernel/src/runtime.ts",
                "1d0893a8dd49acf30db6270d9b0c68aa90b70b06986005da9dd6259d3148dbd2",
            ),
            (
                "kernel/src/storage.ts",
                "a9032f01240ee24ca2ba968d8373def1dfe30978cd76e5f57c1f0f7de50a0a77",
            ),
        ],
    },
];
