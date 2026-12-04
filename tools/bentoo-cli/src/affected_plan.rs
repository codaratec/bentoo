// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native affected/release planning. A plan never executes or certifies its steps.
pub mod graph;
#[cfg(test)]
mod oracle;
mod selection;
#[cfg(test)]
mod tests;
pub mod tree;
use crate::ci_catalog::{self, Catalog, Step};
pub use selection::{select, Chosen, Left, Mode, Selection, SelectionOptions};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    io,
    path::Path,
};
pub use tree::{base_for, changed_files, previous_tag, Base, TreeView};
pub const APPS: [&str; 8] = [
    "slides", "spaces", "dash", "type", "talk", "form", "draw", "mail",
];
pub const REPRESENTATIVE: &str = "slides";
pub type ReadMap = BTreeMap<String, usize>;
pub fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.to_string())
}
/// POSIX normalization for repository graph paths; no traversal above its root.
pub fn normalize(path: &str) -> Option<String> {
    if path.contains(['\0', '\\']) || path.starts_with('/') || path.contains(':') {
        return None;
    }
    let mut parts = vec![];
    for p in path.split('/') {
        match p {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            _ => parts.push(p),
        }
    }
    Some(if parts.is_empty() {
        ".".into()
    } else {
        parts.join("/")
    })
}
#[derive(Debug, Clone, Serialize)]
pub struct PlannedStep {
    pub step: Step,
    pub reads: ReadMap,
    pub own_reads: ReadMap,
    pub builds: Vec<String>,
    pub source_keyed: bool,
    pub distance: Option<usize>,
    pub via: Option<String>,
    pub native_supplemental: bool,
}
impl PlannedStep {
    pub fn shell_keyed(&self) -> bool {
        !self.builds.is_empty()
            && self.step.needs.iter().any(|p| p == "browser")
            && !self.source_keyed
            && !self.step.needs.iter().any(|p| p.starts_with("sealtest:"))
    }
    pub fn key_files(&self) -> &ReadMap {
        if self.shell_keyed() {
            &self.own_reads
        } else {
            &self.reads
        }
    }
}
#[derive(Debug, Clone, Serialize)]
pub struct Plan {
    pub root: String,
    pub base: String,
    pub head: Option<String>,
    pub source_view_sha256: String,
    pub changed: Vec<String>,
    pub catalog: Catalog,
    pub rigs: Vec<PlannedStep>,
    pub builds: BTreeMap<String, ReadMap>,
    pub want_builds: Vec<String>,
    pub unread: Vec<String>,
    pub deleted_ghosts: Vec<String>,
    pub native_inputs: bool,
    pub base_catalog_fallback: Option<String>,
    pub execution_status: &'static str,
}
pub fn validate_authority(view: &TreeView) -> io::Result<()> {
    let source = view
        .read("scripts/lib/check-plan.mjs")
        .ok_or_else(|| invalid("affected-plan authority missing"))?;
    let digest = format!(
        "{:x}",
        Sha256::digest(source.replace("\r\n", "\n").as_bytes())
    );
    if digest != "05bad2ad9e5d081c8e2e2bcb429f4c827fb5fe6b16025b2c0307b98a53f63675" {
        return Err(invalid(
            "legacy affected planner changed; update native semantics and oracle before planning",
        ));
    }
    let check = view
        .read("scripts/check.mjs")
        .ok_or_else(|| invalid("selection authority missing"))?
        .replace("\r\n", "\n");
    let selection = selection_source(&check)?;
    if format!("{:x}", Sha256::digest(selection.as_bytes()))
        != "384feb50ee6f7bdbbf7399ffa3b5c64f92c810196949325c231a3ef12ad5002c"
    {
        return Err(invalid(
            "legacy check selection changed; update native selection and oracle before planning",
        ));
    }
    Ok(())
}
pub fn selection_source(source: &str) -> io::Result<&str> {
    let start = source
        .find("const chosen = []")
        .ok_or_else(|| invalid("selection body start missing"))?;
    let end = source
        .find("const header =")
        .filter(|end| *end > start)
        .ok_or_else(|| invalid("selection body end missing"))?;
    Ok(&source[start..end])
}
pub fn annotate(
    catalog: &Catalog,
    graph: &graph::Graph,
    native_inputs: bool,
) -> io::Result<(Vec<PlannedStep>, BTreeMap<String, ReadMap>)> {
    use graph::{code_file, rx};
    let builds: BTreeMap<_, _> = APPS
        .into_iter()
        .map(|app| {
            (
                app.to_string(),
                graph::build_inputs(graph, app, native_inputs),
            )
        })
        .collect();
    let tsc = rx(r"(?:^|\s)(?:\S*/)?tsc\s+(-b|-p\s+(\S+))");
    let direct = rx(r"(?:^|\s|=)((?:\.\./)*[A-Za-z0-9_-]+/[A-Za-z0-9_./-]+)");
    let excluded = rx(r"/(?:dist[A-Za-z0-9_-]*|node_modules)/");
    let variable_shell = rx(
        r#"\$\{[A-Za-z0-9_.]+\}/dist-single/|dist-single/Bento_\$\{|['"]dist-single['"],\s*`?[^,)]*Bento_"#,
    );
    let mut rigs = vec![];
    for original in &catalog.steps {
        if !original.legacy_catalog || original.setup.is_some() || original.uses.is_some() {
            continue;
        }
        let mut step = original.clone();
        step.scripts.retain(|s| graph.has(s));
        let mut reads = ReadMap::new();
        graph.reach_each(&step.scripts, 0, &mut reads);
        let tsc_hit = tsc.captures(&step.run);
        if let Some(hit) = &tsc_hit {
            let project = normalize(&format!(
                "{}/{}",
                step.wd,
                hit.get(2).map_or(".", |m| m.as_str())
            ))
            .ok_or_else(|| invalid("typecheck project escapes source root"))?;
            let own: Vec<_> = graph
                .files
                .iter()
                .filter(|f| f.starts_with(&format!("{project}/")) && !excluded.is_match(f))
                .cloned()
                .collect();
            for file in &own {
                reads.entry(file.clone()).or_insert(1);
            }
            graph.reach_each(
                &own.into_iter().filter(|f| code_file(f)).collect::<Vec<_>>(),
                1,
                &mut reads,
            );
        }
        for hit in direct.captures_iter(&step.run) {
            if let Some(path) = normalize(&format!("{}/{}", step.wd, &hit[1])) {
                if graph.has(&path) && !reads.contains_key(&path) {
                    graph.reach_each(&[path], 0, &mut reads);
                }
            }
        }
        if !step.scripts.iter().any(|s| code_file(s)) && tsc_hit.is_none() && step.wd != "." {
            for file in graph.dir_files(&format!("{}/", step.wd)) {
                reads.entry(file).or_insert(1);
            }
        }
        let closure = graph.import_closure(&step.scripts, "scripts/");
        let text = std::iter::once(step.run.as_str())
            .chain(closure.iter().filter_map(|f| graph.read(f)))
            .collect::<Vec<_>>()
            .join("\n");
        let own = std::iter::once(step.run.as_str())
            .chain(step.scripts.iter().filter_map(|f| graph.read(f)))
            .collect::<Vec<_>>()
            .join("\n");
        let mut needs = BTreeSet::from(["install:slides".to_string()]);
        let mut shell_apps = BTreeSet::new();
        for app in APPS {
            if rx(&format!(
                r#"(?-u:\b){app}/dist-single/|['"]{app}['"],\s*['"]dist-single['"]"#
            ))
            .is_match(&text)
            {
                shell_apps.insert(app.to_string());
            }
            if rx(&format!(r"(?-u:\b){app}/dist-sealtest(?-u:\b)")).is_match(&text) {
                needs.insert(format!("sealtest:{app}"));
                needs.insert(format!("install:{app}"));
            }
            if rx(&format!(r"(?-u:\b){app}/node_modules(?-u:\b)")).is_match(&text)
                || step.wd == app
                || step.wd.starts_with(&format!("{app}/"))
            {
                needs.insert(format!("install:{app}"));
            }
        }
        if shell_apps.is_empty() && variable_shell.is_match(&text) {
            let named = APPS
                .into_iter()
                .filter(|app| {
                    rx(&format!(r#"['"]{app}['"]|--app[= ]{app}(?-u:\b)"#)).is_match(&own)
                })
                .collect::<Vec<_>>();
            for app in if named.is_empty() {
                APPS.to_vec()
            } else {
                named
            } {
                shell_apps.insert(app.into());
            }
        }
        let named = |name: &str| {
            step.scripts
                .iter()
                .any(|p| p.ends_with(&format!("/{name}")))
        };
        if named("test-mutant-anchors.mjs") {
            for target in graph::target_paths(graph)? {
                for file in if target.ends_with('/') {
                    graph.dir_files(&target)
                } else if graph.has(&target) {
                    vec![target]
                } else {
                    vec![]
                } {
                    reads.entry(file).or_insert(1);
                }
            }
        }
        if named("test-ci-skips.mjs") || named("test-ci-registered.ts") || named("test-check.mjs") {
            shell_apps.clear();
        }
        if named("test-release-channel.mjs") {
            shell_apps.clear();
            let app = rx(r"--app[= ]([A-Za-z0-9_]+)")
                .captures(&step.run)
                .map(|m| m[1].to_string())
                .unwrap_or_else(|| "slides".into());
            if !APPS.contains(&app.as_str()) {
                return Err(invalid("release-channel step names an unknown app"));
            }
            shell_apps.insert(app);
        }
        if named("test-shell-standalone.mjs") {
            shell_apps = graph::apps().into_iter().collect();
        }
        for app in &shell_apps {
            needs.insert(format!("build:{app}"));
            needs.insert(format!("install:{app}"));
        }
        let bares: BTreeSet<_> = graph
            .import_closure(&step.scripts, "")
            .iter()
            .flat_map(|f| graph.bare.get(f).into_iter().flatten().cloned())
            .collect();
        if rx(r"PLAYWRIGHT_MODULE|(?-u:\b)playwright(?-u:\b)|CHROME_PATH").is_match(&text)
            || bares.contains("playwright")
        {
            needs.insert("browser".into());
        }
        if bares.contains("jsdom") || rx(r"(?-u:\b)jsdom(?-u:\b)").is_match(&text) {
            needs.insert("jsdom".into());
        }
        if named("test-ci-registered.ts") || named("test-check.mjs") {
            needs.remove("browser");
            needs.remove("jsdom");
        }
        let own_reads = reads.clone();
        let source_keyed = named("test-frame-sandbox.mjs");
        for app in &shell_apps {
            for (file, distance) in &builds[app] {
                let d = distance + 2;
                if reads.get(file).is_none_or(|old| *old > d) {
                    reads.insert(file.clone(), d);
                }
            }
        }
        step.needs = needs.into_iter().collect();
        step.tier = catalog.tier_policy.match_step(&step);
        rigs.push(PlannedStep {
            step,
            reads,
            own_reads,
            builds: shell_apps.into_iter().collect(),
            source_keyed,
            distance: None,
            via: None,
            native_supplemental: false,
        });
    }
    Ok((rigs, builds))
}

fn native_command(run: &str) -> Option<&'static str> {
    let normalized = run.replace("\r\n", "\n");
    let run = normalized.trim_matches([' ', '\t', '\n']);
    if crate::native_tests::gate_recipe(run).is_some() {
        return Some("rust-gates");
    }
    if run.contains([
        '\n', '\r', ';', '&', '|', '>', '<', '$', '`', '\\', '\'', '"',
    ]) {
        return None;
    }
    let words = run
        .split([' ', '\t'])
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>();
    if words.first() == Some(&"cargo") {
        return crate::native_tests::cargo_contract(&words[1..]).map(|_| "rust-tests");
    }
    let run = run
        .strip_prefix("tools/bentoo-cli/target/release/bentoo ")
        .or_else(|| run.strip_prefix("tools/bentoo-cli/target/release/bentoo.exe "))?;
    crate::check_runner::native_regression_command(
        &run.split([' ', '\t'])
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>(),
    )
}
fn append_native(catalog: &Catalog, graph: &graph::Graph, rigs: &mut Vec<PlannedStep>) {
    for original in &catalog.steps {
        if original.legacy_catalog || original.setup.is_some() || original.uses.is_some() {
            continue;
        }
        let Some(command) = native_command(&original.run) else {
            continue;
        };
        let mut step = original.clone();
        let reads: ReadMap = graph.files.iter().map(|file| (file.clone(), 1)).collect();
        let builds = if matches!(command, "test-scripts" | "test-runtime" | "shell-gate") {
            APPS.iter().map(|a| a.to_string()).collect::<Vec<_>>()
        } else {
            vec![]
        };
        step.needs = builds
            .iter()
            .flat_map(|a| [format!("build:{a}"), format!("install:{a}")])
            .collect();
        step.needs.sort();
        step.tier = catalog.tier_policy.match_step(&step);
        rigs.push(PlannedStep {
            step,
            own_reads: reads.clone(),
            reads,
            builds,
            source_keyed: true,
            distance: None,
            via: None,
            native_supplemental: true,
        });
    }
}
fn semantic_signatures(catalog: &Catalog) -> io::Result<BTreeMap<String, String>> {
    let mut signatures = BTreeMap::new();
    for step in &catalog.steps {
        let job = catalog
            .jobs
            .iter()
            .find(|j| j.key == step.job_key)
            .ok_or_else(|| invalid("step has no source job"))?;
        let mut context = job.raw.clone();
        context
            .as_object_mut()
            .ok_or_else(|| invalid("job context must be mapping"))?
            .remove("steps");
        let mut workflow = catalog
            .files
            .iter()
            .find(|f| f.path == job.file)
            .ok_or_else(|| invalid("job has no source workflow"))?
            .document
            .clone();
        workflow
            .as_object_mut()
            .ok_or_else(|| invalid("workflow context must be mapping"))?
            .remove("jobs");
        let mut providers = vec![];
        for index in &job.steps {
            let prior = &catalog.steps[*index];
            if prior.id == step.id {
                break;
            }
            if prior.setup.is_some() || prior.uses.is_some() {
                providers.push(serde_json::json!([
                    prior.id,
                    prior.raw,
                    prior.signature,
                    prior.shell,
                    prior.condition,
                    prior.origin
                ]));
            }
        }
        let data = serde_json::json!([
            step.id,
            step.signature,
            step.raw,
            step.shell,
            step.condition,
            step.origin,
            context,
            workflow,
            providers
        ]);
        let hash = format!(
            "{:x}",
            Sha256::digest(serde_json::to_vec(&data).map_err(invalid)?)
        );
        if signatures.insert(step.id.clone(), hash).is_some() {
            return Err(invalid(format!("ambiguous CI step identity: {}", step.id)));
        }
    }
    Ok(signatures)
}
/// Plans current or historical bytes without changing this checkout. Deleted
/// dependencies are retained as base ghosts so removing a read file cannot hide it.
pub fn plan_for(root: &Path, reference: &str, head: Option<&str>) -> io::Result<Plan> {
    let root = root.canonicalize()?;
    let base = tree::commit(&root, reference)?;
    let view = TreeView::load(&root, head)?;
    validate_authority(&view)?;
    let changed = changed_files(&root, &base, head)?;
    let deleted: Vec<_> = changed
        .iter()
        .filter(|f| !view.contents.contains_key(*f))
        .cloned()
        .collect();
    let mut graph_view = view.clone();
    if !deleted.is_empty() {
        let old = TreeView::load(&root, Some(&base))?;
        for file in &deleted {
            if let Some(bytes) = old.contents.get(file) {
                graph_view.contents.insert(file.clone(), bytes.clone());
            }
        }
        graph_view = TreeView::new(graph_view.contents, view.commit.clone())?;
    }
    let graph = graph::Graph::build(&graph_view)?;
    let snapshot = tree::Snapshot::new(&view)?;
    let mut catalog = ci_catalog::load(&snapshot.path)?;
    // A parser diagnostic must never quietly remove an action's tests from a plan.
    if !catalog.diagnostics.is_empty() || !catalog.missing_actions.is_empty() {
        return Err(invalid(format!(
            "CI catalog has unresolved inputs: {}",
            serde_json::to_string(&catalog.diagnostics).map_err(invalid)?
        )));
    }
    let (mut rigs, builds) = annotate(&catalog, &graph, true)?;
    append_native(&catalog, &graph, &mut rigs);
    let ci_changed = changed.iter().any(|f| graph::ci_file(f));
    let mut signatures = BTreeSet::new();
    let mut semantic = BTreeSet::new();
    let mut base_catalog_fallback = None;
    if ci_changed {
        let old = (|| -> io::Result<_> {
            let old = TreeView::load(&root, Some(&base))?;
            let stage = tree::Snapshot::new(&old)?;
            let catalog = ci_catalog::load(&stage.path)?;
            let signatures = semantic_signatures(&catalog)?;
            Ok((catalog, signatures))
        })();
        match old {
            Ok((c, sem)) => {
                signatures.extend(c.steps.iter().map(|s| s.signature.clone()));
                semantic.extend(sem.into_values());
            }
            Err(e) => {
                base_catalog_fallback = Some(format!(
                    "base CI unreadable: every current command is changed: {e}"
                ))
            }
        }
    }
    let current_semantic = semantic_signatures(&catalog)?;
    for planned in &mut rigs {
        for file in &changed {
            if let Some(distance) = planned.reads.get(file) {
                if planned.distance.is_none_or(|old| old > *distance) {
                    planned.distance = Some(*distance);
                    planned.via = Some(file.clone());
                }
            }
        }
        if ci_changed
            && (!signatures.contains(&planned.step.signature)
                || !semantic.contains(&current_semantic[&planned.step.id]))
        {
            planned.distance = Some(0);
            planned.via = Some(planned.step.file.clone());
        }
        if let Some(step) = catalog.steps.iter_mut().find(|s| s.id == planned.step.id) {
            *step = planned.step.clone();
        }
    }
    let own: Vec<_> = APPS
        .into_iter()
        .filter(|app| {
            changed.iter().any(|f| {
                (f.starts_with(&format!("{app}/"))
                    || f.starts_with(&format!("runtime/apps/{app}/")))
                    && builds[*app].contains_key(f)
            })
        })
        .map(String::from)
        .collect();
    let shared = APPS.into_iter().any(|app| {
        changed
            .iter()
            .any(|f| !f.starts_with(&format!("{app}/")) && builds[app].contains_key(f))
    });
    let native_shared = changed.iter().any(|f| {
        f.starts_with("runtime/core/")
            || matches!(
                f.as_str(),
                "runtime/Cargo.toml" | "runtime/Cargo.lock" | "rust-toolchain.toml"
            )
            || f.starts_with("tools/bentoo-cli/src/")
            || [
                "Cargo.toml",
                "Cargo.lock",
                "build.rs",
                "recipe_hash.rs",
                "native-tools.lock.json",
                "worker-tools.lock.json",
                "browser-assets.d.ts",
            ]
            .iter()
            .any(|n| f == &format!("tools/bentoo-cli/{n}"))
    });
    let want_builds = if native_shared {
        APPS.iter().map(|s| s.to_string()).collect()
    } else if own.is_empty() && shared {
        vec![REPRESENTATIVE.into()]
    } else {
        own
    };
    let unread = changed
        .iter()
        .filter(|f| !graph::ci_file(f) && !rigs.iter().any(|s| s.reads.contains_key(*f)))
        .cloned()
        .collect();
    Ok(Plan {
        root: root.to_string_lossy().into_owned(),
        base,
        head: view.commit.clone(),
        source_view_sha256: view.sha256,
        changed,
        catalog,
        rigs,
        builds,
        want_builds,
        unread,
        deleted_ghosts: deleted,
        native_inputs: true,
        base_catalog_fallback,
        execution_status: "not-run-plan-only",
    })
}

#[derive(Debug, Clone, Serialize)]
pub struct Report {
    pub plan: Plan,
    pub selection: Selection,
}
pub fn run(args: &[String]) -> io::Result<()> {
    let mut root = crate::default_root()?;
    let mut base = None;
    let mut head = None;
    let mut options = SelectionOptions::default();
    let mut output = None;
    let mut at = 1;
    let mut seen = BTreeSet::new();
    while at < args.len() {
        let key = args[at].as_str();
        if !seen.insert(key.to_string()) {
            return Err(invalid(format!("duplicate affected-plan option {key}")));
        }
        match key {
            "--deep" => {
                options.deep = true;
                at += 1;
            }
            "--root" | "--base" | "--head" | "--mode" | "--jobs" | "--budget" | "--platform"
            | "--only" | "--out" => {
                let value = args
                    .get(at + 1)
                    .filter(|s| !s.starts_with("--"))
                    .ok_or_else(|| invalid(format!("{key} needs a value")))?;
                match key {
                    "--root" => root = value.into(),
                    "--base" => base = Some(value.clone()),
                    "--head" => head = Some(value.clone()),
                    "--jobs" => options.workers = value.parse().map_err(invalid)?,
                    "--budget" => options.budget_seconds = value.parse().map_err(invalid)?,
                    "--platform" => options.platform = value.clone(),
                    "--only" => options.only = value.split(',').map(String::from).collect(),
                    "--out" => output = Some(std::path::PathBuf::from(value)),
                    "--mode" => {
                        options.mode = match value.as_str() {
                            "affected" => Mode::Affected,
                            "full" => Mode::Full,
                            "release" => Mode::Release,
                            _ => return Err(invalid("--mode must be affected, full or release")),
                        }
                    }
                    _ => unreachable!(),
                }
                at += 2;
            }
            "--json" | "--dry-run" => {
                at += 1;
            }
            "--help" | "-h" => {
                println!("bentoo affected-plan [--base REF] [--head REV] [--mode affected|full|release] [--deep] [--jobs N] [--budget SECONDS] [--platform linux|macos|windows] [--only TERMS] [--out PATH]\nA read-only plan: no historical command is executed or marked passed.");
                return Ok(());
            }
            _ => return Err(invalid(format!("unknown affected-plan option {key}"))),
        }
    }
    if options.mode != Mode::Full && !options.only.is_empty() {
        return Err(invalid("--only requires --mode full"));
    }
    let root = root.canonicalize()?;
    let base = if let Some(base) = base {
        tree::commit(&root, &base)?
    } else {
        match options.mode {
            Mode::Full=>tree::commit(&root,head.as_deref().unwrap_or("HEAD"))?,
            Mode::Release=>return Err(invalid("release planning needs --base; native-check --release APP can find the previous tag")),
            Mode::Affected=>base_for(&root,None,head.as_deref().unwrap_or("HEAD"))?.sha,
        }
    };
    let plan = plan_for(&root, &base, head.as_deref())?;
    let selection = select(&plan, &options)?;
    let report = Report { plan, selection };
    let text = serde_json::to_string_pretty(&report).map_err(invalid)? + "\n";
    if let Some(path) = output {
        std::fs::write(root.join(path), text)?;
    } else {
        print!("{text}");
    }
    Ok(())
}
