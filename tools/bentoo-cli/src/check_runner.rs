// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native execution core for the historical check/sweep catalog.
//! Commands are translated by an exact allowlist, never handed to a shell.
//! An unported command, provider, argument or environment variant is blocked.
//! Pass reuse is deliberately disabled until every native proof is migrated.
#[path = "check_runner/evidence.rs"]
mod evidence;
pub(crate) use evidence::current_recipe;
#[path = "check_runner/lifecycle.rs"]
pub mod lifecycle;
#[path = "check_runner/memory.rs"]
pub mod memory;
#[path = "check_runner/process.rs"]
mod process;
pub(crate) use process::Group as OwnedProcessGroup;
#[path = "check_runner/slots.rs"]
pub mod slots;
#[path = "check_runner/source_variants.rs"]
mod source_variants;
#[path = "check_runner/sweep.rs"]
pub mod sweep;
#[cfg(test)]
#[path = "check_runner/tests.rs"]
mod tests;
#[path = "check_runner/timezones.rs"]
mod timezones;

use crate::ci_catalog::{Catalog, Step};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    fs, io,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

/// Native Rust test execution uses the same bounded process-tree supervisor.
/// Its parent check already owns the slot; nested compilers must not reacquire
/// that lease and deadlock a one-slot run.
pub(crate) struct NativeChild {
    pub status: Status,
    pub code: Option<i32>,
    pub ms: u64,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}
pub(crate) fn test_source_seal(root: &Path) -> io::Result<String> {
    let git = std::env::var_os("BENTOO_GIT").map_or_else(|| PathBuf::from("git"), PathBuf::from);
    let source = evidence::snapshot(root, &git)?;
    digest(&source.files)
}
pub(crate) fn test_child(
    program: &Path,
    args: &[String],
    cwd: &Path,
    env: &BTreeMap<String, String>,
    log: &Path,
    timeout_ms: u64,
    cancel: &AtomicBool,
) -> io::Result<NativeChild> {
    let outcome = process::execute(program, args, cwd, env, log, timeout_ms, cancel)?;
    let bytes = crate::home_web_serve::read_verified_file(log, 32 << 20)?
        .ok_or_else(|| invalid("native test process log disappeared"))?;
    let delimiter = b"\n[native stderr]\n";
    let split = bytes
        .windows(delimiter.len())
        .position(|w| w == delimiter)
        .ok_or_else(|| invalid("native test process log lacks stream boundary"))?;
    Ok(NativeChild {
        status: outcome.status,
        code: outcome.code,
        ms: outcome.ms,
        stdout: bytes[..split].to_vec(),
        stderr: bytes[split + delimiter.len()..].to_vec(),
    })
}

pub(super) fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}
// Worker rigs capture console output instead of forwarding it to this process.
// Apply the same skip-report policy to that evidence before accepting a pass.
pub(crate) fn reports_skipped_checks(text: &str) -> bool {
    process::has_skip(text)
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Mode {
    Affected,
    Full,
    Release,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SelectionItem {
    pub step_id: String,
    pub why: String,
    pub always: bool,
    pub needs: Vec<String>,
}
#[derive(Clone)]
pub struct Options {
    pub mode: Mode,
    pub selected: Option<Vec<SelectionItem>>,
    pub dry_run: bool,
    pub jobs: usize,
    pub memory_mb: usize,
    pub timeout_ms: u64,
    pub deadline_ms: u64,
    pub elapsed_before_run_ms: u64,
    pub rerun_failed: bool,
    pub log_dir: Option<PathBuf>,
    pub git: PathBuf,
    pub executable: PathBuf,
    pub cancellation: Arc<AtomicBool>,
    pub estimates_ms: BTreeMap<String, u64>,
    pub memory_weights_mb: BTreeMap<String, usize>,
    pub scope: String,
    pub base: Option<String>,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            mode: Mode::Full,
            selected: None,
            dry_run: false,
            jobs: thread::available_parallelism()
                .map_or(1, usize::from)
                .min(4),
            memory_mb: 2048,
            timeout_ms: 45 * 60 * 1000,
            deadline_ms: u64::MAX,
            elapsed_before_run_ms: 0,
            rerun_failed: false,
            log_dir: None,
            git: std::env::var_os("BENTOO_GIT").map_or_else(|| PathBuf::from("git"), PathBuf::from),
            executable: std::env::current_exe().unwrap_or_default(),
            cancellation: Arc::new(AtomicBool::new(false)),
            estimates_ms: BTreeMap::new(),
            memory_weights_mb: BTreeMap::new(),
            scope: "all".into(),
            base: None,
        }
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Invocation {
    pub args: Vec<String>,
    pub kind: String,
    pub proof: String,
}
#[derive(Debug, Clone, Serialize)]
pub struct Item {
    pub step: Step,
    pub invocation: Option<Invocation>,
    pub needs: Vec<String>,
    pub blocked: Vec<String>,
    pub why: String,
    pub always: bool,
    pub sequential: bool,
    pub estimate_ms: u64,
    pub memory_mb: usize,
}
#[derive(Debug, Clone, Serialize)]
pub struct ExecutionPlan {
    pub format: u32,
    pub mode: Mode,
    pub scope: String,
    pub base: Option<String>,
    pub items: Vec<Item>,
    pub omitted: Vec<String>,
    pub diagnostics: Vec<String>,
    pub contract_proofs: BTreeMap<String, lifecycle::Proof>,
    pub planned_source: evidence::Snapshot,
    pub definition_sha256: String,
    pub execution_status: &'static str,
    pub cache_policy: &'static str,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Status {
    Passed,
    Failed,
    Blocked,
    NotHere,
    TimedOut,
    Cancelled,
    Deferred,
    Skipped,
    Planned,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResultEntry {
    pub id: String,
    pub job: String,
    pub name: String,
    pub signature: String,
    pub original_run: String,
    pub native: Option<Invocation>,
    pub status: Status,
    pub note: String,
    pub ms: u64,
    pub exit_code: Option<i32>,
    pub log: Option<String>,
    pub log_sha256: Option<String>,
    pub key: String,
    pub flaky: bool,
    pub rerun: Option<Box<ResultEntry>>,
    #[serde(default)]
    pub memory: memory::Usage,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderResult {
    pub name: String,
    pub status: Status,
    pub note: String,
    pub native: Option<Invocation>,
    pub ms: u64,
    pub exit_code: Option<i32>,
    pub log: Option<String>,
    pub log_sha256: Option<String>,
    #[serde(default)]
    pub memory: memory::Usage,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunReport {
    pub format: u32,
    pub mode: Mode,
    pub scope: String,
    pub base: Option<String>,
    pub commit: String,
    pub source_sha256: String,
    pub staged_source_sha256: String,
    pub staged_artifacts_sha256: String,
    pub generated_inputs: BTreeMap<String, String>,
    pub definition_sha256: String,
    pub executable_sha256: String,
    pub recipe_sha256: String,
    pub environment_sha256: String,
    pub started_unix_ms: u128,
    pub milliseconds: u64,
    pub dry_run: bool,
    pub ok: bool,
    pub complete: bool,
    pub release_eligible: bool,
    pub cache_policy: String,
    pub jobs: usize,
    pub memory_mb: usize,
    pub providers: Vec<ProviderResult>,
    pub results: Vec<ResultEntry>,
    pub omitted: Vec<String>,
    pub diagnostics: Vec<String>,
    pub logs: Option<String>,
}
impl RunReport {
    pub fn exit_code(&self) -> i32 {
        if self.ok {
            0
        } else {
            1
        }
    }
}
fn digest(value: &impl Serialize) -> io::Result<String> {
    Ok(format!(
        "{:x}",
        Sha256::digest(serde_json::to_vec(value).map_err(invalid)?)
    ))
}
fn here() -> &'static str {
    if cfg!(target_os = "windows") {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else {
        "linux"
    }
}
fn validate_options(options: &Options) -> io::Result<()> {
    memory::validate_weights(&options.memory_weights_mb)?;
    if options.jobs == 0
        || options.jobs > 64
        || options.memory_mb == 0
        || options.timeout_ms == 0
        || options.timeout_ms > 24 * 60 * 60 * 1000
    {
        return Err(invalid("invalid native runner jobs/memory/timeout budget"));
    }
    if options.scope != "all"
        && !options
            .scope
            .strip_prefix("release-")
            .is_some_and(|app| crate::runtime::APPS.contains(&app))
    {
        return Err(invalid("invalid native sweep scope"));
    }
    Ok(())
}
pub fn plan(root: &Path, catalog: &Catalog, options: &Options) -> io::Result<ExecutionPlan> {
    validate_options(options)?;
    let root = root.canonicalize()?;
    let planned_source = evidence::snapshot(&root, &options.git)?;
    let contracts = lifecycle::Contracts::load(&root, &planned_source)?;
    let mut contract_proofs = BTreeMap::new();
    let mut selected = BTreeMap::new();
    if let Some(values) = &options.selected {
        for selection in values {
            if selected
                .insert(selection.step_id.clone(), selection)
                .is_some()
            {
                return Err(invalid(format!(
                    "duplicate selection {}",
                    selection.step_id
                )));
            }
        }
    }
    let mut seen = BTreeSet::new();
    let mut omitted = vec![];
    let mut items = vec![];
    let mut diagnostics = catalog
        .diagnostics
        .iter()
        .map(|d| format!("{}: {} ({})", d.code, d.message, d.source))
        .collect::<Vec<_>>();
    for step in &catalog.steps {
        if step.setup.is_some() || step.uses.is_some() {
            continue;
        }
        if !step.legacy_catalog
            && gate_invocation(step)
                .or_else(|| {
                    words(&step.run)
                        .ok()
                        .and_then(|tokens| translate_tokens(step, &tokens))
                })
                .is_none_or(|i| {
                    !matches!(
                        i.kind.as_str(),
                        "native-regression-command"
                            | "native-cargo-test-contract"
                            | "native-cargo-gate-contract"
                    )
                })
        {
            continue;
        }
        let selection = selected.get(&step.id);
        if options.selected.is_some() && selection.is_none() {
            omitted.push(step.id.clone());
            continue;
        }
        if options.selected.is_none() && options.mode == Mode::Affected {
            return Err(invalid(
                "affected execution requires the planner's exact selected IDs",
            ));
        }
        seen.insert(step.id.clone());
        let (mut invocation, mut blocked) = translate(step, options.mode);
        if !cfg!(windows)
            && invocation.as_ref().is_some_and(|native| {
                native
                    .args
                    .first()
                    .is_some_and(|arg| matches!(arg.as_str(), "rust-tests" | "rust-gates"))
            })
        {
            // Each nested Unix supervisor creates another process group. An
            // outer SIGKILL cannot run the CLI's Drop or kill those groups.
            // Keep the selected operation visible, without claiming ownership
            // that the current Linux RSS observation intentionally cannot prove.
            blocked.push("Unix nested Cargo/test process groups are not yet owned by the outer native runner; native-check Rust tests are blocked on this platform".into());
        }
        let mut proof_ids = BTreeSet::new();
        if let Some(candidate) = words(&step.run)
            .ok()
            .and_then(|tokens| lifecycle::candidate(step, &tokens))
        {
            match contracts.admit(&candidate) {
                Ok(proof) => {
                    let key = digest(&proof)?;
                    proof_ids.insert(key.clone());
                    contract_proofs.insert(key, proof);
                }
                Err(notes) => blocked.extend(notes),
            }
        }
        if let Some(operations) = invocation
            .as_ref()
            .and_then(|i| lifecycle::native_operations(&i.args))
        {
            for operation in operations {
                match contracts.operation(&operation) {
                    Ok(proof) => {
                        let key = digest(&proof)?;
                        proof_ids.insert(key.clone());
                        contract_proofs.insert(key, proof);
                    }
                    Err(notes) => blocked.extend(notes),
                }
            }
        }
        let sequential = catalog
            .jobs
            .iter()
            .find(|j| j.key == step.job_key)
            .is_some_and(|j| j.sequential_reason.is_some());
        let mut needs = if let Some(selection) = selection {
            selection.needs.clone()
        } else {
            step.needs
                .iter()
                .chain(&step.job_providers)
                .cloned()
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect()
        };
        if invocation.as_ref().is_some_and(|i| {
            i.kind == "original-source-rig"
                || i.kind == "original-source-file-rig"
                || i.kind == "native-lifecycle-replacement"
                || i.kind == "native-regression-command"
                    && i.args.first().is_some_and(|s| {
                        matches!(
                            s.as_str(),
                            "test-scripts"
                                | "test-source-files"
                                | "schema"
                                | "typecheck"
                                | "build-checked"
                                | "home-web-build"
                        )
                    })
        }) && !needs.iter().any(|n| n == "native-tools")
        {
            needs.push("native-tools".into());
        }
        if invocation
            .as_ref()
            .is_some_and(|i| i.args.first().is_some_and(|a| a == "rust-tests"))
        {
            needs.push("rust-tests:cli".into());
            needs.push("native-tools".into());
            // SourceFS and code generators must see the reviewed committed
            // inputs before a host-specific WASM rebuild. Other contracts
            // conservatively retain the original CI job's built app inputs.
            if !matches!(
                invocation
                    .as_ref()
                    .and_then(|i| i.args.get(2))
                    .map(String::as_str),
                Some(
                    "source-files"
                        | "model-keys"
                        | "display-table"
                        | "site-host"
                        | "site-inventory"
                        | "workflow-commands"
                )
            ) {
                needs.extend(
                    crate::runtime::APPS
                        .iter()
                        .map(|app| format!("build:{app}")),
                );
            }
            needs.sort();
            needs.dedup();
        }
        if invocation
            .as_ref()
            .is_some_and(|i| i.args.first().is_some_and(|a| a == "rust-gates"))
        {
            needs.push("native-tools".into());
            needs.sort();
            needs.dedup();
        }
        for name in &needs {
            match contracts.provider(name) {
                Ok(Some(proof)) => {
                    let key = digest(&proof)?;
                    proof_ids.insert(key.clone());
                    contract_proofs.insert(key, proof);
                }
                Ok(None) => {}
                Err(notes) => blocked.extend(notes),
            }
            if provider_invocation(name).is_none() && name != "browser" {
                blocked.push(format!("provider {name} has no native equivalent"));
            }
        }
        if let Some(native) = invocation.as_mut() {
            if !proof_ids.is_empty() {
                native.proof.push_str(&format!(
                    "; source contracts: {}",
                    proof_ids.into_iter().collect::<Vec<_>>().join(",")
                ));
            }
        }
        let memory_mb = options
            .memory_weights_mb
            .get(&step.signature)
            .copied()
            .unwrap_or_else(|| (options.memory_mb / options.jobs).max(1));
        items.push(Item {
            step: step.clone(),
            invocation,
            needs,
            blocked,
            why: selection.map_or_else(|| step.tier.why.clone(), |s| s.why.clone()),
            always: selection.is_none_or(|s| s.always),
            sequential,
            estimate_ms: options
                .estimates_ms
                .get(&step.signature)
                .copied()
                .unwrap_or(2000),
            memory_mb,
        });
    }
    for id in selected.keys().filter(|id| !seen.contains(*id)) {
        diagnostics.push(format!(
            "selected ID {id} is not an executable historical command"
        ));
    }
    if items.is_empty() {
        diagnostics.push(
            "selection contains no executable historical commands; cannot attest a vacuous run"
                .into(),
        );
    }
    let definition_sha256 = digest(&(
        options.mode,
        &options.scope,
        &options.base,
        &items,
        &omitted,
        &diagnostics,
        &contract_proofs,
    ))?;
    Ok(ExecutionPlan {
        format: 1,
        mode: options.mode,
        scope: options.scope.clone(),
        base: options.base.clone(),
        items,
        omitted,
        diagnostics,
        contract_proofs,
        planned_source,
        definition_sha256,
        execution_status: "not-run-plan-only",
        cache_policy: "no-pass-reuse",
    })
}

// Shell syntax is admitted only to recognize a single original process. It is
// never evaluated; substitutions, redirects, pipelines, loops and compounds fail.
fn words(source: &str) -> io::Result<Vec<String>> {
    let mut out = vec![];
    let mut word = String::new();
    let mut quote = None;
    let normalized = source.replace("\r\n", "\n");
    for c in normalized.trim_matches([' ', '\t', '\n']).chars() {
        if let Some(q) = quote {
            if c == q {
                quote = None;
            } else if c == '\\' || c == '`' || c == '$' {
                return Err(invalid(
                    "shell substitution/escaping is not an admitted native command",
                ));
            } else {
                word.push(c);
            }
            continue;
        }
        match c {
            '\'' | '"' => quote = Some(c),
            ';' | '&' | '|' | '>' | '<' | '`' | '$' | '\\' | '\n' | '\r' | '(' | ')' | '{'
            | '}' => {
                return Err(invalid(
                    "compound or dynamic shell text has no native translation",
                ))
            }
            ' ' | '\t' => {
                if !word.is_empty() {
                    out.push(std::mem::take(&mut word));
                }
            }
            _ => word.push(c),
        }
    }
    if quote.is_some() {
        return Err(invalid("unterminated command quote"));
    }
    if !word.is_empty() {
        out.push(word);
    }
    Ok(out)
}
fn normalized(wd: &str, path: &str) -> io::Result<String> {
    if path.contains(['\\', '\0', ':']) || path.starts_with('/') {
        return Err(invalid("non-repository command path"));
    }
    let mut parts = vec![];
    for p in wd.split('/').chain(path.split('/')) {
        match p {
            "" | "." => {}
            ".." => {
                if parts.pop().is_none() {
                    return Err(invalid("command escapes the repository"));
                }
            }
            _ => parts.push(p),
        }
    }
    Ok(parts.join("/"))
}
fn translate(step: &Step, mode: Mode) -> (Option<Invocation>, Vec<String>) {
    let mut blocked = vec![];
    if step.shell.as_deref().is_some_and(|s| {
        !matches!(
            s,
            "bash"
                | "bash -e {0}"
                | "bash --noprofile --norc -e -o pipefail {0}"
                | "bento-step {0}"
        )
    }) {
        blocked.push("the original shell wrapper has no audited native execution contract".into());
    }
    if step.condition.is_some() || step.origin.iter().any(|o| o.condition.is_some()) {
        blocked.push("conditional execution is not evaluated by this native phase".into());
    }
    if step.platform != here() {
        blocked.push(format!(
            "step requires a {} runner; this is {}",
            step.platform,
            here()
        ));
    }
    let mut environment = step.env.clone();
    if mode != Mode::Affected {
        for (key, value) in &step.tier.sweep_env {
            environment.insert(key.clone(), Value::String(value.clone()));
        }
    }
    for (key, value) in &environment {
        let operational = matches!(
            (key.as_str(), value.as_str()),
            ("CARGO_BUILD_JOBS", Some("1"))
                | ("CARGO_PROFILE_DEV_DEBUG", Some("0"))
                | ("CARGO_PROFILE_TEST_DEBUG", Some("0"))
        );
        if !operational && (key != "TZ" || value != "UTC") {
            blocked.push(format!(
                "environment variant {key} is not implemented by the admitted native operation"
            ));
        }
    }
    let invocation = if let Some(gate) = gate_invocation(step) {
        Some(gate)
    } else if let Some(matrix) = timezones::translate(step) {
        Some(matrix)
    } else if let Some(variant) = source_variants::translate(step) {
        Some(variant)
    } else {
        let tokens = match words(&step.run) {
            Ok(tokens) => tokens,
            Err(e) => {
                blocked.push(e.to_string());
                return (None, blocked);
            }
        };
        translate_tokens(step, &tokens)
    };
    if invocation.is_none() {
        blocked.push("the complete command/arguments have no audited native mapping".into());
    }
    (invocation, blocked)
}
pub(crate) fn native_regression_command(args: &[&str]) -> Option<&'static str> {
    if crate::native_tests::native_args(args) {
        return Some(if args.first() == Some(&"rust-gates") {
            "rust-gates"
        } else {
            "rust-tests"
        });
    }
    if crate::script_tests::native_invocation(args) {
        return Some("test-scripts");
    }
    if args.first() == Some(&"test-source-files")
        && crate::source_file_tests::native_invocation(&args[1..])
    {
        return Some("test-source-files");
    }
    match args {
        ["test-runtime", "--all"] => Some("test-runtime"),
        ["ci-catalog", "--check"] => Some("ci-catalog"),
        ["schema", "--check"] => Some("schema"),
        ["model-keys", "--check"] => Some("model-keys"),
        ["typecheck", "--all"] => Some("typecheck"),
        ["typecheck", "--app", app] if crate::runtime::APPS.contains(app) => Some("typecheck"),
        ["typecheck", "--project", "kernel" | "convert"] => Some("typecheck"),
        ["i18n", "--all", "--check"] => Some("i18n"),
        ["i18n", "--app", app, "--check"] if crate::runtime::APPS.contains(app) => Some("i18n"),
        ["build-checked", "--all"] => Some("build-checked"),
        ["build-checked", "--app", app] if crate::runtime::APPS.contains(app) => {
            Some("build-checked")
        }
        ["shell-gate", "--all"] => Some("shell-gate"),
        ["home-web-build", "--dev", "--library-origin", "http://127.0.0.1:5310", "--frame-origin", "http://localhost:5311", "--check"] => {
            Some("home-web-build")
        }
        _ => None,
    }
}
fn gate_invocation(step: &Step) -> Option<Invocation> {
    if step.wd != "." {
        return None;
    }
    let suite = crate::native_tests::gate_recipe(&step.run)?;
    Some(Invocation{args:vec!["rust-gates".into(),"--suite".into(),suite.into(),"--json".into()],kind:"native-cargo-gate-contract".into(),proof:"complete finite Cargo gate sequence; sealed physical formatter/linter/rustdoc; all workspace unit and doc-test phases required".into()})
}
fn translate_tokens(step: &Step, tokens: &[String]) -> Option<Invocation> {
    if tokens.first().is_some_and(|s| s == "cargo") && step.wd == "." {
        let args = tokens[1..].iter().map(String::as_str).collect::<Vec<_>>();
        if let Some(id) = crate::native_tests::cargo_contract(&args) {
            return Some(Invocation{args:vec!["rust-tests".into(),"--suite".into(),id.into(),"--json".into()],kind:"native-cargo-test-contract".into(),proof:"exact whole Cargo argv; fresh source/tool/config-bound artifact JSON; complete libtest inventories and per-test result accounting".into()});
        }
        return None;
    }
    if let Some(candidate) = lifecycle::candidate(step, tokens) {
        return Some(candidate.invocation);
    }
    if tokens.first().is_some_and(|s| {
        s == "tools/bentoo-cli/target/release/bentoo"
            || s == "tools/bentoo-cli/target/release/bentoo.exe"
    }) && step.wd == "."
    {
        let args = tokens[1..].iter().map(String::as_str).collect::<Vec<_>>();
        if native_regression_command(&args).is_some() {
            return Some(Invocation {
                args: tokens[1..].to_vec(),
                kind: "native-regression-command".into(),
                proof: "exact native CI command; all source/arguments/environment remain bound"
                    .into(),
            });
        }
        return None;
    }
    if tokens.len() == 3
        && tokens[0] == "node"
        && normalized(&step.wd, &tokens[1]).ok().as_deref() == Some("scripts/shell-gate.mjs")
    {
        let target = normalized(&step.wd, &tokens[2]).ok()?;
        let supported = crate::runtime::APPS.iter().any(|app| {
            let legacy = format!(
                "{app}/dist-single/Bento_{}.bento.html",
                app[..1].to_uppercase() + &app[1..]
            );
            target == legacy || target == format!("{app}/dist-single/bentoo_{app}.bento.html")
        });
        if !supported {
            return None;
        }
        return Some(Invocation {args:vec!["shell-gate".into(),tokens[2].clone()],kind:"native-regression-equivalent".into(),proof:"complete original shell gate contract, hostile probes and mutable save guards; pinned authorities checked at execution".into()});
    }
    if tokens.len() == 3
        && tokens[0] == "node"
        && tokens[2] == "--check"
        && normalized(&step.wd, &tokens[1]).ok().as_deref() == Some("scripts/build-schema.mjs")
    {
        return Some(Invocation {
            args: vec!["schema".into(), "--check".into()],
            kind: "native-regression-equivalent".into(),
            proof: "authoritative buildSchema body, current schema check, frozen snapshot controls"
                .into(),
        });
    }
    if tokens.len() == 3
        && tokens[0] == "node"
        && tokens[2] == "--check"
        && normalized(&step.wd, &tokens[1]).ok().as_deref() == Some("scripts/build-modelkeys.mjs")
    {
        return Some(Invocation {
            args: vec!["model-keys".into(), "--check".into()],
            kind: "native-regression-equivalent".into(),
            proof: "fixed complete original generator recipe; native Rust SWC TypeScript AST; exact generated bytes; real locked TypeScript parser differential".into(),
        });
    }
    if tokens.len() != 2 || tokens[0] != "node" {
        return None;
    }
    let path = normalized(&step.wd, &tokens[1]).ok()?;
    if crate::script_tests::available_sources().contains(&path) {
        let name = path.strip_prefix("scripts/test-")?.strip_suffix(".ts")?;
        return Some(Invocation {
            args: vec!["test-scripts".into(), "--test".into(), name.into()],
            kind: "original-source-rig".into(),
            proof: format!("original assertion body: {path}"),
        });
    }
    if crate::source_file_tests::available_sources().contains(&path) {
        let (name, _) = path.strip_prefix("scripts/test-")?.rsplit_once('.')?;
        return Some(Invocation {
            args: vec!["test-source-files".into(), "--test".into(), name.into()],
            kind: "original-source-file-rig".into(),
            proof: format!("fixed complete original source, module-specific URLs and authenticated actual read set: {path}"),
        });
    }
    let args = match path.as_str() {
        "scripts/test-ci-registered.ts" => vec!["ci-catalog", "--check"],
        "scripts/test-runtime-isolation.mjs" => vec!["test-runtime", "--all"],
        _ => return None,
    };
    Some(Invocation {
        args: args.into_iter().map(str::to_string).collect(),
        kind: "native-regression-equivalent".into(),
        proof: path,
    })
}
fn provider_invocation(name: &str) -> Option<Invocation> {
    if name == "rust-tests:cli" {
        // A mixed Unix plan must not start an unowned nested compiler group.
        if !cfg!(windows) {
            return None;
        }
        return Some(Invocation{args:vec!["rust-tests".into(),"--prepare".into(),"--json".into()],kind:"native-rust-test-provider".into(),proof:"fresh Cargo target workspace, complete source and configuration seal, compiler artifact hashes; no cache glob or pass reuse".into()});
    }
    if name == "native-tools" {
        return Some(Invocation {
            args: vec!["tools".into()],
            kind: "native-provider".into(),
            proof: "locked native Go frontend tools and browser dependency sources".into(),
        });
    }
    let (kind, app) = name.split_once(':')?;
    if !crate::runtime::APPS.contains(&app) {
        return None;
    }
    let args = match kind {
        "install" => vec!["tools".into()],
        "build" => vec!["build-checked".into(), "--app".into(), app.into()],
        _ => return None,
    };
    Some(Invocation {
        args,
        kind: "native-provider".into(),
        proof: format!("native source/tool provider for {name}"),
    })
}

pub fn run(root: &Path, plan: &ExecutionPlan, options: &Options) -> io::Result<RunReport> {
    validate_options(options)?;
    if plan.mode != options.mode || plan.scope != options.scope || plan.base != options.base {
        return Err(invalid(
            "runner mode/scope/base differ from the execution plan",
        ));
    }
    let root = root.canonicalize()?;
    let clock = Instant::now();
    let started_unix_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(invalid)?
        .as_millis();
    let current = evidence::snapshot(&root, &options.git)?;
    if current != plan.planned_source {
        return Err(invalid(
            "source changed between native planning and execution",
        ));
    }
    if digest(&(
        plan.mode,
        &plan.scope,
        &plan.base,
        &plan.items,
        &plan.omitted,
        &plan.diagnostics,
        &plan.contract_proofs,
    ))? != plan.definition_sha256
    {
        return Err(invalid("execution plan was modified after translation"));
    }
    let environment_sha256 = evidence::environment()?;
    let mut report = RunReport {
        format: 1,
        mode: plan.mode,
        scope: plan.scope.clone(),
        base: plan.base.clone(),
        commit: current.commit.clone(),
        source_sha256: current.sha256.clone(),
        staged_source_sha256: String::new(),
        staged_artifacts_sha256: String::new(),
        generated_inputs: BTreeMap::new(),
        definition_sha256: plan.definition_sha256.clone(),
        executable_sha256: String::new(),
        recipe_sha256: String::new(),
        environment_sha256,
        started_unix_ms,
        milliseconds: 0,
        dry_run: options.dry_run,
        ok: false,
        complete: false,
        release_eligible: false,
        cache_policy: "no-pass-reuse".into(),
        jobs: options.jobs,
        memory_mb: options.memory_mb,
        providers: vec![],
        results: vec![],
        omitted: plan.omitted.clone(),
        diagnostics: plan.diagnostics.clone(),
        logs: None,
    };
    if options.dry_run {
        report.results = plan
            .items
            .iter()
            .map(|item| {
                entry(
                    item,
                    if item.step.platform != here() {
                        Status::NotHere
                    } else if item.blocked.is_empty() {
                        Status::Planned
                    } else {
                        Status::Blocked
                    },
                    item.blocked.join("; "),
                )
            })
            .collect();
        report.milliseconds = clock.elapsed().as_millis() as u64;
        return Ok(report);
    }
    let executable = options.executable.canonicalize()?;
    if executable != std::env::current_exe()?.canonicalize()? {
        return Err(invalid(
            "native runner executable must be the current compiled CLI",
        ));
    }
    report.recipe_sha256 = evidence::current_recipe(&root)?;
    report.executable_sha256 = evidence::hash_file(&executable)?;
    let logs = evidence::log_dir(&root, options.log_dir.as_deref())?;
    report.logs = Some(logs.display().to_string());
    if plan.items.iter().all(|item| !item.blocked.is_empty()) {
        report.results = plan
            .items
            .iter()
            .map(|item| {
                entry(
                    item,
                    if item.step.platform != here() {
                        Status::NotHere
                    } else {
                        Status::Blocked
                    },
                    item.blocked.join("; "),
                )
            })
            .collect();
        report.milliseconds = clock.elapsed().as_millis() as u64;
        evidence::write_json(&logs.join("run.json"), &report)?;
        return Ok(report);
    }
    // A run owns its capacity; independent native-check invocations do not
    // silently acquire a different global --jobs policy. Dry/all-blocked paths
    // returned before allocating any slot context.
    let slot_pool = slots::Pool::create_owned(&logs, options.jobs)?;
    let stage = evidence::Stage::create(&root, &current, &options.git)?;
    let execution_root = &stage.root;
    report.staged_artifacts_sha256 = digest(&stage.copied_artifacts)?;
    let mut provider_results = BTreeMap::new();
    let needed = plan
        .items
        .iter()
        .filter(|i| i.blocked.is_empty())
        .flat_map(|i| i.needs.iter())
        .cloned()
        .collect::<BTreeSet<_>>();
    for name in needed {
        let result = if options.cancellation.load(Ordering::Acquire) {
            ProviderResult {
                name: name.clone(),
                status: Status::Cancelled,
                note: "run cancelled before provider".into(),
                native: None,
                ms: 0,
                exit_code: None,
                log: None,
                log_sha256: None,
                memory: memory::Usage::default(),
            }
        } else if name == "browser" {
            match evidence::browser() {
                Ok(path) => ProviderResult {
                    name: name.clone(),
                    status: Status::Passed,
                    note: format!("native Chrome available: {}", path.display()),
                    native: None,
                    ms: 0,
                    exit_code: None,
                    log: None,
                    log_sha256: Some(evidence::hash_file(&path)?),
                    memory: memory::Usage::default(),
                },
                Err(e) => ProviderResult {
                    name: name.clone(),
                    status: Status::Blocked,
                    note: e.to_string(),
                    native: None,
                    ms: 0,
                    exit_code: None,
                    log: None,
                    log_sha256: None,
                    memory: memory::Usage::default(),
                },
            }
        } else if let Some(invocation) = provider_invocation(&name) {
            let log = logs.join(format!("provider-{}.log", stamp(&name)));
            let mut args = invocation.args.clone();
            args.extend(["--root".into(), execution_root.display().to_string()]);
            let outcome = process::execute_leased(
                &executable,
                &args,
                execution_root,
                &BTreeMap::new(),
                &log,
                options.timeout_ms,
                &options.cancellation,
                &slot_pool,
                if name == "rust-tests:cli" {
                    slots::Kind::Exclusive
                } else {
                    slots::Kind::Shared
                },
                None,
            )?;
            ProviderResult {
                name: name.clone(),
                status: outcome.status,
                note: outcome.note,
                native: Some(invocation),
                ms: outcome.ms,
                exit_code: outcome.code,
                log: Some(log.display().to_string()),
                log_sha256: Some(evidence::hash_file(&log)?),
                memory: outcome.memory,
            }
        } else {
            ProviderResult {
                name: name.clone(),
                status: Status::Blocked,
                note: "provider has no native implementation".into(),
                native: None,
                ms: 0,
                exit_code: None,
                log: None,
                log_sha256: None,
                memory: memory::Usage::default(),
            }
        };
        provider_results.insert(name, result);
    }
    report.providers = provider_results.values().cloned().collect();
    let staged_source = evidence::snapshot(execution_root, &options.git)?;
    report.generated_inputs = evidence::generated_delta(&current, &staged_source)?;
    report.staged_source_sha256 = staged_source.sha256.clone();
    let staged_artifacts = evidence::artifacts(execution_root)?;
    report.staged_artifacts_sha256 = digest(&staged_artifacts)?;
    let results = Arc::new(Mutex::new(Vec::new()));
    let (ordinary, alone) = lanes(&plan.items, options.mode);
    let queue = Arc::new(Mutex::new(VecDeque::from(ordinary)));
    let memory = Arc::new(Mutex::new(0usize));
    thread::scope(|scope| {
        for _ in 0..options.jobs {
            let queue = queue.clone();
            let results = results.clone();
            let memory = memory.clone();
            let slot_pool = &slot_pool;
            let providers = &provider_results;
            let logs = &logs;
            let current = &staged_source;
            let report = &report;
            let executable = &executable;
            let root = execution_root;
            scope.spawn(move || loop {
                let group = match queue.lock() {
                    Ok(mut q) => q.pop_front(),
                    Err(_) => return,
                };
                let Some(group) = group else {
                    return;
                };
                for item in group {
                    let outcome = run_item(
                        root,
                        executable,
                        item,
                        options,
                        clock,
                        logs,
                        providers,
                        current,
                        &report.executable_sha256,
                        &report.recipe_sha256,
                        &report.environment_sha256,
                        &report.staged_artifacts_sha256,
                        &memory,
                        slot_pool,
                        false,
                    );
                    if let Ok(mut values) = results.lock() {
                        values.push((item.step.id.clone(), outcome));
                    } else {
                        return;
                    }
                }
            });
        }
    });
    for group in alone {
        for item in group {
            let outcome = run_item(
                execution_root,
                &executable,
                item,
                options,
                clock,
                &logs,
                &provider_results,
                &staged_source,
                &report.executable_sha256,
                &report.recipe_sha256,
                &report.environment_sha256,
                &report.staged_artifacts_sha256,
                &memory,
                &slot_pool,
                false,
            );
            results
                .lock()
                .map_err(invalid)?
                .push((item.step.id.clone(), outcome));
        }
    }
    let mut outcomes = results.lock().map_err(invalid)?;
    let mut by_id = BTreeMap::new();
    for (id, value) in outcomes.drain(..) {
        by_id.insert(id, value);
    }
    for item in &plan.items {
        let outcome = by_id
            .remove(&item.step.id)
            .ok_or_else(|| invalid("scheduler lost a selected command"))?;
        let mut outcome = outcome?;
        if options.rerun_failed && matches!(outcome.status, Status::Failed | Status::TimedOut) {
            let again = run_item(
                execution_root,
                &executable,
                item,
                options,
                clock,
                &logs,
                &provider_results,
                &staged_source,
                &report.executable_sha256,
                &report.recipe_sha256,
                &report.environment_sha256,
                &report.staged_artifacts_sha256,
                &memory,
                &slot_pool,
                true,
            )?;
            outcome.flaky = again.status == Status::Passed;
            outcome.rerun = Some(Box::new(again));
            if outcome.flaky {
                outcome.note =
                    "flaky: failed initially and passed alone; the run remains failed".into();
            }
        }
        report.results.push(outcome);
    }
    if evidence::snapshot(&root, &options.git)? != current {
        report
            .diagnostics
            .push("source changed during native command execution".into());
    }
    if evidence::snapshot(execution_root, &options.git)? != staged_source {
        report
            .diagnostics
            .push("sealed native source changed during command execution".into());
    }
    if evidence::artifacts(execution_root)? != staged_artifacts {
        report
            .diagnostics
            .push("native artifact/cache inputs changed during command execution".into());
    }
    if evidence::environment()? != report.environment_sha256
        || evidence::hash_file(&executable)? != report.executable_sha256
        || evidence::current_recipe(&root)? != report.recipe_sha256
    {
        report
            .diagnostics
            .push("tool or environment changed during native command execution".into());
    }
    report.complete = !report.results.is_empty()
        && report.diagnostics.is_empty()
        && report.results.iter().all(|r| r.status == Status::Passed)
        && report.providers.iter().all(|r| r.status == Status::Passed);
    report.ok = report.complete;
    // A selected subset does not establish the retained complete sweep contract.
    // Publication remains gated until all historical execution/sweep mechanisms
    // (including mutant scope and measured machine-wide budgets) are migrated.
    report.release_eligible = false;
    report.milliseconds = clock.elapsed().as_millis() as u64;
    evidence::write_json(&logs.join("run.json"), &report)?;
    Ok(report)
}
fn groups(items: &[Item], mode: Mode) -> Vec<Vec<&Item>> {
    if mode == Mode::Affected {
        return items.iter().map(|i| vec![i]).collect();
    }
    let mut out: Vec<Vec<&Item>> = vec![];
    let mut index: BTreeMap<&str, usize> = BTreeMap::new();
    for item in items {
        if mode == Mode::Full || item.sequential {
            if let Some(at) = index.get(item.step.job_key.as_str()) {
                out[*at].push(item);
            } else {
                index.insert(&item.step.job_key, out.len());
                out.push(vec![item]);
            }
        } else {
            out.push(vec![item]);
        }
    }
    if mode == Mode::Release {
        out.sort_by_key(|group| {
            std::cmp::Reverse(group.iter().map(|i| i.estimate_ms).sum::<u64>())
        });
    }
    out
}
fn lanes(items: &[Item], mode: Mode) -> (Vec<Vec<&Item>>, Vec<Vec<&Item>>) {
    let mut ordinary = vec![];
    let mut alone = vec![];
    for group in groups(items, mode) {
        if mode == Mode::Full {
            let normal = group
                .into_iter()
                .filter(|i| !i.step.tier.alone)
                .collect::<Vec<_>>();
            if !normal.is_empty() {
                ordinary.push(normal);
            }
        } else if mode == Mode::Release && group.iter().any(|i| i.step.tier.alone) {
            alone.push(group);
        } else {
            ordinary.push(group);
        }
    }
    if mode == Mode::Full {
        alone = items
            .iter()
            .filter(|i| i.step.tier.alone)
            .map(|i| vec![i])
            .collect();
    }
    (ordinary, alone)
}
fn stamp(value: &str) -> String {
    value
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') {
                c
            } else {
                '_'
            }
        })
        .take(100)
        .collect::<String>()
        + &format!("-{:x}", Sha256::digest(value.as_bytes()))[..9]
}
fn entry(item: &Item, status: Status, note: String) -> ResultEntry {
    ResultEntry {
        id: item.step.id.clone(),
        job: item.step.job_key.clone(),
        name: item.step.name.clone(),
        signature: item.step.signature.clone(),
        original_run: item.step.run.clone(),
        native: item.invocation.clone(),
        status,
        note,
        ms: 0,
        exit_code: None,
        log: None,
        log_sha256: None,
        key: String::new(),
        flaky: false,
        rerun: None,
        memory: memory::Usage::default(),
    }
}
struct Reservation {
    amount: usize,
    total: Arc<Mutex<usize>>,
}
fn reserve_memory(
    memory: &Arc<Mutex<usize>>,
    amount: usize,
    budget: usize,
) -> io::Result<Option<Reservation>> {
    if amount == 0 || budget == 0 {
        return Err(invalid("invalid native memory reservation"));
    }
    let mut total = memory.lock().map_err(invalid)?;
    // Like the legacy ledger, a measured job larger than the budget may
    // run alone. This is a scheduling reservation, not an OS memory limit.
    if *total == 0 || total.checked_add(amount).is_some_and(|sum| sum <= budget) {
        *total = total
            .checked_add(amount)
            .ok_or_else(|| invalid("native memory reservation overflow"))?;
        Ok(Some(Reservation {
            amount,
            total: memory.clone(),
        }))
    } else {
        Ok(None)
    }
}
impl Drop for Reservation {
    fn drop(&mut self) {
        if let Ok(mut total) = self.total.lock() {
            *total = total.saturating_sub(self.amount);
        }
    }
}
#[allow(clippy::too_many_arguments)]
fn run_item(
    root: &Path,
    executable: &Path,
    item: &Item,
    options: &Options,
    clock: Instant,
    logs: &Path,
    providers: &BTreeMap<String, ProviderResult>,
    source: &evidence::Snapshot,
    exe_hash: &str,
    recipe_hash: &str,
    env_hash: &str,
    artifacts_hash: &str,
    memory: &Arc<Mutex<usize>>,
    slot_pool: &slots::Pool,
    rerun: bool,
) -> io::Result<ResultEntry> {
    let note = item.blocked.join("; ");
    if !item.blocked.is_empty() {
        return Ok(entry(
            item,
            if item.step.platform != here() {
                Status::NotHere
            } else {
                Status::Blocked
            },
            note,
        ));
    }
    if let Some(name) = item.needs.iter().find(|name| {
        providers
            .get(*name)
            .is_none_or(|p| p.status != Status::Passed)
    }) {
        return Ok(entry(
            item,
            Status::Blocked,
            format!("required native provider {name} did not pass"),
        ));
    }
    if options.cancellation.load(Ordering::Acquire) {
        return Ok(entry(
            item,
            Status::Cancelled,
            "run cancelled before step".into(),
        ));
    }
    if !item.always
        && clock
            .elapsed()
            .as_millis()
            .saturating_add(options.elapsed_before_run_ms as u128)
            > options.deadline_ms as u128
    {
        return Ok(entry(
            item,
            Status::Deferred,
            "not started: past affected-run deadline".into(),
        ));
    }
    let _reservation = loop {
        if let Some(reservation) = reserve_memory(memory, item.memory_mb, options.memory_mb)? {
            break reservation;
        }
        if options.cancellation.load(Ordering::Acquire) {
            return Ok(entry(
                item,
                Status::Cancelled,
                "cancelled while waiting for native memory reservation".into(),
            ));
        }
        thread::sleep(Duration::from_millis(10));
    };
    if !item.always
        && clock
            .elapsed()
            .as_millis()
            .saturating_add(options.elapsed_before_run_ms as u128)
            > options.deadline_ms as u128
    {
        return Ok(entry(
            item,
            Status::Deferred,
            "not started: affected deadline expired while waiting for a slot".into(),
        ));
    }
    let invocation = item
        .invocation
        .as_ref()
        .ok_or_else(|| invalid("admitted native step lost its invocation"))?;
    let mut environment = BTreeMap::new();
    for (key, value) in &item.step.env {
        environment.insert(
            key.clone(),
            value
                .as_str()
                .ok_or_else(|| invalid("non-string native environment"))?
                .into(),
        );
    }
    if options.mode != Mode::Affected {
        environment.extend(item.step.tier.sweep_env.clone());
    }
    let temporary = evidence::Temp::new()?;
    environment.insert("GITHUB_WORKSPACE".into(), root.display().to_string());
    environment.insert("RUNNER_TEMP".into(), temporary.path.display().to_string());
    let cwd = evidence::safe_dir(root, &item.step.wd)?;
    let mut args = invocation.args.clone();
    args.extend(["--root".into(), root.display().to_string()]);
    let key = digest(
        &json!({"v":1,"source":source,"artifacts":artifacts_hash,"run":item.step.run,"signature":item.step.signature,"definition":item.step.raw,"env":item.step.env,"sweep_env":if options.mode==Mode::Affected{BTreeMap::new()}else{item.step.tier.sweep_env.clone()},"native":invocation,"cwd":item.step.wd,"needs":item.needs,"mode":options.mode,"scope":options.scope,"base":options.base,"exe":exe_hash,"recipe":recipe_hash,"ambient_env":env_hash}),
    )?;
    let log = logs.join(format!(
        "{}{}.log",
        stamp(&item.step.id),
        if rerun { "-rerun-alone" } else { "" }
    ));
    let kind = if rerun
        || invocation.args.first().is_some_and(|a| a == "rust-gates")
        || item.memory_mb > options.memory_mb
        || options.mode != Mode::Affected && item.step.tier.alone
    {
        slots::Kind::Exclusive
    } else {
        slots::Kind::Shared
    };
    let deadline = if item.always || options.deadline_ms == u64::MAX {
        None
    } else {
        clock.checked_add(Duration::from_millis(
            options
                .deadline_ms
                .saturating_sub(options.elapsed_before_run_ms),
        ))
    };
    let outcome = process::execute_leased(
        executable,
        &args,
        &cwd,
        &environment,
        &log,
        options.timeout_ms,
        &options.cancellation,
        slot_pool,
        kind,
        deadline,
    )?;
    let mut result = entry(item, outcome.status, outcome.note);
    result.ms = outcome.ms;
    result.exit_code = outcome.code;
    result.memory = outcome.memory;
    result.log = Some(log.display().to_string());
    result.log_sha256 = Some(evidence::hash_file(&log)?);
    result.key = key;
    Ok(result)
}
