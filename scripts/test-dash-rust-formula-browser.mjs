#!/usr/bin/env node
// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
// Full-tier entry: real built offline shell, trusted editing, formula runtime
// diagnostics, history and save/reopen. Node is only the test driver.
process.argv.push('--browser')
await import('./test-dash-rust-formula.ts')
