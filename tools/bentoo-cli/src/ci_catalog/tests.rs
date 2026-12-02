// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
use super::*;
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicU64, Ordering},
        OnceLock,
    },
};

struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let p = std::env::temp_dir().join(format!(
            "bentoo-ci-catalog-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
    fn write(&self, path: &str, text: &str) {
        let p = self.0.join(path);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
    }
    fn policy(&self) {
        self.write(
            "scripts/lib/test-tiers.mjs",
            &fs::read_to_string(repo().join("scripts/lib/test-tiers.mjs")).unwrap(),
        );
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let base = std::env::temp_dir();
        assert_eq!(self.0.parent(), Some(base.as_path()));
        assert!(self
            .0
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("bentoo-ci-catalog-"));
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn repo() -> PathBuf {
    if let Some(p) = std::env::var_os("BENTOO_CATALOG_ROOT") {
        return PathBuf::from(p);
    }
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .find(|p| p.join("scripts/lib/test-tiers.mjs").is_file())
        .expect("real repository needed: actual YAML coverage cannot be vacuous")
        .to_path_buf()
}
fn actual() -> &'static Catalog {
    static C: OnceLock<Catalog> = OnceLock::new();
    C.get_or_init(|| load(&repo()).unwrap())
}
fn step(run: &str) -> Step {
    let mut s = actual()
        .steps
        .iter()
        .find(|s| s.setup.is_none() && s.uses.is_none())
        .unwrap()
        .clone();
    s.run = run.into();
    s.scripts = vec!["scripts/test-sync.ts".into()];
    s.job = "validate".into();
    s.needs = vec![];
    s
}

#[test]
fn actual_all_files_rigs_tiers_shards_are_read() {
    let r = check_registration(&repo(), actual().clone()).unwrap();
    assert!(r.passed(), "{:?}", r.failures);
    assert!(r.checks > 2000);
    assert!(r.catalog.files.len() >= 30);
    assert!(r.catalog.jobs.len() >= 66);
    assert!(r.catalog.steps.len() >= 978);
    assert_eq!(r.catalog.used_actions.len(), 14);
    assert!(r.rigs.len() >= 614);
    assert!(r
        .rigs
        .iter()
        .all(|r| r.tier.is_some() && !r.variants.is_empty()));
    assert!(r.shards.len() >= 2);
    assert!(r.shards.iter().all(|s| s.complete));
    assert_eq!(r.rig_tiers.values().sum::<usize>(), r.rigs.len());
    assert_eq!(r.execution_status, "not-run-registration-only");
    assert!(r
        .catalog
        .steps
        .iter()
        .all(|s| s.execution.state == "blocked-not-run"));
    assert!(r
        .catalog
        .jobs
        .iter()
        .any(|j| j.source_id == "native-tools" && j.platform == "windows"));
    assert!(r
        .catalog
        .jobs
        .iter()
        .any(|j| j.source_id == "native-tools" && j.platform == "linux"));
    assert!(r
        .catalog
        .steps
        .iter()
        .any(|s| s.references.iter().any(|p| p.kind == "literal-loop-entry")));
    let json = serde_json::to_value(&r).unwrap();
    assert_eq!(json["execution_status"], "not-run-registration-only");
    assert!(json["catalog"]["tier_policy"]["entries"][0]["tier"].is_string());
}
#[test]
fn missing_rig_reference_unused_action_and_stale_tier_are_negative() {
    let mut c = actual().clone();
    for s in &mut c.steps {
        s.scripts.retain(|p| p != "scripts/test-sync.ts");
    }
    c.unused_actions.push(".github/actions/never-used".into());
    c.steps
        .iter_mut()
        .find(|s| s.setup.is_none())
        .unwrap()
        .references
        .push(ScriptReference {
            path: "scripts/test-nonexistent-catalog-control.ts".into(),
            kind: "node-entry".into(),
        });
    let r = check_registration(&repo(), c).unwrap();
    for code in [
        "unregistered-rig",
        "unused-action",
        "missing-script",
        "stale-tier-entry",
        "rig-tier-total",
    ] {
        assert!(
            r.failures.iter().any(|e| e.code == code),
            "missing negative {code}"
        );
    }
    assert!(!r.passed());
}
#[test]
fn a_missing_or_duplicate_shard_never_passes() {
    let mut c = actual().clone();
    let i = c
        .steps
        .iter()
        .position(|s| s.run.contains("--shard 1/3"))
        .unwrap();
    c.steps[i].run = c.steps[i].run.replace("--shard 1/3", "--shard 2/3");
    let r = check_registration(&repo(), c).unwrap();
    assert!(r.failures.iter().any(|e| e.code == "incomplete-shards"));
}
#[test]
fn workflow_trigger_and_gate_contracts_survive_formal_parsing() {
    let mut c = actual().clone();
    let main = c.files.iter_mut().find(|f| f.path == MAIN).unwrap();
    main.document["on"]["push"]["paths"] = serde_json::json!(["only/**"]);
    let f = c
        .files
        .iter_mut()
        .find(|f| {
            f.document
                .get("jobs")
                .and_then(Value::as_object)
                .is_some_and(|j| j.contains_key("home-ios-swift"))
        })
        .unwrap();
    f.document["jobs"]["home-ios-swift"]["if"] = Value::String("true".into());
    let r = check_registration(&repo(), c).unwrap();
    assert!(r.failures.iter().any(|e| e.code == "required-path-filter"));
    assert!(r.failures.iter().any(|e| e.code == "zone-dependency"));
}
#[test]
fn formal_yaml_handles_anchors_blocks_flow_and_on_as_string() {
    let y=parse_yaml("on: [push, pull_request]\nenv: &base {WORDS: 'yes: no', BOOLEAN: true}\njobs:\n  foo:\n    env:\n      <<: *base\n      EXTRA: 中文😀\n    steps:\n      - run: |\n          # a shell comment\n          echo 'node scripts/test-not-a-registration.ts'\n", "fixture.yml").unwrap();
    assert_eq!(y["on"][0], "push");
    assert_eq!(y["jobs"]["foo"]["env"]["WORDS"], "yes: no");
    assert_eq!(y["jobs"]["foo"]["env"]["BOOLEAN"], true);
    assert!(y["jobs"]["foo"]["steps"][0]["run"]
        .as_str()
        .unwrap()
        .contains("\n"));
    for bad in [
        "a: 1\na: 2",
        "true: 1",
        "a: !custom x",
        "a: .nan",
        "a: 1\n---\nb: 2",
        "a: &x [*x]",
    ] {
        assert!(parse_yaml(bad, "bad.yml").is_err(), "{bad}");
    }
}
#[test]
fn yaml_alias_budgets_are_charged_before_expanding_large_values() {
    let mut input = format!("a: &big '{}'\nb: [", "x".repeat(512 << 10));
    input.push_str(&vec!["*big"; 80].join(","));
    input.push(']');
    assert!(parse_yaml(&input, "aliases.yml")
        .unwrap_err()
        .to_string()
        .contains("budget"));
    let deep = format!("a: {}1{}", "[".repeat(70), "]".repeat(70));
    assert!(parse_yaml(&deep, "deep.yml").is_err());
}
#[test]
fn matrix_exclusion_inclusion_and_capacity() {
    let v = serde_json::json!({"os":["linux","windows"],"version":[1,2],"exclude":[{"os":"windows","version":1}],"include":[{"os":"linux","tool":"clang"},{"os":"macos","version":3}]});
    let out = matrices(Some(&v)).unwrap();
    assert_eq!(out.len(), 4);
    assert!(out
        .iter()
        .filter(|m| m["os"] == "linux")
        .all(|m| m["tool"] == "clang"));
    assert!(out.iter().any(|m| m["os"] == "macos"));
    assert!(matrices(Some(&Value::String(
        "${{ fromJSON(needs.x.outputs.matrix) }}".into()
    )))
    .is_err());
    assert!(matrices(Some(&serde_json::json!({"x":(0..257).collect::<Vec<_>>()}))).is_err());
    let include = matrices(Some(
        &serde_json::json!({"include":[{"os":"linux"},{"os":"windows"}]}),
    ))
    .unwrap();
    assert_eq!(include.len(), 2);
}

#[test]
fn nested_composites_preserve_matrix_inputs_conditions_defaults_env_and_order() {
    let t = Scratch::new();
    t.policy();
    t.write("scripts/test-one.ts", "export const value=1");
    t.write(
        ".github/checks/nested.yaml",
        r#"
env: {WORKFLOW: top}
defaults: {run: {shell: bash, working-directory: scripts}}
jobs:
  nested:
    runs-on: ${{ matrix.os }}
    strategy: {matrix: {os: [ubuntu-latest, windows-latest]}}
    env: {JOB: '${{ matrix.os }}'}
    steps:
      - uses: ./.github/actions/outer
        if: success()
        env: {CALLER: yes}
        with: {target: test-one.ts}
"#,
    );
    t.write(
        ".github/actions/outer/action.yaml",
        r#"
name: outer
inputs: {target: {default: missing.ts}}
runs:
  using: composite
  steps:
    - uses: ./.github/actions/inner
      with: {file: '${{ inputs.target }}'}
      env: {INNER: '${{ matrix.os }}'}
"#,
    );
    t.write(
        ".github/actions/inner/action.yml",
        r#"
name: inner
inputs: {file: {default: missing.ts}}
runs:
  using: composite
  steps:
    - name: exact native inventory
      run: node ${{ inputs.file }}
      env: {FINAL: done}
"#,
    );
    let c = load(&t.0).unwrap();
    assert_eq!(c.jobs.len(), 2);
    assert_eq!(c.steps.len(), 2);
    assert_eq!(c.used_actions.len(), 2);
    assert!(c.diagnostics.is_empty());
    let s = &c.steps[1];
    assert_eq!(s.run, "node test-one.ts");
    assert_eq!(s.wd, "scripts");
    assert_eq!(s.shell.as_deref(), Some("bash"));
    assert_eq!(s.platform, "windows");
    assert_eq!(s.env["WORKFLOW"], "top");
    assert_eq!(s.env["CALLER"], "yes");
    assert_eq!(s.env["JOB"], "windows-latest");
    assert_eq!(s.env["INNER"], "windows-latest");
    assert_eq!(s.origin.len(), 3);
    assert_eq!(s.origin[0].condition.as_deref(), Some("success()"));
    assert_eq!(s.scripts, vec!["scripts/test-one.ts"]);
}
#[test]
fn cycles_missing_unused_and_ambiguous_composites_cannot_credit_tests() {
    let t = Scratch::new();
    t.policy();
    t.write(".github/checks/test.yml","jobs:\n  cycle:\n    steps:\n      - uses: ./.github/actions/loop\n      - uses: ./.github/actions/missing\n");
    t.write(
        ".github/actions/loop/action.yml",
        "runs: {using: composite, steps: [{uses: './.github/actions/loop'}]}",
    );
    t.write(
        ".github/actions/unused/action.yml",
        "runs: {using: composite, steps: []}",
    );
    let c = load(&t.0).unwrap();
    assert!(c.diagnostics.iter().any(|d| d.code == "action-cycle"));
    assert_eq!(c.missing_actions, vec![".github/actions/missing"]);
    assert_eq!(c.unused_actions, vec![".github/actions/unused"]);
    assert!(!c.steps.iter().any(|s| s
        .references
        .iter()
        .any(|r| r.path.starts_with("scripts/test-"))));
    t.write(
        ".github/actions/loop/action.yaml",
        "runs: {using: composite, steps: []}",
    );
    assert!(load(&t.0).unwrap_err().to_string().contains("ambiguous"));
}
#[test]
fn tier_slowest_hit_first_reason_pin_alone_env_and_provider_rules() {
    let p = TierPolicy::parse(
        r#"
export const TIERS=['fast','full','deep'];
export const ENTRIES=[
 {rig:'test-*.ts',tier:'fast',why:'pinned fast original',pin:true,sweepEnv:{X:'first'}},
 {args:/--mutants\b/,tier:'full',why:'first slow reason',alone:true,sweepEnv:{X:'second',Y:'yes'}},
 {job:/^special/,tier:'full',why:'second slow reason',sweepEnv:{X:'third'}}
];
export const SEQUENTIAL_JOBS=[{job:/^ios-/,why:'one simulator'}];
export const RULES=[{needs:'browser',tier:'full',why:'browser fallback'}];
"#,
    )
    .unwrap();
    let mut s = step("node scripts/test-sync.ts --mutants");
    s.job = "special".into();
    let d = p.match_step(&s);
    assert_eq!(d.tier, Tier::Full);
    assert_eq!(d.why, "first slow reason");
    assert!(!d.pin);
    assert!(d.alone);
    assert_eq!(d.sweep_env["X"], "third");
    assert_eq!(d.entries, vec![0, 1, 2]);
    s.scripts.clear();
    s.run = "unknown but not run".into();
    s.job = "other".into();
    s.needs = vec!["browser".into()];
    assert!(p.match_step(&s).rule);
    s.needs.clear();
    assert_eq!(p.match_step(&s).tier, Tier::Fast);
    assert!(Tier::Deep.contains(Tier::Fast));
    assert!(!Tier::Fast.contains(Tier::Full));
    assert_eq!(p.sequential_reason("ios-tests"), Some("one simulator"));
}
#[test]
fn paths_and_unresolved_commands_fail_closed() {
    assert!(normalize(".", "../../outside").is_err());
    assert!(normalize(".", "C:/outside").is_err());
    assert_eq!(
        normalize("dash", "../scripts/test-one.ts").unwrap(),
        "scripts/test-one.ts"
    );
    let t = Scratch::new();
    t.policy();
    t.write(".github/checks/test.yml","jobs:\n  unknown:\n    steps:\n      - run: unicorn --new-mode\n      - run: node scripts/$unknown\n");
    let c = load(&t.0).unwrap();
    assert!(c
        .steps
        .iter()
        .all(|s| s.execution.state == "blocked-not-run"));
    assert!(c.steps[1]
        .execution
        .reasons
        .iter()
        .any(|s| s.contains("dynamic")));
    assert!(c.steps[0].scripts.is_empty());
}

#[test]
fn helper_algorithm_changes_are_not_silently_read_as_old_tiers() {
    let t = Scratch::new();
    t.policy();
    let path = t.0.join("scripts/lib/test-tiers.mjs");
    let source = fs::read_to_string(&path).unwrap();
    fs::write(
        &path,
        source.replace("rank(b.tier) > rank(a.tier)", "rank(b.tier) < rank(a.tier)"),
    )
    .unwrap();
    assert!(TierPolicy::load(&t.0)
        .unwrap_err()
        .to_string()
        .contains("helper algorithm changed"));
}

#[test]
fn a_comment_cannot_register_a_rig() {
    let (refs, _) = scripts::references("echo okay # node scripts/test-fake.ts\n# esbuild scripts/test-comment.mjs\nnode 'scripts/test-real.ts'", ".").unwrap();
    assert_eq!(
        refs.iter()
            .map(|r| r.path.as_str())
            .collect::<BTreeSet<_>>(),
        BTreeSet::from(["scripts/test-real.ts"])
    );
}

#[cfg(any(unix, windows))]
fn directory_link(target: &Path, link: &Path) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, link).unwrap();
    #[cfg(windows)]
    if let Err(error) = std::os::windows::fs::symlink_dir(target, link) {
        // Windows symlink privileges vary. A junction exercises the same
        // ancestor checks and needs no developer-mode privilege. The paths
        // are generated fixtures, quoted after excluding cmd expansions.
        use std::os::windows::process::CommandExt;
        for path in [target, link] {
            assert!(!path.to_string_lossy().contains(['%', '!', '"', '\r', '\n']));
        }
        let output = std::process::Command::new("cmd.exe")
            .args(["/D", "/C"])
            .raw_arg(format!(
                "mklink /J \"{}\" \"{}\"",
                link.display(),
                target.display()
            ))
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "symlink: {error}; junction: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    assert!(fs::symlink_metadata(link).unwrap().file_type().is_symlink());
}

#[test]
#[cfg(any(unix, windows))]
fn ignored_dependency_directory_links_are_never_imported() {
    let t = Scratch::new();
    t.policy();
    t.write("scripts/test-one.ts", "import ts from '../mail/node_modules/typescript/lib/typescript.js'; export const value = 1;");
    t.write(
        ".github/checks/test.yml",
        "jobs:\n  sources:\n    steps:\n      - run: node scripts/test-one.ts\n",
    );
    t.write(
        "fixture-deps/typescript/lib/typescript.js",
        "// PLAYWRIGHT_MODULE is deliberately not part of the source graph",
    );
    fs::create_dir_all(t.0.join("mail")).unwrap();
    directory_link(&t.0.join("fixture-deps"), &t.0.join("mail/node_modules"));
    let c = load(&t.0).unwrap();
    assert_eq!(c.steps.len(), 1);
    assert_eq!(c.steps[0].scripts, vec!["scripts/test-one.ts"]);
    assert!(!c.steps[0].needs.iter().any(|p| p == "browser"));
}

#[test]
#[cfg(any(unix, windows))]
fn actual_source_script_and_action_directory_links_stay_rejected() {
    let t = Scratch::new();
    t.policy();
    t.write("fixture-source/helper.ts", "export const value = 1;");
    t.write("fixture-source/test-linked.ts", "export const value = 2;");
    t.write(
        "scripts/test-one.ts",
        "import {value} from './linked/helper.ts';",
    );
    t.write(
        ".github/checks/test.yml",
        "jobs:\n  sources:\n    steps:\n      - run: node scripts/test-one.ts\n",
    );
    directory_link(&t.0.join("fixture-source"), &t.0.join("scripts/linked"));
    assert!(load(&t.0).unwrap_err().to_string().contains("symlink"));
    // A directly registered script must not gain an exception either.
    t.write(
        ".github/checks/test.yml",
        "jobs:\n  sources:\n    steps:\n      - run: node scripts/linked/test-linked.ts\n",
    );
    assert!(load(&t.0).unwrap_err().to_string().contains("symlink"));
    // Matching is by component, not by a substring in an actual source name.
    directory_link(
        &t.0.join("fixture-source"),
        &t.0.join("scripts/node_modules_source"),
    );
    t.write(".github/checks/test.yml", "jobs:\n  sources:\n    steps:\n      - run: node scripts/node_modules_source/test-linked.ts\n");
    assert!(load(&t.0).unwrap_err().to_string().contains("symlink"));
    // Neither should an action directory: only dependency imports are ignored.
    t.write(
        ".github/checks/test.yml",
        "jobs:\n  sources:\n    steps:\n      - uses: ./.github/actions/linked\n",
    );
    t.write(
        "fixture-action/action.yml",
        "runs: {using: composite, steps: []}",
    );
    fs::create_dir_all(t.0.join(".github/actions")).unwrap();
    directory_link(
        &t.0.join("fixture-action"),
        &t.0.join(".github/actions/linked"),
    );
    assert!(load(&t.0).unwrap_err().to_string().contains("symlink"));
}
