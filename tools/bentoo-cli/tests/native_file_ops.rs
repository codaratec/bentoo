// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
// The same audited native modules are included as in native_deck_assets so the
// independent test executable can exercise this module before CLI integration.
#![allow(dead_code)]
#[path = "../src/browser.rs"]
mod browser;
#[path = "../src/deck_assets.rs"]
mod deck_assets;
#[path = "../src/deps.rs"]
mod deps;
#[path = "../src/frontend.rs"]
mod frontend;
#[path = "../src/guestbook.rs"]
mod guestbook;
#[path = "../src/native_file_ops.rs"]
mod native_file_ops;
#[path = "../src/pack.rs"]
mod pack;
#[path = "../recipe_hash.rs"]
mod recipe_hash;
#[path = "../src/runtime.rs"]
mod runtime;
