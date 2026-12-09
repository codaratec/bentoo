// SPDX-License-Identifier: MIT
use super::*;
use crate::ci_catalog::{self, tier::TierDecision};
use std::process::Command;
fn git_program() -> PathBuf {
    std::env::var_os("BENTOO_GIT").map_or_else(
        || {
            if cfg!(windows) {
                PathBuf::from("C:/softwares/Git/cmd/git.exe")
            } else {
                PathBuf::from("git")
            }
        },
        PathBuf::from,
    )
}
fn git(root: &Path, args: &[&str]) -> String {
    String::from_utf8(evidence::git(root, &git_program(), args).unwrap())
        .unwrap()
        .trim()
        .into()
}
fn repository() -> evidence::Temp {
    let temp = evidence::Temp::new().unwrap();
    git(&temp.path, &["init", "--quiet"]);
    git(&temp.path, &["config", "core.autocrlf", "false"]);
    fs::write(
        temp.path.join(".gitignore"),
        "ignored/\ntools/bentoo-cli/.cache/\n",
    )
    .unwrap();
    fs::write(temp.path.join("source.ts"), "original source\n").unwrap();
    git(&temp.path, &["add", "."]);
    git(
        &temp.path,
        &[
            "-c",
            "user.name=fixture",
            "-c",
            "user.email=fixture@example.invalid",
            "commit",
            "--quiet",
            "-m",
            "fixture",
        ],
    );
    temp
}
pub(super) fn step(run: &str) -> Step {
    Step {
        id: "fixture#1".into(),
        legacy_id: "fixture#1".into(),
        file: ".github/checks/fixture.yml".into(),
        job_key: "fixture-job".into(),
        job: "fixture-job".into(),
        name: "fixture native regression".into(),
        run: run.into(),
        env: serde_json::Map::new(),
        wd: ".".into(),
        shell: Some("bash".into()),
        uses: None,
        with: Value::Null,
        condition: None,
        origin: vec![],
        raw: json!({"run":run}),
        platform: here().into(),
        legacy_catalog: true,
        setup: None,
        scripts: vec![],
        references: vec![],
        needs: vec![],
        job_providers: vec![],
        signature: format!("{:x}", Sha256::digest(run)),
        tier: TierDecision::default(),
        execution: ci_catalog::BlockedExecution {
            state: "blocked-not-run",
            reasons: vec![],
        },
    }
}
fn catalog(steps: Vec<Step>) -> Catalog {
    Catalog {
        files: vec![],
        jobs: vec![],
        steps,
        used_actions: vec![],
        unused_actions: vec![],
        missing_actions: vec![],
        diagnostics: vec![],
        tier_policy: ci_catalog::tier::TierPolicy {
            entries: vec![],
            rules: vec![],
            sequential_jobs: vec![],
        },
    }
}
fn item(id: &str, job: &str, alone: bool, sequential: bool, estimate: u64) -> Item {
    let mut step = step("node scripts/test-type-math.ts");
    step.id = id.into();
    step.job_key = job.into();
    step.tier.alone = alone;
    Item {
        step,
        invocation: None,
        needs: vec![],
        blocked: vec![],
        why: "fixture".into(),
        always: true,
        sequential,
        estimate_ms: estimate,
        memory_mb: 32,
    }
}
#[test]
fn exact_commands_never_credit_partial_shells_or_variants() {
    for source in crate::script_tests::available_sources() {
        let (native, blocked) = translate(&step(&format!("node {source}")), Mode::Affected);
        assert!(native.is_some(), "{source}");
        assert!(blocked.is_empty(), "{source}: {blocked:?}");
    }
    for run in [
        "node scripts/test-type-math.ts && node scripts/test-missing.ts",
        "node scripts/test-type-math.ts; true",
        "TZ=Europe/Paris node scripts/test-type-math.ts",
        "for tz in UTC Asia/Tokyo; do TZ=$tz node scripts/test-spaces-calc.ts; done",
        "node scripts/test-type-math.ts --mutants",
        "node scripts/test-type-math.ts > /dev/null",
        "node scripts/test-type-math.ts\nnode scripts/test-type-layout.ts",
        "node -e 'process.exit(0)'",
        "node scripts/test-unknown.ts",
        "npm test",
        "node $(echo scripts/test-type-math.ts)",
        "node\u{a0}scripts/test-type-math.ts",
        "node\u{b}scripts/test-type-math.ts",
        "node\u{c}scripts/test-type-math.ts",
        "\u{a0}node scripts/test-type-math.ts",
        "tools/bentoo-cli/target/release/bentoo test-scripts\u{c}--all",
    ] {
        let (native, blocked) = translate(&step(run), Mode::Affected);
        assert!(native.is_none(), "{run}");
        assert!(!blocked.is_empty(), "{run}");
    }
    for (key, value) in [
        ("TZ", "Europe/Paris"),
        ("SEEDS", "500"),
        ("BENTO_BROWSER", "firefox"),
        ("CI", "true"),
    ] {
        let mut st = step("node scripts/test-type-math.ts");
        st.env.insert(key.into(), json!(value));
        assert!(!translate(&st, Mode::Affected).1.is_empty());
    }
    let mut utc = step("node scripts/test-spaces-calc.ts");
    utc.env.insert("TZ".into(), json!("UTC"));
    assert!(translate(&utc, Mode::Affected).1.is_empty());
    utc.tier.sweep_env.insert("SEEDS".into(), "2".into());
    assert!(translate(&utc, Mode::Affected).1.is_empty());
    assert!(!translate(&utc, Mode::Full).1.is_empty());
    utc.condition = Some("success()".into());
    assert!(!translate(&utc, Mode::Affected).1.is_empty());
    let mut wd = step("node ../scripts/test-type-math.ts");
    wd.wd = "type".into();
    assert_eq!(
        translate(&wd, Mode::Affected).0.unwrap().args,
        ["test-scripts", "--test", "type-math"]
    );
}

#[test]
fn native_ci_commands_are_explicit_and_keep_variant_guards() {
    let root = repository();
    let options = Options {
        git: git_program(),
        dry_run: true,
        ..Options::default()
    };
    let mut st = step("tools/bentoo-cli/target/release/bentoo test-scripts --all");
    st.legacy_catalog = false;
    let p = plan(&root.path, &catalog(vec![st.clone()]), &options).unwrap();
    assert_eq!(p.items.len(), 1);
    assert!(p.items[0].blocked.is_empty());
    assert!(p.items[0].needs.iter().any(|p| p == "native-tools"));
    for command in [
        "tools/bentoo-cli/target/release/bentoo test-scripts --all --test type-math",
        "tools/bentoo-cli/target/release/bentoo test-scripts --all && node other.ts",
        "tools/bentoo-cli/target/release/bentoo sign-release --key secret",
    ] {
        let mut bad = st.clone();
        bad.run = command.into();
        let p = plan(&root.path, &catalog(vec![bad]), &options).unwrap();
        assert!(p.items.is_empty() && !p.diagnostics.is_empty());
    }
    st.env.insert("SEEDS".into(), json!(99));
    let p = plan(&root.path, &catalog(vec![st]), &options).unwrap();
    assert!(!p.items[0].blocked.is_empty());
    assert!(translate_tokens(
        &step("node scripts/build-schema.mjs --check"),
        &[
            "node".into(),
            "scripts/build-schema.mjs".into(),
            "--check".into()
        ]
    )
    .is_some());
}

#[test]
fn model_keys_mapping_keeps_the_complete_check_only_contract() {
    let original = step("node scripts/build-modelkeys.mjs --check");
    let (mapped, blocked) = translate(&original, Mode::Affected);
    assert!(blocked.is_empty());
    assert_eq!(mapped.unwrap().args, ["model-keys", "--check"]);
    assert_eq!(
        native_regression_command(&["model-keys", "--check"]),
        Some("model-keys")
    );
    for command in [
        "node scripts/build-modelkeys.mjs",
        "node scripts/build-modelkeys.mjs --check --out other.ts",
        "node scripts/build-modelkeys.mjs --check && node other.ts",
    ] {
        assert!(
            translate(&step(command), Mode::Affected).0.is_none(),
            "{command}"
        );
    }
    let mut variant = original;
    variant.env.insert("MODEL".into(), json!("other.ts"));
    assert!(!translate(&variant, Mode::Affected).1.is_empty());
    assert!(native_regression_command(&["model-keys", "--out", "file.ts"]).is_none());
}

#[test]
fn exact_whole_cargo_tests_keep_target_scope_and_refuse_composite_credit() {
    let st=step("cargo test --locked --manifest-path tools/bentoo-cli/Cargo.toml --bin bentoo model_keys -- --include-ignored --test-threads=1");
    let (mapped, blocked) = translate(&st, Mode::Affected);
    assert!(blocked.is_empty());
    assert_eq!(
        mapped.unwrap().args,
        ["rust-tests", "--suite", "model-keys", "--json"]
    );
    for run in ["cargo test --manifest-path tools/bentoo-cli/Cargo.toml --bin bentoo model_keys", "cargo test --locked --manifest-path tools/bentoo-cli/Cargo.toml --bin bentoo model_keys -- --ignored", "cargo test --locked --manifest-path tools/bentoo-cli/Cargo.toml\ncargo clippy --locked --manifest-path tools/bentoo-cli/Cargo.toml", "cargo test --locked --manifest-path tools/bentoo-cli/Cargo.toml --test native_site_host -- --include-ignored && node other.ts"]{assert!(translate(&step(run),Mode::Affected).0.is_none(),"{run}");}
    let mut modified = st;
    modified
        .env
        .insert("RUSTFLAGS".into(), json!("--cfg skipped"));
    assert!(!translate(&modified, Mode::Full).1.is_empty());
    assert_eq!(
        provider_invocation("rust-tests:cli").is_some(),
        cfg!(windows)
    );
}

#[test]
fn source_file_commands_keep_original_path_providers_and_variant_guards() {
    for (run, wd, name) in [
        (
            "node scripts/test-slides-accent-contrast.ts",
            ".",
            "slides-accent-contrast",
        ),
        ("node ../scripts/test-type-theme.mjs", "type", "type-theme"),
    ] {
        let mut original = step(run);
        original.wd = wd.into();
        let (mapped, blocked) = translate(&original, Mode::Affected);
        assert!(blocked.is_empty(), "{blocked:?}");
        assert_eq!(mapped.unwrap().args, ["test-source-files", "--test", name]);
        original.env.insert("STRICT".into(), json!("1"));
        assert!(!translate(&original, Mode::Full).1.is_empty());
    }
    let root = repository();
    let options = Options {
        git: git_program(),
        dry_run: true,
        ..Options::default()
    };
    let mut native = step("tools/bentoo-cli/target/release/bentoo test-source-files --all");
    native.legacy_catalog = false;
    let planned = plan(&root.path, &catalog(vec![native]), &options).unwrap();
    assert!(planned.items[0]
        .needs
        .iter()
        .any(|need| need == "native-tools"));
    for command in [
        "node scripts/test-slides-accent-contrast.ts --extra",
        "node scripts/test-no-registered-source.ts",
        "tools/bentoo-cli/target/release/bentoo test-source-files --all --root other",
        "tools/bentoo-cli/target/release/bentoo test-source-files --test unknown",
    ] {
        assert!(
            translate(&step(command), Mode::Affected).0.is_none(),
            "{command}"
        );
    }
}
#[test]
fn shell_gate_mapping_preserves_original_relative_target_and_refuses_other_outputs() {
    let mut local = step("node ../scripts/shell-gate.mjs dist-single/Bento_Slides.bento.html");
    local.wd = "slides".into();
    let (invocation, blocked) = translate(&local, Mode::Affected);
    assert!(blocked.is_empty(), "{blocked:?}");
    assert_eq!(
        invocation.unwrap().args,
        ["shell-gate", "dist-single/Bento_Slides.bento.html"]
    );
    for command in [
        "node scripts/shell-gate.mjs slides/dist-sealtest/Bento_Slides.bento.html",
        "node scripts/shell-gate.mjs ../outside.html",
        "node scripts/shell-gate.mjs slides/dist-single/Bento_Slides.bento.html --json",
        "node scripts/shell-gate.mjs slides/dist-single/Bento_Slides.bento.html; true",
    ] {
        assert!(
            translate(&step(command), Mode::Full).0.is_none(),
            "{command}"
        );
    }
}

#[test]
fn home_checked_configuration_is_finite_and_retains_runner_guards() {
    let command = "tools/bentoo-cli/target/release/bentoo home-web-build --dev --library-origin http://127.0.0.1:5310 --frame-origin http://localhost:5311 --check";
    let (mapped, blocked) = translate(&step(command), Mode::Full);
    assert!(blocked.is_empty(), "{blocked:?}");
    assert_eq!(mapped.unwrap().kind, "native-regression-command");
    let mut guarded = step(command);
    guarded
        .env
        .insert("ESBUILD".into(), json!("another-compiler"));
    assert!(!translate(&guarded, Mode::Full).1.is_empty());
    guarded.env.clear();
    guarded.condition = Some("success()".into());
    assert!(!translate(&guarded, Mode::Full).1.is_empty());
    guarded.condition = None;
    guarded.wd = "home/web".into();
    assert!(translate(&guarded, Mode::Full).0.is_none());
    for changed in [
        command.replace(" --check", ""),
        command.replace("localhost:5311", "127.0.0.1:5311"),
        format!("{command} --out another-tree"),
        format!("{command} --history outside.json"),
        format!("{command} --live"),
        format!("{command}; true"),
    ] {
        assert!(
            translate(&step(&changed), Mode::Full).0.is_none(),
            "{changed}"
        );
    }
    let root = repository();
    let mut supplemental = step(command);
    supplemental.legacy_catalog = false;
    let planned = plan(
        &root.path,
        &catalog(vec![supplemental]),
        &Options {
            git: git_program(),
            dry_run: true,
            ..Options::default()
        },
    )
    .unwrap();
    assert!(planned.items[0]
        .needs
        .iter()
        .any(|name| name == "native-tools"));
}
#[test]
fn compiled_recipe_reader_uses_the_exact_builder_fingerprint() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    assert_eq!(
        evidence::current_recipe(&root).unwrap(),
        env!("BENTOO_COMPILED_RECIPE")
    );
}

#[test]
fn real_ci_original_cargo_ids_reach_execution_plan_without_composite_or_context_credit() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut catalog = crate::ci_catalog::load(&root).unwrap();
    let original = "cargo test --locked --manifest-path tools/bentoo-cli/Cargo.toml --bin bentoo model_keys -- --include-ignored --test-threads=1";
    let cargo = catalog
        .steps
        .iter()
        .filter(|step| !step.legacy_catalog && step.run.trim() == original)
        .cloned()
        .collect::<Vec<_>>();
    assert_eq!(
        cargo.len(),
        2,
        "actual native CI matrix lost the original Cargo command"
    );
    let composite = catalog
        .steps
        .iter()
        .filter(|step| !step.legacy_catalog && step.name == "Native tool tests and lint")
        .cloned()
        .collect::<Vec<_>>();
    assert_eq!(composite.len(), 2);
    let complete_gate = ci_core_gate_lines().join("\n");
    for gate in &composite {
        assert_eq!(
            gate.run.replace("\r\n", "\n").trim(),
            complete_gate,
            "the actual native CI gate must retain every original phase in order"
        );
    }
    let node_guards = catalog
        .steps
        .iter()
        .filter(|step| !step.legacy_catalog && step.name == "Assert the Node denial fixture")
        .cloned()
        .collect::<Vec<_>>();
    assert_eq!(
        node_guards.len(),
        2,
        "the Node denial assertion remains a distinct unsupported shell step"
    );
    assert!(node_guards.iter().all(|guard|guard.run.trim()=="if node --version; then echo \"the Node denial fixture did not take effect\"; exit 1; fi"));
    let mut requested = cargo.clone();
    requested.extend(composite.iter().cloned());
    requested.extend(node_guards.iter().cloned());
    for (suffix, env, condition, shell) in [
        ("env", true, false, false),
        ("condition", false, true, false),
        ("shell", false, false, true),
    ] {
        let mut guarded = cargo[0].clone();
        guarded.id.push_str(&format!("-unapproved-{suffix}"));
        if env {
            guarded
                .env
                .insert("RUSTFLAGS".into(), json!("--cfg unapproved"));
        }
        if condition {
            guarded.condition = Some("runner.os == 'unreviewed'".into());
        }
        if shell {
            guarded.shell = Some("pwsh".into());
        }
        catalog.steps.push(guarded.clone());
        requested.push(guarded);
    }
    let planned = plan(
        &root,
        &catalog,
        &Options {
            git: git_program(),
            selected: Some(
                requested
                    .iter()
                    .map(|step| SelectionItem {
                        step_id: step.id.clone(),
                        why: "actual original Cargo CI reachability".into(),
                        always: true,
                        needs: step.needs.clone(),
                    })
                    .collect(),
            ),
            dry_run: true,
            ..Options::default()
        },
    )
    .unwrap();
    for step in &cargo {
        let item = planned
            .items
            .iter()
            .find(|item| item.step.id == step.id)
            .unwrap();
        let invocation = item.invocation.as_ref().unwrap();
        assert_eq!(invocation.kind, "native-cargo-test-contract");
        assert_eq!(
            invocation.args,
            ["rust-tests", "--suite", "model-keys", "--json"]
        );
        if step.platform == here() && cfg!(windows) {
            assert!(item.blocked.is_empty(), "{:?}", item.blocked);
        }
        if step.platform != here() {
            assert!(item.blocked.iter().any(|reason| reason.contains("runner")));
        }
        if !cfg!(windows) {
            assert!(item
                .blocked
                .iter()
                .any(|reason| reason.contains("Unix nested Cargo/test process groups")));
        }
    }
    for step in &composite {
        let item = planned
            .items
            .iter()
            .find(|item| item.step.id == step.id)
            .unwrap();
        let invocation = item.invocation.as_ref().unwrap();
        assert_eq!(invocation.kind, "native-cargo-gate-contract");
        assert_eq!(
            invocation.args,
            ["rust-gates", "--suite", "ci-core", "--json"]
        );
        assert!(item.needs.iter().any(|provider| provider == "native-tools"));
        if step.platform == here() && cfg!(windows) {
            assert!(item.blocked.is_empty(), "{:?}", item.blocked);
        }
        if step.platform != here() {
            assert!(item.blocked.iter().any(|reason| reason.contains("runner")));
        }
        if !cfg!(windows) {
            assert!(item
                .blocked
                .iter()
                .any(|reason| reason.contains("Unix nested Cargo/test process groups")));
        }
    }
    for guard in &node_guards {
        assert!(
            !planned.items.iter().any(|item| item.step.id == guard.id),
            "a Node trap check cannot receive native Cargo gate credit"
        );
        assert!(planned
            .diagnostics
            .iter()
            .any(|note| note.contains(&guard.id)));
    }
    for (suffix, expected_reason) in [
        ("env", "environment variant RUSTFLAGS"),
        ("condition", "conditional execution"),
        ("shell", "shell wrapper"),
    ] {
        let item = planned
            .items
            .iter()
            .find(|item| item.step.id.ends_with(&format!("-unapproved-{suffix}")))
            .unwrap();
        assert!(
            item.blocked
                .iter()
                .any(|reason| reason.contains(expected_reason)),
            "{suffix} guard was erased: {:?}",
            item.blocked
        );
    }
}

fn ci_core_gate_lines() -> [&'static str; 5] {
    [
        "cargo fmt --manifest-path tools/bentoo-cli/Cargo.toml --check",
        "cargo test --locked --manifest-path tools/bentoo-cli/Cargo.toml -- --test-threads=2",
        "cargo test --locked --manifest-path tools/bentoo-cli/Cargo.toml release_artifacts -- --include-ignored",
        "cargo clippy --locked --manifest-path tools/bentoo-cli/Cargo.toml --all-targets -- -Dwarnings",
        "cargo test --locked --manifest-path runtime/Cargo.toml --workspace",
    ]
}

#[test]
fn whole_native_cargo_gates_have_four_finite_suites_and_preserve_every_context_guard() {
    let lines = ci_core_gate_lines();
    let complete = lines.join("\n");
    for (run, suite) in [
        (complete.as_str(), "ci-core"),
        (lines[0], "cli-fmt"),
        (lines[3], "cli-clippy"),
        (lines[4], "runtime"),
    ] {
        let original = step(run);
        let (invocation, blocked) = translate(&original, Mode::Affected);
        assert!(blocked.is_empty(), "{run}: {blocked:?}");
        let invocation = invocation.unwrap();
        assert_eq!(invocation.kind, "native-cargo-gate-contract");
        assert_eq!(invocation.args, ["rust-gates", "--suite", suite, "--json"]);
        assert_eq!(
            native_regression_command(&["rust-gates", "--suite", suite, "--json"]),
            Some("rust-gates")
        );
        for (mut variant, reason) in [
            (
                {
                    let mut st = original.clone();
                    st.env.insert("RUSTFLAGS".into(), json!("--cfg extra"));
                    st
                },
                "environment variant RUSTFLAGS",
            ),
            (
                {
                    let mut st = original.clone();
                    st.condition = Some("always()".into());
                    st
                },
                "conditional execution",
            ),
            (
                {
                    let mut st = original.clone();
                    st.shell = Some("pwsh".into());
                    st
                },
                "shell wrapper",
            ),
            (
                {
                    let mut st = original.clone();
                    st.platform = if here() == "windows" {
                        "linux"
                    } else {
                        "windows"
                    }
                    .into();
                    st
                },
                "runner",
            ),
        ] {
            // These contexts must remain visible even though the command body
            // itself has a reviewed whole-gate translation.
            variant.legacy_catalog = false;
            let (mapped, blocked) = translate(&variant, Mode::Affected);
            assert!(mapped.is_some());
            assert!(
                blocked.iter().any(|message| message.contains(reason)),
                "{suite}: {reason}: {blocked:?}"
            );
        }
        let mut wrong_directory = original;
        wrong_directory.wd = "tools/bentoo-cli".into();
        assert!(translate(&wrong_directory, Mode::Affected).0.is_none());
    }
    for omitted in 0..lines.len() {
        let partial = lines
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != omitted)
            .map(|(_, line)| *line)
            .collect::<Vec<_>>()
            .join("\n");
        assert!(
            translate(&step(&partial), Mode::Affected).0.is_none(),
            "missing phase {omitted} received whole-gate credit"
        );
    }
    let mut reversed = lines;
    reversed.swap(1, 2);
    for mutant in [
        reversed.join("\n"),
        format!("{complete}\nnode --version"),
        format!("if node --version; then exit 1; fi\n{complete}"),
        format!("{complete}\ntrue"),
        complete.replace("--test-threads=2", "--test-threads=1"),
        complete.replace("--include-ignored", "--ignored"),
        complete.replace("--all-targets", "--bin bentoo"),
        complete.replace("--workspace", "--lib"),
        complete.replace("cargo fmt", "CARGO_BUILD_JOBS=1 cargo fmt"),
        complete.replace("\ncargo", "; cargo"),
    ] {
        assert!(
            translate(&step(&mutant), Mode::Affected).0.is_none(),
            "unreviewed gate mutation: {mutant}"
        );
    }
    for args in [
        vec!["rust-gates", "--suite", "unknown", "--json"],
        vec!["rust-gates", "--suite", "ci-core", "--json", "--json"],
        vec!["rust-gates", "--suite", "ci-core", "--skip", "runtime"],
        vec!["rust-gates", "--suite", "ci-core", "--root", "elsewhere"],
    ] {
        assert!(native_regression_command(&args).is_none(), "{args:?}");
    }
}

#[test]
fn nested_rust_test_provider_is_only_admitted_with_windows_tree_ownership() {
    assert_eq!(
        provider_invocation("rust-tests:cli").is_some(),
        cfg!(windows)
    );
    // The boundary is specific to nested Cargo/libtest supervision; normal
    // providers retain their existing native/platform contracts.
    assert!(provider_invocation("native-tools").is_some());
}
#[test]
fn dry_run_is_explicitly_unexecuted_and_unknown_or_empty_selection_fails_closed() {
    let root = repository();
    let mut options = Options {
        git: git_program(),
        dry_run: true,
        ..Options::default()
    };
    let input = catalog(vec![step("node scripts/test-type-math.ts"), {
        let mut x = step("node scripts/test-unknown.ts");
        x.id = "unknown".into();
        x
    }]);
    let p = plan(&root.path, &input, &options).unwrap();
    let r = run(&root.path, &p, &options).unwrap();
    assert!(!r.ok && !r.complete && !r.release_eligible && r.dry_run);
    assert_eq!(r.results[0].status, Status::Planned);
    assert_eq!(r.results[1].status, Status::Blocked);
    assert!(r.logs.is_none());
    options.selected = Some(vec![SelectionItem {
        step_id: "absent".into(),
        why: "fixture".into(),
        always: true,
        needs: vec![],
    }]);
    let p = plan(&root.path, &input, &options).unwrap();
    assert!(!p.diagnostics.is_empty());
    assert!(!run(&root.path, &p, &options).unwrap().ok);
    options.selected = Some(vec![]);
    assert!(!plan(&root.path, &input, &options)
        .unwrap()
        .diagnostics
        .is_empty());
    options.selected = Some(vec![
        SelectionItem {
            step_id: "fixture#1".into(),
            why: "a".into(),
            always: true,
            needs: vec![],
        },
        SelectionItem {
            step_id: "fixture#1".into(),
            why: "b".into(),
            always: true,
            needs: vec![],
        },
    ]);
    assert!(plan(&root.path, &input, &options).is_err());
}
#[test]
fn provider_and_platform_requirements_remain_visible_and_block_unknown_runtime() {
    let root = repository();
    let options = Options {
        git: git_program(),
        dry_run: true,
        ..Options::default()
    };
    let mut st = step("node scripts/test-type-math.ts");
    st.needs = vec!["jsdom".into(), "build:type".into()];
    let p = plan(&root.path, &catalog(vec![st]), &options).unwrap();
    assert!(p.items[0].needs.contains(&"build:type".into()));
    assert!(p.items[0].needs.contains(&"native-tools".into()));
    assert!(p.items[0].blocked.iter().any(|s| s.contains("jsdom")));
    for good in ["build:slides", "install:type", "native-tools"] {
        assert!(provider_invocation(good).is_some());
    }
    for bad in [
        "sealtest:slides",
        "build:../../x",
        "install:unknown",
        "jsdom",
        "npm",
    ] {
        assert!(provider_invocation(bad).is_none());
    }
}
#[test]
fn current_bytes_and_actual_copied_bytes_bind_the_isolated_clone() {
    let temp = repository();
    let initial = evidence::snapshot(&temp.path, &git_program()).unwrap();
    let stage = evidence::Stage::create(&temp.path, &initial, &git_program()).unwrap();
    assert_eq!(
        fs::read(stage.root.join("source.ts")).unwrap(),
        b"original source\n"
    );
    fs::write(temp.path.join("source.ts"), "temporary authored edit").unwrap();
    assert!(evidence::Stage::create(&temp.path, &initial, &git_program()).is_err());
    assert_ne!(
        initial,
        evidence::snapshot(&temp.path, &git_program()).unwrap()
    );
    fs::write(temp.path.join("source.ts"), "original source\n").unwrap();
    assert_eq!(
        initial,
        evidence::snapshot(&temp.path, &git_program()).unwrap()
    );
    // The child reads the sealed bytes even when the authored tree changes
    // and is restored during execution, which closes the old ABA cache hole.
    fs::write(temp.path.join("source.ts"), "changed while worker runs").unwrap();
    assert_eq!(
        fs::read(stage.root.join("source.ts")).unwrap(),
        b"original source\n"
    );
    fs::write(temp.path.join("source.ts"), "original source\n").unwrap();
    fs::write(temp.path.join("new.ts"), "untracked source").unwrap();
    assert_ne!(
        initial,
        evidence::snapshot(&temp.path, &git_program()).unwrap()
    );
    fs::create_dir(temp.path.join("ignored")).unwrap();
    fs::write(temp.path.join("ignored/ignored.txt"), "not source").unwrap();
    let a = evidence::snapshot(&temp.path, &git_program()).unwrap();
    fs::write(temp.path.join("ignored/ignored.txt"), "changed ignored").unwrap();
    assert_eq!(a, evidence::snapshot(&temp.path, &git_program()).unwrap());
}
#[test]
fn source_changes_between_plan_and_run_and_plan_tampering_are_rejected() {
    let temp = repository();
    let options = Options {
        git: git_program(),
        dry_run: true,
        ..Options::default()
    };
    let input = catalog(vec![step("node scripts/test-type-math.ts")]);
    let mut p = plan(&temp.path, &input, &options).unwrap();
    p.items[0].step.run.push_str(" && true");
    assert!(run(&temp.path, &p, &options).is_err());
    let p = plan(&temp.path, &input, &options).unwrap();
    fs::write(temp.path.join("source.ts"), "changed").unwrap();
    assert!(run(&temp.path, &p, &options).is_err());
}
#[test]
fn full_release_and_alone_groups_preserve_job_and_sequential_order() {
    let items = vec![
        item("a1", "a", false, false, 5),
        item("b1", "b", false, false, 50),
        item("a2", "a", true, false, 10),
        item("c1", "c", false, true, 30),
        item("c2", "c", false, true, 25),
    ];
    let ids = |g: Vec<Vec<&Item>>| {
        g.into_iter()
            .map(|g| g.into_iter().map(|i| i.step.id.clone()).collect::<Vec<_>>())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        ids(groups(&items, Mode::Full)),
        vec![vec!["a1", "a2"], vec!["b1"], vec!["c1", "c2"]]
    );
    assert_eq!(
        ids(groups(&items, Mode::Release)),
        vec![vec!["c1", "c2"], vec!["b1"], vec!["a2"], vec!["a1"]]
    );
    assert_eq!(
        ids(groups(&items, Mode::Affected)),
        vec![vec!["a1"], vec!["b1"], vec!["a2"], vec!["c1"], vec!["c2"]]
    );
    let (normal, alone) = lanes(&items, Mode::Full);
    assert_eq!(ids(normal), vec![vec!["a1"], vec!["b1"], vec!["c1", "c2"]]);
    assert_eq!(ids(alone), vec![vec!["a2"]]);
    let (_, alone) = lanes(&items, Mode::Affected);
    assert!(alone.is_empty());
}
fn probe(mode: &str, timeout: u64, cancel: Arc<AtomicBool>) -> (process::Outcome, String) {
    let temp = evidence::Temp::new().unwrap();
    let log = temp.path.join("output.log");
    let env = BTreeMap::from([
        ("BENTOO_RUNNER_PROBE".into(), mode.into()),
        ("BENTO_MUTANT_ANCHORS".into(), "1".into()),
    ]);
    let args = vec![
        "--exact".into(),
        "check_runner::tests::native_child_probe".into(),
        "--nocapture".into(),
    ];
    let result = process::execute(
        &std::env::current_exe().unwrap(),
        &args,
        &temp.path,
        &env,
        &log,
        timeout,
        &cancel,
    )
    .unwrap();
    let text = fs::read_to_string(log).unwrap();
    (result, text)
}
#[test]
fn native_child_probe() {
    let Ok(mode) = std::env::var("BENTOO_RUNNER_PROBE") else {
        return;
    };
    assert!(std::env::var_os("BENTO_MUTANT_ANCHORS").is_none());
    match mode.as_str() {
        "pass" => println!("ordinary native checks passed"),
        "fail" => std::process::exit(7),
        "skip" => println!("SKIP native prerequisite absent"),
        "subject" => println!("ok subject that is skipped remains an assertion"),
        "sleep" => thread::sleep(Duration::from_secs(30)),
        "spam" => {
            let block = "x".repeat(8192);
            for _ in 0..2200 {
                println!("{block}");
            }
        }
        "descendant" => {
            let child = Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "check_runner::tests::native_child_probe",
                    "--nocapture",
                ])
                .env("BENTOO_RUNNER_PROBE", "sleep")
                .spawn()
                .unwrap();
            std::mem::forget(child);
            std::process::exit(0);
        }
        _ => panic!("unknown probe mode"),
    }
}
#[test]
fn real_native_child_exit_output_skip_timeout_and_cancellation_are_observed() {
    for (mode, status) in [
        ("pass", Status::Passed),
        ("fail", Status::Failed),
        ("skip", Status::Skipped),
        ("subject", Status::Passed),
        ("spam", Status::Failed),
    ] {
        let (result, _) = probe(mode, 10_000, Arc::new(AtomicBool::new(false)));
        assert_eq!(result.status, status, "{mode}: {}", result.note);
    }
    let (result, _) = probe("sleep", 150, Arc::new(AtomicBool::new(false)));
    assert_eq!(result.status, Status::TimedOut);
    assert!(result.ms < 3000);
    let cancel = Arc::new(AtomicBool::new(false));
    let setter = cancel.clone();
    let thread = thread::spawn(move || {
        thread::sleep(Duration::from_millis(100));
        setter.store(true, Ordering::Release);
    });
    let (result, _) = probe("sleep", 10_000, cancel);
    thread.join().unwrap();
    assert_eq!(result.status, Status::Cancelled);
    assert!(result.ms < 3000);
    let (result, _) = probe("descendant", 3000, Arc::new(AtomicBool::new(false)));
    assert_eq!(result.status, Status::Passed);
    assert!(
        result.ms < 3000,
        "descendant pipes must not hold the runner open"
    );
}
fn report() -> RunReport {
    RunReport {
        format: 1,
        mode: Mode::Full,
        scope: "all".into(),
        base: None,
        commit: "a".repeat(40),
        source_sha256: "a".repeat(64),
        staged_source_sha256: "b".repeat(64),
        staged_artifacts_sha256: "c".repeat(64),
        generated_inputs: BTreeMap::new(),
        definition_sha256: "d".repeat(64),
        executable_sha256: "e".repeat(64),
        recipe_sha256: "f".repeat(64),
        environment_sha256: "0".repeat(64),
        started_unix_ms: 1,
        milliseconds: 1,
        dry_run: false,
        ok: true,
        complete: true,
        release_eligible: false,
        cache_policy: "no-pass-reuse".into(),
        jobs: 1,
        memory_mb: 128,
        providers: vec![],
        results: vec![],
        omitted: vec![],
        diagnostics: vec![],
        logs: None,
    }
}
#[test]
fn sweep_receipts_never_promote_dry_partial_failed_or_wrong_identity_proofs() {
    let temp = evidence::Temp::new().unwrap();
    let mut r = report();
    let mut result = entry(
        &item("one", "a", false, false, 1),
        Status::Passed,
        String::new(),
    );
    result.key = "a".repeat(64);
    result.log_sha256 = Some("b".repeat(64));
    r.results.push(result);
    assert!(!sweep::valid_release_proof(&r, &r.commit, None));
    r.release_eligible = true;
    assert!(sweep::valid_release_proof(&r, &r.commit, None));
    for kind in ["dry", "partial", "flaky", "blocked", "identity"] {
        let mut bad = r.clone();
        match kind {
            "dry" => bad.dry_run = true,
            "partial" => bad.omitted.push("not-run".into()),
            "flaky" => bad.results[0].flaky = true,
            "blocked" => bad.results[0].status = Status::Blocked,
            _ => bad.commit = "b".repeat(40),
        }
        assert!(!sweep::valid_release_proof(&bad, &r.commit, None), "{kind}");
    }
    r.release_eligible = false;
    let path = sweep::remember(&temp.path, &r).unwrap();
    assert!(path.exists());
    assert!(!sweep::is_green(&temp.path, &r.commit, None).unwrap());
    assert!(sweep::remember(&temp.path, &r).is_err());
    let mut bad = r.clone();
    bad.commit = "b".repeat(40);
    fs::write(&path, serde_json::to_vec(&bad).unwrap()).unwrap();
    assert!(sweep::read_result(&temp.path, &r.commit, "all").is_err());
    assert!(sweep::result_file(&temp.path, "../../x", "all").is_err());
    assert!(sweep::result_file(&temp.path, &r.commit, "release-../../x").is_err());
    let found = sweep::bisect(&["c1".into(), "c2".into(), "c3".into()], |s| Ok(s >= "c2")).unwrap();
    assert_eq!(found.sha, "c2");
    assert!(sweep::bisect(&[], |_| Ok(true)).is_err());
    assert!(sweep::bisect(&["c1".into()], |_| Ok(false)).is_err());
}
#[test]
fn complete_release_sweep_receipt_authorizes_the_release_gate() {
    let temp = evidence::Temp::new().unwrap();
    let mut r = report();
    r.mode = Mode::Release;
    r.scope = "release-slides".into();
    r.base = Some("v1.2.3".into());
    r.release_eligible = true;
    let mut result = entry(
        &item("one", "a", false, false, 1),
        Status::Passed,
        String::new(),
    );
    result.key = "a".repeat(64);
    result.log_sha256 = Some("b".repeat(64));
    r.results.push(result);
    assert!(sweep::valid_release_proof(&r, &r.commit, Some("slides")));
    let path = sweep::remember(&temp.path, &r).unwrap();
    assert!(path.exists());
    assert!(sweep::is_green(&temp.path, &r.commit, Some("slides")).unwrap());
    assert!(!sweep::is_green(&temp.path, &r.commit, Some("dash")).unwrap());
}
