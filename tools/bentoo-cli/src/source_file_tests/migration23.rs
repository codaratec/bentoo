// SPDX-License-Identifier: MIT
//! Complete original sources reviewed in migration 23; never generated at build time.
//!
//! Every entry was derived from the unchanged rig with a developer-side trace under
//! its original Node runtime (exit status, printed assertion count, the repository
//! files it reads) and is re-measured by the native driver once registered.
use super::Rig;
pub(super) const MIGRATION23: &[Rig] = &[
    // scripts/test-dash-csv-export.ts
    Rig {
        name: "dash-csv-export",
        extension: "ts",
        pin: "dcb8336c7efd6349c7051b2d61d2a01c18b4d4554590f4aaa50847cfc15512e0",
        terminal: true,
        minimum: 17,
        reads: &[],
        modules: &[
            (
                "dash/src/csvout.ts",
                "52908cbf38e1fd3e2e733e0ddab6117c1cf4ddfac3d9e3246e5f48ce9e0b4baa",
            ),
        ],
    },
    // scripts/test-type-image.ts
    Rig {
        name: "type-image",
        extension: "ts",
        pin: "f44a5ee4e29b2a52a592ea8aaf76ba756f2caf3dac0c1f6c326e1575b77e8a14",
        terminal: false,
        minimum: 23,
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
    // scripts/test-draw-preview.ts
    Rig {
        name: "draw-preview",
        extension: "ts",
        pin: "2b8d3934c1b40fb93ea8cdcd92c9e709c5e6c899e34d62640082415cd8b26a43",
        terminal: false,
        minimum: 10,
        reads: &[],
        modules: &[
            (
                "draw/src/kinds.ts",
                "6d1f96a4c570dcc037109484fd2976667d8609d46bda42332cef3ff9c9be6dd3",
            ),
            (
                "draw/src/model.ts",
                "edc9c190add0870a8d7a8064b74f8b8db6200b44355c32cd226c9bb5d024914f",
            ),
            (
                "draw/src/msg.ts",
                "5ca4dd15d93fe212f9f9338c8d75b25f88e55f5b5eefe4412ce8cd162f104ac5",
            ),
            (
                "draw/src/preview.ts",
                "d4cc2094ddb754e73718e756c86bfb349b5ae24b2141a5398405bab88ba66d03",
            ),
            (
                "draw/src/router-compat.ts",
                "55ada1a61c661475d6d45a108cb4e3ec917d4372353c6c791540fe30f104973d",
            ),
            (
                "draw/src/router.ts",
                "3d28872a5fe0c03d9bf325dba475d306efc1485f6828cd88c566f5e32b9ffe93",
            ),
            (
                "draw/src/router2-compat.ts",
                "5cbdab620bc647443bd5be0d54a114b16c4a2391a97070fcd7a50fbb4a7642db",
            ),
            (
                "draw/src/router2.ts",
                "cd9f6d49f3e038af3077b341dc31b53b5c2d92923ba204548d57fbd50907fecf",
            ),
            (
                "draw/src/routing-core.ts",
                "7c36f872c4b12d91e0f3a1c216d3883c8acc0facd26ad83699e8070d5d1f541a",
            ),
            (
                "draw/src/runtime-bytes.generated.ts",
                "160cc3c049247ed4b5c468973536f5493f8d41b56b0e05110c0bd849f49ad2d5",
            ),
            (
                "draw/src/runtime.ts",
                "d24e34f6d23bf16014293830328137273af493086fdb90c31f7cc3a5c14c20e6",
            ),
            (
                "draw/src/scene.ts",
                "d201e87dec3aec1b4e742f78d9bc32c1c3e969ea526175c0e4226e39424708e9",
            ),
            (
                "draw/src/spatial.ts",
                "d94b22cb0c3b3be4cc2f07d17fef21379e79f6eaf48353e421281b62ba4ed46f",
            ),
            (
                "draw/src/starter.ts",
                "a827945105fe951de5366c1075e01587e0fdda830d5e78ab567954a3d348ce51",
            ),
            (
                "draw/src/svg.ts",
                "23073e731851eda118aa214f6f187962e30262278091f33cbcae50256c976944",
            ),
            (
                "kernel/src/docfields.ts",
                "76cda4a200fd2b35305d7b4d0b4d31df6fb954c537768d5760794bc41cc53c69",
            ),
            (
                "kernel/src/geom.ts",
                "f200a11b82cf23f9d3cdb3982356063ba44dfd6f612b040da9e1076d26f13b36",
            ),
            (
                "kernel/src/runtime.ts",
                "1d0893a8dd49acf30db6270d9b0c68aa90b70b06986005da9dd6259d3148dbd2",
            ),
        ],
    },
    // scripts/test-talk-md.ts
    Rig {
        name: "talk-md",
        extension: "ts",
        pin: "084045ace113df7cb0a8e4286c9f907ec40f3fc52011ce5f03c44711ed5e0e4a",
        terminal: false,
        minimum: 59,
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
    },
    // scripts/test-broadcast-follow.ts
    Rig {
        name: "broadcast-follow",
        extension: "ts",
        pin: "479b944b6d2f09d0be2bc38fec774137f901ea3e69ba1bba3d73ca0c2b6e49af",
        terminal: true,
        minimum: 26,
        reads: &[],
        modules: &[
            (
                "slides/src/follow.ts",
                "ced3ba1a899373d0e459df87afe482d67ccdfeb29903dd878e31737110c57b94",
            ),
        ],
    },
];
