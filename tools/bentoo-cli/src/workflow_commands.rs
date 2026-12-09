// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native check/sweep CLI wiring. Selection and execution share one catalog;
//! no original shell text is executed and partial runs never certify releases.
use crate::{affected_plan as affected, cancel, check_runner as runner};
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    time::{Instant, SystemTime, UNIX_EPOCH},
};

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message.to_string())
}
pub fn handles(command: &str) -> bool {
    matches!(command, "native-check" | "native-sweep")
}
#[derive(Debug)]
struct Arguments {
    command: String,
    root: Option<PathBuf>,
    mode: runner::Mode,
    base: Option<String>,
    release: Option<String>,
    since: Option<String>,
    deep: bool,
    only: Vec<String>,
    jobs: Option<usize>,
    memory: Option<usize>,
    timeout_ms: Option<u64>,
    budget_seconds: f64,
    dry_run: bool,
    json: bool,
    output: Option<PathBuf>,
    logs: Option<PathBuf>,
    results: Option<PathBuf>,
    rerun_failed: bool,
}
fn value(args: &[String], at: usize) -> io::Result<&str> {
    args.get(at + 1)
        .map(String::as_str)
        .filter(|s| !s.is_empty() && !s.starts_with('-'))
        .ok_or_else(|| invalid(format!("{} needs a value", args[at])))
}
fn positive_integer(value: &str, what: &str) -> io::Result<usize> {
    if !value.bytes().all(|b| b.is_ascii_digit()) {
        return Err(invalid(format!("{what} needs a positive integer")));
    }
    value
        .parse::<usize>()
        .ok()
        .filter(|n| *n > 0)
        .ok_or_else(|| invalid(format!("{what} needs a positive integer")))
}
fn seconds(value: &str, what: &str, allow_zero: bool) -> io::Result<f64> {
    let n: f64 = value
        .parse()
        .map_err(|_| invalid(format!("{what} needs seconds")))?;
    if !n.is_finite() || n < 0. || (!allow_zero && n == 0.) || n > 86400. {
        return Err(invalid(format!(
            "{what} must be {} through 86400 seconds",
            if allow_zero { "0" } else { "greater than 0" }
        )));
    }
    Ok(n)
}
fn parse(args: &[String]) -> io::Result<Arguments> {
    let command = args
        .first()
        .filter(|s| handles(s))
        .ok_or_else(|| invalid("expected native-check or native-sweep"))?;
    let mut out = Arguments {
        command: command.clone(),
        root: None,
        mode: if command == "native-check" {
            runner::Mode::Affected
        } else {
            runner::Mode::Full
        },
        base: None,
        release: None,
        since: None,
        deep: false,
        only: vec![],
        jobs: None,
        memory: None,
        timeout_ms: None,
        budget_seconds: 15.,
        dry_run: false,
        json: false,
        output: None,
        logs: None,
        results: None,
        rerun_failed: false,
    };
    let mut seen = BTreeSet::new();
    let mut explicit_mode = None;
    let mut at = 1;
    while at < args.len() {
        let flag = args[at].as_str();
        if !seen.insert(flag) {
            return Err(invalid(format!("duplicate {flag}")));
        }
        match flag {
            "--affected" | "--full" | "--release" => {
                if let Some(old) = explicit_mode.replace(flag) {
                    return Err(invalid(format!("{old} conflicts with {flag}")));
                }
                out.mode = match flag { "--affected" => runner::Mode::Affected, "--full" => runner::Mode::Full, _ => runner::Mode::Release };
                if flag == "--release" {
                    let app = value(args, at)?;
                    if !affected::APPS.contains(&app) { return Err(invalid("--release must name one of the eight applications")); }
                    out.release = Some(app.into());
                    at += 2;
                } else if flag == "--affected" && args.get(at + 1).is_some_and(|s| !s.starts_with('-')) {
                    out.base = Some(value(args, at)?.into());
                    at += 2;
                } else { at += 1; }
            }
            "--root" | "--since" | "--only" | "--jobs" | "--memory" | "--timeout" | "--budget" | "--out" | "--logs" | "--results" => {
                let text = value(args, at)?;
                match flag {
                    "--root" => out.root = Some(text.into()),
                    "--since" => out.since = Some(text.into()),
                    "--only" => {
                        out.only = text.split(',').map(str::trim).map(String::from).collect();
                        if out.only.iter().any(|s| s.is_empty() || s.contains(['\0','\n','\r'])) { return Err(invalid("--only needs nonempty comma-separated literal terms")); }
                    }
                    "--jobs" => {
                        let jobs = positive_integer(text,flag)?;
                        if jobs > 64 { return Err(invalid("--jobs must be between 1 and 64")); }
                        out.jobs = Some(jobs);
                    }
                    "--memory" => out.memory = Some(positive_integer(text,flag)?),
                    "--timeout" => {
                        let ms = (seconds(text,flag,false)? * 1000.).round() as u64;
                        if ms == 0 { return Err(invalid("--timeout must be at least 0.001 seconds")); }
                        out.timeout_ms = Some(ms);
                    }
                    "--budget" => out.budget_seconds = seconds(text,flag,true)?,
                    "--out" => out.output = Some(text.into()),
                    "--logs" => out.logs = Some(text.into()),
                    "--results" => out.results = Some(text.into()),
                    _ => unreachable!(),
                }
                at += 2;
            }
            "--deep" => { out.deep=true; at+=1; }
            "--dry-run" => { out.dry_run=true; at+=1; }
            "--json" => { out.json=true; at+=1; }
            "--rerun-failed" => { out.rerun_failed=true; at+=1; }
            "--head" => return Err(invalid("native-check/native-sweep execute the current source tree; use affected-plan --head REV for historical read-only plans")),
            "--platform" => return Err(invalid("execution uses the actual host platform; other-platform steps remain not-here")),
            _ => return Err(invalid(format!("unknown {} option {flag}",out.command))),
        }
    }
    if out.since.is_some() && out.mode != runner::Mode::Release {
        return Err(invalid("--since requires --release APP"));
    }
    if !out.only.is_empty() && out.mode != runner::Mode::Full {
        return Err(invalid(
            "--only requires a full run (--full or native-sweep)",
        ));
    }
    if seen.contains("--budget") && out.mode != runner::Mode::Affected {
        return Err(invalid(
            "--budget is the affected selection estimate; full/release runs have no quick budget",
        ));
    }
    if out.dry_run && out.results.is_some() {
        return Err(invalid(
            "--dry-run cannot remember sweep execution results; use --out for a planning report",
        ));
    }
    if out
        .output
        .as_ref()
        .is_some_and(|p| out.logs.as_ref() == Some(p) || out.results.as_ref() == Some(p))
    {
        return Err(invalid(
            "--out is a report file and must differ from --logs/--results directories",
        ));
    }
    Ok(out)
}
const HELP: &str = "bentoo native-check [--affected [BASE] | --full | --release APP [--since BASE]] [options]\nbentoo native-sweep [--affected [BASE] | --full | --release APP [--since BASE]] [options]\n\nNative-check defaults to affected; native-sweep defaults to full. Options:\n  --only TERMS       Comma-separated literal id/name/script terms; full mode only.\n  --deep             Include the deep tier; preserve actual host-platform checks.\n  --jobs N           Concurrent native jobs, 1..64.\n  --memory MB        Reservation budget in MiB; oversized jobs run alone.\n  --budget SECONDS   Affected selection estimate, default 15; pinned checks remain selected.\n  --timeout SECONDS  Per-provider/step timeout; default 2700, maximum 86400.\n  --dry-run          Plan only; the report is not a test pass.\n  --json             Write structured plan/run output to stdout.\n  --out FILE         Write structured plan/run output to a file.\n  --logs DIR         Native child logs (no shell execution).\n  --results DIR      Append-only native sweep receipt, after a real run.\n  --rerun-failed     Rerun failures alone; flaky runs still fail.\n  --root PATH        Repository root.\n\nAffected execution has the original 45-second start deadline. Full/release runs\nhave no quick deadline. Unsupported commands/providers/variants stay blocked.\nPartial native runs never authorize releases. Historical --head execution and\nplatform overrides are refused; use affected-plan for historical read-only plans.";

#[derive(Serialize)]
struct SourceSummary {
    base: String,
    base_description: String,
    head: Option<String>,
    source_view_sha256: String,
    changed: Vec<String>,
    unread: Vec<String>,
    deleted_ghosts: Vec<String>,
    want_builds: Vec<String>,
    base_catalog_fallback: Option<String>,
}
#[derive(Serialize)]
struct WorkflowReport {
    format: u32,
    command: String,
    ok: bool,
    dry_run: bool,
    selected_checks_ok: bool,
    complete: bool,
    partial: bool,
    release_eligible: bool,
    execution_status: &'static str,
    source: SourceSummary,
    selection: affected::Selection,
    plan: runner::ExecutionPlan,
    run: runner::RunReport,
    remembered_receipt: Option<PathBuf>,
    memory_estimates: MemoryEstimates,
}
#[derive(Serialize)]
struct MemoryEstimates {
    cache: PathBuf,
    loaded_reservations: usize,
    learned_jobs: usize,
    saved: bool,
    notes: Vec<String>,
}
fn memory_learning_permitted(
    report: &runner::RunReport,
    identity: &runner::memory::Identity,
) -> bool {
    let digest = |value: &str| {
        value.len() == 64
            && value
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    };
    !report.dry_run
        && report.diagnostics.is_empty()
        && digest(&report.source_sha256)
        && report.source_sha256 == report.staged_source_sha256
        && digest(&report.staged_artifacts_sha256)
        && report.recipe_sha256 == identity.recipe_sha256
        && report.executable_sha256 == identity.executable_sha256
        && report.environment_sha256 == identity.environment_sha256
}
#[derive(Debug)]
struct Completion {
    ok: bool,
    complete: bool,
    partial: bool,
    release_eligible: bool,
}
#[derive(Default, Clone, Copy)]
struct CoverageState {
    only: bool,
    omitted: bool,
    left: bool,
    selected_ok: bool,
    selected_complete: bool,
}
fn completion(
    command: &str,
    mode: runner::Mode,
    dry_run: bool,
    state: CoverageState,
) -> Completion {
    // A release scope is complete when every step selected for that scope ran;
    // an affected run and an explicit subset never establish a complete sweep.
    let scoped = matches!(mode, runner::Mode::Full | runner::Mode::Release);
    let partial = state.only || mode == runner::Mode::Affected || state.omitted || state.left;
    let complete = !dry_run && scoped && state.selected_complete && !partial;
    let allowed_check = command == "native-check"
        && match mode {
            runner::Mode::Affected => true,
            runner::Mode::Full => state.only || complete,
            runner::Mode::Release => false,
        };
    let allowed_sweep = command == "native-sweep" && state.selected_ok && complete;
    Completion {
        ok: !dry_run && state.selected_ok && (allowed_check || allowed_sweep),
        complete,
        partial,
        release_eligible: allowed_sweep,
    }
}
pub fn run(args: &[String]) -> io::Result<()> {
    if args.len() == 2 && matches!(args[1].as_str(), "--help" | "-h") && handles(&args[0]) {
        println!("{HELP}");
        return Ok(());
    }
    let args = parse(args)?;
    let root = crate::canonical_root(match &args.root {
        Some(root) => root.clone(),
        None => crate::default_root()?,
    })?;
    let mut options = runner::Options {
        mode: args.mode,
        dry_run: args.dry_run,
        rerun_failed: args.rerun_failed,
        ..runner::Options::default()
    };
    if let Some(n) = args.jobs {
        options.jobs = n;
    }
    if let Some(n) = args.memory {
        options.memory_mb = n;
    }
    if let Some(n) = args.timeout_ms {
        options.timeout_ms = n;
    }
    options.deadline_ms = if args.mode == runner::Mode::Affected {
        45000
    } else {
        u64::MAX
    };
    options.log_dir = args.logs.as_ref().map(|p| root.join(p));
    options.scope = args
        .release
        .as_ref()
        .map_or_else(|| "all".into(), |app| format!("release-{app}"));
    let _cancellation = if args.dry_run {
        None
    } else {
        Some(cancel::install(options.cancellation.clone())?)
    };
    let started = Instant::now();
    let (base, base_description) = match args.mode {
        runner::Mode::Affected => {
            let base = affected::base_for(&root, args.base.as_deref(), "HEAD")?;
            (base.sha, base.how)
        }
        runner::Mode::Release => {
            let app = args
                .release
                .as_deref()
                .ok_or_else(|| invalid("release mode has no application"))?;
            let reference = if let Some(base) = &args.since {
                base.clone()
            } else {
                affected::previous_tag(&root, app, "HEAD")?.ok_or_else(|| {
                    invalid(format!(
                        "bentoo/{app} has no previous release tag; supply --since BASE explicitly"
                    ))
                })?
            };
            let base = affected::base_for(&root, Some(&reference), "HEAD")?;
            (
                base.sha,
                format!("release base: {reference} ({})", base.how),
            )
        }
        runner::Mode::Full => {
            let base = affected::base_for(&root, Some("HEAD"), "HEAD")?;
            (
                base.sha,
                "full catalog; HEAD is only the graph distance base".into(),
            )
        }
    };
    let source_plan = affected::plan_for(&root, &base, None)?;
    let selection_options = affected::SelectionOptions {
        mode: match args.mode {
            runner::Mode::Affected => affected::Mode::Affected,
            runner::Mode::Full => affected::Mode::Full,
            runner::Mode::Release => affected::Mode::Release,
        },
        deep: args.deep,
        workers: options.jobs,
        budget_seconds: args.budget_seconds,
        only: args.only.clone(),
        ..affected::SelectionOptions::default()
    };
    let mut selection = affected::select(&source_plan, &selection_options)?;
    if !args.only.is_empty() {
        let platforms = source_plan
            .catalog
            .steps
            .iter()
            .map(|s| (s.id.clone(), s.platform.clone()))
            .collect();
        only_current_platform(&mut selection, &platforms, &selection_options.platform)?;
    }
    if !args.only.is_empty() && selection.chosen.is_empty() {
        return Err(invalid(format!(
            "no eligible full-tier command matches --only {}; no command was run",
            args.only.join(",")
        )));
    }
    options.selected = Some(
        selection
            .chosen
            .iter()
            .map(|s| runner::SelectionItem {
                step_id: s.step_id.clone(),
                why: s.why.clone(),
                always: s.always,
                needs: s.needs.clone(),
            })
            .collect(),
    );
    options.base = Some(source_plan.base.clone());
    let mut execution = runner::plan(&root, &source_plan.catalog, &options)?;
    let memory_path = root.join("tools/bentoo-cli/.cache/native-memory.json");
    let memory_identity = runner::memory::Identity::current(&root, &options.executable)?;
    let mut memory_weights = runner::memory::Weights::load(&memory_path, &memory_identity)?;
    options.memory_weights_mb = memory_weights.reservations(&execution)?;
    let loaded_reservations = options.memory_weights_mb.len();
    if loaded_reservations > 0 {
        execution = runner::plan(&root, &source_plan.catalog, &options)?;
    }
    // The affected graph and the execution snapshot must refer to the same bytes.
    // The runner independently checks its snapshot again before staging/execution.
    if affected::TreeView::load(&root, None)?.sha256 != source_plan.source_view_sha256 {
        return Err(invalid(
            "source changed between affected planning and native execution planning",
        ));
    }
    options.elapsed_before_run_ms = started.elapsed().as_millis().min(u64::MAX as u128) as u64;
    let mut result = runner::run(&root, &execution, &options)?;
    let mut learned_jobs = 0;
    if memory_learning_permitted(&result, &memory_identity) {
        for entry in &result.results {
            let item = execution
                .items
                .iter()
                .find(|item| item.step.id == entry.id)
                .ok_or_else(|| invalid("memory observation is absent from its execution plan"))?;
            if memory_weights.learn(item, entry, result.mode)? {
                learned_jobs += 1;
            }
        }
    } else {
        memory_weights.notes.push(
            "memory estimates were not learned: dry run or incomplete execution integrity".into(),
        );
    }
    if learned_jobs > 0 {
        memory_weights.save_atomic(&memory_path)?;
    }
    let coverage = completion(
        &args.command,
        args.mode,
        args.dry_run,
        CoverageState {
            only: !args.only.is_empty(),
            omitted: !execution.omitted.is_empty(),
            left: !selection.left.is_empty(),
            selected_ok: result.ok,
            selected_complete: result.complete,
        },
    );
    result.complete = coverage.complete;
    // Native-check and partial/unavailable sweep runs never carry release
    // eligibility. Only a real, fully selected native-sweep run may prove one.
    result.release_eligible = coverage.release_eligible;
    let remembered = if let Some(dir) = &args.results {
        Some(runner::sweep::remember(&root.join(dir), &result)?)
    } else {
        None
    };
    let report = WorkflowReport {
        format: 1,
        command: args.command.clone(),
        ok: coverage.ok,
        dry_run: args.dry_run,
        selected_checks_ok: result.ok,
        complete: coverage.complete,
        partial: coverage.partial,
        release_eligible: coverage.release_eligible,
        execution_status: if args.dry_run {
            "not-run-plan-only"
        } else if coverage.release_eligible {
            "passed-complete-native-sweep"
        } else if coverage.ok {
            "passed-selected-native-checks"
        } else {
            "incomplete-or-not-passed"
        },
        source: SourceSummary {
            base: source_plan.base,
            base_description,
            head: source_plan.head,
            source_view_sha256: source_plan.source_view_sha256,
            changed: source_plan.changed,
            unread: source_plan.unread,
            deleted_ghosts: source_plan.deleted_ghosts,
            want_builds: source_plan.want_builds,
            base_catalog_fallback: source_plan.base_catalog_fallback,
        },
        selection,
        plan: execution,
        run: result,
        remembered_receipt: remembered,
        memory_estimates: MemoryEstimates {
            cache: memory_path,
            loaded_reservations,
            learned_jobs,
            saved: learned_jobs > 0,
            notes: memory_weights.notes,
        },
    };
    if let Some(path) = &args.output {
        write_report(&root.join(path), &report)?;
    }
    if args.json {
        println!(
            "{}",
            serde_json::to_string_pretty(&report).map_err(invalid)?
        );
    } else {
        print_summary(&report);
    }
    if args.dry_run || report.ok {
        Ok(())
    } else {
        Err(io::Error::other("native workflow is incomplete or not passed; inspect blocked/not-here/timeout/cancelled and omitted results (no release proof was issued)"))
    }
}
fn only_current_platform(
    selection: &mut affected::Selection,
    platforms: &BTreeMap<String, String>,
    current: &str,
) -> io::Result<()> {
    let mut here = vec![];
    for chosen in std::mem::take(&mut selection.chosen) {
        let platform = platforms
            .get(&chosen.step_id)
            .ok_or_else(|| invalid("selected command is absent from the same catalog"))?;
        if platform == current {
            here.push(chosen);
        } else {
            selection.left.push(affected::Left {
                step_id: chosen.step_id,
                reason: format!(
                    "NotHere: requires {platform}; this explicit subset runs on {current}"
                ),
            });
        }
    }
    selection.chosen = here;
    Ok(())
}
fn print_summary(report: &WorkflowReport) {
    let mut counts = BTreeMap::new();
    for entry in &report.run.results {
        *counts
            .entry(format!("{:?}", entry.status))
            .or_insert(0usize) += 1;
    }
    println!(
        "{}: {} selected, {} left, {} unreached; {}",
        report.command,
        report.selection.chosen.len(),
        report.selection.left.len(),
        report.selection.unreached,
        report.execution_status
    );
    println!(
        "base {} ({}); statuses {}; selected checks ok: {}; partial: {}; complete: {}; release eligible: {}",
        &report.source.base[..report.source.base.len().min(12)],
        report.source.base_description,
        counts
            .into_iter()
            .map(|(s, n)| format!("{s}={n}"))
            .collect::<Vec<_>>()
            .join(", "), report.selected_checks_ok, report.partial, report.complete,
        report.release_eligible
    );
    for entry in &report.run.results {
        println!("  {:?} {}: {}", entry.status, entry.id, entry.note);
    }
    for left in &report.selection.left {
        println!("  NOT RUN {}: {}", left.step_id, left.reason);
    }
    let explained = report
        .selection
        .left
        .iter()
        .map(|s| s.step_id.as_str())
        .collect::<BTreeSet<_>>();
    for id in &report.plan.omitted {
        if !explained.contains(id.as_str()) {
            println!("  NOT RUN {id}: outside the selected scope");
        }
    }
    for diagnostic in &report.run.diagnostics {
        println!("  diagnostic: {diagnostic}");
    }
    println!(
        "memory estimates: {} loaded reservations, {} learned jobs; {}",
        report.memory_estimates.loaded_reservations,
        report.memory_estimates.learned_jobs,
        report.memory_estimates.cache.display()
    );
    for note in &report.memory_estimates.notes {
        println!("  memory: {note}");
    }
    if let Some(path) = &report.run.logs {
        println!("logs: {path}");
    }
    if let Some(path) = &report.remembered_receipt {
        println!("native receipt: {}", path.display());
    }
}
fn write_report(path: &Path, report: &impl Serialize) -> io::Result<()> {
    let bytes = serde_json::to_vec_pretty(report).map_err(invalid)?;
    if bytes.len() > 64 * 1024 * 1024 {
        return Err(invalid("workflow report exceeds its byte budget"));
    }
    let parent = path
        .parent()
        .ok_or_else(|| invalid("report path has no parent"))?;
    let mut ancestor = PathBuf::new();
    for part in parent.components() {
        ancestor.push(part);
        if matches!(part, std::path::Component::Prefix(_)) {
            continue;
        }
        match fs::symlink_metadata(&ancestor) {
            Ok(m) if m.file_type().is_symlink() => {
                return Err(invalid("report ancestor is a link"))
            }
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
    }
    if let Ok(meta) = fs::symlink_metadata(path) {
        if !meta.is_file() || meta.file_type().is_symlink() {
            return Err(invalid("report output is not a regular file"));
        }
    }
    fs::create_dir_all(parent)?;
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(invalid)?
        .as_nanos();
    let temporary = parent.join(format!(
        ".native-workflow-{}-{nonce}.tmp",
        std::process::id()
    ));
    let result = (|| {
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)?;
        file.write_all(&bytes)?;
        file.write_all(b"\n")?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temporary, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(temporary);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn memory_history_rejects_dry_runs_and_invalidated_execution_evidence() {
        let identity = runner::memory::Identity {
            platform: "windows-x86_64".into(),
            recipe_sha256: "1".repeat(64),
            executable_sha256: "2".repeat(64),
            environment_sha256: "3".repeat(64),
        };
        let original = serde_json::json!({
            "format":1,"mode":"full","scope":"all","base":null,
            "commit":"a".repeat(40),"source_sha256":"4".repeat(64),
            "staged_source_sha256":"4".repeat(64),"staged_artifacts_sha256":"5".repeat(64),
            "generated_inputs":{},"definition_sha256":"6".repeat(64),
            "executable_sha256":identity.executable_sha256,"recipe_sha256":identity.recipe_sha256,
            "environment_sha256":identity.environment_sha256,"started_unix_ms":1,"milliseconds":1,
            "dry_run":false,"ok":false,"complete":false,"release_eligible":false,
            "cache_policy":"no-pass-reuse","jobs":1,"memory_mb":2048,
            "providers":[],"results":[],"omitted":["unported"],"diagnostics":[],"logs":null
        });
        let valid: runner::RunReport = serde_json::from_value(original.clone()).unwrap();
        // Partial historical coverage does not discard an independently sound
        // executed job's resource observation. Each job still has its own guard.
        assert!(memory_learning_permitted(&valid, &identity));
        for (field, bad) in [
            ("dry_run", serde_json::json!(true)),
            (
                "diagnostics",
                serde_json::json!(["source changed after execution"]),
            ),
            ("staged_source_sha256", serde_json::json!("7".repeat(64))),
            ("source_sha256", serde_json::json!("")),
            ("staged_artifacts_sha256", serde_json::json!("x".repeat(64))),
            ("recipe_sha256", serde_json::json!("7".repeat(64))),
            ("executable_sha256", serde_json::json!("7".repeat(64))),
            ("environment_sha256", serde_json::json!("7".repeat(64))),
        ] {
            let mut value = original.clone();
            value[field] = bad;
            let invalid = serde_json::from_value(value).unwrap();
            assert!(!memory_learning_permitted(&invalid, &identity), "{field}");
        }
    }
    #[test]
    fn subset_success_cannot_turn_into_full_or_release_success() {
        let subset = completion(
            "native-check",
            runner::Mode::Full,
            false,
            CoverageState {
                only: true,
                omitted: true,
                selected_ok: true,
                ..CoverageState::default()
            },
        );
        assert!(subset.ok && subset.partial && !subset.complete);
        let full = completion(
            "native-check",
            runner::Mode::Full,
            false,
            CoverageState {
                omitted: true,
                selected_ok: true,
                ..CoverageState::default()
            },
        );
        assert!(!full.ok && !full.complete);
        let dry = completion(
            "native-check",
            runner::Mode::Full,
            true,
            CoverageState {
                only: true,
                selected_ok: true,
                ..CoverageState::default()
            },
        );
        assert!(!dry.ok && !dry.complete);
        let sweep = completion(
            "native-sweep",
            runner::Mode::Full,
            false,
            CoverageState {
                selected_ok: true,
                selected_complete: true,
                ..CoverageState::default()
            },
        );
        assert!(sweep.ok && sweep.complete && !sweep.partial && sweep.release_eligible);
        let release = completion(
            "native-sweep",
            runner::Mode::Release,
            false,
            CoverageState {
                selected_ok: true,
                selected_complete: true,
                ..CoverageState::default()
            },
        );
        assert!(release.ok && release.complete && !release.partial && release.release_eligible);
    }
    #[test]
    fn only_complete_native_sweep_runs_are_release_proofs() {
        let complete = CoverageState {
            selected_ok: true,
            selected_complete: true,
            ..CoverageState::default()
        };
        let check = completion("native-check", runner::Mode::Full, false, complete);
        assert!(check.ok && check.complete && !check.release_eligible);
        let dry = completion("native-sweep", runner::Mode::Full, true, complete);
        assert!(!dry.ok && !dry.complete && !dry.release_eligible);
        let affected = completion("native-sweep", runner::Mode::Affected, false, complete);
        assert!(!affected.ok && !affected.complete && !affected.release_eligible);
        for state in [
            CoverageState {
                only: true,
                ..complete
            },
            CoverageState {
                omitted: true,
                ..complete
            },
            CoverageState {
                left: true,
                ..complete
            },
            CoverageState {
                selected_ok: false,
                ..complete
            },
        ] {
            let partial = completion("native-sweep", runner::Mode::Full, false, state);
            assert!(!partial.release_eligible);
        }
    }
    #[test]
    fn explicit_subset_keeps_other_platforms_unexecuted_and_visible() {
        let choice = |id: &str| affected::Chosen {
            step_id: id.into(),
            why: "fixture".into(),
            always: true,
            needs: vec![],
        };
        let mut selection = affected::Selection {
            chosen: vec![choice("linux"), choice("windows")],
            left: vec![],
            builds: vec![],
            unreached: 0,
            estimated_budget_seconds: 0.,
            execution_status: "not-run-plan-only",
        };
        only_current_platform(
            &mut selection,
            &BTreeMap::from([
                ("linux".into(), "linux".into()),
                ("windows".into(), "windows".into()),
            ]),
            "windows",
        )
        .unwrap();
        assert_eq!(selection.chosen.len(), 1);
        assert_eq!(selection.chosen[0].step_id, "windows");
        assert_eq!(selection.left.len(), 1);
        assert!(selection.left[0].reason.contains("NotHere"));
        assert!(only_current_platform(&mut selection, &BTreeMap::new(), "windows").is_err());
    }
    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|s| s.to_string()).collect()
    }
    #[test]
    fn defaults_and_explicit_modes_are_distinct() {
        assert_eq!(
            parse(&args(&["native-check"])).unwrap().mode,
            runner::Mode::Affected
        );
        assert_eq!(
            parse(&args(&["native-sweep"])).unwrap().mode,
            runner::Mode::Full
        );
        let a = parse(&args(&[
            "native-sweep",
            "--affected",
            "HEAD~2",
            "--dry-run",
        ]))
        .unwrap();
        assert_eq!(a.mode, runner::Mode::Affected);
        assert_eq!(a.base.as_deref(), Some("HEAD~2"));
        assert!(parse(&args(&["native-check", "--affected", "--dry-run"]))
            .unwrap()
            .base
            .is_none());
        let a = parse(&args(&[
            "native-check",
            "--release",
            "slides",
            "--since",
            "v1.2.10",
            "--deep",
        ]))
        .unwrap();
        assert_eq!(a.mode, runner::Mode::Release);
        assert_eq!(a.release.as_deref(), Some("slides"));
        assert_eq!(a.since.as_deref(), Some("v1.2.10"));
        assert!(a.deep);
    }
    #[test]
    fn missing_conflicting_duplicate_and_unknown_options_never_pass() {
        for values in [
            vec![],
            vec!["other"],
            vec!["native-check", "--jobs"],
            vec!["native-check", "--wat"],
            vec!["native-check", "--full", "--affected", "HEAD"],
            vec!["native-sweep", "--release", "slides", "--full"],
            vec!["native-sweep", "--full", "--full"],
            vec!["native-check", "--deep", "--deep"],
            vec!["native-sweep", "--out", "x", "--out", "y"],
            vec!["native-check", "--head", "HEAD"],
            vec!["native-sweep", "--platform", "linux"],
            vec!["native-check", "--since", "HEAD"],
            vec!["native-sweep", "--release", "unknown"],
            vec!["native-check", "--only", "mime"],
            vec!["native-sweep", "--budget", "2"],
            vec!["native-sweep", "--dry-run", "--results", "x"],
            vec!["native-sweep", "--only", "a,,b"],
            vec!["native-sweep", "--only", " "],
            vec!["native-sweep", "--out", "x", "--logs", "x"],
            vec!["native-sweep", "--json", "x.json"],
        ] {
            assert!(parse(&args(&values)).is_err(), "{values:?}");
        }
    }
    #[test]
    fn budgets_and_literal_only_terms_are_validated_before_planning() {
        let a = parse(&args(&[
            "native-check",
            "--jobs",
            "2",
            "--memory",
            "4096",
            "--timeout",
            "0.125",
            "--budget",
            "0",
            "--out",
            "report.json",
            "--logs",
            "logs",
            "--json",
        ]))
        .unwrap();
        assert_eq!(a.jobs, Some(2));
        assert_eq!(a.memory, Some(4096));
        assert_eq!(a.timeout_ms, Some(125));
        assert_eq!(a.budget_seconds, 0.);
        assert!(a.json);
        let a = parse(&args(&[
            "native-sweep",
            "--only",
            "name:with spaces, scripts/test-mail-mime.ts",
            "--rerun-failed",
        ]))
        .unwrap();
        assert_eq!(
            a.only,
            vec!["name:with spaces", "scripts/test-mail-mime.ts"]
        );
        assert!(a.rerun_failed);
        for (flag, value) in [
            ("--jobs", "0"),
            ("--jobs", "65"),
            ("--jobs", "1.5"),
            ("--jobs", "-1"),
            ("--memory", "0"),
            ("--memory", "1.2"),
            ("--timeout", "0"),
            ("--timeout", "0.000001"),
            ("--timeout", "86401"),
            ("--timeout", "NaN"),
            ("--budget", "inf"),
            ("--budget", "-1"),
        ] {
            assert!(
                parse(&args(&["native-check", flag, value])).is_err(),
                "{flag} {value}"
            );
        }
    }
    #[test]
    fn report_writes_only_the_requested_regular_file() {
        let stage = crate::frontend::Stage::new().unwrap();
        let path = stage.path.join("nested/report.json");
        write_report(&path, &serde_json::json!({"ok":false,"dry_run":true})).unwrap();
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&fs::read(&path).unwrap()).unwrap()["ok"],
            false
        );
        write_report(&path, &serde_json::json!({"ok":false,"dry_run":false})).unwrap();
        assert!(write_report(&stage.path, &serde_json::json!({})).is_err());
    }
}
