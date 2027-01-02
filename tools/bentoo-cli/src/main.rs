// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
// The source-file registry chains one iterator per migration batch; the chain
// outgrew the default trait-resolution recursion limit at migration71.
#![recursion_limit = "256"]
pub mod affected_plan;
mod anim_inline;
mod app_hash;
pub mod artifact_output;
mod blobs;
mod branding;
mod browser;
mod build_receipt;
pub mod cancel;
pub mod check_runner;
pub mod ci_catalog;
#[cfg(test)]
mod ci_tier_parity;
mod code_palette;
mod codegen;
mod commands;
mod convert;
mod csp_boot;
mod css_balance;
mod dash_attrs;
mod dash_colours;
mod dash_dates;
mod dash_entryparse;
mod dash_fields;
mod dash_gate;
mod dash_panel_context;
mod dash_rust_filter;
mod dash_rust_formula;
mod dash_rust_pivot;
mod deck_assets;
mod deck_check;
mod deploy;
mod deps;
mod dev;
mod directory_devvars;
mod directory_lever;
mod directory_logkeys;
mod disk_change;
mod display_table;
mod doc_index;
mod draw_boot;
mod draw_rust_routing;
mod enc_title;
mod form_i18n;
mod frontend;
mod guestbook;
mod guestbook_ops;
mod guestbook_reseed;
mod history;
mod history_backfill;
mod home_android_probe;
pub mod home_hosting;
mod home_inspector;
mod home_launch;
pub mod home_release;
pub mod home_signing;
mod home_web_apex_crawl;
mod home_web_build;
mod home_web_out;
pub mod home_web_serve;
mod i18n;
mod i18n_catalog;
mod i18n_coverage;
mod i18n_dead_keys;
mod id_pages;
mod ios_release_history;
mod mail_boot;
mod mail_i18n;
mod mail_oracle;
mod mail_reader_local;
mod mail_rust_mime;
mod mail_rust_search;
mod mail_sanitize;
mod maths_coverage;
mod media_autoplay;
mod model_keys;
pub mod native_file_ops;
mod native_gates;
mod native_tests;
mod node_audit;
mod origin_overrides;
mod pack;
pub mod pins_browser;
mod private_file;
mod publish_gate;
mod qr_page;
mod qr_page_browser;
#[path = "../recipe_hash.rs"]
mod recipe_hash;
mod release_artifacts;
mod release_commands;
mod release_history;
mod release_orchestrator;
pub mod release_pins;
mod return_gate;
mod runtime;
mod rust_runtime;
mod rust_suite;
mod savequeue_browser;
mod script_tests;
mod seal_gate;
mod serve;
mod shell_gate;
mod shell_loader_published;
mod shell_unsupported_notice;
mod shell_standalone;
mod signin_serve;
pub mod signin_signing;
mod site_host;
pub mod site_inventory;
mod site_prepare;
mod site_verify;
mod slides_agent_reads;
mod slides_audience_gate;
mod slides_autolink;
mod slides_backslash;
mod slides_booleans;
mod slides_bullet_indent;
mod slides_caret_ring;
mod slides_chart_tooltip;
mod slides_chrome_rulings;
mod slides_code_fence;
mod slides_code_run_exit;
mod slides_color_popover;
mod slides_command_palette;
mod slides_connectors;
mod slides_copy;
mod slides_copy_slides;
mod slides_disk_change_browser;
mod slides_doc_layout;
mod slides_drag_copy;
mod slides_empty_fold;
mod slides_encrypted_open;
mod slides_export_section;
mod slides_fields;
mod slides_figma_paint;
mod slides_finish;
mod slides_fmtbar_indent;
mod slides_font_lifecycle;
mod slides_font_weight;
mod slides_frame_drop;
mod slides_frames;
mod slides_ghost_cut;
mod slides_handles;
mod slides_help_sheet;
mod slides_hint_keys;
mod slides_hints;
mod slides_hover_steady;
mod slides_hud;
mod slides_i18n_literals;
mod slides_image_style;
mod slides_import_link;
mod slides_inspector_fixes;
mod slides_inspector_scrub;
mod slides_inspector_tabs;
mod slides_inspector_look;
mod slides_laser_release;
mod slides_layer_groups;
mod slides_live_edit_styles;
mod slides_lock;
mod slides_math_morph;
mod slides_measure;
mod slides_menus_ia;
mod slides_minimal_doc;
mod slides_morph_render;
mod slides_paste_position;
mod slides_paste_spaces;
mod slides_people_keyproof;
mod slides_pick_layer;
mod slides_press_handoff;
mod slides_preview_tiers;
mod slides_recovery_off;
mod slides_render_fixes;
mod slides_reveal_preview;
mod slides_save_copy;
mod slides_save_recovery;
mod slides_scrub;
mod slides_scrub_coverage;
mod slides_sealed_title;
mod slides_segmented;
mod slides_select_tool;
mod slides_share_pop_phone;
mod slides_shift_select;
mod slides_shortcuts_ui;
mod slides_sidebar_click;
mod slides_sidebar_drop_end;
mod slides_speaker_layout;
mod slides_speaker_links;
mod slides_stacks;
mod slides_steady_chrome;
mod slides_svg_export;
mod slides_swatch_egress;
mod slides_table_nostyle;
mod slides_table_radius;
mod slides_topbar;
mod slides_topbar_stable;
mod slides_typed_list;
mod slides_ux_craft;
mod slides_ux_morph;
mod slides_ux_brand;
mod slides_polish3;
mod slides_components;
mod slides_ux_inspector;
mod slides_paint;
mod slides_insert_tools;
mod slides_ux_canvas;
mod slides_notes_pane;
mod dash_chrome;
mod dash_gestures;
mod dash_firstrun;
mod form_password;
mod draw_png;
mod sealed_boot;
mod type_sealed;
mod dash_sealed;
mod slides_sealed_guards;
mod spaces_sealed;
mod dash_pivotchart;
mod type_password;
mod type_printframe;
mod mail_invite;
mod mail_outgoing;
mod mail_calendar;
mod mail_cache;
mod slides_people_tiers;
mod dash_xlsx_canvas;
mod slides_css_egress;
mod mail_reader;
mod slides_chrome_polish;
mod signin_host;
mod type_fuzz;
mod slides_typewriter;
mod slides_ui_fixes;
mod source_file_tests;
mod spaces_encrypted;
mod spaces_fields;
mod spaces_recovery;
mod spaces_rust_calc;
mod spaces_rust_query;
mod spaces_size;
mod static_serve;
mod store_backstop;
mod suite_preview;
mod svgsafe_policy;
mod sweep_bisect_plan;
mod sweep_lock_status;
mod sweep_result_plan;
mod sweep_since_green_plan;
mod sweep_status;
mod sweep_worktree_plan;
mod talk_boot;
mod talk_rust_text;
mod type_boot;
mod type_cantopen;
mod type_docx;
mod type_fields;
mod type_find;
mod type_i18n;
mod type_reopen;
mod type_rust_math;
mod type_rust_pagination;
mod type_sinks;
mod webext_i18n_runtime;
mod webext_id;
mod webext_pack;
mod worker_dev;
mod worker_tools;
mod workflow_commands;
mod zip_bomb;

use std::{env, io, path::PathBuf, process::ExitCode};

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    if args
        .first()
        .is_some_and(|arg| directory_logkeys::handles(arg))
    {
        return match default_root().and_then(|root| directory_logkeys::run(&args[1..], &root)) {
            Ok(code) => ExitCode::from(code),
            Err(error) => {
                eprintln!("bentoo: {error}");
                ExitCode::from(1)
            }
        };
    }
    if args
        .first()
        .is_some_and(|arg| directory_lever::handles(arg))
    {
        return match default_root().and_then(|root| directory_lever::run(&args[1..], &root)) {
            Ok(code) => ExitCode::from(code),
            Err(error) => {
                eprintln!("bentoo: {error}");
                ExitCode::from(1)
            }
        };
    }
    if args
        .first()
        .is_some_and(|arg| directory_devvars::handles(arg))
    {
        return match default_root().and_then(|root| directory_devvars::run(&args[1..], &root)) {
            Ok(code) => ExitCode::from(code),
            Err(error) => {
                eprintln!("bentoo: {error}");
                ExitCode::from(1)
            }
        };
    }
    if args
        .first()
        .is_some_and(|arg| sweep_lock_status::handles(arg))
    {
        return match sweep_lock_status::run(&args) {
            Ok(code) => ExitCode::from(code),
            Err(error) => {
                eprintln!("bentoo: {error}");
                ExitCode::from(1)
            }
        };
    }
    if args
        .first()
        .is_some_and(|arg| sweep_result_plan::handles(arg))
    {
        return match sweep_result_plan::run(&args) {
            Ok(code) => ExitCode::from(code),
            Err(error) => {
                eprintln!("bentoo: {error}");
                ExitCode::from(1)
            }
        };
    }
    if args
        .first()
        .is_some_and(|arg| sweep_since_green_plan::handles(arg))
    {
        return match sweep_since_green_plan::run(&args) {
            Ok(code) => ExitCode::from(code),
            Err(error) => {
                eprintln!("bentoo: {error}");
                ExitCode::from(1)
            }
        };
    }
    if args
        .first()
        .is_some_and(|arg| sweep_bisect_plan::handles(arg))
    {
        return match sweep_bisect_plan::run(&args) {
            Ok(code) => ExitCode::from(code),
            Err(error) => {
                eprintln!("bentoo: {error}");
                ExitCode::from(1)
            }
        };
    }
    if args
        .first()
        .is_some_and(|arg| sweep_worktree_plan::handles(arg))
    {
        return match sweep_worktree_plan::run(&args) {
            Ok(code) => ExitCode::from(code),
            Err(error) => {
                eprintln!("bentoo: {error}");
                ExitCode::from(1)
            }
        };
    }
    if args.first().is_some_and(|arg| sweep_status::handles(arg)) {
        return match sweep_status::run(&args) {
            Ok(code) => ExitCode::from(code),
            Err(error) => {
                eprintln!("bentoo: {error}");
                ExitCode::from(1)
            }
        };
    }
    match native_tests::rustdoc_proxy_dispatch(&args) {
        Ok(Some(code)) => std::process::exit(code),
        Ok(None) => {}
        Err(error) => {
            eprintln!("bentoo: {error}");
            return ExitCode::from(1);
        }
    }
    if args.first().is_some_and(|arg| arg == "deck-check") {
        return match default_root() {
            Ok(root) => ExitCode::from(deck_check::run(&args, &root)),
            Err(error) => {
                eprintln!("bentoo: {error}");
                ExitCode::from(2)
            }
        };
    }
    if args.first().is_some_and(|arg| home_hosting::handles(arg)) {
        return match default_root()
            .map_err(home_signing::ToolError::from)
            .and_then(|root| home_hosting::run(&args, &root))
        {
            Ok(code) => ExitCode::from(code),
            Err(error) => {
                eprintln!("bentoo: {}", error.message);
                ExitCode::from(error.exit_code)
            }
        };
    }
    if args.first().is_some_and(|arg| site_prepare::handles(arg)) {
        return match default_root()
            .map_err(site_prepare::Error::from)
            .and_then(|root| site_prepare::run(&args, &root))
        {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("bentoo: {}", error.message);
                ExitCode::from(error.exit_code)
            }
        };
    }
    if args.first().is_some_and(|arg| signin_signing::handles(arg)) {
        return match default_root()
            .map_err(home_signing::ToolError::from)
            .and_then(|root| signin_signing::run(&args, &root))
        {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("bentoo: {}", error.message);
                ExitCode::from(error.exit_code)
            }
        };
    }
    if args
        .first()
        .is_some_and(|arg| history_backfill::handles(arg))
    {
        return match default_root()
            .map_err(history_backfill::CliError::from)
            .and_then(|root| history_backfill::run(&args, &root))
        {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("bentoo: {}", error.message);
                ExitCode::from(error.exit_code)
            }
        };
    }
    if args.first().is_some_and(|arg| home_signing::handles(arg)) {
        return match default_root()
            .map_err(home_signing::ToolError::from)
            .and_then(|root| home_signing::run(&args, &root))
        {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("bentoo: {}", error.message);
                ExitCode::from(error.exit_code)
            }
        };
    }
    if args.first().is_some_and(|arg| site_verify::handles(arg)) {
        return match site_verify::run(&args) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("bentoo: {}", error.message);
                ExitCode::from(error.exit_code)
            }
        };
    }
    if args.first().is_some_and(|arg| shell_gate::handles(arg)) {
        return match run_shell_gate(&args) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("bentoo: {}", error.message);
                ExitCode::from(u8::try_from(error.exit_code).unwrap_or(1))
            }
        };
    }
    match run(args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("bentoo: {error}");
            ExitCode::FAILURE
        }
    }
}
fn run_shell_gate(args: &[String]) -> Result<(), shell_gate::GateError> {
    let error = |message: String| shell_gate::GateError {
        exit_code: 2,
        message,
    };
    let default = default_root().map_err(|e| shell_gate::GateError {
        exit_code: 1,
        message: e.to_string(),
    })?;
    if args.get(1).is_none_or(|value| value != "--all") {
        return shell_gate::run(args, &default);
    }
    let root = match &args[2..] {
        [] => default,
        [flag, path] if flag == "--root" && !path.starts_with('-') => PathBuf::from(path),
        _ => {
            return Err(error(
                "shell-gate --all accepts only an optional --root PATH".into(),
            ))
        }
    };
    let root = canonical_root(root).map_err(|e| shell_gate::GateError {
        exit_code: 1,
        message: e.to_string(),
    })?;
    for app in runtime::APPS {
        let target = root.join(format!("{app}/dist-single/bentoo_{app}.bento.html"));
        let report = shell_gate::gate_file(&root, &target)?;
        println!("bentoo/{app}: {}", report.success_message());
    }
    Ok(())
}

fn run(args: Vec<String>) -> io::Result<()> {
    if args.is_empty() || matches!(args[0].as_str(), "help" | "--help" | "-h") {
        println!(concat!(
            "bentoo build [--all | --app NAME] [--single]\n",
            "bentoo build-checked [--all | --app NAME]\n",
            "bentoo dev --app NAME [--host LOOPBACK] [--port PORT]\n",
            "bentoo runtime [--all | --app NAME] [--check]\n",
            "bentoo i18n [--all | --app NAME] [--check]\n",
            "bentoo typecheck [--all | --app NAME | --project kernel|convert]\n",
            "bentoo check [--all | --app NAME] [--browser]\n",
            "bentoo shell-gate <shell.html> [--json] | --all\n",
            "bentoo browser-check [--all | --app NAME]\n",
            "bentoo deck-check <deck.html | doc.json> [--shell PATH] [--png DIRECTORY] [--json] [--fail-on error|warning]\n",
            "bentoo export [--out DIRECTORY]\n",
            "bentoo online-check --base-url URL [--all | --app NAME]\n",
            "bentoo convert [--out DIRECTORY]\n",
            "bentoo release-history [--warn]\n",
            "bentoo tools\n",
            "bentoo node-audit [--strict] [--json]\n",
            "bentoo test-runtime [--all | --app NAME]\n",
            "bentoo rust-tests --list | --prepare [--fresh] | --suite NAME [--fresh] [--json]\n",
            "bentoo rust-gates --suite cli-fmt|cli-clippy|runtime|ci-core [--json]\n",
            "bentoo test-scripts [--all | --test NAME | --list] [--timezone ZONE ...]\n",
            "  reviewed convergence: --test sync --seeds 300; --test sync-spaces|sync-type --seeds 250 --steps 80 --actors 4\n",
            "bentoo test-source-files [--all | --test NAME | --list]\n",
            "bentoo test-save-browser [--all | --app spaces|slides] [--json]\n",
            "bentoo test-slides-audience-gate-browser [--json]\n",
            "bentoo test-slides-autolink-browser [--json]\n",
            "bentoo test-slides-backslash-browser [--json]\n",
            "bentoo test-slides-bullet-indent-browser [--json]\n",
            "bentoo test-slides-command-palette-browser [--json]\n",
            "bentoo test-slides-code-run-exit-browser [--json]\n",
            "bentoo test-slides-drag-copy-browser [--json]\n",
            "bentoo test-slides-empty-fold-browser [--json]\n",
            "bentoo test-slides-fmtbar-indent-browser [--json]\n",
            "bentoo test-slides-hints-browser [--json]\n",
            "bentoo test-slides-hint-keys [--json]\n",
            "bentoo test-slides-i18n-literals [--json]\n",
            "bentoo test-doc-index [--json]\n",
            "bentoo test-origin-overrides [--json]\n",
            "bentoo test-branding [--json]\n",
            "bentoo test-anim-inline [--json]\n",
            "bentoo test-return-gate [--json]\n",
            "bentoo test-blobs [--json]\n",
            "bentoo test-enc-title [--json]\n",
            "bentoo test-maths-coverage [--json]\n",
            "bentoo test-webext-i18n-runtime [--json]\n",
            "bentoo test-store-backstop [--json]\n",
            "bentoo test-zip-bomb [--json]\n",
            "bentoo test-code-palette [--json]\n",
            "bentoo test-type-i18n [--json]\n",
            "bentoo test-check-ios-release-history [--json]\n",
            "bentoo test-form-i18n [--json]\n",
            "bentoo test-seal-gate [--json]\n",
            "bentoo test-suite-preview [--json]\n",
            "bentoo test-media-autoplay [--json]\n",
            "bentoo test-home-launch [--json]\n",
            "bentoo test-shell-loader-published-browser [--json]\n",
            "bentoo test-shell-standalone [--json]\n",
            "bentoo test-publish-gate [--json]\n",
            "bentoo test-home-web-out [--json]\n",
            "bentoo test-home-web-apex-crawl [--json] [--mutants]\n",
            "bentoo test-home-inspector [--json]\n",
            "bentoo test-release-history [--json]\n",
            "bentoo test-slides-hover-steady-browser [--json]\n",
            "bentoo test-slides-paste-spaces-browser [--json]\n",
            "bentoo test-slides-press-handoff-browser [--json]\n",
            "bentoo test-slides-scrub-coverage-browser [--json]\n",
            "bentoo test-slides-segmented-browser [--json]\n",
            "bentoo test-slides-handles-browser [--json]\n",
            "bentoo test-slides-help-sheet-browser [--json]\n",
            "bentoo test-slides-copy-browser [--json]\n",
            "bentoo test-slides-laser-release-browser [--json]\n",
            "bentoo test-slides-select-tool-browser [--json]\n",
            "bentoo test-slides-figma-paint-browser [--json]\n",
            "bentoo test-slides-paste-position-browser [--json]\n",
            "bentoo test-slides-inspector-tabs-browser [--json]\n",
            "bentoo test-slides-inspector-look-browser [--json]\n",
            "bentoo test-slides-disk-change-browser [--json]\n",
            "bentoo test-slides-copy-slides-browser [--json]\n",
            "bentoo test-slides-shift-select-browser [--json]\n",
            "bentoo test-slides-minimal-doc-browser [--json]\n",
            "bentoo test-slides-caret-ring-browser [--json]\n",
            "bentoo test-slides-shortcuts-ui-browser [--json]\n",
            "bentoo test-slides-topbar-stable-browser [--json]\n",
            "bentoo test-slides-table-nostyle-browser [--json]\n",
            "bentoo test-slides-sidebar-click-browser [--json]\n",
            "bentoo test-slides-preview-tiers-browser [--json]\n",
            "bentoo test-slides-font-lifecycle-browser [--json]\n",
            "bentoo test-slides-scrub-browser [--json]\n",
            "bentoo test-slides-import-link-browser [--json]\n",
            "bentoo test-slides-connectors-browser [--json]\n",
            "bentoo test-slides-recovery-off-browser [--json]\n",
            "bentoo test-slides-font-weight-browser [--json]\n",
            "bentoo test-slides-save-recovery-browser [--json]\n",
            "bentoo test-slides-swatch-egress-browser [--json]\n",
            "bentoo test-slides-reveal-preview-browser [--json]\n",
            "bentoo test-slides-code-fence-browser [--json]\n",
            "bentoo test-slides-ghost-cut-browser [--json]\n",
            "bentoo test-slides-color-popover-browser [--json]\n",
            "bentoo test-slides-booleans-browser [--json]\n",
            "bentoo test-slides-topbar-browser [--json]\n",
            "bentoo test-slides-table-radius-browser [--json]\n",
            "bentoo test-slides-sidebar-drop-end-browser [--json]\n",
            "bentoo test-slides-stacks-browser [--json]\n",
            "bentoo test-slides-steady-chrome-browser [--json]\n",
            "bentoo test-slides-typed-list-browser [--json]\n",
            "bentoo test-slides-people-keyproof-browser [--json]\n",
            "bentoo test-slides-share-pop-phone-browser [--json]\n",
            "bentoo test-slides-speaker-links-browser [--json]\n",
            "bentoo test-slides-encrypted-open-browser [--json]\n",
            "bentoo test-slides-lock-browser [--json]\n",
            "bentoo test-slides-hud-browser [--json]\n",
            "bentoo test-slides-typewriter-browser [--json]\n",
            "bentoo test-slides-frame-drop-browser [--json]\n",
            "bentoo test-slides-doc-layout-browser [--json]\n",
            "bentoo test-slides-sealed-title-browser [--json]\n",
            "bentoo test-slides-frames-browser [--json]\n",
            "bentoo test-slides-render-fixes-browser [--json]\n",
            "bentoo test-slides-menus-ia-browser [--json]\n",
            "bentoo test-slides-export-section-browser [--json]\n",
            "bentoo test-slides-layer-groups-browser [--json]\n",
            "bentoo test-slides-speaker-layout-browser [--json]\n",
            "bentoo test-slides-chrome-rulings-browser [--json]\n",
            "bentoo test-slides-fields-browser [--json]\n",
            "bentoo test-slides-finish-browser [--json]\n",
            "bentoo test-slides-ui-fixes-browser [--json]\n",
            "bentoo test-chart-tooltip-browser [--json]\n",
            "bentoo test-image-style-browser [--json]\n",
            "bentoo test-dash-colours-browser [--json]\n",
            "bentoo test-dash-attrs-browser [--json]\n",
            "bentoo test-dash-gate-browser [--json]\n",
            "bentoo test-type-cantopen-browser [--json]\n",
            "bentoo test-type-docx-browser [--json]\n",
            "bentoo test-css-balance [--json]\n",
            "bentoo test-apphash [--json]\n",
            "bentoo test-spaces-size [--json]\n",
            "bentoo test-i18n-coverage [--json]\n",
            "bentoo test-i18n-dead-keys [--json]\n",
            "bentoo test-dash-dates-browser [--json]\n",
            "bentoo test-dash-rust-filter-browser [--json]\n",
            "bentoo test-spaces-encrypted-browser [--json]\n",
            "bentoo test-dash-entryparse-browser [--json]\n",
            "bentoo test-dash-rust-pivot-browser [--json]\n",
            "bentoo test-live-edit-styles-browser [--json]\n",
            "bentoo test-spaces-rust-calc-browser [--json]\n",
            "bentoo test-type-reopen-browser [--json]\n",
            "bentoo test-spaces-rust-query-browser [--json]\n",
            "bentoo test-type-sinks-browser [--json]\n",
            "bentoo test-dash-fields-browser [--json]\n",
            "bentoo test-type-rust-pagination-browser [--json]\n",
            "bentoo test-type-fields-browser [--json]\n",
            "bentoo test-dash-panel-context-browser [--json]\n",
            "bentoo test-slides-inspector-scrub-browser [--json]\n",
            "bentoo test-slides-pick-layer-browser [--json]\n",
            "bentoo test-type-rust-math-browser [--json]\n",
            "bentoo test-spaces-fields-browser [--json]\n",
            "bentoo test-slides-inspector-fixes-browser [--json]\n",
            "bentoo test-slides-morph-render-browser [--json]\n",
            "bentoo test-dash-rust-formula-browser [--json]\n",
            "bentoo test-rust-runtime-browser [--json]\n",
            "bentoo test-csp-boot-browser [--json]\n",
            "bentoo test-svgsafe-policy-browser [--json]\n",
            "bentoo test-spaces-recovery-browser [--json]\n",
            "bentoo test-talk-boot-browser [--json]\n",
            "bentoo test-rust-suite-browser [--json]\n",
            "bentoo test-mail-i18n-browser [--json]\n",
            "bentoo test-qr-page-browser [--json]\n",
            "bentoo test-mail-rust-search-browser [--json]\n",
            "bentoo test-mail-boot-browser [--json]\n",
            "bentoo test-mail-reader-local-browser [--json]\n",
            "bentoo test-draw-rust-routing-browser [--json]\n",
            "bentoo test-disk-change-browser [--json]\n",
            "bentoo test-talk-rust-text-browser [--json]\n",
            "bentoo test-mail-rust-mime-browser [--json]\n",
            "bentoo test-mail-sanitize-browser [--json]\n",
            "bentoo test-slides-agent-reads-browser [--json]\n",
            "bentoo test-type-boot-browser [--json]\n",
            "bentoo test-type-find-browser [--json]\n",
            "bentoo ci-catalog [--check] [--json] [--out PATH]\n",
            "bentoo affected-plan [--base REF] [--mode affected|full|release] [--out PATH]\n",
            "bentoo sweep-status <sha> [--release APP] [--dir PATH] [--status] [--json]\n",
            "bentoo sweep-worktree-plan <sha> [--name NAME] [--worktrees DIR] [--cache DIR] [--stamp ISO] [--json]\n",
            "bentoo sweep-bisect-plan --commits SHA,SHA,... [--bad SHA,SHA,...] [--json]\n",
            "bentoo sweep-since-green-plan <sha> --commits SHA,SHA,... [--dir PATH] [--json]\n",
            "bentoo sweep-lock-status <name> [--worktrees DIR] [--alive PID,...] [--contended] [--json]\n",
            "bentoo native-check/native-sweep [--affected BASE | --full | --release APP] [--only TERMS] [--dry-run]\n",
            "bentoo schema [--check] [--out DIRECTORY]\n",
            "bentoo model-keys [--check | --workspace NAME | --out FILE] [--json]\n",
            "bentoo display-table [--target all|kernel|desktop] [--check | --workspace NAME | --out FILE] [--json]\n",
            "bentoo home-web-release-plan --site DIRECTORY [--published DIRECTORY] [--key FILE] [--home-web] [--json]\n",
            "bentoo site-assets --shell PATH --out DIRECTORY\n",
            "bentoo site-host --tree DIRECTORY [--json]\n",
            "bentoo site-inventory --staged DIRECTORY --published DIRECTORY [--exclude PREFIX ...] [--json]\n",
            "bentoo site-prepare --staged DIRECTORY --published DIRECTORY [--workspace NAME] [--app NAME] [--gallery] [--public-key FILE] [--allow-deletions] [--allow-release-downgrade] [--json]\n",
            "bentoo site-verify --tree DIRECTORY [--base URL] [--candidate URL] [--preview] [--allow REGEX ...] [--json]\n",
            "bentoo webext-pack [--workspace NAME] [--check] [--json]\n",
            "bentoo webext-id [--check | --workspace NAME] [--json]\n",
            "bentoo home-web-build --frame-origin ORIGIN [--dev] [--history FILE ...] [--check]\n",
            "bentoo home-web-serve --dist DIRECTORY [--library PORT] [--frame PORT] [--release-port PORT] [--releases DIRECTORY]\n",
            "bentoo signin-serve [PORT] [--dir DIRECTORY] [--json]\n",
            "bentoo home-hosting-check DIRECTORY [--json]\n",
            "bentoo id-hosting-check [--site DIRECTORY] [--zone FILE ...] [--live | --observations FILE] [--json]\n",
            "bentoo sign-home-status --key FILE [--first | --from FILE] [--served FILE] [--out FILE] [--json]\n",
            "bentoo sign-home-web-served --key FILE --build DIRECTORY --out FILE [--held FILE] [--dev] [--json]\n",
            "bentoo sign-signin-served --key FILE --out FILE [--held FILE | --first] [--dev] [--json]\n",
            "bentoo history-backfill --site DIRECTORY --dir APP_DIR --app APP_ID --out FILE [--public-key FILE] [--json]\n",
            "  home signing accepts --at UTC_TIMESTAMP and --backup-dir DIRECTORY on the output volume\n",
            "bentoo id-pages --facts FILE --out DIRECTORY | --preview DIRECTORY\n",
            "bentoo qr-page [--out PATH] [--check] [--json]\n",
            "bentoo guestbook-build [--workspace NAME] [--host URL] [--json]\n",
            "bentoo guestbook-archive-pull --base ORIGIN --admin-key FILE --out DIRECTORY [--backup-dir DIRECTORY] [--json]\n",
            "bentoo directory-devvars --out FILE --key FILE\n",
            "bentoo directory-logkeys keygen --out FILE [--name NAME]\n",
            "bentoo worker-dev --service directory|sync|guestbook --state DIRECTORY [--port N] [--vars FILE] [--no-watch] [--no-download] [--runtime-archive FILE.tgz] [--prepare-only] [--duration-ms N]\n",
            "bentoo directory-lever keygen --out FILE | --directory URL --key FILE --id ID open|run|close --t0 TIME [--t1 TIME] [--page N] [--cursor C] [--apply]\n",
            "bentoo guestbook-reseed --base ORIGIN --admin-key FILE --shell FILE [--dry] [--json]\n",
            "bentoo deck-assets-build [--workspace NAME] [--kind all|gallery|404|announcement] [--json]\n",
            "bentoo derive-pins --shell PATH [--out PATH] [--historic]\n",
            "bentoo pins-check --file PATH --pins PATH\n",
            "bentoo sign-payload/sign-release/sign-history/sign-packs [explicit file/key options]\n",
            "bentoo verify-signature/pack-list/pack-index-check/history-next/history-validate [file options]\n",
            "bentoo serve [--host IP] [--port PORT]\n",
            "bentoo serve-dir --dir DIRECTORY --host IP --port PORT\n\n",
            "All commands accept --root PATH. Export defaults to deploy/static/public.\n",
            "Serve defaults to loopback 127.0.0.1:4174; port 0 chooses an available port.\n",
            "serve-dir is loopback-only, refuses traversal and symlinks, and never lists a directory.\n",
            "These native commands need no Node.js/npm/Python. Production uses static hosting."
        ));
        return Ok(());
    }
    if matches!(args[0].as_str(), "--version" | "-V") {
        println!("bentoo {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    if args[0] == "node-audit" {
        return node_audit::run(&args);
    }
    if args[0] == "dev" {
        if matches!(args.get(1).map(String::as_str), Some("--help" | "-h")) && args.len() == 2 {
            return run(vec!["--help".into()]);
        }
        return dev::run(&args, &default_root()?);
    }
    if args[0] == "test-scripts" {
        return script_tests::run(&args);
    }
    if args[0] == "test-source-files" {
        return source_file_tests::run(&args, &default_root()?);
    }
    if savequeue_browser::handles(&args[0]) {
        return savequeue_browser::run(&args, &default_root()?);
    }
    if slides_audience_gate::handles(&args[0]) {
        return slides_audience_gate::run(&args, &default_root()?);
    }
    if slides_autolink::handles(&args[0]) {
        return slides_autolink::run(&args, &default_root()?);
    }
    if slides_backslash::handles(&args[0]) {
        return slides_backslash::run(&args, &default_root()?);
    }
    if slides_bullet_indent::handles(&args[0]) {
        return slides_bullet_indent::run(&args, &default_root()?);
    }
    if slides_command_palette::handles(&args[0]) {
        return slides_command_palette::run(&args, &default_root()?);
    }
    if slides_code_run_exit::handles(&args[0]) {
        return slides_code_run_exit::run(&args, &default_root()?);
    }
    if slides_drag_copy::handles(&args[0]) {
        return slides_drag_copy::run(&args, &default_root()?);
    }
    if slides_empty_fold::handles(&args[0]) {
        return slides_empty_fold::run(&args, &default_root()?);
    }
    if slides_fmtbar_indent::handles(&args[0]) {
        return slides_fmtbar_indent::run(&args, &default_root()?);
    }
    if slides_hints::handles(&args[0]) {
        return slides_hints::run(&args, &default_root()?);
    }
    if slides_hint_keys::handles(&args[0]) {
        return slides_hint_keys::run(&args, &default_root()?);
    }
    if slides_i18n_literals::handles(&args[0]) {
        return slides_i18n_literals::run(&args, &default_root()?);
    }
    if slides_hover_steady::handles(&args[0]) {
        return slides_hover_steady::run(&args, &default_root()?);
    }
    if slides_paste_spaces::handles(&args[0]) {
        return slides_paste_spaces::run(&args, &default_root()?);
    }
    if slides_press_handoff::handles(&args[0]) {
        return slides_press_handoff::run(&args, &default_root()?);
    }
    if slides_scrub_coverage::handles(&args[0]) {
        return slides_scrub_coverage::run(&args, &default_root()?);
    }
    if slides_segmented::handles(&args[0]) {
        return slides_segmented::run(&args, &default_root()?);
    }
    if slides_handles::handles(&args[0]) {
        return slides_handles::run(&args, &default_root()?);
    }
    if slides_help_sheet::handles(&args[0]) {
        return slides_help_sheet::run(&args, &default_root()?);
    }
    if slides_copy::handles(&args[0]) {
        return slides_copy::run(&args, &default_root()?);
    }
    if slides_laser_release::handles(&args[0]) {
        return slides_laser_release::run(&args, &default_root()?);
    }
    if slides_select_tool::handles(&args[0]) {
        return slides_select_tool::run(&args, &default_root()?);
    }
    if slides_figma_paint::handles(&args[0]) {
        return slides_figma_paint::run(&args, &default_root()?);
    }
    if slides_paste_position::handles(&args[0]) {
        return slides_paste_position::run(&args, &default_root()?);
    }
    if slides_inspector_tabs::handles(&args[0]) {
        return slides_inspector_tabs::run(&args, &default_root()?);
    }
    if slides_inspector_look::handles(&args[0]) {
        return slides_inspector_look::run(&args, &default_root()?);
    }
    if slides_ux_craft::handles(&args[0]) {
        return slides_ux_craft::run(&args, &default_root()?);
    }
    if slides_polish3::handles(&args[0]) {
        return slides_polish3::run(&args, &default_root()?);
    }
    if slides_ux_morph::handles(&args[0]) {
        return slides_ux_morph::run(&args, &default_root()?);
    }
    if slides_ux_brand::handles(&args[0]) {
        return slides_ux_brand::run(&args, &default_root()?);
    }
    if slides_components::handles(&args[0]) {
        return slides_components::run(&args, &default_root()?);
    }
    if slides_ux_inspector::handles(&args[0]) {
        return slides_ux_inspector::run(&args, &default_root()?);
    }
    if slides_paint::handles(&args[0]) {
        return slides_paint::run(&args, &default_root()?);
    }
    if slides_insert_tools::handles(&args[0]) {
        return slides_insert_tools::run(&args, &default_root()?);
    }
    if slides_ux_canvas::handles(&args[0]) {
        return slides_ux_canvas::run(&args, &default_root()?);
    }
    if slides_notes_pane::handles(&args[0]) {
        return slides_notes_pane::run(&args, &default_root()?);
    }
    if dash_chrome::handles(&args[0]) {
        return dash_chrome::run(&args, &default_root()?);
    }
    if dash_gestures::handles(&args[0]) {
        return dash_gestures::run(&args, &default_root()?);
    }
    if dash_firstrun::handles(&args[0]) {
        return dash_firstrun::run(&args, &default_root()?);
    }
    if form_password::handles(&args[0]) {
        return form_password::run(&args, &default_root()?);
    }
    if draw_png::handles(&args[0]) {
        return draw_png::run(&args, &default_root()?);
    }
    if type_sealed::handles(&args[0]) {
        return type_sealed::run(&args, &default_root()?);
    }
    if dash_sealed::handles(&args[0]) {
        return dash_sealed::run(&args, &default_root()?);
    }
    if slides_sealed_guards::handles(&args[0]) {
        return slides_sealed_guards::run(&args, &default_root()?);
    }
    if spaces_sealed::handles(&args[0]) {
        return spaces_sealed::run(&args, &default_root()?);
    }
    if dash_pivotchart::handles(&args[0]) {
        return dash_pivotchart::run(&args, &default_root()?);
    }
    if type_password::handles(&args[0]) {
        return type_password::run(&args, &default_root()?);
    }
    if type_printframe::handles(&args[0]) {
        return type_printframe::run(&args, &default_root()?);
    }
    if mail_invite::handles(&args[0]) {
        return mail_invite::run(&args, &default_root()?);
    }
    if mail_outgoing::handles(&args[0]) {
        return mail_outgoing::run(&args, &default_root()?);
    }
    if mail_calendar::handles(&args[0]) {
        return mail_calendar::run(&args, &default_root()?);
    }
    if dash_xlsx_canvas::handles(&args[0]) {
        return dash_xlsx_canvas::run(&args, &default_root()?);
    }
    if slides_css_egress::handles(&args[0]) {
        return slides_css_egress::run(&args, &default_root()?);
    }
    if mail_reader::handles(&args[0]) {
        return mail_reader::run(&args, &default_root()?);
    }
    if slides_chrome_polish::handles(&args[0]) {
        return slides_chrome_polish::run(&args, &default_root()?);
    }
    if type_fuzz::handles(&args[0]) {
        return type_fuzz::run(&args, &default_root()?);
    }
    if signin_host::handles(&args[0]) {
        return signin_host::run(&args, &default_root()?);
    }
    if mail_cache::handles(&args[0]) {
        return mail_cache::run(&args, &default_root()?);
    }
    if slides_people_tiers::handles(&args[0]) {
        return slides_people_tiers::run(&args, &default_root()?);
    }
    if slides_disk_change_browser::handles(&args[0]) {
        return slides_disk_change_browser::run(&args, &default_root()?);
    }
    if slides_copy_slides::handles(&args[0]) {
        return slides_copy_slides::run(&args, &default_root()?);
    }
    if slides_shift_select::handles(&args[0]) {
        return slides_shift_select::run(&args, &default_root()?);
    }
    if slides_minimal_doc::handles(&args[0]) {
        return slides_minimal_doc::run(&args, &default_root()?);
    }
    if slides_caret_ring::handles(&args[0]) {
        return slides_caret_ring::run(&args, &default_root()?);
    }
    if slides_shortcuts_ui::handles(&args[0]) {
        return slides_shortcuts_ui::run(&args, &default_root()?);
    }
    if slides_topbar_stable::handles(&args[0]) {
        return slides_topbar_stable::run(&args, &default_root()?);
    }
    if slides_table_nostyle::handles(&args[0]) {
        return slides_table_nostyle::run(&args, &default_root()?);
    }
    if slides_sidebar_click::handles(&args[0]) {
        return slides_sidebar_click::run(&args, &default_root()?);
    }
    if slides_preview_tiers::handles(&args[0]) {
        return slides_preview_tiers::run(&args, &default_root()?);
    }
    if slides_font_lifecycle::handles(&args[0]) {
        return slides_font_lifecycle::run(&args, &default_root()?);
    }
    if slides_scrub::handles(&args[0]) {
        return slides_scrub::run(&args, &default_root()?);
    }
    if slides_import_link::handles(&args[0]) {
        return slides_import_link::run(&args, &default_root()?);
    }
    if slides_connectors::handles(&args[0]) {
        return slides_connectors::run(&args, &default_root()?);
    }
    if slides_recovery_off::handles(&args[0]) {
        return slides_recovery_off::run(&args, &default_root()?);
    }
    if slides_font_weight::handles(&args[0]) {
        return slides_font_weight::run(&args, &default_root()?);
    }
    if slides_save_recovery::handles(&args[0]) {
        return slides_save_recovery::run(&args, &default_root()?);
    }
    if slides_swatch_egress::handles(&args[0]) {
        return slides_swatch_egress::run(&args, &default_root()?);
    }
    if slides_reveal_preview::handles(&args[0]) {
        return slides_reveal_preview::run(&args, &default_root()?);
    }
    if slides_code_fence::handles(&args[0]) {
        return slides_code_fence::run(&args, &default_root()?);
    }
    if slides_ghost_cut::handles(&args[0]) {
        return slides_ghost_cut::run(&args, &default_root()?);
    }
    if slides_color_popover::handles(&args[0]) {
        return slides_color_popover::run(&args, &default_root()?);
    }
    if slides_booleans::handles(&args[0]) {
        return slides_booleans::run(&args, &default_root()?);
    }
    if slides_topbar::handles(&args[0]) {
        return slides_topbar::run(&args, &default_root()?);
    }
    if slides_math_morph::handles(&args[0]) {
        return slides_math_morph::run(&args, &default_root()?);
    }
    if slides_measure::handles(&args[0]) {
        return slides_measure::run(&args, &default_root()?);
    }
    if slides_save_copy::handles(&args[0]) {
        return slides_save_copy::run(&args, &default_root()?);
    }
    if slides_svg_export::handles(&args[0]) {
        return slides_svg_export::run(&args, &default_root()?);
    }
    if slides_speaker_links::handles(&args[0]) {
        return slides_speaker_links::run(&args, &default_root()?);
    }
    if slides_people_keyproof::handles(&args[0]) {
        return slides_people_keyproof::run(&args, &default_root()?);
    }
    if slides_share_pop_phone::handles(&args[0]) {
        return slides_share_pop_phone::run(&args, &default_root()?);
    }
    if slides_encrypted_open::handles(&args[0]) {
        return slides_encrypted_open::run(&args, &default_root()?);
    }
    if slides_lock::handles(&args[0]) {
        return slides_lock::run(&args, &default_root()?);
    }
    if slides_hud::handles(&args[0]) {
        return slides_hud::run(&args, &default_root()?);
    }
    if slides_typewriter::handles(&args[0]) {
        return slides_typewriter::run(&args, &default_root()?);
    }
    if slides_frame_drop::handles(&args[0]) {
        return slides_frame_drop::run(&args, &default_root()?);
    }
    if slides_doc_layout::handles(&args[0]) {
        return slides_doc_layout::run(&args, &default_root()?);
    }
    if slides_sealed_title::handles(&args[0]) {
        return slides_sealed_title::run(&args, &default_root()?);
    }
    if slides_frames::handles(&args[0]) {
        return slides_frames::run(&args, &default_root()?);
    }
    if slides_render_fixes::handles(&args[0]) {
        return slides_render_fixes::run(&args, &default_root()?);
    }
    if slides_menus_ia::handles(&args[0]) {
        return slides_menus_ia::run(&args, &default_root()?);
    }
    if slides_export_section::handles(&args[0]) {
        return slides_export_section::run(&args, &default_root()?);
    }
    if slides_layer_groups::handles(&args[0]) {
        return slides_layer_groups::run(&args, &default_root()?);
    }
    if slides_speaker_layout::handles(&args[0]) {
        return slides_speaker_layout::run(&args, &default_root()?);
    }
    if slides_chrome_rulings::handles(&args[0]) {
        return slides_chrome_rulings::run(&args, &default_root()?);
    }
    if slides_fields::handles(&args[0]) {
        return slides_fields::run(&args, &default_root()?);
    }
    if slides_finish::handles(&args[0]) {
        return slides_finish::run(&args, &default_root()?);
    }
    if slides_ui_fixes::handles(&args[0]) {
        return slides_ui_fixes::run(&args, &default_root()?);
    }
    if slides_chart_tooltip::handles(&args[0]) {
        return slides_chart_tooltip::run(&args, &default_root()?);
    }
    if slides_image_style::handles(&args[0]) {
        return slides_image_style::run(&args, &default_root()?);
    }
    if dash_colours::handles(&args[0]) {
        return dash_colours::run(&args, &default_root()?);
    }
    if dash_attrs::handles(&args[0]) {
        return dash_attrs::run(&args, &default_root()?);
    }
    if dash_gate::handles(&args[0]) {
        return dash_gate::run(&args, &default_root()?);
    }
    if type_cantopen::handles(&args[0]) {
        return type_cantopen::run(&args, &default_root()?);
    }
    if type_docx::handles(&args[0]) {
        return type_docx::run(&args, &default_root()?);
    }
    if css_balance::handles(&args[0]) {
        return css_balance::run(&args, &default_root()?);
    }
    if app_hash::handles(&args[0]) {
        return app_hash::run(&args, &default_root()?);
    }
    if spaces_size::handles(&args[0]) {
        return spaces_size::run(&args, &default_root()?);
    }
    if i18n_coverage::handles(&args[0]) {
        return i18n_coverage::run(&args, &default_root()?);
    }
    if i18n_dead_keys::handles(&args[0]) {
        return i18n_dead_keys::run(&args, &default_root()?);
    }
    if doc_index::handles(&args[0]) {
        return doc_index::run(&args, &default_root()?);
    }
    if origin_overrides::handles(&args[0]) {
        return origin_overrides::run(&args, &default_root()?);
    }
    if branding::handles(&args[0]) {
        return branding::run(&args, &default_root()?);
    }
    if anim_inline::handles(&args[0]) {
        return anim_inline::run(&args, &default_root()?);
    }
    if return_gate::handles(&args[0]) {
        return return_gate::run(&args, &default_root()?);
    }
    if blobs::handles(&args[0]) {
        return blobs::run(&args, &default_root()?);
    }
    if enc_title::handles(&args[0]) {
        return enc_title::run(&args, &default_root()?);
    }
    if maths_coverage::handles(&args[0]) {
        return maths_coverage::run(&args, &default_root()?);
    }
    if webext_i18n_runtime::handles(&args[0]) {
        return webext_i18n_runtime::run(&args, &default_root()?);
    }
    if store_backstop::handles(&args[0]) {
        return store_backstop::run(&args, &default_root()?);
    }
    if zip_bomb::handles(&args[0]) {
        return zip_bomb::run(&args, &default_root()?);
    }
    if code_palette::handles(&args[0]) {
        return code_palette::run(&args, &default_root()?);
    }
    if type_i18n::handles(&args[0]) {
        return type_i18n::run(&args, &default_root()?);
    }
    if ios_release_history::handles(&args[0]) {
        return ios_release_history::run(&args, &default_root()?);
    }
    if form_i18n::handles(&args[0]) {
        return form_i18n::run(&args, &default_root()?);
    }
    if home_android_probe::handles(&args[0]) {
        return home_android_probe::run(&args, &default_root()?);
    }
    if seal_gate::handles(&args[0]) {
        return seal_gate::run(&args, &default_root()?);
    }
    if suite_preview::handles(&args[0]) {
        return suite_preview::run(&args, &default_root()?);
    }
    if media_autoplay::handles(&args[0]) {
        return media_autoplay::run(&args, &default_root()?);
    }
    if home_launch::handles(&args[0]) {
        return home_launch::run(&args, &default_root()?);
    }
    if shell_loader_published::handles(&args[0]) {
        return shell_loader_published::run(&args, &default_root()?);
    }
    if shell_unsupported_notice::handles(&args[0]) {
        return shell_unsupported_notice::run(&args, &default_root()?);
    }
    if shell_standalone::handles(&args[0]) {
        return shell_standalone::run(&args, &default_root()?);
    }
    if publish_gate::handles(&args[0]) {
        return publish_gate::run(&args, &default_root()?);
    }
    if home_web_out::handles(&args[0]) {
        return home_web_out::run(&args, &default_root()?);
    }
    if home_web_apex_crawl::handles(&args[0]) {
        return home_web_apex_crawl::run(&args, &default_root()?);
    }
    if home_inspector::handles(&args[0]) {
        return home_inspector::run(&args, &default_root()?);
    }
    if release_history::handles(&args[0]) {
        return release_history::run(&args, &default_root()?);
    }
    if dash_dates::handles(&args[0]) {
        return dash_dates::run(&args, &default_root()?);
    }
    if dash_rust_filter::handles(&args[0]) {
        return dash_rust_filter::run(&args, &default_root()?);
    }
    if spaces_encrypted::handles(&args[0]) {
        return spaces_encrypted::run(&args, &default_root()?);
    }
    if dash_entryparse::handles(&args[0]) {
        return dash_entryparse::run(&args, &default_root()?);
    }
    if dash_rust_pivot::handles(&args[0]) {
        return dash_rust_pivot::run(&args, &default_root()?);
    }
    if slides_live_edit_styles::handles(&args[0]) {
        return slides_live_edit_styles::run(&args, &default_root()?);
    }
    if spaces_rust_calc::handles(&args[0]) {
        return spaces_rust_calc::run(&args, &default_root()?);
    }
    if type_reopen::handles(&args[0]) {
        return type_reopen::run(&args, &default_root()?);
    }
    if spaces_rust_query::handles(&args[0]) {
        return spaces_rust_query::run(&args, &default_root()?);
    }
    if type_sinks::handles(&args[0]) {
        return type_sinks::run(&args, &default_root()?);
    }
    if dash_fields::handles(&args[0]) {
        return dash_fields::run(&args, &default_root()?);
    }
    if type_rust_pagination::handles(&args[0]) {
        return type_rust_pagination::run(&args, &default_root()?);
    }
    if type_fields::handles(&args[0]) {
        return type_fields::run(&args, &default_root()?);
    }
    if dash_panel_context::handles(&args[0]) {
        return dash_panel_context::run(&args, &default_root()?);
    }
    if slides_inspector_scrub::handles(&args[0]) {
        return slides_inspector_scrub::run(&args, &default_root()?);
    }
    if slides_pick_layer::handles(&args[0]) {
        return slides_pick_layer::run(&args, &default_root()?);
    }
    if type_rust_math::handles(&args[0]) {
        return type_rust_math::run(&args, &default_root()?);
    }
    if spaces_fields::handles(&args[0]) {
        return spaces_fields::run(&args, &default_root()?);
    }
    if slides_inspector_fixes::handles(&args[0]) {
        return slides_inspector_fixes::run(&args, &default_root()?);
    }
    if slides_morph_render::handles(&args[0]) {
        return slides_morph_render::run(&args, &default_root()?);
    }
    if dash_rust_formula::handles(&args[0]) {
        return dash_rust_formula::run(&args, &default_root()?);
    }
    if rust_runtime::handles(&args[0]) {
        return rust_runtime::run(&args, &default_root()?);
    }
    if csp_boot::handles(&args[0]) {
        return csp_boot::run(&args, &default_root()?);
    }
    if svgsafe_policy::handles(&args[0]) {
        return svgsafe_policy::run(&args, &default_root()?);
    }
    if spaces_recovery::handles(&args[0]) {
        return spaces_recovery::run(&args, &default_root()?);
    }
    if talk_boot::handles(&args[0]) {
        return talk_boot::run(&args, &default_root()?);
    }
    if rust_suite::handles(&args[0]) {
        return rust_suite::run(&args, &default_root()?);
    }
    if mail_i18n::handles(&args[0]) {
        return mail_i18n::run(&args, &default_root()?);
    }
    if qr_page_browser::handles(&args[0]) {
        return qr_page_browser::run(&args, &default_root()?);
    }
    if mail_rust_search::handles(&args[0]) {
        return mail_rust_search::run(&args, &default_root()?);
    }
    if mail_boot::handles(&args[0]) {
        return mail_boot::run(&args, &default_root()?);
    }
    if mail_reader_local::handles(&args[0]) {
        return mail_reader_local::run(&args, &default_root()?);
    }
    if draw_boot::handles(&args[0]) {
        return draw_boot::run(&args, &default_root()?);
    }
    if draw_rust_routing::handles(&args[0]) {
        return draw_rust_routing::run(&args, &default_root()?);
    }
    if disk_change::handles(&args[0]) {
        return disk_change::run(&args, &default_root()?);
    }
    if talk_rust_text::handles(&args[0]) {
        return talk_rust_text::run(&args, &default_root()?);
    }
    if mail_rust_mime::handles(&args[0]) {
        return mail_rust_mime::run(&args, &default_root()?);
    }
    if mail_sanitize::handles(&args[0]) {
        return mail_sanitize::run(&args, &default_root()?);
    }
    if slides_agent_reads::handles(&args[0]) {
        return slides_agent_reads::run(&args, &default_root()?);
    }
    if slides_table_radius::handles(&args[0]) {
        return slides_table_radius::run(&args, &default_root()?);
    }
    if slides_sidebar_drop_end::handles(&args[0]) {
        return slides_sidebar_drop_end::run(&args, &default_root()?);
    }
    if slides_stacks::handles(&args[0]) {
        return slides_stacks::run(&args, &default_root()?);
    }
    if slides_steady_chrome::handles(&args[0]) {
        return slides_steady_chrome::run(&args, &default_root()?);
    }
    if slides_typed_list::handles(&args[0]) {
        return slides_typed_list::run(&args, &default_root()?);
    }
    if type_boot::handles(&args[0]) {
        return type_boot::run(&args, &default_root()?);
    }
    if type_find::handles(&args[0]) {
        return type_find::run(&args, &default_root()?);
    }
    if args[0] == "affected-plan" {
        return affected_plan::run(&args);
    }
    if native_gates::handles(&args[0]) {
        return native_gates::run(&args);
    }
    if codegen::handles(&args[0]) {
        return codegen::run(&args);
    }
    if site_host::handles(&args[0]) {
        return site_host::run(&args, &default_root()?);
    }
    if site_inventory::handles(&args[0]) {
        return site_inventory::run(&args, &default_root()?);
    }
    if home_web_build::handles(&args[0]) {
        return home_web_build::run(&args, &default_root()?);
    }
    if args[0] == "home-web-serve" {
        return home_web_serve::run(&args, &default_root()?);
    }
    if signin_serve::handles(&args[0]) {
        return signin_serve::run(&args, &default_root()?);
    }
    if args[0] == "id-pages" {
        return id_pages::run(&args, &default_root()?);
    }
    if qr_page::handles(&args[0]) {
        return qr_page::run(&args, &default_root()?);
    }
    if guestbook::handles(&args[0]) {
        return guestbook::run(&args, &default_root()?);
    }
    if guestbook_ops::handles(&args[0]) {
        return guestbook_ops::run(&args, &default_root()?);
    }
    if guestbook_reseed::handles(&args[0]) {
        return guestbook_reseed::run(&args, &default_root()?);
    }
    if worker_dev::handles(&args[0]) {
        return worker_dev::run(&args, &default_root()?);
    }
    if deck_assets::handles(&args[0]) {
        return deck_assets::run(&args, &default_root()?);
    }
    if workflow_commands::handles(&args[0]) {
        return workflow_commands::run(&args);
    }
    if webext_pack::handles(&args[0]) {
        return webext_pack::run(&args, &default_root()?);
    }
    if webext_id::handles(&args[0]) {
        return webext_id::run(&args, &default_root()?);
    }
    if model_keys::handles(&args[0]) {
        return model_keys::run(&args, &default_root()?);
    }
    if display_table::handles(&args[0]) {
        return display_table::run(&args, &default_root()?);
    }
    if native_tests::handles(&args[0]) {
        return native_tests::run(&args, &default_root()?);
    }
    if home_release::handles(&args[0]) {
        return home_release::run(&args, &default_root()?);
    }
    if release_orchestrator::handles(&args[0]) {
        return release_orchestrator::run(&args, &default_root()?);
    }
    if release_commands::handles(&args[0]) {
        return release_commands::run(&args);
    }
    if commands::handles(&args[0]) {
        return commands::run(args);
    }
    if static_serve::handles(&args[0]) {
        return static_serve::run(&args);
    }
    if args[0] != "serve" {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "unknown command; use bentoo --help",
        ));
    }
    let mut root = default_root()?;
    let mut bind = "127.0.0.1".to_string();
    let mut port = 4174;
    let mut at = 1;
    while at < args.len() {
        if matches!(args[at].as_str(), "--help" | "-h") {
            return run(vec!["--help".into()]);
        }
        let value = args
            .get(at + 1)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "option needs a value"))?;
        match args[at].as_str() {
            "--root" => root = PathBuf::from(value),
            "--host" => bind.clone_from(value),
            "--port" => {
                port = value.parse().map_err(|_| {
                    io::Error::new(
                        io::ErrorKind::InvalidInput,
                        "port must be 0 or 1024 through 65535",
                    )
                })?
            }
            _ => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "unknown serve option",
                ))
            }
        }
        at += 2;
    }
    serve::serve(&root, &bind, port)
}

fn typecheck(root: &std::path::Path, app: &str, native: &deps::NativeDeps) -> io::Result<()> {
    // Native TypeScript does not resolve Windows verbatim paths in JSON paths.
    let modules = canonical_root(native.modules.clone())?;
    let config = root.join(format!("tools/bentoo-cli/.cache/{app}.tsconfig.json"));
    let settings = serde_json::json!({
        "extends": root.join(app).join("tsconfig.json"),
        "files": [root.join("tools/bentoo-cli/browser-assets.d.ts")],
        "compilerOptions": {
            "paths": {
                "reveal.js": [modules.join("@types/reveal.js/index.d.ts")],
                "*": [format!("{}/*", modules.display()).replace('\\', "/")]
            },
            "typeRoots": [modules.join("@types")],
            "types": []
        }
    });
    std::fs::write(&config, serde_json::to_vec_pretty(&settings)?)?;
    let status = std::process::Command::new(&native.typescript)
        .arg("--project")
        .arg(config)
        .arg("--noEmit")
        .current_dir(root)
        .status()?;
    if !status.success() {
        return Err(io::Error::other(format!(
            "bentoo/{app} native semantic typecheck failed"
        )));
    }
    println!("bentoo/{app}: native semantic typecheck passed");
    Ok(())
}

fn default_root() -> io::Result<PathBuf> {
    let cwd = env::current_dir()?;
    if cwd.join("home/local-preview/index.html").is_file() {
        return Ok(cwd);
    }
    Ok(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."))
}

fn canonical_root(path: PathBuf) -> io::Result<PathBuf> {
    let path = path.canonicalize()?;
    #[cfg(windows)]
    {
        let text = path.to_string_lossy();
        if let Some(unc) = text.strip_prefix(r"\\?\UNC\") {
            return Ok(PathBuf::from(format!(r"\\{unc}")));
        }
        if let Some(disk) = text.strip_prefix(r"\\?\") {
            return Ok(PathBuf::from(disk));
        }
    }
    Ok(path)
}
