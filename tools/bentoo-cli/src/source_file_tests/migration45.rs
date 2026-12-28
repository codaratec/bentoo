// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Newly reviewed complete source-file rigs appended after the frozen historical registry.
use super::*;
pub(super) const MIGRATION45: &[Rig] = &[
    Rig {
        name: "ui-tooltip",
        extension: "ts",
        pin: "7d88b4f8999073a24b40a41eb0595de7d2753840250e667f638df2775cea6aa7",
        terminal: true,
        minimum: 34,
        reads: &[
            "kernel/src/ui/tooltip.css",
            "slides/src/styles.css",
            "spaces/src/styles.css",
            "dash/src/styles.css",
            "type/src/styles.css",
        ],
        modules: &[
            (
                "kernel/src/ui/tooltip.ts",
                "35b11c7cde78e5d2fe944de015e296448f9c4d499a6762f8a24aee0fdb5d25cc",
            ),
            (
                "scripts/lib/ui-theme-guard.ts",
                "cd44ff7eaf3e6ded6a84e940323905695b876c453d641985b2c6621d4ec2f5ca",
            ),
        ],
    },
    Rig {
        name: "slides-starterdeck",
        extension: "ts",
        pin: "e587836db2f12bdc167b7b9ba4c9c76f20cbbbf91475b86dee97b200b37d67a2",
        terminal: false,
        minimum: 18,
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
                "kernel/src/sync/crdt.ts",
                "577e538a0c856d15bfde67deb57e4e3b58920b55a0860254a1f0e08978fdf6ea",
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
                "slides/src/components.ts",
                "d85cbd037e80fb6431fb9fa1a68f0aefdc05fc4e1d7e2beff06b8f5c3e42f17e",
            ),
            (
                "slides/src/connectors.ts",
                "c1aa742dec44f1b85fec30194284a3441c44930f70366b08b437669a65ff2a1f",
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
                "slides/src/derive.ts",
                "591a8f88f44b2085be83ff91bc2c5c3f97d5b2877cb3bcd53fcba6b1cfede931",
            ),
            (
                "slides/src/diff.ts",
                "f5997eacc292e15c276fa50b29a0667ec527fc1418744dc36ba94bd450f724b2",
            ),
            (
                "slides/src/docclass.ts",
                "1d1d32e0be7e129c7b95e52b8b61ef1d437cb6abd48892b9f05de1d49cae1edf",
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
                "slides/src/stacks.ts",
                "88325234d7de28585d7ba0c9e5025c1befcfa351a24c423eb0be2b62de4c3735",
            ),
            (
                "slides/src/starterdeck.ts",
                "9d5de75534024c66874365c2fd98b8ca7d1725b75c5564d74b39c524e7fa552b",
            ),
            (
                "slides/src/sync/crdt.ts",
                "06cefe63c42020f4b48b2b8cfc338ce3d20c511a9261907caa1a4c89521936a1",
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
];
