// SPDX-License-Identifier: MIT
use super::*;

pub(super) const MIGRATION72: &[Rig] = &[Rig {
    name: "publish-gate",
    extension: "mjs",
    pin: "42d7c9612ed908070b54c31ded28dd4662e15ab22652d6c6ccea15714a1901f4",
    terminal: false,
    minimum: 19,
    reads: &[],
    modules: &[(
        "scripts/site-inventory.mjs",
        "f2ae928ca238503c017ed84727203f2df80d1276ecb0e1ff9cb5f795e2bb801c",
    )],
}];
