// SPDX-License-Identifier: MIT
//! Complete original sources reviewed in migration 37; never generated at build time.
//!
//! Every entry was derived from the unchanged rig with a developer-side trace under
//! its original Node runtime (exit status, printed assertion count, the repository
//! files it reads) and is re-measured by the native driver once registered.
use super::Rig;
pub(super) const MIGRATION37: &[Rig] = &[
    // scripts/test-draw-model.ts
    Rig {
        name: "draw-model",
        extension: "ts",
        pin: "996baa0e67e8b547083d262025173f06e49b819fc26abc2f7350a5cb278da76b",
        terminal: false,
        minimum: 229,
        reads: &[],
        modules: &[
            (
                "draw/src/model.ts",
                "edc9c190add0870a8d7a8064b74f8b8db6200b44355c32cd226c9bb5d024914f",
            ),
            (
                "draw/src/starter.ts",
                "a827945105fe951de5366c1075e01587e0fdda830d5e78ab567954a3d348ce51",
            ),
        ],
    },
    // scripts/test-draw-store.ts
    Rig {
        name: "draw-store",
        extension: "ts",
        pin: "578b89c512f7c0c9e0fdd94bf6cec9b591d496216998e99b5d3d6a870c395c8e",
        terminal: false,
        minimum: 264,
        reads: &[],
        modules: &[
            (
                "draw/src/autosave.ts",
                "64ad4a75603f05a502e05043171bb5dda3fa7754d2a2db40821f78461a20ade5",
            ),
            (
                "draw/src/model.ts",
                "edc9c190add0870a8d7a8064b74f8b8db6200b44355c32cd226c9bb5d024914f",
            ),
            (
                "draw/src/store.ts",
                "413375cedae42659d9c2160e19769c50ca5ba9cafedc6154e110d09cf722b814",
            ),
            (
                "kernel/src/app.ts",
                "6f6afb2172a963200d9eaa7bbf7f81e0d56245f3730f9ea9134d557a6ebdb75d",
            ),
            (
                "kernel/src/autosave.ts",
                "1d44be21c6a25e81e1d77d51c2a24c84348504a19eebb3c1b2ae884b443d34c7",
            ),
            (
                "kernel/src/brand.ts",
                "d42745b86a08c07ef8848945f504d62884b3d8a1d6a166902e57528f2a8f0d86",
            ),
            (
                "kernel/src/doc.ts",
                "fc6279d51367071afb03279e92c50b765c44321ee4f3b3084ab5c405148fa537",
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
                "kernel/src/net.ts",
                "7bd2d3121623730f4d2d2284757f365db637219df1d61a41b8fb53e09bb0b22a",
            ),
            (
                "kernel/src/runtime.ts",
                "1d0893a8dd49acf30db6270d9b0c68aa90b70b06986005da9dd6259d3148dbd2",
            ),
            (
                "kernel/src/save.ts",
                "e091df8c5df49ad7ecfd1029a7f39a33ae4f41079f9c8720b060f92feb2659ba",
            ),
            (
                "kernel/src/storage.ts",
                "a9032f01240ee24ca2ba968d8373def1dfe30978cd76e5f57c1f0f7de50a0a77",
            ),
        ],
    },
    // scripts/test-talk-model.ts
    Rig {
        name: "talk-model",
        extension: "ts",
        pin: "c6662dd43cb79d706b3cc9096aae915da0cefcafedf7060e82c463f0737b3d56",
        terminal: false,
        minimum: 166,
        reads: &[],
        modules: &[
            (
                "kernel/src/docfields.ts",
                "76cda4a200fd2b35305d7b4d0b4d31df6fb954c537768d5760794bc41cc53c69",
            ),
            (
                "kernel/src/net.ts",
                "7bd2d3121623730f4d2d2284757f365db637219df1d61a41b8fb53e09bb0b22a",
            ),
            (
                "kernel/src/runtime.ts",
                "1d0893a8dd49acf30db6270d9b0c68aa90b70b06986005da9dd6259d3148dbd2",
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
                "kernel/src/sync/crdt.ts",
                "577e538a0c856d15bfde67deb57e4e3b58920b55a0860254a1f0e08978fdf6ea",
            ),
            (
                "talk/src/docclass.ts",
                "8ba03835138c329a47ce855bf530b3f5ee70d489324f28cb6a7d1adbcb419cc3",
            ),
            (
                "talk/src/keep.ts",
                "28918976d69e8bbd6f499b8abd11ae787c94ad5c262548081bc8bef1dabb0595",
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
                "talk/src/share.ts",
                "926f8a3992cc9691c750ab0ddf57e746047b3f3eea82595efefeea798734544b",
            ),
            (
                "talk/src/starter.ts",
                "adfc97926605792425e0d394e71cc5f43d97e09ded49e8a4e9e1609a3c779466",
            ),
            (
                "talk/src/sync/crdt.ts",
                "9b75a78488cd44996e083aad27998ce61fc0a1a2d098e6fc19875eeb455637b2",
            ),
            (
                "talk/src/tabfiles.ts",
                "c6ed37a0f2138b15a84faa4e94725989b9719408d9aa006ea7dd71efe5461d66",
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
    },
    // scripts/test-talk-sync.ts
    Rig {
        name: "talk-sync",
        extension: "ts",
        pin: "aa6e91fd80a4a9772c4b2ba6445d8426d04368a0a1dd53c82b6bba5135eaae9a",
        terminal: false,
        minimum: 60,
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
                "kernel/src/sync/crdt.ts",
                "577e538a0c856d15bfde67deb57e4e3b58920b55a0860254a1f0e08978fdf6ea",
            ),
            (
                "talk/src/docclass.ts",
                "8ba03835138c329a47ce855bf530b3f5ee70d489324f28cb6a7d1adbcb419cc3",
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
                "talk/src/sync/crdt.ts",
                "9b75a78488cd44996e083aad27998ce61fc0a1a2d098e6fc19875eeb455637b2",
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
    },
    // scripts/test-dash-viz3d.ts
    Rig {
        name: "dash-viz3d",
        extension: "ts",
        pin: "d374f244c1527c769e6e1bd602c750beb3ce62ae0ca7f9132dd20281f56b38c8",
        terminal: false,
        minimum: 143,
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
