// SPDX-License-Identifier: MIT
use super::*;

pub(super) const MIGRATION81: &[Rig] = &[Rig {
    name: "draw-rust-routing",
    extension: "ts",
    pin: "a65f98f0dec604d750f454c7d355065ac923447b14d3ccb5e1416dc119d7958f",
    terminal: false,
    minimum: 55293,
    reads: &[
        "runtime/apps/draw/src/routing.rs",
        "runtime/apps/draw/src/routing_search.rs",
    ],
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
}];
