// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors

//! The independent bentoo/type runtime. Only this app's modules are linked.

use bentoo_runtime_core::{AppConfig, Runtime};
mod layout;
mod math;
mod move_units;
mod pagination;

fn dispatch(request: &serde_json::Value) -> Option<serde_json::Value> {
    move_units::dispatch(request)
        .or_else(|| layout::dispatch(request))
        .or_else(|| pagination::dispatch(request))
        .or_else(|| math::dispatch(request))
}

pub fn runtime() -> Runtime {
    Runtime::for_app(AppConfig {
        app: "type",
        name: "bentoo/type/runtime",
        features: &[
            "document-state",
            "history",
            "block-units",
            "block-movement",
            "page-geometry",
            "paragraph-layout",
            "pagination",
            "footnote-pagination",
            "math-parser",
            "math-layout",
        ],
        dispatch: Some(dispatch),
    })
}

bentoo_runtime_core::export_runtime!(crate::runtime());
