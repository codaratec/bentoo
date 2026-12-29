// SPDX-License-Identifier: MIT
use super::*;

pub(super) const MIGRATION59: &[Rig] = &[Rig {
    name: "doc-index",
    extension: "mjs",
    pin: "cfffa4272dec186e2e07aacb38ec8c3a5f716bf8223d9ad46a776797c3bdac3b",
    terminal: false,
    minimum: 80,
    reads: &["home/fixtures/expected.json"],
    modules: &[(
        "home/doc-index.mjs",
        "ca7e992c8059e1e7a69205cc1950dc89759e9bd55e440464a33347cbf8b3ae70",
    )],
}];
