// SPDX-License-Identifier: MIT
// Entire original relay entries and native-esbuild graphs reviewed at 53177ede.
// Source-reviewed lower bounds; actual complete runs must confirm these counts.
use super::super::migration19_relay::{HARNESS, HARNESS_PIN, WORKER, WORKER_PIN};
use super::Rig;
pub(super) const MIGRATION19: &[Rig] = &[
    Rig {
        name: "relay-auth",
        extension: "ts",
        pin: "53d21589a2d8ad36d58cfc5819aeb2785f72edc5fed06c22f47c94dec062367d",
        terminal: true,
        minimum: 49,
        reads: &[],
        modules: &[(WORKER, WORKER_PIN), (HARNESS, HARNESS_PIN)],
    },
    Rig {
        name: "relay-broadcast",
        extension: "ts",
        pin: "e77bd0aa06bba5398744c4713b111215cd6a3c134ba19369fc24679203b07c57",
        terminal: true,
        minimum: 100,
        reads: &[],
        modules: &[(WORKER, WORKER_PIN), (HARNESS, HARNESS_PIN)],
    },
    Rig {
        name: "relay-blob-errors",
        extension: "ts",
        pin: "b48bce627f9c6149b1543fa8a9c0f5a40477aa4f9e65c9a836af2eaa5e3a7280",
        terminal: true,
        minimum: 9,
        reads: &[],
        modules: &[(WORKER, WORKER_PIN), (HARNESS, HARNESS_PIN)],
    },
];
