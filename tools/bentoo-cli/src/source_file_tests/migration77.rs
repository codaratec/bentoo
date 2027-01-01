// SPDX-License-Identifier: MIT
use super::*;

pub(super) const MIGRATION77: &[Rig] = &[Rig {
    name: "slides-links",
    extension: "ts",
    pin: "f105aa813b50552c11d7e40e1c8995049c5088661edca3e66c8877a560056751",
    terminal: false,
    minimum: 33,
    reads: &[
        "slides/src/render.ts",
        "slides/src/present.ts",
        "slides/src/editor/canvas.ts",
        "slides/src/editor/markdown.ts",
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
}];
