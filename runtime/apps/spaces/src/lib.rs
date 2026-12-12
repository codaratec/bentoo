// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors

//! The independent bentoo/spaces runtime. Only this app's modules are linked.

use bentoo_runtime_core::{AppConfig, Runtime};
mod index;

pub fn runtime() -> Runtime {
    Runtime::for_app(AppConfig {
        app: "spaces",
        name: "bentoo/spaces/runtime",
        features: &[
            "document-state",
            "history",
            "spaces-index",
            "spaces-positional-tree",
        ],
        dispatch: Some(index::dispatch),
    })
}

bentoo_runtime_core::export_runtime!(crate::runtime());
