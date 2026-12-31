// SPDX-License-Identifier: MIT
use super::*;

pub(super) const MIGRATION71: &[Rig] = &[Rig {
    name: "apphash",
    extension: "ts",
    pin: "91864cdbfdf2e14d55e709b5ec2de2b26a67b5860cdc42d33ae571d99af06d23",
    terminal: false,
    minimum: 20,
    reads: &["scripts/publish-site.mjs", "scripts/reseed-guestbook.mjs"],
    modules: &[
        (
            "scripts/lib/apphash.mjs",
            "fb856dfb2b996a409b0ab87ca70f09dd753162b37f93754dddf65afd80b41e4e",
        ),
        (
            "scripts/lib/payload.mjs",
            "7976763ffbcee58272d1711d65b062dabbe8d6f1e85abbf1e59b6c972c1cb897",
        ),
        (
            "scripts/lib/b86.mjs",
            "f5500c544df9b89fe1e571e1fa02daaeed642cc117ed8bba5b31f281d1425be6",
        ),
        (
            "scripts/lib/b91.mjs",
            "a33008c31c2088228fe58c8352370dc9f152da55ac7740acbeb3cf15a750411f",
        ),
        (
            "scripts/lib/unlzma.js",
            "3320575e80ca1ddab29903437ff4e501e00ac73fe980f37c415ca360eddc9565",
        ),
        (
            "kernel/src/gate1.ts",
            "c4433f6787235d0c4b0debe28a81aebc19372e891b5bd09b233c9506b4d35c0c",
        ),
    ],
}];
