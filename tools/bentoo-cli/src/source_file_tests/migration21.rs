// SPDX-License-Identifier: MIT
//! Complete original sources reviewed in migration 21; never generated at build time.
//!
//! Every entry was derived from the unchanged rig with a developer-side trace under
//! its original Node runtime (exit status, printed assertion count, the repository
//! files it reads) and is re-measured by the native driver once registered.
use super::Rig;
pub(super) const MIGRATION21: &[Rig] = &[
    // scripts/test-layouts.ts
    Rig {
        name: "layouts",
        extension: "ts",
        pin: "bed3131be1e23ba63c0fba240cf1b947ca5fad14cb3180348cf9e9759abe24e2",
        terminal: false,
        minimum: 9,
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
    // scripts/test-slides-code-fence.ts
    Rig {
        name: "slides-code-fence",
        extension: "ts",
        pin: "056db04a106f6b12f6c9a90ed16038c9dd69fb59287acbc8a29995441d00587a",
        terminal: true,
        minimum: 41,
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
                "kernel/src/tokenize.ts",
                "c9492366e8378aff98f29948c3982b435d7fe94909a35e488f3f2e0b4b9b9ab2",
            ),
            (
                "slides/src/docclass.ts",
                "1d1d32e0be7e129c7b95e52b8b61ef1d437cb6abd48892b9f05de1d49cae1edf",
            ),
            (
                "slides/src/editor/codefence.ts",
                "129faca5a8d3447763a3634dfcb07cb6b68410d4f4889bbb7a8583248930df84",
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
    // scripts/test-slides-contrast.ts
    Rig {
        name: "slides-contrast",
        extension: "ts",
        pin: "08e75360d4023025a695fa526a4f7e4aafef04500d3443f655a55dc58cb5c39a",
        terminal: true,
        minimum: 17,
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
                "slides/src/editor/inspector/colorvalue.ts",
                "7b5ddd4727f50c2efeb19b155b99be025cab2da7844791139ede3d29817894a1",
            ),
            (
                "slides/src/editor/inspector/contrast.ts",
                "f4271875219e99f852ec5d11f777b33b47ea0bdd0ce6826a6b5361afafde858f",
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
    // scripts/test-slides-countup-number.ts
    Rig {
        name: "slides-countup-number",
        extension: "ts",
        pin: "84a6f3e14cd14990827b5bdc0d6cf1224324b4b13b686f3ffc812e7767e8e050",
        terminal: true,
        minimum: 30,
        reads: &["slides/src/present.ts"],
        modules: &[
            (
                "slides/src/countnumber.ts",
                "72b075cd5bbc4e85af8b051a3a7f79320bef18b35357ebfae89f2665dbcc66eb",
            ),
        ],
    },
    // scripts/test-slides-paint.ts
    Rig {
        name: "slides-paint",
        extension: "ts",
        pin: "8b69a6c8c47382df9b6b0e06a207cd34b7111a464b67a583a735b9e10373b750",
        terminal: true,
        minimum: 11,
        reads: &[],
        modules: &[
            (
                "kernel/src/docfields.ts",
                "76cda4a200fd2b35305d7b4d0b4d31df6fb954c537768d5760794bc41cc53c69",
            ),
            (
                "kernel/src/geom.ts",
                "f200a11b82cf23f9d3cdb3982356063ba44dfd6f612b040da9e1076d26f13b36",
            ),
            (
                "kernel/src/shape.ts",
                "69ce53746ce7eedda2e788884ba79d14c9a9aba2eb0fad88bda2ae9e8748a21b",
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
                "slides/src/docclass.ts",
                "1d1d32e0be7e129c7b95e52b8b61ef1d437cb6abd48892b9f05de1d49cae1edf",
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
        ],
    },
];
