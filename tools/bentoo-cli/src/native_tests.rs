// SPDX-License-Identifier: MIT
//! Exact Cargo/libtest contracts over fresh, sealed native test executables.
mod build;
mod environment;
mod gate_tools;
mod gates;
mod policy;
mod runtime;
#[cfg(test)]
mod tests;
use policy::{Contract, IgnoredMode, TargetScope};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::{atomic::AtomicBool, Arc},
};
const LIMIT: u64 = 32 << 20;
fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}
fn hash(bytes: impl AsRef<[u8]>) -> String {
    format!("{:x}", Sha256::digest(bytes.as_ref()))
}
// Keep canonical paths for identity proofs. Native Windows compiler/linker
// arguments use the ordinary spelling of the very same verified objects.
fn host_path(path: &Path) -> PathBuf {
    #[cfg(windows)]
    {
        let text = path.to_string_lossy();
        if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
            return PathBuf::from(format!(r"\\{rest}"));
        }
        if let Some(rest) = text.strip_prefix(r"\\?\") {
            return PathBuf::from(rest);
        }
    }
    path.to_path_buf()
}
fn read(path: &Path, limit: u64) -> io::Result<Vec<u8>> {
    crate::home_web_serve::read_verified_file(path, limit)?
        .ok_or_else(|| invalid(format!("native test input missing: {}", path.display())))
}
fn write_new(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?;
    f.write_all(bytes)?;
    f.sync_all()
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Binary {
    path: PathBuf,
    sha256: String,
    bytes: u64,
    name: String,
    kind: String,
    source: PathBuf,
    test: bool,
    links: u64,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Compiler {
    cargo: PathBuf,
    cargo_sha256: String,
    rustc: PathBuf,
    rustc_sha256: String,
    sysroot: PathBuf,
    host: String,
    version: String,
    cargo_home: PathBuf,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Receipt {
    format: u8,
    root: PathBuf,
    source_sha256: String,
    recipe: String,
    compiler: Compiler,
    environment: Value,
    package: Value,
    workspace: PathBuf,
    binaries: Vec<Binary>,
}
struct Prepared {
    receipt: Receipt,
    environment: environment::BuildEnvironment,
    _root: crate::native_file_ops::HeldDirectory,
}
impl Prepared {
    fn verify_inputs(&self) -> io::Result<()> {
        self._root.check()?;
        self.environment.verify()?;
        crate::deck_assets::check_recipe(&self.receipt.root)?;
        if crate::check_runner::test_source_seal(&self.receipt.root)? != self.receipt.source_sha256
        {
            return Err(invalid("native test source changed after compilation"));
        }
        self.receipt.compiler.verify()?;
        Ok(())
    }
    fn verify(&self) -> io::Result<()> {
        self.verify_inputs()?;
        for b in &self.receipt.binaries {
            verify_binary(b)?;
        }
        Ok(())
    }
}
fn verify_binary(binary: &Binary) -> io::Result<()> {
    let links = crate::native_file_ops::file_link_count(&binary.path)?;
    if links != binary.links
        || binary.test && links != 1
        || !binary.test && !(1..=2).contains(&links)
    {
        return Err(invalid("native test executable link identity changed"));
    }
    let bytes = read(&binary.path, 256 << 20)?;
    if !(bytes.starts_with(b"MZ")
        || bytes.starts_with(b"\x7fELF")
        || bytes.starts_with(&[0xcf, 0xfa, 0xed, 0xfe]))
    {
        return Err(invalid("test artifact is not a native executable image"));
    }
    if bytes.len() as u64 != binary.bytes || hash(bytes) != binary.sha256 {
        return Err(invalid(
            "native test executable differs from Cargo artifact seal",
        ));
    }
    Ok(())
}
/// A held executable remains the same regular object through list/run. Windows
/// denies replacement/writes while CreateProcess can still map its image.
struct Pinned {
    file: fs::File,
    path: PathBuf,
    expected: String,
}
impl Pinned {
    fn new(binary: &Binary) -> io::Result<Self> {
        crate::deck_assets::direct(&binary.path)?;
        let mut options = fs::OpenOptions::new();
        options.read(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            options.share_mode(1).custom_flags(0x00200000);
        }
        let mut file = options.open(&binary.path)?;
        let mut bytes = Vec::new();
        (&mut file).take((256 << 20) + 1).read_to_end(&mut bytes)?;
        if hash(&bytes) != binary.sha256 {
            return Err(invalid("native test executable changed while pinning"));
        }
        Ok(Self {
            file,
            path: binary.path.clone(),
            expected: binary.sha256.clone(),
        })
    }
    fn check(&self) -> io::Result<()> {
        let _ = &self.file;
        if hash(read(&self.path, 256 << 20)?) != self.expected {
            return Err(invalid("native test image changed during execution"));
        }
        Ok(())
    }
}
fn child(
    program: &Path,
    args: &[String],
    root: &Path,
    env: &BTreeMap<String, String>,
    log: &Path,
    cancel: &AtomicBool,
) -> io::Result<crate::check_runner::NativeChild> {
    let executable = host_path(program);
    let cwd = host_path(root);
    if executable.canonicalize()? != program.canonicalize()?
        || cwd.canonicalize()? != root.canonicalize()?
    {
        return Err(invalid(
            "native compiler path spelling changed filesystem identity",
        ));
    }
    let out =
        crate::check_runner::test_child(&executable, args, &cwd, env, log, 45 * 60 * 1000, cancel)?;
    if out.status != crate::check_runner::Status::Passed || out.code != Some(0) {
        return Err(invalid(format!(
            "native test child did not pass ({:?}, {:?}); inspect {}",
            out.status,
            out.code,
            log.display()
        )));
    }
    Ok(out)
}
fn stdout(out: &crate::check_runner::NativeChild) -> io::Result<&str> {
    std::str::from_utf8(&out.stdout).map_err(invalid)
}
fn selected(contract: &Contract, binary: &Binary) -> bool {
    binary.test
        && match contract.scope {
            TargetScope::All => true,
            TargetScope::Bin => binary.kind == "bin" && binary.name == "bentoo",
            TargetScope::Integration(name) => binary.kind == "test" && binary.name == name,
        }
}
fn harness_args(contract: &Contract) -> Vec<String> {
    let mut args = vec![];
    if let Some(filter) = contract.filter {
        args.push(filter.into());
    }
    match contract.ignored {
        IgnoredMode::Default => {}
        IgnoredMode::Include => args.push("--include-ignored".into()),
        IgnoredMode::Only => args.push("--ignored".into()),
    }
    if contract.exact {
        args.push("--exact".into());
    }
    if let Some(n) = contract.threads {
        args.push(format!("--test-threads={n}"));
    }
    args.extend(["--format=pretty".into(), "--color=never".into()]);
    args
}
fn package_env(receipt: &Receipt) -> io::Result<BTreeMap<String, String>> {
    let p = &receipt.package;
    let mut env = BTreeMap::new();
    env.insert(
        "CARGO_MANIFEST_DIR".into(),
        host_path(&receipt.root.join("tools/bentoo-cli"))
            .display()
            .to_string(),
    );
    env.insert(
        "CARGO_MANIFEST_PATH".into(),
        host_path(&receipt.root.join("tools/bentoo-cli/Cargo.toml"))
            .display()
            .to_string(),
    );
    env.insert(
        "CARGO_TARGET_TMPDIR".into(),
        host_path(&receipt.workspace.join("target/tmp"))
            .display()
            .to_string(),
    );
    for (key, field) in [
        ("CARGO_PKG_NAME", "name"),
        ("CARGO_PKG_VERSION", "version"),
        ("CARGO_PKG_DESCRIPTION", "description"),
        ("CARGO_PKG_HOMEPAGE", "homepage"),
        ("CARGO_PKG_REPOSITORY", "repository"),
        ("CARGO_PKG_LICENSE", "license"),
        ("CARGO_PKG_LICENSE_FILE", "license_file"),
        ("CARGO_PKG_README", "readme"),
        ("CARGO_PKG_RUST_VERSION", "rust_version"),
    ] {
        env.insert(key.into(), p[field].as_str().unwrap_or("").into());
    }
    env.insert(
        "CARGO_PKG_AUTHORS".into(),
        p["authors"]
            .as_array()
            .ok_or_else(|| invalid("Cargo package authors missing"))?
            .iter()
            .map(|v| v.as_str().unwrap_or(""))
            .collect::<Vec<_>>()
            .join(":"),
    );
    let version = p["version"]
        .as_str()
        .ok_or_else(|| invalid("Cargo package version missing"))?;
    let (core, pre) = version.split_once('-').unwrap_or((version, ""));
    let parts = core.split('.').collect::<Vec<_>>();
    if parts.len() != 3 {
        return Err(invalid("unsupported native test package version"));
    }
    for (key, value) in [
        ("CARGO_PKG_VERSION_MAJOR", parts[0]),
        ("CARGO_PKG_VERSION_MINOR", parts[1]),
        ("CARGO_PKG_VERSION_PATCH", parts[2]),
        ("CARGO_PKG_VERSION_PRE", pre),
    ] {
        env.insert(key.into(), value.into());
    }
    let key = if cfg!(windows) {
        "PATH"
    } else if cfg!(target_os = "macos") {
        "DYLD_FALLBACK_LIBRARY_PATH"
    } else {
        "LD_LIBRARY_PATH"
    };
    let mut paths = vec![
        host_path(&receipt.workspace.join("target/debug/deps")),
        host_path(&receipt.workspace.join("target/debug")),
        host_path(&receipt.compiler.sysroot.join("lib")),
    ];
    if let Some(existing) = std::env::var_os(key) {
        paths.extend(std::env::split_paths(&existing));
    }
    env.insert(
        key.into(),
        std::env::join_paths(paths)
            .map_err(invalid)?
            .into_string()
            .map_err(|_| invalid("nonUTF8 native dynamic library path"))?,
    );
    Ok(env)
}
#[derive(Serialize)]
struct RunReport {
    command: &'static str,
    suite: String,
    original_cargo_args: Vec<String>,
    test_arguments: Vec<String>,
    source_sha256: String,
    recipe: String,
    compiler: Compiler,
    environment: Value,
    workspace: PathBuf,
    tests: Vec<Value>,
    passed: usize,
    ignored: usize,
    filtered_out: usize,
    complete: bool,
    release_eligible: bool,
}
fn execute(prepared: &Prepared, contract: &Contract, cancel: &AtomicBool) -> io::Result<RunReport> {
    prepared.verify()?;
    let receipt = &prepared.receipt;
    let env = package_env(receipt)?;
    let pending = crate::deck_assets::owned_stage(&receipt.workspace)?;
    let output = receipt.workspace.join(format!(
        "result-{}-{}",
        contract.id,
        pending
            .path
            .file_name()
            .unwrap()
            .to_string_lossy()
            .trim_start_matches('.')
    ));
    pending.publish(&output)?;
    let run = crate::native_file_ops::hold_directory(&output)?;
    let mut report = RunReport {
        command: "rust-tests",
        suite: contract.id.into(),
        original_cargo_args: contract
            .original_args
            .iter()
            .map(|s| s.to_string())
            .collect(),
        test_arguments: harness_args(contract),
        source_sha256: receipt.source_sha256.clone(),
        recipe: receipt.recipe.clone(),
        compiler: receipt.compiler.clone(),
        environment: receipt.environment.clone(),
        workspace: receipt.workspace.clone(),
        tests: vec![],
        passed: 0,
        ignored: 0,
        filtered_out: 0,
        complete: false,
        release_eligible: false,
    };
    let binaries = receipt
        .binaries
        .iter()
        .filter(|b| selected(contract, b))
        .collect::<Vec<_>>();
    if binaries.is_empty() {
        return Err(invalid("Cargo contract selected no executable target"));
    }
    // Integration tests may spawn CARGO_BIN_EXE_bentoo; pin that image too.
    let supporting = receipt
        .binaries
        .iter()
        .filter(|b| !b.test)
        .map(Pinned::new)
        .collect::<io::Result<Vec<_>>>()?;
    for (index, binary) in binaries.iter().enumerate() {
        if cancel.load(std::sync::atomic::Ordering::Acquire) {
            return Err(invalid("native Rust tests cancelled"));
        }
        prepared.verify_inputs()?;
        let pinned = Pinned::new(binary)?;
        let listlog = output.join(format!("{index}-list.log"));
        let list = child(
            &binary.path,
            &[
                "--list".into(),
                "--format=pretty".into(),
                "--color=never".into(),
            ],
            &receipt.root.join("tools/bentoo-cli"),
            &env,
            &listlog,
            cancel,
        )?;
        if !list.stderr.is_empty() {
            return Err(invalid("libtest inventory produced unexpected stderr"));
        }
        let all = policy::parse_listing(stdout(&list)?)?;
        let ignoredlog = output.join(format!("{index}-ignored.log"));
        let ignored = child(
            &binary.path,
            &[
                "--ignored".into(),
                "--list".into(),
                "--format=pretty".into(),
                "--color=never".into(),
            ],
            &receipt.root.join("tools/bentoo-cli"),
            &env,
            &ignoredlog,
            cancel,
        )?;
        if !ignored.stderr.is_empty() {
            return Err(invalid(
                "ignored libtest inventory produced unexpected stderr",
            ));
        }
        let ignored = policy::parse_listing(stdout(&ignored)?)?;
        let log = output.join(format!("{index}-run.log"));
        let result = child(
            &binary.path,
            &harness_args(contract),
            &receipt.root.join("tools/bentoo-cli"),
            &env,
            &log,
            cancel,
        )?;
        let proof = policy::verify_run(contract, &all, &ignored, stdout(&result)?)?;
        if proof.failed != 0 || proof.measured != 0 {
            return Err(invalid(
                "Rust test or benchmark did not satisfy the exact native contract",
            ));
        }
        pinned.check()?;
        for p in &supporting {
            p.check()?;
        }
        report.passed += proof.passed;
        report.ignored += proof.ignored;
        report.filtered_out += proof.filtered_out;
        report.tests.push(json!({"name":binary.name,"kind":binary.kind,"path":binary.path,"sha256":binary.sha256,"all":all,"declared_ignored":ignored,"executed":proof.executed,"passed":proof.passed,"ignored":proof.ignored,"filtered_out":proof.filtered_out,"milliseconds":result.ms,"log":log,"log_sha256":hash(read(&log,LIMIT)?)}));
    }
    if report.passed == 0 {
        return Err(invalid(
            "native Cargo contract executed zero tests; no passing credit",
        ));
    }
    prepared.verify()?;
    run.check()?;
    report.complete = true;
    // Logs survive failed/cancelled children too. Only a fully verified run
    // receives a complete report; neither prior logs nor a receipt are a pass.
    write_new(
        &output.join("report.json"),
        &serde_json::to_vec_pretty(&report)?,
    )?;
    Ok(report)
}
pub fn handles(command: &str) -> bool {
    matches!(command, "rust-tests" | "rust-gates")
}
pub fn native_args(args: &[&str]) -> bool {
    matches!(args,["rust-tests","--suite",id] | ["rust-tests","--suite",id,"--json"] if policy::by_id(id).is_some())
        || gates::native_args(args)
}
pub fn gate_recipe(run: &str) -> Option<&'static str> {
    gates::recipe(run)
}
pub(crate) fn rustdoc_proxy_dispatch(args: &[String]) -> io::Result<Option<i32>> {
    runtime::proxy_dispatch(args)
}
pub fn cargo_contract(args: &[&str]) -> Option<&'static str> {
    policy::from_cargo_args(args).map(|c| c.id)
}
pub fn run(args: &[String], default_root: &Path) -> io::Result<()> {
    if args.first().is_some_and(|a| a == "rust-gates") {
        return gates::run(args, default_root);
    }
    let (mut root, mut suite, mut prepare, mut fresh, mut machine, mut list) =
        (default_root.to_path_buf(), None, false, false, false, false);
    let mut at = 1;
    while at < args.len() {
        match args[at].as_str() {
            "--root" | "--suite" => {
                let flag = &args[at];
                at += 1;
                let v = args
                    .get(at)
                    .filter(|s| !s.is_empty() && !s.starts_with("--"))
                    .ok_or_else(|| invalid("native test option needs a value"))?;
                if flag == "--root" {
                    root = PathBuf::from(v)
                } else if suite.replace(v.clone()).is_some() {
                    return Err(invalid("duplicate native test suite"));
                }
            }
            "--prepare" => prepare = true,
            "--fresh" => fresh = true,
            "--json" => machine = true,
            "--list" => list = true,
            other => return Err(invalid(format!("unknown rust-tests option: {other}"))),
        }
        at += 1;
    }
    if list {
        if prepare || fresh || suite.is_some() {
            return Err(invalid("--list cannot be combined with execution modes"));
        }
        if machine {
            println!(
                "{}",
                serde_json::to_string_pretty(
                    &policy::contracts()
                        .iter()
                        .map(|c| json!({"id":c.id,"original_args":c.original_args}))
                        .collect::<Vec<_>>()
                )?
            );
        } else {
            for c in policy::contracts() {
                println!("{}", c.id);
            }
        }
        return Ok(());
    }
    if prepare == suite.is_some() {
        return Err(invalid("choose --prepare or exactly one --suite"));
    }
    let contract = suite
        .as_deref()
        .map(|id| policy::by_id(id).ok_or_else(|| invalid("unknown native Rust test contract")))
        .transpose()?;
    let root = root.canonicalize()?;
    let cancel = Arc::new(AtomicBool::new(false));
    let _guard = crate::cancel::install(cancel.clone())?;
    let prepared = build::prepare(&root, fresh, &cancel)?;
    if prepare {
        if machine {
            println!("{}", serde_json::to_string_pretty(&prepared.receipt)?);
        } else {
            println!(
                "native Rust tests prepared: {} sealed executables; {}",
                prepared.receipt.binaries.len(),
                prepared.receipt.workspace.display()
            );
        }
        return Ok(());
    }
    let report = execute(&prepared, contract.unwrap(), &cancel)?;
    if machine {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        println!("native Rust tests {}: {} passed, {} declared ignored, {} filtered; all selected executable bodies verified",report.suite,report.passed,report.ignored,report.filtered_out);
    }
    Ok(())
}
