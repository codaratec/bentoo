// SPDX-License-Identifier: MIT
//! The complete original runtime workspace Cargo test, including real rustdoc.
#[path = "runtime_proxy.rs"]
mod proxy;
#[cfg(test)]
#[path = "runtime_tests.rs"]
mod tests;
use super::*;
use super::{environment::BuildEnvironment, gate_tools};

const ORIGINAL: &[&str] = &[
    "test",
    "--locked",
    "--manifest-path",
    "runtime/Cargo.toml",
    "--workspace",
];
const MEMBERS: &[(&str, &str, &str)] = &[
    (
        "core",
        "bentoo-runtime-core",
        "0aa98528fd02474723cec383b0c043b7ca06606558c84965106ee17c7a5cf133",
    ),
    (
        "apps/slides",
        "bentoo-slides-runtime",
        "11698c17dd3f4d4b4e7bbd42f9bc4bee2e0b2473e97c20dcf9f45b26355d3b44",
    ),
    (
        "apps/spaces",
        "bentoo-spaces-runtime",
        "8b2363af59606f66c6f667f3301c4e4f15271c3231e0aa0220192c5f8e09ea10",
    ),
    (
        "apps/dash",
        "bentoo-dash-runtime",
        "668b9b79dca6b2747d6e3744faf69d73a7fba2dd7c89be1955feeec3a300ec6d",
    ),
    (
        "apps/type",
        "bentoo-type-runtime",
        "4f2656d6c5bdf9b466deae951f7da1c4a2777cb13aa771937670af5ee115f3aa",
    ),
    (
        "apps/draw",
        "bentoo-draw-runtime",
        "852eb57f92c9eac81b8398124a86e7b0080a987b31a24696b4ac7c0f23eaefb3",
    ),
    (
        "apps/form",
        "bentoo-form-runtime",
        "1a3eda74f1aa0e24300f35bae5a6d2e1922b3f99abcf370f74d1ef1969e95db9",
    ),
    (
        "apps/talk",
        "bentoo-talk-runtime",
        "699027aaee8106376282fa9599c23dfbf0bcc94cb03926c0503b9793cf6c287f",
    ),
    (
        "apps/mail",
        "bentoo-mail-runtime",
        "d1ca79cc1e7f851065c065462a9b216bd2bd86d9fb2f57df5e1909cff233a1f4",
    ),
];

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Target {
    package: String,
    id: String,
    name: String,
    source: PathBuf,
    source_sha256: String,
    directory: PathBuf,
    kinds: Vec<String>,
}

fn validate_targets(root: &Path, targets: &[Target]) -> io::Result<()> {
    if targets.len() != MEMBERS.len() {
        return Err(invalid(
            "runtime workspace must retain all nine reviewed libraries",
        ));
    }
    let mut seen = BTreeSet::new();
    for target in targets {
        let (relative, _, _) = MEMBERS
            .iter()
            .find(|(_, package, _)| *package == target.package)
            .ok_or_else(|| invalid("unreviewed runtime workspace package"))?;
        let directory = root.join("runtime").join(relative).canonicalize()?;
        let expected: Vec<String> = if *relative == "core" {
            vec!["rlib".into()]
        } else {
            vec!["cdylib".into(), "rlib".into()]
        };
        if !seen.insert(target.package.clone())
            || target.id.is_empty()
            || target.name != target.package.replace('-', "_")
            || target.directory != directory
            || target.source != directory.join("src/lib.rs").canonicalize()?
            || target.kinds != expected
        {
            return Err(invalid(
                "runtime target identity, source, or library kinds changed",
            ));
        }
    }
    Ok(())
}

fn manifests(root: &Path) -> io::Result<Value> {
    let mut proof = Vec::new();
    for (relative, expected) in std::iter::once((
        "runtime/Cargo.toml".to_string(),
        "24e8c789b63aa89386e9673f0908d1d47ace3a45ff910468e17d09edf358e8ae",
    ))
    .chain(
        MEMBERS
            .iter()
            .map(|(path, _, pin)| (format!("runtime/{path}/Cargo.toml"), *pin)),
    ) {
        let bytes = read(&root.join(&relative), 256 << 10)?;
        let text = std::str::from_utf8(&bytes).map_err(invalid)?;
        if hash(text.replace("\r\n", "\n")) != expected {
            return Err(invalid("reviewed runtime Cargo manifest changed; review complete workspace/doctest semantics"));
        }
        proof.push(
            json!({"path":relative,"sha256":hash(bytes),"normalized_approval_sha256":expected}),
        );
    }
    Ok(json!(proof))
}

fn metadata(bytes: &[u8], root: &Path) -> io::Result<Vec<Target>> {
    let metadata: Value = serde_json::from_slice(bytes).map_err(invalid)?;
    if Path::new(
        metadata["workspace_root"]
            .as_str()
            .ok_or_else(|| invalid("Cargo workspace root missing"))?,
    )
    .canonicalize()?
        != root.join("runtime").canonicalize()?
    {
        return Err(invalid(
            "runtime Cargo metadata describes another workspace",
        ));
    }
    let members = metadata["workspace_members"]
        .as_array()
        .ok_or_else(|| invalid("runtime workspace members missing"))?;
    let packages = metadata["packages"]
        .as_array()
        .ok_or_else(|| invalid("runtime metadata packages missing"))?;
    if members.len() != 9 || packages.len() != 9 {
        return Err(invalid(
            "runtime workspace package inventory is incomplete or enlarged",
        ));
    }
    let mut targets = Vec::new();
    for package in packages {
        if !members.contains(&package["id"]) {
            return Err(invalid("runtime metadata contains a non-workspace package"));
        }
        let libraries = package["targets"]
            .as_array()
            .ok_or_else(|| invalid("runtime Cargo targets missing"))?;
        if libraries.len() != 1 {
            return Err(invalid(
                "runtime package has an unreviewed extra test/build/target",
            ));
        }
        let lib = &libraries[0];
        if lib["test"] != true
            || lib["doctest"] != true
            || lib["doc"] != true
            || lib["edition"] != "2021"
            || package["edition"] != "2021"
        {
            return Err(invalid(
                "runtime executable/doctest target disabled or edition changed",
            ));
        }
        let manifest = PathBuf::from(
            package["manifest_path"]
                .as_str()
                .ok_or_else(|| invalid("runtime package manifest missing"))?,
        )
        .canonicalize()?;
        let source = PathBuf::from(
            lib["src_path"]
                .as_str()
                .ok_or_else(|| invalid("runtime library source missing"))?,
        )
        .canonicalize()?;
        let kinds = lib["kind"]
            .as_array()
            .ok_or_else(|| invalid("runtime library kinds missing"))?
            .iter()
            .map(|kind| {
                kind.as_str()
                    .map(str::to_owned)
                    .ok_or_else(|| invalid("invalid runtime library kind"))
            })
            .collect::<io::Result<Vec<_>>>()?;
        if lib["crate_types"] != lib["kind"] {
            return Err(invalid("runtime crate types disagree with library kinds"));
        }
        targets.push(Target {
            package: package["name"]
                .as_str()
                .ok_or_else(|| invalid("runtime package name missing"))?
                .into(),
            id: package["id"]
                .as_str()
                .ok_or_else(|| invalid("runtime package ID missing"))?
                .into(),
            name: lib["name"]
                .as_str()
                .ok_or_else(|| invalid("runtime crate name missing"))?
                .into(),
            source_sha256: hash(read(&source, 16 << 20)?),
            source,
            directory: manifest
                .parent()
                .ok_or_else(|| invalid("runtime manifest parent missing"))?
                .into(),
            kinds,
        });
    }
    validate_targets(root, &targets)?;
    targets.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(targets)
}

struct Frames {
    units: Vec<Binary>,
    files: BTreeMap<PathBuf, String>,
    body: String,
}

fn verify_artifacts(files: &BTreeMap<PathBuf, String>) -> io::Result<()> {
    for (path, digest) in files {
        if hash(read(path, 256 << 20)?) != *digest {
            return Err(invalid(
                "runtime artifact changed from its initial compilation seal",
            ));
        }
    }
    Ok(())
}

fn same_artifacts(
    initial: &BTreeMap<PathBuf, String>,
    actual: &BTreeMap<PathBuf, String>,
) -> io::Result<()> {
    if initial != actual {
        return Err(invalid(
            "runtime Cargo changed its complete initial artifact path/hash inventory",
        ));
    }
    verify_artifacts(initial)
}
fn frames(bytes: &[u8], targets: &[Target], target_dir: &Path) -> io::Result<Frames> {
    let text = std::str::from_utf8(bytes).map_err(invalid)?;
    let mut complete = false;
    let mut units = Vec::new();
    let mut files = BTreeMap::new();
    let mut body = String::new();
    let mut names = BTreeSet::new();
    for line in text.lines() {
        if complete {
            body.push_str(line);
            body.push('\n');
            continue;
        }
        if line.is_empty() {
            continue;
        }
        let frame: Value = serde_json::from_str(line)
            .map_err(|_| invalid("runtime Cargo output is not complete JSON evidence"))?;
        match frame["reason"].as_str() {
            Some("build-finished") => {
                if frame["success"] != true {
                    return Err(invalid("runtime Cargo compilation failed"));
                }
                complete = true;
            }
            Some("compiler-message" | "build-script-executed") => {}
            Some("compiler-artifact") => {
                // rustdoc consumes registry dependencies too. Their real Cargo
                // filenames must be sealed before narrowing unit selection to
                // the nine workspace metadata targets.
                let outputs = frame["filenames"]
                    .as_array()
                    .filter(|outputs| !outputs.is_empty())
                    .ok_or_else(|| invalid("runtime artifact filenames missing or empty"))?;
                for output in outputs {
                    let path = PathBuf::from(
                        output
                            .as_str()
                            .ok_or_else(|| invalid("runtime artifact path missing"))?,
                    )
                    .canonicalize()?;
                    if !path.starts_with(target_dir) || files.len() >= 256 {
                        return Err(invalid(
                            "runtime artifact escaped fresh target or exceeded file budget",
                        ));
                    }
                    let digest = hash(read(&path, 256 << 20)?);
                    if files.insert(path, digest).is_some() {
                        return Err(invalid("repeated runtime Cargo artifact filename"));
                    }
                }
                let Some(target) = targets
                    .iter()
                    .find(|target| frame["package_id"] == target.id)
                else {
                    continue;
                };
                let descriptor = &frame["target"];
                if descriptor["name"] != target.name
                    || descriptor["kind"] != json!(target.kinds)
                    || Path::new(
                        descriptor["src_path"]
                            .as_str()
                            .ok_or_else(|| invalid("runtime artifact source missing"))?,
                    )
                    .canonicalize()?
                        != target.source
                {
                    return Err(invalid(
                        "runtime compiler artifact target differs from metadata",
                    ));
                }
                if let Some(path) = frame["executable"].as_str() {
                    if frame["profile"]["test"] != true || !names.insert(target.name.clone()) {
                        return Err(invalid("runtime unit artifact repeated or not a test"));
                    }
                    let path = PathBuf::from(path).canonicalize()?;
                    let bytes = read(&path, 256 << 20)?;
                    if !files.contains_key(&path) {
                        return Err(invalid("runtime test executable not declared as output"));
                    }
                    let binary = Binary {
                        path: path.clone(),
                        sha256: hash(&bytes),
                        bytes: bytes.len() as u64,
                        name: target.name.clone(),
                        kind: "runtime-library-test".into(),
                        source: target.source.clone(),
                        test: true,
                        links: crate::native_file_ops::file_link_count(&path)?,
                    };
                    verify_binary(&binary)?;
                    units.push(binary);
                }
            }
            _ => return Err(invalid("unreviewed runtime Cargo evidence frame")),
        }
    }
    if !complete || names != targets.iter().map(|target| target.name.clone()).collect() {
        return Err(invalid(
            "runtime Cargo omitted a workspace unit-test artifact",
        ));
    }
    units.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(Frames { units, files, body })
}

fn blocks(text: &str) -> io::Result<Vec<String>> {
    let mut result = Vec::new();
    let mut current = String::new();
    for line in text.lines().filter(|line| !line.is_empty()) {
        if current.is_empty() && !line.starts_with("running ") {
            return Err(invalid("unknown output between runtime libtest phases"));
        }
        current.push_str(line);
        current.push('\n');
        if line.starts_with("test result:") {
            result.push(std::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        return Err(invalid("truncated runtime libtest phase"));
    }
    Ok(result)
}

fn doc_listing(text: &str) -> io::Result<Vec<String>> {
    if text.len() > 16 << 20
        || text
            .chars()
            .any(|c| c.is_control() && !matches!(c, '\n' | '\r'))
    {
        return Err(invalid("unsupported rustdoc listing"));
    }
    let mut names = Vec::new();
    let mut seen = BTreeSet::new();
    let mut finished = false;
    for line in text.lines().filter(|line| !line.is_empty()) {
        if finished {
            return Err(invalid("output after rustdoc listing summary"));
        }
        if let Some(name) = line.strip_suffix(": test") {
            if name.is_empty()
                || name.len() > 32768
                || names.len() >= 100_000
                || !seen.insert(name.to_string())
            {
                return Err(invalid("invalid/repeated rustdoc test name"));
            }
            names.push(name.to_string());
        } else {
            if line
                != format!(
                    "{} {}, 0 benchmarks",
                    names.len(),
                    if names.len() == 1 { "test" } else { "tests" }
                )
            {
                return Err(invalid("rustdoc listing count/format mismatch"));
            }
            finished = true;
        }
    }
    if !finished {
        return Err(invalid("missing rustdoc listing summary"));
    }
    Ok(names)
}

fn doc_proof(all: &[String], ignored: &[String], text: &str) -> io::Result<Value> {
    // A bijection changes ONLY display names for the shared strict parser. The
    // actual names/inventory remain in the receipt and no source is rewritten.
    let mut labels = BTreeMap::new();
    for name in all {
        if labels
            .insert(name.as_str(), format!("doc_{}", hash(name.as_bytes())))
            .is_some()
        {
            return Err(invalid("repeated rustdoc inventory name"));
        }
    }
    let mapped = |names: &[String]| {
        names
            .iter()
            .map(|name| {
                labels
                    .get(name.as_str())
                    .cloned()
                    .ok_or_else(|| invalid("unknown rustdoc ignored name"))
            })
            .collect::<io::Result<Vec<_>>>()
    };
    let mut rewritten = String::new();
    for line in text.lines() {
        let mut replacement = None;
        if let Some(rest) = line.strip_prefix("test ") {
            for (name, label) in &labels {
                if let Some(suffix) = rest.strip_prefix(&format!("{name} ... ")) {
                    replacement = Some(format!("test {label} ... {suffix}"));
                    break;
                }
                if let Some(suffix) = rest.strip_prefix(&format!("{name} - should panic ... ")) {
                    replacement = Some(format!("test {label} - should panic ... {suffix}"));
                    break;
                }
                if rest == format!("{name} has been running for over 60 seconds") {
                    replacement =
                        Some(format!("test {label} has been running for over 60 seconds"));
                    break;
                }
            }
        }
        rewritten.push_str(replacement.as_deref().unwrap_or(line));
        rewritten.push('\n');
    }
    let contract = Contract {
        id: "runtime-workspace",
        scope: TargetScope::All,
        filter: None,
        ignored: IgnoredMode::Default,
        exact: false,
        threads: None,
        original_args: ORIGINAL,
    };
    let proof = policy::verify_run(&contract, &mapped(all)?, &mapped(ignored)?, &rewritten)?;
    let reverse: BTreeMap<_, _> = labels
        .iter()
        .map(|(name, label)| (label.as_str(), *name))
        .collect();
    let executed = proof
        .executed
        .iter()
        .map(|label| {
            reverse
                .get(label.as_str())
                .copied()
                .ok_or_else(|| invalid("unknown rustdoc executed label"))
        })
        .collect::<io::Result<Vec<_>>>()?;
    Ok(
        json!({"all":all,"declared_ignored":ignored,"executed":executed,"passed":proof.passed,"ignored":proof.ignored,"filtered_out":proof.filtered_out}),
    )
}

fn normalized_block(text: &str) -> io::Result<String> {
    let blocks = blocks(text)?;
    if blocks.len() != 1 {
        return Err(invalid(
            "rustdoc must produce one complete edition-2021 test phase",
        ));
    }
    Ok(blocks.into_iter().next().unwrap())
}

/// Executes the original full Cargo workspace operation. `workspace` is an
/// already-owned rust-gates run directory; `target` must be its missing direct
/// child. Runtime gets a fresh target rather than changing sealed CLI artifacts.
pub(super) fn run(
    root: &Path,
    compiler: &Compiler,
    environment: &BuildEnvironment,
    tools: &gate_tools::GateTools,
    workspace: &Path,
    target: &Path,
    cancel: &AtomicBool,
) -> io::Result<Value> {
    let root = root.canonicalize()?;
    let workspace = workspace.canonicalize()?;
    owned_workspace(&root, &workspace)?;
    if target.parent() != Some(workspace.as_path()) || fs::symlink_metadata(target).is_ok() {
        return Err(invalid(
            "runtime target must be a fresh owned workspace child",
        ));
    }
    let manifest_proof = manifests(&root)?;
    let source = crate::check_runner::test_source_seal(&root)?;
    let owner = crate::native_file_ops::hold_directory(&workspace)?;
    let stage = crate::deck_assets::owned_stage(&workspace)?;
    let leaf = stage
        .path
        .file_name()
        .unwrap()
        .to_string_lossy()
        .replace('.', "-");
    let scope = workspace.join(format!("runtime-{leaf}"));
    stage.publish(&scope)?;
    let scope_hold = crate::native_file_ops::hold_directory(&scope)?;
    fs::create_dir(target)?;
    let target = target.canonicalize()?;
    let target_hold = crate::native_file_ops::hold_directory(&target)?;
    let verify = || -> io::Result<()> {
        environment.verify()?;
        compiler.verify()?;
        tools.verify()?;
        owner.check()?;
        scope_hold.check()?;
        target_hold.check()?;
        if manifests(&root)? != manifest_proof
            || crate::check_runner::test_source_seal(&root)? != source
        {
            return Err(invalid(
                "runtime sources/manifests changed during complete Cargo test",
            ));
        }
        Ok(())
    };
    verify()?;
    let mut env = BTreeMap::from([
        (
            "RUSTC".into(),
            host_path(&compiler.rustc).display().to_string(),
        ),
        (
            "RUSTDOC".into(),
            host_path(tools.path(gate_tools::Tool::Rustdoc)?)
                .display()
                .to_string(),
        ),
        (
            "CARGO_TARGET_DIR".into(),
            host_path(&target).display().to_string(),
        ),
    ]);
    let manifest = host_path(&root.join("runtime/Cargo.toml"))
        .display()
        .to_string();
    let meta_args = vec![
        "metadata".into(),
        "--locked".into(),
        "--no-deps".into(),
        "--format-version=1".into(),
        "--manifest-path".into(),
        manifest.clone(),
    ];
    let meta = child(
        &compiler.cargo,
        &meta_args,
        &root,
        &env,
        &scope.join("metadata.log"),
        cancel,
    )?;
    let targets = metadata(&meta.stdout, &root)?;
    verify()?;
    let prepare_args = vec![
        "test".into(),
        "--locked".into(),
        "--manifest-path".into(),
        manifest.clone(),
        "--workspace".into(),
        "--no-run".into(),
        "--message-format=json".into(),
        "--jobs=1".into(),
    ];
    let prepared = child(
        &compiler.cargo,
        &prepare_args,
        &root,
        &env,
        &scope.join("compile.log"),
        cancel,
    )?;
    let initial = frames(&prepared.stdout, &targets, &target)?;
    if !initial.body.trim().is_empty() {
        return Err(invalid("runtime no-run compilation emitted a test body"));
    }
    let pinned = initial
        .units
        .iter()
        .map(Pinned::new)
        .collect::<io::Result<Vec<_>>>()?;
    let mut inventories = BTreeMap::new();
    for (index, binary) in initial.units.iter().enumerate() {
        verify()?;
        let directory = &targets
            .iter()
            .find(|target| target.name == binary.name)
            .unwrap()
            .directory;
        let list = child(
            &binary.path,
            &[
                "--list".into(),
                "--format=pretty".into(),
                "--color=never".into(),
            ],
            directory,
            &env,
            &scope.join(format!("unit-{index}-list.log")),
            cancel,
        )?;
        let ignored = child(
            &binary.path,
            &[
                "--ignored".into(),
                "--list".into(),
                "--format=pretty".into(),
                "--color=never".into(),
            ],
            directory,
            &env,
            &scope.join(format!("unit-{index}-ignored.log")),
            cancel,
        )?;
        if !list.stderr.is_empty() || !ignored.stderr.is_empty() {
            return Err(invalid("runtime unit discovery emitted unexpected stderr"));
        }
        inventories.insert(
            binary.name.clone(),
            (
                policy::parse_listing(stdout(&list)?)?,
                policy::parse_listing(stdout(&ignored)?)?,
            ),
        );
    }
    verify()?;
    let proxy = proxy::Proxy::prepare(
        &root,
        &workspace,
        &scope,
        &target,
        compiler,
        tools,
        (&targets, &source, &initial.files),
    )?;
    env.extend(proxy.environment());
    let actual_args = vec![
        "test".into(),
        "--locked".into(),
        "--manifest-path".into(),
        manifest,
        "--workspace".into(),
        "--message-format=json".into(),
        "--jobs=1".into(),
        "--".into(),
        "--format=pretty".into(),
        "--color=never".into(),
    ];
    verify_artifacts(&initial.files)?;
    let actual = child(
        &compiler.cargo,
        &actual_args,
        &root,
        &env,
        &scope.join("cargo-test.log"),
        cancel,
    )?;
    let after = frames(&actual.stdout, &targets, &target)?;
    same_artifacts(&initial.files, &after.files)?;
    for (old, new) in initial.units.iter().zip(&after.units) {
        if serde_json::to_value(old)? != serde_json::to_value(new)? {
            return Err(invalid("runtime Cargo ran a different unit artifact"));
        }
    }
    for image in &pinned {
        image.check()?;
    }
    verify()?;
    proxy.verify()?;
    let calls = proxy.calls()?;
    let mut remaining = blocks(&after.body)?;
    let mut documents = Vec::new();
    let mut document_passed = 0usize;
    for (index, call) in calls
        .iter()
        .filter(|call| call.intent.kind == "doctest")
        .enumerate()
    {
        verify()?;
        let mut listing_args = call.intent.argv.clone();
        let mut listing_env = call.intent.cargo_environment.clone();
        listing_env.insert(
            "RUSTC".into(),
            host_path(&compiler.rustc).display().to_string(),
        );
        listing_env.insert(
            "RUSTDOC".into(),
            host_path(tools.path(gate_tools::Tool::Rustdoc)?)
                .display()
                .to_string(),
        );
        listing_args.extend(["--test-args".into(), "--list".into()]);
        verify_artifacts(&initial.files)?;
        let list = child(
            tools.path(gate_tools::Tool::Rustdoc)?,
            &listing_args,
            &call.intent.cwd,
            &listing_env,
            &scope.join(format!("doc-{index}-list.log")),
            cancel,
        )?;
        listing_args.extend(["--test-args".into(), "--ignored".into()]);
        verify_artifacts(&initial.files)?;
        let ignored = child(
            tools.path(gate_tools::Tool::Rustdoc)?,
            &listing_args,
            &call.intent.cwd,
            &listing_env,
            &scope.join(format!("doc-{index}-ignored.log")),
            cancel,
        )?;
        let all = doc_listing(stdout(&list)?)?;
        let ignored_names = doc_listing(stdout(&ignored)?)?;
        let proof = doc_proof(&all, &ignored_names, &call.stdout)?;
        let block = normalized_block(&call.stdout)?;
        let at = remaining
            .iter()
            .position(|candidate| candidate == &block)
            .ok_or_else(|| invalid("actual rustdoc output is absent from full Cargo transcript"))?;
        remaining.remove(at);
        document_passed += proof["passed"].as_u64().unwrap() as usize;
        documents.push(json!({"crate":call.intent.target,"actual_argv":call.intent.argv,"cwd":call.intent.cwd,"audit":call.path,"stderr_bytes":call.stderr.len(),"stderr_sha256":hash(&call.stderr),"proof":proof}));
    }
    if documents.len() != 9 || remaining.len() != 9 {
        return Err(invalid(
            "Cargo did not retain every runtime unit and rustdoc phase",
        ));
    }
    let contract = Contract {
        id: "runtime-workspace",
        scope: TargetScope::All,
        filter: None,
        ignored: IgnoredMode::Default,
        exact: false,
        threads: None,
        original_args: ORIGINAL,
    };
    let mut units = Vec::new();
    let mut passed = 0usize;
    for binary in &initial.units {
        let (all, ignored) = &inventories[&binary.name];
        let (at, proof) = remaining
            .iter()
            .enumerate()
            .find_map(|(index, block)| {
                policy::verify_run(&contract, all, ignored, block)
                    .ok()
                    .map(|proof| (index, proof))
            })
            .ok_or_else(|| {
                invalid("runtime unit output does not match its complete sealed inventory")
            })?;
        remaining.remove(at);
        passed += proof.passed;
        units.push(json!({"crate":binary.name,"path":binary.path,"sha256":binary.sha256,"all":all,"declared_ignored":ignored,"executed":proof.executed,"passed":proof.passed,"ignored":proof.ignored}));
    }
    if passed == 0 || !remaining.is_empty() {
        return Err(invalid(
            "runtime workspace executed zero units or left unaccounted output",
        ));
    }
    verify_artifacts(&initial.files)?;
    verify()?;
    proxy.verify()?;
    let report = json!({"kind":"native-runtime-workspace/1","original_cargo_args":ORIGINAL,"actual_cargo_args":actual_args,"root":root,"workspace":workspace,"target":target,"scope":scope,"source_sha256":source,"recipe":env!("BENTOO_COMPILED_RECIPE"),"environment":environment.proof(),"tools":tools.proof(),"manifests":manifest_proof,"targets":targets,"unit_tests":units,"doctests":documents,"unit_passed":passed,"doctest_passed":document_passed,"actual_rustdoc_phases":9,"complete":true,"release_eligible":false});
    write_new(
        &scope.join("report.json"),
        &serde_json::to_vec_pretty(&report)?,
    )?;
    Ok(report)
}

pub(super) fn proxy_dispatch(args: &[String]) -> io::Result<Option<i32>> {
    proxy::dispatch(args)
}

fn owned_workspace(root: &Path, workspace: &Path) -> io::Result<()> {
    if workspace.parent() != Some(root.join("tools/bentoo-cli/.cache/rust-gates").as_path())
        || !workspace
            .file_name()
            .is_some_and(|name| name.to_string_lossy().starts_with("run-"))
    {
        return Err(invalid(
            "runtime requires an owned rust-gates run workspace",
        ));
    }
    Ok(())
}
