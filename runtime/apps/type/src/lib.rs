// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors

//! The independent bentoo/type runtime. Only this app's modules are linked.

use bentoo_runtime_core::{AppConfig, Runtime};
mod move_units;

pub fn runtime() -> Runtime {
    Runtime::for_app(AppConfig {
        app: "type",
        name: "bentoo/type/runtime",
        features: &["document-state", "history", "block-units", "block-movement"],
        dispatch: Some(move_units::dispatch),
    })
}

bentoo_runtime_core::export_runtime!(crate::runtime());
