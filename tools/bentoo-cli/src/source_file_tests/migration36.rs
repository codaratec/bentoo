// SPDX-License-Identifier: MIT
//! Complete original sources reviewed in migration 36; never generated at build time.
//!
//! Every entry was derived from the unchanged rig with a developer-side trace under
//! its original Node runtime (exit status, printed assertion count, the repository
//! files it reads) and is re-measured by the native driver once registered.
use super::Rig;
pub(super) const MIGRATION36: &[Rig] = &[
    // scripts/test-convert/inherit.ts
    Rig {
        name: "convert/inherit",
        extension: "ts",
        pin: "4d41e040bee2bf3de045819a6ae39c5ef10749dcd673cf2c317ee192c4a85e04",
        terminal: false,
        minimum: 49,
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
                "convert/src/types.ts",
                "e884d166fda718b53928507005bf37313903e50e6ace1af3511a3fbafb8cc966",
            ),
            (
                "convert/src/xml.ts",
                "4e80c894c7d37595ac629d34d111c966386be046ac578ae87cc67b77111b6ace",
            ),
        ],
    },
    // scripts/test-convert/pptx-code-embed.ts
    Rig {
        name: "convert/pptx-code-embed",
        extension: "ts",
        pin: "6d093827cb06a39976bc1c73ae0201709f7612006ba0cea417106e2e5a75b47b",
        terminal: false,
        minimum: 17,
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
    // scripts/test-convert/pptx-links.ts
    Rig {
        name: "convert/pptx-links",
        extension: "ts",
        pin: "402ec9c926b32929aec92da9da2bfe35fb52aac3e68a34b89df637a6790b45b7",
        terminal: false,
        minimum: 46,
        reads: &[],
        modules: &[
            (
                "convert/src/inherit.ts",
                "e22d6db92bc2fc482ecfd8ff0b92b42bd5e0c11eccbd7b86dd642815ac7e0c1c",
            ),
            (
                "convert/src/media.ts",
                "e3a4ffb39aa8d9872ecfcb3169debcae3666ff08114e64d1e5de2c113538360b",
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
                "convert/src/pptx.ts",
                "f14b7e24531d6e573860b96496b160591c7a95968a57facf2c7a1a8ab14dc82b",
            ),
            (
                "convert/src/report.ts",
                "58ddce50d997046bb254d148b168708ca6d0677f8ec6741d2e8992fd2da8e468",
            ),
            (
                "convert/src/shapes.ts",
                "9265657907217716132b3042aed91444096dce8e062f3316520444817192bbe7",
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
            (
                "scripts/test-convert/_fixtures.ts",
                "d939091e0d8ab3ea9b80a69a09a8898adc703e13b53e5679c70ed97fffa21c44",
            ),
        ],
    },
    // scripts/test-dash-canvasformula.ts
    Rig {
        name: "dash-canvasformula",
        extension: "ts",
        pin: "4f5fb290d6886da6aa33484a32c14ed65f1a4d553b8dc7fb44031d5c08567396",
        terminal: false,
        minimum: 66,
        reads: &[],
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
                "dash/src/placedsource.ts",
                "68b4f7ca0f86163166b1e2dbbbe370b327d0fe7c8ce4b29f72ddd5043fa5c6dd",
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
                "dash/src/structured.ts",
                "da6643319204124190d61cebd3b6ef19724aac3b33fd72de5d978220ab0f5356",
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
    // scripts/test-convert/pptx-states.ts
    Rig {
        name: "convert/pptx-states",
        extension: "ts",
        pin: "b0a4f13adecb0f9cf3ae90f46f1ff7fcc0049cf5ca6d48b9ea8c0bf4c9800c10",
        terminal: false,
        minimum: 14,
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
];
