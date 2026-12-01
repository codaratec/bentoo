// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors

//! The independent bentoo/talk runtime. Only this app's modules are linked.

use bentoo_runtime_core::{AppConfig, Runtime};

pub fn runtime() -> Runtime {
    Runtime::for_app(AppConfig {
        app: "talk",
        name: "bentoo/talk/runtime",
        features: &["document-state", "history"],
        dispatch: None,
    })
}

bentoo_runtime_core::export_runtime!(crate::runtime());
