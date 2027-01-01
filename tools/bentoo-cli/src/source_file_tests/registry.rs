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
#[path = "migration46.rs"]
mod migration46;
#[path = "migration47.rs"]
mod migration47;
#[path = "migration48.rs"]
mod migration48;
#[path = "migration49.rs"]
mod migration49;
#[path = "migration50.rs"]
mod migration50;
#[path = "migration51.rs"]
mod migration51;
#[path = "migration52.rs"]
mod migration52;
#[path = "migration53.rs"]
mod migration53;
#[path = "migration54.rs"]
mod migration54;
#[path = "migration55.rs"]
mod migration55;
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
#[path = "migration62.rs"]
mod migration62;
#[cfg(test)]
#[path = "migration62_tests.rs"]
mod migration62_tests;
#[path = "migration63.rs"]
mod migration63;
#[cfg(test)]
#[path = "migration63_tests.rs"]
mod migration63_tests;
#[path = "migration64.rs"]
mod migration64;
#[cfg(test)]
#[path = "migration64_tests.rs"]
mod migration64_tests;
#[path = "migration65.rs"]
mod migration65;
#[cfg(test)]
#[path = "migration65_tests.rs"]
mod migration65_tests;
#[path = "migration66.rs"]
mod migration66;
#[cfg(test)]
#[path = "migration66_tests.rs"]
mod migration66_tests;
#[path = "migration67.rs"]
mod migration67;
#[cfg(test)]
#[path = "migration67_tests.rs"]
mod migration67_tests;
#[path = "migration69.rs"]
mod migration69;
#[cfg(test)]
#[path = "migration69_tests.rs"]
mod migration69_tests;
#[path = "migration70.rs"]
mod migration70;
#[cfg(test)]
#[path = "migration70_tests.rs"]
mod migration70_tests;
#[path = "migration71.rs"]
mod migration71;
#[cfg(test)]
#[path = "migration71_tests.rs"]
mod migration71_tests;
#[path = "migration72.rs"]
mod migration72;
#[cfg(test)]
#[path = "migration72_tests.rs"]
mod migration72_tests;
#[path = "migration73.rs"]
mod migration73;
#[cfg(test)]
#[path = "migration73_tests.rs"]
mod migration73_tests;
#[path = "migration74.rs"]
mod migration74;
#[cfg(test)]
#[path = "migration74_tests.rs"]
mod migration74_tests;
#[path = "migration75.rs"]
mod migration75;
#[cfg(test)]
#[path = "migration75_tests.rs"]
mod migration75_tests;
#[path = "migration76.rs"]
mod migration76;
#[cfg(test)]
#[path = "migration76_tests.rs"]
mod migration76_tests;
#[path = "migration77.rs"]
mod migration77;
#[cfg(test)]
#[path = "migration77_tests.rs"]
mod migration77_tests;
#[path = "migration78.rs"]
mod migration78;
#[cfg(test)]
#[path = "migration78_tests.rs"]
mod migration78_tests;
#[path = "migration79.rs"]
mod migration79;
#[cfg(test)]
#[path = "migration79_tests.rs"]
mod migration79_tests;
#[path = "migration80.rs"]
mod migration80;
#[cfg(test)]
#[path = "migration80_tests.rs"]
mod migration80_tests;
#[path = "migration81.rs"]
mod migration81;
#[cfg(test)]
#[path = "migration81_tests.rs"]
mod migration81_tests;
#[path = "migration82.rs"]
mod migration82;
#[cfg(test)]
#[path = "migration82_tests.rs"]
mod migration82_tests;
#[path = "migration83.rs"]
mod migration83;
#[cfg(test)]
#[path = "migration83_tests.rs"]
mod migration83_tests;
#[path = "migration84.rs"]
mod migration84;
#[cfg(test)]
#[path = "migration84_tests.rs"]
mod migration84_tests;
#[path = "migration85.rs"]
mod migration85;
#[cfg(test)]
#[path = "migration85_tests.rs"]
mod migration85_tests;
#[path = "migration86.rs"]
mod migration86;
#[cfg(test)]
#[path = "migration86_tests.rs"]
mod migration86_tests;
#[path = "migration87.rs"]
mod migration87;
#[cfg(test)]
#[path = "migration87_tests.rs"]
mod migration87_tests;
#[path = "migration88.rs"]
mod migration88;
#[cfg(test)]
#[path = "migration88_tests.rs"]
mod migration88_tests;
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
        .chain(migration62::MIGRATION62.iter())
        .chain(migration63::MIGRATION63.iter())
        .chain(migration64::MIGRATION64.iter())
        .chain(migration65::MIGRATION65.iter())
        .chain(migration66::MIGRATION66.iter())
        .chain(migration67::MIGRATION67.iter())
        .chain(migration69::MIGRATION69.iter())
        .chain(migration70::MIGRATION70.iter())
        .chain(migration71::MIGRATION71.iter())
        .chain(migration72::MIGRATION72.iter())
        .chain(migration73::MIGRATION73.iter())
        .chain(migration74::MIGRATION74.iter())
        .chain(migration75::MIGRATION75.iter())
        .chain(migration76::MIGRATION76.iter())
        .chain(migration77::MIGRATION77.iter())
        .chain(migration78::MIGRATION78.iter())
        .chain(migration79::MIGRATION79.iter())
        .chain(migration80::MIGRATION80.iter())
        .chain(migration81::MIGRATION81.iter())
        .chain(migration82::MIGRATION82.iter())
        .chain(migration83::MIGRATION83.iter())
        .chain(migration84::MIGRATION84.iter())
        .chain(migration85::MIGRATION85.iter())
        .chain(migration86::MIGRATION86.iter())
        .chain(migration87::MIGRATION87.iter())
        .chain(migration88::MIGRATION88.iter())
}
/// Exact-pin acknowledgement of reviewed early `process.exit(0)` branches that
/// are guarded by CLI flags the reviewed run never supplies. The final exit
/// still has to match `final_exit_suffix` exactly.
pub(super) fn guarded_exit_branches(rig: &Rig) -> Option<(usize, &'static [&'static str])> {
    (rig.pin == "8c29f46520441a93c608071d5976f619a505a4e3d43cf392a4eddf37ad160a18").then_some((
        2,
        &[
            "if (process.argv.includes('--list')) {",
            "if (process.argv.includes('--update')) {",
        ],
    ))
}
pub(super) fn final_exit_suffix(rig: &Rig) -> &'static str {
    match rig.name {
        "relay-auth" => "finish('test-relay-auth')",
        "relay-broadcast" => "finish('test-relay-broadcast')",
        "relay-blob-errors" => "finish('relay blob errors')",
        "anim-elements" | "anim-inline" | "doc-layout" | "tokenize" | "codediff" => {
            "process.exit(FAILS.length ? 1 : 0)"
        }
        "type-micro"
        | "draw-spatial"
        | "sync-inbound-docfields"
        | "sync-keyproof"
        | "sync-session"
        | "sync-show"
        | "sync-snapshot-collab"
        | "type-compare" => "process.exit(failures ? 1 : 0);",
        "identity" => "process.exit(failures ? 1 : 0)",
        "home-inspector" => "process.exit(fail ? 1 : 0)",
        "disk-change" => "process.exit(failed ? 1 : 0)",
        "dash-xlsx-drawings"
        | "dash-xlsx-style-overlay"
        | "dash-excel-functions"
        | "dash-xlsx-roundtrip"
        | "dash-xlsx-canvas"
        | "type-docx-import-fixtures" => "if (failures) process.exitCode = 1",
        "spaces-mentions" => "process.exit(failed ? 1 : 0)",
        "dash-recovery" => "process.exit(failures ? 1 : 0)",
        "directory" => "process.exit(fails)",
        "type-track" | "type-embed" => "if (bad) process.exit(1);",
        "type-live" => "if (bad) process.exit(1)",
        "dash-canvas" => "process.exit(1)\n}",
        "dash-story" => "if (failures || survived) process.exit(1)\nconsole.log('data story: ok')",
        "type-store" | "sync-type" | "draw-svg" => "if (failures) process.exit(1);",
        "type-image" | "type-print" | "type-blocks" | "type-toc" | "type-layout" | "type-cite"
        | "type-model" | "type-find" | "type-comments" | "type-xref" | "type-math"
        | "type-styles" | "mail-invite" | "type-redline" | "type-link" | "draw-model"
        | "draw-store" | "mail-callayout" | "mail-ical" | "mail-mime" | "mail-model"
        | "mail-thread" | "mail-grants" => "if (failures) process.exit(1);",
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
        | "dash-viz3d"
        | "convert/media"
        | "slides-font-weight"
        | "blobs"
        | "return-gate"
        | "dash-share"
        | "dash-save-revisions"
        | "dash-surfaces"
        | "clipboard"
        | "validate"
        | "spaces-undo"
        | "spaces-gantt"
        | "spaces-journal"
        | "spaces-md-strict"
        | "spaces-trail"
        | "dash-canvassync"
        | "docstore-port"
        | "identityport"
        | "dash-about"
        | "dash-cellprops"
        | "dash-chart"
        | "dash-comments"
        | "dash-filter"
        | "dash-functions"
        | "dash-panels"
        | "dash-pivot"
        | "dash-pivotfields"
        | "dash-print"
        | "dash-sql"
        | "dash-tabs"
        | "autosave" => "if (failures) process.exit(1)",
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
        "slides-starterdeck" => Some(NamedSourceCounters::StarterDeck),
        "slides-people-tiers" => Some(NamedSourceCounters::PeopleTiers),
        "disk-change" => Some(NamedSourceCounters::DiskChange),
        "dash-xlsx-independent" => Some(NamedSourceCounters::DashXlsxIndependent),
        "form-rust-runtime" => Some(NamedSourceCounters::FormRustRuntime),
        "dash-session-replace" => Some(NamedSourceCounters::DashSessionReplace),
        "dash-xlsx-package" => Some(NamedSourceCounters::DashXlsxPackage),
        "dash-xlsx-metadata" => Some(NamedSourceCounters::DashXlsxMetadata),
        "type-rust-math" => Some(NamedSourceCounters::TypeRustMath),
        "type-rust-pagination" => Some(NamedSourceCounters::TypeRustPagination),
        "spaces-save-revisions" => Some(NamedSourceCounters::SpacesSaveRevisions),
        "dash-rust-pivot" => Some(NamedSourceCounters::DashRustPivot),
        "rust-apps" => Some(NamedSourceCounters::RustApps),
        "doc-index" => Some(NamedSourceCounters::DocIndex),
        "i18n-coverage" => Some(NamedSourceCounters::I18nCoverage),
        "spaces-rust-runtime" => Some(NamedSourceCounters::SpacesRustRuntime),
        "talk-rust-text" => Some(NamedSourceCounters::TalkRustText),
        "draw-rust-routing" => Some(NamedSourceCounters::DrawRustRouting),
        "spaces-rust-calc" => Some(NamedSourceCounters::SpacesRustCalc),
        "mail-rust-search" => Some(NamedSourceCounters::MailRustSearch),
        _ => None,
    }
}
/// Reviewed rigs whose own counters are not named `checks`/`failures`.
pub(super) fn counter_names(rig: &Rig) -> Option<(&'static str, &'static str)> {
    match rig.name {
        "type-fields" | "type-move" | "type-track" | "type-embed" | "type-live" | "type-font" => {
            Some(("checks", "bad"))
        }
        "directory" => Some(("passes", "fails")),
        "home-inspector" => Some(("pass", "fail")),
        _ => None,
    }
}
pub(super) fn counter_contract(rig: &Rig) -> &'static str {
    match rig.name {
        "type-fields" | "type-move" | "type-track" | "type-embed" | "type-live" | "type-font" => {
            "checks/bad"
        }
        "directory" => "passes/fails",
        "home-inspector" => "pass/fail",
        "relay-auth" | "relay-broadcast" | "relay-blob-errors" => "observed exported ok/tally",
        "doc-layout" => "observed ok/FAILS.length",
        "dash-xlsx-independent" | "spaces-save-revisions" | "dash-rust-pivot" | "rust-apps" => {
            "observed node assertions"
        }
        "form-rust-runtime"
        | "dash-session-replace"
        | "spaces-rust-runtime"
        | "talk-rust-text"
        | "draw-rust-routing"
        | "spaces-rust-calc"
        | "mail-rust-search"
        => {
            "observed checks and node assertions"
        }
        "dash-xlsx-package" | "dash-xlsx-metadata" | "type-rust-math" | "type-rust-pagination" => {
            "observed checks"
        }
        "anim-elements" | "anim-inline" | "tokenize" | "codediff" => "observed check/FAILS.length",
        "locale-resolve" => "observed ok/failed",
        "bentoo-brand" | "rust-runtime" => "nodeAssertions",
        "type-chrome" => "checks/bad",
        "spaces-mentions" => "ran/failed",
        "slides-starterdeck" => "observed 18 ok call sites / failures",
        "slides-people-tiers" => "observed rows and mutants over failures",
        "disk-change" => "observed suite tallies and mutants over failed",
        "doc-index" => "observed 89 checks / failed",
        "i18n-coverage" => "observed locale/pack coverage gates over failed",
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
        "sync-type" => Some(serde_json::json!({
            "kind":"reviewed-entry-reexport-stripped",
            "removed_exports":1,
            "removed_statement":"export { TYPE_SHAPE };",
            "detail":"Only the entry's external re-export is stripped from the reviewed execution copy; imports, assertions and the pinned original file are unchanged"
        })),
        "type-embed" => Some(serde_json::json!({
            "kind":"reviewed-branding-expectation",
            "changed_expectations":1,
            "retained_checks":40,
            "detail":"'Bento Slides' -> 'bentoo/slides' in the fallback-caption expectation; the pinned original file and every other assertion are unchanged"
        })),
        "doc-index" => Some(serde_json::json!({
            "kind":"reviewed-final-exit-shape",
            "original":"process.exit(failed ? 1 : 0)",
            "adapted":"if (failed) process.exit(1)",
            "retained_checks":89,
            "detail":"Only the unconditional success exit is adapted to the pure worker's non-terminal completion protocol; failure still exits 1 and every assertion is unchanged"
        })),
        "docstore-port" => Some(serde_json::json!({
            "kind":"reviewed-entry-static-imports-and-exit",
            "original_sha256":"49d7830a2794dd1885c44100eaa453f5e931aa91789ff20380800cc1a3cc2ab3",
            "adapted_sha256":"b81049e165995dd1eceaf713d682ebdae4bc2515ce6658ceec6beaaba4b92311",
            "replaced_statements":4,
            "ambient_key":"BENTO_KERNEL_SRC",
            "original_exit":"process.exit(failures ? 1 : 0)",
            "adapted_exit":"if (failures) process.exit(1)",
            "detail":"Only the entry's env-selected computed dynamic imports become static relative imports to the same pinned modules, and the unconditional success exit becomes the pure worker's non-terminal completion protocol; the original file stays hash-pinned and every assertion is unchanged"
        })),
        "identityport" => Some(serde_json::json!({
            "kind":"reviewed-entry-static-imports-and-exit",
            "original_sha256":"60eb222770ab04bf322676c2833423727cb28d22d7414a1b0d944c423e527860",
            "adapted_sha256":"2194f91c75eddefeb138a74a0fc7f0cbfcafa7696e3a5e185827482d245a8179",
            "replaced_statements":6,
            "ambient_key":"BENTO_KERNEL_SRC",
            "original_exit":"process.exit(failures ? 1 : 0)",
            "adapted_exit":"if (failures) process.exit(1)",
            "detail":"Only the entry's env-selected computed dynamic imports become static relative imports to the same pinned modules, and the unconditional success exit becomes the pure worker's non-terminal completion protocol; the original file stays hash-pinned and every assertion is unchanged"
        })),
        "type-docx-import-fixtures" => Some(serde_json::json!({
            "kind":"reviewed-entry-static-imports",
            "original_sha256":"f0c5cf9aa8623e01617de8c88dd41778c0f4eaa26ac30d6eb8a03b540f25df90",
            "adapted_sha256":"fce5a57598c6a9dd062f9cf6a197b238d8e39d9ace1efb866f594af5513d4abf",
            "replaced_statements":7,
            "ambient_key":"DOCX_FIXTURE_SOURCE_ROOT",
            "removed_idle_imports":2,
            "detail":"Only the entry's env-selected computed dynamic imports become static relative imports to the same pinned modules and the two imports used solely by the refused env branch are removed; the original file stays hash-pinned and every assertion is unchanged"
        })),
        "type-i18n" => Some(serde_json::json!({
            "kind":"reviewed-catalog-literal-bridge",
            "original_sha256":"0d70e1a4c5492968953e855f0155c4feacdea9ef493077fcf00550f72cc7918d",
            "adapted_sha256":"1436a0bcc3742ed7c408bd6863848ac621aa8f5b280b7b76bd6b0bfc52037956",
            "replaced_statements":2,
            "detail":"Only the dynamic Function evaluation of each generated catalog object literal is replaced by the reviewed parsed snapshot catalog from capabilities/i18n-catalogs.mjs; the source sweep, per-locale reads and every assertion are unchanged"
        })),
        "offline" if offline_stat_missing(rig) => Some(serde_json::json!({
            "kind":"reviewed-policy-regex-and-fetch-stub-binding",
            "original_sha256":"096e613d409e66893322b2b91eab82fc43cbd1886511f1c879f4a65d6e5b2d33",
            "adapted_sha256":"34cc0f03cff92cdf262e5c03320cafb630fa6420a4b0ae4025428ca1e91f9b84",
            "replaced_statements":2,
            "retained_checks":32,
            "detail":"form/src/box.ts receives its fetch through the injected Net interface from kernel/src/net.ts, so the `.fetch(` primitive pattern is narrowed to global-object receivers; the rig's fetch stub is bound to globalThis.__bentooFetchStub and esbuild defines the bare fetch identifier in kernel/src/net.ts to that writable binding, avoiding the worker's non-configurable fetch property. No assertion is changed"
        })),
        "type-font" if type_font_jsdom(rig) => Some(serde_json::json!({
            "kind":"reviewed-optional-jsdom-branch-removed",
            "original_sha256":"62bb9c5c16aed49cdcb143ffa92742e6a0553b872955526d4c6145106b497302",
            "adapted_sha256":"bc5a7e6979361c0ae9c237cb1175e4f319f3b6048b71aa07d49f13bdeda3a953",
            "removed_checks":0,
            "retained_checks":39,
            "detail":"Only the optional jsdom DOM round-trip block is removed from the reviewed execution copy; in Node without jsdom the original prints a skipped line and runs 39/39 checks. The browser DOM round-trip is covered by test-type-boot-browser; every other assertion is unchanged"
        })),
        "slides-links" if slides_links_probe(rig) => Some(serde_json::json!({
            "kind":"reviewed-node-probe-replaced-by-direct-module-call",
            "original_sha256":"f105aa813b50552c11d7e40e1c8995049c5088661edca3e66c8877a560056751",
            "adapted_sha256":"cb6fe4069bae1fab1692d5a9f1788cf806c4798998643f6e6208e33273ac87a8",
            "replaced_statements":2,
            "retained_checks":33,
            "detail":"Only the behavioural gate probe's temp-dir write, esbuild bundle and Node execution are replaced by calling the same pinned slides/src/untrusted.ts sanitizeElement directly with the identical element table; the three probe assertions and every other check are unchanged"
        })),
        "css-balance" if css_balance(rig) => Some(serde_json::json!({
            "kind":"reviewed-git-listing-and-root-injection",
            "original_sha256":"740b322ab74a1530c86b1be64cf26adb6166603c00c2af321b170af4054bf1da",
            "adapted_sha256":"ffd9e366fad811c74678d3978b659fb79e5031936659ca22a8ce3453c680658f",
            "replaced_statements":6,
            "retained_checks":52,
            "detail":"Only the child_process import, the entry-URL root derivation and the `git ls-files *.css` spawn are replaced by the reviewed __bentooRoot and __bentooCssList injections, which the Rust driver derives with the same git listing and verifies against the audited snapshot reads; the entry's two exports are inlined and the unconditional success exit becomes the reviewed conditional failure exit. The balance checker and every assertion are unchanged"
        })),
        "spaces-rust-runtime" if spaces_rust_runtime(rig) => Some(serde_json::json!({
            "kind":"reviewed-unavailable-engine-subprobe-removed",
            "original_sha256":"973ea0b8dfb66895efeca88de157c7c8f0edd33c17230f5f81c77bd4fe040098",
            "adapted_sha256":"61baa04a705033d6d1592b122a4f23b91b7b45e0d7dee735cf960905dccd4590",
            "replaced_statements":2,
            "detail":"Only the child_process import and the tail subprocess that re-imports the pinned model with globalThis.WebAssembly deleted are removed; every differential comparison, cache and compatibility assertion is unchanged, and the reviewed compatibility fallback is the same lazy import this rig already exercises through buildIndexCompatibility"
        })),
        "talk-rust-text" if talk_rust_text(rig) => Some(serde_json::json!({
            "kind":"reviewed-unavailable-engine-subprobe-removed",
            "original_sha256":"d5356f9ae4470c74c800b3fb54b6cb027ba0298e16f03e13b4f72cdfad6d4a78",
            "adapted_sha256":"9d449104c3ba1aefa997c9257edf619b3172421bbf2fea935e3f648f29c360da",
            "replaced_statements":2,
            "detail":"Only the child_process import and the tail subprocess that re-imports the pinned talk modules with a throwing WebAssembly.Module proxy are removed; every differential comparison, raw-ABI budget and history assertion is unchanged, and the reviewed unavailable-engine fallback is the same refusal path the negative-depth and oversized-text refusals already exercise"
        })),
        "draw-rust-routing" if draw_rust_routing(rig) => Some(serde_json::json!({
            "kind":"reviewed-unavailable-engine-subprobe-removed",
            "original_sha256":"a65f98f0dec604d750f454c7d355065ac923447b14d3ccb5e1416dc119d7958f",
            "adapted_sha256":"8043436ba38bd0bb40121ad3dc81689b2fd7bc728175a329a6b55d64f4d6f66e",
            "replaced_statements":4,
            "detail":"Only the child_process import and the tail subprocess that re-imports the pinned router modules with WebAssembly deleted are removed, and the two reviewed Rust source reads take the audited fileURLToPath result instead of a URL object; every differential route, callback tape, Work, budget and raw-ABI assertion is unchanged, and the reviewed unavailable-engine fallback is the same complete JS route the oversized-input recovery already exercises through routeEdge"
        })),
        "spaces-rust-calc" if spaces_rust_calc(rig) => Some(serde_json::json!({
            "kind":"reviewed-subprocess-zone-matrix-removed",
            "original_sha256":"cc9a532765c5f57107f0c66a5677d57bb2e9da69b457594047b41c76d8db52cf",
            "adapted_sha256":"e480c36efb0e481f2dcd5d6cf26f2113e761661a7c3c754f4a85312247c1fc52",
            "replaced_statements":2,
            "detail":"Only the child_process/url imports and the tail block that re-runs this same entry in five child processes with other TZ values are removed; every evaluation, unit, date, format, context, budget and history assertion is unchanged in the worker's ambient zone, which the printed report still names through process.env.TZ"
        })),
        "mail-rust-search" if mail_rust_search(rig) => Some(serde_json::json!({
            "kind":"reviewed-unavailable-engine-subprobe-removed",
            "original_sha256":"1c40599e6dc9fd4cf2e160b7f768a19deb33dae1e67e2b367b476d2e48554590",
            "adapted_sha256":"e858850cf2391afa43799e09101c89e9354dc3f4ed01cb20ba5b328326daab31",
            "replaced_statements":2,
            "detail":"Only the child_process import and the tail subprocess that re-imports the pinned mail search modules with WebAssembly deleted are removed; every query, match, scope, callback tape, body, date, UTF16 and history assertion is unchanged, and the reviewed unavailable-engine fallback is the same complete JS path the oversized-query and large-body compatibility cases already exercise"
        })),
        "spaces-agent" if spaces_agent(rig) => Some(serde_json::json!({
            "kind":"reviewed-subprocess-timeout-probe-inlined",
            "original_sha256":"6d9b18c0c3b129001c4f9e0cc0380710c3fcbacbe89814ec02eafc2e98571dda",
            "adapted_sha256":"e1d80c179c3944ea24a30c16c0f81f7860eb3cd36693a4d9d397554fc4df1b11",
            "replaced_statements":4,
            "detail":"Only the page-cycle termination probe and two source reads are adapted: the four reviewed agent calls that ran in a child process with an 8 s timeout run in this worker with the same fixtures, and the main.ts/editor.ts reads take the audited fileURLToPath result instead of URL objects; every plan, tracker, field, read-only and wiring assertion is unchanged"
        })),
        "home-inspector" if home_inspector(rig) => Some(serde_json::json!({
            "kind":"reviewed-function-bridge",
            "original_sha256":"a21f02eecee8f070bc8215a396c6af438215badebd5fde1a6f5427617c56252c",
            "adapted_sha256":"2650811528f70b212761cc2315101c2ab33c648812a8287f447c7d3ce992e1e2",
            "replaced_statements":1,
            "detail":"Only the function construction is adapted: the shipped inspector script and its three arguments are unchanged, and the function that ran through new Function is obtained from a blob module instead, because the worker's CSP refuses eval; every origin fixture and assertion is unchanged"
        })),
        "blobcache" if blobcache(rig) => Some(serde_json::json!({
            "kind":"reviewed-fake-indexeddb-bridge-and-tab-copies",
            "original_sha256":"73bbc2febe2dae32aadefb7ec9fbb9168751ab0f3621a7a284a618ecfb9af820",
            "adapted_sha256":"8b5e5cc627f059d4fc80a19d5318d2988504c95672c34b8551d2c665960e0e17",
            "replaced_statements":5,
            "detail":"Only the final exit, the `?tab=` dynamic module copies, the fresh-profile call and the two raw helper opens are adapted: six literal query imports give the same six fresh copies of the pinned blobs module, `new IDBFactory()` and the bare `indexedDB` identifier resolve to the reviewed in-memory IndexedDB shape instead of a shadowed worker global, and the reviewed exit keeps its failure code; every ciphertext, hit, tamper, upgrade, version and hang assertion is unchanged"
        })),
        "i18n-coverage" => Some(serde_json::json!({
            "kind":"reviewed-entry-static-imports",
            "original_sha256":"5991b893b6cb54ebb15997e684e556af480ebd1b71058d302796463a4fc6e8e1",
            "adapted_sha256":"19950eaa3bde05d9f4404aabf2cc795f9034be149f72db8835fbbc8e9382af7f",
            "replaced_statements":3,
            "static_imports":23,
            "detail":"Only the dynamic pathToFileURL imports of packed.ts and each listed language pack become static imports of the same pinned modules, and the readdir-driven pack import reads the identical map entry; the coverage checks and the printed report are unchanged"
        })),
        "webext-i18n-runtime" if fetch_replaceable(rig) => Some(serde_json::json!({
            "kind":"reviewed-blob-module-import",
            "original_sha256":"a5444ec07f793e2e60980e65f5e046d720e75587cf9b675a0a5188d5b6d60024",
            "adapted_sha256":"ce6562ebd0e85e3e8d817f13f752918c0a0d9b29234cba0243c4f0aa6cd3a6eb",
            "replaced_statements":1,
            "detail":"The CSP forbids data: module imports; the one data:text/javascript;base64 dynamic import of the storage-replaced extension runtime becomes a blob: module import of the identical script text"
        })),
        _ => None,
    }
}
/// Reviewed execution-copy adaptation. The original file is always pinned and
/// approved first; only the named statement or branding expectation changes
/// in the worker copy.
pub(super) fn entry_adaptation<'a>(rig: &Rig, source: &'a str) -> std::borrow::Cow<'a, str> {
    const STATEMENT: &str = "export { SPACES_SHAPE }";
    // The reviewed static-import reconstruction for `i18n-coverage`: the
    // generated packed table and every language pack become static imports of
    // the same pinned modules, and the dynamic `pathToFileURL` import of a
    // listed pack file reads the identical map entry instead.
    const COVERAGE_IMPORTS: &str = "import { PACKED, PACKED_LOCALES } from '../slides/src/i18n/packed.ts'\nimport * as pack_ar from '../slides/src/i18n/packs/ar.ts'\nimport * as pack_bn from '../slides/src/i18n/packs/bn.ts'\nimport * as pack_da from '../slides/src/i18n/packs/da.ts'\nimport * as pack_fa from '../slides/src/i18n/packs/fa.ts'\nimport * as pack_fi from '../slides/src/i18n/packs/fi.ts'\nimport * as pack_fil from '../slides/src/i18n/packs/fil.ts'\nimport * as pack_he from '../slides/src/i18n/packs/he.ts'\nimport * as pack_hi from '../slides/src/i18n/packs/hi.ts'\nimport * as pack_id from '../slides/src/i18n/packs/id.ts'\nimport * as pack_ko from '../slides/src/i18n/packs/ko.ts'\nimport * as pack_ms from '../slides/src/i18n/packs/ms.ts'\nimport * as pack_nb from '../slides/src/i18n/packs/nb.ts'\nimport * as pack_nl from '../slides/src/i18n/packs/nl.ts'\nimport * as pack_pl from '../slides/src/i18n/packs/pl.ts'\nimport * as pack_ru from '../slides/src/i18n/packs/ru.ts'\nimport * as pack_sv from '../slides/src/i18n/packs/sv.ts'\nimport * as pack_th from '../slides/src/i18n/packs/th.ts'\nimport * as pack_tk from '../slides/src/i18n/packs/tk.ts'\nimport * as pack_tr from '../slides/src/i18n/packs/tr.ts'\nimport * as pack_uk from '../slides/src/i18n/packs/uk.ts'\nimport * as pack_ur from '../slides/src/i18n/packs/ur.ts'\nimport * as pack_vi from '../slides/src/i18n/packs/vi.ts'\nconst packModules = {'ar.ts':pack_ar,'bn.ts':pack_bn,'da.ts':pack_da,'fa.ts':pack_fa,'fi.ts':pack_fi,'fil.ts':pack_fil,'he.ts':pack_he,'hi.ts':pack_hi,'id.ts':pack_id,'ko.ts':pack_ko,'ms.ts':pack_ms,'nb.ts':pack_nb,'nl.ts':pack_nl,'pl.ts':pack_pl,'ru.ts':pack_ru,'sv.ts':pack_sv,'th.ts':pack_th,'tk.ts':pack_tk,'tr.ts':pack_tr,'uk.ts':pack_uk,'ur.ts':pack_ur,'vi.ts':pack_vi}\n";
    match rig.name {
        "sync-spaces" => {
            debug_assert_eq!(source.matches(STATEMENT).count(), 1);
            std::borrow::Cow::Owned(source.replace(STATEMENT, ""))
        }
        "sync-type" => {
            use sha2::{Digest, Sha256};
            const STATEMENT: &str = "export { TYPE_SHAPE };";
            debug_assert_eq!(
                format!(
                    "{:x}",
                    Sha256::digest(source.replace("\r\n", "\n").as_bytes())
                ),
                "3236948d95dc9d6c6205926ece3e43840eeb02d17f10b04a2c4ae624731cb880"
            );
            debug_assert_eq!(source.matches(STATEMENT).count(), 1);
            std::borrow::Cow::Owned(source.replace(STATEMENT, ""))
        }
        "type-embed" => {
            debug_assert_eq!(source.matches("'Bento Slides'").count(), 1);
            std::borrow::Cow::Owned(source.replace("'Bento Slides'", "'bentoo/slides'"))
        }
        // Non-terminal completion protocol: on success the original calls
        // process.exit(0), which the pure worker refuses. Only the final
        // conditional exit shape is adapted; on failure it still exits 1.
        "doc-index" => {
            use sha2::{Digest, Sha256};
            debug_assert_eq!(
                format!(
                    "{:x}",
                    Sha256::digest(source.replace("\r\n", "\n").as_bytes())
                ),
                "cfffa4272dec186e2e07aacb38ec8c3a5f716bf8223d9ad46a776797c3bdac3b"
            );
            const EXIT: &str = "process.exit(failed ? 1 : 0)";
            debug_assert_eq!(source.matches(EXIT).count(), 1);
            let adapted = source.replace(EXIT, "if (failed) process.exit(1)");
            debug_assert_eq!(
                format!(
                    "{:x}",
                    Sha256::digest(adapted.replace("\r\n", "\n").as_bytes())
                ),
                "1726369b4e4aea6093bd2a4226d6762fc5cd6a7826d495b2712ba0c666e0b56c"
            );
            std::borrow::Cow::Owned(adapted)
        }
        "docstore-port" | "identityport" | "type-docx-import-fixtures" => {
            use sha2::{Digest, Sha256};
            let (expected, adapted_sha, pairs): (&str, &str, &[(&str, &str)]) = match rig.name {
                "docstore-port" => (
                    "49d7830a2794dd1885c44100eaa453f5e931aa91789ff20380800cc1a3cc2ab3",
                    "b81049e165995dd1eceaf713d682ebdae4bc2515ce6658ceec6beaaba4b92311",
                    &[
                        (
                            "const K = process.env.BENTO_KERNEL_SRC || join(ROOT, 'kernel/src')\nconst P = await import(join(K, 'docstoreport.ts'))\nconst D = await import(join(K, 'docstore.ts'))",
                            "const K = join(ROOT, 'kernel/src')\nimport * as P from '../kernel/src/docstoreport.ts'\nimport * as D from '../kernel/src/docstore.ts'",
                        ),
                        (
                            "process.exit(failures ? 1 : 0)",
                            "if (failures) process.exit(1)",
                        ),
                    ],
                ),
                "identityport" => (
                    "60eb222770ab04bf322676c2833423727cb28d22d7414a1b0d944c423e527860",
                    "2194f91c75eddefeb138a74a0fc7f0cbfcafa7696e3a5e185827482d245a8179",
                    &[
                        (
                            "const KS = process.env.BENTO_KERNEL_SRC || join(ROOT, 'kernel/src')\nconst P = await import(join(KS, 'identityport.ts'))\nconst I = await import(join(KS, 'identity.ts'))\nconst R = await import(join(KS, 'roster.ts'))\nconst D = await import(join(KS, 'devices.ts'))",
                            "const KS = join(ROOT, 'kernel/src')\nimport * as P from '../kernel/src/identityport.ts'\nimport * as I from '../kernel/src/identity.ts'\nimport * as R from '../kernel/src/roster.ts'\nimport * as D from '../kernel/src/devices.ts'",
                        ),
                        (
                            "process.exit(failures ? 1 : 0)",
                            "if (failures) process.exit(1)",
                        ),
                    ],
                ),
                "type-docx-import-fixtures" => (
                    "f0c5cf9aa8623e01617de8c88dd41778c0f4eaa26ac30d6eb8a03b540f25df90",
                    "fce5a57598c6a9dd062f9cf6a197b238d8e39d9ace1efb866f594af5513d4abf",
                    &[
                        ("import { pathToFileURL } from 'node:url'\n", ""),
                        ("import { resolve } from 'node:path'\n", ""),
                        (
                            "const source = process.env.DOCX_FIXTURE_SOURCE_ROOT\n  ? pathToFileURL(resolve(process.env.DOCX_FIXTURE_SOURCE_ROOT) + '/').href : new URL('../', import.meta.url).href\nconst { importDocx } = await import(new URL('convert/src/import-docx.ts', source).href)\nconst { parseDoc } = await import(new URL('type/src/model.ts', source).href)",
                            "import { importDocx } from '../convert/src/import-docx.ts'\nimport { parseDoc } from '../type/src/model.ts'\nimport * as __Inline from '../type/src/inline.ts'\nimport * as __ExportDocx from '../convert/src/export-docx.ts'\nconst source = new URL('../', import.meta.url).href",
                        ),
                        (
                            "const { setFont, fontStyle, normalize } = await import(new URL('type/src/inline.ts', source).href)",
                            "const { setFont, fontStyle, normalize } = __Inline",
                        ),
                        (
                            "const { typeToDocx } = await import(new URL('convert/src/export-docx.ts', source).href)",
                            "const { typeToDocx } = __ExportDocx",
                        ),
                    ],
                ),
                _ => unreachable!(),
            };
            let normalized = source.replace("\r\n", "\n");
            assert_eq!(
                format!("{:x}", Sha256::digest(normalized.as_bytes())),
                expected
            );
            let mut adapted = normalized;
            for (from, to) in pairs {
                assert_eq!(adapted.matches(from).count(), 1);
                adapted = adapted.replace(from, to);
            }
            assert_eq!(
                format!("{:x}", Sha256::digest(adapted.as_bytes())),
                adapted_sha
            );
            std::borrow::Cow::Owned(adapted)
        }
        "type-i18n" | "i18n-coverage" => {
            use sha2::{Digest, Sha256};
            let (expected, adapted_sha, pairs): (&str, &str, &[(&str, &str)]) = match rig.name {
                "type-i18n" => (
                    "0d70e1a4c5492968953e855f0155c4feacdea9ef493077fcf00550f72cc7918d",
                    "1436a0bcc3742ed7c408bd6863848ac621aa8f5b280b7b76bd6b0bfc52037956",
                    &[
                        (
                            "import { readdirSync, readFileSync } from 'node:fs'\n",
                            "import { readdirSync, readFileSync } from 'node:fs'\nimport { catalog as __bentooTypeI18nCatalog } from '../capabilities/i18n-catalogs.mjs'\n",
                        ),
                        (
                            "  // eslint-disable-next-line no-new-func\n  return Function(`\"use strict\"; return (${src.slice(start, end + 1)})`)()\n",
                            "  return __bentooTypeI18nCatalog(code)\n",
                        ),
                    ],
                ),
                "i18n-coverage" => (
                    "5991b893b6cb54ebb15997e684e556af480ebd1b71058d302796463a4fc6e8e1",
                    "19950eaa3bde05d9f4404aabf2cc795f9034be149f72db8835fbbc8e9382af7f",
                    &[
                        ("import { pathToFileURL } from 'node:url'\n", ""),
                        (
                            "const { PACKED, PACKED_LOCALES } = await import(pathToFileURL(join(coreDir, 'packed.ts')).href)\n",
                            COVERAGE_IMPORTS,
                        ),
                        (
                            "  const mod = await import(pathToFileURL(join(packDir, f)).href)\n",
                            "  const mod = packModules[f]\n",
                        ),
                    ],
                ),
                _ => unreachable!(),
            };
            let normalized = source.replace("\r\n", "\n");
            assert_eq!(
                format!("{:x}", Sha256::digest(normalized.as_bytes())),
                expected
            );
            let mut adapted = normalized;
            for (from, to) in pairs {
                assert_eq!(adapted.matches(from).count(), 1);
                adapted = adapted.replace(from, to);
            }
            assert_eq!(
                format!("{:x}", Sha256::digest(adapted.as_bytes())),
                adapted_sha
            );
            std::borrow::Cow::Owned(adapted)
        }
        "autosave" | "store-backstop" => {
            use sha2::{Digest, Sha256};
            let (expected, adapted_sha, from, to): (&str, &str, &str, &str) = match rig.name {
                "autosave" => (
                    "66ee8f2c56c04395d2d9538ba32381e77a38cd8e6c411556c56494c91b61dc26",
                    "f036f7f124d6f91c956369f8d38357668a9a28addff5a0a5227c64990b1faa68",
                    "import 'fake-indexeddb/auto'",
                    "import '../capabilities/fake-idb.mjs'",
                ),
                "store-backstop" => (
                    "e6d1cf8ff04f8fa78cadd6e1dff575cf87393792968692c5775403ee6e46438a",
                    "36fa688a47626f1ce1b852182e970624767b1e33225f6d1a36cd933602a6ddb5",
                    "import 'fake-indexeddb/auto'",
                    "import '../capabilities/fake-idb.mjs'",
                ),
                _ => unreachable!(),
            };
            let normalized = source.replace("\r\n", "\n");
            assert_eq!(
                format!("{:x}", Sha256::digest(normalized.as_bytes())),
                expected
            );
            assert_eq!(normalized.matches(from).count(), 1);
            let adapted = normalized.replace(from, to);
            assert_eq!(
                format!("{:x}", Sha256::digest(adapted.as_bytes())),
                adapted_sha
            );
            std::borrow::Cow::Owned(adapted)
        }
        // The identity sweep derives its relative map keys by slicing an
        // absolute path built with the capability `join`, and the rig's exact
        // import and marker constants are written with POSIX newlines. The
        // reviewed rig ran on POSIX, so on Windows the slice yields backslash
        // keys no constant can match and every multi-line needle misses CRLF
        // content. Only two things are adapted: the map keys are normalized
        // to forward slashes, and the entry's `readFileSync` binding is
        // wrapped to return LF-normalized text. Every other byte is the
        // approved original (the pin gate above re-asserts it on every run).
        "identity" => {
            use sha2::{Digest, Sha256};
            let (expected, adapted_sha, pairs): (&str, &str, &[(&str, &str)]) = (
                "1bf8a82393f4dd63ed73cbf5ceac5a2fb4bd69096e4afa93ba5dd0bef0b933c5",
                "7719d124dabab3bbbf2f7a875841f66a3b5dacde3fbe61396d0f5c5b51d6eb9b",
                &[
                    (
                        "import { readFileSync, readdirSync, statSync } from 'node:fs'\n",
                        "import { readFileSync as __bentooReadFile, readdirSync, statSync } from 'node:fs'\nconst readFileSync = (path, enc) => __bentooReadFile(path, enc).replace(/\\r\\n/g, '\\n')\n",
                    ),
                    (
                        "files.set(p.slice(root.length + 1), readFileSync(p, 'utf8'))",
                        "files.set(p.slice(root.length + 1).split('\\\\').join('/'), readFileSync(p, 'utf8'))",
                    ),
                ],
            );
            let normalized = source.replace("\r\n", "\n");
            assert_eq!(
                format!("{:x}", Sha256::digest(normalized.as_bytes())),
                expected
            );
            let mut adapted = normalized;
            for (from, to) in pairs {
                assert_eq!(adapted.matches(from).count(), 1);
                adapted = adapted.replace(from, to);
            }
            assert_eq!(
                format!("{:x}", Sha256::digest(adapted.as_bytes())),
                adapted_sha
            );
            std::borrow::Cow::Owned(adapted)
        }
        // The reviewed mutant needles over the pinned save.ts carry
        // POSIX newlines, so the pinned read is LF-normalized.
        "disk-change" => {
            use sha2::{Digest, Sha256};
            let expected = "d1752951907fc1940c32d9a4a56ee194f96b27058af3c32030f89c4ce4e13ffd";
            let adapted_sha = "1710df9fee11558abd9d1551a24c67b7065964517672767f50ec3f23a2b90303";
            let pairs: &[(&str, &str)] = &[(
                "import { readFileSync, writeFileSync, mkdtempSync, rmSync } from 'node:fs'\n",
                "import { readFileSync as __bentooReadFile, writeFileSync, mkdtempSync, rmSync } from 'node:fs'\nconst readFileSync = (path, enc) => __bentooReadFile(path, enc).replace(/\\r\\n/g, '\\n')\n",
            )];
            let normalized = source.replace("\r\n", "\n");
            assert_eq!(
                format!("{:x}", Sha256::digest(normalized.as_bytes())),
                expected
            );
            let mut adapted = normalized;
            for (from, to) in pairs {
                assert_eq!(adapted.matches(from).count(), 1);
                adapted = adapted.replace(from, to);
            }
            assert_eq!(
                format!("{:x}", Sha256::digest(adapted.as_bytes())),
                adapted_sha
            );
            std::borrow::Cow::Owned(adapted)
        }
        // The reviewed read of the pinned vouchstate source must be
        // LF-normalized for the rig's multi-line mutant needles, and the
        // reviewed exit is the doc-index-style conditional failure exit so
        // the named-counter completion can observe it.
        "slides-people-tiers" => {
            use sha2::{Digest, Sha256};
            let expected = "ead3ff6f60d788ed10247206cab39ff4f1907bbc2a52753856f846de6a243ca9";
            let adapted_sha = "0db9a449be25e345007a5c8bd695c1d45a45dcda06ecc4b353c2c1e54f1c7753";
            let pairs: &[(&str, &str)] = &[(
                "import { readFileSync, writeFileSync, mkdtempSync, realpathSync, rmSync } from 'node:fs'\n",
                "import { readFileSync as __bentooReadFile, writeFileSync, mkdtempSync, realpathSync, rmSync } from 'node:fs'\nconst readFileSync = (path, enc) => __bentooReadFile(path, enc).replace(/\\r\\n/g, '\\n')\n",
            ),(
                "process.exit(failures ? 1 : 0)",
                "if (failures) process.exit(1)",
            )];
            let normalized = source.replace("\r\n", "\n");
            assert_eq!(
                format!("{:x}", Sha256::digest(normalized.as_bytes())),
                expected
            );
            let mut adapted = normalized;
            for (from, to) in pairs {
                assert_eq!(adapted.matches(from).count(), 1);
                adapted = adapted.replace(from, to);
            }
            assert_eq!(
                format!("{:x}", Sha256::digest(adapted.as_bytes())),
                adapted_sha
            );
            std::borrow::Cow::Owned(adapted)
        }
        // The reviewed rig names its temp directory with the Node pid, an
        // OS detail the pure worker does not carry, and its walk() derives
        // relative paths by slicing a capability-joined absolute path — on
        // POSIX that yields forward-slash keys, on Windows backslashes. Two
        // reviewed replacements: the temp name is fixed, and the walk result
        // is normalized to forward slashes before the assertion compares it.
        // The audited virtual tree does not depend on either name.
        "publish-gate" => {
            use sha2::{Digest, Sha256};
            let expected = "42d7c9612ed908070b54c31ded28dd4662e15ab22652d6c6ccea15714a1901f4";
            let adapted_sha = "6a6ade8a5807bf2f92ae13b70611df55c14743469fe274bcd0e0c996ffa53785";
            let pairs: &[(&str, &str)] = &[
                ("`bento-gate-${process.pid}`", "'bento-gate-reviewed'"),
                (
                    "const found = walk(tmp).sort()",
                    "const found = walk(tmp).sort().map((p) => p.split('\\\\').join('/'))",
                ),
            ];
            let normalized = source.replace("\r\n", "\n");
            assert_eq!(
                format!("{:x}", Sha256::digest(normalized.as_bytes())),
                expected
            );
            let mut adapted = normalized;
            for (from, to) in pairs {
                assert_eq!(adapted.matches(from).count(), 1);
                adapted = adapted.replace(from, to);
            }
            assert_eq!(
                format!("{:x}", Sha256::digest(adapted.as_bytes())),
                adapted_sha
            );
            std::borrow::Cow::Owned(adapted)
        }
        // The original rig guards its optional jsdom DOM round-trip with a
        // try/catch that prints a `skipped:` line when jsdom is absent (the
        // normal Node state). The browser DOM round-trip is covered by
        // test-type-boot-browser; removing only that optional block from the
        // reviewed execution copy leaves all 39 executed checks byte-identical.
        "type-font" if type_font_jsdom(rig) => {
            use sha2::{Digest, Sha256};
            let normalized = source.replace("\r\n", "\n");
            assert_eq!(
                format!("{:x}", Sha256::digest(normalized.as_bytes())),
                "62bb9c5c16aed49cdcb143ffa92742e6a0553b872955526d4c6145106b497302"
            );
            let title = "— the DOM round trip, which is what every keystroke does —";
            let title_at = normalized.find(title).expect("reviewed DOM block title");
            let start = normalized[..title_at]
                .rfind("console.log(")
                .expect("reviewed DOM block opener");
            let end_marker =
                "    if (had === undefined) delete g.document; else g.document = had;\n  }\n}\n";
            let end = normalized
                .find(end_marker)
                .expect("reviewed DOM block closer")
                + end_marker.len();
            assert!(end > start);
            let mut adapted = String::with_capacity(normalized.len());
            adapted.push_str(&normalized[..start]);
            adapted.push_str(&normalized[end..]);
            assert_eq!(
                format!("{:x}", Sha256::digest(adapted.as_bytes())),
                "bc5a7e6979361c0ae9c237cb1175e4f319f3b6048b71aa07d49f13bdeda3a953"
            );
            std::borrow::Cow::Owned(adapted)
        }
        // Two reviewed adaptations for the offline policy rig: the injected
        // `Net.fetch` in form/src/box.ts is not a direct network primitive,
        // and the worker's non-configurable `fetch` property cannot be
        // reassigned by the rig's stub. The stub stays byte-identical and is
        // bound to writable `globalThis.__bentooFetchStub`, which esbuild's
        // define maps the bare `fetch` identifier in net.ts to.
        "offline" if offline_stat_missing(rig) => {
            use sha2::{Digest, Sha256};
            let expected = "096e613d409e66893322b2b91eab82fc43cbd1886511f1c879f4a65d6e5b2d33";
            let adapted_sha = "34cc0f03cff92cdf262e5c03320cafb630fa6420a4b0ae4025428ca1e91f9b84";
            let pairs: &[(&str, &str)] = &[
                (
                    "  [/\\.fetch\\s*\\(/, '.fetch('],\n",
                    "  [/\\b(?:globalThis|window|self)\\.fetch\\s*\\(/, '.fetch('],\n",
                ),
                (
                    ";(globalThis as any).fetch = (url: any, init: any = {}) => {\n",
                    ";(globalThis as any).__bentooFetchStub = (url: any, init: any = {}) => {\n",
                ),
            ];
            let normalized = source.replace("\r\n", "\n");
            assert_eq!(
                format!("{:x}", Sha256::digest(normalized.as_bytes())),
                expected
            );
            let mut adapted = normalized;
            for (from, to) in pairs {
                assert_eq!(adapted.matches(from).count(), 1);
                adapted = adapted.replace(from, to);
            }
            assert_eq!(
                format!("{:x}", Sha256::digest(adapted.as_bytes())),
                adapted_sha
            );
            std::borrow::Cow::Owned(adapted)
        }
        "spaces-rust-runtime" if spaces_rust_runtime(rig) => {
            use sha2::{Digest, Sha256};
            let expected = "973ea0b8dfb66895efeca88de157c7c8f0edd33c17230f5f81c77bd4fe040098";
            let adapted_sha = "61baa04a705033d6d1592b122a4f23b91b7b45e0d7dee735cf960905dccd4590";
            let pairs: &[(&str, &str)] = &[
                (
                    "import { execFileSync } from 'node:child_process'\n",
                    "",
                ),
                (
                    "// Import first so Node can initialize its own TypeScript parser (also WASM);\n// the app engine itself is lazy and has not instantiated before the first call.\nconst isolated = `const m = await import(${JSON.stringify(new URL('../spaces/src/model.ts', import.meta.url).href)}); globalThis.WebAssembly = undefined; const d={pages:[{id:'p',blocks:[{id:'a'},{id:'b',parent:'a'}]}]}; if(m.buildIndex(d).block.get('b').pageId!=='p'||[...m.descendantsOf(d.pages[0],'a')].join()!=='b') throw new Error('compatibility mismatch');`\nexecFileSync(process.execPath, ['--input-type=module', '-e', isolated], { stdio: 'pipe' })\n",
                    "",
                ),
            ];
            let normalized = source.replace("\r\n", "\n");
            assert_eq!(
                format!("{:x}", Sha256::digest(normalized.as_bytes())),
                expected
            );
            let mut adapted = normalized;
            for (from, to) in pairs {
                assert_eq!(adapted.matches(from).count(), 1);
                adapted = adapted.replace(from, to);
            }
            assert_eq!(
                format!("{:x}", Sha256::digest(adapted.as_bytes())),
                adapted_sha
            );
            std::borrow::Cow::Owned(adapted)
        }
        "talk-rust-text" if talk_rust_text(rig) => {
            use sha2::{Digest, Sha256};
            let expected = "d5356f9ae4470c74c800b3fb54b6cb027ba0298e16f03e13b4f72cdfad6d4a78";
            let adapted_sha = "9d449104c3ba1aefa997c9257edf619b3172421bbf2fea935e3f648f29c360da";
            let pairs: &[(&str, &str)] = &[
                (
                    "import { spawnSync } from 'node:child_process'\n",
                    "",
                ),
                (
                    "const code=`await import('./talk/src/runtime-bytes.generated.ts'); globalThis.WebAssembly.Module=new Proxy(WebAssembly.Module,{construct(){throw Error('WASM disabled')}}); const md=await import('./talk/src/md.ts'); const text=await import('./talk/src/text-core.ts'); const model=await import('./talk/src/model.ts'); const d=model.emptyDoc(); model.post(d,model.GENERAL,{by:'a',name:'A'},'fallback needle'); if(md.plain('**bold**')!=='bold'||model.search(d,'needle').length!==1||text.textRuntimeStats().compatibilityCalls<2)process.exit(2);`\nconst unavailable=spawnSync(process.execPath,['--input-type=module','-e',code],{cwd:new URL('..',import.meta.url),encoding:'utf8'})\nassert.equal(unavailable.status,0,unavailable.stderr)\n",
                    "",
                ),
            ];
            let normalized = source.replace("\r\n", "\n");
            assert_eq!(
                format!("{:x}", Sha256::digest(normalized.as_bytes())),
                expected
            );
            let mut adapted = normalized;
            for (from, to) in pairs {
                assert_eq!(adapted.matches(from).count(), 1);
                adapted = adapted.replace(from, to);
            }
            assert_eq!(
                format!("{:x}", Sha256::digest(adapted.as_bytes())),
                adapted_sha
            );
            std::borrow::Cow::Owned(adapted)
        }
        // The reviewed draw-rust-routing entry keeps every comparison; only the reviewed
        // subprocess statements (and, for the draw rig, the URL-object read
        // path) named in `source_adjustment` are adapted in the copy.
        "draw-rust-routing" if draw_rust_routing(rig) => {
            use sha2::{Digest, Sha256};
            let expected = "a65f98f0dec604d750f454c7d355065ac923447b14d3ccb5e1416dc119d7958f";
            let adapted_sha = "8043436ba38bd0bb40121ad3dc81689b2fd7bc728175a329a6b55d64f4d6f66e";
            let pairs: &[(&str, &str)] = &[
                (
                    "import { spawnSync } from 'node:child_process'\n",
                    "",
                ),
                (
                    "import { readFileSync } from 'node:fs'\n",
                    "import { readFileSync } from 'node:fs'\nimport { fileURLToPath } from 'node:url'\n",
                ),
                (
                    "readFileSync(new URL(`../runtime/apps/draw/src/${f}`, import.meta.url), 'utf8')",
                    "readFileSync(fileURLToPath(new URL(`../runtime/apps/draw/src/${f}`, import.meta.url)), 'utf8')",
                ),
                (
                    "// A host that cannot compile WASM must keep both entire algorithms usable.\nconst child = spawnSync(process.execPath, ['--input-type=module', '-e', `const a=await import('./draw/src/router.ts');const old=await import('./draw/src/router-compat.ts');globalThis.WebAssembly=undefined;const e=${JSON.stringify(edge)};const p=${JSON.stringify([a, b, obstacle])};const get=id=>p.find(s=>s.id===id);for(const n of [1,2])if(JSON.stringify(a.routeEdge(e,get,n,()=>p))!==JSON.stringify(old.routeEdge(e,get,n,()=>p)))process.exit(2);`], { cwd: new URL('..', import.meta.url), encoding: 'utf8' })\nequal(child.status, 0, `unavailable WASM preserves both complete compatibility engines: ${child.stderr}`)\n",
                    "",
                ),
            ];
            let normalized = source.replace("\r\n", "\n");
            assert_eq!(
                format!("{:x}", Sha256::digest(normalized.as_bytes())),
                expected
            );
            let mut adapted = normalized;
            for (from, to) in pairs {
                assert_eq!(adapted.matches(from).count(), 1);
                adapted = adapted.replace(from, to);
            }
            assert_eq!(
                format!("{:x}", Sha256::digest(adapted.as_bytes())),
                adapted_sha
            );
            std::borrow::Cow::Owned(adapted)
        }
        // The reviewed spaces-rust-calc entry keeps every comparison; only the reviewed
        // subprocess statements (and, for the draw rig, the URL-object read
        // path) named in `source_adjustment` are adapted in the copy.
        "spaces-rust-calc" if spaces_rust_calc(rig) => {
            use sha2::{Digest, Sha256};
            let expected = "cc9a532765c5f57107f0c66a5677d57bb2e9da69b457594047b41c76d8db52cf";
            let adapted_sha = "e480c36efb0e481f2dcd5d6cf26f2113e761661a7c3c754f4a85312247c1fc52";
            let pairs: &[(&str, &str)] = &[
                (
                    "import { register } from 'node:module'\nimport { spawnSync } from 'node:child_process'\nimport { fileURLToPath } from 'node:url'\n",
                    "import { register } from 'node:module'\n",
                ),
                (
                    "if (!process.env.BENTOO_CALC_TZ_CHILD) for (const zone of ['UTC','America/Los_Angeles','Pacific/Apia','Europe/Berlin','Asia/Kathmandu']) {\n  const child=spawnSync(process.execPath,[fileURLToPath(import.meta.url)],{stdio:'inherit',env:{...process.env,TZ:zone,BENTOO_CALC_TZ_CHILD:'1'}})\n  assert.equal(child.status,0,`exact local-calendar calculator parity in ${zone}`)\n}\n",
                    "",
                ),
            ];
            let normalized = source.replace("\r\n", "\n");
            assert_eq!(
                format!("{:x}", Sha256::digest(normalized.as_bytes())),
                expected
            );
            let mut adapted = normalized;
            for (from, to) in pairs {
                assert_eq!(adapted.matches(from).count(), 1);
                adapted = adapted.replace(from, to);
            }
            assert_eq!(
                format!("{:x}", Sha256::digest(adapted.as_bytes())),
                adapted_sha
            );
            std::borrow::Cow::Owned(adapted)
        }
        // The reviewed mail-rust-search entry keeps every comparison; only the reviewed
        // subprocess statements (and, for the draw rig, the URL-object read
        // path) named in `source_adjustment` are adapted in the copy.
        "mail-rust-search" if mail_rust_search(rig) => {
            use sha2::{Digest, Sha256};
            let expected = "1c40599e6dc9fd4cf2e160b7f768a19deb33dae1e67e2b367b476d2e48554590";
            let adapted_sha = "e858850cf2391afa43799e09101c89e9354dc3f4ed01cb20ba5b328326daab31";
            let pairs: &[(&str, &str)] = &[
                (
                    "import { spawnSync } from 'node:child_process';\n",
                    "",
                ),
                (
                    "const child=spawnSync(process.execPath,['--input-type=module','-e',`const s=await import('./mail/src/search.ts');const r=await import('./mail/src/search-reference.ts');globalThis.WebAssembly=undefined;for(const q of ['from:Ana','-in:trash \"ΣΟΣ\"','after:2026-2-31'])if(JSON.stringify(s.parseQuery(q))!==JSON.stringify(r.parseQuery(q)))process.exit(2);if(s.bodyText('','<script>x</script>A&nbsp;B')!==r.bodyText('','<script>x</script>A&nbsp;B'))process.exit(3);`],{cwd:new URL('..',import.meta.url),encoding:'utf8'});eq(child.status,0,'unavailable WASM '+child.stderr);\n",
                    "",
                ),
            ];
            let normalized = source.replace("\r\n", "\n");
            assert_eq!(
                format!("{:x}", Sha256::digest(normalized.as_bytes())),
                expected
            );
            let mut adapted = normalized;
            for (from, to) in pairs {
                assert_eq!(adapted.matches(from).count(), 1);
                adapted = adapted.replace(from, to);
            }
            assert_eq!(
                format!("{:x}", Sha256::digest(adapted.as_bytes())),
                adapted_sha
            );
            std::borrow::Cow::Owned(adapted)
        }
        // The reviewed spaces-agent entry keeps every comparison; only the
        // subprocess probe and the two URL-object source reads named in
        // `source_adjustment` are adapted in the copy.
        "spaces-agent" if spaces_agent(rig) => {
            use sha2::{Digest, Sha256};
            let expected = "6d9b18c0c3b129001c4f9e0cc0380710c3fcbacbe89814ec02eafc2e98571dda";
            let adapted_sha = "e1d80c179c3944ea24a30c16c0f81f7860eb3cd36693a4d9d397554fc4df1b11";
            let pairs: &[(&str, &str)] = &[
                (
                    "  const { execFileSync } = await import('node:child_process')\n  const probe = (expr: string, label: string) => {\n    const src =\n      `import { parseDoc, FORMAT } from '${new URL('../spaces/src/model.ts', import.meta.url).pathname}';` +\n      `import * as A from '${new URL('../spaces/src/agent.ts', import.meta.url).pathname}';` +\n      `const r = parseDoc(JSON.stringify({format:FORMAT,version:1,docId:'c',title:'c',home:'A',pages:[` +\n      `{id:'A',title:'A',parent:'B',blocks:[{id:'a1',type:'p',html:'a'}]},` +\n      `{id:'B',title:'B',parent:'A',blocks:[{id:'b1',type:'p',html:'b'}]},` +\n      `{id:'C',title:'C',blocks:[{id:'c1',type:'p',html:'c'}]}]}));` +\n      `${expr};`\n    try {\n      execFileSync(process.execPath, ['--input-type=module', '-e', src], { timeout: 8000, stdio: 'pipe' })\n      return true\n    } catch {\n      return false\n    }\n  }\n  ok(probe(`A.planUpdatePage(r.doc, 'C', { parent: 'A' })`, ''), 'updatePage terminates on a page cycle')\n  ok(probe(`A.validateDoc(r.doc)`, ''), 'validate terminates on a page cycle')\n  ok(probe(`A.outlineDoc(r.doc)`, ''), 'outline terminates on a page cycle')\n  ok(probe(`A.statsDoc(r.doc)`, ''), 'stats terminates on a page cycle')\n",
                    "  // Reviewed in-process form of the reviewed subprocess probe: the same four\n  // calls run in this worker instead of in a child process with a timeout.\n  const { parseDoc: __probeParse, FORMAT: __probeFormat } = await import('../spaces/src/model.ts')\n  const __probe = async (call: (A: typeof import('../spaces/src/agent.ts'), doc: unknown) => unknown) => {\n    const A = await import('../spaces/src/agent.ts')\n    const r = __probeParse(JSON.stringify({format:__probeFormat,version:1,docId:'c',title:'c',home:'A',pages:[\n      {id:'A',title:'A',parent:'B',blocks:[{id:'a1',type:'p',html:'a'}]},\n      {id:'B',title:'B',parent:'A',blocks:[{id:'b1',type:'p',html:'b'}]},\n      {id:'C',title:'C',blocks:[{id:'c1',type:'p',html:'c'}]}]}))\n    try { await call(A, r.doc); return true } catch { return false }\n  }\n  ok(await __probe((A, doc) => A.planUpdatePage(doc, 'C', { parent: 'A' })), 'updatePage terminates on a page cycle')\n  ok(await __probe((A, doc) => A.validateDoc(doc)), 'validate terminates on a page cycle')\n  ok(await __probe((A, doc) => A.outlineDoc(doc)), 'outline terminates on a page cycle')\n  ok(await __probe((A, doc) => A.statsDoc(doc)), 'stats terminates on a page cycle')\n",
                ),
                (
                    "  const fs = await import('node:fs')\n",
                    "  const fs = await import('node:fs')\n  const { fileURLToPath: __bentooFileURLToPath } = await import('node:url')\n",
                ),
                (
                    "fs.readFileSync(new URL('../spaces/src/main.ts', import.meta.url), 'utf8')",
                    "fs.readFileSync(__bentooFileURLToPath(new URL('../spaces/src/main.ts', import.meta.url)), 'utf8')",
                ),
                (
                    "fs.readFileSync(new URL('../spaces/src/editor.ts', import.meta.url), 'utf8')",
                    "fs.readFileSync(__bentooFileURLToPath(new URL('../spaces/src/editor.ts', import.meta.url)), 'utf8')",
                ),
            ];
            let normalized = source.replace("\r\n", "\n");
            assert_eq!(
                format!("{:x}", Sha256::digest(normalized.as_bytes())),
                expected
            );
            let mut adapted = normalized;
            for (from, to) in pairs {
                assert_eq!(adapted.matches(from).count(), 1);
                adapted = adapted.replace(from, to);
            }
            assert_eq!(
                format!("{:x}", Sha256::digest(adapted.as_bytes())),
                adapted_sha
            );
            std::borrow::Cow::Owned(adapted)
        }
        "home-inspector" if home_inspector(rig) => {
            use sha2::{Digest, Sha256};
            let pairs: &[(&str, &str)] = &[("  const run = new Function('indexedDB', 'localStorage', '__bentoInspect', script)\n", "  const run = await __bentooInspectorRun(script)\n")];
            let normalized = source.replace("\r\n", "\n");
            assert_eq!(
                format!("{:x}", Sha256::digest(normalized.as_bytes())),
                "a21f02eecee8f070bc8215a396c6af438215badebd5fde1a6f5427617c56252c"
            );
            let mut adapted = normalized;
            for (from, to) in pairs {
                assert!(adapted.contains(from), "reviewed home-inspector statement missing");
                adapted = adapted.replacen(from, to, 1);
            }
            assert_eq!(
                format!("{:x}", Sha256::digest(adapted.as_bytes())),
                "2650811528f70b212761cc2315101c2ab33c648812a8287f447c7d3ce992e1e2"
            );
            std::borrow::Cow::Owned(adapted)
        }
        // The reviewed blobcache entry keeps every comparison; only the
        // statements named in `source_adjustment` are adapted in the copy.
        "blobcache" if blobcache(rig) => {
            use sha2::{Digest, Sha256};
            let expected = "73bbc2febe2dae32aadefb7ec9fbb9168751ab0f3621a7a284a618ecfb9af820";
            let adapted_sha = "8b5e5cc627f059d4fc80a19d5318d2988504c95672c34b8551d2c665960e0e17";
            let pairs: &[(&str, &str)] = &[
                (
                    "process.exit(failures ? 1 : 0)",
                    "if (failures) process.exit(1)",
                ),
                (
                    "const loadBlobs = async () =>\n  await import(`../kernel/src/sync/blobs.ts?tab=${++gen}`) as typeof import('../kernel/src/sync/blobs.ts')\n",
                    "const __tabs = [\n  () => import('../kernel/src/sync/blobs.ts?tab=1'),\n  () => import('../kernel/src/sync/blobs.ts?tab=2'),\n  () => import('../kernel/src/sync/blobs.ts?tab=3'),\n  () => import('../kernel/src/sync/blobs.ts?tab=4'),\n  () => import('../kernel/src/sync/blobs.ts?tab=5'),\n  () => import('../kernel/src/sync/blobs.ts?tab=6'),\n]\nconst loadBlobs = async () =>\n  await __tabs[gen++]!() as typeof import('../kernel/src/sync/blobs.ts')\n",
                ),
                (
                    "const freshProfile = () => { G.indexedDB = new fake!.IDBFactory() }",
                    "const freshProfile = () => { void new fake!.IDBFactory() }",
                ),
                (
                    "G.indexedDB.open(DB)",
                    "__bentooFakeIndexedDB.open(DB)",
                ),
                (
                    "G.indexedDB.open(DB)",
                    "__bentooFakeIndexedDB.open(DB)",
                ),
            ];
            let normalized = source.replace("\r\n", "\n");
            assert_eq!(
                format!("{:x}", Sha256::digest(normalized.as_bytes())),
                expected
            );
            let mut adapted = normalized;
            for (from, to) in pairs {
                assert!(adapted.contains(from), "reviewed blobcache statement missing");
                adapted = adapted.replacen(from, to, 1);
            }
            assert_eq!(
                format!("{:x}", Sha256::digest(adapted.as_bytes())),
                adapted_sha
            );
            std::borrow::Cow::Owned(adapted)
        }
        "slides-links" if slides_links_probe(rig) => {
            use sha2::{Digest, Sha256};
            let expected = "f105aa813b50552c11d7e40e1c8995049c5088661edca3e66c8877a560056751";
            let adapted_sha = "cb6fe4069bae1fab1692d5a9f1788cf806c4798998643f6e6208e33273ac87a8";
            let old = r#"  const { execFileSync } = await import('node:child_process')
  const { mkdtempSync, writeFileSync, rmSync } = await import('node:fs')
  const { tmpdir } = await import('node:os')
  const dir = mkdtempSync(join(tmpdir(), 'links-gate-'))
  const entry = join(dir, 'probe.ts')
  writeFileSync(entry, `
    import { sanitizeElement } from '${join(root, 'slides/src/untrusted.ts').replace(/\\/g, '/')}'
    const el = (link: string) => ({ id: 'e', type: 'text', x: 0, y: 0, w: 10, h: 10, rotation: 0, opacity: 1, html: 'x', fontSize: 20, link })
    const out = ['https://example.org/a', 's2', 'javascript:alert(1)', 'data:text/html,x'].map((l) => (sanitizeElement(el(l)) as { link?: string } | null)?.link ?? null)
    console.log(JSON.stringify(out))
  `)
  const bundle = join(dir, 'probe.mjs')
  execFileSync(join(root, 'slides/node_modules/.bin/esbuild'), [entry, '--bundle', '--platform=node', '--format=esm', '--log-level=error', `--outfile=${bundle}`])
  const got = JSON.parse(execFileSync(process.execPath, [bundle], { encoding: 'utf8' }).trim()) as (string | null)[]
  rmSync(dir, { recursive: true, force: true })
  ok(got[0] === 'https://example.org/a', 'the gate keeps a web link')
  ok(got[1] === 's2', 'the gate keeps a slide-id link')
  // A non-web link is a slide id: the gate keeps the string, and present.ts
  // only ever looks it up as a slide — javascript:/data: are never opened
  // (asserted on the present side below). What matters here is that the gate
  // does not turn them into web links.
  ok(got[2] !== null && !isWebUrl(got[2]) && got[3] !== null && !isWebUrl(got[3]), 'the gate keeps javascript:/data: only as slide-id text, never as a web link')
}"#;
            let new = r#"  const { sanitizeElement } = await import('../slides/src/untrusted.ts')
  const el = (link: string) => ({ id: 'e', type: 'text', x: 0, y: 0, w: 10, h: 10, rotation: 0, opacity: 1, html: 'x', fontSize: 20, link })
  const got = ['https://example.org/a', 's2', 'javascript:alert(1)', 'data:text/html,x'].map((l) => (sanitizeElement(el(l)) as { link?: string } | null)?.link ?? null)
  ok(got[0] === 'https://example.org/a', 'the gate keeps a web link')
  ok(got[1] === 's2', 'the gate keeps a slide-id link')
  // A non-web link is a slide id: the gate keeps the string, and present.ts
  // only ever looks it up as a slide — javascript:/data: are never opened
  // (asserted on the present side below). What matters here is that the gate
  // does not turn them into web links.
  ok(got[2] !== null && !isWebUrl(got[2]) && got[3] !== null && !isWebUrl(got[3]), 'the gate keeps javascript:/data: only as slide-id text, never as a web link')
}"#;
            let normalized = source.replace("\r\n", "\n");
            assert_eq!(
                format!("{:x}", Sha256::digest(normalized.as_bytes())),
                expected
            );
            let mut adapted = normalized;
            assert_eq!(adapted.matches(old).count(), 1);
            adapted = adapted.replace(old, new);
            const EXIT: &str = "process.exit(failures ? 1 : 0)";
            assert_eq!(adapted.matches(EXIT).count(), 1);
            adapted = adapted.replace(EXIT, "if (failures) process.exit(1)");
            assert_eq!(
                format!("{:x}", Sha256::digest(adapted.as_bytes())),
                adapted_sha
            );
            std::borrow::Cow::Owned(adapted)
        }
        "css-balance" if css_balance(rig) => {
            use sha2::{Digest, Sha256};
            let expected = "740b322ab74a1530c86b1be64cf26adb6166603c00c2af321b170af4054bf1da";
            let adapted_sha = "ffd9e366fad811c74678d3978b659fb79e5031936659ca22a8ce3453c680658f";
            let pairs: &[(&str, &str)] = &[
                (
                    "import { execFileSync } from 'node:child_process'\nimport { readFileSync } from 'node:fs'",
                    "import { readFileSync } from 'node:fs'",
                ),
                (
                    "const root = join(dirname(fileURLToPath(import.meta.url)), '..')",
                    "const root = (globalThis as any).__bentooRoot",
                ),
                (
                    "const files = execFileSync('git', ['ls-files', '*.css'], { cwd: root, encoding: 'utf8' })",
                    "const files = (globalThis as any).__bentooCssList",
                ),
                (
                    "export interface Balance { ok: boolean; problem?: string }",
                    "interface Balance { ok: boolean; problem?: string }",
                ),
                (
                    "export function balance(css: string): Balance {",
                    "function balance(css: string): Balance {",
                ),
                (
                    "process.exit(failures ? 1 : 0)",
                    "if (failures) process.exit(1)",
                ),
            ];
            let normalized = source.replace("\r\n", "\n");
            assert_eq!(
                format!("{:x}", Sha256::digest(normalized.as_bytes())),
                expected
            );
            let mut adapted = normalized;
            for (from, to) in pairs {
                assert_eq!(adapted.matches(from).count(), 1);
                adapted = adapted.replace(from, to);
            }
            assert_eq!(
                format!("{:x}", Sha256::digest(adapted.as_bytes())),
                adapted_sha
            );
            std::borrow::Cow::Owned(adapted)
        }
        "webext-i18n-runtime" if fetch_replaceable(rig) => {
            use sha2::{Digest, Sha256};
            let from = "  const api = await import(`data:text/javascript;base64,${Buffer.from(testable + `\\n// instance ${serial++}`).toString('base64')}`)\n";
            let to = "  const api = await import(URL.createObjectURL(new Blob([testable + `\\n// instance ${serial++}`], { type: 'text/javascript' })))\n";
            let normalized = source.replace("\r\n", "\n");
            assert_eq!(
                format!("{:x}", Sha256::digest(normalized.as_bytes())),
                "a5444ec07f793e2e60980e65f5e046d720e75587cf9b675a0a5188d5b6d60024"
            );
            assert_eq!(normalized.matches(from).count(), 1);
            let adapted = normalized.replace(from, to);
            assert_eq!(
                format!("{:x}", Sha256::digest(adapted.as_bytes())),
                "ce6562ebd0e85e3e8d817f13f752918c0a0d9b29234cba0243c4f0aa6cd3a6eb"
            );
            std::borrow::Cow::Owned(adapted)
        }
        _ => std::borrow::Cow::Borrowed(source),
    }
}
pub(super) fn default_fs_namespace(rig: &Rig) -> bool {
    rig.name == "spaces-model"
}
pub(super) fn utf8_buffer(rig: &Rig) -> bool {
    // The complete pinned model rig calls Buffer.byteLength(svg) exactly once;
    // mail-ical measures UTF-8 line widths; sync-keyproof and
    // sync-snapshot-collab round-trip key bytes through base64url. All stay
    // inside the same bounded UTF-8 / base64url byte bridge.
    matches!(
        rig.name,
        "spaces-model"
            | "mail-ical"
            | "sync-keyproof"
            | "sync-snapshot-collab"
            | "dash-snapshot-collab"
            | "dash-xlsx-style-overlay"
            | "disk-change"
    )
}
/// Reviewed rigs whose TypeScript resolve-hook graph also imports inert CSS
/// modules (pinned in `rig.modules`); the native bundler maps them to empty
/// modules, matching the CSS-only hook's behaviour without executing Node.
pub(super) fn ts_css_loader(rig: &Rig) -> bool {
    rig.name == "sync-session"
}
/// Reviewed finite `createRequire`/`pathToFileURL` bridge to the in-memory
/// fake-indexeddb shape needed by sync-session's blob-cache assertions.
pub(super) fn fake_idb_helper(rig: &Rig) -> bool {
    matches!(rig.name, "sync-session" | "blobcache")
}
/// Exact-pin predicate for the reviewed home-inspector rig: its one
/// `new Function(...)` is replaced by a blob-module import of the same
/// function text, since the worker's CSP refuses eval.
pub(super) fn home_inspector(rig: &Rig) -> bool {
    rig.name == "home-inspector" && rig.pin == "a21f02eecee8f070bc8215a396c6af438215badebd5fde1a6f5427617c56252c"
}
/// Exact-pin capability for the two reviewed timezone rigs that change
/// `process.env.TZ` in-process and then read Date's local getters or construct
/// local component Dates. Only these complete original entries see the live
/// TZ binding and the Date local-time bridge.
pub(super) fn mutable_timezone(rig: &Rig) -> bool {
    matches!(
        (rig.name, rig.pin),
        (
            "dash-dates",
            "fe3c9fce525a30045cd31fc2c641d1fbd02bb1d159778c306c0094e4632c58f9"
        ) | (
            "spaces-rust-query",
            "42848560dbdb6c6ec95d56b620171474d6b6021966d4e3f7eec99b651489fb1d"
        )
    )
}
/// Exact-pin completion for the reviewed `spaces-rust-query` rig: it counts
/// `checks` beside throwing `assert.deepStrictEqual`/`assert.ok` calls, with no
/// `failures` lexical counter. Completion requires the worker's own assertion
/// count to equal `checks` exactly.
pub(super) fn strict_assert_counter(rig: &Rig) -> bool {
    rig.name == "spaces-rust-query"
        && rig.pin == "42848560dbdb6c6ec95d56b620171474d6b6021966d4e3f7eec99b651489fb1d"
}
/// Exact-pin capability for the reviewed extension i18n rig: its own catalog
/// loader replaces `fetch` in-process, while networking itself stays forbidden.
pub(super) fn fetch_replaceable(rig: &Rig) -> bool {
    rig.name == "webext-i18n-runtime"
        && rig.pin == "a5444ec07f793e2e60980e65f5e046d720e75587cf9b675a0a5188d5b6d60024"
}
/// Exact-pin assertion-only completion: the rig has no lexical counters, only
/// throwing `node:assert/strict` calls counted by the worker bridge.
pub(super) fn assert_only_completion(rig: &Rig) -> bool {
    fetch_replaceable(rig)
}
/// Exact-pin capability for the blobcache rig: its reviewed adaptation imports
/// the shipped blobs module through the literal `?tab=N` queries the original
/// builds at runtime, so esbuild lists each query as its own bundle input of
/// the same file. The input audit resolves such a name to the real file and
/// still checks its bytes; no other query is admitted.
pub(super) fn tab_query_copies(rig: &Rig) -> bool {
    blobcache(rig)
}
/// Exact-pin companion for the blobcache rig: its reviewed `new IDBFactory()`
/// fresh-profile calls become a reset of the same in-memory shape, and the
/// bare `indexedDB` identifier the shipped version-1 opener reads is bound to
/// that shape as well.
pub(super) fn fake_idb_factory(rig: &Rig) -> bool {
    blobcache(rig)
}
/// Reviewed global IndexedDB bridge: these two complete original entries import
/// `fake-indexeddb/auto` as their first statement; the reviewed adaptation swaps
/// exactly that import for the in-memory IndexedDB shape the worker carries,
/// leaving every other original byte unchanged.
pub(super) fn fake_idb_global(rig: &Rig) -> bool {
    matches!(
        (rig.name, rig.pin),
        (
            "autosave",
            "66ee8f2c56c04395d2d9538ba32381e77a38cd8e6c411556c56494c91b61dc26"
        ) | (
            "store-backstop",
            "e6d1cf8ff04f8fa78cadd6e1dff575cf87393792968692c5775403ee6e46438a"
        )
    )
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
        "dash-xlsx-style-overlay"
        | "dash-xlsx-independent"
        | "dash-session-replace"
        | "dash-xlsx-package"
        | "dash-xlsx-roundtrip"
        | "dash-xlsx-edits" => &["scripts/fixtures/dash-excel-independent.xlsx"],
        "type-docx-import-fixtures" => &["scripts/fixtures/type-docx-python.docx"],
        _ => &[],
    }
}
pub(super) fn binary_fs(rig: &Rig) -> bool {
    !binary_reads(rig).is_empty()
}
/// Reviewed closed base64 Buffer bridge: all migration-43 rigs reach only
/// `Buffer.from(bytes)` and `Buffer.from(text,'base64')` with
/// `toString()`/`toString('base64')`, audited and re-checked by Rust.
/// Reviewed combination of the closed base64/equals Buffer profile and the
/// default `node:assert` shim: these two complete rigs use only `Buffer.from`
/// / `toString('base64')` / `equals` and standard strict assertions.
pub(super) fn combined_buffer_assert(rig: &Rig) -> bool {
    matches!(
        rig.name,
        "dash-xlsx-package"
            | "dash-xlsx-metadata"
            | "dash-rust-formula"
            | "talk-rust-text"
            | "draw-rust-routing"
    )
}
/// Reviewed Node-compatible comparison of enumerable own accessors in the
/// default assertion shim, needed by type-rust-math's accessor-count checks.
pub(super) fn assert_accessors(rig: &Rig) -> bool {
    rig.name == "type-rust-math"
}
pub(super) fn byte_buffer(rig: &Rig) -> bool {
    matches!(
        rig.name,
        "convert/media"
            | "slides-font-weight"
            | "sync-session"
            | "dash-xlsx-drawings"
            | "dash-xlsx-package"
            | "dash-xlsx-metadata"
            | "dash-xlsx-roundtrip"
            | "dash-xlsx-edits"
            | "link"
            | "type-canon"
            | "packs"
            | "dash-rust-formula"
            | "identityport"
            | "talk-rust-text"
            | "draw-rust-routing"
    )
}
/// Reviewed default-import assertion bridge. These five complete original mail
/// rigs import `node:assert` (or `node:assert/strict`) and reach only
/// `assert.deepStrictEqual`/`assert.ok` inside their own try/catch comparison
/// helpers; the shim is the already-reviewed script-rig assertion capability,
/// and its calls are counted by the worker without replacing the rig's own
/// `checks`/`failures` counters.
pub(super) fn assert_module(rig: &Rig) -> bool {
    matches!(
        rig.name,
        "mail-callayout"
            | "mail-ical"
            | "mail-mime"
            | "mail-model"
            | "mail-thread"
            | "dash-xlsx-independent"
            | "form-rust-runtime"
            | "dash-session-replace"
            | "spaces-save-revisions"
            | "dash-xlsx-package"
            | "dash-xlsx-metadata"
            | "type-rust-math"
            | "type-rust-pagination"
            | "dash-rust-pivot"
            | "rust-apps"
            | "mail-grants"
            | "dash-rust-formula"
            | "spaces-rust-runtime"
            | "spaces-rust-query"
            | "webext-i18n-runtime"
            | "talk-rust-text"
            | "draw-rust-routing"
            | "spaces-rust-calc"
            | "mail-rust-search"
    )
}
/// Exact-pin predicate for the reviewed blobcache rig.
pub(super) fn blobcache(rig: &Rig) -> bool {
    rig.name == "blobcache" && rig.pin == "73bbc2febe2dae32aadefb7ec9fbb9168751ab0f3621a7a284a618ecfb9af820"
}
/// Exact-pin predicate for the reviewed spaces-agent rig.
pub(super) fn spaces_agent(rig: &Rig) -> bool {
    rig.name == "spaces-agent"
        && rig.pin == "6d9b18c0c3b129001c4f9e0cc0380710c3fcbacbe89814ec02eafc2e98571dda"
}
/// Exact-pin capability: `assert.throws` on the reviewed strict assertion
/// shim, used only with a constructor, a validator function or a RegExp.
pub(super) fn assert_throws(rig: &Rig) -> bool {
    matches!(rig.name, "spaces-rust-calc" | "mail-rust-search")
}
/// Exact-pin closed Buffer capability for the `mail-grants` custody rig.
pub(super) fn grants_buffer(rig: &Rig) -> bool {
    rig.name == "mail-grants"
        && rig.pin == "ffe8585eacb33e7a713ca0e0e80182c86fc3ef79111cb1961722617ef7bd3c08"
}
/// Exact-pin closed SHA-256 capability for the `form-box` rig.
pub(super) fn formbox_hash(rig: &Rig) -> bool {
    rig.name == "form-box"
        && rig.pin == "6ed6d540b3d5b55118d57bfc675138f593ef0708b90e40ced4c0e8bce72f18b7"
}
/// Exact-pin closed SHA-256 capability for the `apphash` fingerprint rig: the
/// same audited bridge backs its single helper call, and the payload module's
/// inflate/pack Buffer uses are reviewed shapes off the hashed path.
pub(super) fn apphash_hash(rig: &Rig) -> bool {
    rig.name == "apphash"
        && rig.pin == "91864cdbfdf2e14d55e709b5ec2de2b26a67b5860cdc42d33ae571d99af06d23"
}
/// Exact-pin bounded virtual temp filesystem for the `publish-gate` rig: the
/// reviewed run builds a published-tree fixture with mkdir/write and walks it,
/// all inside the one audited marker directory.
pub(super) fn temp_fs(rig: &Rig) -> bool {
    (rig.name == "publish-gate"
        && rig.pin == "42d7c9612ed908070b54c31ded28dd4662e15ab22652d6c6ccea15714a1901f4")
        || people_tiers(rig)
        || disk_change(rig)
}
/// Exact-pin closed mutant-blob capability for the disk-change rig: the
/// reviewed copies of save.ts are served as pre-transformed modules behind
/// the virtual temp filesystem, over a blob graph of the kernel sources.
pub(super) fn disk_change(rig: &Rig) -> bool {
    rig.name == "disk-change"
        && rig.pin == "d1752951907fc1940c32d9a4a56ee194f96b27058af3c32030f89c4ce4e13ffd"
}
/// Exact-pin audited missing-`src` stat for the offline policy rig: its app
/// discovery probes every top-level directory for a `src/` child and catches
/// ENOENT. The missing paths are declared explicitly, never inferred.
pub(super) fn offline_stat_missing_probes() -> &'static [&'static str] {
    OFFLINE_STAT_MISSING_PROBES
}
pub(super) fn offline_stat_missing(rig: &Rig) -> bool {
    rig.name == "offline"
        && rig.pin == "096e613d409e66893322b2b91eab82fc43cbd1886511f1c879f4a65d6e5b2d33"
}
pub(super) const OFFLINE_STAT_MISSING_PROBES: &[&str] = &[
    "AGENTS.md/src",
    "CHANGELOG.md/src",
    "CLAUDE.md/src",
    "CONTRIBUTING.md/src",
    "LICENSE/src",
    "README.md/src",
    "SECURITY.md/src",
    "THIRD_PARTY_NOTICES.md/src",
    "deploy/src",
    "docs/src",
    "home/src",
    "plugins/src",
    "runtime/src",
    "schema/src",
    "scripts/src",
    "server/src",
    "site-src/src",
    "tools/src",
];
/// Exact-pin closed mutant-blob capability for the People tiers rig: the
/// reviewed copies of vouchstate.ts are served as pre-transformed modules
/// behind the virtual temp filesystem.
pub(super) fn people_tiers(rig: &Rig) -> bool {
    rig.name == "slides-people-tiers"
        && rig.pin == "ead3ff6f60d788ed10247206cab39ff4f1907bbc2a52753856f846de6a243ca9"
}
/// Exact-pin closed SHA-256 capability for the `doc-index` rig.
pub(super) fn docindex_hash(rig: &Rig) -> bool {
    rig.name == "doc-index"
        && rig.pin == "cfffa4272dec186e2e07aacb38ec8c3a5f716bf8223d9ad46a776797c3bdac3b"
}
/// Exact-pin closed lenient base64url Buffer capability for `form-seal`.
pub(super) fn seal_buffer(rig: &Rig) -> bool {
    rig.name == "form-seal"
        && rig.pin == "60f3a8800aabb90aa879fb4c87f9f5a41746d8ecb4850bf2187d30a833f54b41"
}
/// Exact-pin closed ECDSA P-256 verify capability for `gate1`.
pub(super) fn gate1_crypto(rig: &Rig) -> bool {
    rig.name == "gate1"
        && rig.pin == "dbbc8a7f078a5c4811f76547b800ccbce98146cb768e367b03e6ed23ddd043cb"
}
/// Exact-pin closed SHA-256 + Buffer capability for `roster`.
pub(super) fn roster_crypto(rig: &Rig) -> bool {
    rig.name == "roster"
        && rig.pin == "17453f8ba3cb784bd500a07060e9ac65ce9bf6d5eb6fa6f1e9ab46ad5fcf8370"
}
/// Exact-pin empty CSS loader acknowledgement for the two spaces Markdown
/// conformance rigs whose pinned kernel module graphs import two `.css` files.
pub(super) fn spaces_css_loader(rig: &Rig) -> bool {
    matches!(
        rig.name,
        "spaces-md-strict" | "spaces-roundtrip" | "spaces-trail"
    ) && matches!(
        rig.pin,
        "0b18b14065d2dcb9de928b0c8eeb2cf08bf0ace16a309e59b395a364b74c1a3f"
            | "dc00b8e80bb6aa8d55127987721ae317e0275c34c4ea2deffdf99ad809e76143"
            | "a24e8212033d91a91c6ca0ea6260f176dcc93e2c7aa8624b7a99dd9a9f4dd6f4"
    )
}
/// Exact-pin acknowledged optional `jsdom` import in `type-font`. The original
/// rig catches import failure and skips its DOM round-trip when jsdom is absent;
/// the native bundle resolves the bare specifier to a module with no `JSDOM`
/// export, following the exact same skip path.
pub(super) fn type_font_jsdom(rig: &Rig) -> bool {
    rig.name == "type-font"
        && rig.pin == "62bb9c5c16aed49cdcb143ffa92742e6a0553b872955526d4c6145106b497302"
}
/// Exact-pin capability: the slides-links rig's reviewed gate probe runs the
/// same pinned `sanitizeElement` directly instead of bundling it with esbuild
/// and executing the bundle under Node.
pub(super) fn slides_links_probe(rig: &Rig) -> bool {
    rig.name == "slides-links"
        && rig.pin == "f105aa813b50552c11d7e40e1c8995049c5088661edca3e66c8877a560056751"
}
/// Exact-pin capability: the css-balance rig reads its reviewed tracked-
/// stylesheet listing and canonical repo root from the reviewed injection
/// instead of spawning `git ls-files` and deriving the root from its entry URL.
pub(super) fn css_balance(rig: &Rig) -> bool {
    rig.name == "css-balance"
        && rig.pin == "740b322ab74a1530c86b1be64cf26adb6166603c00c2af321b170af4054bf1da"
}
/// Exact-pin capability: the spaces rust-runtime differential rig's reviewed
/// unavailable-engine subprocess probe is removed; the compatibility fallback
/// it proves is the same lazy path the rig already exercises in-process.
pub(super) fn spaces_rust_runtime(rig: &Rig) -> bool {
    rig.name == "spaces-rust-runtime"
        && rig.pin == "973ea0b8dfb66895efeca88de157c7c8f0edd33c17230f5f81c77bd4fe040098"
}
/// Exact-pin capability: the talk rust-text differential rig's reviewed
/// unavailable-engine subprocess probe is removed; the compatibility fallback
/// it proves is the same refusal path the rig already exercises in-process.
pub(super) fn talk_rust_text(rig: &Rig) -> bool {
    rig.name == "talk-rust-text"
        && rig.pin == "d5356f9ae4470c74c800b3fb54b6cb027ba0298e16f03e13b4f72cdfad6d4a78"
}
/// Exact-pin predicate for the reviewed draw-rust-routing rig.
pub(super) fn draw_rust_routing(rig: &Rig) -> bool {
    rig.name == "draw-rust-routing" && rig.pin == "a65f98f0dec604d750f454c7d355065ac923447b14d3ccb5e1416dc119d7958f"
}
/// Exact-pin predicate for the reviewed spaces-rust-calc rig.
pub(super) fn spaces_rust_calc(rig: &Rig) -> bool {
    rig.name == "spaces-rust-calc" && rig.pin == "cc9a532765c5f57107f0c66a5677d57bb2e9da69b457594047b41c76d8db52cf"
}
/// Exact-pin predicate for the reviewed mail-rust-search rig.
pub(super) fn mail_rust_search(rig: &Rig) -> bool {
    rig.name == "mail-rust-search" && rig.pin == "1c40599e6dc9fd4cf2e160b7f768a19deb33dae1e67e2b367b476d2e48554590"
}
/// Exact-pin acknowledged dead `--browser` branch in `dash-rust-formula`.
pub(super) fn guarded_browser_branch(rig: &Rig) -> bool {
    rig.name == "dash-rust-formula"
        && rig.pin == "3bc520a24f8645bb878aaffb7ff9a4ecb39f50aee05c7f7a62036c5d44a20891"
}
/// Reviewed Node event-loop profile: real timers and the original Node global
/// shape, with a manual completion that waits for the timer queue to idle.
/// Exact-pin audit transport ceiling for rigs whose complete byte evidence
/// exceeds the default 1 MiB budget. All events remain fully Rust-verified.
/// Exact-pin capability: the original rig calls `path.resolve` only on an
/// absolute base from `fileURLToPath(import.meta.url)`, where it equals the
/// reviewed `join` normalization. No CWD-relative resolution is admitted.
pub(super) fn path_resolve(rig: &Rig) -> bool {
    matches!(
        rig.pin,
        "ad5850a28e69dfa07a774c561d5840571a93cbb1587d179d1d0cc73b7b291da4"
            | "fc2f85d78a70e7beb014f0837efecf78bad49bd82acea1e14707894a07ff0ed9"
            | "57cdc470b8303101a19f8c1a4e50facd6a7857fac142ac331255b36883cf984c"
    )
}
/// Exact-pin capability: the original statement rig branches on
/// `process.versions.unicode` against its own frozen Unicode 17.0 table.
pub(super) fn versions_unicode(rig: &Rig) -> Option<&'static str> {
    (rig.pin == "4ac54474e8658b05cdcb425784c29457ba16e5c5b6f189fa2049f31e20edc6ce")
        .then_some("17.0")
}
pub(super) fn audit_bytes_limit(rig: &Rig) -> usize {
    if people_tiers(rig) || disk_change(rig) {
        // Forty-nine audited temp writes each carry their full content hex.
        return 4 * 1024 * 1024;
    }
    match rig.pin {
        "f2527b0f04529f866744da3944fce38030c7c46ff74e2b2dad7efcbf7598a363" => 4 * 1024 * 1024,
        "3bc520a24f8645bb878aaffb7ff9a4ecb39f50aee05c7f7a62036c5d44a20891"
        | "6ed6d540b3d5b55118d57bfc675138f593ef0708b90e40ced4c0e8bce72f18b7"
        | "dbbc8a7f078a5c4811f76547b800ccbce98146cb768e367b03e6ed23ddd043cb"
        | "17453f8ba3cb784bd500a07060e9ac65ce9bf6d5eb6fa6f1e9ab46ad5fcf8370"
        | "d5356f9ae4470c74c800b3fb54b6cb027ba0298e16f03e13b4f72cdfad6d4a78"
        | "a65f98f0dec604d750f454c7d355065ac923447b14d3ccb5e1416dc119d7958f" => 8 * 1024 * 1024,
        _ => 1024 * 1024,
    }
}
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
        | "disk-change"
        | "dash-store"
        | "ui-tooltip"
        | "docstore"
        | "sync-inbound-docfields"
        | "sync-show"
        | "sync-snapshot-collab"
        | "sync-spaces-session"
        | "dash-snapshot-collab"
        | "dash-sync-inbound"
        | "dash-xlsx-drawings"
        | "webext-saveas"
        | "blobs"
        | "return-gate"
        | "dash-share"
        | "origin-overrides"
        | "dash-xlsx-independent"
        | "dash-session-replace"
        | "dash-xlsx-roundtrip"
        | "dash-save-revisions"
        | "spaces-save-revisions"
        | "dash-surfaces"
        | "dash-xlsx-edits"
        | "file-handle"
        | "spaces-copytiers"
        | "spaces-invite"
        | "packs"
        | "form-box"
        | "spaces-undo"
        | "spaces-gantt"
        | "spaces-journal"
        | "spaces-md-strict"
        | "spaces-roundtrip"
        | "spaces-trail"
        | "docstore-port"
        | "identityport"
        | "type-docx-import-fixtures" => Some(15_000),
        "sync-keyproof" | "sync-session" => Some(60_000),
        "blobcache" => Some(60_000),
        "home-inspector" => Some(60_000),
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
            | "slides-starterdeck"
            | "type-fields"
            | "type-move"
            | "type-restore-gate"
            | "type-track"
            | "type-store"
            | "docstore"
            | "sync-inbound-docfields"
            | "sync-keyproof"
            | "sync-session"
            | "sync-show"
            | "sync-snapshot-collab"
            | "sync-spaces-session"
            | "type-embed"
            | "spaces-rust-calc"
            | "type-rust-math"
            | "type-rust-pagination"
            | "spaces-save-revisions"
            | "type-share"
            | "type-compare"
            | "rust-apps"
            | "type-live"
            | "slides-tokens"
            | "type-font"
            | "spaces-rust-query"
    )
}
/// Exact-pin acknowledgement of two identical reviewed TypeScript hook
/// registrations in one complete original entry (the second inside a branch).
pub(super) fn ts_hooks_double(rig: &Rig) -> bool {
    rig.name == "slides-tokens"
        && rig.pin == "ebc137efea86c851fcb994cbc6369e67ac7c52ebf40a7e57eb0b9db8497dd46a"
}
/// Exact-pin acknowledgement of the single reviewed esbuild
/// `suspicious-nullish-coalescing` diagnostic in `type-live`.
pub(super) fn benign_esbuild_warning(rig: &Rig) -> bool {
    rig.name == "type-live"
        && rig.pin == "45a93de38c47ac70901bfddd260e8de54add2413430f58d6aea9f34ba1bb7209"
}
/// Exact-pin closed catalog bridge: the `type-i18n` rig's reviewed dynamic
/// `Function` evaluation of generated catalog literals is supplied from the
/// parsed pinned snapshot bytes instead.
pub(super) fn type_i18n_catalogs(rig: &Rig) -> bool {
    rig.name == "type-i18n"
        && rig.pin == "0d70e1a4c5492968953e855f0155c4feacdea9ef493077fcf00550f72cc7918d"
}
/// Exact-pin frozen `process.argv`: the `i18n-coverage` gate branches only on
/// `--packs-min`/`--quiet` flags the reviewed run never supplies; the define
/// freezes argv to the empty default.
pub(super) fn argv_freeze(rig: &Rig) -> bool {
    rig.name == "i18n-coverage"
        && rig.pin == "5991b893b6cb54ebb15997e684e556af480ebd1b71058d302796463a4fc6e8e1"
}
pub(super) fn css_hooks(rig: &Rig) -> bool {
    matches!(
        rig.name,
        "dash-snapshot-collab"
            | "dash-sync-inbound"
            | "dash-actions"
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
            | "dash-share"
            | "dash-save-revisions"
            | "dash-recovery"
            | "dash-surfaces"
            | "dash-xlsx-edits"
            | "dash-spill"
            | "dash-rust-pivot"
            | "dash-about"
            | "dash-canvas"
            | "dash-cellprops"
            | "dash-chart"
            | "dash-comments"
            | "dash-filter"
            | "dash-functions"
            | "dash-panels"
            | "dash-pivot"
            | "dash-pivotfields"
            | "dash-print"
            | "dash-sql"
            | "dash-story"
            | "dash-tabs"
            | "dash-dates"
    )
}
/// Exact-pin CSS `resolve` hook declaration: `dash-rust-pivot` uses a single
/// `resolve(specifier,ctx,next)` body whose only short-circuit maps `.css` to an
/// empty module. No other rig can select this audited declaration.
pub(super) fn resolve_css_hook(rig: &Rig) -> bool {
    rig.pin == "f86e1d0a9e863ab552d95646735940e13f5c1c66797572c71b5bceb476d3eb4e"
}
pub(super) fn ambient_keys(rig: &Rig) -> &'static [&'static str] {
    match rig.name {
        "webauthn" => &["WEBAUTHN_FIXTURE"],
        "devices" => &["DEVICE_FIXTURE"],
        "spaces-model"
        | "spaces-calc"
        | "spaces-gantt"
        | "spaces-journal"
        | "spaces-trail"
        | "spaces-rust-calc" => &["TZ"],
        "sync-spaces" | "sync-type" => &["SEEDS", "STEPS", "ACTORS", "STRICT"],
        "sync" => &["SEEDS", "SEED_ONLY", "DBG_EL", "STEPS", "ACTORS"],
        "dash-sync" => &[
            "SEEDS",
            "SEED_ONLY",
            "DBG_NODE",
            "DIFF_WIDTH",
            "STEPS",
            "ACTORS",
            "TRACE_ORDER",
            "TRACE_SHAPE",
        ],
        "dash-canvassync" => &["SEEDS", "SEED_ONLY", "STEPS", "DIFF_WIDTH", "ACTORS"],
        "draw-svg" => &["PAGES", "SEED"],
        "docstore-port" | "identityport" => &["BENTO_KERNEL_SRC"],
        "type-docx-import-fixtures" => &["DOCX_FIXTURE_SOURCE_ROOT"],
        "roster" => &["ROSTER_FIXTURE"],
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
/// Exact-pin directories absent from the authenticated tracked-file snapshot
/// that the original rig probes with `readdirSync` inside a try/catch. The
/// adapter emits an audited ENOENT marker rather than a general directory call.
/// Exact-pin `node:crypto` bridge: this rig imports only `webcrypto`, which is
/// the browser's own WebCrypto object captured before the rig's trust-root
/// override. No Node crypto algorithm or key operation is emulated.
pub(super) fn webcrypto(rig: &Rig) -> bool {
    rig.pin == "a7dbc89ec842ccd5b4e5fa2af6e13763196068d699123157d647a311f59abfff"
}
/// Exact-pin Node global shape: Node has no `self`, so `sharedStorageOrigin`
/// sees an opaque `'null'` origin and ignores boot-read channel overrides by
/// default. The rig later replaces `self` with a configurable real origin.
pub(super) fn node_self_origin(rig: &Rig) -> bool {
    rig.pin == "a7dbc89ec842ccd5b4e5fa2af6e13763196068d699123157d647a311f59abfff"
}
pub(super) fn declared_missing_directories(rig: &Rig) -> &'static [&'static str] {
    if rig.pin == "5ca65e58c6354d3963fc8e0377a886fbe83265130c022f73370414c073b7f322" {
        &["type/dist-single"]
    } else {
        &[]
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
pub(super) fn directory_rules(rig: &Rig) -> &'static [super::directories::Rule] {
    use super::directories::Rule;
    match rig.name {
        // The offline policy rig discovers apps by listing the repo root and
        // scanning every `<app>/src` tree for network primitives. The root is
        // listed only; each app's src tree is read recursively for `.ts`.
        "offline" if offline_stat_missing(rig) => &[
            Rule {
                path: ".",
                recursive: false,
                extensions: &[],
            },
            Rule {
                path: "convert/src",
                recursive: true,
                extensions: &["ts"],
            },
            Rule {
                path: "dash/src",
                recursive: true,
                extensions: &["ts"],
            },
            Rule {
                path: "draw/src",
                recursive: true,
                extensions: &["ts"],
            },
            Rule {
                path: "form/src",
                recursive: true,
                extensions: &["ts"],
            },
            Rule {
                path: "kernel/src",
                recursive: true,
                extensions: &["ts"],
            },
            Rule {
                path: "mail/src",
                recursive: true,
                extensions: &["ts"],
            },
            Rule {
                path: "slides/src",
                recursive: true,
                extensions: &["ts"],
            },
            Rule {
                path: "spaces/src",
                recursive: true,
                extensions: &["ts"],
            },
            Rule {
                path: "talk/src",
                recursive: true,
                extensions: &["ts"],
            },
            Rule {
                path: "type/src",
                recursive: true,
                extensions: &["ts"],
            },
        ],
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
        // The coverage gate lists the downloadable language packs to measure.
        "i18n-coverage" => &[Rule {
            path: "slides/src/i18n/packs",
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
        // The identity contract rig sweeps every app source tree to prove no
        // runtime module imports identity.ts outside the gated People panel.
        "identity" => &[
            Rule {
                path: "kernel/src",
                recursive: true,
                extensions: &["ts", "tsx", "js", "mjs", "css"],
            },
            Rule {
                path: "slides/src",
                recursive: true,
                extensions: &["ts", "tsx", "js", "mjs", "css"],
            },
            Rule {
                path: "spaces/src",
                recursive: true,
                extensions: &["ts", "tsx", "js", "mjs", "css"],
            },
            Rule {
                path: "type/src",
                recursive: true,
                extensions: &["ts", "tsx", "js", "mjs", "css"],
            },
            Rule {
                path: "dash/src",
                recursive: true,
                extensions: &["ts", "tsx", "js", "mjs", "css"],
            },
        ],
        // The custody rig enumerates the mail app's top-level TypeScript
        // sources to prove no other way of writing out a grant was added.
        "mail-grants" => &[Rule {
            path: "mail/src",
            recursive: false,
            extensions: &["ts"],
        }],
        // The conformance corpus is enumerated and each case file is read.
        "doc-index" => &[Rule {
            path: "home/fixtures/cases",
            recursive: false,
            extensions: &["html"],
        }],
        "type-chrome" | "type-share" => &[Rule {
            path: "type/src",
            recursive: false,
            extensions: &["ts"],
        }],
        "directory" => &[Rule {
            path: "server/directory/src",
            recursive: false,
            extensions: &["js"],
        }],
        "spaces-model" => &[Rule {
            path: "spaces/src",
            recursive: true,
            extensions: &["ts", "css"],
        }],
        "spaces-copytiers" => &[Rule {
            path: "spaces/src",
            recursive: false,
            extensions: &["ts"],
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
            | "audience-embed"
            | "spaces-copytiers"
            | "spaces-invite"
            | "apphash"
    )
}
pub(super) fn cwd_required(rig: &Rig) -> bool {
    cwd_context(rig) && !matches!(rig.name, "slides-connectors" | "audience-embed" | "apphash")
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
