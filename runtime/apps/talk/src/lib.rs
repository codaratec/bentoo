// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors

//! The independent bentoo/talk runtime. Only this app's modules are linked.

use bentoo_runtime_core::{AppConfig, Runtime};
mod talk;

pub fn runtime() -> Runtime {
    Runtime::for_app(AppConfig {
        app: "talk",
        name: "bentoo/talk/runtime",
        features: &[
            "app:talk",
            "document-state",
            "history",
            "threads",
            "reactions",
            "pins",
            "unread",
        ],
        dispatch: Some(talk::dispatch),
    })
}

bentoo_runtime_core::export_runtime!(crate::runtime());
