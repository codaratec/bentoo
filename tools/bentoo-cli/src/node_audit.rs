// SPDX-License-Identifier: MIT
//! Read-only migration inventory. An available native smoke test is never a
//! declaration that hundreds of historical regression rigs have been ported.
#[path = "node_entry_audit.rs"]
mod entrypoints;
use regex::Regex;
use serde_json::{json, Value};
use std::{
    collections::BTreeSet,
    fs, io,
    path::{Path, PathBuf},
};
fn invalid(s: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, s.into())
}
fn files(dir: &Path, out: &mut Vec<PathBuf>) -> io::Result<()> {
    for e in fs::read_dir(dir)? {
        let e = e?;
        let kind = e.file_type()?;
        if kind.is_symlink() {
            return Err(invalid("workflow audit refuses links"));
        }
        if kind.is_dir() {
            files(&e.path(), out)?;
        } else if matches!(
            e.path().extension().and_then(|s| s.to_str()),
            Some("yml" | "yaml")
        ) {
            out.push(e.path());
        }
    }
    Ok(())
}
fn inspect(
    path: &str,
    text: &str,
    commands: &mut Vec<Value>,
    actions: &mut Vec<Value>,
    rigs: &mut BTreeSet<String>,
) {
    let node = Regex::new(r"(?:^|[\s;&|()])(?:node(?:js)?|npm|npx)(?:$|[\s;&|()])").unwrap();
    let rig = Regex::new(r"scripts/test-[A-Za-z0-9_.-]+\.(?:mjs|ts|js)").unwrap();
    let uses = Regex::new(r"^\s*(?:-\s*)?uses:\s*([^\s#]+)").unwrap();
    let mut run_indent = None;
    for (line_no, line) in text.lines().enumerate() {
        let trim = line.trim();
        if trim.starts_with('#') || trim.is_empty() {
            continue;
        }
        let indent = line.len() - line.trim_start().len();
        if let Some(c) = uses.captures(line) {
            let action = c[1].trim_matches(['\'', '"']);
            if !action.starts_with("./") && !action.starts_with("docker://") {
                actions.push(json!({"path":path,"line":line_no+1,"action":action,"classification":if action.starts_with("actions/"){"runner-node-action"}else{"external-action-needs-runtime-review"}}));
            }
        }
        if run_indent.is_some_and(|n| indent <= n) {
            run_indent = None;
        }
        let body = if trim.starts_with("run:") || trim.starts_with("- run:") {
            let value = trim.split_once("run:").unwrap().1.trim();
            if matches!(value, "|" | ">" | "|-" | ">-" | "|+" | ">+") {
                run_indent = Some(indent + usize::from(trim.starts_with("- ")) * 2);
                ""
            } else {
                value
            }
        } else if run_indent.is_some() {
            trim
        } else {
            continue;
        };
        for r in rig.find_iter(body) {
            rigs.insert(r.as_str().to_owned());
        }
        if node.is_match(body) {
            // The denial fixture intentionally calls a Rust executable named
            // node. Keep it visible, but do not count it as a Node dependency.
            let denial =
                body.starts_with("if node --version; then") && body.contains("Node denial fixture");
            commands.push(json!({"path":path,"line":line_no+1,"kind":if denial{"native-denial-probe"}else{"legacy-node-command"}}));
        }
    }
}
fn rust_gate_scope() -> Value {
    json!({
        "admitted_scope":"only exact reviewed individual or whole five-phase Rust gate recipes",
        "suites":["cli-fmt","cli-clippy","runtime","ci-core"],
        "execution_status":"not executed by the static inventory",
        "ci_core":{"original_phase_count":5,"complete_recipe_required":true,"cli_test_threads":2,"clippy":"all-targets with -Dwarnings"},
        "runtime_workspace":{"manifest":"runtime/Cargo.toml","workspace_argument_required":true,"required_actual_rustdoc_test_calls":9,"zero_example_doc_calls_must_execute":true},
        "generic_cargo_credit":false,
        "generic_shell_credit":false,
        "other_workspace_variant_credit":false,
        "other_compound_variant_credit":false,
        "unix_nested_execution":"blocked pending inherited lease contract",
        "release_eligible":false
    })
}
fn directory_devvars_scope() -> Value {
    json!({
        "originals":["server/directory/lever.mjs:devvars","server/directory/logkeys.mjs:mintLogKeys"],
        "admitted_scope":"complete local TEST devvars branch and its mintLogKeys helper",
        "required_arguments":["--out","--key"],
        "key_policy":"fresh throwaway credentials only; no implicit key discovery; existing secret outputs are never read or replaced",
        "output_policy":"two explicitly selected CREATE_NEW private files; individual sync and verification, not a multi-file atomic or crash-recovery guarantee",
        "path_boundary":"existing direct parents and normal local-disk paths; unsafe aliases, links/reparse points and dot components are refused",
        "original_regression_scope":"devvars helper assertions only, not the entire directory lever rig",
        "execution_status":"not executed by the static inventory",
        "whole_lever_credit":false,
        "keygen_credit":false,
        "drill_or_directory_operation_credit":false,
        "logkeys_cli_credit":false,
        "worker_development_or_deployment_credit":false,
        "historical_test_count_credit":false,
        "sweep_eligible":false,
        "release_eligible":false
    })
}
fn guestbook_archive_scope() -> Value {
    json!({
        "originals":["scripts/guestbook-archive-pull.mjs"],
        "admitted_scope":"complete original single-status-list archive pull flow with bounded native transport and retained local write evidence",
        "required_arguments":["--base","--admin-key","--out"],
        "origin_policy":"explicit HTTPS origin or literal loopback HTTP origin; no production default or implicit admin-key discovery",
        "transport_limits":{"status_bytes":1048576,"archive_bytes":16777216,"batch_bytes":134217728,"archive_names":4096,"request_seconds":30,"redirects":20},
        "credential_boundary":"cross-origin redirects are refused; no Bearer credential forwarding or credential logging",
        "pagination":"one status list, matching the original; no pagination proof",
        "duplicate_new_names":"fetched and written again; the initial existing-name snapshot is not updated",
        "per_archive_http_failure":{"behavior":"continue","command_exit_code":0,"allAvailableMirrored":false},
        "existingBytesVerified":false,
        "preexisting_files":"initially present archive names are skipped without verifying their bytes",
        "allAvailableMirrored_boundary":"even a true command result does not verify preexisting archive bytes",
        "write_evidence":"bounded retained candidates, prior references and intent; uncertain local writes fail with retained evidence, not a whole-batch transaction or automatic recovery",
        "execution_status":"not executed by the static inventory",
        "reseed_credit":false,
        "guestbook_daemon_credit":false,
        "worker_development_or_deployment_credit":false,
        "historical_test_count_credit":false,
        "sweep_eligible":false,
        "release_eligible":false
    })
}
fn operational_tools(mut report: Value) -> Value {
    report["native_tooling"].as_array_mut().unwrap().extend([
        json!("directory-lever"),
        json!("guestbook-reseed"),
        json!("directory-logkeys"),
        json!("worker-dev"),
        json!("test-save-browser"),
        json!("test-slides-audience-gate-browser"),
        json!("test-slides-backslash-browser"),
        json!("test-slides-table-radius-browser"),
        json!("test-slides-sidebar-drop-end-browser"),
        json!("test-slides-steady-chrome-browser"),
        json!("test-slides-scrub-coverage-browser"),
        json!("test-slides-press-handoff-browser"),
        json!("test-slides-segmented-browser"),
        json!("test-slides-handles-browser"),
        json!("test-slides-help-sheet-browser"),
        json!("test-slides-copy-browser"),
        json!("test-slides-laser-release-browser"),
        json!("test-slides-select-tool-browser"),
        json!("test-slides-figma-paint-browser"),
        json!("test-slides-paste-position-browser"),
        json!("test-slides-inspector-tabs-browser"),
        json!("test-slides-inspector-look-browser"),
        json!("test-slides-ux-craft-browser"),
        json!("test-slides-polish3-browser"),
        json!("test-slides-ux-morph-browser"),
        json!("test-slides-ux-brand-browser"),
        json!("test-slides-components-browser"),
        json!("test-slides-ux-inspector-browser"),
        json!("test-slides-paint-browser"),
        json!("test-slides-insert-tools-browser"),
        json!("test-slides-ux-canvas-browser"),
        json!("test-slides-notes-pane-browser"),
        json!("test-dash-chrome-browser"),
        json!("test-dash-gestures-browser"),
        json!("test-dash-firstrun-browser"),
        json!("test-form-password-browser"),
        json!("test-draw-png-browser"),
        json!("test-type-sealed-browser"),
        json!("test-dash-sealed-browser"),
        json!("test-slides-sealed-guards-browser"),
        json!("test-spaces-sealed-browser"),
        json!("test-dash-pivotchart-browser"),
        json!("test-type-password-browser"),
        json!("test-type-printframe-browser"),
        json!("test-mail-invite-browser"),
        json!("test-mail-outgoing-browser"),
        json!("test-mail-calendar-browser"),
        json!("test-dash-xlsx-canvas-browser"),
        json!("test-slides-css-egress-browser"),
        json!("test-mail-reader-browser"),
        json!("test-slides-chrome-polish-browser"),
        json!("test-type-fuzz-browser"),
        json!("test-signin-host-browser"),
        json!("test-mail-cache-browser"),
        json!("test-slides-people-tiers-browser"),
        json!("test-slides-disk-change-browser"),
        json!("test-slides-copy-slides-browser"),
        json!("test-slides-shift-select-browser"),
        json!("test-slides-minimal-doc-browser"),
        json!("test-slides-caret-ring-browser"),
        json!("test-slides-shortcuts-ui-browser"),
        json!("test-slides-topbar-stable-browser"),
        json!("test-slides-table-nostyle-browser"),
        json!("test-slides-sidebar-click-browser"),
        json!("test-slides-preview-tiers-browser"),
        json!("test-slides-font-lifecycle-browser"),
        json!("test-slides-scrub-browser"),
        json!("test-slides-import-link-browser"),
        json!("test-slides-connectors-browser"),
        json!("test-slides-recovery-off-browser"),
        json!("test-slides-font-weight-browser"),
        json!("test-slides-save-recovery-browser"),
        json!("test-slides-swatch-egress-browser"),
        json!("test-slides-reveal-preview-browser"),
        json!("test-slides-code-fence-browser"),
        json!("test-slides-ghost-cut-browser"),
        json!("test-slides-color-popover-browser"),
        json!("test-slides-booleans-browser"),
        json!("test-slides-topbar-browser"),
        json!("test-slides-math-morph-browser"),
        json!("test-slides-measure-browser"),
        json!("test-slides-save-copy-browser"),
        json!("test-slides-people-keyproof-browser"),
        json!("test-slides-share-pop-phone-browser"),
        json!("test-slides-speaker-links-browser"),
        json!("test-slides-encrypted-open-browser"),
        json!("test-slides-svg-export-browser"),
        json!("test-slides-lock-browser"),
        json!("test-slides-hud-browser"),
        json!("test-slides-typewriter-browser"),
        json!("test-slides-frame-drop-browser"),
        json!("test-slides-doc-layout-browser"),
        json!("test-slides-sealed-title-browser"),
        json!("test-slides-frames-browser"),
        json!("test-slides-render-fixes-browser"),
        json!("test-slides-menus-ia-browser"),
        json!("test-slides-export-section-browser"),
        json!("test-slides-layer-groups-browser"),
        json!("test-slides-speaker-layout-browser"),
        json!("test-slides-chrome-rulings-browser"),
        json!("test-slides-fields-browser"),
        json!("test-slides-finish-browser"),
        json!("test-slides-ui-fixes-browser"),
        json!("test-chart-tooltip-browser"),
        json!("test-image-style-browser"),
        json!("test-dash-colours-browser"),
        json!("test-dash-attrs-browser"),
        json!("test-dash-gate-browser"),
        json!("test-type-cantopen-browser"),
        json!("test-dash-dates-browser"),
        json!("test-dash-rust-filter-browser"),
        json!("test-spaces-encrypted-browser"),
        json!("test-dash-entryparse-browser"),
        json!("test-dash-rust-pivot-browser"),
        json!("test-live-edit-styles-browser"),
        json!("test-spaces-rust-calc-browser"),
        json!("test-type-reopen-browser"),
        json!("test-spaces-rust-query-browser"),
        json!("test-type-sinks-browser"),
        json!("test-dash-fields-browser"),
        json!("test-type-rust-pagination-browser"),
        json!("test-type-fields-browser"),
        json!("test-dash-panel-context-browser"),
        json!("test-slides-inspector-scrub-browser"),
        json!("test-slides-pick-layer-browser"),
        json!("test-type-rust-math-browser"),
        json!("test-spaces-fields-browser"),
        json!("test-slides-inspector-fixes-browser"),
        json!("test-slides-morph-render-browser"),
        json!("test-dash-rust-formula-browser"),
        json!("test-rust-runtime-browser"),
        json!("test-csp-boot-browser"),
        json!("test-svgsafe-policy-browser"),
        json!("test-spaces-recovery-browser"),
        json!("test-talk-boot-browser"),
        json!("test-rust-suite-browser"),
        json!("test-mail-i18n-browser"),
        json!("test-qr-page-browser"),
        json!("test-mail-rust-search-browser"),
        json!("test-mail-boot-browser"),
        json!("test-mail-reader-local-browser"),
        json!("test-draw-boot-browser"),
        json!("test-draw-rust-routing-browser"),
        json!("test-disk-change-browser"),
        json!("test-talk-rust-text-browser"),
        json!("test-mail-rust-mime-browser"),
        json!("test-mail-sanitize-browser"),
        json!("test-slides-agent-reads-browser"),
        json!("test-type-docx-browser"),
        json!("test-css-balance"),
        json!("test-slides-hint-keys"),
        json!("test-apphash"),
        json!("test-spaces-size"),
        json!("test-i18n-coverage"),
        json!("test-i18n-dead-keys"),
        json!("test-slides-i18n-literals"),
        json!("test-doc-index"),
        json!("test-origin-overrides"),
        json!("test-branding"),
        json!("test-anim-inline"),
        json!("test-return-gate"),
        json!("test-blobs"),
        json!("test-enc-title"),
        json!("test-maths-coverage"),
        json!("test-webext-i18n-runtime"),
        json!("test-store-backstop"),
        json!("test-zip-bomb"),
        json!("test-code-palette"),
        json!("test-type-i18n"),
        json!("test-check-ios-release-history"),
        json!("test-form-i18n"),
        json!("test-home-android-probe-excluded"),
        json!("test-seal-gate"),
        json!("test-suite-preview"),
        json!("test-media-autoplay"),
        json!("test-home-launch"),
        json!("test-shell-unsupported-notice-browser"),
        json!("test-shell-loader-published-browser"),
        json!("test-shell-standalone"),
        json!("test-publish-gate"),
        json!("test-home-web-out"),
        json!("test-home-web-apex-crawl"),
        json!("test-home-inspector"),
        json!("test-release-history"),
    ]);
    report["native_tooling_boundaries"]["directory-lever"] = json!({
        "original":"server/directory/lever.mjs",
        "admitted_scope":"keygen and documented open/run/close CLI operations; original dry default, plan-before-run, resume cursor, pagination and exit codes 0/1/2/3",
        "production_engine":"Rust P-256/SHA-256/P1363 with OS nonces; native bounded HTTP",
        "keygen":"explicit new private file only; existing keys are never overwritten",
        "date_admission":"unsigned epoch milliseconds or supported valid Gregorian ISO with explicit timezone/date-only; non-ISO, local-time and invalid-calendar forms refused",
        "response_admission":"ordinary serde_json values only; valid JSON with non-finite numbers or lone UTF-16 surrogates is explicitly refused, never reported as the original malformed-JSON fallback",
        "transport_boundary":"explicit HTTP(S) endpoint without credentials/query/fragment, no redirects or retries, 30-second request and 1MiB response limits",
        "original_regression_scope":"normal lever CLI and keygen; not the complete directory server or drill rig",
        "execution_status":"not executed by the static inventory",
        "drill_credit":false,"worker_development_credit":false,"live_operation_credit":false,"historical_test_count_credit":false,"historical_sweep_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["guestbook-reseed"] = json!({
        "original":"scripts/reseed-guestbook.mjs",
        "admitted_scope":"complete explicit-input public GET, appHash idempotence, full-document re-shell, dry and authenticated seed PUT flow",
        "production_engine":"Rust; GET carries no admin credential; PUT restricted to the same origin seed route and method-preserving redirects",
        "inputs":"explicit origin, admin-key file and fresh shell; no production/key discovery",
        "legacy_exit_zero":"operational skips are best-effort exit zero; outcome, operationComplete, putAttempted and seedAcknowledged distinguish skip/unknown from success",
        "identity_admission":"full document, docId, room, walls, epoch and unknown fields preserved; original dollar replacement damage is refused before PUT",
        "execution_status":"not executed by the static inventory",
        "daemon_credit":false,"roll_credit":false,"publication_credit":false,"live_operation_credit":false,"historical_test_count_credit":false,"historical_sweep_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["directory-logkeys"] = json!({
        "original":"server/directory/logkeys.mjs",
        "admitted_scope":"complete normal keygen CLI with original defaults and exit codes 0/1/2",
        "key_policy":"fresh OS randomness; explicit CREATE_NEW private file, no overwrites or key discovery",
        "original_browser_oracle":"unchanged whole CLI including import.meta guard, original Ed25519 and P-256 VRF generation",
        "execution_status":"not executed by the static inventory",
        "drill_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["worker-dev"] = json!({
        "admitted_services":["directory","sync","guestbook"],
        "production_engine":"SRI-pinned standalone native workerd; fixed native Go compiler, no Node wrappers",
        "storage":"real built-in SQLite Durable Objects, KV, R2, cron and Cache API as each original configuration requires",
        "network":"listener and actual native outbound service restricted to literal loopback addresses",
        "state":"explicit fresh owned namespace, private variables and OS lease; retained across process restart, no legacy-state adoption",
        "source":"actual original relative module closure with exact input receipts; no Node or package imports",
        "watch":"validated source rebuild; build failure retains old code, startup failure restores frozen previous generation",
        "runtime_archive":"explicit read-only official archive import verifies SRI and exact members before install",
        "execution_status":"not executed by the static inventory",
        "generic_wrangler_credit":false,"production_deployment_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-save-browser"] = json!({
        "originals":["scripts/test-spaces-save-browser.mjs","scripts/test-slides-save-browser.mjs","scripts/lib/savequeue-browser.mjs"],
        "original_engine":"Playwright launches Chrome, loads each packaged dist-single shell, holds the file writer open and asserts the real editor save queue",
        "production_engine":"Rust CDP browser driver: injected file-picker stub, blocked HTTP(S), real keyboard save, bounded waits and explicit exception audit",
        "source_pins":{"spaces":"beb79b2cd7848434978000c158a2b938a6f1dfcb349f4b815670d3406cda03a1","slides":"37ff973a38686e0d746039b080cc80eac66ca795f1eb16c1b4b11382dd2f61b4","helper":"45bba992af5248ee6bfc4ad3cdb76f13a0beff25aedbca67e3cddba9b8d5254a"},
        "scope":"packaged spaces/slides save queue and dirty acknowledgement only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-audience-gate-browser"] = json!({
        "original":"scripts/test-slides-audience-gate-browser.mjs",
        "original_engine":"Playwright opens six packaged slides pages, delivers collab copies by drop or loadDoc, and checks the write-action allowlist, People row and read-only lock",
        "production_engine":"Rust CDP browser driver: blocked HTTP(S), dismissed dialogs, page-local DragEvent/loadDoc delivery, bounded waits and explicit exception audit",
        "source_pin":"0ba649095fff0b8ce04142878bf41305368552a5f190d68fd30839074f481124",
        "scope":"packaged slides audience/reader/future/owner/writer arrival gate only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-backslash-browser"] = json!({
        "original":"scripts/test-slides-backslash-browser.mjs",
        "original_engine":"Playwright double-clicks three text boxes in the packaged slides editor, types escaped markdown with real keys and checks the committed HTML after leaving and reopening",
        "production_engine":"Rust CDP browser driver: blocked HTTP(S), real clickCount:2 mouse events, one trusted key event per typed character, bounded waits and explicit exception audit",
        "source_pin":"df67ed6c4382856744aa5d9fc588e2116a097507a92def7fdde3308d2f1fcc39",
        "scope":"packaged slides typed-backslash commit behavior only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-table-radius-browser"] = json!({
        "original":"scripts/test-slides-table-radius-browser.mjs",
        "original_engine":"Playwright loads three rounded/plain tables into the packaged slides editor and measures hit-testing, clipping, corner radii and row heights in the real DOM",
        "production_engine":"Rust CDP browser driver: blocked HTTP(S), loadDoc delivery, bounded waits, page-local DOM geometry reads and explicit exception audit",
        "source_pin":"6a553eea231d4f8ff30265132253b6c73927ed69e867eb520e1bc3e073127ccf",
        "scope":"packaged slides rounded-table overflow behavior only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-sidebar-drop-end-browser"] = json!({
        "original":"scripts/test-slides-sidebar-drop-end-browser.mjs",
        "original_engine":"Playwright drags sidebar thumbnails with real DragEvents and a shared DataTransfer, checking drop placement, state-block grouping and non-slide drag refusal",
        "production_engine":"Rust CDP browser driver: blocked HTTP(S), loadDoc delivery, bounded waits, page-local DragEvent dispatch and explicit exception audit",
        "source_pin":"f437a9beef9b58b7c6f71019de0ce9b1778c916a716d24eae2b828b17d91ad84",
        "scope":"packaged slides sidebar drop-to-end behavior only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-steady-chrome-browser"] = json!({
        "original":"scripts/test-slides-steady-chrome-browser.mjs",
        "original_engine":"Playwright seeds localStorage before boot, hovers layer rows with a real pointer and measures layout, SVG handles and group row selection",
        "production_engine":"Rust CDP browser driver: Page.addScriptToEvaluateOnNewDocument seed, blocked HTTP(S), mouseMoved hover, bounded waits, page-local DOM measurement and explicit exception audit",
        "source_pin":"860b6f9f750d0cbc780f4cbaf4e0fb73680775e6cfebf8a0cf55cf37b007928e",
        "scope":"packaged slides layer-row hover stability, panel handles and group selection only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-type-boot-browser"] = json!({
        "original":"scripts/test-type-boot-browser.mjs",
        "original_engine":"Playwright opens the packaged bento/type shell, checks its loader path, loads a long paginated document and clicks the tokens-into-fields menu action",
        "production_engine":"Rust CDP browser driver: blocked HTTP(S), loadDoc delivery, trusted mouse clicks, bounded waits, page-local DOM reads and explicit exception audit",
        "source_pin":"7dbcf9230840ca98217bfc7a8c93b37783abe00d81eb9d552b0b5eb21bb65812",
        "scope":"packaged bento/type inline boot, page/pages fields and token binding only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-type-find-browser"] = json!({
        "original":"scripts/test-type-find-browser.mjs",
        "original_engine":"Playwright opens the packaged bento/type find box from the toolbar, Meta+F and Ctrl+F across four starting states, then types a query and checks the result count",
        "production_engine":"Rust CDP browser driver: blocked HTTP(S), trusted mouse and shortcut key events, per-character typed input, bounded waits, page-local focus/count reads and explicit exception audit",
        "source_pin":"efffb4a39a952f002274877f1182624b740c555b3a324edbcca65b796072f756",
        "scope":"packaged bento/type find opening and focus/search behavior only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-code-run-exit-browser"] = json!({
        "original":"scripts/test-slides-code-run-exit-browser.mjs",
        "original_engine":"Playwright loads code runs into the packaged slides editor, double-clicks, types at the end of a code run and checks the committed HTML and dirty state",
        "production_engine":"Rust CDP browser driver: blocked HTTP(S), loadDoc delivery, real clickCount:2 mouse events, one trusted key event per character, bounded waits and explicit exception audit",
        "source_pin":"d26f268455512fbd2e16d0d4f649843aaac27fdd868b629ebdb8e99b1df5524e",
        "scope":"packaged slides inline-code end-of-line typing and inert open/close only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-fmtbar-indent-browser"] = json!({
        "original":"scripts/test-slides-fmtbar-indent-browser.mjs",
        "original_engine":"Playwright selects list items in the packaged slides editor, clicks the formatting bar's Indent and Outdent buttons, and measures nested labels on the canvas and sidebar thumbnail",
        "production_engine":"Rust CDP browser driver: blocked HTTP(S), loadDoc delivery, real clickCount:2 mouse events, page-local TreeWalker/Range selection, trusted toolbar clicks, DOM geometry reads and explicit exception audit",
        "source_pin":"46da90c50768f327f770d42d3a396c8af5fff0db4187a5f12eefa236141e61f3",
        "scope":"packaged slides formatting-bar list indentation and rendered nesting only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-hover-steady-browser"] = json!({
        "original":"scripts/test-slides-hover-steady-browser.mjs",
        "original_engine":"Playwright seeds the slides shell, hovers an inside and an off-slide shape, then Alt-measures from a selected layer and checks canvas scroll geometry never changes",
        "production_engine":"Rust CDP browser driver: Page.addScriptToEvaluateOnNewDocument seed, blocked HTTP(S), loadDoc delivery, real mouseMoved hover, trusted Alt key events, page-local scroll/DOM measurement and explicit exception audit",
        "source_pin":"ffa86591ddc4b1a5fbae3f75bd1998019254f4a8902359fc652120e403f46bf4",
        "scope":"packaged slides hover outline and Alt-measure scroll stability only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-empty-fold-browser"] = json!({
        "original":"scripts/test-slides-empty-fold-browser.mjs",
        "original_engine":"Playwright seeds a stored folded section, selects a shape, and checks an empty inspector section is an inert open chevron while a filled section still folds and becomes a fold button again",
        "production_engine":"Rust CDP browser driver: Page.addScriptToEvaluateOnNewDocument seed, blocked HTTP(S), loadDoc delivery, page-local layer selection, trusted header/action clicks, DOM state reads and explicit exception audit",
        "source_pin":"30dbdd8bede92b115a8efa3797924e8da9fa6adab77a54bd5c90ecdd7d75c59f",
        "scope":"packaged slides inspector empty-section fold behavior only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-typed-list-browser"] = json!({
        "original":"scripts/test-slides-typed-list-browser.mjs",
        "original_engine":"Playwright types markdown markers into the packaged editor and checks list creation, nesting, undo, escapes, paste and table-cell behavior",
        "production_engine":"Rust CDP browser driver: blocked HTTP(S), loadDoc delivery, trusted mouse and per-character keys, platform modifier handling, page-local Range and ClipboardEvent delivery, DOM reads and explicit exception audit",
        "source_pin":"03fa4eada57a9b4705a6824498ff3d1054e6e6d0511863efc8adaab0e67802c1",
        "scope":"packaged slides typed-list behavior only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-bullet-indent-browser"] = json!({
        "original":"scripts/test-slides-bullet-indent-browser.mjs",
        "original_engine":"Playwright presses Tab, Shift+Tab, undo and panel Indent/Outdent controls over list items and checks nesting, focus, saved HTML and native Tab behavior outside lists",
        "production_engine":"Rust CDP browser driver: blocked HTTP(S), loadDoc delivery, trusted panel clicks, rawKeyDown Tab and Shift+Tab, keyDown undo, page-local TreeWalker caret placement, DOM reads and explicit exception audit",
        "source_pin":"f8ee3f7ad623a2040466b6f0a961f2c0fc675176aad637d44d1f6909b34b4713",
        "scope":"packaged slides bullet indentation only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-paste-spaces-browser"] = json!({
        "original":"scripts/test-slides-paste-spaces-browser.mjs",
        "original_engine":"Playwright pastes plain text and preformatted HTML into packaged slides text boxes, then checks NBSP runs in saved HTML, monospace width, sidebar thumbnails, ordinary HTML collapsing and paste with no box open",
        "production_engine":"Rust CDP browser driver: blocked HTTP(S), loadDoc delivery, trusted mouse and key events, page-local ClipboardEvent and DataTransfer delivery, TreeWalker Range width measurement, DOM reads and explicit exception audit",
        "source_pin":"025b7774cfa2c8c96dec58e3680373cbd0bb762dc3fa1ecf5758e52c7ed9b804",
        "scope":"packaged slides space-preserving paste only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-autolink-browser"] = json!({
        "original":"scripts/test-slides-autolink-browser.mjs",
        "original_engine":"Playwright types and pastes URLs into packaged slides text boxes, then checks link conversion, undo, saved HTML, thumbnails, safe javascript: refusal, link clicks and presentation-mode window.open arguments",
        "production_engine":"Rust CDP browser driver: blocked HTTP(S), loadDoc delivery, trusted mouse and per-character keys, NETWORK request audit, page-local ClipboardEvent delivery, F5 presentation, window.open recorder, DOM reads and explicit exception audit",
        "source_pin":"15c9f18c788dd7c928d6e1e878104ad57cca7f3ff8157595128e898525529275",
        "scope":"packaged slides autolink and safe link-opening behavior only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-command-palette-browser"] = json!({
        "original":"scripts/test-slides-command-palette-browser.mjs",
        "original_engine":"Playwright opens the ⌘K palette, types a fuzzy query, moves and runs a command, then checks keyboard shortcuts, slide navigation, panel toggling, focus suppression and the Undo tooltip",
        "production_engine":"Rust CDP browser driver: blocked HTTP(S), trusted mouse and per-character keys with CDP modifiers, DOM state reads and explicit exception audit",
        "source_pin":"a94a01940d95180ee9790f34aab2a76394bdc794d3a0188857df810b422b2343",
        "scope":"packaged slides command palette and its keyboard commands only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-hints-browser"] = json!({
        "original":"scripts/test-slides-hints-browser.mjs",
        "original_engine":"Playwright hovers topbar buttons, checks tooltip timing and borrowed titles, then checks inspector context text and folded section help with real focus and clicks",
        "production_engine":"Rust CDP browser driver: blocked HTTP(S), trusted mouse moves and clicks, Shift-click modifiers, Tab focus, DOM state reads and explicit exception audit",
        "source_pin":"25560c47c29121f04916f46775c29b1980302bd8cade48230c3c4fb1d2b8063a",
        "scope":"packaged slides hints and inspector context text only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-stacks-browser"] = json!({
        "original":"scripts/test-slides-stacks-browser.mjs",
        "original_engine":"Playwright checks rendered paint layers, adds and removes fill/stroke layers, hides and reorders them, and checks undo granularity and drag after typing a hex",
        "production_engine":"Rust CDP browser driver: blocked HTTP(S), trusted mouse clicks and staged drag moves, Alt+ArrowDown, Ctrl+A with insertText hex entry, DOM/model reads and explicit exception audit",
        "source_pin":"de203c26060fe82d699367b1264dafca966253172c9c1986b9f56706b5555b68",
        "scope":"packaged slides fill and stroke stacks only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-drag-copy-browser"] = json!({
        "original":"scripts/test-slides-drag-copy-browser.mjs",
        "original_engine":"Playwright checks hover outlines with modifier keys, samples every frame of a Ctrl-drag copy with a mid-drag scroll, and checks drop, undo and Escape cancel",
        "production_engine":"Rust CDP browser driver: blocked HTTP(S), addScriptToEvaluateOnNewDocument, held modifier keys, trusted drag moves and mouseWheel, page-side requestAnimationFrame sampling, DOM/model reads and explicit exception audit",
        "source_pin":"806f0f3c2a4ba1906984a66104f8b485b7ae6cc396f976c2637b53ecb82f35fa",
        "scope":"packaged slides hover outlines and drag-copy behavior only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-scrub-coverage-browser"] = json!({
        "original":"scripts/test-slides-scrub-coverage-browser.mjs",
        "original_engine":"Playwright walks every showcase slide and layer, selects inspector numeric fields and checks that each visible one has a scrub handle",
        "production_engine":"Rust CDP browser driver: blocked HTTP(S), trusted thumbnail clicks, Escape, page-side layer clicks, DOM field audit and explicit exception audit",
        "source_pin":"c5fa91716885d55480b1eb1df41b2b4c32213180455fd41194efe98b02757145",
        "scope":"packaged slides inspector scrub coverage only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-press-handoff-browser"] = json!({
        "original":"scripts/test-slides-press-handoff-browser.mjs",
        "original_engine":"Playwright presses an unselected shape and drags it, checking the Selecto to Moveable handoff, a click-only selection and the same drag on a small shape",
        "production_engine":"Rust CDP browser driver: blocked HTTP(S), trusted four-step mouse moves, pressed/released buttons, page-side document seeding, DOM/model reads and explicit exception audit",
        "source_pin":"47e193a961dba42d2b21b8a186c38f13aa5723786c31014244a6fed116196812",
        "scope":"packaged slides press-drag handoff only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-segmented-browser"] = json!({
        "original":"scripts/test-slides-segmented-browser.mjs",
        "original_engine":"Playwright clicks inspector segmented controls in en-US and pt-BR contexts, checking one-click model updates, pressed states, shared captionless rows, word segments and the absence of duplicate selects",
        "production_engine":"Rust CDP browser driver: blocked HTTP(S), locale override, trusted mouse clicks, page-side document seeding, DOM/model reads and explicit exception audit",
        "source_pin":"da1160690891443c957769ef1eab863b3bc1de00e7b5a1851f445c93b174cb50",
        "scope":"packaged slides inspector segmented controls only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-handles-browser"] = json!({
        "original":"scripts/test-slides-handles-browser.mjs",
        "original_engine":"Playwright zooms out, selects shapes and checks on-screen handle count, size, rotation stem and behavior after a drag, including small and thin shapes",
        "production_engine":"Rust CDP browser driver: blocked HTTP(S), slideshow-started init script, trusted Ctrl+Minus zoom and 16-step drag, page-side layer picks, DOM reads and explicit exception audit",
        "source_pin":"864287d288f55a1b981a46ff25fba5ed113ece264d86a583d84264b3f174df13",
        "scope":"packaged slides selection handles only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-help-sheet-browser"] = json!({
        "original":"scripts/test-slides-help-sheet-browser.mjs",
        "original_engine":"Playwright presses ? across three locales and three viewports and checks shortcut-dialog row layout, keycap alignment, fit, font face and category rail",
        "production_engine":"Rust CDP browser driver: blocked HTTP(S), locale override, slideshow-started init script, trusted stage click and ? key, DOM geometry reads and explicit exception audit",
        "source_pin":"fa780368c23f2b49f7ffb8272c0dceb4939a9bfaa7fd33cd5135935c1b6cc1db",
        "scope":"packaged slides shortcuts dialog layout only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-copy-browser"] = json!({
        "original":"scripts/test-slides-copy-browser.mjs",
        "original_engine":"Playwright walks every showcase slide, element and inspector tab in en-US and pt-BR, checking that no stored model value or retired wording appears as a label and that renamed rows are translated",
        "production_engine":"Rust CDP browser driver: blocked HTTP(S), locale override plus bento-lang seed (the shell resolves language from localStorage, not navigator.language), trusted tab clicks, page-side slide/layer picks, DOM label harvest and explicit exception audit",
        "source_pin":"1563db2d8e514decdf90b45e6e91dfe236fcda4b26eee6c8ae602d00aad2e0d1",
        "scope":"packaged slides inspector copy only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-laser-release-browser"] = json!({
        "original":"scripts/test-slides-laser-release-browser.mjs",
        "original_engine":"Playwright enters show mode, arms the laser with l, sweeps with a trusted mouse and checks fade-out, natural run-out, clean next stroke and instant clear on leave",
        "production_engine":"Rust CDP browser driver: blocked HTTP(S), F5 and l key events, trusted multi-step mouse sweeps, DOM trail/dot reads and explicit exception audit",
        "source_pin":"b5886309552cf32c1a9119bcfd7319a34f85b1293a30e7c21bbe8c935f3378a5",
        "scope":"packaged slides laser pointer release only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-select-tool-browser"] = json!({
        "original":"scripts/test-slides-select-tool-browser.mjs",
        "original_engine":"Playwright checks one pressed tool at a time, Select-only marquee that never moves elements, Shift-drag add, command-palette toggle and V-mode marquee vs move",
        "production_engine":"Rust CDP browser driver: blocked HTTP(S), slideshow init key, trusted key and multi-step mouse events, loadDoc setup, DOM geometry/selection reads and explicit exception audit",
        "source_pin":"61551139cd8c7b32663e0914ea92da2d0a58a278e5c03d13a50df419f22049ea",
        "scope":"packaged slides toolbar tools only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-figma-paint-browser"] = json!({
        "original":"scripts/test-slides-figma-paint-browser.mjs",
        "original_engine":"Playwright drives Figma-style Fill/Stroke/Shadow/Blur paint sections: ⠿ catalog, Manage tokens, 👁 hide kept in the model, undo, − remove, + add and one aligned column",
        "production_engine":"Rust CDP browser driver: blocked HTTP(S), format-panel init keys, loadDoc setup, page-side section/layer clicks, Escape, DOM geometry and model reads, explicit exception audit",
        "source_pin":"167c4d2c82e90e6f7dc502cd971c0e19c08e5f649e95f5cb7e8a404f6c957179",
        "scope":"packaged slides inspector paint sections only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-paste-position-browser"] = json!({
        "original":"scripts/test-slides-paste-position-browser.mjs",
        "original_engine":"Playwright captures the editor's own clipboard writeText, replays it as a ClipboardEvent and checks paste position across slides, cascade on source and fresh group ids on duplicate/paste",
        "production_engine":"Rust CDP browser driver: blocked HTTP(S), clipboard writeText recorder, loadDoc setup, trusted mouse and Ctrl+C/D/Z keys, page-local ClipboardEvent delivery, DOM model reads and explicit exception audit",
        "source_pin":"66e1e027599d6e50e3afb1d041f8787b97eee1aacfc14f8c61c88b73da06ef02",
        "scope":"packaged slides clipboard paste position only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-disk-change-browser"] = json!({
        "original":"scripts/test-slides-disk-change-browser.mjs",
        "original_engine":"Playwright drives the packaged editor over OPFS file handles injected through launchQueue: auto-save, outside-edit banner, Ctrl+S refusal, Load/Keep mine, undo, and a password-protected version on disk",
        "production_engine":"Rust CDP browser driver: intercepted test origin, OPFS maker page, launchQueue consumer init script, mutation-observer flash log, trusted Ctrl+S key, DOM banner/dialog reads, WebCrypto envelope fixture and explicit exception audit",
        "source_pin":"5e0d50e494f97c0f8e31e641f2c0412516d5a3f7dd255782d115540e712924eb",
        "scope":"packaged slides disk-change choices over real OPFS handles only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-ux-craft-browser"] = json!({
        "original":"scripts/test-slides-ux-craft-browser.mjs",
        "original_engine":"Playwright boots the packaged slides editor with a chart/table/code/shape fixture and checks icon pickers, the two-column grid, caption line counts, side-tab truncation, dark-mode control contrast and section naming",
        "production_engine":"Rust CDP browser driver: fresh browser per boot with blocked HTTP(S), loadDoc fixture, trusted pointer clicks and keys, DOM/geometry reads and explicit exception audit",
        "source_pin":"8a1a175a6673446474dedb43bf09d79caeaf8e200c7be8d382cb40a578c1519f",
        "scope":"packaged slides inspector craft and control fit only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-polish3-browser"] = json!({
        "original":"scripts/test-slides-polish3-browser.mjs",
        "original_engine":"Playwright re-measures the audit polish pass 3: frame child reorder drag, Shift+A gap, frame-placed note, toast docking and morph offer, select all / command palette / Enter focus return, segmented and caption fit in en/de/pt, morph chip, frame names and component rename",
        "production_engine":"Rust CDP browser driver: fresh browser per locale with blocked HTTP(S), trusted mouse drags and keyboard chords, loadDoc fixtures, per-section throw capture and explicit exception audit",
        "source_pin":"6b1a3f1b45143f32f2a2f6c127557f241472e89d48a382ba4d4953fcc6629998",
        "scope":"packaged slides polish pass 3 regressions only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-ux-morph-browser"] = json!({
        "original":"scripts/test-slides-ux-morph-browser.mjs",
        "original_engine":"Playwright builds a morph deck and checks one truth for will-this-morph, rename propagation, the pairing picker, the whole-slide preview, present transition drawing order and the new-slide button",
        "production_engine":"Rust CDP browser driver: blocked HTTP(S), loadDoc fixture, trusted clicks and keys, DOM reads, rAF draw probe and explicit exception audit",
        "source_pin":"d2e1d45595eb44cd3ee9033e24977f7d95aa4035ed8cff9984a74e130a7ebd6e",
        "scope":"packaged slides morph UX regressions only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-ux-brand-browser"] = json!({
        "original":"scripts/test-slides-ux-brand-browser.mjs",
        "original_engine":"Playwright keeps a deck on brand: token row readability and validation, token discovery via the palette and help, uses walk and mode switch toasts, built-in theme tokens, adoption of literal colours, and component insert/go to main/reset/delete flows",
        "production_engine":"Rust CDP browser driver: blocked HTTP(S), trusted clicks and keys, loadDoc fixtures, accepted-dialog counting, console/exception telemetry and explicit exception audit",
        "source_pin":"a1cf293e093a4104c7142a447ccd89715c0e8b921589b6660c6d5eb9596b548c",
        "scope":"packaged slides tokens and components brand regressions only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-components-browser"] = json!({
        "original":"scripts/test-slides-components-browser.mjs",
        "original_engine":"Playwright drives a deck with components and tokens: make, insert, override, detach and nudge a component, the token picker and modes, component rename, offsets across reload and paste, and the card frame double-click descent",
        "production_engine":"Rust CDP browser driver: blocked HTTP(S), loadDoc fixtures, trusted pointer and keyboard input including double-click and context menu, ClipboardEvent paste, DOM reads and explicit exception audit",
        "source_pin":"344d94ac6f3341427227e0a3e71b0ddbb40adeed568a0208876f5b2e4e3c67c2",
        "scope":"packaged slides components and tokens regressions only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-ux-inspector-browser"] = json!({
        "original":"scripts/test-slides-ux-inspector-browser.mjs",
        "original_engine":"Playwright checks the arrange toolbars across locales and widths, multi-selection Fill, Stroke and Shadow, frame children sizing, numeric field entry, the colour popover and paint rows, keyboard focus, the Stroke line and the gradient chip",
        "production_engine":"Rust CDP browser driver: blocked HTTP(S), per-locale fresh browser profile, loadDoc fixtures, trusted clicks and keys, geometry and DOM reads and explicit exception audit",
        "source_pin":"9dfcb1318343730382053e5e81d06415532eb4b1cad90e716af02c61e46b0600",
        "scope":"packaged slides inspector behaviour regressions only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-paint-browser"] = json!({
        "original":"scripts/test-slides-paint-browser.mjs",
        "original_engine":"Playwright exercises gradients and stops, the colour popover, canvas gradient handles, stroke position and dashes, per-corner radii, flip, hover previews and pixel sampling of stroke placement across shape kinds",
        "production_engine":"Rust CDP browser driver: blocked HTTP(S), loadDoc fixtures, trusted clicks, drags and keys, SVG rasterisation on a page canvas for pixel reads, and explicit exception audit",
        "source_pin":"ae59a77797395d05cc5a061e741560dd3d5065ee75ad043402cec5424a367488",
        "scope":"packaged slides paint end-to-end regressions only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-insert-tools-browser"] = json!({
        "original":"scripts/test-slides-insert-tools-browser.mjs",
        "original_engine":"Playwright checks the toolbar insert tools and compact overflow, arms the one-letter tools, draws and closes a pen path, breaks a handle with Alt, edits anchors from the path bar, drags path shapes and sweeps the context menu and shortcut sheet",
        "production_engine":"Rust CDP browser driver: blocked HTTP(S), loadDoc fixtures, trusted pointer, keyboard and modifier flows, SVG path geometry reads and explicit exception audit",
        "source_pin":"bc9f476b310d2e61eb1188aee38e348f7a8df3eba345680d7665983673ed1d0c",
        "scope":"packaged slides one-letter tools and path bar regressions only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-ux-canvas-browser"] = json!({
        "original":"scripts/test-slides-ux-canvas-browser.mjs",
        "original_engine":"Playwright drives dragging, text entry, duplicate/copy/paste with children, grouping and layout wrapping, contextual creation tools inside frames, layer labels, and toast/notes placement on narrow viewports",
        "production_engine":"Rust CDP browser driver: blocked HTTP(S), seeded preferences and clipboard stub, loadDoc fixtures, trusted clicks, drags and modifier-key flows, geometry and selection reads, and explicit exception audit",
        "source_pin":"5dff706917a17355b306ccacab227cc9e70f0f8fc4f49cb616c99bd29348a8b0",
        "scope":"packaged slides canvas interaction and tool drawing regressions only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-notes-pane-browser"] = json!({
        "original":"scripts/test-slides-notes-pane-browser.mjs",
        "original_engine":"Playwright measures the speaker notes pane geometry on desktop and narrow touch viewports, verifies focus and reduced-motion behaviour, edits notes across slides and checks persistence and the notes dot",
        "production_engine":"Rust CDP browser driver: blocked HTTP(S), fresh per-viewport browser profiles with touch and reduced-motion emulation, loadDoc fixtures, trusted clicks, keys and drags, geometry reads and explicit exception audit",
        "source_pin":"ca923d6faa53b6ae29ce34afd4ecc5832f0925f03d84a298e73f4879cde834a4",
        "scope":"packaged slides speaker notes pane regressions only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-dash-chrome-browser"] = json!({
        "original":"scripts/test-dash-chrome-browser.mjs",
        "original_engine":"Playwright measures the packaged dash bar order and colours, the one-line Save menu, the Share popover and its socket gating, the live language switch, Start from scratch and its undo, phone layouts and the comment accent",
        "production_engine":"Rust CDP browser driver: fresh per-viewport pages with touch emulation, a WebSocket recorder init script, trusted clicks, taps, keys and drags, DOM/geometry reads, dialog handling and explicit exception audit",
        "source_pin":"a34e6e2b35fd49d337a92534689fa153756ccab0f0a0eba39ed025b81b6e34d9",
        "scope":"packaged dash chrome, menus, sharing gate, language, scratch reset and phone layout regressions only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-dash-gestures-browser"] = json!({
        "original":"scripts/test-dash-gestures-browser.mjs",
        "original_engine":"Playwright drives dash header selection, sorting from the menu, in-place rename, adding a typed column, copy marks, point mode on spreadsheets and datasets, and Escape on Story and pivot sheets",
        "production_engine":"Rust CDP browser driver: trusted pointer clicks, double-clicks, drags and modifier keys, per-character key events, clipboard event fixtures, geometry and formula reads, and explicit exception audit",
        "source_pin":"ab9e6310f7ef591d979719895677cd27d0ba5952f068e86e94fc1faf8c4e32d2",
        "scope":"packaged dash grid gestures and point mode regressions only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-dash-firstrun-browser"] = json!({
        "original":"scripts/test-dash-firstrun-browser.mjs",
        "original_engine":"Playwright boots the packaged dash shell under a stored language tag, sweeps the pixel-audit locale through totals, chart, formula and import notices, drives the formula dialog and keyboard ring, names new sheets and measures tab captions",
        "production_engine":"Rust CDP browser driver: per-session pages with a cleared storage seed, blocked HTTP(S), downloads and intercepted file choosers for the xlsx/CSV round trip, trusted clicks, keys and geometry reads, and explicit exception audit",
        "source_pin":"d06ccda75e624f076778f7544a3faa74563811975ffb4a782ba9ea726936b3b3",
        "scope":"packaged dash first-run language boot, locale sweep, formula dialog, sheet names, keyboard traversal and tab caption regressions only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-form-password-browser"] = json!({
        "original":"scripts/test-form-password-browser.mjs",
        "original_engine":"Playwright drives the packaged form shell through the password suggestion, menu dialogs, saves read as downloads, IndexedDB recovery snapshots, plain form copies and the encrypted reopen gate",
        "production_engine":"Rust CDP browser driver: real file:// pages in one browser profile, blocked HTTP(S), download directories read by Rust, IndexedDB evaluated in the page, trusted clicks and keys, and explicit exception/console/request audit",
        "source_pin":"5f8acd448f91faf6c3d1959265d23acb5a1ff4ce73295e58ef4d588d0ce229aa",
        "scope":"packaged form password protection, envelope saves, respondent copies, reopen gate and password removal regressions only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-draw-png-browser"] = json!({
        "original":"scripts/test-draw-png-browser.mjs",
        "original_engine":"Playwright downloads real PNG exports from the offline packaged draw shell and decodes their pixels in an Image/canvas, covering selections, blank pages, pixel budgets, encode failure, read-only files and password gating",
        "production_engine":"Rust CDP browser driver: isolated browser profiles per fresh() session, blocked HTTP(S) with recorded requests, per-export download directories, PNG signature/IHDR parsing and in-page canvas pixel statistics, trusted menu clicks and keys",
        "source_pin":"5daa7af3c239034a4582bae8d0711a876a8dab3d3827161334f4c0b54fcac6a7",
        "scope":"packaged draw PNG export dimensions, pixels, budgets, failure recovery, read-only and password gating regressions only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-type-sealed-browser"] = json!({
        "original":"scripts/test-type-sealed-browser.mjs",
        "original_engine":"Playwright boots type's build:sealtest shell with the identity key handoff, proves the seal, edits and saves, then scans IndexedDB and checks the neutral title, the refusal path and the plaintext purge",
        "production_engine":"Rust CDP browser driver: per-run native sealtest shell build and test-only pack, key handoff init script, schema-arranged sessions with blocked HTTP(S), IndexedDB scans in the page, trusted typing and keys, explicit exception audit",
        "source_pin":"406247e86a77332a7de4c4e5599439fe4b6a0d719d5e9c2d8f903b69d689709d",
        "scope":"packaged type identity-seal browser regressions only (no plaintext in IndexedDB, neutral title, refusal); not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-dash-sealed-browser"] = json!({
        "original":"scripts/test-dash-sealed-browser.mjs",
        "original_engine":"Playwright boots dash's build:sealtest shell identity-sealed and unsealed, proves the seal, edits a cell and saves, checks the neutral title, the save envelope and that no IndexedDB store keeps the marker",
        "production_engine":"Rust CDP browser driver: per-run native sealtest shell build and test-only pack, key handoff init script, two-fresh-profile sealed and unsealed walks, trusted cell typing and keys, saved-file probe and IndexedDB scans",
        "source_pin":"a20925b1effffca8b11e60e0eaea9b4eccdd3ec055041cff67cddb4d0fc56deb",
        "scope":"packaged dash identity-seal browser regressions only (no plaintext in IndexedDB or versions, neutral title, no preview); not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-sealed-guards-browser"] = json!({
        "original":"scripts/test-slides-sealed-guards-browser.mjs",
        "original_engine":"Playwright runs slides' build:sealtest shell sealed over unsealed left-over snapshots, checking the restore banner, version history, store refusals and the docId-scoped purge against unsealed controls",
        "production_engine":"Rust CDP browser driver: per-run native sealtest shell build and test-only pack, key handoff init script, isolated browser profiles, IndexedDB direct reads and scans, store-refusal counters and explicit exception audit",
        "source_pin":"c1d3c8176e25a186dd4e15f0b7f2874dd4ff83628635e38faf8c93b479a49894",
        "scope":"packaged slides identity-seal left-over plaintext purge and guard regressions only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-spaces-sealed-browser"] = json!({
        "original":"scripts/test-spaces-sealed-browser.mjs",
        "original_engine":"Playwright boots spaces' build:sealtest shell sealed and unsealed through rename, navigation and save, checks IndexedDB plaintext, the saved envelope and preview, neutral titles at boot/rename/navigation/gate/unlock, the recovery-off notice and the docId-scoped purge",
        "production_engine":"Rust CDP browser driver: per-run native sealtest shell build and test-only pack, key handoff init script, per-scenario page mocks for save handles and a refusing host, trusted typing and keys, IndexedDB reads and scans, saved-file probe and explicit exception audit",
        "source_pin":"029de5d95eeaf09589cb45a87d66c90ce96712ba8fb1259c78120eb4a91679c1",
        "scope":"packaged spaces identity-seal and password-space browser regressions only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-dash-pivotchart-browser"] = json!({
        "original":"scripts/test-dash-pivotchart-browser.mjs",
        "original_engine":"Playwright drives the packaged dash shell through the real pivot and chart UI: the pivot sheet and field editor, a real-mouse field drag, distinct aggregates and filter checklists with undo, the pivot tab and a save/reopen, the chart binding, a refused line over Region, titles, series and colours, the dev-flag 3D button and the money-formatted filter checklist",
        "production_engine":"Rust CDP browser driver: fresh-storage pages with blocked HTTP(S), trusted clicks and real mouse-drag paths, select/value dispatch, keyboard combos with printable text, DOM/geometry reads, a save/reopen through the file and an explicit exception audit",
        "source_pin":"3043e5a268619a61f551e12149249eee74ac5b6aaee1864ac3bd253f2fa87ac2",
        "scope":"packaged dash pivot and chart regressions only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-type-password-browser"] = json!({
        "original":"scripts/test-type-password-browser.mjs",
        "original_engine":"Playwright boots the packaged type shell behind a file-system-access stub that captures the real Save bytes, drives the password dialogs, gates and queued saves, scans IndexedDB for plaintext and reopens the encrypted fixtures in fresh contexts",
        "production_engine":"Rust CDP browser driver: one isolated profile per opened page, the same FSA stub installed as an init script, blocked HTTP(S), captured-write waits, IndexedDB scans and puts in the page, download fallback directories, and the read-only/receive-only copies sealed through the app's own password flow",
        "source_pin":"41b8a9fd617198dd20570d4f9564b0eab47e586275f8cbe33cda7d964b89d8aa",
        "scope":"packaged type password protection, envelope saves, gates, purges and queued-save regressions only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-type-printframe-browser"] = json!({
        "original":"scripts/test-type-printframe-browser.mjs",
        "original_engine":"Playwright saves hostile documents through the real shell, slices the saved preview, scans the print output with DOMParser, runs it in a same-origin frame, writes the per-engine CSP harness files from the real print output and boots the shell under a hash-only policy built from its own inline scripts",
        "production_engine":"Rust CDP browser driver: blocked HTTP(S) with recorded requests, real downloads read by Rust, preview slicing and scans in the page, SHA-256 hash CSP harnesses written as plain HTML files, a --emit mode for the other engines, and the real printDocument frame inspected under the identity CSP",
        "source_pin":"35581bc2660e19526764d1c0e337d62c26256d3ff08162f2df0c0d2d294c47a3",
        "scope":"packaged type print-frame inertness and CSP inheritance regressions only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-mail-invite-browser"] = json!({
        "original":"scripts/test-mail-invite-browser.mjs",
        "original_engine":"Playwright boots the packaged mail shell under Europe/Berlin, builds invitation messages with the app's own MIME builder, and drives the invitation card: answers, updates with change lists and a confirm dialog, calendar moves and cancellations, forged senders, every method's inaction, repeating series and markup shown as text",
        "production_engine":"Rust CDP browser driver: blocked HTTP(S) with recorded requests, the frozen MIME reference oracle injected as an init script builds the messages and summaries in the page, timezone and locale emulation, trusted clicks and keys, an undo through the app's own store, popup counting over the target list and an explicit exception audit",
        "source_pin":"faf8aa0f23689f0194cfb6ef0462ba0d93fe6784c2eb8a3c8963cdf6e05d9379",
        "scope":"packaged mail invitation card regressions only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-mail-outgoing-browser"] = json!({
        "original":"scripts/test-mail-outgoing-browser.mjs",
        "original_engine":"Playwright bundles the real mail main.ts with a grants test hook through esbuild, serves it from a local server, and drives every way out: downloads, the Save button and shortcut, a fake file picker for in-place and Save as, bento.serialize, .ics exports, .eml and attachment exports with a base64-hidden token, planted tokens, a token arriving mid-picker, ordinary mail that still saves, and the console and request audit",
        "production_engine":"Rust CDP browser driver: the same bundle built by the native esbuild into a scratch directory and served from a local one-page server through the mock layer, real downloads read by Rust, the same fake picker and console wraps as init scripts, planted tokens through the app's own store commit, blocked foreign requests and sockets, and an explicit exception audit",
        "source_pin":"8ea8c0546004b533da1a413f8dda865d9cee314542dd9089e58b07ce5b92af77",
        "scope":"packaged mail outgoing token guard regressions only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-mail-calendar-browser"] = json!({
        "original":"scripts/test-mail-calendar-browser.mjs",
        "original_engine":"Playwright boots the packaged mail shell under Europe/Berlin with a fixed clock, then drives the calendar view with mouse and keyboard: creating by dialog and by grid drag, editing with a refused end, moving and resizing a New York event with its wall time, series overrides, hostile .ics import with in-memory files, export/import round trip, dark and light contrast and a phone viewport",
        "production_engine":"Rust CDP browser driver: a fixed Date installed as an init script, timezone and locale emulation, trusted mouse drags and keys, in-memory .ics files through DataTransfer, real .ics downloads read by Rust, prefers-color-scheme emulation with canvas-measured contrast, a 390px viewport and popup counting over the target list",
        "source_pin":"e0ace9e8d27e0231d1fece54e786c93225f780e4ec24185b39125c053ef74ccb",
        "scope":"packaged mail calendar view regressions only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-dash-xlsx-canvas-browser"] = json!({
        "original":"scripts/test-dash-xlsx-canvas-browser.mjs",
        "original_engine":"Playwright boots the packaged dash shell under zh-CN, splices canvas/dataset fixtures into the document block, drives the real Export Excel button and reads the downloaded packages' XML, drives in-memory files through the real file chooser and a real drag, and checks identity, formulas, panes, locales, API replacement semantics, retained Excel parts byte-for-byte, macro MIME routing and export refusals",
        "production_engine":"Rust CDP browser driver: zip read/write in Rust for the macro fixture, the xlsx XML parsed the way xlsx.ts reads it, real downloads read once stable with the directory cleared per export, in-memory chooser and drag files through DataTransfer, a fixed Date, blocked HTTP(S) and an explicit exception audit",
        "source_pin":"20d2d58a9e5a93edaa780a9460e8469af7ceba24b0548c00d5a878915a6b573a",
        "scope":"packaged dash canvas XLSX export/import regressions only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-css-egress-browser"] = json!({
        "original":"scripts/test-slides-css-egress-browser.mjs",
        "original_engine":"Playwright generates a schema-driven deck carrying URL payloads in ten CSS spellings across every field, serves it over HTTPS, walks boot, canvas, panels, speaker, present, print, serialize and a JS-off thumbnail, and checks presence-colour frames; a raw url() is the positive control",
        "production_engine":"Rust CDP browser driver: schema fill in Rust, Rust-owned Fetch routes serving HTTPS decks and recording every payload-origin request, real mouse/keyboard input, JS-disabled thumbnail pages, BroadcastChannel presence frames and exception audit",
        "source_pin":"d2de8e1d040c2e83b5b0798744863588f742ca7a5289aae776f5d0bde566478f",
        "scope":"packaged slides CSS-egress regressions only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-mail-reader-browser"] = json!({
        "original":"scripts/test-mail-reader-browser.mjs",
        "original_engine":"Playwright loads the packaged mail shell with a hostile RFC822 document, audits the opaque sandbox frame, notices, link dialog, consent-scoped image requests, replies/forwards, .eml import, saved-file reopen and a 5,000-message list bound",
        "production_engine":"Rust CDP browser driver: pinned MIME/hostile oracles, OOPIF frame attachment and real keyboard/mouse input, Fetch request log, screenshot pixel counting, hidden file input injection and stable download handling",
        "source_pin":"c37506f886ce0f6f969829b503bed1ef63eaeb01cd9cd03fd87fa8b08b7e5685",
        "scope":"packaged mail hostile-reader regressions only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-chrome-polish-browser"] = json!({
        "original":"scripts/test-slides-chrome-polish-browser.mjs",
        "original_engine":"Playwright checks the drag insertion line, narrow-sidebar tab fit in en/pt/de, tab pills, speaker-view hints, and theme/token picker behaviour in the packaged slides shell",
        "production_engine":"Rust CDP browser driver: fresh Chrome profiles per locale with bento-lang and navigator.language seeds, real mouse drags/hovers and keyboard input, speaker popup attachment, DOM/geometry assertions and exception audit",
        "source_pin":"0a9a2ce35fbdd9bab263fab24b4a67eeda1014332fb95180724e026e0aff3eb2",
        "scope":"packaged slides Chrome polish regressions only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-type-fuzz-browser"] = json!({
        "original":"scripts/test-type-fuzz-browser.mjs",
        "original_engine":"Playwright boots a spliced seed document in its own context, drives 16×60 randomized real keystrokes, compares screen pictures with forced model renders and checks known divergences, recovery isolation, sockets and clipboard",
        "production_engine":"Rust CDP browser driver: mulberry32 op generator in Rust, seed-file splicing, fresh Chrome profile per run, real CDP key/clipboard/mouse input, page-installed picture oracle, intent and shape checks, shrink reporting and exception audit",
        "source_pin":"e0b169c97ce1efc7940633a1fdaa5f6f9b7478a0f3b9c8d4bec44fb6f3451768",
        "scope":"packaged bento/type editor-integrity fuzz only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-signin-host-browser"] = json!({
        "original":"scripts/test-signin-host-browser.mjs",
        "original_engine":"Playwright routes the real sign-in worker, opener pages, directory stub and nine source mutants, attaches a CDP virtual authenticator holding the person's passkey to every page and checks the popup protocol, consent, rp boundary and off-box isolation",
        "production_engine":"Rust CDP browser driver: dynamic Fetch responder serving the real server/signin headers and assets plus mutant copies, kernel webauthn.ts strict JSON/DER verifier ported to Rust p256, WebAuthn virtual authenticators on every page and popup, loopback rejecting proxy with Chrome net-log DNS audit",
        "source_pin":"c693f35098dbf1fa39907ae78c61e6050440853ffa543203cc0c02d78810e520",
        "scope":"sign-in host popup protocol, directory assertion verification and rp/off-box isolation only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-mail-cache-browser"] = json!({
        "original":"scripts/test-mail-cache-browser.mjs",
        "original_engine":"Playwright launches a persistent disk profile, bundles mail/src/grants.ts and cache.ts beside the built shell served from a loopback HTTP server and from file://, injects IndexedDB helpers, and checks encrypted grants, cache contracts, index usage, garbage, sealing, quota eviction, 10,000-message bounds and browser restart persistence",
        "production_engine":"Rust CDP browser driver: native esbuild device bundle, loopback Rust HTTP server, caller-owned Chrome disk profile surviving browser restart, init-script helpers and console capture, real Chrome IndexedDB/WebCrypto with Fetch origin allowance and blocked foreign requests, plus an explicit exception audit",
        "source_pin":"6b751d4863eb788439941dec6afab9df268144d3c435421ffb3a30de0fde1e64",
        "scope":"packaged mail grants and cache storage regressions only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-people-tiers-browser"] = json!({
        "original":"scripts/test-slides-people-tiers-browser.mjs",
        "original_engine":"Playwright opens the packaged editor from file:// with a frozen identity agent, sends real WebCrypto presence key proofs and BroadcastChannel beats, and measures every identity tier, tag, colour, tooltip, phone fold and kill-switch rule",
        "production_engine":"Rust CDP browser driver: scratch-file packaged editor, init-script descriptor counter and frozen identity agent, real WebCrypto identity keys and presence beats through BroadcastChannel, viewport and locale emulation, Fetch origin blocking with blocked WebSocket count, clipping/hit-test measurement and exception audit",
        "source_pin":"c6a70842b0217cca0eb033096ed922425dbdc69aee185983cf108ff20bf57784",
        "scope":"packaged slides People-panel identity tiers only; external RIG_MUTANT rebuilds are not part of this command; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-inspector-look-browser"] = json!({
        "original":"scripts/test-slides-inspector-look-browser.mjs",
        "original_engine":"Playwright measures panel fit across the showcase deck in en-US, pt-BR and de-DE on all three tabs, then drives the Arrange toolbar, numeric labels, hex/stroke controls, theme colours, page-size tiles and the Custom width floor",
        "production_engine":"Rust CDP browser driver: blocked HTTP(S), per-locale fresh browser profile with bento-lang seed, pointer-lock refusal init script, loadDoc fixture, trusted tab/row/input clicks and drags, DOM/geometry reads and explicit exception audit",
        "source_pin":"24615e2e34e66ebcdf7b0409622d016f646d1bc46c10a777b05ffc5da62b5cac",
        "scope":"packaged slides inspector column fit and controls only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-inspector-tabs-browser"] = json!({
        "original":"scripts/test-slides-inspector-tabs-browser.mjs",
        "original_engine":"Playwright checks Format/Animate/Interact IA, slide vs deck sections, translated labels in en-US and pt-BR, side Layers view and tab/side-view persistence across reload",
        "production_engine":"Rust CDP browser driver: blocked HTTP(S), locale override plus bento-lang seed, Page.bringToFront, loadDoc setup, trusted stage/tab/side clicks, Escape, reload, DOM reads and explicit exception audit",
        "source_pin":"93e2262b56779e6dc6e57cf1a534d9829864abde29842ac600eeb168ec0adfbc",
        "scope":"packaged slides inspector information architecture only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-copy-slides-browser"] = json!({
        "original":"scripts/test-slides-copy-slides-browser.mjs",
        "original_engine":"Playwright checks multi-thumbnail Cmd/Ctrl+C clipboard payload, parent-only slide copies across Shift-click ranges, and plural/singular copy toasts",
        "production_engine":"Rust CDP browser driver: blocked HTTP(S), clipboard writeText/readText recorder, Page.bringToFront, trusted thumbnail mouse and Ctrl/Shift+C keys, DOM payload/toast reads and explicit exception audit",
        "source_pin":"e10d2066fd9d95d312513742cfe9336fb0b0b90f03ffb8c24e6332b0fd11e7a4",
        "scope":"packaged slides thumbnail copy only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-shift-select-browser"] = json!({
        "original":"scripts/test-slides-shift-select-browser.mjs",
        "original_engine":"Playwright checks Shift-click inside and outside a multi-selection group box, whole-group add/remove, axis-locked Shift-drag, and Shift-tap on a touch context",
        "production_engine":"Rust CDP browser driver: blocked HTTP(S), Page.bringToFront, loadDoc box fixture, trusted mouse/key events with modifiers, eight-step drag, Emulation.setTouchEmulationEnabled with Input.dispatchTouchEvent, DOM selection/frame reads and explicit exception audit",
        "source_pin":"a9b710c6241520b1ccc82df8ac3453fe32b9b8ba628af60bcbd71fcd1bd6b5bd",
        "scope":"packaged slides shift-selection and touch tap only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-minimal-doc-browser"] = json!({
        "original":"scripts/test-slides-minimal-doc-browser.mjs",
        "original_engine":"Playwright splices under-specified, malformed and forward-compatible documents into packaged shells and checks boot without page errors plus value preservation and format additivity",
        "production_engine":"Rust CDP browser driver: #bento-doc splice with < escaped as \\u003c, temporary document files, blocked HTTP(S), 8-second boot poll, DOM reads and explicit exception audit",
        "source_pin":"37740a86c3012bc18e9fb8da55d8793aa9342d634688e417863923fe843245b3",
        "scope":"packaged slides under-specified document boot only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-caret-ring-browser"] = json!({
        "original":"scripts/test-slides-caret-ring-browser.mjs",
        "original_engine":"Playwright double-clicks into text editing in light and dark themes, presses ArrowLeft and checks caret geometry, outline ring, hidden control box, clipped screenshot blue pixels, geometry stability and post-edit controls",
        "production_engine":"Rust CDP browser driver: blocked HTTP(S), loadDoc text fixture with dataset.theme, trusted double-click and ArrowLeft/Escape keys, Page.captureScreenshot clip with page-local canvas blue-pixel count, DOM reads and explicit exception audit",
        "source_pin":"6ed866cece14e861b137e2eacd18ab1c9fef31e7bbe1115ccdd4101e24dba2de",
        "scope":"packaged slides caret visibility and ring pixels only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-shortcuts-ui-browser"] = json!({
        "original":"scripts/test-slides-shortcuts-ui-browser.mjs",
        "original_engine":"Playwright checks the keyboard shortcuts dialog openers, name/key search in English and Portuguese, category rail, command completeness, keyboard navigation, Esc behaviour and focus restoration",
        "production_engine":"Rust CDP browser driver: blocked HTTP(S), locale override plus bento-lang and slideshow-started seed, Page.bringToFront, trusted ?/Ctrl+/Escape/ArrowDown keys, page-local input-event search fill, DOM reads and explicit exception audit",
        "source_pin":"7fdcd84c81f058ff981b1e4ea14206eced02c79dedbebd222fbb6965c47cd443",
        "scope":"packaged slides shortcuts dialog UI only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-topbar-stable-browser"] = json!({
        "original":"scripts/test-slides-topbar-stable-browser.mjs",
        "original_engine":"Playwright checks desktop and phone topbar Undo/Redo geometry through a real save, autosaved flash, title rename, undo and saved-file-picker stub",
        "production_engine":"Rust CDP browser driver: blocked HTTP(S), showSaveFilePicker stub, accepted dialogs, desktop/phone viewport, trusted Ctrl+S/Ctrl+Z/Tab keys, page-local title input/change events, DOM rect reads and explicit exception audit",
        "source_pin":"1b915401c5d51d777d59f61a7fcf81949dd07e2d2aae192c1c74120ce5813578",
        "scope":"packaged slides topbar geometry stability only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-table-nostyle-browser"] = json!({
        "original":"scripts/test-slides-table-nostyle-browser.mjs",
        "original_engine":"Playwright checks that a FULL document with a missing, null or string table style opens, selects and shows the table panel on file boot, loadDoc and Replace from JSON, and that a given style is kept",
        "production_engine":"Rust CDP browser driver: #bento-doc splice into temporary files, blocked HTTP(S), accepted dialogs, trusted table/menu clicks, page-local loadDoc and Replace-from-JSON fill, DOM reads and explicit exception audit",
        "source_pin":"4faa3d2cbe7ceedc92baab54bcc33904df3b27b080c618c0faa54ebf7dc6b030",
        "scope":"packaged slides table style recovery only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-sidebar-click-browser"] = json!({
        "original":"scripts/test-slides-sidebar-click-browser.mjs",
        "original_engine":"Playwright checks that clicking a fully or partly visible thumb in a long sidebar with hidden and state slides leaves the clicked slide under the pointer, and that keyboard paging still reveals the current thumb",
        "production_engine":"Rust CDP browser driver: #bento-doc splice into a temporary file, slideshow-started seed, blocked HTTP(S), thumb geometry and elementFromPoint reads, trusted mouse clicks and Escape/PageDown keys, and explicit exception audit",
        "source_pin":"d1b4014f9c8b523d021ac4794f3dd7b0db93b3ad5fc26b926fcfb4ae2192fb0f",
        "scope":"packaged slides sidebar click stability only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-preview-tiers-browser"] = json!({
        "original":"scripts/test-slides-preview-tiers-browser.mjs",
        "original_engine":"Playwright checks saved first-page preview tiers and hoisted image-data copy counts, including a 3 MB per image fast path",
        "production_engine":"Rust CDP browser driver: #bento-doc splice into temporary files, deterministic Rust base64 assets, blocked HTTP(S), blocked-network boot and serialized [data-bento-preview] DOM reads",
        "source_pin":"2a35a2b65d73211ca16abbc53579b0f28138012a38d068107d6e0e16e3252e23",
        "scope":"packaged slides saved preview tiers only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-font-lifecycle-browser"] = json!({
        "original":"scripts/test-slides-font-lifecycle-browser.mjs",
        "original_engine":"Playwright checks custom font JSON import, stylesheet mutation on unrelated edits, removal, undo/redo and asset byte replacement",
        "production_engine":"Rust CDP browser driver: pinned woff2 fixtures as base64 data URLs, blocked HTTP(S), accepted dialogs, Replace-from-JSON clicks and input events, document.fonts.load, MutationObserver and explicit exception audit",
        "source_pin":"6f13afda11db5b408b8acec1d301880715cbedcae7be42a4623acfecd3974a2e",
        "scope":"packaged slides custom font lifecycle only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-scrub-browser"] = json!({
        "original":"scripts/test-slides-scrub-browser.mjs",
        "original_engine":"Playwright checks live numeric-label scrubbing, one-step undo, Shift ×10, click-to-type, unit-chip scrubs and mid-drag clamp limits with pointer lock refused",
        "production_engine":"Rust CDP browser driver: refused pointer lock, blocked HTTP(S), stepped mouse drags with Shift modifiers, mid-drag DOM and model reads, Ctrl+Z/Ctrl+A/typing keys and explicit exception audit",
        "source_pin":"b9a5c4c304dedc37e551e95e3fb1a92028e7f9f45840dbe3115fd2b321c32a8d",
        "scope":"packaged slides inspector scrub controls only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-import-link-browser"] = json!({
        "original":"scripts/test-slides-import-link-browser.mjs",
        "original_engine":"Playwright checks File-menu PowerPoint import/export links, one-line rows, tooltips, noopener new tabs, unchanged location and German translations",
        "production_engine":"Rust CDP browser driver: blocked HTTP(S), page-local window.open request recorder (URL, _blank and noopener features), Fetch.requestPaused audit, trusted menu clicks and preferences language switch",
        "source_pin":"a93a5b80e8b86c961fdd77b1d04d14ace34e54970bbe132e713dfd13711c1f0d",
        "scope":"packaged slides File-menu converter links only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-connectors-browser"] = json!({
        "original":"scripts/test-slides-connectors-browser.mjs",
        "original_engine":"Playwright checks that stale connector endpoints in a saved deck route on every slide, in the thumbnail, without dirtying or an undo step, and that loadDoc routes the same way",
        "production_engine":"Rust CDP browser driver: #bento-doc splice into a temporary file, blocked HTTP(S), Rust line-endpoint geometry, thumbnail style reads, undo and loadDoc, and explicit exception audit",
        "source_pin":"9ced8151ef27bd7d64bbfcc8348b15fd0731d4621fe3c5ba86a2272e9ced395f",
        "scope":"packaged slides connector routing on load only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-recovery-off-browser"] = json!({
        "original":"scripts/test-slides-recovery-off-browser.mjs",
        "original_engine":"Playwright plays the host tray store, checks the single long-lived recovery-off notice, the unsaved dot tooltip, the keep-copy control and the sealed-deck guard at source",
        "production_engine":"Rust CDP browser driver: page-local __bento_tray__ host message responder, MutationObserver notice counting, title edits plus Tab, blocked HTTP(S), DOM reads, and editor source assertions",
        "source_pin":"0414ff5182b767b279b5554529ff0020bc778130146680d74dc3c9bf572a33b8",
        "scope":"packaged slides recovery-off notice only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-font-weight-browser"] = json!({
        "original":"scripts/test-slides-font-weight-browser.mjs",
        "original_engine":"Playwright embeds six pinned font files through the real picker and checks declared weights/styles plus 400 vs 700 rendered text widths",
        "production_engine":"Rust CDP browser driver: pinned font fixtures and fontdata.ts, Page.setInterceptFileChooserDialog plus DOM.setFileInputFiles for the real file chooser, blocked HTTP(S), document.fonts.ready and Range width reads",
        "source_pin":"dc33e0efd94c2c28eb5257782cd9c09cb03f1b4d5b53925709893dbcbdb1bdac",
        "scope":"packaged slides embedded font weight picker and rendering only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-save-recovery-browser"] = json!({
        "original":"scripts/test-slides-save-recovery-browser.mjs",
        "original_engine":"Playwright cancels the save picker and checks IndexedDB recovery and version stores before and after a successful download save",
        "production_engine":"Rust CDP browser driver: intercepted Page.handleFileChooser cancel, Browser.setDownloadBehavior with a private download directory, Ctrl+S and IndexedDB databases()/getAll() reads, and exception audit",
        "source_pin":"969287b8e2b9d7b74004ed3c1c8a025a46cf78c8c65170e809a694f80866cac4",
        "scope":"packaged slides save recovery and version baseline only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-swatch-egress-browser"] = json!({
        "original":"scripts/test-slides-swatch-egress-browser.mjs",
        "original_engine":"Playwright routes offline payload URLs and checks Morph picker and Tokens chips never fetch document colours, with a raw url() positive control",
        "production_engine":"Rust CDP browser driver: Rust-owned Fetch fulfilment and egress logging in browser.rs, two tabs on a same-machine collaborator token edit, blocked HTTP(S), real picker clicks and computed-style reads",
        "source_pin":"f131a8e2943660d06360535687a92d6f42d2919a696b81d4b2ac17840cbc9df5",
        "scope":"packaged slides Morph and Tokens swatch colour gating only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-reveal-preview-browser"] = json!({
        "original":"scripts/test-slides-reveal-preview-browser.mjs",
        "original_engine":"Playwright clicks hostile preview SVG shapes across file boot, loadDoc and bento clip paste with a simulated sanitizer bypass",
        "production_engine":"Rust CDP browser driver: #bento-doc splice, MutationObserver attribute planting, Present menu clicks, trusted mouse clicks, DOM frame reads and blocked HTTP(S) egress audit",
        "source_pin":"a6cff7bead0da38d65190fff06cb8edb77cf4d0c0777de77a654514b3e0660dd",
        "scope":"packaged slides Reveal preview-overlay isolation only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-code-fence-browser"] = json!({
        "original":"scripts/test-slides-code-fence-browser.mjs",
        "original_engine":"Playwright types code fences with a real keyboard and checks in-place conversion, splitting, unclosed fences, backtick wrap/unwrap and clipboard pastes",
        "production_engine":"Rust CDP browser driver: per-character Input.dispatchKeyEvent typing with CR Enter, double-click editing, Escape commit, DataTransfer clipboard paste, blocked HTTP(S) and model reads",
        "source_pin":"f52f6af8c67dbc950a76c91a0b4738c1c4252fa89f3abc99b9a8375423b5560e",
        "scope":"packaged slides markdown code-fence editing only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-ghost-cut-browser"] = json!({
        "original":"scripts/test-slides-ghost-cut-browser.mjs",
        "original_engine":"Playwright Shift-clicks shapes, cuts them to a faded ghost with a Bento clipboard payload, checks marquee immunity, Esc restore and move-on-paste",
        "production_engine":"Rust CDP browser driver: real Shift key/mouse modifiers, marquee drag, navigator.clipboard.writeText capture, trusted paste and blocked HTTP(S)",
        "source_pin":"c0822524f96c505358b2e9b7c6a27d9a4743ae06d7baa3b18aca7e0bd3c46858",
        "scope":"packaged slides Ghost Cut only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-color-popover-browser"] = json!({
        "original":"scripts/test-slides-color-popover-browser.mjs",
        "original_engine":"Playwright checks the custom colour popover: swatch click cancellation, square drag live preview and one undo, typed hex/RGB/CSS names, theme swatch links, Esc focus and gradient handles",
        "production_engine":"Rust CDP browser driver: real swatch clicks, square/hue drag, typed values, theme swatch clicks, Esc key, canvas handle drag and blocked HTTP(S)",
        "source_pin":"e926b55e3b241745c5d7d473a70abcea1c1c8b55d1881392f7ff99519fa6c508",
        "scope":"packaged slides colour popover only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-booleans-browser"] = json!({
        "original":"scripts/test-slides-booleans-browser.mjs",
        "original_engine":"Playwright checks vector booleans: contextual bar, subtract with a hole, one-step undo/redo, operation switch, Release, Flatten, keyboard shortcuts and saved-deck format",
        "production_engine":"Rust CDP browser driver: real Shift-clicks, Moveable drag/resize/double-click, rawKeyDown shortcuts, inspector selection and blocked HTTP(S)",
        "source_pin":"e3bcd1960122e3eb1394641da14b0d315322dbe09f0b03bd59315279ebc8ee2e",
        "scope":"packaged slides vector booleans only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-topbar-browser"] = json!({
        "original":"scripts/test-slides-topbar-browser.mjs",
        "original_engine":"Playwright measures the top bar: 30px/44px grid, named wordmark button, Save primary contrast in both themes, real hovers and listener/ResizeObserver leak checks",
        "production_engine":"Rust CDP browser driver: device metrics overrides, computed WCAG contrast, real mouse hovers, keyboard activation, DOMDebugger.getEventListeners and ResizeObserver tracking",
        "source_pin":"b4e05837157f07375ffdcefd49c7f23c4bc0b08930ae9dd3ef211a1aab0fb1f3",
        "scope":"packaged slides top bar only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-math-morph-browser"] = json!({
        "original":"scripts/test-slides-math-morph-browser.mjs",
        "original_engine":"Playwright uses the manual animation clock to verify per-symbol spring travel counter-scaled by the measured morph box",
        "production_engine":"Rust CDP browser driver: spliced #bento-doc deck, manual anim.tick clock, F5/ArrowRight keys and bounding-rect symbol geometry with spring/power2.inOut math",
        "source_pin":"8a6dc76a227356e35efe42db796c4bbe9482341eb0315c54fa17e75f08e787ee",
        "scope":"packaged slides math-morph presentation only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-measure-browser"] = json!({
        "original":"scripts/test-slides-measure-browser.mjs",
        "original_engine":"Playwright checks Alt-hover measuring: gap numbers, zoom units, inspection-only doc, clear conditions, native drag survival and Alt release swallowing",
        "production_engine":"Rust CDP browser driver: rawKeyDown Alt holds with mouse modifiers, zoom clicks, Input.dispatchDragEvent layer drop and computed label/pointer-events reads",
        "source_pin":"fd0cec8b3f85463675550316f673d3a1feb4e831f1ac7232a2d7eff1d9ba59b9",
        "scope":"packaged slides Alt-hover measuring only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-save-copy-browser"] = json!({
        "original":"scripts/test-slides-save-copy-browser.mjs",
        "original_engine":"Playwright checks Save a copy keeps the original open and older vs newer recovery snapshots show the right banner",
        "production_engine":"Rust CDP browser driver: showSaveFilePicker stub, Ctrl+S and menu clicks, spliced deck with relative modified time, IndexedDB recovery planting and reload",
        "source_pin":"495bc14a31be071a9c1917768e26fe6f03a29d83e934b9a9196fddfa5a9671af",
        "scope":"packaged slides Save a copy and recovery banner only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-svg-export-browser"] = json!({
        "original":"scripts/test-slides-svg-export-browser.mjs",
        "original_engine":"Playwright checks SVG export: native vectors, transforms, words, pixel parity with PNG and shadow spill framing",
        "production_engine":"Rust CDP browser driver: private download directory, export panel selects, DOMParser SVG audit and canvas PNG/SVG pixel comparison in the page",
        "source_pin":"c3f46583ffc9f882c5b0979f697d8e9ecc3cfbbc46e28f8d0ed948b73521aa01",
        "scope":"packaged slides SVG export section only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-people-keyproof-browser"] = json!({
        "original":"scripts/test-slides-people-keyproof-browser.mjs",
        "original_engine":"Playwright sends signed and unsigned same-machine presence frames as a v2 owner and checks key-proof wording, remove controls and legacy rooms",
        "production_engine":"Rust CDP browser driver: offline Fetch failures, BroadcastChannel presence frames, WebCrypto P-256 key proof, Share panel DOM reads and exception audit",
        "source_pin":"c3cd0ddeed6c7c43d1e05f736ba366ae21c8f526bc9c717844bc6238d96414e9",
        "scope":"packaged slides people panel key proof only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-share-pop-phone-browser"] = json!({
        "original":"scripts/test-slides-share-pop-phone-browser.mjs",
        "original_engine":"Playwright measures the folded Share popover at 390 and 320px with a 74-character collaborator name and checks viewport bounds and tap targets",
        "production_engine":"Rust CDP browser driver: device metrics and touch overrides, folded menu activation, BroadcastChannel peer, getBoundingClientRect/elementFromPoint probes and blocked WebSockets",
        "source_pin":"a221f392db57904b5534c3690fa587644cf7863d1c15228a9d2715bbc5cdb02c",
        "scope":"packaged slides phone-width Share popover only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-speaker-links-browser"] = json!({
        "original":"scripts/test-slides-speaker-links-browser.mjs",
        "original_engine":"Playwright opens the speaker popup, clicks anchors in previews and grid, and checks that no navigation or network request occurs",
        "production_engine":"Rust CDP browser driver: Target /json/list popup attachment, trusted present-menu clicks, anchor activation, Fetch egress audit and popup exception audit",
        "source_pin":"496b7dee13368e0a668acbfd06c924fdf49b879e0058d6c4aec2c653c7c0963c",
        "scope":"packaged slides speaker-view link safety only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-encrypted-open-browser"] = json!({
        "original":"scripts/test-slides-encrypted-open-browser.mjs",
        "original_engine":"Playwright creates an encrypted deck through the real UI and checks one gate, locked stub, wrong/right password, blob-only loader policy, re-save and self-update re-splice",
        "production_engine":"Rust CDP browser driver: real password dialog, private download directory, CORS-enabled Rust Fetch mock for the shell, strict init-script refusals, Ctrl+S and updates.build",
        "source_pin":"ef7c1eadac63c91c58de1066e75f0a7de91a688cc3cccfba0780f8a63ea5fdbd",
        "scope":"packaged slides encrypted deck open and round-trip only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-lock-browser"] = json!({
        "original":"scripts/test-slides-lock-browser.mjs",
        "original_engine":"Playwright checks locked backdrop marquee/click, Layers and Alt-click reach, ⌘/Ctrl+L, and Delete/Backspace/panel delete on locked or mixed selections",
        "production_engine":"Rust CDP browser driver: real mouse marquee and modifier-key events, Shift/Alt hold keys, clipboard capture and IndexedDB deck reads",
        "source_pin":"0851bfc1f3f52452760c1b950020ee202b5964126a31f6523116c4d3a916f757",
        "scope":"packaged slides element locking only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-hud-browser"] = json!({
        "original":"scripts/test-slides-hud-browser.mjs",
        "original_engine":"Playwright checks the modifier hint line, transform pill, morph pairing badge/ghost/preview scrub, Layers padlock and eye",
        "production_engine":"Rust CDP browser driver: real modifier keyboard/mouse events, element rect probes, preview scrubbing and DOMDebugger listener checks",
        "source_pin":"a9a712526f5b40cb594295e81cd90d1a608fc07cf2cb28a788ed2cd0a7ec8240",
        "scope":"packaged slides canvas HUD and Layers indicators only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-typewriter-browser"] = json!({
        "original":"scripts/test-slides-typewriter-browser.mjs",
        "original_engine":"Playwright drives the manual animation clock and checks code typewriter tokens, editor cursor absence, reduced motion and slide exit",
        "production_engine":"Rust CDP browser driver: spliced #bento-doc deck, window.bento.anim.setManual/tick, F5/Arrow/M keys and DOM token reads",
        "source_pin":"5e8f1f2cc01ddf4b53765cd4e46b7d22cf9111cb58304706485a73c86bafea1c",
        "scope":"packaged slides code typewriter effect only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-frame-drop-browser"] = json!({
        "original":"scripts/test-slides-frame-drop-browser.mjs",
        "original_engine":"Playwright drags Layers rows into auto-layout frames and drags canvas items over/across frame boundaries, checking outline, slot bar, undo and locking",
        "production_engine":"Rust CDP browser driver: page-internal shared-DataTransfer DragEvent sequence for Layers rows and real modifier mouse drags on the canvas",
        "source_pin":"905c2aaa231269a442a4c584a1c3dee48a6ba1c24d57b4ed809ca737148baa73",
        "scope":"packaged slides auto-layout frame drops only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-doc-layout-browser"] = json!({
        "original":"scripts/test-slides-doc-layout-browser.mjs",
        "original_engine":"Playwright checks the saved document's one-line plus assets-last layout, hostile asset escaping, reopening without a phantom Restore banner and shell-gate conformance",
        "production_engine":"Rust CDP browser driver with native shell_gate::gate_file, private download directory, IndexedDB recovery reads and real Ctrl+S",
        "source_pin":"c5df7b3eae9032b57686ea95b9940517eab206dd25eef22d721f3a5d09c9ce63",
        "scope":"packaged slides saved document layout and restore gate only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-sealed-title-browser"] = json!({
        "original":"scripts/test-slides-sealed-title-browser.mjs",
        "original_engine":"Playwright checks neutral tab and speaker titles during password sealing and opening; the identity-sealed section is conditional on build:sealtest",
        "production_engine":"Rust CDP browser driver: real password dialog, MutationObserver toast title capture, speaker popup attachment and download capture",
        "source_pin":"ce49afea4ab640eb35b27ce87e3670c2a1e55d348f4f7c0ad77ae7799cb3d9e3",
        "scope":"packaged slides password-sealed window titles only; identity-seal build:sealtest section skipped when absent, not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-frames-browser"] = json!({
        "original":"scripts/test-slides-frames-browser.mjs",
        "original_engine":"Playwright checks ⇧A frame wrapping, inspector gap re-layout, clipping, live drag, delete/undo and loose-shape card grouping",
        "production_engine":"Rust CDP browser driver: real Shift-key and marquee mouse events, inspector input/Enter, live drag probes and model reads",
        "source_pin":"e77830cf53bbd0850c6a30139894aba1b8f1963fcd1eeffb01481d960e0cbc3b",
        "scope":"packaged slides auto-layout frames only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-render-fixes-browser"] = json!({
        "original":"scripts/test-slides-render-fixes-browser.mjs",
        "original_engine":"Playwright checks morph paint on drawn polygons/strokes/fill layers/gradients, mirrored charts and pictures, clipped export and alt roles",
        "production_engine":"Rust CDP browser driver: manual animation clock, page-internal show DOM probes, SVG export download and inspector reads",
        "source_pin":"e93d2ca16e854106145b0f55a347d5969b3376da296aa5646203d9e738afd30c",
        "scope":"packaged slides render-review fixes only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-menus-ia-browser"] = json!({
        "original":"scripts/test-slides-menus-ia-browser.mjs",
        "original_engine":"Playwright checks top-bar IA, menus, command palette, preferences and multilingual topbar fit",
        "production_engine":"Rust CDP browser driver: real menu clicks, keyboard shortcuts, locale seeds and viewport geometry probes",
        "source_pin":"43badc29ab7e5842e0a85907f2e4fc99af572a68afa297a7c5683d50390ede42",
        "scope":"packaged slides top-bar IA only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-export-section-browser"] = json!({
        "original":"scripts/test-slides-export-section-browser.mjs",
        "original_engine":"Playwright checks PNG/SVG export, blend sanitization, rotated cover and Copy as JSON clipboard payload",
        "production_engine":"Rust CDP browser driver: real export downloads, PNG geometry/pixel reads, clipboard capture and SVG inspection",
        "source_pin":"989096cfba72eb99cf370539268d18554a5fb7960f815f5d27a970bc81169fee",
        "scope":"packaged slides Export section only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-layer-groups-browser"] = json!({
        "original":"scripts/test-slides-layer-groups-browser.mjs",
        "original_engine":"Playwright checks Layers gather/undo, group rows, fold/unfold, context menu and rename flows",
        "production_engine":"Rust CDP browser driver: real clicks, Shift-clicks, double-click and context-menu interactions",
        "source_pin":"1008530817c4d490264015344703e5ed5aa00d4bf9ce9cced7855859649a3a13",
        "scope":"packaged slides Layers grouping only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-speaker-layout-browser"] = json!({
        "original":"scripts/test-slides-speaker-layout-browser.mjs",
        "original_engine":"Playwright checks speaker popup splitters, keyboard resizing, hidden panes and viewport bounds",
        "production_engine":"Rust CDP browser driver: real popup attachment, mouse/splitter drags, keyboard events and viewport probes",
        "source_pin":"f0838ce0ba7ae12132d18251336e4943569608a4aa38e928aa6594f299166dc7",
        "scope":"packaged slides speaker popup layout only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-chrome-rulings-browser"] = json!({
        "original":"scripts/test-slides-chrome-rulings-browser.mjs",
        "original_engine":"Playwright checks D2/D4/D8 chrome rulings, responsive bars, focus rings and theme shadows",
        "production_engine":"Rust CDP browser driver: real menu clicks, keyboard focus, viewport probes and computed contrast",
        "source_pin":"a4e8ab7854b7e78017740aa8b01a6ef87dd08559a4f6d04ec06b41366b7f89b4",
        "scope":"packaged slides chrome rulings only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-fields-browser"] = json!({
        "original":"scripts/test-slides-fields-browser.mjs",
        "original_engine":"Playwright checks the single field look across all element panels and dialogs in both themes",
        "production_engine":"Rust CDP browser driver: per-surface page loads, computed border/fill/radius/height and focus-ring probes",
        "source_pin":"c20a4f89d8a7348083b1e348741f19036ab91217d26e49766836dcec4df99af2",
        "scope":"packaged slides field styling only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-finish-browser"] = json!({
        "original":"scripts/test-slides-finish-browser.mjs",
        "original_engine":"Playwright checks OKLCH colour, tokens, aspect padlock, contrast, alt text and morph link",
        "production_engine":"Rust CDP browser driver: real popover, inspector and keyboard interactions with OKLCH conversion",
        "source_pin":"9fc850d0179fa11ec6e0bcf8566f500e69ede05960aa08fc4ad9b167b29e5d30",
        "scope":"packaged slides inspector-finish features only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-ui-fixes-browser"] = json!({
        "original":"scripts/test-slides-ui-fixes-browser.mjs",
        "original_engine":"Playwright checks gradient-stop keys, Mixed fields, sheet capture, palette shortcuts and reader mode",
        "production_engine":"Rust CDP browser driver: real keys, field input, synthetic shortcuts and #bento-doc reader splice",
        "source_pin":"9cdc340aeb0d32e18bdbd211b1af2a60e958f3938ff1c49b8af4d58db4d1c364",
        "scope":"packaged slides editor-UI fixes only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-chart-tooltip-browser"] = json!({
        "original":"scripts/test-chart-tooltip-browser.mjs",
        "original_engine":"Playwright hovers chart tooltips and checks swatch styles, tooltip rows and egress",
        "production_engine":"Rust CDP driver with Rust-owned Fetch routes serving the spliced deck and recording egress",
        "source_pin":"80193dafb7c72299cc5f0389907502d5eff83e0cce03d28a7fdecb086ff984f1",
        "scope":"packaged slides chart tooltip colour sanitization only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-image-style-browser"] = json!({
        "original":"scripts/test-image-style-browser.mjs",
        "original_engine":"Playwright checks picture fit/radius styling, injected declarations and egress with a page-made load control",
        "production_engine":"Rust CDP driver with Rust-owned Fetch routes serving the spliced deck and recording egress",
        "source_pin":"a3b8a2367e112ebcebf6ec0c32b266240a148a45ac9b48ff8ded0846815f38aa",
        "scope":"packaged slides image style sanitization only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-dash-colours-browser"] = json!({
        "original":"scripts/test-dash-colours-browser.mjs",
        "original_engine":"Playwright checks conditional colour paint, hover handlers and egress in the built dash grid",
        "production_engine":"Rust CDP driver with Rust-owned Fetch routes serving spliced workbooks and recording egress",
        "source_pin":"42fd68b360d9fa6614aeb7266068afec79cd9eb8a7193c2aa79635d707f48fa2",
        "scope":"packaged dash conditional-colour attributes only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-dash-attrs-browser"] = json!({
        "original":"scripts/test-dash-attrs-browser.mjs",
        "original_engine":"Playwright drives hostile column id, width and row-id values live, from a file and under a frozen policy",
        "production_engine":"Rust CDP driver with Rust-owned Fetch routes serving spliced workbooks and recording egress",
        "source_pin":"3725b4c666ab9f86fba2174c3324da688f00ae12dd443d097589eb28b585af2c",
        "scope":"packaged dash grid attribute escaping only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-dash-gate-browser"] = json!({
        "original":"scripts/test-dash-gate-browser.mjs",
        "original_engine":"Playwright drives encrypted, corrupt and ordinary workbooks through the dash password gate and loader",
        "production_engine":"Rust CDP driver with page WebCrypto envelope fixture and #bento-doc splice",
        "source_pin":"17e44b896d5bf3b5860ed18ee62ba466cc6b92af00ca4acdb7297a33b115986b",
        "scope":"packaged dash password gate and loader-mounted contract only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-type-cantopen-browser"] = json!({
        "original":"scripts/test-type-cantopen-browser.mjs",
        "original_engine":"Playwright checks literal-text refusal messages and loadDoc rejection for hostile document blocks",
        "production_engine":"Rust CDP driver with #bento-doc splice, real DOM inspection and blocked HTTP(S)",
        "source_pin":"9db15090ddaa3e6456c26d9945e6b40047334919e79d7c928b736d3f0c116449",
        "scope":"packaged type refusal message and loadDoc gate only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-dash-dates-browser"] = json!({
        "original":"scripts/test-dash-dates-browser.mjs",
        "original_engine":"Playwright types, pastes and evaluates dates/times and formulas in New York locale",
        "production_engine":"Rust CDP driver with real key events, scroll-into-view, synthetic paste, locale/timezone override and format panel",
        "source_pin":"832acab61dac4028c3aee74ff2ee0f2f0c5ed6a6a9923fd10945a099f6003386",
        "scope":"packaged dash date/time parsing and formatting only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-dash-rust-filter-browser"] = json!({
        "original":"scripts/test-dash-rust-filter-browser.mjs",
        "original_engine":"Playwright drives the Rust WASM filter UI and one-press undo barrier",
        "production_engine":"Rust CDP driver with WebAssembly.Module instrumentation, real filter interactions and runtime stats",
        "source_pin":"091a116f380be0f9c3de0f61a4f785d999327deb093393c8379844ce6e0d240b",
        "scope":"packaged dash Rust filter UI only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-spaces-encrypted-browser"] = json!({
        "original":"scripts/test-spaces-encrypted-browser.mjs",
        "original_engine":"Playwright creates a password-protected space through the real UI, reopens it, checks the single gate, unlocks it and checks a refused file",
        "production_engine":"Rust CDP driver with real UI input, #bento-doc splice and explicit exception audit",
        "source_pin":"e49dfe945716c5fbfd985d5a60ae60155333736027cb9ac3c183bde772681474",
        "scope":"packaged spaces encryption round trip only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-dash-entryparse-browser"] = json!({
        "original":"scripts/test-dash-entryparse-browser.mjs",
        "original_engine":"Playwright checks spreadsheet entry parsing, stored values/formats and formula-bar refusal and cancellation",
        "production_engine":"Rust CDP driver with real key events and locked HTTP(S) egress",
        "source_pin":"a2c8952c493f7b2c1660f1cf750e781effc143ec417601045b37d812f643c33a",
        "scope":"packaged dash entry parsing and formula-bar UI only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-dash-rust-pivot-browser"] = json!({
        "original":"scripts/test-dash-rust-pivot-browser.mjs",
        "original_engine":"Playwright creates a pivot, changes aggregation, drills through Rust WASM, checks undo/redo and saves/reopens",
        "production_engine":"Rust CDP driver with WebAssembly.Module instrumentation, real pivot interactions and runtime stats",
        "source_pin":"fb0268837416814b6eadafca0e4374258919dd2ce447d1f6cf050019ac4ad2ea",
        "scope":"packaged dash Rust pivot UI only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-live-edit-styles-browser"] = json!({
        "original":"scripts/test-live-edit-styles-browser.mjs",
        "original_engine":"Playwright shares one deck between two tabs and checks live background and font sanitization on the receiver",
        "production_engine":"Rust CDP driver with same-origin mock routes, two real tabs and blocked remote egress",
        "source_pin":"110ed6db851ea753b48325cb407aef86b3ddba9b19449c64e537681381417543",
        "scope":"packaged slides live-edit style sanitization only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-spaces-rust-calc-browser"] = json!({
        "original":"scripts/test-spaces-rust-calc-browser.mjs",
        "original_engine":"Playwright checks Rust calculator derived answers, trusted edits, WASM fault recovery and offline reopen across locales",
        "production_engine":"Rust CDP driver with locale/timezone override, WebAssembly.Instance instrumentation and showSaveFilePicker stub",
        "source_pin":"bada127d0ce65a468277a2fa261c9e7f46ce7cb566eb2e6e0777de4a8cd33d92",
        "scope":"packaged spaces Rust calculator UI only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-type-reopen-browser"] = json!({
        "original":"scripts/test-type-reopen-browser.mjs",
        "original_engine":"Playwright saves a live document and reopens it, checking Share button, sync and relay room reconnection",
        "production_engine":"Rust CDP driver with in-page relay WebSocket mock, Blob download capture and blocked HTTP(S)",
        "source_pin":"aa43255122b06b55adcb29bf409675937cf262dccad76a3ce8b2e24827e20800",
        "scope":"packaged type saved-file reopen and live room reconnect only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-spaces-rust-query-browser"] = json!({
        "original":"scripts/test-spaces-rust-query-browser.mjs",
        "original_engine":"Playwright checks regional calendar view queries, real Filter UI, lost Rust responses and offline reopen",
        "production_engine":"Rust CDP driver with navigator.language seeding, timezone override, WebAssembly.Instance instrumentation and showSaveFilePicker stub",
        "source_pin":"42befe73e9d8d67eb3797beb93cbf88aff4efcfddfbd23c6f360cae144a4c13d",
        "scope":"packaged spaces Rust query UI only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-type-sinks-browser"] = json!({
        "original":"scripts/test-type-sinks-browser.mjs",
        "original_engine":"Playwright checks hostile SVG embeds and footnote ids in the editor and in print, with a benign positive control",
        "production_engine":"Rust CDP driver with real mouse hover/click and blocked HTTP(S) egress",
        "source_pin":"2d361b51cdcf2208e4a8a14da1e11dabb05b9b2cc881d34fcb4e08d594a1f27d",
        "scope":"packaged type embed and footnote sink sanitization only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-dash-fields-browser"] = json!({
        "original":"scripts/test-dash-fields-browser.mjs",
        "original_engine":"Playwright measures every field and focus ring across all dash panels and dialogs in light and dark theme",
        "production_engine":"Rust CDP driver with theme/3D flag seed, real mouse/keyboard interaction and computed-style audit",
        "source_pin":"3c0879c0ace5a5e20b1471868cd6b515c611b520d9fc134511cf4a6723c830ba",
        "scope":"packaged dash field styling only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-type-rust-pagination-browser"] = json!({
        "original":"scripts/test-type-rust-pagination-browser.mjs",
        "original_engine":"Playwright compares browser Rust pagination with the pre-migration TypeScript planner over real fonts, images, edits, lost replies and save/reopen",
        "production_engine":"Rust CDP driver with SWC TS erasure, WebAssembly.Instance instrumentation and real keyboard input",
        "source_pin":"0f62433b681cf615a7f2f9a97e263eac19942e60347e8fae91dc8db4099d51f2",
        "scope":"packaged type Rust pagination fidelity only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-type-fields-browser"] = json!({
        "original":"scripts/test-type-fields-browser.mjs",
        "original_engine":"Playwright measures every field and focus ring across all type panels and dialogs in light and dark theme",
        "production_engine":"Rust CDP driver with native file chooser, prompt answering, real mouse/keyboard interaction and computed-style audit",
        "source_pin":"935317ae0afa6401655bae4806f5a70bef01541a0a888d547b1e19cbfef1a952",
        "scope":"packaged type field styling only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-dash-panel-context-browser"] = json!({
        "original":"scripts/test-dash-panel-context-browser.mjs",
        "original_engine":"Playwright audits context-sensitive properties rows, number formats, colour-well pixels, checkboxes and Money formula columns",
        "production_engine":"Rust CDP driver with OS colour-scheme emulation, real mouse/keyboard input and CDP clip screenshot pixel reads",
        "source_pin":"8a882d72563b0afdd2f5c1d436ee54f0106d02c76cd16e6b4312b20be29102ef",
        "scope":"packaged dash properties panel only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-inspector-scrub-browser"] = json!({
        "original":"scripts/test-slides-inspector-scrub-browser.mjs",
        "original_engine":"Playwright drives inspector scrubbing, spinbutton arithmetic, pointer-lock refusal/grant and mixed-selection undo",
        "production_engine":"Rust CDP driver with real mouse/keyboard input and pointer-lock stubs",
        "source_pin":"deef4030d21a922ccca317c1e55314ee9378427f206331079af2aa190c27bfdd",
        "scope":"packaged slides inspector scrub only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-pick-layer-browser"] = json!({
        "original":"scripts/test-slides-pick-layer-browser.mjs",
        "original_engine":"Playwright drives stacked-element picking, Alt-click dig, Alt-drag resize, group modifiers, context stack menus and motion-path stand-down",
        "production_engine":"Rust CDP driver with real mouse/keyboard/modifier input",
        "source_pin":"1d69208a3176dbd6c13be9cb90f6dd18f49550f139dd8c233e01ba80becac3a9",
        "scope":"packaged slides element picking only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-type-rust-math-browser"] = json!({
        "original":"scripts/test-type-rust-math-browser.mjs",
        "original_engine":"Playwright compares Rust formula typesetting with the pre-migration TypeScript oracle across editing, printing, refusal and offline reopen",
        "production_engine":"Rust CDP driver with SWC TS erasure, WebAssembly.Instance instrumentation, print-page navigation and real keyboard input",
        "source_pin":"fa0c76e4670f996694723276b2acd2101793e6e5673b65e67cac3b91d6e6a219",
        "oracle_pins":{
            "type/src/math/symbols-compat.ts":"a302b4a75eb7b3eab3489cab764be173a3b7f0f539cd735de1c5dc93f1a5e3d3",
            "type/src/math/parse-compat.ts":"be86ac5f662c06024e831ddb288f1173e6466334c64144c23680bfa988559e33",
            "type/src/math/layout-compat.ts":"1fbca4d549bcefef3665702742d28b5b3d1e7974f5954a45722a37372a3691d8"
        },
        "scope":"packaged type Rust math fidelity only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-spaces-fields-browser"] = json!({
        "original":"scripts/test-spaces-fields-browser.mjs",
        "original_engine":"Playwright measures every field and focus ring across all spaces panels, dialogs and the encrypted password gate in light, dark and OS-dark theme",
        "production_engine":"Rust CDP driver with theme/3D-free media emulation, prompt answering, real mouse/keyboard interaction and computed-style audit",
        "source_pin":"7ff306636622c109995bd7056b7ed0b1aabaef677a91e6cf46ccf508a7202902",
        "scope":"packaged spaces field styling only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-inspector-fixes-browser"] = json!({
        "original":"scripts/test-slides-inspector-fixes-browser.mjs",
        "original_engine":"Playwright drives theme-linked alpha, optional sections, paint rows, arrows/lines/paths, accessible names and CSS rulings in the slides inspector",
        "production_engine":"Rust CDP driver with pointer-lock refusal, real mouse/keyboard input and computed-style audit",
        "source_pin":"6a68982ea1700fb4a6d5876b89649661a2f29941bd71289bfff0c5e95b003ecb",
        "scope":"packaged slides inspector colour/section/scrub behaviour only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-morph-render-browser"] = json!({
        "original":"scripts/test-slides-morph-render-browser.mjs",
        "original_engine":"Playwright drives SVG paint layers, manual-clock show tweens, editor preview scrubbing and paint-layer drag reordering",
        "production_engine":"Rust CDP driver with real mouse/keyboard input and CDP drag-data dispatch",
        "source_pin":"177b52831f3236685e1f2b8d1671b0ca5784f2c870182854cedd65e6c01ee34b",
        "scope":"packaged slides paint and morph fidelity only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-dash-rust-formula-browser"] = json!({
        "original":"scripts/test-dash-rust-formula-browser.mjs",
        "original_engine":"Playwright drives trusted cell entry, currency/percent parsing, aggregates, undo/redo and offline save/reopen in the packaged dash editor",
        "production_engine":"Rust CDP driver with trusted mouse/keyboard events, WebAssembly.Module instrumentation, model reads and explicit exception audit",
        "source_pin":"62245341b3aedfef6d12adc20d300ab9dddeeb69258f21b67bda40d5c098f775",
        "oracle_pins":{"scripts/test-dash-rust-formula.ts":"3bc520a24f8645bb878aaffb7ff9a4ecb39f50aee05c7f7a62036c5d44a20891"},
        "scope":"packaged dash Rust formula browser section only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-rust-runtime-browser"] = json!({
        "original":"scripts/test-rust-runtime-browser.mjs",
        "original_engine":"Playwright drives real Rust history, JSON import, offline save/reopen, English default and persisted Chinese in the packaged slides editor",
        "production_engine":"Rust CDP driver with locale override, trusted mouse/keyboard input, real file write/read and explicit exception/egress audit",
        "source_pin":"f17e9a364fc1de7a104464528dfc9c5444ec25bd3a7b869cc07f7e5c8c18d03a",
        "scope":"packaged slides Rust runtime and locale persistence only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-csp-boot-browser"] = json!({
        "original":"scripts/test-csp-boot-browser.mjs",
        "original_engine":"Playwright serves doctored shells under derived pinned CSP headers and checks the exact loader-only excused refusals",
        "production_engine":"Rust CDP driver with loopback CSP header server, securitypolicyviolation event binding, browser security-log cross-check and independent violation-position analysis",
        "source_pin":"07a4f6b2ed79fc4a635d7d241e53cb53246b5f7cda099f12de9a8cc4b2c36dd6",
        "scope":"pinned-CSP boot refusal backstop only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-svgsafe-policy-browser"] = json!({
        "original":"scripts/test-svgsafe-policy-browser.mjs",
        "original_engine":"Playwright injects the stripped TypeScript sanitizer oracle and checks SVG sanitization policies",
        "production_engine":"Rust CDP driver with native TypeScript erasure and pinned sanitizer oracle injection",
        "source_pin":"23220d219d07d91ff210d58c63160bae8336a5289c48d9bb551eea31d3e51c22",
        "oracle_pins":{"kernel/src/svgsafe.ts":"b2211b3f1e1aa175611c44f1d01ec27f6cf4a252f9979af6acab5a8c87d0470f"},
        "scope":"SVG sanitizer policy and stylesheet scope only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-spaces-recovery-browser"] = json!({
        "original":"scripts/test-spaces-recovery-browser.mjs",
        "original_engine":"Playwright drives a loopback HTTP server, real IndexedDB snapshots and a host store stub over packaged spaces",
        "production_engine":"Rust CDP driver with bounded loopback HTTP server, per-case origin storage isolation, real IndexedDB recovery planting, event-pumped waits and host store message stub",
        "source_pin":"0b3e9179aed65cfe60ffcb657922ed942de5e63cc29c7395058a986017f8e486",
        "scope":"spaces crash-recovery banner and host recovery-off notice only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-talk-boot-browser"] = json!({
        "original":"scripts/test-talk-boot-browser.mjs",
        "original_engine":"Playwright opens the packaged talk from file:// and replays a memory-served saved copy",
        "production_engine":"Rust CDP driver with file:// startup, memory-served mock HTTP route and blocked-request/WebSocket egress audit",
        "source_pin":"aea1b3fb75b02745068954fabc549b4f5da9b273afbd471a13200d0848540ce0",
        "scope":"packaged talk offline startup and saved-copy reopen only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-rust-suite-browser"] = json!({
        "original":"scripts/test-rust-suite-browser.mjs",
        "original_engine":"Playwright boots all eight packaged apps offline and inspects their single embedded WASM module",
        "production_engine":"Rust CDP driver with WebAssembly.Module proxy, locale override, generated-runtime constant check and zero-egress audit",
        "source_pin":"16b137b076cd77c7da533f4c873c4e720b2b3f7fa5ab9db3f1ec5b1206845686",
        "scope":"offline startup of the eight packaged apps only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-mail-i18n-browser"] = json!({
        "original":"scripts/test-mail-i18n-browser.mjs",
        "original_engine":"Playwright drives live mail locale switching, trusted input and reload persistence",
        "production_engine":"Rust CDP driver with zh-CN locale override, trusted mouse/keyboard input, interval/subscription tracking and reload persistence",
        "source_pin":"bc9337ddeeaecf346ab943778bbc1e366e7768aad7c9b90916ce1474b0d3b2a6",
        "scope":"mail live language switching and lifecycle cleanup only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-qr-page-browser"] = json!({
        "original":"scripts/test-qr-page-browser.mjs",
        "original_engine":"Playwright builds the QR page with Node, serves it over loopback HTTP and checks hostile deck isolation",
        "production_engine":"Rust CDP driver with the native QR page builder, bounded loopback HTTP server, url-safe raw-deflate fragments and CSP/egress audit",
        "source_pin":"e49390041dd2de1c7f7bd0ea87a163dd70e18649ff9d6d0dcc03cbdc1abcd049",
        "scope":"QR page playback and hostile-deck isolation only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-mail-rust-search-browser"] = json!({
        "original":"scripts/test-mail-rust-search-browser.mjs",
        "original_engine":"Playwright drives real mail query input and checks Rust search against pinned TypeScript reference oracles",
        "production_engine":"Rust CDP driver with native TypeScript erasure of pinned reference oracles, WebAssembly dispatch proxy and real search input",
        "source_pin":"9acd671492e8fc5c686838dbce307b83685f8eca85251a244b4af6d3e3dc0568",
        "oracle_pins":{
            "mail/src/mime-reference.ts":"ced6f05c86571c6bae55aed01878c93cb88e923601adb3ac7a896d882f030441",
            "mail/src/search-reference.ts":"47ba5e14578ebde76ab56c2f095455d3503ae34c8605bcc55d5c393de5fd79e9",
            "mail/src/thread.ts":"0a920a28d6f8671a64671cfb5b60f62c7bab44e9eb6206d67aab592b177ba051"
        },
        "scope":"mail Rust search projection, scope/date/Unicode filtering and opaque reader only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-mail-boot-browser"] = json!({
        "original":"scripts/test-mail-boot-browser.mjs",
        "original_engine":"Playwright aborts all HTTP/WebSocket, injects a hostile RFC822 message and inspects its opaque srcdoc frame and screenshot",
        "production_engine":"Rust CDP driver with pinned MIME/hostile oracles, out-of-process iframe target attachment, clip screenshot pixel count and egress/WebSocket blocking",
        "source_pin":"789c50456bcae242164568d27189605c5c91f898f636224040c844d13358fd11",
        "oracle_pins":{
            "mail/src/mime-reference.ts":"ced6f05c86571c6bae55aed01878c93cb88e923601adb3ac7a896d882f030441",
            "scripts/lib/mail-hostile.mjs":"db3cac223b26510ad0e430ddd893cf03f5ba7353f3689f535fd9ab7a5d24b041"
        },
        "scope":"hostile mail boot, sandbox isolation and zero egress only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-mail-reader-local-browser"] = json!({
        "original":"scripts/test-mail-reader-local-browser.mjs",
        "original_engine":"Playwright and a loopback HTTP server count real image requests before/after reader consent and check opaque-frame keyboard scrolling",
        "production_engine":"Rust CDP driver with a bounded loopback PNG server, out-of-process iframe target attachment and trusted Tab/PageDown/mouse input",
        "source_pin":"472f2e7ccf6ac1eb9ff51bc98ed84c2a07be6472303340f102713eb2c43c933e",
        "oracle_pins":{
            "mail/src/mime-reference.ts":"ced6f05c86571c6bae55aed01878c93cb88e923601adb3ac7a896d882f030441"
        },
        "scope":"mail reader loopback image consent, tracker/CSS isolation and opaque-frame keyboard scrolling only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-draw-boot-browser"] = json!({
        "original":"scripts/test-draw-boot-browser.mjs",
        "original_engine":"Playwright opens the packaged draw shell, checks the inline loader, starter nodes, scripting surface, save round trip gated by shell-gate.mjs, real drag with undo/redo and the preview still rules, with a password-protected save and zero network",
        "production_engine":"Rust CDP browser driver with the native shell_gate::gate_file authority, blocked HTTP(S) and WebSocket counting, console/exception telemetry, trusted pointer drag and modifier keys, and the real password dialog",
        "source_pin":"49bf552da3250a4815715a8cfb7bb90e22d4e607a3f4f90d71008dc575779e76",
        "scope":"packaged draw boot round trip and drag only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-draw-rust-routing-browser"] = json!({
        "original":"scripts/test-draw-rust-routing-browser.mjs",
        "original_engine":"Playwright checks built draw Canvas, Scene SVG and saved file against pinned TypeScript routing rules and golden drawings",
        "production_engine":"Rust CDP driver with a pinned five-module TypeScript router oracle, golden fixture and WebAssembly dispatch proxy",
        "source_pin":"2252470eadce98d2b2037c53fd740a741f6655afe9c65df2d5ab3c918203759d",
        "oracle_pins":{
            "kernel/src/geom.ts":"f200a11b82cf23f9d3cdb3982356063ba44dfd6f612b040da9e1076d26f13b36",
            "draw/src/msg.ts":"5ca4dd15d93fe212f9f9338c8d75b25f88e55f5b5eefe4412ce8cd162f104ac5",
            "draw/src/kinds.ts":"6d1f96a4c570dcc037109484fd2976667d8609d46bda42332cef3ff9c9be6dd3",
            "draw/src/router-compat.ts":"55ada1a61c661475d6d45a108cb4e3ec917d4372353c6c791540fe30f104973d",
            "draw/src/router2-compat.ts":"5cbdab620bc647443bd5be0d54a114b16c4a2391a97070fcd7a50fbb4a7642db",
            "scripts/lib/draw-golden.mjs":"40855e2468c0b2a802f5bcc2766c56e50a7bef8420ff8a98b14a6a8e0d5b5bd9"
        },
        "scope":"draw Rust connector routing, Canvas/SVG/saved Scene golden routes and single own WASM identity only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-disk-change-browser"] = json!({
        "original":"scripts/test-disk-change-browser.mjs",
        "original_engine":"esbuild bundles kernel/src/save.ts and Playwright exercises real FileSystemFileHandles on a fulfilled secure origin",
        "production_engine":"Rust CDP driver with a pinned five-module TypeScript-erased kernel save oracle, CDP new-document injection and a fulfilled secure origin",
        "source_pin":"02de380cb7b60e5f2a43275c28a5adb16067c89e577dcfb7f85ecfaca0de7d0f",
        "oracle_pins":{
            "kernel/src/brand.ts":"d42745b86a08c07ef8848945f504d62884b3d8a1d6a166902e57528f2a8f0d86",
            "kernel/src/storage.ts":"a9032f01240ee24ca2ba968d8373def1dfe30978cd76e5f57c1f0f7de50a0a77",
            "kernel/src/app.ts":"6f6afb2172a963200d9eaa7bbf7f81e0d56245f3730f9ea9134d557a6ebdb75d",
            "kernel/src/net.ts":"7bd2d3121623730f4d2d2284757f365db637219df1d61a41b8fb53e09bb0b22a",
            "kernel/src/save.ts":"e091df8c5df49ad7ecfd1029a7f39a33ae4f41079f9c8720b060f92feb2659ba"
        },
        "scope":"real FileSystemFileHandle outside-edit guard, keep-mine and load-from-disk only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-talk-rust-text-browser"] = json!({
        "original":"scripts/test-talk-rust-text-browser.mjs",
        "original_engine":"Playwright drives the standalone talk UI with formatting, mentions, search, lost-reply recovery and saved-file reopen",
        "production_engine":"Rust CDP driver with locale override, trusted keyboard input, WebAssembly dispatch corruption probe and saved-file reopen",
        "source_pin":"5ecd064de0508815ac37be10b40603cb3c8962131d94f4ed50897f049082e094",
        "scope":"talk Rust message text, date locales, mentions, search fault recovery and offline reopen only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-mail-rust-mime-browser"] = json!({
        "original":"scripts/test-mail-rust-mime-browser.mjs",
        "original_engine":"Playwright uses a real file chooser and downloads to check mbox import, opaque reader, attachment/source export, composer and draft",
        "production_engine":"Rust CDP driver with pinned MIME oracle, Page.setInterceptFileChooserDialog, DOM.setFileInputFiles, Browser.setDownloadBehavior and OOPIF target attachment",
        "source_pin":"739efff4dd2277b35278404a66ee36422d3f8103eddf3490707dc8821fd03ca9",
        "oracle_pins":{
            "mail/src/mime-reference.ts":"ced6f05c86571c6bae55aed01878c93cb88e923601adb3ac7a896d882f030441"
        },
        "scope":"mail real chooser/mbox import, Unicode summaries, opaque reader, binary attachment/source export, composer and draft only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-mail-sanitize-browser"] = json!({
        "original":"scripts/test-mail-sanitize-browser.mjs",
        "original_engine":"Playwright runs an esbuild-bundled sanitizer as the only layer on unsandboxed pages and observes real loads",
        "production_engine":"Rust SWC TS erasure of the pinned sanitize.ts, dynamic loopback Rust lab server and CDP navigation with per-document sequence markers",
        "source_pin":"afefde1d10eb2a283872115f719685f95b5f15d86950aa3dfdb655d3420dd780",
        "oracle_pins":{"mail/src/sanitize.ts":"df482ce7c1a68345db2295c6e60b3984c44c7c15b875a40ef72f136a8fa9e181"},
        "scope":"mail sanitizer active-content, stylesheet, remote/cid image and link checks only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-agent-reads-browser"] = json!({
        "original":"scripts/test-slides-agent-reads-browser.mjs",
        "original_engine":"Playwright mints P-256 keys with Node WebCrypto, splices a shared deck into the real shell and checks agent-safe reads",
        "production_engine":"Rust CDP driver with Chrome WebCrypto fixture generation, clipboard init script, pinned source and offline Fetch blocking",
        "source_pin":"d2f3707d0f7b30cfaff45402db019e183f786e2950b106e60580980a792402b7",
        "scope":"slides agent-safe reads, clipboard copies, validate(), loadDoc and Replace from JSON session retention only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-type-docx-browser"] = json!({
        "original":"scripts/test-type-docx-browser.mjs",
        "original_engine":"Playwright uses a Node-built WordprocessingML fixture, real file chooser and mocked save picker",
        "production_engine":"Rust stored-ZIP DOCX fixture generator, real CDP file chooser (Page.setInterceptFileChooserDialog + DOM.setFileInputFiles), password init script and offline Fetch blocking",
        "source_pin":"0d09b89a899b39a7c4a2c551c865d24c1e240e45955386b54688a3f101fb2785",
        "oracle_pins":{
            "scripts/fixtures/type-docx.mjs":"56f50a5843711803c1e5f932326bc1311c527ca7a5a39a0bc0822e10e8add83d",
            "kernel/src/convert/zip.ts":"bf4b8023c29752a7a72f54c620d94939ac5512c0eeedb4f4ede153774ad121b9"
        },
        "scope":"type DOCX import review, encrypted/plain saves, undo/redo, refusal cases and capability gates only; not a general Playwright runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-css-balance"] = json!({
        "original":"scripts/test-css-balance.ts",
        "original_engine":"Node TS rig scans git ls-files '*.css' with a hand-written brace tokenizer",
        "production_engine":"Rust char-index brace tokenizer with the same comment/string/url() rules and git ls-files discovery",
        "source_pin":"740b322ab74a1530c86b1be64cf26adb6166603c00c2af321b170af4054bf1da",
        "scope":"negative controls and brace balance of every tracked stylesheet only; not a general CSS validator",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-hint-keys"] = json!({
        "original":"scripts/test-slides-hint-keys.ts",
        "original_engine":"Node TS rig executes the exported SHORTCUT RegExp from slides/src/editor/hints.ts",
        "production_engine":"Rust matcher verified against the pinned KEY and SHORTCUT source definitions",
        "source_pin":"826bcf34b69f8ed6673eadb849b2563a3c31f54c9df60d6cfd25e0f8c3454d83",
        "oracle_pins":{"slides/src/editor/hints.ts":"fa0ba3eda84c91136602e3a5c432f1c091c2ddad104be2b0caeb148f5fcbed3e"},
        "scope":"trailing-parentheses tooltip key-chip classification only; not a general tooltip runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-apphash"] = json!({
        "original":"scripts/test-apphash.ts",
        "original_engine":"Node TS rig hashes shell runtime payload blocks and checks the publish scripts share the helper",
        "production_engine":"Rust regex payload matcher and SHA-256 with pinned helper, payload-type and gate oracle sources",
        "source_pin":"91864cdbfdf2e14d55e709b5ec2de2b26a67b5860cdc42d33ae571d99af06d23",
        "oracle_pins":{
            "scripts/lib/apphash.mjs":"fb856dfb2b996a409b0ab87ca70f09dd753162b37f93754dddf65afd80b41e4e",
            "scripts/lib/payload.mjs":"7976763ffbcee58272d1711d65b062dabbe8d6f1e85abbf1e59b6c972c1cb897",
            "kernel/src/gate1.ts":"c4433f6787235d0c4b0debe28a81aebc19372e891b5bd09b233c9506b4d35c0c"
        },
        "scope":"app payload fingerprint and shared-helper refusal checks only; not a publish orchestrator",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-spaces-size"] = json!({
        "original":"scripts/test-spaces-size.mjs",
        "original_engine":"Node script checks built shell file sizes against scripts/size-budgets.json",
        "production_engine":"Rust size-budget reader with pinned budget oracle",
        "source_pin":"f1b67d8d6e665eb726d3ebca5a3236a4247838033973bc5b7294a5f9eb7b85ea",
        "oracle_pins":{"scripts/size-budgets.json":"402c77915ef52cd2bf289ee1abde1d61c82c45710f7a17dce3d199ad19101a29"},
        "scope":"shell size ceilings and tracked watermarks only; --update rewriting is refused",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-i18n-coverage"] = json!({
        "original":"scripts/test-i18n-coverage.mjs",
        "original_engine":"Node script imports packed.ts and every language pack to check core completeness and pack coverage floors",
        "production_engine":"Rust SWC AST decoder of the generated packed column-major table and pack objects",
        "source_pin":"5991b893b6cb54ebb15997e684e556af480ebd1b71058d302796463a4fc6e8e1",
        "scope":"core 100% completeness and pack coverage floors only; locales are derived from packed.ts, never prose",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-i18n-dead-keys"] = json!({
        "original":"scripts/test-i18n-dead-keys.mjs",
        "original_engine":"Node TS rig scans parsed string literals in slides/src and kernel/src for dead catalog keys",
        "production_engine":"Rust SWC AST literal collection over the same source roots compared to the decoded packed key universe",
        "source_pin":"c868e8e9a076e67e9154a7a1ab7ba4ddabf018ce5a56bf87c768a70d728e02db",
        "scope":"dead catalog key detection for slides core catalogs only; DYNAMIC is pinned empty by the source pin",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-slides-i18n-literals"] = json!({
        "original":"scripts/test-slides-i18n-literals.mjs",
        "original_engine":"Node TS rig parses t('literal') calls and core catalog keys with the TypeScript compiler",
        "production_engine":"Rust SWC AST call/property scanner with LOCALES derived from the pinned build-i18n.mjs",
        "source_pin":"612cd23b84416945b9ebbef8644cd54f7b515a1b3563cd4020c39e1ca827979e",
        "oracle_pins":{"scripts/build-i18n.mjs":"28e0cb5ec2b07071d5583532af2c915d18d94cb767c386dde6f8c9a4bfcabb96"},
        "scope":"literal t() keys present in all eight core catalogs only; dynamic keys remain out of reach",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-doc-index"] = json!({
        "original":"scripts/test-doc-index.mjs",
        "original_engine":"Node script imports home/doc-index.mjs describe() and checks the frozen fixture corpus",
        "production_engine":"Rust UTF-16-exact reimplementation of describe(), SHA-256 text digests and the same corpus",
        "source_pin":"cfffa4272dec186e2e07aacb38ec8c3a5f716bf8223d9ad46a776797c3bdac3b",
        "oracle_pins":{"home/doc-index.mjs":"ca7e992c8059e1e7a69205cc1950dc89759e9bd55e440464a33347cbf8b3ae70","home/fixtures/expected.json":"4c0015b28b6e653ab11e5b8ab47ea7808f332ee55f1dfeff1e9e89d271343b8d"},
        "scope":"document indexer corpus conformance only; not a host search index",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-origin-overrides"] = json!({
        "original":"scripts/test-origin-overrides.ts",
        "original_engine":"Node TS rig imports sharedStorageOrigin from kernel/src/net.ts and pins kernel read sites",
        "production_engine":"Rust reimplementation of sharedStorageOrigin against the same origin states and pinned read-site regexes",
        "source_pin":"8d70f84a0536747f79ab94db83c7b11e8d9177be691c8aff77b6dcb6850fa205",
        "oracle_pins":{"kernel/src/net.ts":"7bd2d3121623730f4d2d2284757f365db637219df1d61a41b8fb53e09bb0b22a","kernel/src/update.ts":"07807a7d15fc0cedf67c87fcbe22ec1260cbef01a7b1c27c557f1aa50a7fb48b","kernel/src/sync/online.ts":"92c0e5afcda2145dacaf5f1deacdd6e54f3a60c808279edf5dfcf18a4c5eddaf"},
        "scope":"origin-trust gate and its two boot-read sites only; not a DOM/network runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-branding"] = json!({
        "original":"scripts/test-branding.mjs",
        "original_engine":"Node script parses catalogs and UI sources with the TypeScript compiler to enforce lowercase bentoo presentation",
        "production_engine":"Rust SWC AST string/property scanner with the equivalent presentation/oldBrand rules and pinned exemptions",
        "source_pin":"6c7f088ab127c5149b40125f1b43016ab427cd2509e1efa96b64c6053a112672",
        "scope":"presented branding and concrete legacy compatibility contracts only; not a full TypeScript linter",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-anim-inline"] = json!({
        "original":"scripts/test-anim-inline.ts",
        "original_engine":"Node TS rig drives a fake DOM through warnIfUntransformable and checks the kernel source",
        "production_engine":"Rust reimplementation of the guard decision with pinned kernel/src/anim.ts source identity checks",
        "source_pin":"fe49df844f5a91a41f7f5475c39290740d0226e6477d6b8cd8767794379b395f",
        "oracle_pins":{"kernel/src/anim.ts":"07ee321f5a4d48c48ffa9b766625f40bf187f6aa46525b248d60826f283afd33"},
        "scope":"inline-transform tripwire unit decision and source wiring only; not a layout runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-return-gate"] = json!({
        "original":"scripts/test-return-gate.ts",
        "original_engine":"Node TS rig imports kernel/src/returngate.ts against a fake localStorage and location",
        "production_engine":"Rust reimplementation of the remembered-name state and offer/gate policy with pinned kernel oracles",
        "source_pin":"be06600dadd2e45fa62ae60d66e3e08ac650fe31865b3e2499056d610f78325a",
        "oracle_pins":{"kernel/src/returngate.ts":"6df1bd316d1ba09f6a6d34441a348f2c4c76759bc2bd50bef51fcfbff42e2653","kernel/src/storage.ts":"a9032f01240ee24ca2ba968d8373def1dfe30978cd76e5f57c1f0f7de50a0a77"},
        "scope":"returning-visitor state and offer matrix only; not a DOM/viewer runner",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-blobs"] = json!({
        "original":"scripts/test-blobs.ts",
        "original_engine":"Node TS rig imports the kernel blob facade with a stubbed global fetch and Node WebCrypto",
        "production_engine":"Real Chrome WebCrypto running the SWC-erased kernel blob module with a Rust-owned mock relay fetch route",
        "source_pin":"4e1eaa79c072c70a200441d64a83ff5f5611adf1cd8ffb029adbc9a7bbdb7b30",
        "oracle_pins":{"kernel/src/sync/blobs.ts":"814f041dda20ac386f3f8b5973c8502dd835f2ec4c5e5535c7744317a8b7a41b","slides/src/sync/blobs.ts":"5e8a06d192ca4d58832c2baf1185241302d719e210c0016df549f70d6a7eebb9"},
        "scope":"blob content-address substitution, GCM corruption and 404 handling only; IndexedDB cache is pinned absent as in the original",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-enc-title"] = json!({
        "original":"scripts/test-enc-title.ts",
        "original_engine":"Node TS rig source gate plus optional jsdom whole-file scan",
        "production_engine":"Real Chrome running the SWC-erased kernel save/app/brand/net/storage modules with Rust-owned loopback mock routes and real WebCrypto",
        "source_pin":"b39ba396f0db505f0946263a8d699ddfd599ddb21358ffb0297998b2843e9b13",
        "oracle_pins":{"kernel/src/save.ts":"e091df8c5df49ad7ecfd1029a7f39a33ae4f41079f9c8720b060f92feb2659ba","kernel/src/app.ts":"6f6afb2172a963200d9eaa7bbf7f81e0d56245f3730f9ea9134d557a6ebdb75d","kernel/src/brand.ts":"d42745b86a08c07ef8848945f504d62884b3d8a1d6a166902e57528f2a8f0d86","kernel/src/net.ts":"7bd2d3121623730f4d2d2284757f365db637219df1d61a41b8fb53e09bb0b22a","kernel/src/storage.ts":"a9032f01240ee24ca2ba968d8373def1dfe30978cd76e5f57c1f0f7de50a0a77"},
        "scope":"encrypted title, preview veto, suggested filename and bento/enc envelope across all four apps; neutral <title> matches configured appName",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-maths-coverage"] = json!({
        "original":"scripts/test-maths-coverage.ts",
        "original_engine":"Node TS rig imports the maths-lite TS modules and treeKey to compare 1237 frozen Temml forms",
        "production_engine":"Real Chrome running the SWC-erased maths-lite and mathml-tree modules with Rust-owned loopback fixture routes",
        "source_pin":"8c29f46520441a93c608071d5976f619a505a4e3d43cf392a4eddf37ad160a18",
        "oracle_pins":{"scripts/fixtures/maths-coverage.json":"c743dcf2ddd23ab26ca3b3e90ec6e5f633b76911496d3bf7db15f7e9e5e45e01","scripts/fixtures/maths-common.json":"95c07be8f157b3828f9ace8f894cf79e9b74c688672c952aad7164a8562dc1a9","scripts/lib/mathml-tree.ts":"2741bc70de2ae0e8e0253d0f663263bb1b19b4acdea16eed1dc3e2e9a095d088","slides/src/maths/index.ts":"3881f9ea1bddd162c11c69501f960e2fb8e3e7f68032a283bf19e62957f9dee9"},
        "scope":"covered-command, render floor, tree-identical floor and common-tier gates only; --update fixture rewriting is refused",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-webext-i18n-runtime"] = json!({
        "original":"scripts/test-webext-i18n-runtime.mjs",
        "original_engine":"Node ESM rig imports home/webext/src/i18n.js with mocked storage, chrome and fetch",
        "production_engine":"Real Chrome loading the real i18n.js from loopback routes with only preference storage replaced and real locale catalogs",
        "source_pin":"a5444ec07f793e2e60980e65f5e046d720e75587cf9b675a0a5188d5b6d60024",
        "oracle_pins":{"home/webext/src/i18n.js":"9c9feaa0b6177a5a4de0f029d91f17b6f450f929ccebb3496362e8a415bbdec3","home/webext/_locales/en/messages.json":"df3c10512d29ee1dbf001f207a6ae9b2c22bef42c046c24f120b69928c74032e"},
        "scope":"first-run English, saved choices, fallback, substitutions, direction and explicit automatic mode only",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-store-backstop"] = json!({
        "original":"scripts/test-store-backstop.ts",
        "original_engine":"Node TS rig bundling fake-indexeddb and erased kernel autosave/save modules",
        "production_engine":"Real Chrome IndexedDB running the SWC-erased kernel autosave/save/app/docstore modules over a clean loopback origin",
        "source_pin":"e6d1cf8ff04f8fa78cadd6e1dff575cf87393792968692c5775403ee6e46438a",
        "oracle_pins":{"kernel/src/autosave.ts":"1d44be21c6a25e81e1d77d51c2a24c84348504a19eebb3c1b2ae884b443d34c7","kernel/src/docstore.ts":"ec77d566ae551c8831164a5296446a74d33f6aa6870f3f3bf58e319d3e33137b","kernel/src/save.ts":"e091df8c5df49ad7ecfd1029a7f39a33ae4f41079f9c8720b060f92feb2659ba"},
        "scope":"sealed-body recover/version refusal, refusal counter and sealed purge of current and legacy IndexedDB databases",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-zip-bomb"] = json!({
        "original":"scripts/test-zip-bomb.ts",
        "original_engine":"Node TS rig imports kernel/src/convert/zip.ts and uses Node CompressionStream",
        "production_engine":"Real Chrome CompressionStream running the SWC-erased kernel zip module against crafted small archives",
        "source_pin":"11d669bd8dd81d9dae264f685643e0217926b0ddbc826c180f912c1af5b498f1",
        "oracle_pins":{"kernel/src/convert/zip.ts":"bf4b8023c29752a7a72f54c620d94939ac5512c0eeedb4f4ede153774ad121b9"},
        "scope":"declared-size and hard-ceiling bomb refusals, intact legitimate entry and stored-size lie",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-code-palette"] = json!({
        "original":"scripts/test-code-palette.ts",
        "original_engine":"Node TS rig imports slides/src/code.ts and slides/src/palette.ts with source text checks",
        "production_engine":"Real Chrome running the SWC-erased code/diff/tokenize/palette modules with pinned loopback source routes",
        "source_pin":"8023592297bba2278df4db4874b9d159fbc788bc2e3c5dc70f159276102de461",
        "oracle_pins":{"slides/src/code.ts":"e3b416aabb519d8d422b6474bd14a4d7e36131d285a61b15ff716ab2ccc91bfb","slides/src/editor/inspector/slide.ts":"c6d10e60efa73fc173d04a9c1f5882a428971c353c6161ad1db6649cfb149a9f"},
        "scope":"CODE_SCOPES, built-in and starter-deck palette, panel/renderer source contracts and empty accent slots",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-type-i18n"] = json!({
        "original":"scripts/test-type-i18n.ts",
        "original_engine":"Node TS rig sweeps t() keys with a char-by-char walk and evaluates generated catalog modules",
        "production_engine":"Rust char-index key sweep with SWC AST catalog parsing and pinned directory/fixture hashes",
        "source_pin":"0d70e1a4c5492968953e855f0155c4feacdea9ef493077fcf00550f72cc7918d",
        "oracle_pins":{"scripts/build-type-i18n.mjs":"ba7b46eadbc626ee6dbdcf8ab1b07be16e2ddb0e595fd8623c283f7e239339ee","type/src/i18n/packed.ts":"bf34cc078995afca73035b2a62b2c4b1c501c949eb491a58e976668f161caa4a","type/src":"7743bcc0420d118e0c7d087137e49e843a47c8f125d451d7b27e288ab4392ea0"},
        "scope":"locale key parity, source coverage, placeholders, stale keys and packed-table agreement across 8 locales",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-check-ios-release-history"] = json!({
        "original":"scripts/test-check-ios-release-history.mjs",
        "original_engine":"Node ESM rig spawns check-ios-release-history.mjs against throwaway P-256 keys and in-memory site/bundle fixtures",
        "production_engine":"Rust reimplementation of the fail-closed history gate with pinned P-256 ECDSA P1363 signatures and throwaway OsRng keys",
        "source_pin":"21b629b393fc6a3c0b19727dd1b4f3752752ad284a1b68270243a4271dbb4a33",
        "oracle_pins":{"scripts/check-ios-release-history.mjs":"0384453d83cd5bc6cee877f5b4339c6dc5c606f61a24f1dd8dc02008e60e204a","scripts/apps.mjs":"9b9463db5460482f2a8b3458b4694d3d1ab0c1d36846f037b6587e7d551bce52"},
        "scope":"missing/older/tampered/foreign-key/wrong-app refusal, current and successor pass, and --warn behavior only; no release key is read",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-form-i18n"] = json!({
        "original":"scripts/test-form-i18n.ts",
        "original_engine":"Node TS rig sweeps t() keys, evaluates catalogs and spawns the generator with --check",
        "production_engine":"Rust shared key sweep/SWC catalog parser with byte-for-byte reproduction of the generated packed.ts body",
        "source_pin":"d660d2f7ce1e9ad108c0b7c8073b06f16bdb8598cef0e3bac4b7dafb0cb2d746",
        "oracle_pins":{"scripts/build-form-i18n.mjs":"17f5a1818a44ef979e6ca679bb807393466fda7a11ad512a394bacb02426ffd6","form/src/i18n/packed.ts":"880237a67cec060be6ad694413043075715cf0725dc9b15d4f748ca56a1d3d32","form/src":"58955ab7b914297837cc57e258135e200744dbd8070b2cc42e3d871720896961"},
        "scope":"generator-derived locale list, picker parity, key drift, source coverage, placeholders, ellipses, empty translations, packed table and byte-for-byte --check",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-home-android-probe-excluded"] = json!({
        "original":"scripts/test-home-android-probe-excluded.mjs",
        "original_engine":"Node ESM rig checks gradle classpath listings and dex bytes from external paths",
        "production_engine":"Rust reimplementation of the pinned checkDeps/checkDex rules over deterministic synthetic classpath and dex fixtures with fail-closed controls",
        "source_pin":"4433fd6daed1c211006470188755e556f172d57688884db91c78638d57b509fa",
        "oracle_pins":{},
        "scope":"release classpath and dex exclusion rules, four probe marks, known-dependency/class positive controls and four refusal controls",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-seal-gate"] = json!({
        "original":"scripts/test-seal-gate.mjs",
        "original_engine":"Node rig reads the release and sealtest shells and calls shell-gate's gateShell/checkNoTestSeal",
        "production_engine":"Rust native shell-gate over the built release shell and a synthetic deflated-b64 sealtest payload carrying the hook",
        "source_pin":"7cb5307bb49348b086a423b81be66f1a8ca65057ae5f98209b0db2b720818310",
        "oracle_pins":{"slides/package.json":"7ff593ac3b68c1cce749e7eec24222d286db50e1abe9bc7d064064bddc427eee","scripts/shell-gate.mjs":"50a48ef7af4f8acd00d82e113c0b80df38b60a47f3967df926aab4e31225ceee"},
        "scope":"deflated-payload hook detection, raw-HTML negative control, checkNoTestSeal on the release shell and full gate pass only; no release key or publication is touched",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-suite-preview"] = json!({
        "original":"scripts/test-suite-preview.mjs",
        "original_engine":"Node spawns preview-suite.mjs and fetches its eight app routes and read-only boundaries",
        "production_engine":"Rust SWC AST metadata reader and bounded loopback HTTP server/client with the pinned route table",
        "source_pin":"dc530a348f7bdfdc24a7b30a0019b060935e8016ad621fc094f4934749eb8a64",
        "oracle_pins":{"scripts/preview-suite.mjs":"b67c7545855f96093fbf5c3623d7e42e0ee280612bd43e76175a9cd3e04eeb64","home/local-preview/apps.mjs":"579369b8f33f25af5e1383e89f3f49a266e0db27787a9e5c8234c319495bc162","home/local-preview/catalogs.mjs":"4288c42d842ab24edd69cbc23010dcfa89369dcb6a1bbe0e865e69ddb79551dc"},
        "scope":"eight built app shells, complete catalogs, English default, 404/405/HEAD route boundaries; loopback only",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-media-autoplay"] = json!({
        "original":"scripts/test-media-autoplay.ts",
        "original_engine":"Node bundles render.ts/model.ts with esbuild and asks headless Chrome --dump-dom for data-autoplay presence",
        "production_engine":"Rust erase + transitive ESM loopback route graph executed in real Chrome over CDP, asserting hasAttribute on rendered audio/video nodes",
        "source_pin":"9668bf1eb210b9320479f08ff22d3dec290870e5f87f3ad0d7d3d8c66a3d80a7",
        "oracle_pins":{"media-autoplay module graph":"5a9be7a446c5ac46803c8eb59cb394ee7912187aa272253a4558c160a999f07c"},
        "scope":"audio/video autoplay off carries no data-autoplay attribute, autoplay on carries data-autoplay=\"1\", and no egress outside the lab origin",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-home-launch"] = json!({
        "original":"scripts/test-home-launch.mjs",
        "original_engine":"Node vm runs home/bridge.js against a fake native host with first-begin rules",
        "production_engine":"Real Chrome realm via CDP with the pinned bridge.js and the same fake host rule",
        "source_pin":"6c40b6a5eec2d0706833753a2a3c40828ce5172871e3e931eadd98eb6e3412dd",
        "oracle_pins":{"home/bridge.js":"a007bb96f2917804784049f18f6e6e5a8404a7881795ab290077eb262f05d789"},
        "scope":"lazy launchQueue adoption, write-back, refused first begin, plain browser, native accessor, read-only grant and junk consumers",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-shell-unsupported-notice-browser"] = json!({
        "original":"scripts/test-shell-unsupported-notice-browser.mjs",
        "original_engine":"Node builds synthetic shells with postbuild-compress.mjs and drives Chromium via Playwright with TextDecoder removed",
        "production_engine":"Native pack_html synthetic shells for each app + real Chrome over CDP with the pinned loader and pack assets and TextDecoder removed",
        "source_pin":"5cc1db73075c1b58d5f67af50e3eaa55128b67f65832b0bb6207990a0d65b969",
        "oracle_pins":{"tools/bentoo-cli/src/pack/assets/loader.js":"8e73cb3ddf60197d966218c22e6648a9a59d0e7462b9d76a2c7d2922060c9abf","scripts/postbuild-compress.mjs":"f3815234aab76c1a26270d18693c60f2119379ca1d5492a21b258e2e463718f2"},
        "scope":"loader unsupported-browser notice names each app's kind of file and the built slides shell only",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-shell-loader-published-browser"] = json!({
        "original":"scripts/test-shell-loader-published-browser.mjs",
        "original_engine":"Node builds synthetic shells with postbuild-compress.mjs and drives Chromium via Playwright",
        "production_engine":"Native pack_html cascade loader + real Chrome over CDP with the pinned loader asset",
        "source_pin":"39690ac622620c0f49aac274ea388c414825a7f9d01b1baf0d57bfc5f948dbb6",
        "oracle_pins":{"tools/bento-cli/src/pack/assets/loader.js":"8e73cb3ddf60197d966218c22e6648a9a59d0e7462b9d76a2c7d2922060c9abf","scripts/postbuild-compress.mjs":"f3815234aab76c1a26270d18693c60f2119379ca1d5492a21b258e2e463718f2"},
        "scope":"mounted/locked/refused/nothing/markup published contract across every-path, blob-only and import.meta variants",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-shell-standalone"] = json!({
        "original":"scripts/test-shell-standalone.mjs",
        "original_engine":"Node scans plaintext and inflated payloads with gate1/payload libs and boots shells in Playwright with network blocked",
        "production_engine":"Rust native shell payload/address scan plus re-deflate positive controls and file:// Chrome boot with HTTP(S) and WebSocket refused",
        "source_pin":"83e601e5b5b047a94c9f244a8f2f3e55a0c34da1f0ca23de36e1d364b92e792f",
        "oracle_pins":{"kernel/src/gate1.ts":"c4433f6787235d0c4b0debe28a81aebc19372e891b5bd09b233c9506b4d35c0c","scripts/lib/payload.mjs":"7976763ffbcee58272d1711d65b062dabbe8d6f1e85abbf1e59b6c972c1cb897"},
        "scope":"allowed bento.page addresses, navigation sinks, hostname tests, planted compressed runtime controls and network-free file:// boot of every built and frozen shell",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-publish-gate"] = json!({
        "original":"scripts/test-publish-gate.mjs",
        "original_engine":"Node rig imports site-inventory.mjs and checks deletion grouping, exclusions, superseded packs and walk()",
        "production_engine":"Rust pinned site-inventory algorithms over synthetic published/staged trees and a disposable temp tree",
        "source_pin":"42d7c9612ed908070b54c31ded28dd4662e15ab22652d6c6ccea15714a1901f4",
        "oracle_pins":{"scripts/site-inventory.mjs":"f2ae928ca238503c017ed84727203f2df80d1276ecb0e1ff9cb5f795e2bb801c"},
        "scope":"fail-closed missing-artifact detection, mirror exclusions, deletion grouping, and superseded language-pack replacement; no publication or deletion is performed",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-home-web-out"] = json!({
        "original":"scripts/test-home-web-out.mjs",
        "original_engine":"Node rig calls home-web-release.mjs within/prepareHomeWebOut/holdsEarlierBuild over symlink and case variants",
        "production_engine":"Rust pinned home_release::paths folder-identity containment and earlier-build decision over the same synthetic variants",
        "source_pin":"f04e8da17a531c395c0e62d9c80033fa3c59f7d14887f7cc81895453ce5cbdaf",
        "oracle_pins":{"scripts/home-web-release.mjs":"a85f7afec9973b11f775992759d1008f9e210414a4780e44c7e5e632cec9db22"},
        "scope":"identity-based site/published-tree containment, symlink/case/..hw/dangling-link/spelling rules and earlier-build admission; read-only plan, never creates or empties folders; macOS firmlink row skipped off Darwin",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-home-web-apex-crawl"] = json!({
        "original":"scripts/test-home-web-apex-crawl.mjs",
        "original_engine":"Node crawls site-src/ pages, scripts and header files, then re-runs itself on three mutated copies",
        "production_engine":"Rust static crawl with the original regexes and three in-memory mutants, including planted positive controls",
        "source_pin":"5d63a51dba673aaec09aa388c1b00040bdd3fb106964d6dcf4f381b5fa5bc1c3",
        "oracle_pins":{},
        "scope":"no unclicked apex navigation into home.bento.page via meta refresh, form, script sinks, Refresh/Location headers or redirect rules; plain links allowed; auto-redirect/meta-refresh/refresh-header mutants killed",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-home-inspector"] = json!({
        "original":"scripts/test-home-inspector.mjs",
        "original_engine":"Node extracts the INSPECTOR_HTML script from DocumentOrigin.kt and executes it against a fake IndexedDB/localStorage origin",
        "production_engine":"Real Chrome realm via CDP running the same pinned shipped script against the cursor-only fake origin harness",
        "source_pin":"a21f02eecee8f070bc8215a396c6af438215badebd5fde1a6f5427617c56252c",
        "oracle_pins":{"home/android/app/src/main/java/page/bento/home/DocumentOrigin.kt":"30cf0ddd1f2a535de76ea6d04286010b80e327088e355e818968053c3fe664d2"},
        "scope":"cursor-only key reads, autosave/handle/member attribution, empty/unknown/unattributable refusal, no indexedDB.databases() fail-closed and list-only database opens",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    report["native_tooling_boundaries"]["test-release-history"] = json!({
        "original":"scripts/test-release-history.ts",
        "original_engine":"Node drives release-pins/release-history/sign-history with a throwaway P-256 TEST key",
        "production_engine":"Rust gate-1 pin scanner, release-history append/anti-rollback rules and native sign-history with a throwaway P-256 TEST key; never touches release keys",
        "source_pin":"f24fac7b56bd7687444968ba4407a65b6019842a720e8f19de5000f2b5c01cf7",
        "oracle_pins":{
            "scripts/lib/release-history.mjs":"6405cb5cedd793793241714f9e722a20e5354faf5763fa1824bf0f0fba85c807",
            "scripts/lib/release-pins.mjs":"86e0aa0029fcfec8bf3b915a7f13a7c6f16f864d37b1b97387f2ec27b2adc0c9",
            "scripts/sign-history.mjs":"d076ca9302ef513efd43774ee9a2c7d83aad2812135370cd795e841d02d2a109",
            "scripts/sign-payload.mjs":"6f2c66d694ed87cd5a4864a5acbb0746db31803bc46784b21976d63d01166104",
            "kernel/src/gate1.ts":"c4433f6787235d0c4b0debe28a81aebc19372e891b5bd09b233c9506b4d35c0c"
        },
        "scope":"append-only nextHistory, host acceptHistory anti-rollback, ONE-release matchRelease on EVERY block, the 2026-10-21 grammar and sign-history end to end with a TEST key",
        "execution_status":"not executed by the static inventory",
        "playwright_credit":false,"historical_test_count_credit":false,"sweep_eligible":false,"release_eligible":false
    });
    let areas = report["remaining_areas"].as_array_mut().unwrap();
    *areas.last_mut().unwrap() = json!("remaining host/server development, other Worker profiles and options, directory drill, complete guestbook daemon regression and publication orchestration");
    report
}
pub fn inventory(root: &Path) -> io::Result<Value> {
    let mut paths = vec![];
    files(&root.join(".github"), &mut paths)?;
    paths.sort();
    let (mut commands, mut actions, mut rigs) = (vec![], vec![], BTreeSet::new());
    for path in &paths {
        let relative = path
            .strip_prefix(root)
            .map_err(|_| invalid("workflow outside repository"))?
            .to_string_lossy()
            .replace('\\', "/");
        inspect(
            &relative,
            &fs::read_to_string(path)?,
            &mut commands,
            &mut actions,
            &mut rigs,
        );
    }
    let remaining = commands
        .iter()
        .filter(|v| v["kind"] == "legacy-node-command")
        .count();
    let mut native = vec![
        "runtime/tests/abi.mjs".to_string(),
        "runtime/tests/apps.mjs".to_string(),
        "scripts/test-runtime-isolation.mjs".to_string(),
    ];
    native.extend(crate::script_tests::available_sources());
    native.extend(crate::source_file_tests::available_sources());
    native.push("scripts/test-ci-registered.ts".into());
    native.push("scripts/test-spaces-save-browser.mjs".into());
    native.push("scripts/test-slides-save-browser.mjs".into());
    native.push("scripts/test-slides-audience-gate-browser.mjs".into());
    native.push("scripts/test-slides-backslash-browser.mjs".into());
    native.push("scripts/test-slides-table-radius-browser.mjs".into());
    native.push("scripts/test-slides-sidebar-drop-end-browser.mjs".into());
    native.push("scripts/test-slides-steady-chrome-browser.mjs".into());
    native.push("scripts/test-type-boot-browser.mjs".into());
    native.push("scripts/test-type-find-browser.mjs".into());
    native.push("scripts/test-slides-code-run-exit-browser.mjs".into());
    native.push("scripts/test-slides-fmtbar-indent-browser.mjs".into());
    native.push("scripts/test-slides-hover-steady-browser.mjs".into());
    native.push("scripts/test-slides-empty-fold-browser.mjs".into());
    native.push("scripts/test-slides-typed-list-browser.mjs".into());
    native.push("scripts/test-slides-bullet-indent-browser.mjs".into());
    native.push("scripts/test-slides-paste-spaces-browser.mjs".into());
    native.push("scripts/test-slides-autolink-browser.mjs".into());
    native.push("scripts/test-slides-command-palette-browser.mjs".into());
    native.push("scripts/test-slides-hints-browser.mjs".into());
    native.push("scripts/test-slides-stacks-browser.mjs".into());
    native.push("scripts/test-slides-drag-copy-browser.mjs".into());
    native.push("scripts/test-slides-scrub-coverage-browser.mjs".into());
    native.push("scripts/test-slides-press-handoff-browser.mjs".into());
    native.push("scripts/test-slides-segmented-browser.mjs".into());
    native.push("scripts/test-slides-handles-browser.mjs".into());
    native.push("scripts/test-slides-help-sheet-browser.mjs".into());
    native.push("scripts/test-slides-copy-browser.mjs".into());
    native.push("scripts/test-slides-laser-release-browser.mjs".into());
    native.push("scripts/test-slides-select-tool-browser.mjs".into());
    native.push("scripts/test-slides-figma-paint-browser.mjs".into());
    native.push("scripts/test-slides-paste-position-browser.mjs".into());
    native.push("scripts/test-slides-inspector-tabs-browser.mjs".into());
    native.push("scripts/test-slides-inspector-look-browser.mjs".into());
    native.push("scripts/test-slides-ux-craft-browser.mjs".into());
    native.push("scripts/test-slides-polish3-browser.mjs".into());
    native.push("scripts/test-slides-ux-morph-browser.mjs".into());
    native.push("scripts/test-slides-ux-brand-browser.mjs".into());
    native.push("scripts/test-slides-components-browser.mjs".into());
    native.push("scripts/test-slides-ux-inspector-browser.mjs".into());
    native.push("scripts/test-slides-paint-browser.mjs".into());
    native.push("scripts/test-slides-insert-tools-browser.mjs".into());
    native.push("scripts/test-slides-ux-canvas-browser.mjs".into());
    native.push("scripts/test-slides-notes-pane-browser.mjs".into());
    native.push("scripts/test-dash-chrome-browser.mjs".into());
    native.push("scripts/test-dash-gestures-browser.mjs".into());
    native.push("scripts/test-dash-firstrun-browser.mjs".into());
    native.push("scripts/test-form-password-browser.mjs".into());
    native.push("scripts/test-draw-png-browser.mjs".into());
    native.push("scripts/test-type-sealed-browser.mjs".into());
    native.push("scripts/test-dash-sealed-browser.mjs".into());
    native.push("scripts/test-slides-sealed-guards-browser.mjs".into());
    native.push("scripts/test-spaces-sealed-browser.mjs".into());
    native.push("scripts/test-dash-pivotchart-browser.mjs".into());
    native.push("scripts/test-type-password-browser.mjs".into());
    native.push("scripts/test-type-printframe-browser.mjs".into());
    native.push("scripts/test-mail-invite-browser.mjs".into());
    native.push("scripts/test-mail-outgoing-browser.mjs".into());
    native.push("scripts/test-mail-calendar-browser.mjs".into());
    native.push("scripts/test-dash-xlsx-canvas-browser.mjs".into());
    native.push("scripts/test-slides-css-egress-browser.mjs".into());
    native.push("scripts/test-mail-reader-browser.mjs".into());
    native.push("scripts/test-slides-chrome-polish-browser.mjs".into());
    native.push("scripts/test-type-fuzz-browser.mjs".into());
    native.push("scripts/test-signin-host-browser.mjs".into());
    native.push("scripts/test-mail-cache-browser.mjs".into());
    native.push("scripts/test-slides-people-tiers-browser.mjs".into());
    native.push("scripts/test-slides-disk-change-browser.mjs".into());
    native.push("scripts/test-slides-copy-slides-browser.mjs".into());
    native.push("scripts/test-slides-shift-select-browser.mjs".into());
    native.push("scripts/test-slides-minimal-doc-browser.mjs".into());
    native.push("scripts/test-slides-caret-ring-browser.mjs".into());
    native.push("scripts/test-slides-shortcuts-ui-browser.mjs".into());
    native.push("scripts/test-slides-topbar-stable-browser.mjs".into());
    native.push("scripts/test-slides-table-nostyle-browser.mjs".into());
    native.push("scripts/test-slides-sidebar-click-browser.mjs".into());
    native.push("scripts/test-slides-preview-tiers-browser.mjs".into());
    native.push("scripts/test-slides-font-lifecycle-browser.mjs".into());
    native.push("scripts/test-slides-scrub-browser.mjs".into());
    native.push("scripts/test-slides-import-link-browser.mjs".into());
    native.push("scripts/test-slides-connectors-browser.mjs".into());
    native.push("scripts/test-slides-recovery-off-browser.mjs".into());
    native.push("scripts/test-slides-font-weight-browser.mjs".into());
    native.push("scripts/test-slides-save-recovery-browser.mjs".into());
    native.push("scripts/test-slides-swatch-egress-browser.mjs".into());
    native.push("scripts/test-slides-reveal-preview-browser.mjs".into());
    native.push("scripts/test-slides-code-fence-browser.mjs".into());
    native.push("scripts/test-slides-ghost-cut-browser.mjs".into());
    native.push("scripts/test-slides-color-popover-browser.mjs".into());
    native.push("scripts/test-slides-booleans-browser.mjs".into());
    native.push("scripts/test-slides-topbar-browser.mjs".into());
    native.push("scripts/test-slides-math-morph-browser.mjs".into());
    native.push("scripts/test-slides-measure-browser.mjs".into());
    native.push("scripts/test-slides-save-copy-browser.mjs".into());
    native.push("scripts/test-slides-svg-export-browser.mjs".into());
    native.push("scripts/test-slides-people-keyproof-browser.mjs".into());
    native.push("scripts/test-slides-share-pop-phone-browser.mjs".into());
    native.push("scripts/test-slides-speaker-links-browser.mjs".into());
    native.push("scripts/test-slides-encrypted-open-browser.mjs".into());
    native.push("scripts/test-slides-lock-browser.mjs".into());
    native.push("scripts/test-slides-hud-browser.mjs".into());
    native.push("scripts/test-slides-typewriter-browser.mjs".into());
    native.push("scripts/test-slides-frame-drop-browser.mjs".into());
    native.push("scripts/test-slides-doc-layout-browser.mjs".into());
    native.push("scripts/test-slides-sealed-title-browser.mjs".into());
    native.push("scripts/test-slides-frames-browser.mjs".into());
    native.push("scripts/test-slides-render-fixes-browser.mjs".into());
    native.push("scripts/test-slides-menus-ia-browser.mjs".into());
    native.push("scripts/test-slides-export-section-browser.mjs".into());
    native.push("scripts/test-slides-layer-groups-browser.mjs".into());
    native.push("scripts/test-slides-speaker-layout-browser.mjs".into());
    native.push("scripts/test-slides-chrome-rulings-browser.mjs".into());
    native.push("scripts/test-slides-fields-browser.mjs".into());
    native.push("scripts/test-slides-finish-browser.mjs".into());
    native.push("scripts/test-slides-ui-fixes-browser.mjs".into());
    native.push("scripts/test-chart-tooltip-browser.mjs".into());
    native.push("scripts/test-image-style-browser.mjs".into());
    native.push("scripts/test-dash-colours-browser.mjs".into());
    native.push("scripts/test-dash-attrs-browser.mjs".into());
    native.push("scripts/test-dash-gate-browser.mjs".into());
    native.push("scripts/test-type-cantopen-browser.mjs".into());
    native.push("scripts/test-dash-dates-browser.mjs".into());
    native.push("scripts/test-dash-rust-filter-browser.mjs".into());
    native.push("scripts/test-spaces-encrypted-browser.mjs".into());
    native.push("scripts/test-dash-entryparse-browser.mjs".into());
    native.push("scripts/test-dash-rust-pivot-browser.mjs".into());
    native.push("scripts/test-live-edit-styles-browser.mjs".into());
    native.push("scripts/test-spaces-rust-calc-browser.mjs".into());
    native.push("scripts/test-type-reopen-browser.mjs".into());
    native.push("scripts/test-spaces-rust-query-browser.mjs".into());
    native.push("scripts/test-type-sinks-browser.mjs".into());
    native.push("scripts/test-dash-fields-browser.mjs".into());
    native.push("scripts/test-type-rust-pagination-browser.mjs".into());
    native.push("scripts/test-type-fields-browser.mjs".into());
    native.push("scripts/test-dash-panel-context-browser.mjs".into());
    native.push("scripts/test-slides-inspector-scrub-browser.mjs".into());
    native.push("scripts/test-slides-pick-layer-browser.mjs".into());
    native.push("scripts/test-type-rust-math-browser.mjs".into());
    native.push("scripts/test-spaces-fields-browser.mjs".into());
    native.push("scripts/test-slides-inspector-fixes-browser.mjs".into());
    native.push("scripts/test-slides-morph-render-browser.mjs".into());
    native.push("scripts/test-dash-rust-formula-browser.mjs".into());
    native.push("scripts/test-rust-runtime-browser.mjs".into());
    native.push("scripts/test-csp-boot-browser.mjs".into());
    native.push("scripts/test-svgsafe-policy-browser.mjs".into());
    native.push("scripts/test-spaces-recovery-browser.mjs".into());
    native.push("scripts/test-talk-boot-browser.mjs".into());
    native.push("scripts/test-rust-suite-browser.mjs".into());
    native.push("scripts/test-mail-i18n-browser.mjs".into());
    native.push("scripts/test-qr-page-browser.mjs".into());
    native.push("scripts/test-mail-rust-search-browser.mjs".into());
    native.push("scripts/test-mail-boot-browser.mjs".into());
    native.push("scripts/test-mail-reader-local-browser.mjs".into());
    native.push("scripts/test-draw-boot-browser.mjs".into());
    native.push("scripts/test-draw-rust-routing-browser.mjs".into());
    native.push("scripts/test-disk-change-browser.mjs".into());
    native.push("scripts/test-talk-rust-text-browser.mjs".into());
    native.push("scripts/test-mail-rust-mime-browser.mjs".into());
    native.push("scripts/test-mail-sanitize-browser.mjs".into());
    native.push("scripts/test-slides-agent-reads-browser.mjs".into());
    native.push("scripts/test-type-docx-browser.mjs".into());
    native.push("scripts/test-css-balance.ts".into());
    native.push("scripts/test-slides-hint-keys.ts".into());
    native.push("scripts/test-apphash.ts".into());
    native.push("scripts/test-spaces-size.mjs".into());
    native.push("scripts/test-i18n-coverage.mjs".into());
    native.push("scripts/test-i18n-dead-keys.mjs".into());
    native.push("scripts/test-slides-i18n-literals.mjs".into());
    native.push("scripts/test-doc-index.mjs".into());
    native.push("scripts/test-origin-overrides.ts".into());
    native.push("scripts/test-branding.mjs".into());
    native.push("scripts/test-anim-inline.ts".into());
    native.push("scripts/test-return-gate.ts".into());
    native.push("scripts/test-blobs.ts".into());
    native.push("scripts/test-enc-title.ts".into());
    native.push("scripts/test-maths-coverage.ts".into());
    native.push("scripts/test-webext-i18n-runtime.mjs".into());
    native.push("scripts/test-store-backstop.ts".into());
    native.push("scripts/test-zip-bomb.ts".into());
    native.push("scripts/test-code-palette.ts".into());
    native.push("scripts/test-type-i18n.ts".into());
    native.push("scripts/test-check-ios-release-history.mjs".into());
    native.push("scripts/test-form-i18n.ts".into());
    native.push("scripts/test-home-android-probe-excluded.mjs".into());
    native.push("scripts/test-seal-gate.mjs".into());
    native.push("scripts/test-suite-preview.mjs".into());
    native.push("scripts/test-media-autoplay.ts".into());
    native.push("scripts/test-home-launch.mjs".into());
    native.push("scripts/test-shell-unsupported-notice-browser.mjs".into());
    native.push("scripts/test-shell-loader-published-browser.mjs".into());
    native.push("scripts/test-shell-standalone.mjs".into());
    native.push("scripts/test-publish-gate.mjs".into());
    native.push("scripts/test-home-web-out.mjs".into());
    native.push("scripts/test-home-web-apex-crawl.mjs".into());
    native.push("scripts/test-home-inspector.mjs".into());
    native.push("scripts/test-release-history.ts".into());
    let entrypoints = entrypoints::inventory(root)?;
    Ok(operational_tools(
        json!({"format":1,"goal":"no Node in build, test, CI or release workflows","complete":false,"ci_scan_clear":remaining==0&&actions.is_empty(),"scope":"static CI inventory, not a transitive execution proof; full historical runner and release orchestration are still pending","workflow_files":paths.len(),"legacy_command_lines":remaining,"javascript_or_unreviewed_actions":actions.len(),"registered_legacy_test_rigs":rigs.len(),"native_equivalent_count":native.len(),"native_equivalents_available":native,"entrypoints":entrypoints,"native_tooling":["dev","rust-gates","display-table","rust-tests","site-prepare","model-keys","home-web-release-plan","deck-check","signin-serve","home-hosting-check","id-hosting-check","affected-plan","native-check","native-sweep","schema","site-assets","site-host","serve-dir","site-inventory","site-verify","webext-id","sign-signin-served","history-backfill","home-web-build","home-web-serve","sign-home-status","sign-home-web-served","webext-pack","id-pages","qr-page","guestbook-build","deck-assets-build","test-source-files","build-checked","shell-gate","directory-devvars","guestbook-archive-pull"],"native_tooling_boundaries":{"display-table":{"originals":["scripts/gen-display-table.ts","home/desktop/agent/gen-display-table.mjs"],"unicode":"17.0","default_mode":"read-only check","production_engine":"Rust with pinned complete official Unicode data","original_browser_oracle":"requires actual native category agreement for every Unicode code point"},"rust-tests":{"admitted_scope":"exact individual CLI-package Cargo test command contracts","workspace_test_credit":false,"doctest_credit":false,"composite_step_credit":false,"release_eligible":false},"rust-gates":rust_gate_scope(),"directory-devvars":directory_devvars_scope(),"guestbook-archive-pull":guestbook_archive_scope()},"commands":commands,"actions":actions,"legacy_test_rigs":rigs,"remaining_areas":["unported historical regression steps and strict/environment variants, nested-mutant lease propagation and complete sweep/release orchestration","other unadmitted Cargo, workspace, doctest and compound-step variants","complete site publication orchestration","remaining host/server and Worker development, directory operations beyond local devvars, guestbook daemon and other operational workflows"]}),
    ))
}
pub fn run(args: &[String]) -> io::Result<()> {
    let (mut root, mut strict, mut machine) = (crate::default_root()?, false, false);
    let mut at = 1;
    while at < args.len() {
        match args[at].as_str() {
            "--root" => {
                at += 1;
                root = PathBuf::from(args.get(at).ok_or_else(|| invalid("--root needs a path"))?);
            }
            "--strict" => strict = true,
            "--json" => machine = true,
            _ => {
                return Err(invalid(
                    "node-audit accepts --root PATH, --strict and --json",
                ))
            }
        }
        at += 1;
    }
    let value = inventory(&crate::canonical_root(root)?)?;
    if machine {
        println!(
            "{}",
            serde_json::to_string_pretty(&value).map_err(|e| invalid(e.to_string()))?
        );
    } else {
        println!("Node migration: {} legacy command lines, {} JavaScript/unreviewed actions, {} historical test rigs",value["legacy_command_lines"],value["javascript_or_unreviewed_actions"],value["registered_legacy_test_rigs"]);
        println!("Native runtime ABI, app boundary, payload isolation, {} pure and {} source-file original rig drivers are available; the full historical collection remains required.",crate::script_tests::available_sources().len(),crate::source_file_tests::available_sources().len());
    }
    if strict && value["complete"] != true {
        return Err(invalid("Node-free migration is incomplete; inspect bentoo node-audit --json. Existing regression gates have not been removed."));
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_execution_fields_are_counted() {
        let (mut c, mut a, mut r) = (vec![], vec![], BTreeSet::new());
        inspect("ci.yml","# node unused.ts\nname: node examples\nsteps:\n  - run: node scripts/test-one.ts\n  - run: |\n      npm ci\n      node scripts/test-two.mjs\n    env:\n      NOTE: node ignored\n  - uses: actions/checkout@v4\n  - uses: ./local\n  - uses: docker://alpine:latest\n",&mut c,&mut a,&mut r);
        assert_eq!(c.len(), 3);
        assert_eq!(a.len(), 1);
        assert_eq!(r.len(), 2);
    }
    #[test]
    fn denial_probe_is_visible_and_cannot_hide_other_commands() {
        let (mut c, mut a, mut r) = (vec![], vec![], BTreeSet::new());
        inspect("ci.yml","run: |\n  if node --version; then echo \"the Node denial fixture did not take effect\"; exit 1; fi\n  node scripts/test-real.ts\n  echo a-node-label\n",&mut c,&mut a,&mut r);
        assert_eq!(c.len(), 2);
        assert_eq!(c[0]["kind"], "native-denial-probe");
        assert_eq!(c[1]["kind"], "legacy-node-command");
    }
    #[test]
    fn available_generator_and_cargo_tools_do_not_complete_the_migration() {
        let stage =
            crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize().unwrap()).unwrap();
        fs::create_dir(stage.path.join(".github")).unwrap();
        let report = inventory(&stage.path).unwrap();
        assert_eq!(report["complete"], false);
        let tools = report["native_tooling"].as_array().unwrap();
        for command in ["display-table", "rust-tests"] {
            assert_eq!(
                tools
                    .iter()
                    .filter(|item| item.as_str() == Some(command))
                    .count(),
                1
            );
        }
        let scope = &report["native_tooling_boundaries"]["rust-tests"];
        for credit in [
            "workspace_test_credit",
            "doctest_credit",
            "composite_step_credit",
            "release_eligible",
        ] {
            assert_eq!(scope[credit], false);
        }
        assert_eq!(
            report["native_tooling_boundaries"]["display-table"]["default_mode"],
            "read-only check"
        );
        // Generators and Cargo execution are available tooling, not additional
        // historical JavaScript test rigs. Keep the test inventory independent.
        // The two save-browser wrappers, the audience-gate wrapper, the
        // typed-backslash, code-run-exit, empty-fold, fmtbar-indent,
        // hover-steady, table-radius, sidebar drop-end, steady-chrome,
        // typed-list, bullet-indent, paste-spaces, autolink, command-palette,
        // hints, stacks, drag-copy, scrub-coverage, press-handoff, segmented,
        // handles, help-sheet, copy, laser-release, select-tool, figma-paint,
        // paste-position, inspector-tabs, inspector-look, ux-craft, polish3,
        // ux-morph, ux-brand, components, ux-inspector, paint, insert-tools,
        // ux-canvas, notes-pane, disk-change, dash-chrome, dash-gestures,
        // dash-firstrun, form-password, draw-png, type-sealed, dash-sealed,
        // slides-sealed-guards, spaces-sealed, dash-pivotchart, type-password,
        // type-printframe, mail-invite, mail-outgoing, mail-calendar,
        // dash-xlsx-canvas,
        // shell-unsupported-notice,
        // draw-boot, type-boot and type-find wrappers are native equivalents;
        // the shared save helper is source evidence only.
        let expected = 4
            + crate::script_tests::available_sources().len()
            + crate::source_file_tests::available_sources().len()
            + 195;
        assert_eq!(report["native_equivalent_count"], expected);
        assert_eq!(
            report["native_equivalents_available"]
                .as_array()
                .unwrap()
                .len(),
            expected
        );
    }
    #[test]
    fn exact_rust_gate_availability_does_not_grant_generic_or_release_credit() {
        let stage =
            crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize().unwrap()).unwrap();
        fs::create_dir(stage.path.join(".github")).unwrap();
        let report = inventory(&stage.path).unwrap();
        assert_eq!(report["complete"], false);
        assert_eq!(
            report["native_tooling"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|value| value.as_str() == Some("rust-gates"))
                .count(),
            1
        );
        let gate = &report["native_tooling_boundaries"]["rust-gates"];
        assert_eq!(
            gate["suites"],
            json!(["cli-fmt", "cli-clippy", "runtime", "ci-core"])
        );
        assert_eq!(gate["ci_core"]["original_phase_count"], 5);
        assert_eq!(gate["ci_core"]["complete_recipe_required"], true);
        assert_eq!(gate["ci_core"]["cli_test_threads"], 2);
        assert_eq!(
            gate["runtime_workspace"]["required_actual_rustdoc_test_calls"],
            9
        );
        assert_eq!(
            gate["runtime_workspace"]["zero_example_doc_calls_must_execute"],
            true
        );
        for field in [
            "generic_cargo_credit",
            "generic_shell_credit",
            "other_workspace_variant_credit",
            "other_compound_variant_credit",
            "release_eligible",
        ] {
            assert_eq!(gate[field], false);
        }
        assert_eq!(
            gate["unix_nested_execution"],
            "blocked pending inherited lease contract"
        );
        assert!(report["remaining_areas"]
            .as_array()
            .unwrap()
            .iter()
            .any(|value| value.as_str()
                == Some("other unadmitted Cargo, workspace, doctest and compound-step variants")));
        // The original rust-tests tool remains CLI-only even though another
        // finite command now covers the specific runtime workspace contract.
        assert_eq!(
            report["native_tooling_boundaries"]["rust-tests"]["workspace_test_credit"],
            false
        );
        assert_eq!(
            report["native_tooling_boundaries"]["rust-tests"]["doctest_credit"],
            false
        );
        assert_eq!(
            report["native_tooling_boundaries"]["rust-tests"]["composite_step_credit"],
            false
        );
    }
    #[test]
    fn development_entry_declarations_do_not_change_historical_ci_counts() {
        let stage =
            crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize().unwrap()).unwrap();
        fs::create_dir(stage.path.join(".github")).unwrap();
        fs::write(
            stage.path.join("package.json"),
            r#"{"scripts":{"dev":"vite"}}"#,
        )
        .unwrap();
        let report = inventory(&stage.path).unwrap();
        assert_eq!(report["legacy_command_lines"], 0);
        assert_eq!(report["javascript_or_unreviewed_actions"], 0);
        assert_eq!(report["registered_legacy_test_rigs"], 0);
        assert_eq!(report["ci_scan_clear"], true);
        assert_eq!(
            report["entrypoints"]["counts"]["node_bound_entry_declarations"],
            1
        );
        assert_eq!(report["entrypoints"]["complete"], false);
        assert_eq!(report["entrypoints"]["transitive_runtime_proof"], false);
        assert_eq!(report["complete"], false);
    }
    #[test]
    fn explicit_local_operational_tools_do_not_add_tests_or_grant_unported_workflow_credit() {
        let stage =
            crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize().unwrap()).unwrap();
        fs::create_dir(stage.path.join(".github")).unwrap();
        let report = inventory(&stage.path).unwrap();
        for command in ["directory-devvars", "guestbook-archive-pull"] {
            assert_eq!(
                report["native_tooling"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter(|item| item.as_str() == Some(command))
                    .count(),
                1
            );
            let scope = &report["native_tooling_boundaries"][command];
            for field in [
                "historical_test_count_credit",
                "worker_development_or_deployment_credit",
                "sweep_eligible",
                "release_eligible",
            ] {
                assert_eq!(scope[field], false, "{command}: {field}");
            }
        }
        let directory = &report["native_tooling_boundaries"]["directory-devvars"];
        assert_eq!(
            directory["originals"],
            json!([
                "server/directory/lever.mjs:devvars",
                "server/directory/logkeys.mjs:mintLogKeys"
            ])
        );
        for field in [
            "whole_lever_credit",
            "keygen_credit",
            "drill_or_directory_operation_credit",
            "logkeys_cli_credit",
        ] {
            assert_eq!(directory[field], false, "{field}");
        }
        let archive = &report["native_tooling_boundaries"]["guestbook-archive-pull"];
        assert_eq!(
            archive["required_arguments"],
            json!(["--base", "--admin-key", "--out"])
        );
        assert_eq!(
            archive["per_archive_http_failure"],
            json!({"behavior":"continue","command_exit_code":0,"allAvailableMirrored":false})
        );
        for field in [
            "existingBytesVerified",
            "reseed_credit",
            "guestbook_daemon_credit",
        ] {
            assert_eq!(archive[field], false, "{field}");
        }
        let sources = report["native_equivalents_available"].as_array().unwrap();
        let expected = 4
            + crate::script_tests::available_sources().len()
            + crate::source_file_tests::available_sources().len()
            + 195;
        assert_eq!(expected, 647);
        assert_eq!(report["native_equivalent_count"], expected);
        assert_eq!(sources.len(), expected);
        assert!(!sources.contains(&json!("scripts/guestbook-archive-pull.mjs")));
        assert!(!sources.contains(&json!("scripts/reseed-guestbook.mjs")));
        assert!(!sources.contains(&json!("server/directory/lever.mjs")));
        for command in ["directory-logkeys", "worker-dev"] {
            assert_eq!(
                report["native_tooling"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter(|v| v.as_str() == Some(command))
                    .count(),
                1
            );
            for field in [
                "historical_test_count_credit",
                "sweep_eligible",
                "release_eligible",
            ] {
                assert_eq!(report["native_tooling_boundaries"][command][field], false);
            }
        }
        for command in ["directory-lever", "guestbook-reseed"] {
            assert_eq!(
                report["native_tooling"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter(|item| item.as_str() == Some(command))
                    .count(),
                1
            );
            let scope = &report["native_tooling_boundaries"][command];
            assert_eq!(
                scope["execution_status"],
                "not executed by the static inventory"
            );
            for field in [
                "live_operation_credit",
                "historical_test_count_credit",
                "historical_sweep_credit",
                "sweep_eligible",
                "release_eligible",
            ] {
                assert_eq!(scope[field], false, "{command}: {field}");
            }
        }
        let lever = &report["native_tooling_boundaries"]["directory-lever"];
        assert_eq!(lever["drill_credit"], false);
        assert_eq!(lever["worker_development_credit"], false);
        assert!(lever["response_admission"]
            .as_str()
            .unwrap()
            .contains("lone UTF-16 surrogates"));
        let reseed = &report["native_tooling_boundaries"]["guestbook-reseed"];
        for field in ["daemon_credit", "roll_credit", "publication_credit"] {
            assert_eq!(reseed[field], false, "{field}");
        }
        assert_eq!(report["complete"], false);
        let strict = run(&[
            "node-audit".into(),
            "--root".into(),
            stage.path.to_string_lossy().into_owned(),
            "--strict".into(),
            "--json".into(),
        ])
        .unwrap_err();
        assert!(strict.to_string().contains("migration is incomplete"));
        assert!(report["remaining_areas"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v
                .as_str()
                .is_some_and(|s| s.contains("other Worker profiles and options")
                    && s.contains("directory drill")
                    && s.contains("complete guestbook daemon regression")
                    && s.contains("publication orchestration")
                    && !s.contains("native watch"))));
    }
}
