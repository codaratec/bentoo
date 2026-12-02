// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors

//! The independent bentoo/dash runtime. Only this app's modules are linked.

use bentoo_runtime_core::{AppConfig, Runtime};
mod filter;
mod formula;
mod pivot;
mod summary;
fn dispatch(request: &serde_json::Value) -> Option<serde_json::Value> {
    filter::dispatch(request)
        .or_else(|| formula::dispatch(request))
        .or_else(|| pivot::dispatch(request))
        .or_else(|| summary::dispatch(request))
}

pub fn runtime() -> Runtime {
    Runtime::for_app(AppConfig {
        app: "dash",
        name: "bentoo/dash/runtime",
        features: &[
            "document-state",
            "history",
            "visible-cell-summary",
            "formula-engine",
            "filter-engine",
            "pivot-engine",
        ],
        dispatch: Some(dispatch),
    })
}

bentoo_runtime_core::export_runtime!(crate::runtime());
