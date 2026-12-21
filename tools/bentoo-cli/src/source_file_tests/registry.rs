// SPDX-License-Identifier: MIT
//! Manually reviewed complete original sources at 1b9803f8; never generated at build time.
pub(super) struct Rig {
    pub name: &'static str,
    pub extension: &'static str,
    pub pin: &'static str,
    pub terminal: bool,
    pub minimum: usize,
    pub reads: &'static [&'static str],
    pub modules: &'static [(&'static str, &'static str)],
}
/// A rig admitted to the Playwright stand-in: the built shells its pages may
/// open, relative to the repository root, and the deadline of the whole rig.
pub(super) struct BrowserRig {
    pub shells: &'static [&'static str],
    pub deadline_ms: u64,
}
/// The browser channel is a reviewed capability: a rig is installed on it only
/// by being named here, and only with the shells this table gives it.
pub(super) fn browser(rig: &Rig) -> Option<&'static BrowserRig> {
    BROWSER
        .iter()
        .find(|(name, _)| *name == rig.name)
        .map(|(_, profile)| profile)
}
const BROWSER: &[(&str, BrowserRig)] = &[
    (
        "dash-fields-browser",
        BrowserRig {
            shells: &["dash/dist-single/Bento_Dash.bento.html"],
            deadline_ms: 600_000,
        },
    ),
    (
        "slides-audience-gate-browser",
        BrowserRig {
            shells: &["slides/dist-single/Bento_Slides.bento.html"],
            deadline_ms: 600_000,
        },
    ),
    (
        "slides-code-fence-browser",
        BrowserRig {
            shells: &["slides/dist-single/Bento_Slides.bento.html"],
            deadline_ms: 600_000,
        },
    ),
    (
        "slides-color-popover-browser",
        BrowserRig {
            shells: &["slides/dist-single/Bento_Slides.bento.html"],
            deadline_ms: 600_000,
        },
    ),
    (
        "slides-fields-browser",
        BrowserRig {
            shells: &["slides/dist-single/Bento_Slides.bento.html"],
            deadline_ms: 600_000,
        },
    ),
    (
        "slides-finish-browser",
        BrowserRig {
            shells: &["slides/dist-single/Bento_Slides.bento.html"],
            deadline_ms: 600_000,
        },
    ),
    (
        "slides-frames-browser",
        BrowserRig {
            shells: &["slides/dist-single/Bento_Slides.bento.html"],
            deadline_ms: 600_000,
        },
    ),
    (
        "slides-inspector-fixes-browser",
        BrowserRig {
            shells: &["slides/dist-single/Bento_Slides.bento.html"],
            deadline_ms: 600_000,
        },
    ),
    (
        "slides-inspector-look-browser",
        BrowserRig {
            shells: &["slides/dist-single/Bento_Slides.bento.html"],
            deadline_ms: 600_000,
        },
    ),
    (
        "slides-inspector-scrub-browser",
        BrowserRig {
            shells: &["slides/dist-single/Bento_Slides.bento.html"],
            deadline_ms: 600_000,
        },
    ),
    (
        "slides-laser-release-browser",
        BrowserRig {
            shells: &["slides/dist-single/Bento_Slides.bento.html"],
            deadline_ms: 600_000,
        },
    ),
    (
        "slides-press-handoff-browser",
        BrowserRig {
            shells: &["slides/dist-single/Bento_Slides.bento.html"],
            deadline_ms: 600_000,
        },
    ),
    (
        "slides-recovery-off-browser",
        BrowserRig {
            shells: &["slides/dist-single/Bento_Slides.bento.html"],
            deadline_ms: 600_000,
        },
    ),
    (
        "slides-segmented-browser",
        BrowserRig {
            shells: &["slides/dist-single/Bento_Slides.bento.html"],
            deadline_ms: 600_000,
        },
    ),
    (
        "slides-shift-select-browser",
        BrowserRig {
            shells: &["slides/dist-single/Bento_Slides.bento.html"],
            deadline_ms: 600_000,
        },
    ),
    (
        "slides-table-radius-browser",
        BrowserRig {
            shells: &["slides/dist-single/Bento_Slides.bento.html"],
            deadline_ms: 600_000,
        },
    ),
    (
        "type-find-browser",
        BrowserRig {
            shells: &["type/dist-single/Bento_Type.bento.html"],
            deadline_ms: 600_000,
        },
    ),
    (
        "draw-rust-routing-browser",
        BrowserRig {
            shells: &["draw/dist-single/bentoo_draw.bento.html"],
            deadline_ms: 600_000,
        },
    ),
    (
        "slides-empty-fold-browser",
        BrowserRig {
            shells: &["slides/dist-single/Bento_Slides.bento.html"],
            deadline_ms: 600_000,
        },
    ),
    (
        "slides-figma-paint-browser",
        BrowserRig {
            shells: &["slides/dist-single/Bento_Slides.bento.html"],
            deadline_ms: 600_000,
        },
    ),
    (
        "slides-handles-browser",
        BrowserRig {
            shells: &["slides/dist-single/Bento_Slides.bento.html"],
            deadline_ms: 600_000,
        },
    ),
    (
        "slides-help-sheet-browser",
        BrowserRig {
            shells: &["slides/dist-single/Bento_Slides.bento.html"],
            deadline_ms: 600_000,
        },
    ),
    (
        "slides-hover-steady-browser",
        BrowserRig {
            shells: &["slides/dist-single/Bento_Slides.bento.html"],
            deadline_ms: 600_000,
        },
    ),
    (
        "slides-steady-chrome-browser",
        BrowserRig {
            shells: &["slides/dist-single/Bento_Slides.bento.html"],
            deadline_ms: 600_000,
        },
    ),
    (
        "slides-ux-canvas-browser",
        BrowserRig {
            shells: &["slides/dist-single/Bento_Slides.bento.html"],
            deadline_ms: 600_000,
        },
    ),
    (
        "slides-ux-craft-browser",
        BrowserRig {
            shells: &["slides/dist-single/Bento_Slides.bento.html"],
            deadline_ms: 600_000,
        },
    ),
    (
        "slides-ux-inspector-browser",
        BrowserRig {
            shells: &["slides/dist-single/Bento_Slides.bento.html"],
            deadline_ms: 600_000,
        },
    ),
    (
        "slides-ux-morph-browser",
        BrowserRig {
            shells: &["slides/dist-single/Bento_Slides.bento.html"],
            deadline_ms: 600_000,
        },
    ),
    (
        "type-boot-browser",
        BrowserRig {
            shells: &["type/dist-single/Bento_Type.bento.html"],
            deadline_ms: 600_000,
        },
    ),
    (
        "slides-components-browser",
        BrowserRig {
            shells: &["slides/dist-single/Bento_Slides.bento.html"],
            deadline_ms: 600_000,
        },
    ),
    (
        "slides-layer-groups-browser",
        BrowserRig {
            shells: &["slides/dist-single/Bento_Slides.bento.html"],
            deadline_ms: 600_000,
        },
    ),
    (
        "slides-booleans-browser",
        BrowserRig {
            shells: &["slides/dist-single/Bento_Slides.bento.html"],
            deadline_ms: 600_000,
        },
    ),
    (
        "slides-bullet-indent-browser",
        BrowserRig {
            shells: &["slides/dist-single/Bento_Slides.bento.html"],
            deadline_ms: 600_000,
        },
    ),
    (
        "slides-typed-list-browser",
        BrowserRig {
            shells: &["slides/dist-single/Bento_Slides.bento.html"],
            deadline_ms: 600_000,
        },
    ),
    (
        "slides-paint-browser",
        BrowserRig {
            shells: &["slides/dist-single/Bento_Slides.bento.html"],
            deadline_ms: 600_000,
        },
    ),
    (
        "slides-pick-layer-browser",
        BrowserRig {
            shells: &["slides/dist-single/Bento_Slides.bento.html"],
            deadline_ms: 600_000,
        },
    ),
    (
        "slides-topbar-stable-browser",
        BrowserRig {
            shells: &["slides/dist-single/Bento_Slides.bento.html"],
            deadline_ms: 600_000,
        },
    ),
];
#[path = "extra.rs"]
mod extra;
#[path = "host.rs"]
mod host;
#[cfg(test)]
#[path = "host_registry_tests.rs"]
mod host_registry_tests;
#[path = "migration11.rs"]
mod migration11;
#[cfg(test)]
#[path = "migration11_tests.rs"]
mod migration11_tests;
#[path = "migration12.rs"]
mod migration12;
#[path = "migration13.rs"]
mod migration13;
#[cfg(test)]
#[path = "migration13_tests.rs"]
mod migration13_tests;
#[path = "migration14.rs"]
mod migration14;
#[cfg(test)]
#[path = "migration14_tests.rs"]
mod migration14_tests;
#[path = "migration15.rs"]
mod migration15;
#[cfg(test)]
#[path = "migration15_tests.rs"]
mod migration15_tests;
#[path = "migration16.rs"]
mod migration16;
#[cfg(test)]
#[path = "migration16_tests.rs"]
mod migration16_tests;
#[path = "migration17.rs"]
mod migration17;
#[cfg(test)]
#[path = "migration17_tests.rs"]
mod migration17_tests;
#[path = "migration18.rs"]
mod migration18;
#[cfg(test)]
#[path = "migration18_tests.rs"]
mod migration18_tests;
#[path = "migration19.rs"]
mod migration19;
#[cfg(test)]
#[path = "migration19_tests.rs"]
mod migration19_tests;
#[path = "migration20.rs"]
mod migration20;
#[cfg(test)]
#[path = "migration20_tests.rs"]
mod migration20_tests;
#[path = "migration21.rs"]
mod migration21;
#[cfg(test)]
#[path = "migration21_tests.rs"]
mod migration21_tests;
#[path = "migration22.rs"]
mod migration22;
#[cfg(test)]
#[path = "migration22_tests.rs"]
mod migration22_tests;
#[path = "migration23.rs"]
mod migration23;
#[cfg(test)]
#[path = "migration23_tests.rs"]
mod migration23_tests;
#[path = "migration24.rs"]
mod migration24;
#[cfg(test)]
#[path = "migration24_tests.rs"]
mod migration24_tests;
#[path = "migration25.rs"]
mod migration25;
#[cfg(test)]
#[path = "migration25_tests.rs"]
mod migration25_tests;
#[path = "migration26.rs"]
mod migration26;
#[cfg(test)]
#[path = "migration26_tests.rs"]
mod migration26_tests;
#[path = "migration27.rs"]
mod migration27;
#[cfg(test)]
#[path = "migration27_tests.rs"]
mod migration27_tests;
#[path = "migration28.rs"]
mod migration28;
#[cfg(test)]
#[path = "migration28_tests.rs"]
mod migration28_tests;
#[path = "migration29.rs"]
mod migration29;
#[cfg(test)]
#[path = "migration29_tests.rs"]
mod migration29_tests;
#[path = "migration30.rs"]
mod migration30;
#[cfg(test)]
#[path = "migration30_tests.rs"]
mod migration30_tests;
#[path = "migration31.rs"]
mod migration31;
#[cfg(test)]
#[path = "migration31_tests.rs"]
mod migration31_tests;
#[path = "migration32.rs"]
mod migration32;
#[cfg(test)]
#[path = "migration32_tests.rs"]
mod migration32_tests;
#[path = "migration33.rs"]
mod migration33;
#[cfg(test)]
#[path = "migration33_tests.rs"]
mod migration33_tests;
#[path = "migration34.rs"]
mod migration34;
#[cfg(test)]
#[path = "migration34_tests.rs"]
mod migration34_tests;
#[path = "migration35.rs"]
mod migration35;
#[cfg(test)]
#[path = "migration35_tests.rs"]
mod migration35_tests;
#[path = "migration36.rs"]
mod migration36;
#[cfg(test)]
#[path = "migration36_tests.rs"]
mod migration36_tests;
#[path = "migration37.rs"]
mod migration37;
#[cfg(test)]
#[path = "migration37_tests.rs"]
mod migration37_tests;
#[path = "migration38.rs"]
mod migration38;
#[cfg(test)]
#[path = "migration38_tests.rs"]
mod migration38_tests;
#[path = "migration39.rs"]
mod migration39;
#[cfg(test)]
#[path = "migration39_tests.rs"]
mod migration39_tests;
#[path = "migration40.rs"]
mod migration40;
#[cfg(test)]
#[path = "migration40_tests.rs"]
mod migration40_tests;
#[path = "migration41.rs"]
mod migration41;
#[cfg(test)]
#[path = "migration41_tests.rs"]
mod migration41_tests;
#[path = "migration42.rs"]
mod migration42;
#[cfg(test)]
#[path = "migration42_tests.rs"]
mod migration42_tests;
#[path = "migration43.rs"]
mod migration43;
#[cfg(test)]
#[path = "migration43_tests.rs"]
mod migration43_tests;
#[path = "migration44.rs"]
mod migration44;
#[cfg(test)]
#[path = "migration44_tests.rs"]
mod migration44_tests;
#[path = "migration45.rs"]
mod migration45;
#[cfg(test)]
#[path = "migration45_tests.rs"]
mod migration45_tests;
#[path = "migration46.rs"]
mod migration46;
#[cfg(test)]
#[path = "migration46_tests.rs"]
mod migration46_tests;
#[path = "migration47.rs"]
mod migration47;
#[cfg(test)]
#[path = "migration47_tests.rs"]
mod migration47_tests;
#[path = "migration48.rs"]
mod migration48;
#[cfg(test)]
#[path = "migration48_tests.rs"]
mod migration48_tests;
#[path = "migration49.rs"]
mod migration49;
#[cfg(test)]
#[path = "migration49_tests.rs"]
mod migration49_tests;
#[path = "migration50.rs"]
mod migration50;
#[cfg(test)]
#[path = "migration50_tests.rs"]
mod migration50_tests;
#[path = "migration51.rs"]
mod migration51;
#[cfg(test)]
#[path = "migration51_tests.rs"]
mod migration51_tests;
#[path = "migration52.rs"]
mod migration52;
#[cfg(test)]
#[path = "migration52_tests.rs"]
mod migration52_tests;
#[path = "migration53.rs"]
mod migration53;
#[cfg(test)]
#[path = "migration53_tests.rs"]
mod migration53_tests;
#[path = "migration54.rs"]
mod migration54;
#[cfg(test)]
#[path = "migration54_tests.rs"]
mod migration54_tests;
#[path = "migration55.rs"]
mod migration55;
#[cfg(test)]
#[path = "migration55_tests.rs"]
mod migration55_tests;
#[path = "migration56.rs"]
mod migration56;
#[cfg(test)]
#[path = "migration56_tests.rs"]
mod migration56_tests;
#[path = "migration57.rs"]
mod migration57;
#[cfg(test)]
#[path = "migration57_tests.rs"]
mod migration57_tests;
#[path = "migration58.rs"]
mod migration58;
#[cfg(test)]
#[path = "migration58_tests.rs"]
mod migration58_tests;
#[path = "migration59.rs"]
mod migration59;
#[cfg(test)]
#[path = "migration59_tests.rs"]
mod migration59_tests;
#[path = "migration60.rs"]
mod migration60;
#[cfg(test)]
#[path = "migration60_tests.rs"]
mod migration60_tests;
#[path = "migration61.rs"]
mod migration61;
#[cfg(test)]
#[path = "migration61_tests.rs"]
mod migration61_tests;
pub(super) fn all() -> impl Iterator<Item = &'static Rig> {
    RIGS.iter()
        .chain(extra::EXTRA.iter())
        .chain(host::HOST.iter())
        .chain(migration11::MIGRATION11.iter())
        .chain(migration12::MIGRATION12.iter())
        .chain(migration13::MIGRATION13.iter())
        .chain(migration14::MIGRATION14.iter())
        .chain(migration15::MIGRATION15.iter())
        .chain(migration16::MIGRATION16.iter())
        .chain(migration17::MIGRATION17.iter())
        .chain(migration18::MIGRATION18.iter())
        .chain(migration19::MIGRATION19.iter())
        .chain(migration20::MIGRATION20.iter())
        .chain(migration21::MIGRATION21.iter())
        .chain(migration22::MIGRATION22.iter())
        .chain(migration23::MIGRATION23.iter())
        .chain(migration24::MIGRATION24.iter())
        .chain(migration25::MIGRATION25.iter())
        .chain(migration26::MIGRATION26.iter())
        .chain(migration27::MIGRATION27.iter())
        .chain(migration28::MIGRATION28.iter())
        .chain(migration29::MIGRATION29.iter())
        .chain(migration30::MIGRATION30.iter())
        .chain(migration31::MIGRATION31.iter())
        .chain(migration32::MIGRATION32.iter())
        .chain(migration33::MIGRATION33.iter())
        .chain(migration34::MIGRATION34.iter())
        .chain(migration35::MIGRATION35.iter())
        .chain(migration36::MIGRATION36.iter())
        .chain(migration37::MIGRATION37.iter())
        .chain(migration38::MIGRATION38.iter())
        .chain(migration39::MIGRATION39.iter())
        .chain(migration40::MIGRATION40.iter())
        .chain(migration41::MIGRATION41.iter())
        .chain(migration42::MIGRATION42.iter())
        .chain(migration43::MIGRATION43.iter())
        .chain(migration44::MIGRATION44.iter())
        .chain(migration45::MIGRATION45.iter())
        .chain(migration46::MIGRATION46.iter())
        .chain(migration47::MIGRATION47.iter())
        .chain(migration48::MIGRATION48.iter())
        .chain(migration49::MIGRATION49.iter())
        .chain(migration50::MIGRATION50.iter())
        .chain(migration51::MIGRATION51.iter())
        .chain(migration52::MIGRATION52.iter())
        .chain(migration53::MIGRATION53.iter())
        .chain(migration54::MIGRATION54.iter())
        .chain(migration55::MIGRATION55.iter())
        .chain(migration56::MIGRATION56.iter())
        .chain(migration57::MIGRATION57.iter())
        .chain(migration58::MIGRATION58.iter())
        .chain(migration59::MIGRATION59.iter())
        .chain(migration60::MIGRATION60.iter())
        .chain(migration61::MIGRATION61.iter())
}
pub(super) fn final_exit_suffix(rig: &Rig) -> &'static str {
    match rig.name {
        // form-rust-runtime never exits: it ends on its own summary log and the
        // driver's manual completion publishes its checks-only counters. The
        // empty suffix pins that there is no exit call to match.
        "form-rust-runtime" => "",
        "mail-jmap"
        | "mail-i18n-browser"
        | "slides-font-lifecycle-browser"
        | "draw-rust-routing-browser"
        | "mail-rust-search-browser" => "",
        "relay-auth" => "finish('test-relay-auth')",
        "relay-broadcast" => "finish('test-relay-broadcast')",
        "relay-blob-errors" => "finish('relay blob errors')",
        "doc-layout" | "tokenize" | "codediff" | "anim-inline" | "anim-elements" => {
            "process.exit(FAILS.length ? 1 : 0)"
        }
        "type-micro" | "draw-spatial" | "sync-show" | "sync-snapshot-collab" => {
            "process.exit(failures ? 1 : 0);"
        }
        "spaces-mentions" => "process.exit(failed ? 1 : 0)",
        "type-track" | "type-font" | "type-preview" => "if (bad) process.exit(1);",
        "enc-title" => "process.exit(bad ? 1 : 0)",
        "type-store" => "if (failures) process.exit(1);",
        // The directory rig exits with its own failure count as the code.
        "directory" => "process.exit(fails)",
        // The four xlsx package rigs end by writing the exit code, which under
        // Node lets the script finish; none calls exit.
        "dash-xlsx-style-overlay"
        | "dash-xlsx-roundtrip"
        | "dash-xlsx-edits"
        | "dash-xlsx-drawings" => "if (failures) process.exitCode = 1",
        "type-image" | "type-print" | "type-blocks" | "type-toc" | "type-layout" | "type-cite"
        | "type-model" | "type-find" | "type-comments" | "type-xref" | "type-math"
        | "type-styles" | "mail-invite" | "type-redline" | "type-link" | "draw-model"
        | "draw-store" | "mail-callayout" | "mail-ical" | "mail-mime" | "mail-model"
        | "mail-thread" | "mail-grants" | "type-canon" => "if (failures) process.exit(1);",
        "layouts"
        | "slides-measure-geom"
        | "draw-preview"
        | "talk-md"
        | "dash-canvascells"
        | "dash-chartbind"
        | "dash-model"
        | "dash-store"
        | "crdt-delprop"
        | "sync-flat"
        | "theme"
        | "sync-shape"
        | "preview"
        | "slide-store"
        | "spaces-caret"
        | "sync-parent-text"
        | "spaces-calc"
        | "sync-spaces"
        | "type-restore-gate"
        | "dash-formula-dialog"
        | "dash-a11y"
        | "dash-a1"
        | "dash-gl"
        | "dash-import"
        | "dash-formula"
        | "dash-cellformula"
        | "dash-preview"
        | "dash-condfmt"
        | "convert/inherit"
        | "convert/pptx-raster"
        | "convert/pptx-report"
        | "convert/text"
        | "convert/pptx-lists"
        | "dash-rowcol"
        | "dash-validate"
        | "convert/pptx-code-embed"
        | "convert/pptx-links"
        | "dash-canvasformula"
        | "convert/pptx-states"
        | "talk-model"
        | "talk-sync"
        | "blobs"
        | "spaces-undo"
        | "return-gate"
        | "spaces-agent"
        | "dash-viz3d"
        | "convert/media"
        | "slides-font-weight"
        | "dash-surfaces"
        | "spaces-copytiers"
        | "spaces-invite"
        | "type-share"
        | "dash-fields-browser"
        | "slides-copy-browser"
        | "slides-fields-browser"
        | "slides-inspector-fixes-browser"
        | "slides-inspector-look-browser"
        | "slides-laser-release-browser"
        | "slides-segmented-browser"
        | "slides-shift-select-browser"
        | "type-find-browser"
        | "slides-layer-groups-browser"
        | "slides-pick-layer-browser"
        | "type-boot-browser" => "if (failures) process.exit(1)",
        "convert/pptx-charts"
        | "convert/pptx-parts"
        | "convert/pptx-media"
        | "convert/pptx-tables"
        | "convert/pptx-write" => "if (failures > 0) process.exit(1)",
        _ => "process.exit(failures ? 1 : 0)",
    }
}
pub(super) fn named_counter_profile(rig: &Rig) -> Option<crate::script_tests::NamedSourceCounters> {
    use crate::script_tests::NamedSourceCounters;
    match rig.name {
        "type-chrome" => Some(NamedSourceCounters::TypeChrome),
        "spaces-mentions" => Some(NamedSourceCounters::SpacesMentions),
        _ => None,
    }
}
/// Reviewed rigs whose own counters are not named `checks`/`failures`.
pub(super) fn counter_names(rig: &Rig) -> Option<(&'static str, &'static str)> {
    match rig.name {
        "type-fields" | "type-move" | "type-track" | "enc-title" | "type-font" | "type-preview" => {
            Some(("checks", "bad"))
        }
        // The directory worker rig counts `passes`/`fails` and exits with the
        // failure count.
        "directory" => Some(("passes", "fails")),
        _ => None,
    }
}
pub(super) fn counter_contract(rig: &Rig) -> &'static str {
    match rig.name {
        "type-fields" | "type-move" | "type-track" | "enc-title" | "type-font" | "type-preview" => {
            "checks/bad"
        }
        "directory" => "passes/fails",
        "relay-auth" | "relay-broadcast" | "relay-blob-errors" => "observed exported ok/tally",
        "doc-layout" => "observed ok/FAILS.length",
        "anim-elements" | "tokenize" | "codediff" => "observed check/FAILS.length",
        "locale-resolve" => "observed ok/failed",
        "slides-starterdeck" => "observed ok/failures",
        "bentoo-brand" | "rust-runtime" => "nodeAssertions",
        "type-chrome" => "checks/bad",
        "spaces-mentions" => "ran/failed",
        _ => "checks/failures",
    }
}
#[cfg(test)]
pub(super) fn strict_assertions(rig: &Rig) -> bool {
    matches!(rig.name, "bentoo-brand" | "rust-runtime")
}
pub(super) fn source_adjustment(rig: &Rig) -> Option<serde_json::Value> {
    match rig.name {
        "body-seal" => Some(serde_json::json!({
            "kind":"reviewed-branding-expectations",
            "baseline_normalized_sha256":"e182762a3b0ae06127dbb13fa1d395618d61a0e8b8cb8c4dd733548298fd1b95",
            "changed_filename_expectations":2,
            "retained_checks":38,
            "detail":"Bento_Test[...].bento.html -> bentoo_Test[...].bento.html; other source bytes/assertions unchanged"
        })),
        "sync-spaces" => Some(serde_json::json!({
            "kind":"reviewed-entry-reexport-stripped",
            "removed_exports":1,
            "removed_statement":"export { SPACES_SHAPE }",
            "retained_checks":16,
            "detail":"Only the entry's external re-export is stripped from the reviewed execution copy; imports, assertions and the pinned original file are unchanged"
        })),
        _ => None,
    }
}
/// Reviewed execution-copy adaptation. The original file is always pinned and
/// approved first; only the named statement is removed from the worker copy.
pub(super) fn entry_adaptation<'a>(rig: &Rig, source: &'a str) -> std::borrow::Cow<'a, str> {
    const STATEMENT: &str = "export { SPACES_SHAPE }";
    if rig.name != "sync-spaces" {
        return std::borrow::Cow::Borrowed(source);
    }
    debug_assert_eq!(source.matches(STATEMENT).count(), 1);
    std::borrow::Cow::Owned(source.replace(STATEMENT, ""))
}
pub(super) fn default_fs_namespace(rig: &Rig) -> bool {
    rig.name == "spaces-model"
}
pub(super) fn utf8_buffer(rig: &Rig) -> bool {
    // The complete pinned model rig calls Buffer.byteLength(svg) exactly once;
    // mail-ical measures UTF-8 line widths and round-trips text through the
    // same byte bridge (byteLength/from/toString stay UTF-8 only).
    rig.name == "spaces-model" || rig.name == "mail-ical"
}
/// Reviewed byte-object capability. These two rigs inspect sealed bytes
/// through `Buffer.from`/`Buffer.concat`/hex/latin1 encodings and, for roster,
/// `createHash('sha256')` over the reviewed hash stand-in. The bridge copies
/// every input, bounds the byte budget, refuses every encoding and method
/// beyond the reviewed surface at runtime, and audits each operation with its
/// input and output hex.
pub(super) fn byte_object(rig: &Rig) -> bool {
    matches!(
        rig.name,
        "mail-grants" | "roster" | "type-canon" | "mail-jmap" | "link" | "sync-snapshot-collab"
    )
}
/// Reviewed optional-jsdom refusal. These rigs import `jsdom` inside their own
/// try/catch and fall back to a no-DOM branch; the alias maps the package name
/// to a module whose import rejects, so the worker copy takes exactly the
/// branch the original rig takes under Node without the package installed. The
/// original entry bytes are unchanged.
pub(super) fn jsdom_refusal(rig: &Rig) -> bool {
    matches!(rig.name, "enc-title" | "type-font" | "type-preview")
}
/// The reviewed optional-section notes. Each rig prints its own when its
/// guarded `jsdom` import rejects, describing a section its own header marks
/// as separately verified; the note must appear exactly once, byte-exact, and
/// any other skip-like line still fails the run. Each rig's measured minimum
/// is the count of its own run on that branch.
pub(super) fn reviewed_skip_note(rig: &Rig) -> Option<&'static str> {
    match rig.name {
        "enc-title" | "type-preview" => Some("— skipped: jsdom is not installed —"),
        "type-font" => {
            Some("--    skipped: jsdom is not installed (the browser check below covers it)")
        }
        _ => None,
    }
}
/// Reviewed binary source-file reads: no-encoding `readFileSync` on exactly
/// these reviewed paths returns a copied Uint8Array built from the snapshot's
/// own base64 evidence; every other rig and every other path is refused.
pub(super) fn binary_reads(rig: &Rig) -> &'static [&'static str] {
    match rig.name {
        "slides-font-weight" => &[
            "scripts/fixtures/fonts/BentoWeightStatic.ttf",
            "scripts/fixtures/fonts/BentoWeightStatic.woff2",
            "scripts/fixtures/fonts/BentoWeightVar.ttf",
            "scripts/fixtures/fonts/BentoWeightVar.woff",
            "scripts/fixtures/fonts/BentoWeightVar.woff2",
        ],
        // The xlsx package rigs read one independent openpyxl workbook as
        // bytes; every other path is refused.
        "dash-xlsx-style-overlay"
        | "dash-xlsx-roundtrip"
        | "dash-xlsx-edits"
        | "dash-session-replace"
        | "dash-xlsx-package" => &["scripts/fixtures/dash-excel-independent.xlsx"],
        _ => &[],
    }
}
pub(super) fn binary_fs(rig: &Rig) -> bool {
    !binary_reads(rig).is_empty()
}
/// Reviewed closed base64 Buffer bridge: both migration-51 rigs reach only
/// `Buffer.from(bytes)` and `Buffer.from(text,'base64')` with
/// `toString()`/`toString('base64')`, audited and re-checked by Rust.
pub(super) fn byte_buffer(rig: &Rig) -> bool {
    matches!(rig.name, "convert/media" | "slides-font-weight")
}
/// Reviewed closed byte-compare Buffer bridge: the migration-57 xlsx rigs and
/// `dash-xlsx-package` reach only `Buffer.from(bytes)`, `Buffer.from(text,'base64')`,
/// `toString('base64')` and `equals` between two created buffers, audited and
/// re-checked by Rust.
pub(super) fn byte_compare(rig: &Rig) -> bool {
    matches!(
        rig.name,
        "dash-xlsx-style-overlay"
            | "dash-xlsx-roundtrip"
            | "dash-xlsx-edits"
            | "dash-xlsx-drawings"
            | "dash-xlsx-package"
    )
}
/// Reviewed default-import assertion bridge. The complete original mail rigs,
/// `type-rust-pagination` and the two migration-58 xlsx/session rigs import
/// `node:assert` (or `node:assert/strict`) and reach only the shim's own
/// callable `assert(...)` / `assert.equal` / `assert.ok` inside their own check
/// helpers; the shim is the already-reviewed script-rig assertion capability,
/// and its calls are counted by the worker without replacing the rig's own
/// `checks`/`failures` counters.
pub(super) fn assert_module(rig: &Rig) -> bool {
    matches!(
        rig.name,
        "form-rust-runtime"
            | "mail-i18n-browser"
            | "slides-font-lifecycle-browser"
            | "draw-rust-routing-browser"
            | "mail-rust-search-browser"
            | "mail-callayout"
            | "mail-grants"
            | "mail-ical"
            | "mail-mime"
            | "mail-model"
            | "mail-thread"
            | "type-rust-pagination"
            | "dash-session-replace"
            | "dash-xlsx-package"
    )
}
/// Reviewed checks-only counter shape: these rigs throw on failure (their
/// original `assert` import) and keep only a `checks` counter, so the driver's
/// manual completion publishes `failures: 0` literally and a failing run is a
/// thrown original assertion, not a published failure count.
pub(super) fn checks_only(rig: &Rig) -> bool {
    matches!(
        rig.name,
        "form-rust-runtime"
            | "type-rust-pagination"
            | "dash-session-replace"
            | "dash-xlsx-package"
            | "draw-rust-routing-browser"
    )
}
/// Reviewed exit-code write. The four migration-57 rigs end with
/// `if (failures) process.exitCode = 1`: under Node that only sets the exit
/// code and lets the script finish, which is why none is terminal. The
/// worker's `process` stand-in has no `exitCode`; a run that reaches the line
/// has already failed and fails there, so the verdict is the same.
#[cfg(test)]
pub(super) fn exit_code_write(rig: &Rig) -> bool {
    matches!(
        rig.name,
        "dash-xlsx-style-overlay"
            | "dash-xlsx-roundtrip"
            | "dash-xlsx-edits"
            | "dash-xlsx-drawings"
    )
}
/// Reviewed Node event-loop profile: real timers and the original Node global
/// shape, with a manual completion that waits for the timer queue to idle.
///
/// Two rigs here need more than timers:
///
///   * `blobs` installs its own in-process `fetch` replacement, which is only
///     assignable because under this profile the refused network globals are
///     writable bindings, exactly as they are under the original Node runtime.
///   * `spaces-undo` drives the real store, whose edit transaction defers its
///     observer notification through `setTimeout`; the original rig simply
///     awaits that timer, so the reviewed profile keeps it real.
///
/// `ui-tooltip` needs only the timers: the real kernel tooltip module schedules
/// its auto-dismiss through `setTimeout` in `show()`, which the pure profile
/// refuses before any assertion can run. `file-handle`, `webext-saveas` and
/// `dash-sync-inbound` await the same real timers through their own settle
/// promises and heartbeat waits.
///
/// `dash-xlsx-roundtrip` and `dash-xlsx-drawings`, like `blobs`, install their
/// own in-process `fetch` replacement and restore it in a `finally`.
/// `dash-xlsx-edits`, like `dash-save-revisions`, drives the real dash store,
/// whose edit transaction defers its observer notification through `setTimeout`.
///
/// `dash-session-replace` drives real `SyncSession`s (an interval heartbeat it
/// clears itself) and awaits its own settle timers.
/// `dash-surfaces` awaits one settle timer while the About surface lists saved
/// versions.
pub(super) fn event_loop(rig: &Rig) -> Option<u64> {
    match rig.name {
        "anim-elements"
        | "dash-share-dirty"
        | "dash-entryparse"
        | "dash-datavalid"
        | "dash-entry"
        | "dash-filterui"
        | "dash-menu"
        | "savequeue"
        | "dash-store"
        | "blobs"
        | "spaces-undo"
        | "ui-tooltip"
        | "file-handle"
        | "webext-saveas"
        | "dash-sync-inbound"
        | "mail-jmap"
        | "sync-show"
        | "sync-snapshot-collab"
        | "sync-spaces-session"
        | "docstore"
        | "dash-save-revisions"
        | "dash-xlsx-roundtrip"
        | "dash-xlsx-drawings"
        | "dash-xlsx-edits"
        | "dash-session-replace"
        | "dash-surfaces" => Some(15_000),
        _ => None,
    }
}
/// Reviewed TypeScript resolve-hook registrations. The native bundler already
/// resolves and transforms what the original hook did, so the registration is
/// only acknowledged (audited against the pinned hook), never executed.
pub(super) fn ts_hooks(rig: &Rig) -> bool {
    matches!(
        rig.name,
        "slides-alpha-refs"
            | "slides-save-revisions"
            | "slides-share"
            | "slides-sync-allowlist"
            | "slides-countup-number"
            | "type-fields"
            | "type-move"
            | "type-restore-gate"
            | "type-track"
            | "type-store"
            | "sync-show"
            | "sync-snapshot-collab"
            | "sync-spaces-session"
            | "docstore"
            | "type-font"
            | "type-preview"
            | "type-rust-pagination"
            | "type-share"
            | "slides-starterdeck"
    )
}
pub(super) fn css_hooks(rig: &Rig) -> bool {
    matches!(
        rig.name,
        "dash-actions"
            | "dash-computedtype"
            | "dash-coltype"
            | "dash-cellfmt"
            | "dash-starter"
            | "dash-tocolumns"
            | "dash-pastespecial"
            | "dash-condfmtui"
            | "dash-names"
            | "dash-surface"
            | "dash-share-dirty"
            | "dash-autosave"
            | "dash-entryparse"
            | "dash-frontier"
            | "dash-xshift"
            | "dash-datavalid"
            | "dash-entry"
            | "dash-filterui"
            | "dash-find"
            | "dash-menu"
            | "dash-dashboard"
            | "dash-panelrhythm"
            | "dash-attrs"
            | "dash-formula-dialog"
            | "dash-colours"
            | "dash-a11y"
            | "dash-spill"
            | "dash-sync-inbound"
            | "dash-recovery"
            | "dash-save-revisions"
            | "dash-xlsx-edits"
            | "dash-surfaces"
    )
}
pub(super) fn ambient_keys(rig: &Rig) -> &'static [&'static str] {
    match rig.name {
        // Browser channel rigs: the Playwright seam, the Chrome path and the
        // shell overrides each entry reads. Each list is exactly what its
        // entries read, which the process contract checks.
        "dash-fields-browser"
        | "mail-i18n-browser"
        | "slides-audience-gate-browser"
        | "slides-autolink-browser"
        | "slides-backslash-browser"
        | "slides-code-fence-browser"
        | "slides-color-popover-browser"
        | "slides-copy-browser"
        | "slides-disk-change-browser"
        | "slides-fields-browser"
        | "slides-finish-browser"
        | "slides-font-lifecycle-browser"
        | "slides-frames-browser"
        | "slides-inspector-fixes-browser"
        | "slides-inspector-look-browser"
        | "slides-inspector-scrub-browser"
        | "slides-laser-release-browser"
        | "slides-paste-spaces-browser"
        | "slides-press-handoff-browser"
        | "slides-recovery-off-browser"
        | "slides-segmented-browser"
        | "slides-shift-select-browser"
        | "slides-table-radius-browser"
        | "slides-components-browser"
        | "slides-layer-groups-browser"
        | "slides-booleans-browser"
        | "slides-bullet-indent-browser"
        | "slides-typed-list-browser"
        | "slides-paint-browser"
        | "slides-pick-layer-browser"
        | "slides-topbar-stable-browser"
        | "type-find-browser" => &["CHROME_PATH", "PLAYWRIGHT_MODULE"],
        "draw-rust-routing-browser" => &["CHROME_PATH", "DRAW_SHELL", "PLAYWRIGHT_MODULE"],
        "mail-rust-search-browser" => &["CHROME_PATH", "MAIL_SHELL", "PLAYWRIGHT_MODULE"],
        "slides-empty-fold-browser"
        | "slides-figma-paint-browser"
        | "slides-handles-browser"
        | "slides-help-sheet-browser"
        | "slides-hover-steady-browser"
        | "slides-steady-chrome-browser"
        | "slides-ux-canvas-browser"
        | "slides-ux-craft-browser"
        | "slides-ux-inspector-browser"
        | "slides-ux-morph-browser" => &["CHROME_PATH", "PLAYWRIGHT_MODULE", "SHELL_HTML"],
        "type-boot-browser" => &["CHROME_PATH", "PLAYWRIGHT_MODULE", "TYPE_SHELL"],
        "webauthn" => &["WEBAUTHN_FIXTURE"],
        "devices" => &["DEVICE_FIXTURE"],
        "roster" => &["ROSTER_FIXTURE"],
        "spaces-model" | "spaces-calc" => &["TZ"],
        "sync-spaces" => &["SEEDS", "STEPS", "ACTORS", "STRICT"],
        _ => &[],
    }
}
pub(super) fn observed_helper(rig: &Rig) -> Option<crate::script_tests::ObservedHelper> {
    match rig.name {
        "slides-autolink" | "slides-backslash" | "slides-paste-spaces" => {
            Some(crate::script_tests::ObservedHelper::Ok)
        }
        _ => None,
    }
}
pub(super) fn declared_missing(rig: &Rig) -> &'static [&'static str] {
    // The original rig explicitly tries this historical optional module and
    // catches ENOENT. No wildcard or unknown path can become a missing input.
    match rig.name {
        "slides-reveal-ui" => &["slides/src/print.ts"],
        "slides-aspect-lock" => &["slides/src/compact-assets.ts"],
        "export-secrets" => &["dash/src/editor.ts"],
        _ => &[],
    }
}
pub(super) fn optional_reads(rig: &Rig) -> &'static [&'static str] {
    match rig.name {
        "relay-protocol" => &["slides/src/sync/online.ts"],
        _ => &[],
    }
}
/// Whether the rig rides the reviewed const-arrow observer profile.
#[cfg(test)]
pub(super) fn observed_profile(rig: &Rig) -> bool {
    super::migration18_observer::observed_profile(rig.name)
}
/// Whether the rig carries the reviewed relative-path alias.
#[cfg(test)]
pub(super) fn relative_alias(rig: &Rig) -> bool {
    super::migration14_paths::relative_alias(rig)
}
pub(super) fn directory_rules(rig: &Rig) -> &'static [super::directories::Rule] {
    use super::directories::Rule;
    match rig.name {
        "dash-stopsharing" | "dash-theme" => &[Rule {
            path: "dash/src",
            recursive: false,
            extensions: &["css"],
        }],
        // The original rig lists the panel sources and reads each one.
        "dash-panelrhythm" => &[Rule {
            path: "dash/src",
            recursive: false,
            extensions: &["ts", "css"],
        }],
        "slides-sync-notice" => &[Rule {
            path: "slides/src/i18n",
            recursive: false,
            extensions: &["ts"],
        }],
        // The original rig lists the catalogues and the packs and reads each
        // one for the word it checks the inspector against.
        "slides-inspector-look-browser" => &[
            Rule {
                path: "slides/src/i18n",
                recursive: false,
                extensions: &["ts"],
            },
            Rule {
                path: "slides/src/i18n/packs",
                recursive: false,
                extensions: &["*"],
            },
        ],
        // The original rig lists mail/src (non-recursively) and reads every
        // top-level .ts file it lists.
        "mail-grants" => &[Rule {
            path: "mail/src",
            recursive: false,
            extensions: &["ts"],
        }],
        "slides-layers" => &[Rule {
            path: "slides/src/editor/inspector",
            recursive: false,
            extensions: &["*"],
        }],
        "type-i18n" => &[Rule {
            path: "type/src",
            recursive: true,
            extensions: &["ts"],
        }],
        "type-chrome" => &[Rule {
            path: "type/src",
            recursive: false,
            extensions: &["ts"],
        }],
        "spaces-model" => &[Rule {
            path: "spaces/src",
            recursive: true,
            extensions: &["ts", "css"],
        }],
        "slides-schema" => &[
            Rule {
                path: "scripts/fixtures/compact-decks",
                recursive: false,
                extensions: &["json"],
            },
            Rule {
                path: "slides/src",
                recursive: true,
                extensions: &["ts", "css", "html"],
            },
            Rule {
                path: "kernel/src",
                recursive: true,
                extensions: &["ts", "css", "html"],
            },
        ],
        "webext-i18n" => &[
            Rule {
                path: "home/webext/_locales",
                recursive: true,
                extensions: &["json"],
            },
            Rule {
                path: "home/webext/src",
                recursive: false,
                extensions: &["js", "html"],
            },
        ],
        "slides-compact" => &[Rule {
            path: "scripts/fixtures/compact-decks",
            recursive: false,
            extensions: &["json"],
        }],
        "slides-agent-decks" => &[Rule {
            path: "scripts/fixtures/agent-decks",
            recursive: false,
            extensions: &["json"],
        }],
        // The directory rig lists the worker's source directory and reads
        // every file it lists.
        "directory" => &[Rule {
            path: "server/directory/src",
            recursive: false,
            extensions: &["*"],
        }],
        // Both rigs list the app's top-level `.ts` sources and read each one
        // whose text they check.
        "spaces-copytiers" => &[Rule {
            path: "spaces/src",
            recursive: false,
            extensions: &["ts"],
        }],
        "type-share" => &[Rule {
            path: "type/src",
            recursive: false,
            extensions: &["ts"],
        }],
        _ => &[],
    }
}
pub(super) fn cwd_context(rig: &Rig) -> bool {
    matches!(
        rig.name,
        "slides-crop"
            | "slides-code-font"
            | "slides-restore-gate"
            | "spaces-history"
            | "spaces-restore-gate"
            | "spaces-restore"
            | "slides-agent-decks"
            | "slides-connectors"
            | "slides-schema"
            | "spaces-copytiers"
            | "spaces-invite"
    )
}
pub(super) fn cwd_required(rig: &Rig) -> bool {
    cwd_context(rig) && rig.name != "slides-connectors"
}
const CSS: &[&str] = &["slides/src/styles.css"];
pub(super) const RIGS: &[Rig] = &[
    Rig {
        name: "slides-accent-contrast",
        extension: "ts",
        pin: "fcd188b0f75ee5ed77e127b1416f9e909f0d89d925a975bbe8f37d0fe18417ea",
        terminal: true,
        minimum: 44,
        reads: CSS,
        modules: &[],
    },
    Rig {
        name: "slides-edit-listeners",
        extension: "ts",
        pin: "17f99272a347aa2ad90aaf92d7fa77b88dfadbf2bfb8463d2855a053f8827b50",
        terminal: true,
        minimum: 8,
        reads: &["slides/src/editor/canvas.ts"],
        modules: &[],
    },
    Rig {
        name: "slides-pt-br",
        extension: "mjs",
        pin: "a9e52e9a896754bd5baa4dfb7e3b8936b7d99734ee687c27a958878895d9445b",
        terminal: true,
        minimum: 29,
        reads: &[
            "slides/src/i18n/pt.ts",
            "slides/src/editor/editor.ts",
            "slides/src/editor/inspector/text.ts",
            "slides/src/i18n/ja.ts",
            "slides/src/i18n/zh-Hans.ts",
            "slides/src/i18n/zh-Hant.ts",
            "slides/src/i18n/es.ts",
            "slides/src/i18n/fr.ts",
            "slides/src/i18n/de.ts",
            "slides/src/i18n/it.ts",
        ],
        modules: &[],
    },
    Rig {
        name: "slides-theme",
        extension: "mjs",
        pin: "9ad5cf222697db4199486807bc8f1475b0d7214c97e5768947bec31d978a3ff2",
        terminal: false,
        minimum: 10,
        reads: &["slides/src/styles.css", "slides/src/main.ts"],
        modules: &[],
    },
    Rig {
        name: "type-theme",
        extension: "mjs",
        pin: "3675b08064a4a7b7325f4e8066c016cfd145849565d55152992423a4a0e2a370",
        terminal: false,
        minimum: 8,
        reads: &["type/src/styles.css"],
        modules: &[],
    },
    Rig {
        name: "slides-inspector-math",
        extension: "ts",
        pin: "127234def0fbbf59a93123019964e305fd9ad3566ffaded7378e6e3891e2fdc7",
        terminal: true,
        minimum: 53,
        reads: &["slides/src/editor/inspector/numexpr.ts"],
        modules: &[(
            "slides/src/editor/inspector/numexpr.ts",
            "61232390f1113e0eaaf31c4f29ee15222391dfa23c2c063fc94f9c590b2570a6",
        )],
    },
    Rig {
        name: "slides-math-href",
        extension: "ts",
        pin: "c0a7900d09d3d96df48608b0eee2f91fa1ffe38663de165fd5cef609c417fd0a",
        terminal: true,
        minimum: 12,
        reads: &["slides/src/render.ts", "slides/src/maths/delimiters.ts"],
        modules: &[
            (
                "slides/src/maths/delimiters.ts",
                "c54c56dae953188b8e82238f99fe362b5e667f91d840229d06e0cfbf4a65b451",
            ),
            (
                "slides/src/maths/mathml.ts",
                "94a0de1eaa246d581ade5a1c5ca77a6c278ad0ee8f5d517e131bc09ef0be63da",
            ),
            (
                "slides/src/maths/symbols.ts",
                "1ec1f2a8c58697c806775588025bb724540a63a0383340833687d7b8799cfd02",
            ),
        ],
    },
    Rig {
        name: "code-palette",
        extension: "ts",
        pin: "8023592297bba2278df4db4874b9d159fbc788bc2e3c5dc70f159276102de461",
        terminal: true,
        minimum: 19,
        reads: &[
            "slides/src/model.ts",
            "slides/src/starterdeck.ts",
            "slides/src/editor/inspector/color.ts",
            "slides/src/editor/inspector/slide.ts",
            "slides/src/code.ts",
            "slides/src/editor/tokenspane.ts",
            "slides/src/editor/inspector/tokenpicker.ts",
        ],
        modules: &[
            (
                "slides/src/code.ts",
                "e3b416aabb519d8d422b6474bd14a4d7e36131d285a61b15ff716ab2ccc91bfb",
            ),
            (
                "slides/src/diff.ts",
                "f5997eacc292e15c276fa50b29a0667ec527fc1418744dc36ba94bd450f724b2",
            ),
            (
                "kernel/src/tokenize.ts",
                "c9492366e8378aff98f29948c3982b435d7fe94909a35e488f3f2e0b4b9b9ab2",
            ),
            (
                "slides/src/palette.ts",
                "8ffb3f1d58a6efe100c261696e39ab3b3b379daa2cd52be88059d58d76976dbb",
            ),
        ],
    },
    Rig {
        name: "slides-fields",
        extension: "ts",
        pin: "e10f7ccce0182e0cee4377686d17c6ac04294dbba25e48a18c104d3194fcd536",
        terminal: true,
        minimum: 43,
        reads: &[
            "slides/src/render.ts",
            "slides/src/editor/inspector/text.ts",
        ],
        modules: &[(
            "slides/src/datefmt.ts",
            "992d7bbf61efe70f1998623866b3c3a3f6a6b1cd85b37a637bc82edb4b72fe28",
        )],
    },
    Rig {
        name: "release-apps",
        extension: "mjs",
        pin: "a443b2454e1c6e8b25bec720691e5f78ddf5edffeb16adcdaa807b55120601d4",
        terminal: false,
        minimum: 50,
        reads: &[
            "slides/package.json",
            "spaces/package.json",
            "dash/package.json",
            "slides/src/main.ts",
            "spaces/src/main.ts",
            "dash/src/main.ts",
            "CHANGELOG.md",
            "spaces/CHANGELOG.md",
            "dash/CHANGELOG.md",
            "docs/agents.md",
            "docs/spaces-agents.md",
        ],
        modules: &[
            (
                "scripts/apps.mjs",
                "9b9463db5460482f2a8b3458b4694d3d1ab0c1d36846f037b6587e7d551bce52",
            ),
            (
                "scripts/lib/app-artifacts.mjs",
                "6fcd0c9eb53fff562317ade7bc070b3c299b8b95c7f98bcec2bd871ea136e578",
            ),
        ],
    },
    Rig {
        name: "slides-bullets",
        extension: "ts",
        pin: "5f7a2adff9cc86b5bcd3baedccfade0e1adad9fd9ec2a7ffc2d51e46cded49ec",
        terminal: true,
        minimum: 29,
        reads: &["slides/src/editor/canvas.ts", "slides/src/editor/paste.ts"],
        modules: &[(
            "slides/src/editor/bullets.ts",
            "473d85b2ffe7471196d08904b87ec951bea580a12b05b2830d75be6741d3c2f0",
        )],
    },
    Rig {
        name: "slides-assets",
        extension: "ts",
        pin: "b66b2026b7603a3ceee1c46e6c977fe50c764a54fbf95ad18c3e01a81520bca1",
        terminal: false,
        minimum: 31,
        reads: &["slides/src/save.ts"],
        modules: &[(
            "slides/src/assets.ts",
            "aaa0a9dc106249778bbb8461a349d2261a189484e178664000354ea6514a5e77",
        )],
    },
    Rig {
        name: "slides-pagination",
        extension: "ts",
        pin: "e46d47848750762d2d80b6d052a31f46a617d98c5bb54d2eb035fd9b384acc7b",
        terminal: true,
        minimum: 21,
        reads: &[
            "slides/src/render.ts",
            "slides/src/present.ts",
            "slides/src/editor/editor.ts",
            "slides/src/editor/inspector/animate.ts",
            "slides/src/untrusted.ts",
            "slides/src/modelkeys.generated.ts",
        ],
        modules: &[(
            "slides/src/model.ts",
            "00986ecabeb3e6b7b4308e5dc60518a4ff615125df16ee07e046a65a384588a9",
        )],
    },
    Rig {
        name: "slides-reveal-ui",
        extension: "ts",
        pin: "880cf23484679b22b9d6712355134cd2d2829bc43b8ee8f90a8cdc54ea03d354",
        terminal: true,
        minimum: 33,
        reads: &[
            "slides/src/render.ts",
            "slides/src/present.ts",
            "slides/src/preview.ts",
            "slides/src/editor/canvas.ts",
            "slides/src/editor/stepbadges.ts",
            "slides/src/editor/editor.ts",
            "slides/src/editor/panels.ts",
            "slides/src/editor/inspector/animate.ts",
        ],
        modules: &[
            (
                "slides/src/editor/reveal.ts",
                "730cbc752a381e0471796e4610e8c5f421e5b3d85083713a052be776e49d1a7e",
            ),
            (
                "slides/src/steps.ts",
                "66672d673df54d64b78669aed625e09c3f76767ed08c8393ade12a6dd9d5d50b",
            ),
        ],
    },
    Rig {
        name: "slides-shrink",
        extension: "ts",
        pin: "23db9b8d3970097cb8cee6c587ef818dfdda3520f34c48743c27efb35bf2f492",
        terminal: true,
        minimum: 34,
        reads: &[
            "slides/src/editor/editor.ts",
            "slides/src/editor/inspector/media.ts",
            "slides/src/editor/shrink.ts",
            "slides/src/model.ts",
        ],
        modules: &[
            (
                "slides/src/editor/shrink.ts",
                "f85a6b3fb9b5ae3b08715073cf256cd47bea27511a278bd51587605bc3dca2ce",
            ),
            (
                "kernel/src/storage.ts",
                "a9032f01240ee24ca2ba968d8373def1dfe30978cd76e5f57c1f0f7de50a0a77",
            ),
        ],
    },
    Rig {
        name: "slides-steps",
        extension: "ts",
        pin: "99ef189ec780a201ec248e768a6821d7bbab75edc2312f45bfac9c842169d317",
        terminal: true,
        minimum: 30,
        reads: &[
            "slides/src/present.ts",
            "slides/src/styles.css",
            "slides/src/untrusted.ts",
        ],
        modules: &[(
            "slides/src/steps.ts",
            "66672d673df54d64b78669aed625e09c3f76767ed08c8393ade12a6dd9d5d50b",
        )],
    },
    Rig {
        name: "slides-compress-deck",
        extension: "ts",
        pin: "b3df04e500587ce5387597ac96c9835db1598e2a474ee47248eb66ab7877684c",
        terminal: true,
        minimum: 21,
        reads: &[
            "slides/src/editor/editor.ts",
            "slides/src/editor/compressdeck.ts",
            "slides/src/editor/shrink.ts",
        ],
        modules: &[
            (
                "slides/src/editor/compressdeck.ts",
                "caaddd3aa9a65a3c347a623003171a33b4e5ea9c6bc26f407049701a9bf32d4e",
            ),
            (
                "slides/src/editor/shrink.ts",
                "f85a6b3fb9b5ae3b08715073cf256cd47bea27511a278bd51587605bc3dca2ce",
            ),
            (
                "kernel/src/storage.ts",
                "a9032f01240ee24ca2ba968d8373def1dfe30978cd76e5f57c1f0f7de50a0a77",
            ),
            (
                "kernel/src/sync/blobs.ts",
                "814f041dda20ac386f3f8b5973c8502dd835f2ec4c5e5535c7744317a8b7a41b",
            ),
            (
                "kernel/src/net.ts",
                "7bd2d3121623730f4d2d2284757f365db637219df1d61a41b8fb53e09bb0b22a",
            ),
        ],
    },
    Rig {
        name: "dash-select",
        extension: "ts",
        pin: "fd5c55c9428b0567a5bc02e10a825c9b1837319d0a08b89a1111c113082d84dc",
        terminal: false,
        minimum: 220,
        reads: &[
            "dash/src/help.ts",
            "dash/src/grid.ts",
            "dash/src/styles.css",
        ],
        modules: &[(
            "dash/src/select.ts",
            "2e59293628317a97c1ed13619f1d5ba92699485a87753de803b6f45e4248056d",
        )],
    },
    Rig {
        name: "type-inline",
        extension: "ts",
        pin: "7247a703a2e7a83dbb4d6c4a72e7e52b6a0f81ee6f623f14edc84d6b5e60c919",
        terminal: false,
        minimum: 52,
        reads: &["type/src/inline.ts"],
        modules: &[(
            "type/src/inline.ts",
            "ddf86ebbee34b430304af4ad2e2335d713f56749e8f5ef42d156f6433d8652e6",
        )],
    },
    Rig {
        name: "ui-panel",
        extension: "ts",
        pin: "2a1564417f61163c54a2e7b22569e2aba0d6e883fa8c3c7882e5f9e5e65ac477",
        terminal: true,
        minimum: 86,
        reads: &[
            "kernel/src/ui/panel.css",
            "slides/src/styles.css",
            "spaces/src/styles.css",
            "dash/src/styles.css",
            "type/src/styles.css",
        ],
        modules: &[
            (
                "scripts/lib/ui-theme-guard.ts",
                "cd44ff7eaf3e6ded6a84e940323905695b876c453d641985b2c6621d4ec2f5ca",
            ),
            (
                "kernel/src/ui/panel.ts",
                "f671926233f5cccc58b48bb81e3357b8cbe47b5278038b386f95db1b3b8a3ec5",
            ),
        ],
    },
];
