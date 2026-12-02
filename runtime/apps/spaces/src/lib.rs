// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors

//! The independent bentoo/spaces runtime. Only this app's modules are linked.

use bentoo_runtime_core::{AppConfig, Runtime};
mod calc;
mod index;
mod query;

fn dispatch(request: &serde_json::Value) -> Option<serde_json::Value> {
    index::dispatch(request)
        .or_else(|| query::dispatch(request))
        .or_else(|| calc::dispatch(request))
}

pub fn runtime() -> Runtime {
    Runtime::for_app(AppConfig {
        app: "spaces",
        name: "bentoo/spaces/runtime",
        features: &[
            "document-state",
            "history",
            "spaces-index",
            "spaces-positional-tree",
            "spaces-query",
            "spaces-filter",
            "notes-calculator",
        ],
        dispatch: Some(dispatch),
    })
}

bentoo_runtime_core::export_runtime!(crate::runtime());
