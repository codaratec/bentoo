// SPDX-License-Identifier: MIT
use super::*;

pub(super) const MIGRATION88: &[Rig] = &[Rig {
    name: "webext-i18n-runtime",
    extension: "mjs",
    pin: "a5444ec07f793e2e60980e65f5e046d720e75587cf9b675a0a5188d5b6d60024",
    terminal: false,
    minimum: 26,
    reads: &[
        "home/webext/src/i18n.js",
        "home/webext/_locales/en/messages.json",
        "home/webext/_locales/de/messages.json",
        "home/webext/_locales/ja/messages.json",
    ],
    modules: &[],
}];
