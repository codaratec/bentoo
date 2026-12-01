// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors

//! The independent bentoo/draw runtime. Only this app's modules are linked.

mod spatial;

use bentoo_runtime_core::{AppConfig, Runtime};

pub fn runtime() -> Runtime {
    Runtime::for_app(AppConfig {
        app: "draw",
        name: "bentoo/draw/runtime",
        features: &["document-state", "history", "spatial-grid"],
        dispatch: Some(spatial::dispatch),
    })
}

bentoo_runtime_core::export_runtime!(crate::runtime());
