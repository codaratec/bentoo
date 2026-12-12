// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors

//! The independent bentoo/talk runtime. Only this app's modules are linked.

use bentoo_runtime_core::{AppConfig, Runtime};
mod talk;
mod text;

fn dispatch(request: &serde_json::Value) -> Option<serde_json::Value> {
    text::dispatch(request).or_else(|| talk::dispatch(request))
}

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
            "message-text",
            "message-mentions",
            "message-search",
        ],
        dispatch: Some(dispatch),
    })
}

bentoo_runtime_core::export_runtime!(crate::runtime());
