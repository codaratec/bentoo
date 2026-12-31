// SPDX-License-Identifier: MIT
use super::*;

pub(super) const MIGRATION67: &[Rig] = &[
    Rig {
        name: "type-i18n",
        extension: "ts",
        pin: "0d70e1a4c5492968953e855f0155c4feacdea9ef493077fcf00550f72cc7918d",
        terminal: false,
        minimum: 77,
        reads: &[],
        modules: &[],
    },
    Rig {
        name: "i18n-coverage",
        extension: "mjs",
        pin: "5991b893b6cb54ebb15997e684e556af480ebd1b71058d302796463a4fc6e8e1",
        terminal: false,
        minimum: 30,
        reads: &[],
        modules: &[
            (
                "slides/src/i18n/packed.ts",
                "25cd01cac2f6a1ea4c898b659eaff3859f8bbc1ea7366b8ca5e220aeddce1f80",
            ),
            (
                "slides/src/i18n/packs/ar.ts",
                "90ad0dabad6d1f058f08be62ac2553c74362ed9de92c7c1033fa1408ab25aa63",
            ),
            (
                "slides/src/i18n/packs/bn.ts",
                "20c943d907b2a08b3c9ff0a3f9ea8356ea98e1d292b5bbafa843dade841b202e",
            ),
            (
                "slides/src/i18n/packs/da.ts",
                "e7013b5b792ec017212d11a5494d00edd75bf4bc33ab7af63f038fde9d5dc90e",
            ),
            (
                "slides/src/i18n/packs/fa.ts",
                "722a90202f25065f66ff1fb92a269c1e0c40f480575633e77f061154ba93d805",
            ),
            (
                "slides/src/i18n/packs/fi.ts",
                "c800519be5f5761558a0a6d3376b405489b00c083e73240838e7892b0766e05e",
            ),
            (
                "slides/src/i18n/packs/fil.ts",
                "b3e0cf16966f2f5650351c067112f5625396d9b91db9dfadfe9dbf79c6ad96fb",
            ),
            (
                "slides/src/i18n/packs/he.ts",
                "dbdc66df18c5d6520b974f0f04df521e5ed2d0c1261875996aa72d6d4b4f1a2e",
            ),
            (
                "slides/src/i18n/packs/hi.ts",
                "dbc3c66366c6c3f7341ca64ba87e96cc07a5bfd898fe63fe69bf9b65e311328c",
            ),
            (
                "slides/src/i18n/packs/id.ts",
                "13c714cd2875aa66ce0c8201c3e907a6e1db0002c497805c958ab535a9dbbeb7",
            ),
            (
                "slides/src/i18n/packs/ko.ts",
                "82aaf549c4ba4f4e1c4d0188d722328ba520274b55479e0ab3b3d66433f06e0f",
            ),
            (
                "slides/src/i18n/packs/ms.ts",
                "c18a8eae416fc31dc0513d2c5f8fd55a5888f5d2ca36cae2d1e83ac38ddbc7ab",
            ),
            (
                "slides/src/i18n/packs/nb.ts",
                "a7326a0e876c070ba0a56d2d8c4ceefb9273c37d3d13711325b5987b1fc3fa47",
            ),
            (
                "slides/src/i18n/packs/nl.ts",
                "cd1638f12bf3e460a2713ad1fae6ecae6c1d2a87fd6429e7d2f1b5e341ab7c6d",
            ),
            (
                "slides/src/i18n/packs/pl.ts",
                "b25913f8cc9ca7d291c2bd67b4885d6773cf380bf6cec8f47da5e634f09a7b05",
            ),
            (
                "slides/src/i18n/packs/ru.ts",
                "65d339dd1094cee2a2490d7e55da8982c1c2679b0613846476558759beed22fe",
            ),
            (
                "slides/src/i18n/packs/sv.ts",
                "9fb66e7be47306f1774c95fc5075e98c392f65e4d3101a28982349949b76d418",
            ),
            (
                "slides/src/i18n/packs/th.ts",
                "8e49363130051678ac4f403fcb0fc48c4b37be3a1e15c751c9ddb629884e55ad",
            ),
            (
                "slides/src/i18n/packs/tk.ts",
                "ae79242e7578427fd13613f1020d6624c6c2289a839a18f7227d8dc2c8d8264f",
            ),
            (
                "slides/src/i18n/packs/tr.ts",
                "e612854cbf3565db31fad284c6088ba4b31151dfe29e63a8b4d834a715272720",
            ),
            (
                "slides/src/i18n/packs/uk.ts",
                "22893ed1140f108067dbb7693cb414abf031ae84877fc9cfb1e288788475df63",
            ),
            (
                "slides/src/i18n/packs/ur.ts",
                "cfa95dcc827d35b5bdd6d732aeec5307e049f47817c4e979afad81e985cc016d",
            ),
            (
                "slides/src/i18n/packs/vi.ts",
                "c5584dda828f9a434663e19811ccd3515c87d0f7ed5201261c4a44288a7888cb",
            ),
        ],
    },
];
