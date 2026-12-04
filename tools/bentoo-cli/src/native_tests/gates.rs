// SPDX-License-Identifier: MIT
//! Finite whole Cargo gates; no shell interpreter or partial compound credit.
use super::*;
use gate_tools::{GateTools, Tool};
mod clippy;
mod config;
#[cfg(test)]
mod tests;
pub(super) const CORE_LINES: &[&str] = &[
    "cargo fmt --manifest-path tools/bentoo-cli/Cargo.toml --check",
    "cargo test --locked --manifest-path tools/bentoo-cli/Cargo.toml -- --test-threads=2",
    "cargo test --locked --manifest-path tools/bentoo-cli/Cargo.toml release_artifacts -- --include-ignored",
    "cargo clippy --locked --manifest-path tools/bentoo-cli/Cargo.toml --all-targets -- -Dwarnings",
    "cargo test --locked --manifest-path runtime/Cargo.toml --workspace",
];
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Suite {
    Fmt,
    Clippy,
    Runtime,
    Core,
}
impl Suite {
    fn parse(s: &str) -> Option<Self> {
        match s {
            "cli-fmt" => Some(Self::Fmt),
            "cli-clippy" => Some(Self::Clippy),
            "runtime" => Some(Self::Runtime),
            "ci-core" => Some(Self::Core),
            _ => None,
        }
    }
    fn id(self) -> &'static str {
        match self {
            Self::Fmt => "cli-fmt",
            Self::Clippy => "cli-clippy",
            Self::Runtime => "runtime",
            Self::Core => "ci-core",
        }
    }
    fn tools(self) -> Vec<Tool> {
        match self {
            Self::Fmt => vec![Tool::CargoFmt],
            Self::Clippy => vec![Tool::CargoClippy],
            Self::Runtime => vec![Tool::Rustdoc],
            Self::Core => vec![Tool::CargoFmt, Tool::CargoClippy, Tool::Rustdoc],
        }
    }
    fn original(self) -> Vec<String> {
        match self {
            Self::Fmt => vec![CORE_LINES[0].into()],
            Self::Clippy => vec![CORE_LINES[3].into()],
            Self::Runtime => vec![CORE_LINES[4].into()],
            Self::Core => CORE_LINES.iter().map(|s| s.to_string()).collect(),
        }
    }
}
pub(super) fn recipe(run: &str) -> Option<&'static str> {
    let normalized = run.replace("\r\n", "\n");
    let lines = normalized
        .trim_matches([' ', '\t', '\n'])
        .lines()
        .map(|l| l.trim_matches([' ', '\t']))
        .collect::<Vec<_>>();
    if lines == CORE_LINES {
        return Some("ci-core");
    }
    match lines.as_slice() {
        [line] if *line == CORE_LINES[0] => Some("cli-fmt"),
        [line] if *line == CORE_LINES[3] => Some("cli-clippy"),
        [line] if *line == CORE_LINES[4] => Some("runtime"),
        _ => None,
    }
}
pub(super) fn native_args(args: &[&str]) -> bool {
    matches!(args,["rust-gates","--suite",id]|["rust-gates","--suite",id,"--json"] if Suite::parse(id).is_some())
}
fn verify(
    root: &Path,
    source: &str,
    compiler: &Compiler,
    environment: &environment::BuildEnvironment,
    tools: &GateTools,
) -> io::Result<()> {
    crate::deck_assets::check_recipe(root)?;
    environment.verify()?;
    compiler.verify()?;
    tools.verify()?;
    if crate::check_runner::test_source_seal(root)? != source {
        return Err(invalid("Rust gate source changed during execution"));
    }
    Ok(())
}
fn compiler_env(compiler: &Compiler, target: &Path) -> BTreeMap<String, String> {
    BTreeMap::from([
        (
            "CARGO".into(),
            host_path(&compiler.cargo).display().to_string(),
        ),
        (
            "RUSTC".into(),
            host_path(&compiler.rustc).display().to_string(),
        ),
        (
            "CARGO_TARGET_DIR".into(),
            host_path(target).display().to_string(),
        ),
    ])
}
fn fmt(
    root: &Path,
    compiler: &Compiler,
    tools: &GateTools,
    workspace: &Path,
    cancel: &AtomicBool,
) -> io::Result<Value> {
    let mut env = compiler_env(compiler, &workspace.join("fmt-target"));
    env.insert(
        "RUSTFMT".into(),
        host_path(tools.path(Tool::Rustfmt)?).display().to_string(),
    );
    let args = vec![
        "fmt".into(),
        "--manifest-path".into(),
        host_path(&root.join("tools/bentoo-cli/Cargo.toml"))
            .display()
            .to_string(),
        "--check".into(),
    ];
    let log = workspace.join("fmt.log");
    let out = child(tools.path(Tool::CargoFmt)?, &args, root, &env, &log, cancel)?;
    Ok(
        json!({"phase":"cli-fmt","original_run":CORE_LINES[0],"program":tools.path(Tool::CargoFmt)?,"arguments":args,"exit_code":out.code,"milliseconds":out.ms,"log":log,"log_sha256":hash(read(&log,LIMIT)?),"complete":true}),
    )
}
pub(super) fn run(args: &[String], default_root: &Path) -> io::Result<()> {
    let mut root = default_root.to_path_buf();
    let mut suite = None;
    let mut json_output = false;
    let mut at = 1;
    while at < args.len() {
        match args[at].as_str() {
            "--root" | "--suite" => {
                let flag = args[at].as_str();
                at += 1;
                let value = args
                    .get(at)
                    .filter(|s| !s.is_empty() && !s.starts_with("--"))
                    .ok_or_else(|| invalid("Rust gate option needs a value"))?;
                if flag == "--root" {
                    root = PathBuf::from(value);
                } else if suite
                    .replace(Suite::parse(value).ok_or_else(|| invalid("unknown Rust gate suite"))?)
                    .is_some()
                {
                    return Err(invalid("duplicate Rust gate suite"));
                }
            }
            "--json" => json_output = true,
            other => return Err(invalid(format!("unknown rust-gates option {other}"))),
        }
        at += 1;
    }
    let suite = suite.ok_or_else(|| invalid("rust-gates requires --suite"))?;
    let root = root.canonicalize()?;
    crate::deck_assets::check_recipe(&root)?;
    let source = crate::check_runner::test_source_seal(&root)?;
    let directory =
        crate::artifact_output::ensure_directory(&root.join("tools/bentoo-cli/.cache/rust-gates"))?;
    let pending = crate::deck_assets::owned_stage(directory.path())?;
    let workspace = directory.path().join(format!(
        "run-{}",
        pending
            .path
            .file_name()
            .unwrap()
            .to_string_lossy()
            .trim_start_matches('.')
    ));
    pending.publish(&workspace)?;
    let held = crate::native_file_ops::hold_directory(&workspace)?;
    let cancel = Arc::new(AtomicBool::new(false));
    let _guard = crate::cancel::install(cancel.clone())?;
    let compiler = Compiler::capture(&root, &workspace, &cancel)?;
    let environment =
        environment::BuildEnvironment::capture(&root, &compiler.cargo_home, &compiler.host)?;
    let tools = GateTools::capture(&root, &compiler, &workspace, &suite.tools(), &cancel)?;
    let configuration = config::Configuration::capture(
        &root,
        matches!(suite, Suite::Fmt | Suite::Core),
        matches!(suite, Suite::Clippy | Suite::Core),
    )?;
    let verify_inputs = || -> io::Result<()> {
        verify(&root, &source, &compiler, &environment, &tools)?;
        configuration.verify()
    };
    verify_inputs()?;
    let mut phases = vec![];
    if matches!(suite, Suite::Fmt | Suite::Core) {
        phases.push(fmt(&root, &compiler, &tools, &workspace, &cancel)?);
        verify_inputs()?;
    }
    if suite == Suite::Core {
        let prepared = build::prepare(&root, false, &cancel)?;
        if serde_json::to_value(&prepared.receipt.compiler)? != serde_json::to_value(&compiler)?
            || prepared.receipt.source_sha256 != source
        {
            return Err(invalid(
                "core gate preparation uses another source or compiler",
            ));
        }
        for id in ["cli", "release-artifacts"] {
            phases.push(serde_json::to_value(execute(
                &prepared,
                policy::by_id(id).unwrap(),
                &cancel,
            )?)?);
            verify_inputs()?;
        }
        prepared.verify()?;
    }
    if matches!(suite, Suite::Clippy | Suite::Core) {
        phases.push(clippy::run(&root, &compiler, &tools, &workspace, &cancel)?);
        verify_inputs()?;
    }
    if matches!(suite, Suite::Runtime | Suite::Core) {
        phases.push(runtime::run(
            &root,
            &compiler,
            &environment,
            &tools,
            &workspace,
            &workspace.join("runtime-target"),
            &cancel,
        )?);
        verify_inputs()?;
    }
    if phases.len() != if suite == Suite::Core { 5 } else { 1 } {
        return Err(invalid("Rust gate did not complete every original phase"));
    }
    held.check()?;
    directory.check()?;
    configuration.verify()?;
    let report = json!({"command":"rust-gates","suite":suite.id(),"original_runs":suite.original(),"root":root,"source_sha256":source,"recipe":env!("BENTOO_COMPILED_RECIPE"),"compiler":compiler,"environment":environment.proof(),"configuration":configuration.proof(),"tools":tools.proof(),"workspace":workspace,"phases":phases,"complete":true,"release_eligible":false});
    write_new(
        &workspace.join("report.json"),
        &serde_json::to_vec_pretty(&report)?,
    )?;
    if json_output {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        println!(
            "native Rust gates {}: all {} original phases passed; {}",
            suite.id(),
            phases.len(),
            workspace.display()
        );
    }
    Ok(())
}
