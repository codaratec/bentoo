// SPDX-License-Identifier: MIT
use super::*;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};
struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let root = std::env::temp_dir().canonicalize().unwrap().join(format!(
            "bentoo-affected-tests-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        Self(root)
    }
    fn write(&self, path: &str, text: &str) {
        let file = self.0.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }
    fn git(&self, args: &[&str]) -> String {
        String::from_utf8(tree::git(&self.0, args).unwrap())
            .unwrap()
            .trim()
            .into()
    }
    fn commit(&self, message: &str) -> String {
        self.git(&["add", "-A"]);
        self.git(&[
            "-c",
            "user.name=Test User",
            "-c",
            "user.email=test@example.invalid",
            "commit",
            "-qm",
            message,
        ]);
        tree::commit(&self.0, "HEAD").unwrap()
    }
    fn fixture() -> (Self, String) {
        let s = Self::new();
        s.git(&["init", "-q", "-b", "main"]);
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        for file in [
            "scripts/lib/test-tiers.mjs",
            "scripts/lib/check-plan.mjs",
            "scripts/check.mjs",
        ] {
            s.write(file, &fs::read_to_string(repo.join(file)).unwrap());
        }
        for(file,text)in [
            ("kernel/src/a.ts","export const a=1\n"),("kernel/src/b.ts","export const b=2\n"),("kernel/src/c.ts","import {a} from './a.ts'\nexport const c=a\n"),
            ("slides/src/main.ts","import {c} from '../../kernel/src/c.ts';const why='docs/notes.md'\n"),("slides/package-lock.json","{}\n"),("docs/notes.md","notes\n"),
            ("scripts/test-imports.ts","import {a} from '../kernel/src/a.ts'\n"),("scripts/test-far.ts","import {c} from '../kernel/src/c.ts'\n"),
            ("scripts/test-reads.mjs","readFileSync(new URL('../kernel/src/b.ts',import.meta.url))\n"),("scripts/test-joined.mjs","const f=join(root,'kernel','src','b.ts')\n"),
            ("scripts/test-shell.mjs","const shell='../slides/dist-single/Bento_Slides.bento.html'\n"),("scripts/test-bundled.ts","import {b} from '../kernel/src/b.ts'\n"),
            ("scripts/test-lonely.ts","// background: 'docs/notes.md'\nconsole.log('reads nothing')\n"),("scripts/test-thing-mutants.ts","import './test-imports.ts'\n"),
            ("scripts/test-ui-browser.mjs","const {chromium}=await import(process.env.PLAYWRIGHT_MODULE||'playwright');const s='../slides/dist-single/Bento_Slides.bento.html'\n"),("scripts/shell-gate.mjs","export const gate=1\n"),
        ]{s.write(file,text);}
        s.write(".github/actions/validate-x/action.yml",r#"name: validate-x
runs:
  using: composite
  steps:
    - name: Install
      working-directory: slides
      run: npm ci
    - name: Build
      working-directory: slides
      run: npm run build:single
    - name: imports
      run: node scripts/test-imports.ts
    - name: far
      run: node scripts/test-far.ts
    - name: reads
      run: node scripts/test-reads.mjs
    - name: joined
      run: node scripts/test-joined.mjs
    - name: shell
      run: node scripts/test-shell.mjs
    - name: bundled
      run: |
        slides/node_modules/.bin/esbuild scripts/test-bundled.ts --bundle --outfile="$RUNNER_TEMP/b.mjs"
        node "$RUNNER_TEMP/b.mjs"
    - name: lonely
      run: node scripts/test-lonely.ts
    - name: mutants
      run: node scripts/test-thing-mutants.ts
    - name: gate
      run: node scripts/shell-gate.mjs slides/dist-single/Bento_Slides.bento.html
"#);
        s.write(
            ".github/checks/ci-full.yml",
            r#"name: CI (full)
jobs:
  validate-builds:
    runs-on: ubuntu-latest
    steps:
      - uses: ./.github/actions/validate-x
  x-browser:
    runs-on: ubuntu-latest
    steps:
      - run: node scripts/test-ui-browser.mjs
"#,
        );
        let base = s.commit("base");
        (s, base)
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let parent = std::env::temp_dir().canonicalize().unwrap();
        if self.0.parent() == Some(parent.as_path())
            && self
                .0
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("bentoo-affected-tests-")
        {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}
fn by<'a>(plan: &'a Plan, name: &str) -> &'a PlannedStep {
    plan.rigs.iter().find(|s| s.step.name == name).unwrap()
}
#[test]
fn posix_normalization_never_escapes_or_reinterprets_windows_paths() {
    assert_eq!(normalize("./a/../b/c"), Some("b/c".into()));
    for p in [
        "../escape",
        "/absolute",
        "C:/drive",
        "a\\b",
        "a/../../escape",
    ] {
        assert_eq!(normalize(p), None);
    }
}
#[test]
fn original_import_text_join_shell_and_comment_rows() {
    let (s, base) = Scratch::fixture();
    s.write("kernel/src/a.ts", "export const a=3\n");
    let p = plan_for(&s.0, &base, None).unwrap();
    assert_eq!(by(&p, "imports").distance, Some(1));
    assert_eq!(by(&p, "far").distance, Some(2));
    assert_eq!(by(&p, "lonely").distance, None);
    assert_eq!(by(&p, "reads").distance, None);
    assert!(by(&p, "shell").distance.is_some_and(|d| d >= 2));
    assert!(by(&p, "shell").step.needs.contains(&"build:slides".into()));
    assert_eq!(p.want_builds, vec!["slides"]);
    s.git(&["restore", "kernel/src/a.ts"]);
    s.write("kernel/src/b.ts", "export const b=9\n");
    let p = plan_for(&s.0, &base, None).unwrap();
    assert_eq!(by(&p, "reads").distance, Some(1));
    assert_eq!(by(&p, "joined").distance, Some(1));
    assert_eq!(by(&p, "bundled").distance, Some(1));
    assert!(by(&p, "bundled")
        .step
        .scripts
        .contains(&"scripts/test-bundled.ts".into()));
    assert_eq!(by(&p, "shell").distance, None);
    s.git(&["restore", "kernel/src/b.ts"]);
    s.write("docs/notes.md", "more\n");
    let p = plan_for(&s.0, &base, None).unwrap();
    assert!(p.rigs.iter().all(|r| r.distance.is_none()));
    assert!(p.want_builds.is_empty());
    assert_eq!(p.unread, vec!["docs/notes.md"]);
    s.git(&["restore", "docs/notes.md"]);
    s.write("scripts/test-lonely.ts", "console.log('changed')\n");
    let p = plan_for(&s.0, &base, None).unwrap();
    assert_eq!(by(&p, "lonely").distance, Some(0));
}
#[test]
fn ci_changed_definition_and_historical_tree_use_the_right_bytes() {
    let (s, base) = Scratch::fixture();
    let file = s.0.join(".github/actions/validate-x/action.yml");
    let changed = fs::read_to_string(&file).unwrap().replace(
        "node scripts/test-lonely.ts",
        "node --no-warnings scripts/test-lonely.ts",
    );
    fs::write(file, changed).unwrap();
    let head = s.commit("changed definition");
    let p = plan_for(&s.0, &base, Some(&head)).unwrap();
    assert_eq!(by(&p, "lonely").distance, Some(0));
    assert_eq!(by(&p, "imports").distance, None);
    s.write("kernel/src/a.ts", "UNCOMMITTED OUTSIDE HISTORICAL TREE\n");
    let h = plan_for(&s.0, &base, Some(&head)).unwrap();
    assert_eq!(p.source_view_sha256, h.source_view_sha256);
    assert_eq!(p.changed, h.changed);
    let p = plan_for(&s.0, &base, None).unwrap();
    assert_eq!(by(&p, "imports").distance, Some(1));
}
#[test]
fn original_tier_shell_key_and_release_tag_rows() {
    let (s, base) = Scratch::fixture();
    let p = plan_for(&s.0, &base, None).unwrap();
    assert!(!by(&p, "shell").shell_keyed());
    assert!(by(&p, "shell")
        .key_files()
        .contains_key("slides/src/main.ts"));
    let ui = p
        .rigs
        .iter()
        .find(|s| {
            s.step
                .scripts
                .contains(&"scripts/test-ui-browser.mjs".into())
        })
        .unwrap();
    assert!(ui.shell_keyed());
    assert!(!ui.key_files().contains_key("slides/src/main.ts"));
    assert_eq!(
        by(&p, "mutants").step.tier.tier,
        ci_catalog::tier::Tier::Full
    );
    assert!(by(&p, "gate").step.tier.pin);
    s.git(&["tag", "v1.0.0", &base]);
    s.git(&["tag", "v1.10.0", &base]);
    s.git(&["tag", "spaces-v0.1.0", &base]);
    s.write("docs/notes.md", "release\n");
    let rel = s.commit("release");
    s.git(&["tag", "v1.11.0", &rel]);
    assert_eq!(
        previous_tag(&s.0, "slides", &rel).unwrap().as_deref(),
        Some("v1.10.0")
    );
    assert_eq!(
        previous_tag(&s.0, "spaces", &rel).unwrap().as_deref(),
        Some("spaces-v0.1.0")
    );
    assert_eq!(previous_tag(&s.0, "dash", &rel).unwrap(), None);
}
#[test]
fn staged_unstaged_untracked_rename_delete_and_ignore_are_reported() {
    let (s, base) = Scratch::fixture();
    s.write(".gitignore", "ignored/\n");
    s.write("ignored/not-read.ts", "ignored\n");
    s.write("untracked.txt", "new\n");
    s.git(&["mv", "kernel/src/a.ts", "kernel/src/renamed.ts"]);
    s.write("kernel/src/b.ts", "unstaged\n");
    let files = changed_files(&s.0, &base, None).unwrap();
    for f in [
        ".gitignore",
        "kernel/src/a.ts",
        "kernel/src/renamed.ts",
        "kernel/src/b.ts",
        "untracked.txt",
    ] {
        assert!(files.contains(&f.into()), "{f}: {files:?}");
    }
    assert!(!files.iter().any(|f| f.starts_with("ignored/")));
    let view = TreeView::load(&s.0, None).unwrap();
    assert!(!view.files.contains(&"kernel/src/a.ts".into()));
    assert!(view.files.contains(&"kernel/src/renamed.ts".into()));
    let p = plan_for(&s.0, &base, None).unwrap();
    assert!(p.deleted_ghosts.contains(&"kernel/src/a.ts".into()));
    assert_eq!(
        by(&p, "imports").distance,
        Some(1),
        "deleting a dependency must conservatively select its reader"
    );
}
#[test]
fn native_app_rust_and_shared_builder_inputs_trigger_independent_builds() {
    let (s, _) = Scratch::fixture();
    s.write("runtime/apps/form/src/lib.rs", "pub fn a(){}\n");
    s.write("runtime/core/src/lib.rs", "pub fn c(){}\n");
    s.write("tools/bentoo-cli/src/recipe.rs", "// recipe\n");
    let base = s.commit("native sources");
    s.write("runtime/apps/form/src/lib.rs", "pub fn a(){ let _=1;}\n");
    let p = plan_for(&s.0, &base, None).unwrap();
    assert_eq!(p.want_builds, vec!["form"]);
    assert!(p.builds["form"].contains_key("runtime/apps/form/src/lib.rs"));
    assert!(!p.builds["slides"].contains_key("runtime/apps/form/src/lib.rs"));
    s.git(&["restore", "runtime/apps/form/src/lib.rs"]);
    s.write("runtime/core/src/lib.rs", "pub fn c(){ let _=1;}\n");
    let p = plan_for(&s.0, &base, None).unwrap();
    assert_eq!(p.want_builds.len(), 8);
    assert!(p
        .builds
        .values()
        .all(|b| b.contains_key("runtime/core/src/lib.rs")));
    s.git(&["restore", "runtime/core/src/lib.rs"]);
    s.write("tools/bentoo-cli/src/recipe.rs", "// new recipe\n");
    let p = plan_for(&s.0, &base, None).unwrap();
    assert_eq!(p.want_builds.len(), 8);
    s.git(&["restore", "tools/bentoo-cli/src/recipe.rs"]);
    s.write("tools/bentoo-cli/worker-tools.lock.json", "{}\n");
    let p = plan_for(&s.0, &base, None).unwrap();
    assert_eq!(p.want_builds.len(), 8);
    assert!(p
        .builds
        .values()
        .all(|inputs| inputs.contains_key("tools/bentoo-cli/worker-tools.lock.json")));
}
#[test]
fn base_is_explicit_or_origin_merge_base_never_an_unrelated_guess() {
    let (s, base) = Scratch::fixture();
    assert!(base_for(&s.0, None, "HEAD").is_err());
    s.git(&["update-ref", "refs/remotes/origin/main", &base]);
    s.write("docs/notes.md", "new\n");
    let head = s.commit("head");
    let implicit = base_for(&s.0, None, &head).unwrap();
    assert_eq!(implicit.sha, base);
    assert!(implicit.how.starts_with("merge-base"));
    assert_eq!(base_for(&s.0, Some(&base), &head).unwrap().sha, base);
    s.git(&["checkout", "--orphan", "unrelated"]);
    s.git(&["rm", "-rf", "."]);
    s.write("unrelated", "other\n");
    let unrelated = s.commit("unrelated");
    assert!(base_for(&s.0, Some(&base), &unrelated).is_err());
}
#[test]
fn shallow_history_refuses_implicit_base_but_accepts_present_explicit_commit() {
    let (s, _) = Scratch::fixture();
    s.write("docs/notes.md", "second\n");
    s.commit("second");
    let dest = Scratch::new();
    let url = reqwest::Url::from_directory_path(&s.0).unwrap();
    tree::git(
        &s.0,
        &[
            "-c",
            "protocol.file.allow=always",
            "clone",
            "--depth",
            "1",
            url.as_str(),
            dest.0.to_str().unwrap().trim_start_matches(r"\\?\"),
        ],
    )
    .unwrap();
    let head = tree::commit(&dest.0, "HEAD").unwrap();
    let error = base_for(&dest.0, None, "HEAD").unwrap_err().to_string();
    assert!(error.contains("SHALLOW"));
    let exact = base_for(&dest.0, Some(&head), "HEAD").unwrap();
    assert!(exact.shallow);
    assert_eq!(exact.sha, head);
}
#[test]
fn graph_handles_cycles_extensions_directories_bares_and_utf16_literal_limits() {
    let mut files=BTreeMap::from([
        ("kernel/a.ts".into(),b"import './b.js'\nexport * from './b.js'".to_vec()),("kernel/b.ts".into(),b"import './a.ts'".to_vec()),
        ("scripts/read.mjs".into(),b"const a='kernel/a.ts';const dir='kernel/';require('playwright/sub');import('@scope/pkg/deep');const f=join(root,'kernel','b.ts')".to_vec()),
        ("kernel/a.json".into(),b"{}".to_vec()),("data/only.txt".into(),b"body".to_vec()),
    ]);
    files.insert(
        "scripts/edge.mjs".into(),
        format!("const x='{}';", "😀".repeat(121)).into_bytes(),
    );
    let graph = graph::Graph::build(&TreeView::new(files, None).unwrap()).unwrap();
    let mut reach = ReadMap::new();
    graph.reach_each(&["kernel/a.ts".into()], 0, &mut reach);
    assert_eq!(reach["kernel/b.ts"], 1);
    assert_eq!(reach.len(), 2);
    assert!(graph.edges["scripts/read.mjs"].contains("kernel/"));
    assert!(graph.bare["scripts/read.mjs"].contains("playwright"));
    assert!(graph.bare["scripts/read.mjs"].contains("@scope/pkg"));
    assert!(!graph
        .import_closure(&["scripts/read.mjs".into()], "scripts/")
        .contains("kernel/a.ts"));
}
#[test]
fn helper_algorithm_drift_fails_before_any_selection() {
    let (s, base) = Scratch::fixture();
    let path = s.0.join("scripts/lib/check-plan.mjs");
    fs::write(path, "export const wrong = 1\n").unwrap();
    assert!(plan_for(&s.0, &base, None)
        .unwrap_err()
        .to_string()
        .contains("affected planner changed"));
}

#[test]
fn selection_keeps_pins_near_reads_platform_tiers_and_budget_accounting() {
    let (s, base) = Scratch::fixture();
    let mut plan = plan_for(&s.0, &base, None).unwrap();
    plan.want_builds = vec!["slides".into()];
    for r in &mut plan.rigs {
        r.distance = None;
        r.via = None;
    }
    for (name, d) in [
        ("imports", 1),
        ("far", 3),
        ("gate", 10),
        ("mutants", 1),
        ("reads", 1),
        ("joined", 1),
    ] {
        let r = plan.rigs.iter_mut().find(|r| r.step.name == name).unwrap();
        r.distance = Some(d);
        r.via = Some("kernel/src/a.ts".into());
    }
    plan.rigs
        .iter_mut()
        .find(|r| r.step.name == "reads")
        .unwrap()
        .step
        .platform = "windows".into();
    let joined = plan
        .rigs
        .iter_mut()
        .find(|r| r.step.name == "joined")
        .unwrap();
    joined.builds = vec!["dash".into()];
    let options = SelectionOptions {
        platform: "linux".into(),
        workers: 1,
        budget_seconds: 0.,
        ..Default::default()
    };
    let selection = select(&plan, &options).unwrap();
    let chosen: Vec<_> = selection
        .chosen
        .iter()
        .map(|c| c.step_id.as_str())
        .collect();
    assert!(chosen.contains(&by(&plan, "imports").step.id.as_str()));
    assert!(chosen.contains(&by(&plan, "gate").step.id.as_str()));
    assert!(!chosen.contains(&by(&plan, "far").step.id.as_str()));
    assert!(selection
        .left
        .iter()
        .any(|r| r.step_id == by(&plan, "far").step.id && r.reason.contains("budget")));
    assert!(selection
        .left
        .iter()
        .any(|r| r.step_id == by(&plan, "mutants").step.id && r.reason.starts_with("full tier")));
    assert!(selection
        .left
        .iter()
        .any(|r| r.step_id == by(&plan, "reads").step.id && r.reason.contains("windows runner")));
    assert!(
        selection
            .left
            .iter()
            .any(|r| r.step_id == by(&plan, "joined").step.id
                && r.reason.contains("does not rebuild"))
    );
    assert!(selection.chosen.iter().all(|c| c.always));
    assert_eq!(selection.builds, vec!["slides"]);
    let gate = selection
        .chosen
        .iter()
        .find(|c| c.step_id == by(&plan, "gate").step.id)
        .unwrap();
    assert!(gate.needs.contains(&"build:slides".into()));
    assert!(gate.needs.contains(&"install:slides".into()));
    let mut enough = options.clone();
    enough.budget_seconds = 6.;
    let chosen = select(&plan, &enough).unwrap();
    assert!(chosen
        .chosen
        .iter()
        .any(|c| c.step_id == by(&plan, "far").step.id && !c.always));
    assert_eq!(chosen.estimated_budget_seconds, 6.);
    for bad in [
        SelectionOptions {
            workers: 0,
            ..options.clone()
        },
        SelectionOptions {
            budget_seconds: f64::NAN,
            ..options.clone()
        },
        SelectionOptions {
            platform: "guess".into(),
            ..options.clone()
        },
    ] {
        assert!(select(&plan, &bad).is_err());
    }
}

#[test]
fn full_release_selection_retains_job_providers_deep_and_explicit_scope() {
    let (s, base) = Scratch::fixture();
    let mut plan = plan_for(&s.0, &base, None).unwrap();
    for r in &mut plan.rigs {
        r.distance = Some(1);
        r.via = Some("changed".into());
    }
    let deep = plan.rigs.iter_mut().find(|r| r.step.name == "far").unwrap();
    deep.step.tier.tier = ci_catalog::tier::Tier::Deep;
    deep.step.tier.why = "requires another toolchain".into();
    let full = select(
        &plan,
        &SelectionOptions {
            mode: Mode::Full,
            only: vec!["imports".into()],
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(full.chosen.len(), 1);
    assert_eq!(full.chosen[0].step_id, by(&plan, "imports").step.id);
    assert!(full.chosen[0].needs.contains(&"build:slides".into()));
    let release = select(
        &plan,
        &SelectionOptions {
            mode: Mode::Release,
            platform: "linux".into(),
            ..Default::default()
        },
    )
    .unwrap();
    assert!(release
        .left
        .iter()
        .any(|l| l.step_id == by(&plan, "far").step.id && l.reason.starts_with("deep tier")));
    assert!(release.chosen.iter().all(|r| r.always));
    let deep = select(
        &plan,
        &SelectionOptions {
            mode: Mode::Release,
            platform: "linux".into(),
            deep: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert!(deep
        .chosen
        .iter()
        .any(|l| l.step_id == by(&plan, "far").step.id));
}

#[test]
fn ci_shell_condition_setup_and_reordering_are_semantic_changes() {
    let (s, base) = Scratch::fixture();
    let path = s.0.join(".github/actions/validate-x/action.yml");
    let original = fs::read_to_string(&path).unwrap();
    for changed in [original.replace("- name: lonely","- if: always()\n      shell: pwsh\n      name: lonely"),original.replace("run: npm ci","run: npm ci --no-audit"),original.replace("    - name: imports\n      run: node scripts/test-imports.ts\n    - name: far\n      run: node scripts/test-far.ts","    - name: far\n      run: node scripts/test-far.ts\n    - name: imports\n      run: node scripts/test-imports.ts")]{
        fs::write(&path,&changed).unwrap();let p=plan_for(&s.0,&base,None).unwrap();
        if changed.contains("shell: pwsh"){assert_eq!(by(&p,"lonely").distance,Some(0));assert_eq!(by(&p,"imports").distance,None);}
        else{assert_eq!(by(&p,"imports").distance,Some(0));}
    }
}

#[test]
fn unreadable_base_catalog_marks_every_current_command_as_changed() {
    let (s, _) = Scratch::fixture();
    let file = s.0.join(".github/checks/ci-full.yml");
    let valid = fs::read_to_string(&file).unwrap();
    fs::write(&file, "jobs: [broken\n").unwrap();
    let bad = s.commit("unreadable historical catalog");
    fs::write(&file, valid).unwrap();
    let p = plan_for(&s.0, &bad, None).unwrap();
    assert!(p.base_catalog_fallback.is_some());
    assert!(p.rigs.iter().all(|s| s.distance == Some(0)));
}

#[test]
fn audited_native_commands_are_supplemental_without_erasing_shell_env_platform() {
    for whitespace in ['\u{a0}', '\u{b}', '\u{c}'] {
        assert!(native_command(&format!(
            "tools/bentoo-cli/target/release/bentoo test-scripts{whitespace}--all"
        ))
        .is_none());
        assert!(native_command(&format!(
            "{whitespace}tools/bentoo-cli/target/release/bentoo test-scripts --all"
        ))
        .is_none());
    }
    let (s, base) = Scratch::fixture();
    s.write(
        ".github/workflows/ci.yml",
        r#"name: native
jobs:
  native-tools:
    runs-on: ${{ matrix.os }}
    strategy:
      matrix:
        os: [ubuntu-latest, windows-latest]
    steps:
      - name: original pure rigs
        shell: bash
        env:
          REVIEW_CONTEXT: retained
        run: tools/bentoo-cli/target/release/bentoo test-scripts --all
      - run: tools/bentoo-cli/target/release/bentoo.exe test-runtime --all
      - run: tools/bentoo-cli/target/release/bentoo ci-catalog --check
      - run: tools/bentoo-cli/target/release/bentoo schema --check
      - run: tools/bentoo-cli/target/release/bentoo test-scripts --all; echo extra
      - uses: actions/setup-node@v4
"#,
    );
    let p = plan_for(&s.0, &base, None).unwrap();
    let native = p
        .rigs
        .iter()
        .filter(|r| r.native_supplemental)
        .collect::<Vec<_>>();
    assert_eq!(native.len(), 8);
    let source_count = TreeView::load(&s.0, None).unwrap().files.len();
    for r in &native {
        assert_eq!(r.reads.len(), source_count);
        assert!(r.reads.values().all(|d| *d == 1));
        assert!(r.source_keyed);
        assert_eq!(r.distance, Some(0));
        assert!(!r.step.run.contains("echo extra"));
    }
    let scripts = native
        .iter()
        .filter(|r| r.step.name == "original pure rigs")
        .collect::<Vec<_>>();
    assert_eq!(scripts.len(), 2);
    assert!(scripts
        .iter()
        .all(|r| r.step.shell.as_deref() == Some("bash")
            && r.step.env["REVIEW_CONTEXT"] == "retained"
            && r.builds.len() == 8));
    assert!(scripts.iter().any(|r| r.step.platform == "windows"));
    assert!(scripts.iter().any(|r| r.step.platform == "linux"));
    let full = select(
        &p,
        &SelectionOptions {
            mode: Mode::Full,
            only: vec!["original pure rigs".into()],
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(full.chosen.len(), 2);
    assert!(full
        .chosen
        .iter()
        .all(|c| c.needs.iter().filter(|p| p.starts_with("build:")).count() == 8));
}

#[test]
fn original_cargo_ci_steps_reach_supplemental_plan_with_all_context_retained() {
    let (scratch, base) = Scratch::fixture();
    scratch.write(
        ".github/workflows/ci.yml",
        r#"name: original-native-cargo
jobs:
  native-tools:
    runs-on: ${{ matrix.os }}
    strategy:
      matrix:
        os: [ubuntu-latest, windows-latest]
    env:
      CARGO_BUILD_JOBS: '1'
    steps:
      - name: original Cargo model parser
        shell: bash
        run: cargo test --locked --manifest-path tools/bentoo-cli/Cargo.toml --bin bentoo model_keys -- --include-ignored --test-threads=1
      - name: original Cargo inventory
        run: cargo test --locked --manifest-path tools/bentoo-cli/Cargo.toml --test native_site_inventory -- --ignored --test-threads=1
      - name: original guarded Cargo
        if: runner.os == 'Windows'
        env:
          RUSTFLAGS: --cfg unapproved
        run: cargo test --locked --manifest-path tools/bentoo-cli/Cargo.toml --bin bentoo model_keys -- --include-ignored --test-threads=1
      - name: unreviewed filter
        run: cargo test --locked --manifest-path tools/bentoo-cli/Cargo.toml --bin bentoo unreviewed -- --include-ignored --test-threads=1
      - name: original composite lint
        run: |
          cargo test --locked --manifest-path tools/bentoo-cli/Cargo.toml
          cargo clippy --locked --manifest-path tools/bentoo-cli/Cargo.toml --all-targets -- -Dwarnings
      - name: inline environment
        run: CARGO_BUILD_JOBS=1 cargo test --locked --manifest-path tools/bentoo-cli/Cargo.toml
"#,
    );
    let plan = plan_for(&scratch.0, &base, None).unwrap();
    let native = plan
        .rigs
        .iter()
        .filter(|rig| rig.native_supplemental)
        .collect::<Vec<_>>();
    assert_eq!(native.len(), 6);
    let source_count = TreeView::load(&scratch.0, None).unwrap().files.len();
    for rig in &native {
        assert!(!rig.step.legacy_catalog);
        assert!(rig.source_keyed);
        assert_eq!(rig.reads.len(), source_count);
        assert_eq!(rig.step.env["CARGO_BUILD_JOBS"], "1");
        assert!(!matches!(
            rig.step.name.as_str(),
            "unreviewed filter" | "original composite lint" | "inline environment"
        ));
    }
    let guarded = native
        .iter()
        .filter(|rig| rig.step.name == "original guarded Cargo")
        .collect::<Vec<_>>();
    assert_eq!(guarded.len(), 2);
    assert!(
        guarded
            .iter()
            .all(|rig| rig.step.condition.is_some()
                && rig.step.env["RUSTFLAGS"] == "--cfg unapproved")
    );
    assert!(native.iter().any(|rig| rig.step.platform == "windows"));
    assert!(native.iter().any(|rig| rig.step.platform == "linux"));
    let selected = select(
        &plan,
        &SelectionOptions {
            mode: Mode::Full,
            only: vec!["original Cargo model parser".into()],
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(selected.chosen.len(), 2);
    for bad in [
        "cargo test --manifest-path tools/bentoo-cli/Cargo.toml",
        "cargo test --locked --manifest-path tools/bentoo-cli/Cargo.toml; echo extra",
        "cargo test --locked --manifest-path tools/bentoo-cli/Cargo.toml -- --skip expensive",
        "cargo test --locked --manifest-path tools/bentoo-cli/Cargo.toml\ncargo fmt --check",
    ] {
        assert!(native_command(bad).is_none(), "{bad}");
    }
}

#[test]
fn actual_ci_full_cargo_gate_classifier_keeps_five_phases_and_excludes_node_guard() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let catalog = crate::ci_catalog::load(&root).unwrap();
    let lines=[
        "cargo fmt --manifest-path tools/bentoo-cli/Cargo.toml --check",
        "cargo test --locked --manifest-path tools/bentoo-cli/Cargo.toml -- --test-threads=2",
        "cargo test --locked --manifest-path tools/bentoo-cli/Cargo.toml release_artifacts -- --include-ignored",
        "cargo clippy --locked --manifest-path tools/bentoo-cli/Cargo.toml --all-targets -- -Dwarnings",
        "cargo test --locked --manifest-path runtime/Cargo.toml --workspace",
    ];
    let complete = lines.join("\n");
    let cores = catalog
        .steps
        .iter()
        .filter(|step| !step.legacy_catalog && step.name == "Native tool tests and lint")
        .collect::<Vec<_>>();
    assert_eq!(cores.len(), 2);
    for core in cores {
        assert_eq!(core.run.replace("\r\n", "\n").trim(), complete);
        assert_eq!(native_command(&core.run), Some("rust-gates"));
    }
    let guards = catalog
        .steps
        .iter()
        .filter(|step| !step.legacy_catalog && step.name == "Assert the Node denial fixture")
        .collect::<Vec<_>>();
    assert_eq!(guards.len(), 2);
    for guard in guards {
        assert!(
            native_command(&guard.run).is_none(),
            "a shell-based Node denial assertion is not a native Cargo proof"
        );
    }
    for standalone in [lines[0], lines[3], lines[4]] {
        assert_eq!(native_command(standalone), Some("rust-gates"));
    }
    for (args, kind) in [
        ("test-scripts --all", "test-scripts"),
        ("test-runtime --all", "test-runtime"),
        ("ci-catalog --check", "ci-catalog"),
        ("schema --check", "schema"),
    ] {
        assert_eq!(
            native_command(&format!("tools/bentoo-cli/target/release/bentoo {args}")),
            Some(kind)
        );
    }
    for omitted in 0..lines.len() {
        let partial = lines
            .iter()
            .enumerate()
            .filter(|(index, _)| *index != omitted)
            .map(|(_, line)| *line)
            .collect::<Vec<_>>()
            .join("\n");
        assert!(
            native_command(&partial).is_none(),
            "omitting original phase {omitted} cannot retain whole-core credit"
        );
    }
    for mutant in [
        format!("{complete}\nnode --version"),
        format!("if node --version; then exit 1; fi\n{complete}"),
        format!("{complete}\ntrue"),
        complete.replace("--test-threads=2", "--test-threads=1"),
        complete.replace("--all-targets", "--bin bentoo"),
        complete.replace("cargo fmt", "CARGO_BUILD_JOBS=1 cargo fmt"),
    ] {
        assert!(native_command(&mutant).is_none(), "{mutant}");
    }
}

#[test]
fn whole_cargo_gate_supplemental_scope_binds_every_source_and_retains_guard_context() {
    let (scratch, base) = Scratch::fixture();
    let body=[
        "cargo fmt --manifest-path tools/bentoo-cli/Cargo.toml --check",
        "cargo test --locked --manifest-path tools/bentoo-cli/Cargo.toml -- --test-threads=2",
        "cargo test --locked --manifest-path tools/bentoo-cli/Cargo.toml release_artifacts -- --include-ignored",
        "cargo clippy --locked --manifest-path tools/bentoo-cli/Cargo.toml --all-targets -- -Dwarnings",
        "cargo test --locked --manifest-path runtime/Cargo.toml --workspace",
    ].iter().map(|line|format!("          {line}\n")).collect::<String>();
    scratch.write(
        ".github/workflows/ci.yml",
        &format!(
            r#"name: complete-native-core
jobs:
  native-tools:
    runs-on: ${{{{ matrix.os }}}}
    strategy:
      matrix:
        os: [ubuntu-latest, windows-latest]
    env:
      CARGO_BUILD_JOBS: '1'
    steps:
      - name: whole five-phase core
        shell: bash
        run: |
{body}      - name: guarded full core
        if: runner.os == 'Windows'
        shell: pwsh
        working-directory: tools/bentoo-cli
        env:
          RUSTFLAGS: --cfg unapproved
        run: |
{body}      - name: unreviewed extended core
        run: |
{body}          echo extra
      - name: Node denial shell guard
        run: if node --version; then echo 'fixture failed'; exit 1; fi
"#
        ),
    );
    let plan = plan_for(&scratch.0, &base, None).unwrap();
    let native = plan
        .rigs
        .iter()
        .filter(|rig| rig.native_supplemental)
        .collect::<Vec<_>>();
    assert_eq!(native.len(), 4);
    let source_count = TreeView::load(&scratch.0, None).unwrap().files.len();
    for rig in &native {
        assert!(rig.source_keyed);
        assert_eq!(rig.reads.len(), source_count);
        assert_eq!(rig.own_reads, rig.reads);
        assert!(rig.reads.values().all(|distance| *distance == 1));
        assert!(rig.builds.is_empty());
        assert_eq!(rig.distance, Some(0));
        assert!(matches!(
            rig.step.name.as_str(),
            "whole five-phase core" | "guarded full core"
        ));
    }
    let guarded = native
        .iter()
        .filter(|rig| rig.step.name == "guarded full core")
        .collect::<Vec<_>>();
    assert_eq!(guarded.len(), 2);
    for rig in guarded {
        assert_eq!(rig.step.shell.as_deref(), Some("pwsh"));
        assert_eq!(
            rig.step.condition.as_deref(),
            Some("runner.os == 'Windows'")
        );
        assert_eq!(rig.step.wd, "tools/bentoo-cli");
        assert_eq!(rig.step.env["RUSTFLAGS"], "--cfg unapproved");
        assert_eq!(rig.step.env["CARGO_BUILD_JOBS"], "1");
    }
    let selected = select(
        &plan,
        &SelectionOptions {
            mode: Mode::Full,
            only: vec!["whole five-phase core".into()],
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(selected.chosen.len(), 2);
    assert!(native.iter().any(|rig| rig.step.platform == "linux"));
    assert!(native.iter().any(|rig| rig.step.platform == "windows"));
}
