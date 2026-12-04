// SPDX-License-Identifier: MIT
//! Private copied-image rustdoc delegate. This is not a command frontend.
use super::*;
use crate::native_file_ops::FileIdentity;
use serde::{Deserialize, Serialize};
use std::ffi::{OsStr, OsString};

const CONTEXT_ENV: &str = "BENTOO_RUNTIME_RUSTDOC_CONTEXT";
const CONTEXT_SHA_ENV: &str = "BENTOO_RUNTIME_RUSTDOC_CONTEXT_SHA256";
const MAX_CALLS: usize = 32;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Context {
    format: u8,
    root: PathBuf,
    workspace: PathBuf,
    scope: PathBuf,
    scope_id: crate::deck_assets::DirectoryIdentity,
    target: PathBuf,
    recipe: String,
    source_sha256: String,
    proxy: PathBuf,
    proxy_sha256: String,
    proxy_id: FileIdentity,
    nonce: PathBuf,
    nonce_id: FileIdentity,
    nonce_sha256: String,
    rustdoc: PathBuf,
    rustdoc_sha256: String,
    sysroot: PathBuf,
    targets: Vec<Target>,
    artifacts: BTreeMap<PathBuf, String>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Intent {
    pub context_sha256: String,
    pub argv: Vec<String>,
    pub cwd: PathBuf,
    pub target: Option<String>,
    pub kind: String,
    pub cargo_environment: BTreeMap<String, String>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Completion {
    intent_sha256: String,
    rustdoc_sha256: String,
    code: Option<i32>,
    status: String,
    stdout_sha256: String,
    stderr_sha256: String,
}

pub(super) struct Call {
    pub intent: Intent,
    pub stdout: String,
    pub stderr: Vec<u8>,
    pub path: PathBuf,
}

pub(super) struct Proxy {
    context: Context,
    context_path: PathBuf,
    context_sha256: String,
    _image: Pinned,
}

fn fresh() -> io::Result<String> {
    use p256::elliptic_curve::rand_core::{OsRng, RngCore};
    let mut bytes = [0u8; 32];
    OsRng.try_fill_bytes(&mut bytes).map_err(invalid)?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

fn file_id(path: &Path) -> io::Result<FileIdentity> {
    let (held, id) = crate::native_file_ops::file_identity(path)?;
    held.check()?;
    Ok(id)
}

impl Proxy {
    pub(super) fn prepare(
        root: &Path,
        workspace: &Path,
        scope: &Path,
        target: &Path,
        compiler: &Compiler,
        tools: &gate_tools::GateTools,
        sources: (&[Target], &str, &BTreeMap<PathBuf, String>),
    ) -> io::Result<Self> {
        let current = std::env::current_exe()?.canonicalize()?;
        let bytes = read(&current, 256 << 20)?;
        let proxy = scope.join(if cfg!(windows) {
            "rustdoc-proxy.exe"
        } else {
            "rustdoc-proxy"
        });
        write_new(&proxy, &bytes)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&proxy, fs::Permissions::from_mode(0o700))?;
        }
        let proxy = proxy.canonicalize()?;
        let binary = Binary {
            path: proxy.clone(),
            sha256: hash(&bytes),
            bytes: bytes.len() as u64,
            name: "rustdoc-proxy".into(),
            kind: "bin".into(),
            source: root.join("tools/bentoo-cli/src/main.rs"),
            test: false,
            links: 1,
        };
        let image = Pinned::new(&binary)?;
        let nonce = scope.join("nonce");
        let secret = fresh()?;
        write_new(&nonce, secret.as_bytes())?;
        fs::create_dir(scope.join("calls"))?;
        let (_, scope_id) = crate::deck_assets::directory_identity(scope)?;
        let receipt = tools.receipt(gate_tools::Tool::Rustdoc)?;
        let context = Context {
            format: 1,
            root: root.into(),
            workspace: workspace.into(),
            scope: scope.into(),
            scope_id,
            target: target.into(),
            recipe: env!("BENTOO_COMPILED_RECIPE").into(),
            source_sha256: sources.1.into(),
            proxy,
            proxy_sha256: binary.sha256,
            proxy_id: file_id(&binary.path)?,
            nonce_id: file_id(&nonce)?,
            nonce,
            nonce_sha256: hash(secret.as_bytes()),
            rustdoc: receipt.path.clone(),
            rustdoc_sha256: receipt.sha256.clone(),
            sysroot: compiler.sysroot.clone(),
            targets: sources.0.into(),
            artifacts: sources.2.clone(),
        };
        let context_path = scope.join("context.json");
        let raw = serde_json::to_vec(&context)?;
        write_new(&context_path, &raw)?;
        let result = Self {
            context,
            context_path,
            context_sha256: hash(raw),
            _image: image,
        };
        result.verify()?;
        Ok(result)
    }
    pub(super) fn environment(&self) -> BTreeMap<String, String> {
        BTreeMap::from([
            (
                "RUSTDOC".into(),
                host_path(&self.context.proxy).display().to_string(),
            ),
            (
                CONTEXT_ENV.into(),
                host_path(&self.context_path).display().to_string(),
            ),
            (CONTEXT_SHA_ENV.into(), self.context_sha256.clone()),
        ])
    }
    pub(super) fn verify(&self) -> io::Result<()> {
        if hash(read(&self.context_path, 256 << 10)?) != self.context_sha256 {
            return Err(invalid("runtime rustdoc context changed"));
        }
        self._image.check()?;
        check_context(&self.context)
    }
    pub(super) fn calls(&self) -> io::Result<Vec<Call>> {
        self.verify()?;
        let directory = self.context.scope.join("calls");
        let mut calls = Vec::new();
        let mut doc_targets = BTreeSet::new();
        for entry in fs::read_dir(&directory)? {
            let entry = entry?;
            let path = entry.path();
            if calls.len() >= MAX_CALLS
                || !entry
                    .file_name()
                    .to_str()
                    .is_some_and(|name| name.len() == 69 && name.starts_with("call-"))
            {
                return Err(invalid("unknown/excessive rustdoc audit call"));
            }
            let held = crate::native_file_ops::hold_directory(&path)?;
            let actual: BTreeSet<_> = fs::read_dir(&path)?
                .map(|entry| entry.map(|entry| entry.file_name()))
                .collect::<io::Result<_>>()?;
            let expected = [
                "intent.json",
                "completion.json",
                "capture.log",
                "stdout.bin",
                "stderr.bin",
            ]
            .into_iter()
            .map(OsString::from)
            .collect();
            if actual != expected {
                return Err(invalid("incomplete or unknown rustdoc audit files"));
            }
            let raw = read(&path.join("intent.json"), 256 << 10)?;
            let intent: Intent = serde_json::from_slice(&raw).map_err(invalid)?;
            let completion: Completion =
                serde_json::from_slice(&read(&path.join("completion.json"), 256 << 10)?)
                    .map_err(invalid)?;
            let stdout = read(&path.join("stdout.bin"), LIMIT)?;
            let stderr = read(&path.join("stderr.bin"), LIMIT)?;
            if intent.context_sha256 != self.context_sha256
                || completion.intent_sha256 != hash(raw)
                || completion.rustdoc_sha256 != self.context.rustdoc_sha256
                || completion.code != Some(0)
                || completion.status != "Passed"
                || completion.stdout_sha256 != hash(&stdout)
                || completion.stderr_sha256 != hash(&stderr)
            {
                return Err(invalid(
                    "rustdoc audit completion did not prove an actual successful delegate",
                ));
            }
            let target = classify(&self.context, &intent.argv, &intent.cwd)?;
            if target != intent.target
                || intent.kind
                    != if target.is_some() {
                        "doctest"
                    } else {
                        "version"
                    }
            {
                return Err(invalid("rustdoc audit invocation identity changed"));
            }
            if let Some(target) = &target {
                if !doc_targets.insert(target.clone()) {
                    return Err(invalid("repeated rustdoc target phase"));
                }
            }
            held.check()?;
            calls.push(Call {
                intent,
                stdout: String::from_utf8(stdout).map_err(invalid)?,
                stderr,
                path,
            });
        }
        let expected = self
            .context
            .targets
            .iter()
            .map(|target| target.name.clone())
            .collect();
        if doc_targets != expected {
            return Err(invalid(
                "runtime workspace omitted an actual rustdoc target invocation",
            ));
        }
        Ok(calls)
    }
}

fn check_context(context: &Context) -> io::Result<()> {
    ownership(context)?;
    crate::deck_assets::check_recipe(&context.root)?;
    check_objects(context)?;
    validate_targets(&context.root, &context.targets)?;
    for target in &context.targets {
        if hash(read(&target.source, 16 << 20)?) != target.source_sha256 {
            return Err(invalid("runtime doctest source changed"));
        }
    }
    Ok(())
}

fn ownership(context: &Context) -> io::Result<()> {
    if context.format != 1
        || context.recipe != env!("BENTOO_COMPILED_RECIPE")
        || context.scope.parent() != Some(context.workspace.as_path())
        || context.proxy.parent() != Some(context.scope.as_path())
        || context.nonce != context.scope.join("nonce")
        || context.target.parent() != Some(context.workspace.as_path())
        || context.rustdoc.parent() != Some(context.sysroot.join("bin").as_path())
        || context.rustdoc.file_name()
            != Some(OsStr::new(if cfg!(windows) {
                "rustdoc.exe"
            } else {
                "rustdoc"
            }))
    {
        return Err(invalid("unsupported runtime rustdoc context ownership"));
    }
    owned_workspace(&context.root, &context.workspace)?;
    if context.artifacts.is_empty()
        || context.artifacts.len() > 256
        || context
            .artifacts
            .keys()
            .any(|path| !path.starts_with(&context.target))
    {
        return Err(invalid(
            "rustdoc context artifact inventory escaped its reviewed target",
        ));
    }
    Ok(())
}

fn check_objects(context: &Context) -> io::Result<()> {
    let hold = crate::native_file_ops::hold_directory(&context.scope)?;
    if crate::deck_assets::handle_identity(hold.handle())? != context.scope_id
        || file_id(&context.proxy)? != context.proxy_id
        || file_id(&context.nonce)? != context.nonce_id
        || hash(read(&context.proxy, 256 << 20)?) != context.proxy_sha256
        || hash(read(&context.nonce, 128)?) != context.nonce_sha256
        || hash(read(&context.rustdoc, 256 << 20)?) != context.rustdoc_sha256
    {
        return Err(invalid("runtime rustdoc context object identity changed"));
    }
    verify_artifacts(&context.artifacts)?;
    hold.check()
}

fn canonical(cwd: &Path, value: &str) -> io::Result<PathBuf> {
    let path = Path::new(value);
    let path = if path.is_absolute() {
        path.to_path_buf()
    } else {
        cwd.join(path)
    };
    crate::deck_assets::direct(&path)?;
    path.canonicalize()
}

/// Validate the real compiler argv as data, without evaluating shell syntax.
fn classify(context: &Context, args: &[String], cwd: &Path) -> io::Result<Option<String>> {
    if matches!(args, [arg] if matches!(arg.as_str(), "-vV" | "--version" | "-V")) {
        return Ok(None);
    }
    if cwd != context.root.join("runtime").canonicalize()? {
        return Err(invalid(
            "rustdoc compiler cwd differs from the reviewed runtime workspace",
        ));
    }
    if args.len() > 256
        || args
            .iter()
            .any(|arg| arg.len() > 32768 || arg.contains(['\0', '\r', '\n']))
    {
        return Err(invalid("unsupported rustdoc argv budget"));
    }
    let mut source = None;
    let mut name = None;
    let mut crate_types = BTreeSet::new();
    let mut run_directory = None;
    let mut test = false;
    let mut at = 0;
    while at < args.len() {
        let arg = &args[at];
        if arg == "--test" {
            if test {
                return Err(invalid("duplicate rustdoc --test"));
            }
            test = true;
            at += 1;
            continue;
        }
        let (flag, inline) = arg
            .split_once('=')
            .map_or((arg.as_str(), None), |(flag, value)| (flag, Some(value)));
        if matches!(
            flag,
            "--crate-name"
                | "--edition"
                | "--crate-type"
                | "--color"
                | "--error-format"
                | "--test-run-directory"
                | "--extern"
                | "--check-cfg"
                | "--cfg"
                | "--test-args"
                | "--cap-lints"
                | "-L"
                | "-C"
        ) {
            let value = if let Some(value) = inline {
                value
            } else {
                at += 1;
                args.get(at)
                    .ok_or_else(|| invalid("missing rustdoc argument value"))?
            };
            match flag {
                "--crate-name" => {
                    if name.replace(value.to_owned()).is_some() {
                        return Err(invalid("duplicate rustdoc crate name"));
                    }
                }
                "--edition" if value == "2021" => {}
                "--crate-type" if matches!(value, "rlib" | "cdylib") => {
                    if !crate_types.insert(value.to_owned()) {
                        return Err(invalid("duplicate rustdoc crate type"));
                    }
                }
                "--color" if matches!(value, "auto" | "always" | "never") => {}
                "--error-format" if matches!(value, "human" | "json" | "short") => {}
                "--cap-lints" if matches!(value, "allow" | "warn" | "deny" | "forbid") => {}
                "--test-run-directory" => {
                    if run_directory.replace(canonical(cwd, value)?).is_some() {
                        return Err(invalid("duplicate rustdoc test-run-directory"));
                    }
                }
                "--test-args"
                    if matches!(
                        value,
                        "--format=pretty" | "--color=never" | "--format=pretty --color=never"
                    ) => {}
                "--check-cfg"
                    if matches!(
                        value,
                        "cfg(docsrs,test)" | "cfg(docsrs, test)" | "cfg(feature, values())"
                    ) => {}
                "--cfg" if value == "test" => {}
                "-C" if matches!(
                    value,
                    "embed-bitcode=no"
                        | "debuginfo=0"
                        | "debuginfo=1"
                        | "debuginfo=2"
                        | "debuginfo=line-tables-only"
                        | "debuginfo=line-directives-only"
                        | "opt-level=0"
                        | "opt-level=1"
                        | "opt-level=2"
                        | "opt-level=3"
                        | "opt-level=s"
                        | "opt-level=z"
                ) => {}
                "-L" => {
                    let path = value
                        .strip_prefix("dependency=")
                        .ok_or_else(|| invalid("unapproved rustdoc library search"))?;
                    if !canonical(cwd, path)?.starts_with(&context.target) {
                        return Err(invalid("rustdoc dependency directory escaped target"));
                    }
                }
                "--extern" => {
                    let (name, path) = value
                        .split_once('=')
                        .ok_or_else(|| invalid("unapproved rustdoc extern"))?;
                    if !matches!(
                        name,
                        "bentoo_runtime_core"
                            | "bentoo_slides_runtime"
                            | "bentoo_spaces_runtime"
                            | "bentoo_dash_runtime"
                            | "bentoo_type_runtime"
                            | "bentoo_draw_runtime"
                            | "bentoo_form_runtime"
                            | "bentoo_talk_runtime"
                            | "bentoo_mail_runtime"
                            | "serde_json"
                            | "ryu_js"
                    ) || !context.artifacts.contains_key(&canonical(cwd, path)?)
                    {
                        return Err(invalid("rustdoc extern escaped reviewed target"));
                    }
                }
                _ => return Err(invalid("unapproved rustdoc compiler argument")),
            }
        } else if !arg.starts_with('-') && source.is_none() {
            source = Some(canonical(cwd, arg)?);
        } else {
            return Err(invalid("unapproved rustdoc argv"));
        }
        at += 1;
    }
    let target = context.targets.iter().find(|target| {
        Some(&target.source) == source.as_ref()
            && Some(&target.name) == name.as_ref()
            && Some(&target.directory) == run_directory.as_ref()
    });
    let target = target.filter(|_| test).ok_or_else(|| {
        invalid("rustdoc invocation does not identify a reviewed workspace doctest target")
    })?;
    let approved: BTreeSet<_> = target.kinds.iter().cloned().collect();
    if crate_types.is_empty() || !crate_types.is_subset(&approved) {
        return Err(invalid(
            "rustdoc crate type differs from its reviewed library",
        ));
    }
    Ok(Some(target.name.clone()))
}

/// Root calls this BEFORE ordinary CLI dispatch, with argv excluding executable.
/// Environment alone is insufficient: the exact copied image, owned directory,
/// nonce object, sources, compiled recipe and physical delegate are checked.
pub(super) fn dispatch(args: &[String]) -> io::Result<Option<i32>> {
    let path = std::env::var_os(CONTEXT_ENV);
    let expected = std::env::var(CONTEXT_SHA_ENV).ok();
    if path.is_none() && expected.is_none() {
        return Ok(None);
    }
    let current = std::env::current_exe()?.canonicalize()?;
    if current.file_name()
        != Some(OsStr::new(if cfg!(windows) {
            "rustdoc-proxy.exe"
        } else {
            "rustdoc-proxy"
        }))
    {
        return Err(invalid(
            "private rustdoc context is not for a copied proxy image",
        ));
    }
    let path = PathBuf::from(path.ok_or_else(|| invalid("incomplete private rustdoc context"))?);
    let requested = crate::native_file_ops::normalized_file_path(&path)?;
    let expected_path = current
        .parent()
        .ok_or_else(|| invalid("proxy image has no scope"))?
        .join("context.json");
    // The environment cannot point even the initial context read at an
    // unrelated file. Only this copied image's fixed owned sibling is read.
    if host_path(&requested) != host_path(&expected_path) {
        return Err(invalid(
            "private rustdoc context escaped copied-image scope",
        ));
    }
    let raw = read(&path, 256 << 10)?;
    if Some(hash(&raw)).as_ref() != expected.as_ref() {
        return Err(invalid("private rustdoc context hash mismatch"));
    }
    let context: Context = serde_json::from_slice(&raw).map_err(invalid)?;
    check_context(&context)?;
    if path.canonicalize()? != context.scope.join("context.json").canonicalize()?
        || current != context.proxy
    {
        return Err(invalid(
            "private rustdoc context is not for this owned copied image",
        ));
    }
    let cwd = std::env::current_dir()?.canonicalize()?;
    let target = classify(&context, args, &cwd)?;
    let kind = if target.is_some() {
        "doctest"
    } else {
        "version"
    };
    let call = context
        .scope
        .join("calls")
        .join(format!("call-{}", fresh()?));
    fs::create_dir(&call)?;
    let held = crate::native_file_ops::hold_directory(&call)?;
    let intent = Intent {
        context_sha256: hash(&raw),
        argv: args.into(),
        cwd: cwd.clone(),
        target,
        kind: kind.into(),
        cargo_environment: cargo_environment()?,
    };
    let intent_bytes = serde_json::to_vec(&intent)?;
    write_new(&call.join("intent.json"), &intent_bytes)?;
    let cancel = Arc::new(AtomicBool::new(false));
    let _guard = crate::cancel::install(cancel.clone())?;
    let output = crate::check_runner::test_child(
        &host_path(&context.rustdoc),
        args,
        &host_path(&cwd),
        &BTreeMap::new(),
        &call.join("capture.log"),
        45 * 60 * 1000,
        &cancel,
    )?;
    check_context(&context)?;
    held.check()?;
    write_new(&call.join("stdout.bin"), &output.stdout)?;
    write_new(&call.join("stderr.bin"), &output.stderr)?;
    let result = Completion {
        intent_sha256: hash(intent_bytes),
        rustdoc_sha256: context.rustdoc_sha256,
        code: output.code,
        status: format!("{:?}", output.status),
        stdout_sha256: hash(&output.stdout),
        stderr_sha256: hash(&output.stderr),
    };
    write_new(&call.join("completion.json"), &serde_json::to_vec(&result)?)?;
    std::io::stdout().write_all(&output.stdout)?;
    std::io::stderr().write_all(&output.stderr)?;
    Ok(Some(output.code.unwrap_or(1)))
}

fn cargo_environment() -> io::Result<BTreeMap<String, String>> {
    let mut values = BTreeMap::new();
    for key in [
        "CARGO_MANIFEST_DIR",
        "CARGO_MANIFEST_PATH",
        "CARGO_PKG_NAME",
        "CARGO_PKG_VERSION",
        "CARGO_PKG_VERSION_MAJOR",
        "CARGO_PKG_VERSION_MINOR",
        "CARGO_PKG_VERSION_PATCH",
        "CARGO_PKG_VERSION_PRE",
        "CARGO_PKG_AUTHORS",
        "CARGO_PKG_DESCRIPTION",
        "CARGO_PKG_HOMEPAGE",
        "CARGO_PKG_REPOSITORY",
        "CARGO_PKG_LICENSE",
        "CARGO_PKG_LICENSE_FILE",
        "CARGO_PKG_README",
        "CARGO_PKG_RUST_VERSION",
    ] {
        if let Some(value) = std::env::var_os(key) {
            values.insert(
                key.to_owned(),
                value
                    .into_string()
                    .map_err(|_| invalid("nonUTF8 Cargo doctest metadata"))?,
            );
        }
    }
    Ok(values)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn context() -> (crate::deck_assets::Stage, Context) {
        let (stage, value) = super::super::tests::fixture();
        let root = stage.path.clone();
        let targets = metadata(&serde_json::to_vec(&value).unwrap(), &root).unwrap();
        let workspace = root.join("tools/bentoo-cli/.cache/rust-gates/run-fixture");
        let scope = workspace.join("runtime-fixture");
        let target = workspace.join("runtime-target");
        let sysroot = root.join("toolchain");
        fs::create_dir_all(&scope).unwrap();
        fs::create_dir(&target).unwrap();
        fs::create_dir_all(sysroot.join("bin")).unwrap();
        let proxy = scope.join(if cfg!(windows) {
            "rustdoc-proxy.exe"
        } else {
            "rustdoc-proxy"
        });
        let rustdoc = sysroot.join("bin").join(if cfg!(windows) {
            "rustdoc.exe"
        } else {
            "rustdoc"
        });
        let nonce = scope.join("nonce");
        fs::write(&proxy, b"MZprivate proxy fixture").unwrap();
        fs::write(&rustdoc, b"MZprivate rustdoc fixture").unwrap();
        fs::write(&nonce, b"private nonce fixture").unwrap();
        let artifact = target.join("libfixture.rlib");
        fs::write(&artifact, b"private library fixture").unwrap();
        let (_, scope_id) = crate::deck_assets::directory_identity(&scope).unwrap();
        let result = Context {
            format: 1,
            root,
            workspace,
            scope,
            scope_id,
            target,
            recipe: env!("BENTOO_COMPILED_RECIPE").into(),
            source_sha256: "fixture".into(),
            proxy_sha256: hash(read(&proxy, 1024).unwrap()),
            proxy_id: file_id(&proxy).unwrap(),
            proxy,
            nonce_sha256: hash(read(&nonce, 1024).unwrap()),
            nonce_id: file_id(&nonce).unwrap(),
            nonce,
            rustdoc_sha256: hash(read(&rustdoc, 1024).unwrap()),
            rustdoc,
            sysroot,
            targets,
            artifacts: BTreeMap::from([(artifact, hash(b"private library fixture"))]),
        };
        (stage, result)
    }
    #[test]
    fn rustdoc_classifier_preserves_only_actual_workspace_source_crate_and_cwd() {
        let (_stage, context) = context();
        let target = context
            .targets
            .iter()
            .find(|target| target.package == "bentoo-runtime-core")
            .unwrap();
        let cwd = context.root.join("runtime").canonicalize().unwrap();
        let args = vec![
            "--edition=2021".into(),
            "--crate-type".into(),
            "rlib".into(),
            "--crate-name".into(),
            target.name.clone(),
            "--test".into(),
            host_path(target.source.strip_prefix(&cwd).unwrap())
                .display()
                .to_string(),
            "--test-run-directory".into(),
            host_path(&target.directory).display().to_string(),
        ];
        assert_eq!(
            classify(&context, &args, &cwd).unwrap(),
            Some(target.name.clone())
        );
        for probe in ["-vV", "-V", "--version"] {
            assert_eq!(classify(&context, &[probe.into()], &cwd).unwrap(), None);
        }
        let mut cases = Vec::new();
        let mut changed = args.clone();
        changed.retain(|value| value != "--test");
        cases.push(changed);
        let mut changed = args.clone();
        changed.truncate(7);
        cases.push(changed);
        let mut changed = args.clone();
        changed[8] = host_path(&cwd).display().to_string();
        cases.push(changed);
        let mut changed = args.clone();
        changed[4] = "foreign_crate".into();
        cases.push(changed);
        let mut changed = args.clone();
        changed[6] = host_path(
            &context
                .targets
                .iter()
                .find(|other| other.name != target.name)
                .unwrap()
                .source,
        )
        .display()
        .to_string();
        cases.push(changed);
        let mut changed = args.clone();
        changed[2] = "cdylib".into();
        cases.push(changed);
        for extra in [
            vec!["--test"],
            vec!["--test-run-directory", "core"],
            vec!["--test-args", "--ignored"],
            vec!["--test-args", "filter"],
            vec!["--cfg", "feature=\"skip\""],
            vec!["--out-dir", "outside"],
            vec!["-Zunstable-options"],
            vec!["--extern", "unreviewed=outside"],
        ] {
            let mut changed = args.clone();
            changed.extend(extra.into_iter().map(str::to_owned));
            cases.push(changed);
        }
        for changed in cases {
            assert!(classify(&context, &changed, &cwd).is_err(), "{changed:?}");
        }
        assert!(classify(&context, &args, &context.root).is_err());
        assert!(classify(&context, &args, &target.directory).is_err());
    }
    #[test]
    fn copied_proxy_context_pins_directory_nonce_and_images_before_delegation() {
        let (_stage, mut context) = context();
        ownership(&context).unwrap();
        check_objects(&context).unwrap();
        let original = context.nonce_id.clone();
        context.nonce_id = context.proxy_id.clone();
        assert!(check_objects(&context).is_err());
        context.nonce_id = original;
        let original = context.nonce_sha256.clone();
        context.nonce_sha256 = "0".repeat(64);
        assert!(check_objects(&context).is_err());
        context.nonce_sha256 = original;
        let original = context.proxy_sha256.clone();
        context.proxy_sha256 = "0".repeat(64);
        assert!(check_objects(&context).is_err());
        context.proxy_sha256 = original;
        let original = context.rustdoc_sha256.clone();
        context.rustdoc_sha256 = "0".repeat(64);
        assert!(check_objects(&context).is_err());
        context.rustdoc_sha256 = original;
        let artifact = context.artifacts.keys().next().unwrap().clone();
        fs::write(&artifact, b"changed library fixture").unwrap();
        assert!(check_objects(&context).is_err());
        fs::write(&artifact, b"private library fixture").unwrap();
        let original = context.nonce.clone();
        context.nonce = context.root.join("unrelated.json");
        assert!(ownership(&context).is_err());
        context.nonce = original;
        let original = context.workspace.clone();
        context.workspace = context
            .root
            .join("tools/bentoo-cli/.cache/rust-tests/build-fixture");
        assert!(ownership(&context).is_err());
        context.workspace = original;
        check_objects(&context).unwrap();
        let mut value = serde_json::to_value(&context).unwrap();
        value["unreviewed_capability"] = json!(true);
        assert!(serde_json::from_value::<Context>(value).is_err());
    }
}
