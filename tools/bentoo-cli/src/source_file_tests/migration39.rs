// SPDX-License-Identifier: MIT
//! Complete original sources reviewed in migration 39; never generated at build time.
//!
//! Every entry was derived from the unchanged rig with a developer-side trace under
//! its original Node runtime (exit status, printed assertion count, the repository
//! files it reads) and is re-measured by the native driver once registered.
use super::Rig;
pub(super) const MIGRATION39: &[Rig] = &[
    // scripts/test-convert/pptx-raster.ts
    Rig {
        name: "convert/pptx-raster",
        extension: "ts",
        pin: "9ec665097082d8d746254461e3f9831d382491ba795192968543193f9c55ffa2",
        terminal: false,
        minimum: 10,
        reads: &[],
        modules: &[
            (
                "convert/src/pptx-write/charts.ts",
                "e7cdb2ad60f7d73475c4de900400195ec2e39eb9be7422e355f099fb7683e074",
            ),
            (
                "convert/src/pptx-write/code.ts",
                "a78ee8bf2190a31f96e3be4737b40d8e0a9fc12ac5a451ef70f7845e8c641c71",
            ),
            (
                "convert/src/pptx-write/contract.ts",
                "62a105902dc4e62a7ba56056c8b08248724c74a865c9c341c51ca7fa4047cf25",
            ),
            (
                "convert/src/pptx-write/embed.ts",
                "b4086eec17126b72eeed00df48d0b60db772db450131f93946060b8540210421",
            ),
            (
                "convert/src/pptx-write/fonts.ts",
                "8b2f60d683c94e4b3cc7cc070632719fa6e1ca13f75932047e46869bd8847f72",
            ),
            (
                "convert/src/pptx-write/index.ts",
                "97e9ce9e473c1330679e0c403792528ae47f6534aadeef077fe7c4bd777e7dab",
            ),
            (
                "convert/src/pptx-write/media.ts",
                "ba3148f4f6bf282946cdc91ed84e326ca1883327b7363658adb6ff666d76e0b8",
            ),
            (
                "convert/src/pptx-write/parts.ts",
                "5585460b40699ebb161e79f726e51ef3f2092a6514464260e4f7162b0ca2f762",
            ),
            (
                "convert/src/pptx-write/shapes.ts",
                "00aa19bd42db8213b04dbb97435ffd6941bda100f4c3a381510d853f6e16aa4f",
            ),
            (
                "convert/src/pptx-write/tables.ts",
                "27e71e3ebfca09beb8f46fe1b118f5ce560890148de2f9058cab3bba29dc2fc5",
            ),
            (
                "convert/src/pptx-write/text.ts",
                "86a95ce1487d763af62b051e49fb5a538e1484d7f79c0fe68023be46a228448c",
            ),
            (
                "convert/src/pptx-write/verify.ts",
                "39b4c332fc0bf328a6d1a73a64a7a56ff9924e43ddb6329ac5f4b3298432ef7b",
            ),
            (
                "convert/src/report.ts",
                "58ddce50d997046bb254d148b168708ca6d0677f8ec6741d2e8992fd2da8e468",
            ),
            (
                "convert/src/types.ts",
                "e884d166fda718b53928507005bf37313903e50e6ace1af3511a3fbafb8cc966",
            ),
            (
                "convert/src/xml.ts",
                "4e80c894c7d37595ac629d34d111c966386be046ac578ae87cc67b77111b6ace",
            ),
            (
                "convert/src/xmlout.ts",
                "29e14e52e8b2523ade756d332ece251f211906ae7546909a9ba1d35ad1ec9ebb",
            ),
            (
                "kernel/src/convert/zip.ts",
                "bf4b8023c29752a7a72f54c620d94939ac5512c0eeedb4f4ede153774ad121b9",
            ),
            (
                "scripts/test-convert/_export-harness.ts",
                "1033e1b586771c664552ae086addb7303d9de9a23b4491e3c59e7effb7c48f95",
            ),
        ],
    },
    // scripts/test-convert/pptx-report.ts
    Rig {
        name: "convert/pptx-report",
        extension: "ts",
        pin: "176b13c0f74015fd4561169889cc88d8debf45938e0fa68da08947b9b2ea9972",
        terminal: false,
        minimum: 27,
        reads: &[],
        modules: &[
            (
                "convert/src/deliver.ts",
                "274aaf23f6ea270ac95ab0b2de04475681bd12d89b4880a66b9320a55bf993ca",
            ),
            (
                "convert/src/export.ts",
                "6f4ce72b8f58949abd4a21b61e80ed17e331926d59555332d673f5749078fd77",
            ),
            (
                "convert/src/pptx-write/charts.ts",
                "e7cdb2ad60f7d73475c4de900400195ec2e39eb9be7422e355f099fb7683e074",
            ),
            (
                "convert/src/pptx-write/code.ts",
                "a78ee8bf2190a31f96e3be4737b40d8e0a9fc12ac5a451ef70f7845e8c641c71",
            ),
            (
                "convert/src/pptx-write/contract.ts",
                "62a105902dc4e62a7ba56056c8b08248724c74a865c9c341c51ca7fa4047cf25",
            ),
            (
                "convert/src/pptx-write/embed.ts",
                "b4086eec17126b72eeed00df48d0b60db772db450131f93946060b8540210421",
            ),
            (
                "convert/src/pptx-write/fonts.ts",
                "8b2f60d683c94e4b3cc7cc070632719fa6e1ca13f75932047e46869bd8847f72",
            ),
            (
                "convert/src/pptx-write/index.ts",
                "97e9ce9e473c1330679e0c403792528ae47f6534aadeef077fe7c4bd777e7dab",
            ),
            (
                "convert/src/pptx-write/media.ts",
                "ba3148f4f6bf282946cdc91ed84e326ca1883327b7363658adb6ff666d76e0b8",
            ),
            (
                "convert/src/pptx-write/parts.ts",
                "5585460b40699ebb161e79f726e51ef3f2092a6514464260e4f7162b0ca2f762",
            ),
            (
                "convert/src/pptx-write/shapes.ts",
                "00aa19bd42db8213b04dbb97435ffd6941bda100f4c3a381510d853f6e16aa4f",
            ),
            (
                "convert/src/pptx-write/tables.ts",
                "27e71e3ebfca09beb8f46fe1b118f5ce560890148de2f9058cab3bba29dc2fc5",
            ),
            (
                "convert/src/pptx-write/text.ts",
                "86a95ce1487d763af62b051e49fb5a538e1484d7f79c0fe68023be46a228448c",
            ),
            (
                "convert/src/pptx-write/verify.ts",
                "39b4c332fc0bf328a6d1a73a64a7a56ff9924e43ddb6329ac5f4b3298432ef7b",
            ),
            (
                "convert/src/report.ts",
                "58ddce50d997046bb254d148b168708ca6d0677f8ec6741d2e8992fd2da8e468",
            ),
            (
                "convert/src/types.ts",
                "e884d166fda718b53928507005bf37313903e50e6ace1af3511a3fbafb8cc966",
            ),
            (
                "convert/src/xml.ts",
                "4e80c894c7d37595ac629d34d111c966386be046ac578ae87cc67b77111b6ace",
            ),
            (
                "convert/src/xmlout.ts",
                "29e14e52e8b2523ade756d332ece251f211906ae7546909a9ba1d35ad1ec9ebb",
            ),
            (
                "kernel/src/app.ts",
                "6f6afb2172a963200d9eaa7bbf7f81e0d56245f3730f9ea9134d557a6ebdb75d",
            ),
            (
                "kernel/src/brand.ts",
                "d42745b86a08c07ef8848945f504d62884b3d8a1d6a166902e57528f2a8f0d86",
            ),
            (
                "kernel/src/convert/zip.ts",
                "bf4b8023c29752a7a72f54c620d94939ac5512c0eeedb4f4ede153774ad121b9",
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
                "kernel/src/geom.ts",
                "f200a11b82cf23f9d3cdb3982356063ba44dfd6f612b040da9e1076d26f13b36",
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
                "kernel/src/tips.ts",
                "36c334d8acd0615b929b71984a06a86c489843530dd63a56c49639e2bf1a9068",
            ),
            (
                "kernel/src/update.ts",
                "07807a7d15fc0cedf67c87fcbe22ec1260cbef01a7b1c27c557f1aa50a7fb48b",
            ),
            (
                "slides/src/envelope.ts",
                "fdb4645d7388c35276568339535ad4a4f374cbae1865085ce984dad5af63dd2b",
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
                "slides/src/maths/mathml.ts",
                "94a0de1eaa246d581ade5a1c5ca77a6c278ad0ee8f5d517e131bc09ef0be63da",
            ),
            (
                "slides/src/maths/symbols.ts",
                "1ec1f2a8c58697c806775588025bb724540a63a0383340833687d7b8799cfd02",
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
    // scripts/test-convert/pptx-text.ts
    Rig {
        name: "convert/pptx-text",
        extension: "ts",
        pin: "adb7065451d146fe96f4f7473ccc20f0fce13df1e19f71745d214c85213cd267",
        terminal: true,
        minimum: 52,
        reads: &[],
        modules: &[
            (
                "convert/src/pptx-write/fonts.ts",
                "8b2f60d683c94e4b3cc7cc070632719fa6e1ca13f75932047e46869bd8847f72",
            ),
            (
                "convert/src/pptx-write/parts.ts",
                "5585460b40699ebb161e79f726e51ef3f2092a6514464260e4f7162b0ca2f762",
            ),
            (
                "convert/src/pptx-write/text.ts",
                "86a95ce1487d763af62b051e49fb5a538e1484d7f79c0fe68023be46a228448c",
            ),
            (
                "convert/src/report.ts",
                "58ddce50d997046bb254d148b168708ca6d0677f8ec6741d2e8992fd2da8e468",
            ),
            (
                "convert/src/types.ts",
                "e884d166fda718b53928507005bf37313903e50e6ace1af3511a3fbafb8cc966",
            ),
            (
                "convert/src/xml.ts",
                "4e80c894c7d37595ac629d34d111c966386be046ac578ae87cc67b77111b6ace",
            ),
            (
                "convert/src/xmlout.ts",
                "29e14e52e8b2523ade756d332ece251f211906ae7546909a9ba1d35ad1ec9ebb",
            ),
        ],
    },
    // scripts/test-convert/text.ts
    Rig {
        name: "convert/text",
        extension: "ts",
        pin: "5de7c6a4c8f7b4ca314ab700a204116303bf104590c1e094d825ae80e21c1ede",
        terminal: false,
        minimum: 60,
        reads: &[],
        modules: &[
            (
                "convert/src/inherit.ts",
                "e22d6db92bc2fc482ecfd8ff0b92b42bd5e0c11eccbd7b86dd642815ac7e0c1c",
            ),
            (
                "convert/src/report.ts",
                "58ddce50d997046bb254d148b168708ca6d0677f8ec6741d2e8992fd2da8e468",
            ),
            (
                "convert/src/text.ts",
                "219d0f2c4397904e6082080281f64e965338541779f39d1e497bd414750216cd",
            ),
            (
                "convert/src/theme.ts",
                "e11f2cc9cad8a66166221d5d4ac61a752e0ad73126d359953e29fb84e44085ef",
            ),
            (
                "convert/src/types.ts",
                "e884d166fda718b53928507005bf37313903e50e6ace1af3511a3fbafb8cc966",
            ),
            (
                "convert/src/xml.ts",
                "4e80c894c7d37595ac629d34d111c966386be046ac578ae87cc67b77111b6ace",
            ),
        ],
    },
    // scripts/test-convert/theme.ts
    Rig {
        name: "convert/theme",
        extension: "ts",
        pin: "ac7ec86f1afd998c55997ea0caf5ebc0eceacdc6643fb224851f455c831f25c4",
        terminal: true,
        minimum: 39,
        reads: &[],
        modules: &[
            (
                "convert/src/report.ts",
                "58ddce50d997046bb254d148b168708ca6d0677f8ec6741d2e8992fd2da8e468",
            ),
            (
                "convert/src/theme.ts",
                "e11f2cc9cad8a66166221d5d4ac61a752e0ad73126d359953e29fb84e44085ef",
            ),
            (
                "convert/src/types.ts",
                "e884d166fda718b53928507005bf37313903e50e6ace1af3511a3fbafb8cc966",
            ),
            (
                "convert/src/xml.ts",
                "4e80c894c7d37595ac629d34d111c966386be046ac578ae87cc67b77111b6ace",
            ),
        ],
    },
];
