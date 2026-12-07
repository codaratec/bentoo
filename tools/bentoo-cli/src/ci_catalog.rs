// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native CI inventory and registration contract. Parsing/registration is not
//! test execution: every command starts explicitly blocked and not run.
#[path = "ci_catalog/scripts.rs"]
mod scripts;
#[cfg(test)]
#[path = "ci_catalog/tests.rs"]
mod tests;
#[path = "ci_catalog/tier.rs"]
pub mod tier;
#[path = "ci_catalog/yaml.rs"]
mod yaml;

use serde::Serialize;
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{self, Read},
    path::{Component, Path},
};
use tier::{Tier, TierDecision, TierPolicy};

const MAIN: &str = ".github/workflows/ci.yml";
const MAX_YAML: usize = 2 << 20;
#[derive(Debug, Clone, Serialize)]
pub struct CiFile {
    pub path: String,
    pub kind: String,
    pub text: String,
    pub document: Value,
}
#[derive(Debug, Clone, Serialize)]
pub struct Diagnostic {
    pub code: String,
    pub source: String,
    pub message: String,
}
#[derive(Debug, Clone, Serialize)]
pub struct ScriptReference {
    pub path: String,
    pub kind: String,
}
#[derive(Debug, Clone, Serialize)]
pub struct Origin {
    pub file: String,
    pub step: usize,
    pub uses: Option<String>,
    pub condition: Option<String>,
}
#[derive(Debug, Clone, Serialize)]
pub struct BlockedExecution {
    pub state: &'static str,
    pub reasons: Vec<String>,
}
#[derive(Debug, Clone, Serialize)]
pub struct Step {
    /// Globally unique. legacy_id/job preserve original tier matching names.
    pub id: String,
    pub legacy_id: String,
    pub file: String,
    pub job_key: String,
    pub job: String,
    pub name: String,
    pub run: String,
    pub env: Map<String, Value>,
    pub wd: String,
    pub shell: Option<String>,
    pub uses: Option<String>,
    pub with: Value,
    pub condition: Option<String>,
    pub origin: Vec<Origin>,
    pub raw: Value,
    pub platform: String,
    pub legacy_catalog: bool,
    /// Some([]) is setup; None is a test/command. Do not collapse this distinction.
    pub setup: Option<Vec<String>>,
    pub scripts: Vec<String>,
    pub references: Vec<ScriptReference>,
    pub needs: Vec<String>,
    pub job_providers: Vec<String>,
    pub signature: String,
    pub tier: TierDecision,
    pub execution: BlockedExecution,
}
#[derive(Debug, Clone, Serialize)]
pub struct Job {
    pub key: String,
    pub id: String,
    pub source_id: String,
    pub file: String,
    pub raw: Value,
    pub matrix: Map<String, Value>,
    pub runs_on: Value,
    pub platform: String,
    pub needs: Vec<String>,
    pub condition: Option<String>,
    pub env: Map<String, Value>,
    pub defaults: Value,
    pub providers: Vec<String>,
    pub steps: Vec<usize>,
    pub sequential_reason: Option<String>,
    pub legacy_catalog: bool,
}
#[derive(Debug, Clone, Serialize)]
pub struct Catalog {
    pub files: Vec<CiFile>,
    pub jobs: Vec<Job>,
    pub steps: Vec<Step>,
    pub used_actions: Vec<String>,
    pub unused_actions: Vec<String>,
    pub missing_actions: Vec<String>,
    pub diagnostics: Vec<Diagnostic>,
    pub tier_policy: TierPolicy,
}
#[derive(Debug, Clone, Serialize)]
pub struct RigRegistration {
    pub path: String,
    pub tier: Option<Tier>,
    pub variants: Vec<String>,
    pub tiers: Vec<Tier>,
}
#[derive(Debug, Clone, Serialize)]
pub struct ShardGroup {
    pub script: String,
    pub total: usize,
    pub shards: Vec<usize>,
    pub complete: bool,
}
#[derive(Debug, Clone, Serialize)]
pub struct RegistrationReport {
    pub catalog: Catalog,
    pub checks: usize,
    pub failures: Vec<Diagnostic>,
    pub rigs: Vec<RigRegistration>,
    pub shards: Vec<ShardGroup>,
    pub rig_tiers: BTreeMap<String, usize>,
    pub step_tiers: BTreeMap<String, usize>,
    /// Honest boundary for JSON consumers: no script was executed by this check.
    pub execution_status: &'static str,
}
impl RegistrationReport {
    pub fn passed(&self) -> bool {
        self.failures.is_empty()
    }
}

pub(super) fn invalid(message: impl ToString) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.to_string())
}
pub(super) fn normalize(wd: &str, path: &str) -> io::Result<String> {
    if path.contains('\\') || path.contains('\0') || path.starts_with('/') || path.contains(':') {
        return Err(invalid(format!("unsafe repository path {path:?}")));
    }
    let mut parts = vec![];
    for p in wd.split('/').chain(path.split('/')) {
        match p {
            "" | "." => {}
            ".." => {
                if parts.pop().is_none() {
                    return Err(invalid(format!(
                        "repository path escapes root: {wd}/{path}"
                    )));
                }
            }
            _ => parts.push(p),
        }
    }
    Ok(if parts.is_empty() {
        ".".into()
    } else {
        parts.join("/")
    })
}
fn regular(root: &Path, path: &str) -> io::Result<std::path::PathBuf> {
    let path = normalize(".", path)?;
    let mut p = root.to_path_buf();
    for c in Path::new(&path).components() {
        if let Component::Normal(c) = c {
            p.push(c);
            let m = fs::symlink_metadata(&p)?;
            if m.file_type().is_symlink() {
                return Err(invalid(format!(
                    "CI path contains symlink: {}",
                    p.display()
                )));
            }
        } else {
            return Err(invalid("non-normal CI path"));
        }
    }
    if !fs::metadata(&p)?.is_file() {
        return Err(invalid(format!("not a regular file: {path}")));
    }
    Ok(p)
}
pub(super) fn read_bounded(root: &Path, path: &str, limit: usize) -> io::Result<String> {
    let p = regular(root, path)?;
    if fs::metadata(&p)?.len() > limit as u64 {
        return Err(invalid(format!("file budget exceeded: {path}")));
    }
    let mut bytes = Vec::new();
    fs::File::open(p)?
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > limit {
        return Err(invalid("file changed beyond budget"));
    }
    String::from_utf8(bytes).map_err(|e| invalid(format!("{path}: invalid UTF-8: {e}")))
}
fn parse_yaml(text: &str, source: &str) -> io::Result<Value> {
    parse_bounded_yaml(text, source)
}
/// Reuse the CI parser's alias and expansion budgets for static entry inventories.
pub(crate) fn parse_bounded_yaml(text: &str, source: &str) -> io::Result<Value> {
    yaml::parse(text, source)
}
fn inventory(root: &Path) -> io::Result<Vec<CiFile>> {
    let mut paths = vec![];
    for dir in [".github/workflows", ".github/checks"] {
        let p = root.join(dir);
        if !p.is_dir() {
            continue;
        }
        if fs::symlink_metadata(&p)?.file_type().is_symlink() {
            return Err(invalid("symlink CI directory"));
        }
        for e in fs::read_dir(p)? {
            let e = e?;
            let n = e.file_name().to_string_lossy().into_owned();
            if n.ends_with(".yml") || n.ends_with(".yaml") {
                paths.push((
                    format!("{dir}/{n}"),
                    if dir.contains("workflows") {
                        "workflow"
                    } else {
                        "check"
                    },
                ));
            }
        }
    }
    fn actions(
        root: &Path,
        dir: &str,
        paths: &mut Vec<(String, &'static str)>,
        depth: usize,
    ) -> io::Result<()> {
        if depth > 16 || paths.len() > 4096 {
            return Err(invalid("CI inventory budget"));
        }
        let p = root.join(dir);
        if !p.exists() {
            return Ok(());
        }
        if fs::symlink_metadata(&p)?.file_type().is_symlink() {
            return Err(invalid("symlink action directory"));
        }
        for e in fs::read_dir(p)? {
            let e = e?;
            if e.file_type()?.is_symlink() {
                return Err(invalid("symlink under actions"));
            }
            let n = e.file_name().to_string_lossy().into_owned();
            let child = format!("{dir}/{n}");
            if e.file_type()?.is_dir() {
                actions(root, &child, paths, depth + 1)?;
            } else if n == "action.yml" || n == "action.yaml" {
                paths.push((child, "action"));
            }
        }
        Ok(())
    }
    actions(root, ".github/actions", &mut paths, 0)?;
    paths.sort_by(|a, b| a.0.cmp(&b.0));
    if paths.len() > 4096 {
        return Err(invalid("CI file count budget"));
    }
    let mut files = vec![];
    let mut bytes = 0;
    for (path, kind) in paths {
        let text = read_bounded(root, &path, MAX_YAML)?;
        bytes += text.len();
        if bytes > 16 << 20 {
            return Err(invalid("CI total YAML budget"));
        }
        let document = parse_yaml(&text, &path)?;
        files.push(CiFile {
            path,
            kind: kind.into(),
            text,
            document,
        });
    }
    Ok(files)
}
fn str_value(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        _ => v.to_string(),
    }
}
fn opt_string(v: Option<&Value>) -> Option<String> {
    v.filter(|v| !v.is_null()).map(str_value)
}
fn mapping(v: Option<&Value>, context: &str) -> io::Result<Map<String, Value>> {
    match v {
        None | Some(Value::Null) => Ok(Map::new()),
        Some(Value::Object(m)) => Ok(m.clone()),
        _ => Err(invalid(format!("{context} must be mapping"))),
    }
}
fn sequence<'a>(v: Option<&'a Value>, context: &str) -> io::Result<&'a [Value]> {
    match v {
        None | Some(Value::Null) => Ok(&[]),
        Some(Value::Array(a)) => Ok(a),
        _ => Err(invalid(format!("{context} must be sequence"))),
    }
}
fn string_list(v: Option<&Value>) -> io::Result<Vec<String>> {
    match v {
        None | Some(Value::Null) => Ok(vec![]),
        Some(Value::String(s)) => Ok(vec![s.clone()]),
        Some(Value::Array(a)) => a
            .iter()
            .map(|v| {
                v.as_str()
                    .map(String::from)
                    .ok_or_else(|| invalid("needs must contain strings"))
            })
            .collect(),
        _ => Err(invalid("needs must be string or sequence")),
    }
}
fn substitute(s: &str, matrix: &Map<String, Value>, inputs: &Map<String, Value>) -> String {
    scripts::rx(r"\$\{\{\s*(matrix|inputs)\.([A-Za-z_][A-Za-z0-9_.-]*)\s*\}\}")
        .replace_all(s, |c: &regex::Captures<'_>| {
            let map = if &c[1] == "matrix" { matrix } else { inputs };
            map.get(&c[2]).map(str_value).unwrap_or_else(|| c[0].into())
        })
        .into_owned()
}
fn sub_value(v: &Value, m: &Map<String, Value>, i: &Map<String, Value>) -> Value {
    match v {
        Value::String(s) => Value::String(substitute(s, m, i)),
        Value::Array(a) => Value::Array(a.iter().map(|v| sub_value(v, m, i)).collect()),
        Value::Object(o) => Value::Object(
            o.iter()
                .map(|(k, v)| (k.clone(), sub_value(v, m, i)))
                .collect(),
        ),
        _ => v.clone(),
    }
}
fn merge_env(
    base: &Map<String, Value>,
    extra: Option<&Value>,
    m: &Map<String, Value>,
    i: &Map<String, Value>,
) -> io::Result<Map<String, Value>> {
    let mut out = base.clone();
    for (k, v) in mapping(extra, "env")? {
        out.insert(k, sub_value(&v, m, i));
    }
    Ok(out)
}
fn defaults(base: &Value, extra: Option<&Value>) -> io::Result<Value> {
    let mut out = mapping(Some(base), "defaults")?;
    if let Some(e) = extra {
        for (k, v) in mapping(Some(e), "defaults")? {
            if k == "run" {
                let mut run = mapping(out.get("run"), "defaults.run")?;
                run.extend(mapping(Some(&v), "defaults.run")?);
                out.insert(k, Value::Object(run));
            } else {
                out.insert(k, v);
            }
        }
    }
    Ok(Value::Object(out))
}
fn matrices(v: Option<&Value>) -> io::Result<Vec<Map<String, Value>>> {
    let m = mapping(
        v,
        "strategy.matrix (dynamic matrices require explicit support)",
    )?;
    if m.is_empty() {
        return Ok(vec![Map::new()]);
    }
    let mut out = vec![Map::new()];
    for (k, v) in &m {
        if k == "include" || k == "exclude" {
            continue;
        }
        let a = v
            .as_array()
            .ok_or_else(|| invalid(format!("matrix axis {k} must be a static array")))?;
        let mut next = vec![];
        for o in &out {
            for v in a {
                let mut n = o.clone();
                n.insert(k.clone(), v.clone());
                next.push(n);
                if next.len() > 256 {
                    return Err(invalid("matrix exceeds GitHub 256-job bound"));
                }
            }
        }
        out = next;
    }
    let exclusions = sequence(m.get("exclude"), "matrix.exclude")?;
    for e in exclusions {
        let e = e
            .as_object()
            .ok_or_else(|| invalid("matrix.exclude items must be mappings"))?;
        out.retain(|o| !e.iter().all(|(k, v)| o.get(k) == Some(v)));
    }
    let axes: BTreeSet<_> = m
        .keys()
        .filter(|k| k.as_str() != "include" && k.as_str() != "exclude")
        .collect();
    if axes.is_empty() {
        out.clear();
    }
    let originals = out.clone();
    for inc in sequence(m.get("include"), "matrix.include")? {
        let inc = inc
            .as_object()
            .ok_or_else(|| invalid("matrix.include items must be mappings"))?;
        let mut merged = false;
        for (idx, original) in originals.iter().enumerate() {
            if inc
                .iter()
                .all(|(k, v)| !axes.contains(k) || original.get(k) == Some(v))
            {
                out[idx].extend(inc.clone());
                merged = true;
            }
        }
        if !merged {
            out.push(inc.clone());
        }
        if out.len() > 256 {
            return Err(invalid("matrix exceeds GitHub 256-job bound"));
        }
    }
    Ok(out)
}
fn platform(v: &Value) -> String {
    let s = str_value(v).to_lowercase();
    if s.contains("windows") {
        "windows"
    } else if s.contains("macos") {
        "macos"
    } else if s.contains("${{") {
        "unresolved"
    } else {
        "linux"
    }
    .into()
}

struct Loader<'a> {
    root: &'a Path,
    catalog: Catalog,
    actions: BTreeMap<String, usize>,
    used: BTreeSet<String>,
    missing: BTreeSet<String>,
    imports: scripts::Imports,
}
struct Context {
    env: Map<String, Value>,
    defaults: Value,
    inputs: Map<String, Value>,
    origin: Vec<Origin>,
}
impl Loader<'_> {
    fn diagnostic(&mut self, code: &str, source: &str, message: impl Into<String>) {
        self.catalog.diagnostics.push(Diagnostic {
            code: code.into(),
            source: source.into(),
            message: message.into(),
        });
    }
    fn expand(
        &mut self,
        job: &mut Job,
        raw: &Value,
        file: &str,
        source_idx: usize,
        ctx: &Context,
        stack: &mut Vec<String>,
    ) -> io::Result<()> {
        if !raw.is_object() {
            return Err(invalid(format!("{file}: step must be mapping")));
        }
        if self.catalog.steps.len() > 100000 {
            return Err(invalid("expanded CI step budget"));
        }
        let uses = opt_string(raw.get("uses")).map(|s| substitute(&s, &job.matrix, &ctx.inputs));
        let condition = opt_string(raw.get("if")).map(|s| substitute(&s, &job.matrix, &ctx.inputs));
        let mut origin = ctx.origin.clone();
        origin.push(Origin {
            file: file.into(),
            step: source_idx,
            uses: uses.clone(),
            condition: condition.clone(),
        });
        let env = merge_env(&ctx.env, raw.get("env"), &job.matrix, &ctx.inputs)?;
        if let Some(local) = uses.as_deref().and_then(|s| s.strip_prefix("./")) {
            let dir = normalize(".", local)?;
            let action = self.actions.get(&dir).copied();
            if let Some(n) = action {
                self.used.insert(dir.clone());
                if stack.contains(&dir) || stack.len() >= 32 {
                    self.diagnostic(
                        "action-cycle",
                        file,
                        format!("recursive local action: {} -> {dir}", stack.join(" -> ")),
                    );
                    return Ok(());
                }
                let action = self.catalog.files[n].clone();
                if action
                    .document
                    .pointer("/runs/using")
                    .and_then(Value::as_str)
                    != Some("composite")
                {
                    self.diagnostic("unsupported-local-action",&action.path,"local action is not composite; not executed or counted as a test registration");
                    return Ok(());
                }
                let mut inputs = Map::new();
                for (k, v) in mapping(action.document.get("inputs"), "action.inputs")? {
                    if let Some(v) = v.get("default") {
                        inputs.insert(k, v.clone());
                    }
                }
                inputs.extend(
                    mapping(raw.get("with"), "step.with")?
                        .into_iter()
                        .map(|(k, v)| (k, sub_value(&v, &job.matrix, &ctx.inputs))),
                );
                stack.push(dir);
                let child = Context {
                    env,
                    defaults: ctx.defaults.clone(),
                    inputs,
                    origin,
                };
                for (idx, s) in sequence(
                    action.document.pointer("/runs/steps"),
                    "composite runs.steps",
                )?
                .iter()
                .enumerate()
                {
                    self.expand(job, s, &action.path, idx, &child, stack)?;
                }
                stack.pop();
                return Ok(());
            } else {
                self.missing.insert(dir.clone());
                self.diagnostic(
                    "missing-action",
                    file,
                    format!("local action ./{dir} has no discovered action.yml/action.yaml"),
                );
            }
        }
        let run = substitute(
            &str_value(raw.get("run").unwrap_or(&Value::Null)),
            &job.matrix,
            &ctx.inputs,
        );
        let wd = normalize(
            ".",
            &substitute(
                &str_value(
                    raw.get("working-directory")
                        .or_else(|| ctx.defaults.pointer("/run/working-directory"))
                        .unwrap_or(&Value::String(".".into())),
                ),
                &job.matrix,
                &ctx.inputs,
            ),
        )?;
        let shell = opt_string(
            raw.get("shell")
                .or_else(|| ctx.defaults.pointer("/run/shell")),
        )
        .map(|s| substitute(&s, &job.matrix, &ctx.inputs));
        let (references, mut reasons) = scripts::references(&run, &wd)?;
        let mut scripts = vec![];
        for r in &references {
            if !scripts.contains(&r.path) {
                scripts.push(r.path.clone());
            }
        }
        let setup = if uses.is_some() {
            Some(vec![])
        } else {
            scripts::setup(&run, &wd)
        };
        let needs = if setup.is_none() && uses.is_none() {
            self.imports.needs(self.root, &scripts, &run, &wd)?
        } else {
            vec![]
        };
        if uses.is_some() {
            reasons.push("action invocation has not been executed by this catalog".into());
        } else {
            reasons.push(
                "command has not been executed; a native runner must explicitly support it".into(),
            );
        }
        if run.contains("${{") || wd.contains("${{") {
            reasons.push("unresolved GitHub expression".into());
        }
        let name = substitute(
            &str_value(raw.get("name").unwrap_or(&Value::Null)),
            &job.matrix,
            &ctx.inputs,
        );
        let name = if name.is_empty() {
            uses.as_ref()
                .map(|u| format!("uses {u}"))
                .unwrap_or_else(|| run.lines().next().unwrap_or("").chars().take(80).collect())
        } else {
            name
        };
        let with = sub_value(
            raw.get("with").unwrap_or(&Value::Null),
            &job.matrix,
            &ctx.inputs,
        );
        let sig = serde_json::to_vec(&serde_json::json!([name, run, env, wd, uses, with]))
            .map_err(invalid)?;
        let signature = format!("{:x}", Sha256::digest(sig))[..20].to_string();
        let idx = job.steps.len();
        let legacy_id = format!("{}#{idx}", job.id);
        let mut step = Step {
            id: format!("{}#{idx}", job.key),
            legacy_id,
            file: file.into(),
            job_key: job.key.clone(),
            job: job.id.clone(),
            name,
            run,
            env,
            wd,
            shell,
            uses,
            with,
            condition,
            origin,
            raw: raw.clone(),
            platform: job.platform.clone(),
            legacy_catalog: job.legacy_catalog,
            setup,
            scripts,
            references,
            needs,
            job_providers: vec![],
            signature,
            tier: TierDecision::default(),
            execution: BlockedExecution {
                state: "blocked-not-run",
                reasons,
            },
        };
        step.tier = self.catalog.tier_policy.match_step(&step);
        job.steps.push(self.catalog.steps.len());
        self.catalog.steps.push(step);
        Ok(())
    }
}

/// Reads actual workflow/check/action YAML; never evaluates JavaScript or shell.
pub fn load(root: &Path) -> io::Result<Catalog> {
    let files = inventory(root)?;
    let policy = TierPolicy::load(root)?;
    let mut actions = BTreeMap::new();
    for (i, f) in files.iter().enumerate().filter(|(_, f)| f.kind == "action") {
        let dir = f.path.rsplit_once('/').unwrap().0.to_string();
        if actions.insert(dir.clone(), i).is_some() {
            return Err(invalid(format!(
                "ambiguous action.yml/action.yaml in {dir}"
            )));
        }
    }
    let mut loader = Loader {
        root,
        catalog: Catalog {
            files,
            jobs: vec![],
            steps: vec![],
            used_actions: vec![],
            unused_actions: vec![],
            missing_actions: vec![],
            diagnostics: vec![],
            tier_policy: policy,
        },
        actions,
        used: BTreeSet::new(),
        missing: BTreeSet::new(),
        imports: scripts::Imports::default(),
    };
    let workflows: Vec<_> = loader
        .catalog
        .files
        .iter()
        .filter(|f| f.kind != "action")
        .cloned()
        .collect();
    for f in workflows {
        let workflow_env = mapping(f.document.get("env"), "workflow.env")?;
        let workflow_defaults = defaults(&Value::Null, f.document.get("defaults"))?;
        for (jid, raw) in mapping(f.document.get("jobs"), "jobs")? {
            if !raw.is_object() {
                return Err(invalid("job must be mapping"));
            }
            if raw.get("uses").is_some() {
                loader.diagnostic("reusable-workflow",&f.path,format!("job {jid}: reusable workflow expansion is not supported; no tests credited"));
            }
            for matrix in matrices(raw.pointer("/strategy/matrix"))? {
                let suffix = if matrix.is_empty() {
                    String::new()
                } else {
                    format!(
                        " ({})",
                        matrix
                            .values()
                            .map(|v| if let Some(o) = v.as_object() {
                                o.values().map(str_value).collect::<Vec<_>>().join(" ")
                            } else {
                                str_value(v)
                            })
                            .collect::<Vec<_>>()
                            .join(", ")
                    )
                };
                let id = format!("{jid}{suffix}");
                let key = format!("{}::{id}", f.path);
                let env = merge_env(&workflow_env, raw.get("env"), &matrix, &Map::new())?;
                let defaults = defaults(&workflow_defaults, raw.get("defaults"))?;
                let runs_on = sub_value(
                    raw.get("runs-on").unwrap_or(&Value::Null),
                    &matrix,
                    &Map::new(),
                );
                let mut job = Job {
                    key,
                    id,
                    source_id: jid.clone(),
                    file: f.path.clone(),
                    raw: raw.clone(),
                    matrix,
                    runs_on: runs_on.clone(),
                    platform: platform(&runs_on),
                    needs: string_list(raw.get("needs"))?,
                    condition: opt_string(raw.get("if")),
                    env: env.clone(),
                    defaults: defaults.clone(),
                    providers: vec![],
                    steps: vec![],
                    sequential_reason: None,
                    legacy_catalog: f.path != MAIN,
                };
                job.sequential_reason = loader
                    .catalog
                    .tier_policy
                    .sequential_reason(&job.id)
                    .map(String::from);
                let ctx = Context {
                    env,
                    defaults,
                    inputs: Map::new(),
                    origin: vec![],
                };
                for (idx, s) in sequence(raw.get("steps"), "job.steps")?.iter().enumerate() {
                    loader.expand(&mut job, s, &f.path, idx, &ctx, &mut vec![])?;
                }
                let mut providers = vec![];
                for idx in &job.steps {
                    let step = &mut loader.catalog.steps[*idx];
                    if let Some(ps) = &step.setup {
                        for p in ps {
                            if !providers.contains(p) {
                                providers.push(p.clone());
                            }
                        }
                    }
                    step.job_providers = providers.clone();
                }
                job.providers = providers;
                loader.catalog.jobs.push(job);
            }
        }
    }
    loader.catalog.used_actions = loader.used.into_iter().collect();
    loader.catalog.missing_actions = loader.missing.into_iter().collect();
    loader.catalog.unused_actions = loader
        .actions
        .keys()
        .filter(|a| !loader.catalog.used_actions.contains(a))
        .cloned()
        .collect();
    Ok(loader.catalog)
}

fn record(
    report: &mut RegistrationReport,
    ok: bool,
    code: &str,
    source: &str,
    message: impl Into<String>,
) {
    report.checks += 1;
    if !ok {
        report.failures.push(Diagnostic {
            code: code.into(),
            source: source.into(),
            message: message.into(),
        });
    }
}
/// The registration/tier/shard contract, not the execution of the registered rigs.
pub fn check_registration(root: &Path, catalog: Catalog) -> io::Result<RegistrationReport> {
    let mut r = RegistrationReport {
        catalog,
        checks: 0,
        failures: vec![],
        rigs: vec![],
        shards: vec![],
        rig_tiers: ["fast", "full", "deep"]
            .into_iter()
            .map(|s| (s.into(), 0))
            .collect(),
        step_tiers: ["fast", "full", "deep"]
            .into_iter()
            .map(|s| (s.into(), 0))
            .collect(),
        execution_status: "not-run-registration-only",
    };
    let files = r.catalog.files.clone();
    let workflows: Vec<_> = files.iter().filter(|f| f.kind != "action").collect();
    record(
        &mut r,
        !workflows.is_empty(),
        "nonvacuous-workflows",
        ".github",
        "workflow/check inventory is empty",
    );
    let used = !r.catalog.used_actions.is_empty();
    record(
        &mut r,
        used,
        "nonvacuous-actions",
        ".github/actions",
        "no local composite action is used",
    );
    for a in r.catalog.unused_actions.clone() {
        record(
            &mut r,
            false,
            "unused-action",
            &a,
            "no workflow or reachable composite action uses this action",
        );
    }
    for a in r.catalog.missing_actions.clone() {
        record(
            &mut r,
            false,
            "missing-action",
            &a,
            "referenced local composite action does not exist",
        );
    }
    for d in r.catalog.diagnostics.clone() {
        record(&mut r, false, &d.code, &d.source, d.message);
    }
    let main = files.iter().find(|f| f.path == MAIN);
    record(
        &mut r,
        main.is_some(),
        "required-workflow",
        MAIN,
        "required workflow missing",
    );
    if let Some(main) = main {
        let on = main.document.get("on");
        let has = |name: &str| match on {
            Some(Value::Object(m)) => m.contains_key(name),
            Some(Value::Array(a)) => a.iter().any(|v| v.as_str() == Some(name)),
            Some(Value::String(s)) => s == name,
            _ => false,
        };
        record(
            &mut r,
            has("push") && has("pull_request"),
            "required-triggers",
            MAIN,
            "required workflow must run on push and pull_request",
        );
        let path_filter = on.and_then(Value::as_object).is_some_and(|m| {
            m.values()
                .any(|v| v.get("paths").is_some() || v.get("paths-ignore").is_some())
        });
        record(
            &mut r,
            !path_filter,
            "required-path-filter",
            MAIN,
            "required workflow may not filter paths",
        );
        let validate = r.catalog.steps.iter().any(|s| {
            s.file == MAIN
                && s.job == "validate"
                && scripts::rx(
                    r"(?:^|\s)(?:node scripts/check\.mjs --affected|native-check --affected)\b",
                )
                .is_match(&s.run)
        });
        record(
            &mut r,
            validate,
            "required-quick-check",
            MAIN,
            "validate must run the affected quick check (native-check, or the legacy runner)",
        );
    }
    let mut gated = 0;
    for f in workflows {
        if f.path != MAIN {
            record(
                &mut r,
                f.kind == "check",
                "single-workflow",
                &f.path,
                "GitHub must run only ci.yml; step lists belong in .github/checks",
            );
            record(
                &mut r,
                f.document.get("on").is_none(),
                "check-trigger",
                &f.path,
                "check lists must not define workflow triggers",
            );
        }
        let jobs = mapping(f.document.get("jobs"), "jobs")?;
        let gate = jobs.iter().find_map(|(id, j)| {
            j.get("steps").and_then(Value::as_array).and_then(|a| {
                a.iter().find_map(|s| {
                    s.get("run").and_then(Value::as_str).and_then(|s| {
                        scripts::rx(r"^scripts/ci/zone-gate '([^']+)'$")
                            .captures(s.trim())
                            .map(|m| (id.clone(), m[1].to_string()))
                    })
                })
            })
        });
        if let Some((gate, pattern)) = gate {
            gated += 1;
            let re = tier::JsRegex::new(&pattern, "")?;
            record(
                &mut r,
                re.is_match(&f.path) && re.is_match("scripts/ci/zone-gate"),
                "zone-own-pattern",
                &f.path,
                "zone gate pattern must match its own YAML and helper",
            );
            record(
                &mut r,
                jobs.len() > 1,
                "zone-nonvacuous",
                &f.path,
                "zone gate has no dependent jobs",
            );
            for (id, j) in jobs {
                if id == gate {
                    continue;
                }
                let needs = string_list(j.get("needs"))?;
                let condition = j.get("if").and_then(Value::as_str).unwrap_or("");
                record(
                    &mut r,
                    needs.contains(&gate)
                        && condition == format!("needs.{gate}.outputs.run == 'true'"),
                    "zone-dependency",
                    &format!("{}::{id}", f.path),
                    format!("job must wait on {gate} with its run output guard"),
                );
            }
        }
    }
    record(
        &mut r,
        gated > 0,
        "nonvacuous-zone-gates",
        ".github/checks",
        "no zone gates found",
    );
    let mut rigs = vec![];
    for e in fs::read_dir(root.join("scripts"))? {
        let e = e?;
        let n = e.file_name().to_string_lossy().into_owned();
        if scripts::rx(r"^test-.*\.(?:ts|mjs)$").is_match(&n) {
            if !e.file_type()?.is_file() {
                return Err(invalid("rig must be regular file"));
            }
            rigs.push(format!("scripts/{n}"));
        }
    }
    rigs.sort();
    record(
        &mut r,
        rigs.len() > 20,
        "nonvacuous-rigs",
        "scripts",
        "rig glob found fewer than 21 rigs",
    );
    let steps: Vec<_> = r
        .catalog
        .steps
        .iter()
        .filter(|s| s.legacy_catalog && s.setup.is_none() && s.uses.is_none())
        .cloned()
        .collect();
    record(
        &mut r,
        steps.len() > 100,
        "nonvacuous-steps",
        ".github",
        "legacy catalog has fewer than 101 command steps",
    );
    let refs: BTreeSet<_> = r
        .catalog
        .steps
        .iter()
        .flat_map(|s| s.references.iter())
        .map(|p| p.path.clone())
        .collect();
    let direct = r
        .catalog
        .steps
        .iter()
        .flat_map(|s| s.references.iter())
        .filter(|p| p.kind == "node-entry")
        .count();
    record(
        &mut r,
        direct > 20,
        "nonvacuous-script-references",
        ".github",
        "fewer than 21 direct node references",
    );
    for p in refs {
        record(
            &mut r,
            regular(root, &p).is_ok(),
            "missing-script",
            &p,
            "CI references a missing or unsafe script",
        );
    }
    for step in &steps {
        *r.step_tiers.get_mut(step.tier.tier.as_str()).unwrap() += 1;
        record(
            &mut r,
            Tier::Deep.contains(step.tier.tier),
            "step-tier",
            &step.id,
            "step has exactly one tier",
        );
    }
    for path in rigs {
        let registered = r.catalog.steps.iter().any(|s| s.scripts.contains(&path));
        record(
            &mut r,
            registered,
            "unregistered-run-reference",
            &path,
            "rig is not named by an actual run step in the reachable CI definitions",
        );
        let variants: Vec<_> = steps.iter().filter(|s| s.scripts.contains(&path)).collect();
        let tiers: BTreeSet<_> = variants.iter().map(|s| s.tier.tier).collect();
        let first = tiers.first().copied();
        record(
            &mut r,
            first.is_some(),
            "unregistered-rig",
            &path,
            "rig has no actual command step in the catalog",
        );
        if let Some(t) = first {
            *r.rig_tiers.get_mut(t.as_str()).unwrap() += 1;
        }
        r.rigs.push(RigRegistration {
            path,
            tier: first,
            variants: variants.iter().map(|s| s.id.clone()).collect(),
            tiers: tiers.into_iter().collect(),
        });
    }
    for e in r.catalog.tier_policy.entries.clone() {
        record(
            &mut r,
            e.why.encode_utf16().count() > 8,
            "tier-reason",
            e.description(),
            "tier entry must say why (more than eight UTF-16 units)",
        );
        record(
            &mut r,
            steps.iter().any(|s| e.matches(s)),
            "stale-tier-entry",
            e.description(),
            "tier entry matches no actual command step",
        );
    }
    let mut shards: BTreeMap<(String, usize), Vec<usize>> = BTreeMap::new();
    for s in &steps {
        for m in scripts::rx(r"\s--shard ([0-9]+)/([0-9]+)\b").captures_iter(&s.run) {
            let n: usize = m[2].parse().map_err(invalid)?;
            let i: usize = m[1].parse().map_err(invalid)?;
            if n > 100000 {
                return Err(invalid("shard count budget"));
            }
            let key = s
                .scripts
                .iter()
                .find(|s| s.contains("test-"))
                .cloned()
                .unwrap_or_else(|| s.run.clone());
            shards.entry((key, n)).or_default().push(i);
        }
    }
    for ((script, total), mut got) in shards {
        got.sort();
        let complete = total > 0 && got.iter().copied().eq(1..=total);
        record(
            &mut r,
            complete,
            "incomplete-shards",
            &script,
            format!("expected shards 1..={total} exactly once, got {got:?}"),
        );
        r.shards.push(ShardGroup {
            script,
            total,
            shards: got,
            complete,
        });
    }
    let has_shards = !r.shards.is_empty();
    record(
        &mut r,
        has_shards,
        "nonvacuous-shards",
        ".github",
        "no sharded suites found",
    );
    let all = r.rig_tiers.values().sum::<usize>() == r.rigs.len();
    record(
        &mut r,
        all,
        "rig-tier-total",
        "scripts",
        "every rig must count in exactly one fastest tier",
    );
    Ok(r)
}
pub fn check(root: &Path) -> io::Result<RegistrationReport> {
    check_registration(root, load(root)?)
}
