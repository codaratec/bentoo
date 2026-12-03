// SPDX-License-Identifier: MIT
// Complete original entry and actual esbuild runtime graph pins reviewed at 0f814365.
// Development discovery does not run at build/test time; source drift requires review.
use super::Rig;
pub(super) const EXTRA: &[Rig] = &[
    Rig {
        name: "dash-stopsharing",
        extension: "ts",
        pin: "3537676fc6bc514b025a96d622a9e66913ce9279308cafdaae3024a621694397",
        terminal: false,
        minimum: 7,
        reads: &["dash/src/shareui.ts", "dash/src/main.ts"],
        modules: &[],
    },
    Rig {
        name: "dash-theme",
        extension: "ts",
        pin: "3eebae89148ff52dac07f7e59dadb79e0d152d77db1ab3128a03b2ff6d3c72c9",
        terminal: false,
        minimum: 79,
        reads: &["slides/src/styles.css"],
        modules: &[],
    },
    Rig {
        name: "dash-xsheet",
        extension: "ts",
        pin: "cd223f62626631cec2c37be43bd11349f05727f6582da79a384b16d76076ac88",
        terminal: false,
        minimum: 33,
        reads: &["dash/src/grid.ts"],
        modules: &[
            (
                "dash/src/a1.ts",
                "08c7c49162654d4dde7b5f33d42400b9997da9432f8d9f046930fd27d4e14ea4",
            ),
            (
                "dash/src/cellformula.ts",
                "a6f07805b8a0b253a1bc0b13b517a0f71f81bde4bcef59d7f12bd665ba0bff6c",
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
                "dash/src/placedsource.ts",
                "68b4f7ca0f86163166b1e2dbbbe370b327d0fe7c8ce4b29f72ddd5043fa5c6dd",
            ),
            (
                "dash/src/placement.ts",
                "9d61aa1f9b1f303aa7300150aa6123445caa9811ad0614f15ce65d0a03b819af",
            ),
            (
                "dash/src/promote.ts",
                "7f1dd3628308042ae815096ead626e714ff42b9c4840d0e4a76d7a760eac297e",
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
                "dash/src/structured.ts",
                "da6643319204124190d61cebd3b6ef19724aac3b33fd72de5d978220ab0f5356",
            ),
            (
                "dash/src/tocolumns.ts",
                "753d9a85c73daab039446257b7ec86c35757c622502ff2f50bd873a1ffea2887",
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
    Rig {
        name: "maths-lite",
        extension: "ts",
        pin: "ada1863f294db1f661b89eb4006225cf1e4d6f87e2e4eef194c525dff63659c4",
        terminal: true,
        minimum: 172,
        reads: &[
            "scripts/fixtures/maths-reference.json",
            "scripts/fixtures/maths-540.json",
            "slides/src/render.ts",
            "slides/package.json",
        ],
        modules: &[
            (
                "scripts/lib/mathml-tree.ts",
                "2741bc70de2ae0e8e0253d0f663263bb1b19b4acdea16eed1dc3e2e9a095d088",
            ),
            (
                "slides/src/maths/ast.ts",
                "ff425de02c604688cc78c27cacd240657f08f6141e1b2ce6017776fd1a742e8e",
            ),
            (
                "slides/src/maths/index.ts",
                "3881f9ea1bddd162c11c69501f960e2fb8e3e7f68032a283bf19e62957f9dee9",
            ),
            (
                "slides/src/maths/latex.ts",
                "df89caa4ab716ace611eea570f3c04acd91035e3978de5586d5c3a4a7fad6153",
            ),
            (
                "slides/src/maths/mathml.ts",
                "94a0de1eaa246d581ade5a1c5ca77a6c278ad0ee8f5d517e131bc09ef0be63da",
            ),
            (
                "slides/src/maths/mhchem.ts",
                "9dd7ea9469d2a625450dc5e719167645f5fbaad738f0ac318f717be31f22c203",
            ),
            (
                "slides/src/maths/symbols.ts",
                "1ec1f2a8c58697c806775588025bb724540a63a0383340833687d7b8799cfd02",
            ),
            (
                "slides/src/maths/typst.ts",
                "818f316ec676b73ef357735bb4d5a90287690128dd340d7cccba75f68c33c90b",
            ),
        ],
    },
    Rig {
        name: "relay-protocol",
        extension: "ts",
        pin: "8c2b53a4ae403efbcbde21d787f3719a6f1fed0e44fb6987aa445e9aef1ff0c1",
        terminal: false,
        minimum: 19,
        reads: &["kernel/src/sync/online.ts", "dash/src/sync/online.ts"],
        modules: &[],
    },
    Rig {
        name: "savepurpose",
        extension: "ts",
        pin: "e03210cfe3295491e2c545a2a7a570df732901db8702b411edba640611e76277",
        terminal: false,
        minimum: 16,
        reads: &[
            "kernel/src/app.ts",
            "kernel/src/update.ts",
            "kernel/src/save.ts",
        ],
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
        ],
    },
    Rig {
        name: "slides-agent-decks",
        extension: "ts",
        pin: "84fa6df21343ef7ee24823065d3a91d92aac2abd450442d7a5ed4cec65ce426f",
        terminal: true,
        minimum: 48,
        reads: &[],
        modules: &[
            (
                "kernel/src/anim.ts",
                "07ee321f5a4d48c48ffa9b766625f40bf187f6aa46525b248d60826f283afd33",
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
                "kernel/src/geom.ts",
                "f200a11b82cf23f9d3cdb3982356063ba44dfd6f612b040da9e1076d26f13b36",
            ),
            (
                "kernel/src/net.ts",
                "7bd2d3121623730f4d2d2284757f365db637219df1d61a41b8fb53e09bb0b22a",
            ),
            (
                "kernel/src/shape.ts",
                "69ce53746ce7eedda2e788884ba79d14c9a9aba2eb0fad88bda2ae9e8748a21b",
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
                "kernel/src/tips.ts",
                "36c334d8acd0615b929b71984a06a86c489843530dd63a56c49639e2bf1a9068",
            ),
            (
                "kernel/src/tokenize.ts",
                "c9492366e8378aff98f29948c3982b435d7fe94909a35e488f3f2e0b4b9b9ab2",
            ),
            (
                "slides/src/charts.ts",
                "36c032a0473804b76977d54ae16a7752c0c88d933317295231d2f9254292ba0d",
            ),
            (
                "slides/src/code.ts",
                "e3b416aabb519d8d422b6474bd14a4d7e36131d285a61b15ff716ab2ccc91bfb",
            ),
            (
                "slides/src/compact.ts",
                "ca288887aef4b45365105f30a7348e7b8ab0cf95a6f8da7078f60d293b8a9269",
            ),
            (
                "slides/src/compactload.ts",
                "dbbaa3d7eb5cb90bb3c1a593da75e87a8ede355f10bffacafd15c031bf49b024",
            ),
            (
                "slides/src/crop.ts",
                "10121a9ef66b2ebc00b00b12a555e20bd59a44afc49a9fa0a467d476899b4261",
            ),
            (
                "slides/src/datefmt.ts",
                "992d7bbf61efe70f1998623866b3c3a3f6a6b1cd85b37a637bc82edb4b72fe28",
            ),
            (
                "slides/src/diff.ts",
                "f5997eacc292e15c276fa50b29a0667ec527fc1418744dc36ba94bd450f724b2",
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
                "slides/src/envelope.ts",
                "fdb4645d7388c35276568339535ad4a4f374cbae1865085ce984dad5af63dd2b",
            ),
            (
                "slides/src/fontdata.ts",
                "dc03aee6d312d13be30d9eee818a8915c2b0e24bd281187b2cb787ba2604c82f",
            ),
            (
                "slides/src/fonts.ts",
                "8434bb903b293cdce97ded8c84abba95decd198830c47d45e77569bd3129e0b4",
            ),
            (
                "slides/src/layout.ts",
                "f35bc2f23f7775f8eb0b6e139172327664004ab23219ac5c22c4a50ee66df9c1",
            ),
            (
                "slides/src/maths/ast.ts",
                "ff425de02c604688cc78c27cacd240657f08f6141e1b2ce6017776fd1a742e8e",
            ),
            (
                "slides/src/maths/delimiters.ts",
                "c54c56dae953188b8e82238f99fe362b5e667f91d840229d06e0cfbf4a65b451",
            ),
            (
                "slides/src/maths/index.ts",
                "3881f9ea1bddd162c11c69501f960e2fb8e3e7f68032a283bf19e62957f9dee9",
            ),
            (
                "slides/src/maths/latex.ts",
                "df89caa4ab716ace611eea570f3c04acd91035e3978de5586d5c3a4a7fad6153",
            ),
            (
                "slides/src/maths/mathml.ts",
                "94a0de1eaa246d581ade5a1c5ca77a6c278ad0ee8f5d517e131bc09ef0be63da",
            ),
            (
                "slides/src/maths/mhchem.ts",
                "9dd7ea9469d2a625450dc5e719167645f5fbaad738f0ac318f717be31f22c203",
            ),
            (
                "slides/src/maths/symbols.ts",
                "1ec1f2a8c58697c806775588025bb724540a63a0383340833687d7b8799cfd02",
            ),
            (
                "slides/src/maths/typst.ts",
                "818f316ec676b73ef357735bb4d5a90287690128dd340d7cccba75f68c33c90b",
            ),
            (
                "slides/src/measure.ts",
                "f282a16ae61a30121d83da826a13a25f5587c5c45d840843d0041cf96de83167",
            ),
            (
                "slides/src/model.ts",
                "00986ecabeb3e6b7b4308e5dc60518a4ff615125df16ee07e046a65a384588a9",
            ),
            (
                "slides/src/modelkeys.generated.ts",
                "f7c303fd72d43da94899066595b9b6bdd34041567c22401818a25e8be1288ae6",
            ),
            (
                "slides/src/palette.ts",
                "8ffb3f1d58a6efe100c261696e39ab3b3b379daa2cd52be88059d58d76976dbb",
            ),
            (
                "slides/src/render.ts",
                "f45646c787c7a1f7bd3f725cbe080926c9009a5204c40b5299094b5427a4a2d3",
            ),
            (
                "slides/src/restoregate.ts",
                "c4272d0a3a4ebc218bea9b880dd186f22798f61c679e3a465e43c3a348dbbd61",
            ),
            (
                "slides/src/tips.ts",
                "d94a894001968423cf3c9d2a3b61dc4a54897e931df558aee604f9f6ea227b4f",
            ),
            (
                "slides/src/tokens.ts",
                "b6511f1179efcf45daa4a21f242c60508b15c79f20658f3b090174fba73ecc0d",
            ),
            (
                "slides/src/untrusted.ts",
                "773d0ce6ad17ea4e5e4b66ed6ea29209f33b831b5b3757286536aeadff4dc3f6",
            ),
            (
                "slides/src/validate.ts",
                "ae70e96cf1cf51b313f8c3c3ebc8bcca59522e74e809160ab616b548df4fed07",
            ),
        ],
    },
    Rig {
        name: "slides-aspect-lock",
        extension: "ts",
        pin: "5ea626a607f813b59056e28d19c0b6aaaa04149c99f0d43446d566f7f003e21e",
        terminal: true,
        minimum: 27,
        reads: &[
            "slides/src/model.ts",
            "slides/src/untrusted.ts",
            "slides/src/modelkeys.generated.ts",
            "slides/src/editor/canvas.ts",
            "slides/src/editor/panels.ts",
            "slides/src/editor/inspector/media.ts",
            "slides/src/editor/inspector/arrange.ts",
            "slides/src/render.ts",
            "slides/src/editor/editor.ts",
            "slides/src/main.ts",
            "kernel/src/save.ts",
            "slides/src/styles.css",
        ],
        modules: &[(
            "slides/src/model.ts",
            "00986ecabeb3e6b7b4308e5dc60518a4ff615125df16ee07e046a65a384588a9",
        )],
    },
    Rig {
        name: "slides-code-font",
        extension: "ts",
        pin: "1b03645b772e834dc3fe80438a8be92c878d8ec5695cab4d742b8661dc18ae48",
        terminal: false,
        minimum: 22,
        reads: &["slides/src/render.ts"],
        modules: &[
            (
                "kernel/src/anim.ts",
                "07ee321f5a4d48c48ffa9b766625f40bf187f6aa46525b248d60826f283afd33",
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
                "kernel/src/geom.ts",
                "f200a11b82cf23f9d3cdb3982356063ba44dfd6f612b040da9e1076d26f13b36",
            ),
            (
                "kernel/src/net.ts",
                "7bd2d3121623730f4d2d2284757f365db637219df1d61a41b8fb53e09bb0b22a",
            ),
            (
                "kernel/src/shape.ts",
                "69ce53746ce7eedda2e788884ba79d14c9a9aba2eb0fad88bda2ae9e8748a21b",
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
                "kernel/src/tips.ts",
                "36c334d8acd0615b929b71984a06a86c489843530dd63a56c49639e2bf1a9068",
            ),
            (
                "kernel/src/tokenize.ts",
                "c9492366e8378aff98f29948c3982b435d7fe94909a35e488f3f2e0b4b9b9ab2",
            ),
            (
                "slides/src/charts.ts",
                "36c032a0473804b76977d54ae16a7752c0c88d933317295231d2f9254292ba0d",
            ),
            (
                "slides/src/code.ts",
                "e3b416aabb519d8d422b6474bd14a4d7e36131d285a61b15ff716ab2ccc91bfb",
            ),
            (
                "slides/src/crop.ts",
                "10121a9ef66b2ebc00b00b12a555e20bd59a44afc49a9fa0a467d476899b4261",
            ),
            (
                "slides/src/datefmt.ts",
                "992d7bbf61efe70f1998623866b3c3a3f6a6b1cd85b37a637bc82edb4b72fe28",
            ),
            (
                "slides/src/diff.ts",
                "f5997eacc292e15c276fa50b29a0667ec527fc1418744dc36ba94bd450f724b2",
            ),
            (
                "slides/src/envelope.ts",
                "fdb4645d7388c35276568339535ad4a4f374cbae1865085ce984dad5af63dd2b",
            ),
            (
                "slides/src/layout.ts",
                "f35bc2f23f7775f8eb0b6e139172327664004ab23219ac5c22c4a50ee66df9c1",
            ),
            (
                "slides/src/maths/ast.ts",
                "ff425de02c604688cc78c27cacd240657f08f6141e1b2ce6017776fd1a742e8e",
            ),
            (
                "slides/src/maths/delimiters.ts",
                "c54c56dae953188b8e82238f99fe362b5e667f91d840229d06e0cfbf4a65b451",
            ),
            (
                "slides/src/maths/index.ts",
                "3881f9ea1bddd162c11c69501f960e2fb8e3e7f68032a283bf19e62957f9dee9",
            ),
            (
                "slides/src/maths/latex.ts",
                "df89caa4ab716ace611eea570f3c04acd91035e3978de5586d5c3a4a7fad6153",
            ),
            (
                "slides/src/maths/mathml.ts",
                "94a0de1eaa246d581ade5a1c5ca77a6c278ad0ee8f5d517e131bc09ef0be63da",
            ),
            (
                "slides/src/maths/mhchem.ts",
                "9dd7ea9469d2a625450dc5e719167645f5fbaad738f0ac318f717be31f22c203",
            ),
            (
                "slides/src/maths/symbols.ts",
                "1ec1f2a8c58697c806775588025bb724540a63a0383340833687d7b8799cfd02",
            ),
            (
                "slides/src/maths/typst.ts",
                "818f316ec676b73ef357735bb4d5a90287690128dd340d7cccba75f68c33c90b",
            ),
            (
                "slides/src/model.ts",
                "00986ecabeb3e6b7b4308e5dc60518a4ff615125df16ee07e046a65a384588a9",
            ),
            (
                "slides/src/modelkeys.generated.ts",
                "f7c303fd72d43da94899066595b9b6bdd34041567c22401818a25e8be1288ae6",
            ),
            (
                "slides/src/palette.ts",
                "8ffb3f1d58a6efe100c261696e39ab3b3b379daa2cd52be88059d58d76976dbb",
            ),
            (
                "slides/src/render.ts",
                "f45646c787c7a1f7bd3f725cbe080926c9009a5204c40b5299094b5427a4a2d3",
            ),
            (
                "slides/src/restoregate.ts",
                "c4272d0a3a4ebc218bea9b880dd186f22798f61c679e3a465e43c3a348dbbd61",
            ),
            (
                "slides/src/tips.ts",
                "d94a894001968423cf3c9d2a3b61dc4a54897e931df558aee604f9f6ea227b4f",
            ),
            (
                "slides/src/tokens.ts",
                "b6511f1179efcf45daa4a21f242c60508b15c79f20658f3b090174fba73ecc0d",
            ),
            (
                "slides/src/untrusted.ts",
                "773d0ce6ad17ea4e5e4b66ed6ea29209f33b831b5b3757286536aeadff4dc3f6",
            ),
        ],
    },
    Rig {
        name: "slides-compact",
        extension: "ts",
        pin: "9f798a7ad585481ff2927266a7f9d481cbe595230cc2d3f5ea504e3f54f451bc",
        terminal: true,
        minimum: 68,
        reads: &[
            "slides/src/compactload.ts",
            "slides/src/main.ts",
            "slides/src/editor/editor.ts",
            "slides/src/save.ts",
            "slides/src/model.ts",
            "slides/src/modelkeys.generated.ts",
            "AGENTS.md",
            "slides/src/untrusted.ts",
        ],
        modules: &[
            (
                "kernel/src/geom.ts",
                "f200a11b82cf23f9d3cdb3982356063ba44dfd6f612b040da9e1076d26f13b36",
            ),
            (
                "kernel/src/tips.ts",
                "36c334d8acd0615b929b71984a06a86c489843530dd63a56c49639e2bf1a9068",
            ),
            (
                "kernel/src/tokenize.ts",
                "c9492366e8378aff98f29948c3982b435d7fe94909a35e488f3f2e0b4b9b9ab2",
            ),
            (
                "slides/src/compact.ts",
                "ca288887aef4b45365105f30a7348e7b8ab0cf95a6f8da7078f60d293b8a9269",
            ),
            (
                "slides/src/components.ts",
                "d85cbd037e80fb6431fb9fa1a68f0aefdc05fc4e1d7e2beff06b8f5c3e42f17e",
            ),
            (
                "slides/src/connectors.ts",
                "c1aa742dec44f1b85fec30194284a3441c44930f70366b08b437669a65ff2a1f",
            ),
            (
                "slides/src/derive.ts",
                "591a8f88f44b2085be83ff91bc2c5c3f97d5b2877cb3bcd53fcba6b1cfede931",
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
                "slides/src/envelope.ts",
                "fdb4645d7388c35276568339535ad4a4f374cbae1865085ce984dad5af63dd2b",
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
                "slides/src/modelkeys.generated.ts",
                "f7c303fd72d43da94899066595b9b6bdd34041567c22401818a25e8be1288ae6",
            ),
            (
                "slides/src/palette.ts",
                "8ffb3f1d58a6efe100c261696e39ab3b3b379daa2cd52be88059d58d76976dbb",
            ),
            (
                "slides/src/stacks.ts",
                "88325234d7de28585d7ba0c9e5025c1befcfa351a24c423eb0be2b62de4c3735",
            ),
            (
                "slides/src/starterdeck.ts",
                "9d5de75534024c66874365c2fd98b8ca7d1725b75c5564d74b39c524e7fa552b",
            ),
            (
                "slides/src/tips.ts",
                "d94a894001968423cf3c9d2a3b61dc4a54897e931df558aee604f9f6ea227b4f",
            ),
            (
                "slides/src/tokens.ts",
                "b6511f1179efcf45daa4a21f242c60508b15c79f20658f3b090174fba73ecc0d",
            ),
            (
                "slides/src/untrusted.ts",
                "773d0ce6ad17ea4e5e4b66ed6ea29209f33b831b5b3757286536aeadff4dc3f6",
            ),
        ],
    },
    Rig {
        name: "slides-connectors",
        extension: "ts",
        pin: "01da4ac720ae9f924bc83c3cebd26b297d582e95cdb074eb5e0131acd077893a",
        terminal: true,
        minimum: 90,
        reads: &[
            "slides/src/model.ts",
            "slides/src/untrusted.ts",
            "slides/src/editor/inspector/shape.ts",
            "slides/src/editor/editor.ts",
            "slides/src/connectors.ts",
            "slides/src/render.ts",
            "kernel/src/shape.ts",
            "kernel/src/tips.ts",
            "CHANGELOG.md",
            "slides/src/editor/canvas.ts",
            "slides/src/editor/lineedit.ts",
            "slides/src/derive.ts",
            "slides/src/main.ts",
        ],
        modules: &[
            (
                "kernel/src/geom.ts",
                "f200a11b82cf23f9d3cdb3982356063ba44dfd6f612b040da9e1076d26f13b36",
            ),
            (
                "kernel/src/tips.ts",
                "36c334d8acd0615b929b71984a06a86c489843530dd63a56c49639e2bf1a9068",
            ),
            (
                "slides/src/connectors.ts",
                "c1aa742dec44f1b85fec30194284a3441c44930f70366b08b437669a65ff2a1f",
            ),
            (
                "slides/src/editor/bezier.ts",
                "a90dc71814320eab4c804dd55a00ffb3585e360327b0e1fc2cffb380f364dd0c",
            ),
            (
                "slides/src/tips.ts",
                "d94a894001968423cf3c9d2a3b61dc4a54897e931df558aee604f9f6ea227b4f",
            ),
        ],
    },
    Rig {
        name: "slides-crop",
        extension: "ts",
        pin: "59705e6e953ee89d4f6798c6a79d342d838a87d01480fd2ff3ae1356bebfb115",
        terminal: true,
        minimum: 32,
        reads: &[
            "slides/src/render.ts",
            "slides/src/preview.ts",
            "slides/src/present.ts",
            "slides/src/editor/canvas.ts",
            "slides/src/editor/inspector/media.ts",
        ],
        modules: &[
            (
                "kernel/src/geom.ts",
                "f200a11b82cf23f9d3cdb3982356063ba44dfd6f612b040da9e1076d26f13b36",
            ),
            (
                "kernel/src/tips.ts",
                "36c334d8acd0615b929b71984a06a86c489843530dd63a56c49639e2bf1a9068",
            ),
            (
                "slides/src/crop.ts",
                "10121a9ef66b2ebc00b00b12a555e20bd59a44afc49a9fa0a467d476899b4261",
            ),
            (
                "slides/src/envelope.ts",
                "fdb4645d7388c35276568339535ad4a4f374cbae1865085ce984dad5af63dd2b",
            ),
            (
                "slides/src/model.ts",
                "00986ecabeb3e6b7b4308e5dc60518a4ff615125df16ee07e046a65a384588a9",
            ),
            (
                "slides/src/modelkeys.generated.ts",
                "f7c303fd72d43da94899066595b9b6bdd34041567c22401818a25e8be1288ae6",
            ),
            (
                "slides/src/palette.ts",
                "8ffb3f1d58a6efe100c261696e39ab3b3b379daa2cd52be88059d58d76976dbb",
            ),
            (
                "slides/src/tips.ts",
                "d94a894001968423cf3c9d2a3b61dc4a54897e931df558aee604f9f6ea227b4f",
            ),
            (
                "slides/src/tokens.ts",
                "b6511f1179efcf45daa4a21f242c60508b15c79f20658f3b090174fba73ecc0d",
            ),
            (
                "slides/src/untrusted.ts",
                "773d0ce6ad17ea4e5e4b66ed6ea29209f33b831b5b3757286536aeadff4dc3f6",
            ),
        ],
    },
    Rig {
        name: "slides-export-images",
        extension: "ts",
        pin: "e677613c85d041abfdf1bea13528c465e554fb325caee828944094acf5bc2fad",
        terminal: true,
        minimum: 24,
        reads: &[
            "slides/src/editor/exportimages.ts",
            "slides/src/editor/editor.ts",
        ],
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
                "slides/src/exportimages.ts",
                "ad74d948f72343e22d1f64a90959e4f8852af95d2624262b2766863aa4ad9aa8",
            ),
            (
                "slides/src/model.ts",
                "00986ecabeb3e6b7b4308e5dc60518a4ff615125df16ee07e046a65a384588a9",
            ),
        ],
    },
    Rig {
        name: "slides-fonts",
        extension: "ts",
        pin: "678cd59bfda19d5d71899eb35412abf2d08245459628b324d432a91f785bed77",
        terminal: true,
        minimum: 25,
        reads: &["slides/src/save.ts", "slides/src/fonts.ts"],
        modules: &[
            (
                "kernel/src/geom.ts",
                "f200a11b82cf23f9d3cdb3982356063ba44dfd6f612b040da9e1076d26f13b36",
            ),
            (
                "kernel/src/tips.ts",
                "36c334d8acd0615b929b71984a06a86c489843530dd63a56c49639e2bf1a9068",
            ),
            (
                "slides/src/components.ts",
                "d85cbd037e80fb6431fb9fa1a68f0aefdc05fc4e1d7e2beff06b8f5c3e42f17e",
            ),
            (
                "slides/src/connectors.ts",
                "c1aa742dec44f1b85fec30194284a3441c44930f70366b08b437669a65ff2a1f",
            ),
            (
                "slides/src/derive.ts",
                "591a8f88f44b2085be83ff91bc2c5c3f97d5b2877cb3bcd53fcba6b1cfede931",
            ),
            (
                "slides/src/envelope.ts",
                "fdb4645d7388c35276568339535ad4a4f374cbae1865085ce984dad5af63dd2b",
            ),
            (
                "slides/src/fontdata.ts",
                "dc03aee6d312d13be30d9eee818a8915c2b0e24bd281187b2cb787ba2604c82f",
            ),
            (
                "slides/src/fonts.ts",
                "8434bb903b293cdce97ded8c84abba95decd198830c47d45e77569bd3129e0b4",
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
                "slides/src/modelkeys.generated.ts",
                "f7c303fd72d43da94899066595b9b6bdd34041567c22401818a25e8be1288ae6",
            ),
            (
                "slides/src/palette.ts",
                "8ffb3f1d58a6efe100c261696e39ab3b3b379daa2cd52be88059d58d76976dbb",
            ),
            (
                "slides/src/stacks.ts",
                "88325234d7de28585d7ba0c9e5025c1befcfa351a24c423eb0be2b62de4c3735",
            ),
            (
                "slides/src/starterdeck.ts",
                "9d5de75534024c66874365c2fd98b8ca7d1725b75c5564d74b39c524e7fa552b",
            ),
            (
                "slides/src/tips.ts",
                "d94a894001968423cf3c9d2a3b61dc4a54897e931df558aee604f9f6ea227b4f",
            ),
            (
                "slides/src/tokens.ts",
                "b6511f1179efcf45daa4a21f242c60508b15c79f20658f3b090174fba73ecc0d",
            ),
            (
                "slides/src/untrusted.ts",
                "773d0ce6ad17ea4e5e4b66ed6ea29209f33b831b5b3757286536aeadff4dc3f6",
            ),
        ],
    },
    Rig {
        name: "slides-layers",
        extension: "ts",
        pin: "457507e87ef8e686126a6759161554dd6a82ad8ad6ee2de993c536b063bf0500",
        terminal: true,
        minimum: 49,
        reads: &[
            "slides/src/render.ts",
            "slides/src/present.ts",
            "slides/src/editor/panels.ts",
            "slides/src/editor/editor.ts",
            "slides/src/editor/layers.ts",
            "slides/src/editor/layerrows.ts",
        ],
        modules: &[
            (
                "slides/src/editor/layerrows.ts",
                "bbd24240f4b969bd831e835d51ff0e8e3e75a7967f1443aa653919d0f7277ae7",
            ),
            (
                "slides/src/layout.ts",
                "f35bc2f23f7775f8eb0b6e139172327664004ab23219ac5c22c4a50ee66df9c1",
            ),
        ],
    },
    Rig {
        name: "slides-restore-gate",
        extension: "ts",
        pin: "594331d8ca49e967f0508269a2119051964adea495b2762a043a247756ee6d68",
        terminal: true,
        minimum: 25,
        reads: &["slides/src/editor/editor.ts"],
        modules: &[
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
                "kernel/src/geom.ts",
                "f200a11b82cf23f9d3cdb3982356063ba44dfd6f612b040da9e1076d26f13b36",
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
                "kernel/src/tips.ts",
                "36c334d8acd0615b929b71984a06a86c489843530dd63a56c49639e2bf1a9068",
            ),
            (
                "slides/src/autosave.ts",
                "0888f345381ecce5a6523c41c81466fa53a0b30acacd4eb42bf9c0f3e3abc146",
            ),
            (
                "slides/src/components.ts",
                "d85cbd037e80fb6431fb9fa1a68f0aefdc05fc4e1d7e2beff06b8f5c3e42f17e",
            ),
            (
                "slides/src/connectors.ts",
                "c1aa742dec44f1b85fec30194284a3441c44930f70366b08b437669a65ff2a1f",
            ),
            (
                "slides/src/derive.ts",
                "591a8f88f44b2085be83ff91bc2c5c3f97d5b2877cb3bcd53fcba6b1cfede931",
            ),
            (
                "slides/src/envelope.ts",
                "fdb4645d7388c35276568339535ad4a4f374cbae1865085ce984dad5af63dd2b",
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
                "slides/src/modelkeys.generated.ts",
                "f7c303fd72d43da94899066595b9b6bdd34041567c22401818a25e8be1288ae6",
            ),
            (
                "slides/src/palette.ts",
                "8ffb3f1d58a6efe100c261696e39ab3b3b379daa2cd52be88059d58d76976dbb",
            ),
            (
                "slides/src/restoregate.ts",
                "c4272d0a3a4ebc218bea9b880dd186f22798f61c679e3a465e43c3a348dbbd61",
            ),
            (
                "slides/src/stacks.ts",
                "88325234d7de28585d7ba0c9e5025c1befcfa351a24c423eb0be2b62de4c3735",
            ),
            (
                "slides/src/starterdeck.ts",
                "9d5de75534024c66874365c2fd98b8ca7d1725b75c5564d74b39c524e7fa552b",
            ),
            (
                "slides/src/tips.ts",
                "d94a894001968423cf3c9d2a3b61dc4a54897e931df558aee604f9f6ea227b4f",
            ),
            (
                "slides/src/tokens.ts",
                "b6511f1179efcf45daa4a21f242c60508b15c79f20658f3b090174fba73ecc0d",
            ),
            (
                "slides/src/untrusted.ts",
                "773d0ce6ad17ea4e5e4b66ed6ea29209f33b831b5b3757286536aeadff4dc3f6",
            ),
        ],
    },
    Rig {
        name: "slides-sync-notice",
        extension: "ts",
        pin: "9b2e0ebe18b42c694bad10456289cc220d98536bf3f63cc245c4cf5e337c7cd4",
        terminal: true,
        minimum: 21,
        reads: &["slides/src/editor/editor.ts", "kernel/src/sync/session.ts"],
        modules: &[],
    },
    Rig {
        name: "spaces-history",
        extension: "ts",
        pin: "aa5a111bf9194b4f4d7624104dacfa2d97a8b530db415eb8526c0141f437f6f7",
        terminal: false,
        minimum: 99,
        reads: &["spaces/src/history.ts", "spaces/src/main.ts"],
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
                "spaces/src/designs.ts",
                "9c2c5bdff6dadb083ec06b2886ae9d61d0fedde1fb7a2fe13abca2b4e159e43c",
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
                "spaces/src/fields-query-compat.ts",
                "63ceeee6ab147249740720194d6ac22ab957dfdaa925cd6ffd35ce46d9d80535",
            ),
            (
                "spaces/src/fields.ts",
                "2ab7122aaec1ef3767b80461f499d8ac1dc1edee7f6ba376fc9aa7d5f35862ba",
            ),
            (
                "spaces/src/footnotes.ts",
                "cd2590cfa52c1639df9fd9f761dd0bc4d1c43018b702926e2e40f095e0569bbe",
            ),
            (
                "spaces/src/history.ts",
                "508a7c1e3e602761c93fb3a6a4ff56a9ccd2c37c0c945e2b7f550938294ff6db",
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
                "spaces/src/index-links.ts",
                "10f16992a4b2f75824807710e20c600b999ccddc9491fc161584ef3561d33cef",
            ),
            (
                "spaces/src/journal.ts",
                "56ecb3e744eb849f7550911e3c0c7935a00857221a8148f762ac6a7ce04d7751",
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
                "spaces/src/portable.ts",
                "e3043936b40695558b4dc263ef70041aa63957304d86651b0b5d63631189dd92",
            ),
            (
                "spaces/src/query-compat.ts",
                "d9362684639bd309293f6e0e9374aa3312598797b488153232b4899a7f362b76",
            ),
            (
                "spaces/src/query-runtime.ts",
                "e0d944cdc16d063c91d1e545db5f8c82b92433d698c79a0981c136b382cfabc8",
            ),
            (
                "spaces/src/query.ts",
                "0d53d68bf579c727cb78c0d3b75454cde89121330059fe89a24668bef9a80a47",
            ),
            (
                "spaces/src/restoregate.ts",
                "8412b123a9f5b466861703309082d406d91e1d4a5819e735661ee72291a5e7fe",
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
            (
                "spaces/src/starter.ts",
                "d30add041b864f0d055ba0183d7a09d9fcc61f1a923654b3deb93b5d04d4b510",
            ),
            (
                "spaces/src/starterdata.ts",
                "a88af84cfc8380b734648abc93b86772f197f1e5f1f71fd98d8ec84fe390bad6",
            ),
            (
                "spaces/src/store.ts",
                "795df8df33c35a7d1237645a5acff93cd21df63bde306b270f31d02b996646f0",
            ),
            (
                "spaces/src/tags.ts",
                "0dcdf791cc559c142fd19243561eed344bb69454a1f56c922c84042776774c0d",
            ),
            (
                "spaces/src/trail.ts",
                "f148ef348a131c41157c6c27be9768213fdc97bce45e7786ddd17d8aae29b154",
            ),
        ],
    },
    Rig {
        name: "spaces-restore",
        extension: "ts",
        pin: "9d8dd8aa3b2e8fbe9027423116659f781e7006115069a1be304537f62fd3c767",
        terminal: true,
        minimum: 166,
        reads: &[
            "spaces/src/restoregate.ts",
            "spaces/src/main.ts",
            "spaces/src/doccmds.ts",
            "spaces/src/store.ts",
        ],
        modules: &[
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
                "spaces/src/history.ts",
                "508a7c1e3e602761c93fb3a6a4ff56a9ccd2c37c0c945e2b7f550938294ff6db",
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
                "spaces/src/recoverynotice.ts",
                "4403dde1cdb34504c12829403f33338fe2f24adc72cea8a49e2cea3f215751dd",
            ),
            (
                "spaces/src/restoregate.ts",
                "8412b123a9f5b466861703309082d406d91e1d4a5819e735661ee72291a5e7fe",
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
            (
                "spaces/src/store.ts",
                "795df8df33c35a7d1237645a5acff93cd21df63bde306b270f31d02b996646f0",
            ),
            (
                "spaces/src/tags.ts",
                "0dcdf791cc559c142fd19243561eed344bb69454a1f56c922c84042776774c0d",
            ),
            (
                "spaces/src/trail.ts",
                "f148ef348a131c41157c6c27be9768213fdc97bce45e7786ddd17d8aae29b154",
            ),
        ],
    },
    Rig {
        name: "spaces-restore-gate",
        extension: "ts",
        pin: "f9875bc884e52af97f4c1becbede92c2645f6f600c596d7a2e272976790c77f1",
        terminal: true,
        minimum: 60,
        reads: &[
            "spaces/src/main.ts",
            "spaces/src/about.ts",
            "spaces/src/doccmds.ts",
        ],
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
                "spaces/src/history.ts",
                "508a7c1e3e602761c93fb3a6a4ff56a9ccd2c37c0c945e2b7f550938294ff6db",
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
                "spaces/src/restoregate.ts",
                "8412b123a9f5b466861703309082d406d91e1d4a5819e735661ee72291a5e7fe",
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
            (
                "spaces/src/store.ts",
                "795df8df33c35a7d1237645a5acff93cd21df63bde306b270f31d02b996646f0",
            ),
            (
                "spaces/src/tags.ts",
                "0dcdf791cc559c142fd19243561eed344bb69454a1f56c922c84042776774c0d",
            ),
            (
                "spaces/src/trail.ts",
                "f148ef348a131c41157c6c27be9768213fdc97bce45e7786ddd17d8aae29b154",
            ),
        ],
    },
    Rig {
        name: "type-autosave",
        extension: "ts",
        pin: "c4b279ddcf79481be5e6b656e0068c06c70f89f190dffdbeeb2e879573a45dd0",
        terminal: false,
        minimum: 100,
        reads: &[
            "type/src/main.ts",
            "type/src/redlineview.ts",
            "type/src/autosave.ts",
            "kernel/src/autosave.ts",
            "scripts/test-type-autosave.ts",
        ],
        modules: &[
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
            (
                "kernel/src/svgsafe.ts",
                "b2211b3f1e1aa175611c44f1d01ec27f6cf4a252f9979af6acab5a8c87d0470f",
            ),
            (
                "type/src/autosave.ts",
                "8fbe2cad80d128036677f4a6bc70d43afb204207d808362ff2e6ff2b1baea23b",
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
                "type/src/render.ts",
                "43152751dc021848e5b053f0f5abebf9a9e94c15af78e88aa755e08811494668",
            ),
            (
                "type/src/restoregate.ts",
                "60131f27826d3e77ff93c29a987db985366fabe43c7972074045c6c5d4ca1e3b",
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
                "type/src/xref.ts",
                "f777f7df219c00f764b8fab3ce7e9a07ba736dc2ca734d908ea8fc56f783fb0f",
            ),
        ],
    },
    Rig {
        name: "webext-background",
        extension: "ts",
        pin: "c62b0621b0d50b8fbe7fdb5b83e42548840335b24da0aea6f4100bbe5a3ae69b",
        terminal: false,
        minimum: 83,
        reads: &[
            "home/webext/src/background.js",
            "home/webext/src/status.js",
            "home/webext/src/db.js",
            "home/webext/src/panel.js",
            "home/webext/src/relay.js",
            "home/webext/manifest.json",
        ],
        modules: &[
            (
                "home/webext/src/assistant.js",
                "7fe1e93280d26f2209023a2ed2eed4386b34bc3573ce05efc0e198b5ba4f05c9",
            ),
            (
                "home/webext/src/background.js",
                "7e80d2f11e3da30fbe3714d0c31cb15864f96089a2509cb5106e205e7df9576e",
            ),
            (
                "home/webext/src/db.js",
                "cc3500e30a6d213156b6664b4c9b6c1c1a7da52f89dca97820015182608ca5b3",
            ),
            (
                "home/webext/src/filegrant.js",
                "dcee9d4197d4505a7dbb0c7605fc350c6666018ea329557b3f6687d8e8e2cf6e",
            ),
            (
                "home/webext/src/i18n.js",
                "9c9feaa0b6177a5a4de0f029d91f17b6f450f929ccebb3496362e8a415bbdec3",
            ),
            (
                "home/webext/src/place.js",
                "f5c85b618fbe946597cef9471791a63e5edf2e980b562e2b846e1cd8979db59f",
            ),
            (
                "home/webext/src/prompt.js",
                "8ef1e2c2e3111c573cdd0a3025f2f2a89edf7669501e99f513c49f27662ee087",
            ),
            (
                "home/webext/src/providers.js",
                "2566103880190403833a580bc9a2209924597fa6be45016fd06dfab9727df787",
            ),
            (
                "home/webext/src/release.js",
                "b9288d0c28e679394d6d4ae776d2a3f06c01b247931562f7c692844aac980c37",
            ),
            (
                "home/webext/src/route.js",
                "5ebad6110adafe48ce67e297a93191861614f31967349f44f3a1772fa168d070",
            ),
            (
                "home/webext/src/saveas.js",
                "1b74871b447292774503e6fa0365095bd872631ffd84e2edf0084aa195af7953",
            ),
            (
                "home/webext/src/status.js",
                "b23cf74e7cb2e6a2a20f12ecafd5f28ec93be9ba07e159e93d65852e185a1fe2",
            ),
            (
                "home/webext/src/store.js",
                "df38c3a7df102c11e8addbb8c7e952b66f5ca8f49a835342ba79f8bd619e9cc3",
            ),
            (
                "home/webext/src/tripwire-config.js",
                "cda1cda0bb013c56d0015eaa30cfbbf466105985db1146b55f004af29450a7fc",
            ),
            (
                "home/webext/src/tripwire-judge.js",
                "0dfdbfa79b4d0d5a5a2487dca016860508690010e0591a9ac2bd9773003a8b04",
            ),
            (
                "home/webext/src/tripwire.js",
                "1bd1241cc5c3d44b742d84c2fa8b65e33b7045d8924441e11bdcb7dea3668ccd",
            ),
            (
                "home/webext/src/update.js",
                "d199458eb427e38bd22bcdf19db7e00a0fd5b8ff50026af6b6b2f8841f765f73",
            ),
            (
                "home/webext/src/web.js",
                "33418ae3cc666c4dfcccd31d9a7fd7a0410b2c7dd8ffaf3786b38b852fa4f6ca",
            ),
        ],
    },
    Rig {
        name: "webext-i18n",
        extension: "ts",
        pin: "12cde7d02e21e700b91917912dc11631a98d71d1a54f9a63e952c3b4ff574262",
        terminal: false,
        minimum: 100,
        reads: &[
            "home/webext/manifest.json",
            "home/webext/src/i18n.js",
            "home/webext/src/ui.css",
            "home/webext/src/home.html",
            "home/webext/src/panel.html",
        ],
        modules: &[],
    },
    Rig {
        name: "webext-place",
        extension: "ts",
        pin: "e6288c1be70bd0f227907f1c8bfcb450d59233ebffafa90c2399ffb64d36a77c",
        terminal: true,
        minimum: 44,
        reads: &["home/webext/manifest.json", "home/webext/src/home.js"],
        modules: &[
            (
                "home/webext/src/db.js",
                "cc3500e30a6d213156b6664b4c9b6c1c1a7da52f89dca97820015182608ca5b3",
            ),
            (
                "home/webext/src/i18n.js",
                "9c9feaa0b6177a5a4de0f029d91f17b6f450f929ccebb3496362e8a415bbdec3",
            ),
            (
                "home/webext/src/library.js",
                "812fbc0f18e954183d0c5bfd5accbd890bececd424398d983cd074001b952ac3",
            ),
            (
                "home/webext/src/place.js",
                "f5c85b618fbe946597cef9471791a63e5edf2e980b562e2b846e1cd8979db59f",
            ),
            (
                "home/webext/src/release.js",
                "b9288d0c28e679394d6d4ae776d2a3f06c01b247931562f7c692844aac980c37",
            ),
            (
                "home/webext/src/status.js",
                "b23cf74e7cb2e6a2a20f12ecafd5f28ec93be9ba07e159e93d65852e185a1fe2",
            ),
            (
                "home/webext/src/update.js",
                "d199458eb427e38bd22bcdf19db7e00a0fd5b8ff50026af6b6b2f8841f765f73",
            ),
        ],
    },
    Rig {
        name: "slides-compact-layouts",
        extension: "ts",
        pin: "ba80acfd4fdc08a0b8eb66e0e787b77bab09669db8ac25e8262f00363c56cc1c",
        terminal: true,
        minimum: 54,
        reads: &[
            "slides/src/compactload.ts",
            "slides/src/main.ts",
            "slides/src/compact.ts",
            "slides/src/model.ts",
            "AGENTS.md",
        ],
        modules: &[
            (
                "kernel/src/tokenize.ts",
                "c9492366e8378aff98f29948c3982b435d7fe94909a35e488f3f2e0b4b9b9ab2",
            ),
            (
                "slides/src/compact.ts",
                "ca288887aef4b45365105f30a7348e7b8ab0cf95a6f8da7078f60d293b8a9269",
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
