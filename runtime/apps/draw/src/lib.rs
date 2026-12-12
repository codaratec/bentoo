// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors

//! The independent bentoo/draw runtime. Only this app's modules are linked.

mod routing;
mod spatial;

use bentoo_runtime_core::{AppConfig, Runtime};

pub fn runtime() -> Runtime {
    Runtime::for_app(AppConfig {
        app: "draw",
        name: "bentoo/draw/runtime",
        features: &[
            "document-state",
            "history",
            "spatial-grid",
            "connector-routing-1",
            "connector-routing-2",
        ],
        dispatch: Some(dispatch),
    })
}

fn dispatch(request: &serde_json::Value) -> Option<serde_json::Value> {
    routing::dispatch(request).or_else(|| spatial::dispatch(request))
}

bentoo_runtime_core::export_runtime!(crate::runtime());
