// SPDX-License-Identifier: MIT
//! Complete original sources reviewed in migration 22; never generated at build time.
//!
//! Every entry was derived from the unchanged rig with a developer-side trace under
//! its original Node runtime (exit status, printed assertion count, the repository
//! files it reads) and is re-measured by the native driver once registered.
use super::Rig;
pub(super) const MIGRATION22: &[Rig] = &[
    // scripts/test-slides-hint-keys.ts
    Rig {
        name: "slides-hint-keys",
        extension: "ts",
        pin: "826bcf34b69f8ed6673eadb849b2563a3c31f54c9df60d6cfd25e0f8c3454d83",
        terminal: true,
        minimum: 10,
        reads: &[],
        modules: &[
            (
                "slides/src/editor/hints.ts",
                "fa0ba3eda84c91136602e3a5c432f1c091c2ddad104be2b0caeb148f5fcbed3e",
            ),
        ],
    },
    // scripts/test-slides-presence-toasts.ts
    Rig {
        name: "slides-presence-toasts",
        extension: "ts",
        pin: "696bc0df714b629add5f6d2d148b2880f23ff8d917a33afa37e8b138446b1dc6",
        terminal: true,
        minimum: 12,
        reads: &[],
        modules: &[
            (
                "slides/src/editor/presencetoasts.ts",
                "cbd68c6709c18f4aedfbfdce76c4fdc31ba1fea2bc7b9d23be7573fa1d7ec113",
            ),
        ],
    },
    // scripts/test-slides-derive.ts
    Rig {
        name: "slides-derive",
        extension: "ts",
        pin: "c6669891a0f73e943bc0e4631fa5e51ea131848a9d3b027e0f09ebf2361c8202",
        terminal: true,
        minimum: 6,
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
                "kernel/src/sync/crdt.ts",
                "577e538a0c856d15bfde67deb57e4e3b58920b55a0860254a1f0e08978fdf6ea",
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
                "slides/src/docclass.ts",
                "1d1d32e0be7e129c7b95e52b8b61ef1d437cb6abd48892b9f05de1d49cae1edf",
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
    // scripts/test-slides-multiselect.ts
    Rig {
        name: "slides-multiselect",
        extension: "ts",
        pin: "edb62fdb0621d58b400c9030eda7ae310639226ff760d49bfb16a624e3fdc427",
        terminal: true,
        minimum: 22,
        reads: &[],
        modules: &[
            (
                "slides/src/editor/slidesel.ts",
                "0add94c504d0ea00f032ba3b91f20ace0880c1301ba2cfee18a0b2086fe4a084",
            ),
        ],
    },
    // scripts/test-slides-measure-geom.ts
    Rig {
        name: "slides-measure-geom",
        extension: "ts",
        pin: "d17a57d3dbf9194ea251f83cfd3aa53c1d7267ab3a06c8895443083a99eab5c1",
        terminal: false,
        minimum: 32,
        reads: &[],
        modules: &[
            (
                "slides/src/editor/measure-geom.ts",
                "4945882d0b83d283fe846b83c6b74a523ce368c22bd8774ef5f14c389a52abf5",
            ),
        ],
    },
    // scripts/test-slides-gate-keys.ts
    Rig {
        name: "slides-gate-keys",
        extension: "ts",
        pin: "c922ba9412c97c50fb76d631da4f5347095de9116ab92b84035042907faeb63e",
        terminal: true,
        minimum: 51,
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
                "slides/src/restoregate.ts",
                "c4272d0a3a4ebc218bea9b880dd186f22798f61c679e3a465e43c3a348dbbd61",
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
