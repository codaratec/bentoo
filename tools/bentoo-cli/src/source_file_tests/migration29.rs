// SPDX-License-Identifier: MIT
//! Complete original sources reviewed in migration 29; never generated at build time.
//!
//! Every entry was derived from the unchanged rig with a developer-side trace under
//! its original Node runtime (exit status, printed assertion count, the repository
//! files it reads) and is re-measured by the native driver once registered.
use super::Rig;
pub(super) const MIGRATION29: &[Rig] = &[
    // scripts/test-type-model.ts
    Rig {
        name: "type-model",
        extension: "ts",
        pin: "6b7c7e9505a5ea48127bf156c9573f2151078a19e7cb0689f0f4bf50cd566eb1",
        terminal: false,
        minimum: 33,
        reads: &[],
        modules: &[
            (
                "kernel/src/brand.ts",
                "d42745b86a08c07ef8848945f504d62884b3d8a1d6a166902e57528f2a8f0d86",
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
            (
                "kernel/src/svgsafe.ts",
                "b2211b3f1e1aa175611c44f1d01ec27f6cf4a252f9979af6acab5a8c87d0470f",
            ),
            (
                "kernel/src/sync/crdt.ts",
                "577e538a0c856d15bfde67deb57e4e3b58920b55a0860254a1f0e08978fdf6ea",
            ),
            (
                "type/src/canon.ts",
                "4cb21daac74193050cea741b831646d7aaf2fef9e5c3728ff3d91cff5bd0b3e9",
            ),
            (
                "type/src/cite.ts",
                "63eb617204f0c5234e88b7bcd578213e3abddc576fa9db29fd9efaa7e209938f",
            ),
            (
                "type/src/cite/bibtex.ts",
                "a17b5310353850f5cd21944183d8662db12fa2734b9d2e325227f5d22e3bce36",
            ),
            (
                "type/src/cite/format.ts",
                "8b084ecb09408a326af9ce57166f899352fa92dd2d4faf67b089b02b6f17a244",
            ),
            (
                "type/src/cite/types.ts",
                "63101da7749e3806dce000f0e7299a03193a5eae59cfd186ef3bf7a54b1177c1",
            ),
            (
                "type/src/comments.ts",
                "cbcb46411c19640668a80307cfe58bd7302056bb34b37302ae4341f04126535d",
            ),
            (
                "type/src/docclass.ts",
                "ccecf7818375adaae98981cfa140702172cb3f7aca82f14bdaa1bd878e7adfd6",
            ),
            (
                "type/src/docstyles.ts",
                "dc65ec57dea6d4bbe474cb2d190baa62cc2bdb606547b5dac0170247921c6237",
            ),
            (
                "type/src/editor.ts",
                "add995746f67d12a74e077d93168d9cfd05db2c5935ba690a40c44e07aba94b0",
            ),
            (
                "type/src/embed.ts",
                "53cd1d31335458bb9cc72a3dcbc66f2a5b6a5eb74405bb806544af50114afafe",
            ),
            (
                "type/src/features.ts",
                "a3487804bbbbd424771f0934644e58c616ed168572d15e3ca7e254ae7a11d5cb",
            ),
            (
                "type/src/fields.ts",
                "0a099a5ee7f6d7135a937630b6fcac66c5190ca07b58442ca2ac48399c218716",
            ),
            (
                "type/src/i18n.ts",
                "5717ffe80c9a4e4781c1290834c789d67bb1d5f8c83a90fbda40396f9520a2ff",
            ),
            (
                "type/src/i18n/packed.ts",
                "bf34cc078995afca73035b2a62b2c4b1c501c949eb491a58e976668f161caa4a",
            ),
            (
                "type/src/inline.ts",
                "ddf86ebbee34b430304af4ad2e2335d713f56749e8f5ef42d156f6433d8652e6",
            ),
            (
                "type/src/layout-compat.ts",
                "3916b28e0266e25b3ec134de70cd8ec0eafb34113cc3b80bc52f8f1e8b7162ba",
            ),
            (
                "type/src/layout-core.ts",
                "2075b2be3abdaff4eaf072b21f96c694dafbbbaddf5d0b415f5f2294759755cd",
            ),
            (
                "type/src/layout.ts",
                "c2bc18ffcc7cec96c6d6ae038589b53e25523958e6f2fc42f6dccce78385a57f",
            ),
            (
                "type/src/math.ts",
                "77808dd457370c7464e8e97c3c4d1f0db1df7e751c3d8172eb9677499b2bc8b9",
            ),
            (
                "type/src/math/layout-compat.ts",
                "1fbca4d549bcefef3665702742d28b5b3d1e7974f5954a45722a37372a3691d8",
            ),
            (
                "type/src/math/layout.ts",
                "9d9508d60e1dac186225e3d370247021de63ef17ccc58200b9c87b946a86d39b",
            ),
            (
                "type/src/math/parse-compat.ts",
                "be86ac5f662c06024e831ddb288f1173e6466334c64144c23680bfa988559e33",
            ),
            (
                "type/src/math/parse.ts",
                "b3f34d3a61237d5fb108cfec2d28eeb49fc0c94f102a24393c9dadbb6e87c2e8",
            ),
            (
                "type/src/math/runtime.ts",
                "571b6b087edc93f0fb8864705d657844a7d26f34b013ed7ea706afbe28f1be5d",
            ),
            (
                "type/src/math/symbols-compat.ts",
                "a302b4a75eb7b3eab3489cab764be173a3b7f0f539cd735de1c5dc93f1a5e3d3",
            ),
            (
                "type/src/model.ts",
                "607a2c2fab3060678f4ef341d9c19ecdc9d2558db5e160425ea3a505e0284c32",
            ),
            (
                "type/src/paginate-compat.ts",
                "227ebb14fb58fdc69dff6b5410caace61cb0c530d277e695f679728ca4e99875",
            ),
            (
                "type/src/paginate-runtime.ts",
                "db1b799085bc4da5c56a3b65ab9aa47afe9c5eb77359eaeac86ed532a7abc169",
            ),
            (
                "type/src/paginate.ts",
                "a98a453f6bb1d0b0fe059dce50cd548f2f520cd75fb588273c55146020b17cda",
            ),
            (
                "type/src/render.ts",
                "43152751dc021848e5b053f0f5abebf9a9e94c15af78e88aa755e08811494668",
            ),
            (
                "type/src/restorerules.ts",
                "e55df033a55ed180796a3ac19ad6fd325bc29de6cdac834809e6749c34d2477b",
            ),
            (
                "type/src/runtime-bytes.generated.ts",
                "334827f63cbbbb91add0f54f8accd76184a0c4a7f3fc657ebf80ff5078bec3eb",
            ),
            (
                "type/src/runtime.ts",
                "d24e34f6d23bf16014293830328137273af493086fdb90c31f7cc3a5c14c20e6",
            ),
            (
                "type/src/sha256.ts",
                "73e524a83adf6571dba508cd53234095d77bcf52686ab71e00afc29df6aae3d4",
            ),
            (
                "type/src/store.ts",
                "8ae9bf2760fb36ae97011e9cb1a641c2806ac96401742510d1c5580083db2c17",
            ),
            (
                "type/src/svgsafe.ts",
                "899e6064d185bd49756bde05fc2cb2b0d298c4b9df270494456e6f683ce0a0c3",
            ),
            (
                "type/src/sync/crdt.ts",
                "15bbfcfb2b345a04ffe27e69fff3b83eb1dd6bf36c1c1232c100d76897a90d82",
            ),
            (
                "type/src/track.ts",
                "e134fd034ee58639e34a34ed6da84d89e3a7eb62a13effaf40927c7369f5cc8e",
            ),
            (
                "type/src/xref.ts",
                "f777f7df219c00f764b8fab3ce7e9a07ba736dc2ca734d908ea8fc56f783fb0f",
            ),
        ],
    },
    // scripts/test-slide-store.ts
    Rig {
        name: "slide-store",
        extension: "ts",
        pin: "575877c07fef49d56402cc8297e0913963ddba36e7241759a97a7dcc54a6979b",
        terminal: false,
        minimum: 20,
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
                "slides/src/docclass.ts",
                "1d1d32e0be7e129c7b95e52b8b61ef1d437cb6abd48892b9f05de1d49cae1edf",
            ),
            (
                "slides/src/model.ts",
                "00986ecabeb3e6b7b4308e5dc60518a4ff615125df16ee07e046a65a384588a9",
            ),
            (
                "slides/src/runtime-bytes.generated.ts",
                "5554c47d1de9fe0d78c0272695b40fcda7680574abea31f92ec3cb83a725a020",
            ),
            (
                "slides/src/runtime-view.ts",
                "b97fb147a3a7c9259afb57abaf12776866087415cd35004e0551e6fb6b9b17e0",
            ),
            (
                "slides/src/runtime.ts",
                "e4dc13056ba45f7a502b79e8bb0be9c27b638ac1dd7f5318dd6eb503bc0e7048",
            ),
            (
                "slides/src/store.ts",
                "3ee0a5590ba1d93c0525313e799a8c69acf59c9918cd4287dc24057cd7683a20",
            ),
            (
                "slides/src/sync/crdt.ts",
                "06cefe63c42020f4b48b2b8cfc338ce3d20c511a9261907caa1a4c89521936a1",
            ),
        ],
    },
    // scripts/test-slides-layout.ts
    Rig {
        name: "slides-layout",
        extension: "ts",
        pin: "bc49c3c84f89c09c754dd8e39a2d0f7de7002c37761a56c0f7d88963ca5b83dd",
        terminal: true,
        minimum: 76,
        reads: &[],
        modules: &[
            (
                "kernel/src/docfields.ts",
                "76cda4a200fd2b35305d7b4d0b4d31df6fb954c537768d5760794bc41cc53c69",
            ),
            (
                "kernel/src/sync/crdt.ts",
                "577e538a0c856d15bfde67deb57e4e3b58920b55a0860254a1f0e08978fdf6ea",
            ),
            (
                "slides/src/components.ts",
                "d85cbd037e80fb6431fb9fa1a68f0aefdc05fc4e1d7e2beff06b8f5c3e42f17e",
            ),
            (
                "slides/src/docclass.ts",
                "1d1d32e0be7e129c7b95e52b8b61ef1d437cb6abd48892b9f05de1d49cae1edf",
            ),
            (
                "slides/src/editor/layerrows.ts",
                "bbd24240f4b969bd831e835d51ff0e8e3e75a7967f1443aa653919d0f7277ae7",
            ),
            (
                "slides/src/layout.ts",
                "f35bc2f23f7775f8eb0b6e139172327664004ab23219ac5c22c4a50ee66df9c1",
            ),
            (
                "slides/src/model.ts",
                "00986ecabeb3e6b7b4308e5dc60518a4ff615125df16ee07e046a65a384588a9",
            ),
            (
                "slides/src/sync/crdt.ts",
                "06cefe63c42020f4b48b2b8cfc338ce3d20c511a9261907caa1a4c89521936a1",
            ),
        ],
    },
    // scripts/test-spaces-caret.ts
    Rig {
        name: "spaces-caret",
        extension: "ts",
        pin: "20dcdbc88dd5fff3c8c76b7e91e1668b11bfccb15fbf5f8ca7698a2d502259f0",
        terminal: false,
        minimum: 45,
        reads: &[],
        modules: &[
            (
                "spaces/src/caret.ts",
                "08778f0901f04aa10b315ef0c5a7db91481a41ca3d04c35d47346ca44f117089",
            ),
            (
                "spaces/src/nesting.ts",
                "6a60f4263db66cf7244b39912ba151492f382996d596c19ef68de751f21352e6",
            ),
        ],
    },
    // scripts/test-sync-history-override.ts
    Rig {
        name: "sync-history-override",
        extension: "ts",
        pin: "8f36b40cfd60883c9406c8c4b745a7aad6578ab5b542c95acd30a201d85c9766",
        terminal: true,
        minimum: 20,
        reads: &[],
        modules: &[
            (
                "kernel/src/docfields.ts",
                "76cda4a200fd2b35305d7b4d0b4d31df6fb954c537768d5760794bc41cc53c69",
            ),
            (
                "kernel/src/sync/crdt.ts",
                "577e538a0c856d15bfde67deb57e4e3b58920b55a0860254a1f0e08978fdf6ea",
            ),
            (
                "slides/src/docclass.ts",
                "1d1d32e0be7e129c7b95e52b8b61ef1d437cb6abd48892b9f05de1d49cae1edf",
            ),
            (
                "slides/src/model.ts",
                "00986ecabeb3e6b7b4308e5dc60518a4ff615125df16ee07e046a65a384588a9",
            ),
            (
                "slides/src/sync/crdt.ts",
                "06cefe63c42020f4b48b2b8cfc338ce3d20c511a9261907caa1a4c89521936a1",
            ),
        ],
    },
];
