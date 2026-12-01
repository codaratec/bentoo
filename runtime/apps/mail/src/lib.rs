// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors

//! The independent bentoo/mail runtime. Only this app's modules are linked.

use bentoo_runtime_core::{AppConfig, Runtime};
mod mail_threads;

pub fn runtime() -> Runtime {
    Runtime::for_app(AppConfig {
        app: "mail",
        name: "bentoo/mail/runtime",
        features: &["document-state", "history", "mail-threads"],
        dispatch: Some(mail_threads::dispatch),
    })
}

bentoo_runtime_core::export_runtime!(crate::runtime());
