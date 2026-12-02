// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors

//! The independent bentoo/mail runtime. Only this app's modules are linked.

use bentoo_runtime_core::{AppConfig, Runtime};
mod mail_threads;
mod mime;
mod search;

pub fn runtime() -> Runtime {
    Runtime::for_app(AppConfig {
        app: "mail",
        name: "bentoo/mail/runtime",
        features: &[
            "document-state",
            "history",
            "mail-threads",
            "mail-search",
            "mime-engine",
        ],
        dispatch: Some(dispatch),
    })
}
fn dispatch(request: &serde_json::Value) -> Option<serde_json::Value> {
    mime::dispatch(request)
        .or_else(|| search::dispatch(request))
        .or_else(|| mail_threads::dispatch(request))
}

bentoo_runtime_core::export_runtime!(crate::runtime());
