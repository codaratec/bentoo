// SPDX-License-Identifier: MIT
//! Complete original sources reviewed in migration 38; never generated at build time.
//!
//! Every entry was derived from the unchanged rig with a developer-side trace under
//! its original Node runtime (exit status, printed assertion count, the repository
//! files it reads) and is re-measured by the native driver once registered.
use super::Rig;
pub(super) const MIGRATION38: &[Rig] = &[
    // scripts/test-convert/pptx-charts.ts
    Rig {
        name: "convert/pptx-charts",
        extension: "ts",
        pin: "bd09b2a245a35a812dd38552a7d14bd94994fc811fcbba8c35aea891da1590b4",
        terminal: false,
        minimum: 55,
        reads: &[],
        modules: &[
            (
                "convert/src/pptx-write/charts.ts",
                "e7cdb2ad60f7d73475c4de900400195ec2e39eb9be7422e355f099fb7683e074",
            ),
            (
                "convert/src/pptx-write/fonts.ts",
                "8b2f60d683c94e4b3cc7cc070632719fa6e1ca13f75932047e46869bd8847f72",
            ),
            (
                "convert/src/pptx-write/tables.ts",
                "27e71e3ebfca09beb8f46fe1b118f5ce560890148de2f9058cab3bba29dc2fc5",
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
    // scripts/test-convert/pptx-parts.ts
    Rig {
        name: "convert/pptx-parts",
        extension: "ts",
        pin: "e9632c39f4007ad293ff0b31e6941baa3f89ab808fdb90e11d102cb72079a1d5",
        terminal: false,
        minimum: 74,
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
                "convert/src/xml.ts",
                "4e80c894c7d37595ac629d34d111c966386be046ac578ae87cc67b77111b6ace",
            ),
            (
                "convert/src/xmlout.ts",
                "29e14e52e8b2523ade756d332ece251f211906ae7546909a9ba1d35ad1ec9ebb",
            ),
        ],
    },
    // scripts/test-convert/pptx-shapes.ts
    Rig {
        name: "convert/pptx-shapes",
        extension: "ts",
        pin: "40a02370a229c99221c5cfa0059da48a7b5170394fd0d023a53e426aede69000",
        terminal: true,
        minimum: 103,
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
                "convert/src/pptx-write/shapes.ts",
                "00aa19bd42db8213b04dbb97435ffd6941bda100f4c3a381510d853f6e16aa4f",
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
    // scripts/test-convert/pptx-tables.ts
    Rig {
        name: "convert/pptx-tables",
        extension: "ts",
        pin: "034ba8960d6ef5fbe03915230695c4b4fc258fef33b58e7299398cf4ee663855",
        terminal: false,
        minimum: 55,
        reads: &[],
        modules: &[
            (
                "convert/src/pptx-write/fonts.ts",
                "8b2f60d683c94e4b3cc7cc070632719fa6e1ca13f75932047e46869bd8847f72",
            ),
            (
                "convert/src/pptx-write/tables.ts",
                "27e71e3ebfca09beb8f46fe1b118f5ce560890148de2f9058cab3bba29dc2fc5",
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
    // scripts/test-convert/pptx-write.ts
    Rig {
        name: "convert/pptx-write",
        extension: "ts",
        pin: "27d286d427b7c520498889786bbcde50863c6eec87565a2c64dd661482d83148",
        terminal: false,
        minimum: 107,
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
