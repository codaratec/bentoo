// SPDX-License-Identifier: MIT
use super::*;

pub(super) const MIGRATION86: &[Rig] = &[Rig {
    name: "home-inspector",
    extension: "mjs",
    pin: "a21f02eecee8f070bc8215a396c6af438215badebd5fde1a6f5427617c56252c",
    terminal: true,
    minimum: 18,
    reads: &["home/android/app/src/main/java/page/bento/home/DocumentOrigin.kt"],
    modules: &[],
}];
