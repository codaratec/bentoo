// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors

//! The independent bentoo/slides runtime. Only this app's modules are linked.

mod view;

use bentoo_runtime_core::{AppConfig, Runtime};

pub fn runtime() -> Runtime {
    Runtime::for_app(AppConfig {
        app: "slides",
        name: "bentoo/slides/runtime",
        features: &[
            "document-state",
            "history",
            "slide-view",
            "slide-navigation",
        ],
        dispatch: Some(view::dispatch),
    })
}

bentoo_runtime_core::export_runtime!(crate::runtime());
