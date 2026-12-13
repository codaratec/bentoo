// SPDX-License-Identifier: MIT
//! Migration 52: the MathML element-classification rig. Its exact const-arrow
//! `check` helper is observed by the existing source-pinned const-helper
//! bridge; the reviewed Node event-loop profile supplies the writable
//! `requestAnimationFrame` binding the original rig replaces.
//!
//! Developed on a parallel line as that line's migration 44 and renumbered
//! when the two lines were united on main: 44 is `origin-overrides` and
//! `ui-tooltip` here.
use super::*;

pub(super) const MIGRATION52: &[Rig] = &[Rig {
    name: "anim-elements",
    extension: "ts",
    pin: "70f6da9ab473777917f428cab5643e0665377c0a9e0560fafb4ea82e8a697f6d",
    terminal: true,
    minimum: 10,
    reads: &[],
    modules: &[(
        "kernel/src/anim.ts",
        "07ee321f5a4d48c48ffa9b766625f40bf187f6aa46525b248d60826f283afd33",
    )],
}];
