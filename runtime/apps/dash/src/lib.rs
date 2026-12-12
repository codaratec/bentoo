// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors

//! The independent bentoo/dash runtime. Only this app's modules are linked.

use bentoo_runtime_core::{AppConfig, Runtime};
mod summary;

pub fn runtime() -> Runtime {
    Runtime::for_app(AppConfig {
        app: "dash",
        name: "bentoo/dash/runtime",
        features: &["document-state", "history", "visible-cell-summary"],
        dispatch: Some(summary::dispatch),
    })
}

bentoo_runtime_core::export_runtime!(crate::runtime());
