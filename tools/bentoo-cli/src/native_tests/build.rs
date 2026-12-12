// SPDX-License-Identifier: MIT
use super::*;
fn find(name: &str) -> io::Result<PathBuf> {
    let path = std::env::var_os("PATH").ok_or_else(|| invalid("PATH is missing"))?;
    for dir in std::env::split_paths(&path) {
        let candidate = dir.join(if cfg!(windows) {
            format!("{name}.exe")
        } else {
            name.into()
        });
        if candidate.is_file() {
            return candidate.canonicalize();
        }
    }
    Err(invalid(format!("native {name} executable not found")))
}
fn native(path: &Path) -> io::Result<String> {
    let bytes = read(path, 256 << 20)?;
    if !(bytes.starts_with(b"MZ")
        || bytes.starts_with(b"\x7fELF")
        || bytes.starts_with(&[0xcf, 0xfa, 0xed, 0xfe])
        || bytes.starts_with(&[0xca, 0xfe, 0xba, 0xbe]))
    {
        return Err(invalid("native Rust tool is not a native executable image"));
    }
    Ok(hash(bytes))
}
fn probe(
    program: &Path,
    args: &[&str],
    root: &Path,
    log: &Path,
    cancel: &AtomicBool,
) -> io::Result<String> {
    let result = child(
        program,
        &args.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
        root,
        &BTreeMap::new(),
        log,
        cancel,
    )?;
    if !result.stderr.is_empty() {
        return Err(invalid(format!(
            "native tool probe produced stderr: {}",
            log.display()
        )));
    }
    Ok(stdout(&result)?.trim().to_owned())
}
impl Compiler {
    pub(super) fn capture(root: &Path, stage: &Path, cancel: &AtomicBool) -> io::Result<Self> {
        let rustup = find("rustup")?;
        let before = native(&rustup)?;
        let cargo = PathBuf::from(probe(
            &rustup,
            &["which", "cargo"],
            root,
            &stage.join("cargo-path.log"),
            cancel,
        )?)
        .canonicalize()?;
        let rustc = PathBuf::from(probe(
            &rustup,
            &["which", "rustc"],
            root,
            &stage.join("rustc-path.log"),
            cancel,
        )?)
        .canonicalize()?;
        let cargo_sha256 = native(&cargo)?;
        let rustc_sha256 = native(&rustc)?;
        let version = probe(
            &rustc,
            &["-vV"],
            root,
            &stage.join("rustc-version.log"),
            cancel,
        )?;
        if !version.starts_with("rustc ") {
            return Err(invalid("unexpected native rustc version response"));
        }
        let host = version
            .lines()
            .find_map(|l| l.strip_prefix("host: "))
            .filter(|s| !s.is_empty())
            .ok_or_else(|| invalid("rustc host triple missing"))?
            .to_string();
        let sysroot = PathBuf::from(probe(
            &rustc,
            &["--print", "sysroot"],
            root,
            &stage.join("sysroot.log"),
            cancel,
        )?)
        .canonicalize()?;
        let cargo_version = probe(
            &cargo,
            &["-vV"],
            root,
            &stage.join("cargo-version.log"),
            cancel,
        )?;
        if !cargo_version.starts_with("cargo ") {
            return Err(invalid("unexpected native Cargo version response"));
        }
        if native(&rustup)? != before {
            return Err(invalid("Rust toolchain resolver changed during discovery"));
        }
        let home = std::env::var_os("CARGO_HOME")
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
                    .map(|h| PathBuf::from(h).join(".cargo"))
            })
            .ok_or_else(|| invalid("Cargo home is unavailable"))?;
        let out = Self {
            cargo,
            cargo_sha256,
            rustc,
            rustc_sha256,
            sysroot,
            host,
            version: format!("{version}\n{cargo_version}"),
            cargo_home: home.canonicalize()?,
        };
        out.verify()?;
        Ok(out)
    }
    pub(super) fn verify(&self) -> io::Result<()> {
        if native(&self.cargo)? != self.cargo_sha256 || native(&self.rustc)? != self.rustc_sha256 {
            return Err(invalid("native Rust compiler changed after capture"));
        }
        Ok(())
    }
}
fn parse_cargo(
    stdout: &[u8],
    root: &Path,
    workspace: &Path,
    package: &Value,
) -> io::Result<Vec<Binary>> {
    let mut result = Vec::new();
    let mut finished = false;
    let mut paths = BTreeSet::new();
    for line in std::str::from_utf8(stdout).map_err(invalid)?.lines() {
        if line.trim().is_empty() {
            continue;
        }
        if finished {
            return Err(invalid("Cargo output after final build frame"));
        }
        let event: Value = serde_json::from_str(line)
            .map_err(|_| invalid("Cargo did not emit complete JSON evidence"))?;
        match event["reason"].as_str() {
            Some("build-finished") => {
                if event["success"] != true {
                    return Err(invalid("Cargo compilation failed"));
                }
                finished = true;
            }
            Some("compiler-artifact") => {
                if event["package_id"] != package["id"] {
                    continue;
                }
                let Some(executable) = event["executable"].as_str() else {
                    continue;
                };
                let path = PathBuf::from(executable).canonicalize()?;
                if !path.starts_with(workspace) {
                    return Err(invalid(
                        "Cargo executable escaped its fresh target workspace",
                    ));
                }
                if !paths.insert(path.clone()) {
                    return Err(invalid("duplicate Cargo executable frame"));
                }
                let manifest = PathBuf::from(
                    event["manifest_path"]
                        .as_str()
                        .ok_or_else(|| invalid("Cargo artifact manifest missing"))?,
                )
                .canonicalize()?;
                if manifest != root.join("tools/bentoo-cli/Cargo.toml").canonicalize()? {
                    return Err(invalid("Cargo artifact belongs to another manifest"));
                }
                let kinds = event["target"]["kind"]
                    .as_array()
                    .ok_or_else(|| invalid("Cargo target kinds missing"))?;
                if kinds.len() != 1 || !matches!(kinds[0].as_str(), Some("bin" | "test")) {
                    return Err(invalid("unreviewed executable Cargo target kind"));
                }
                let source = PathBuf::from(
                    event["target"]["src_path"]
                        .as_str()
                        .ok_or_else(|| invalid("Cargo source path missing"))?,
                )
                .canonicalize()?;
                if !source.starts_with(root.join("tools/bentoo-cli")) {
                    return Err(invalid("Cargo executable source escaped the package"));
                }
                let bytes = read(&path, 256 << 20)?;
                let test = event["profile"]["test"]
                    .as_bool()
                    .ok_or_else(|| invalid("Cargo test profile missing"))?;
                if !test && (kinds[0] != "bin" || event["target"]["name"] != "bentoo") {
                    return Err(invalid("unexpected supporting Cargo executable"));
                }
                let links = crate::native_file_ops::file_link_count(&path)?;
                result.push(Binary {
                    path,
                    bytes: bytes.len() as u64,
                    sha256: hash(bytes),
                    name: event["target"]["name"]
                        .as_str()
                        .ok_or_else(|| invalid("Cargo target name missing"))?
                        .into(),
                    kind: kinds[0].as_str().unwrap().into(),
                    source,
                    test,
                    links,
                });
            }
            Some("compiler-message" | "build-script-executed") => {}
            _ => return Err(invalid("unreviewed Cargo compilation evidence frame")),
        }
    }
    if !finished
        || !result
            .iter()
            .any(|b| b.test && b.kind == "bin" && b.name == "bentoo")
    {
        return Err(invalid(
            "Cargo test compilation is incomplete or lacks the CLI test binary",
        ));
    }
    validate_registry(root, workspace, package, &result)?;
    result.sort_by(|a, b| a.name.cmp(&b.name).then(a.test.cmp(&b.test)));
    Ok(result)
}
// Fresh compiler frames and cached receipts obey exactly the same complete
// target coverage contract. A valid hash of one image cannot prove the suite.
fn validate_registry(
    root: &Path,
    workspace: &Path,
    package: &Value,
    result: &[Binary],
) -> io::Result<()> {
    let mut paths = BTreeSet::new();
    for binary in result {
        if !binary.path.starts_with(workspace.join("target"))
            || binary.path.canonicalize()? != binary.path
            || !paths.insert(binary.path.clone())
            || !binary.source.starts_with(root.join("tools/bentoo-cli"))
            || !matches!(binary.kind.as_str(), "bin" | "test")
            || !binary.test && (binary.kind != "bin" || binary.name != "bentoo")
        {
            return Err(invalid(
                "native test registry contains an unreviewed or repeated executable",
            ));
        }
    }
    let expected = package["targets"]
        .as_array()
        .ok_or_else(|| invalid("Cargo package targets missing"))?
        .iter()
        .filter(|t| t["kind"][0] != "custom-build")
        .map(|t| {
            Ok((
                t["name"]
                    .as_str()
                    .ok_or_else(|| invalid("Cargo target name missing"))?
                    .to_string(),
                t["kind"][0]
                    .as_str()
                    .ok_or_else(|| invalid("Cargo target kind missing"))?
                    .to_string(),
                PathBuf::from(
                    t["src_path"]
                        .as_str()
                        .ok_or_else(|| invalid("Cargo target source missing"))?,
                )
                .canonicalize()?,
            ))
        })
        .collect::<io::Result<BTreeSet<_>>>()?;
    let mut actual = BTreeSet::new();
    for binary in result.iter().filter(|b| b.test) {
        if !actual.insert((
            binary.name.clone(),
            binary.kind.clone(),
            binary.source.clone(),
        )) {
            return Err(invalid("repeated Cargo test target identity"));
        }
    }
    if expected != actual {
        return Err(invalid(
            "Cargo artifact evidence omits or adds an executable test target",
        ));
    }
    if result
        .iter()
        .filter(|b| !b.test && b.name == "bentoo" && b.kind == "bin")
        .count()
        != 1
    {
        return Err(invalid(
            "Cargo did not seal the integration tests' supporting CLI image",
        ));
    }
    Ok(())
}
pub(super) fn metadata_args(root: &Path) -> Vec<String> {
    vec![
        "metadata".into(),
        "--no-deps".into(),
        "--format-version=1".into(),
        "--locked".into(),
        "--manifest-path".into(),
        host_path(&root.join("tools/bentoo-cli/Cargo.toml"))
            .display()
            .to_string(),
    ]
}
pub(super) fn package(metadata: &[u8], root: &Path) -> io::Result<Value> {
    let m: Value = serde_json::from_slice(metadata).map_err(invalid)?;
    let manifest = root.join("tools/bentoo-cli/Cargo.toml").canonicalize()?;
    let manifest_text = String::from_utf8(read(&manifest, 1 << 20)?).map_err(invalid)?;
    if regex::Regex::new(r"(?m)^\s*harness\s*=\s*false\b")
        .map_err(invalid)?
        .is_match(&manifest_text)
    {
        return Err(invalid(
            "native test contracts require the standard Rust test harness",
        ));
    }
    let packages = m["packages"]
        .as_array()
        .ok_or_else(|| invalid("Cargo metadata packages missing"))?;
    let package = packages
        .iter()
        .find(|p| {
            p["manifest_path"]
                .as_str()
                .is_some_and(|s| Path::new(s).canonicalize().ok().as_ref() == Some(&manifest))
        })
        .ok_or_else(|| invalid("Cargo metadata did not identify the CLI package"))?;
    if package["name"] != "bentoo-cli" {
        return Err(invalid("Cargo metadata package name changed"));
    }
    let targets = package["targets"]
        .as_array()
        .ok_or_else(|| invalid("Cargo metadata targets missing"))?;
    for t in targets {
        let kinds = t["kind"]
            .as_array()
            .ok_or_else(|| invalid("Cargo metadata target kind missing"))?;
        if kinds.len() != 1 || !matches!(kinds[0].as_str(), Some("bin" | "test" | "custom-build")) {
            return Err(invalid(
                "native Cargo contracts do not cover library doctests, examples or benchmarks",
            ));
        }
        if kinds[0] == "bin" && t["name"] != "bentoo" {
            return Err(invalid("unreviewed CLI binary Cargo target"));
        }
        if kinds[0] != "custom-build" && t["test"] != true {
            return Err(invalid(
                "native contracts refuse disabled executable Cargo tests",
            ));
        }
    }
    Ok(package.clone())
}

pub(super) fn prepare(root: &Path, fresh: bool, cancel: &AtomicBool) -> io::Result<Prepared> {
    crate::deck_assets::direct(root)?;
    crate::deck_assets::check_recipe(root)?;
    let source = crate::check_runner::test_source_seal(root)?;
    let parent = root.join("tools/bentoo-cli/.cache/rust-tests");
    let directory = crate::artifact_output::ensure_directory(&parent)?;
    let parent = directory.path().to_path_buf();
    let probes = crate::deck_assets::owned_stage(directory.path())?;
    let compiler = Compiler::capture(root, &probes.path, cancel)?;
    let environment =
        environment::BuildEnvironment::capture(root, &compiler.cargo_home, &compiler.host)?;
    let environment_proof = environment.proof();
    let key = hash(serde_json::to_vec(
        &json!({"format":1,"root":root,"source":source,"recipe":env!("BENTOO_COMPILED_RECIPE"),"compiler":compiler,"environment":environment_proof}),
    )?);
    let pointer = parent.join(format!("ready-{key}.json"));
    if !fresh {
        if let Some(bytes) = crate::home_web_serve::read_verified_file(&pointer, 8 << 20)? {
            let receipt: Receipt = serde_json::from_slice(&bytes).map_err(invalid)?;
            if receipt.format != 1
                || receipt.root != root
                || receipt.source_sha256 != source
                || receipt.recipe != env!("BENTOO_COMPILED_RECIPE")
                || serde_json::to_value(&receipt.compiler)? != serde_json::to_value(&compiler)?
                || receipt.environment != environment_proof
                || receipt.workspace.parent() != Some(parent.as_path())
                || !receipt
                    .workspace
                    .file_name()
                    .is_some_and(|s| s.to_string_lossy().starts_with("build-"))
            {
                return Err(invalid(
                    "native test receipt identity differs; explicit --fresh recompilation required",
                ));
            }
            let held = crate::native_file_ops::hold_directory(&receipt.workspace)?;
            let metadata = child(
                &compiler.cargo,
                &metadata_args(root),
                root,
                &BTreeMap::new(),
                &probes.path.join("metadata.log"),
                cancel,
            )?;
            if package(&metadata.stdout, root)? != receipt.package {
                return Err(invalid(
                    "cached Cargo package metadata differs from current source",
                ));
            }
            validate_registry(
                root,
                &receipt.workspace,
                &receipt.package,
                &receipt.binaries,
            )?;
            let prepared = Prepared {
                receipt,
                environment,
                _root: held,
            };
            prepared.verify()?;
            return Ok(prepared);
        }
    }
    let stage = crate::deck_assets::owned_stage(directory.path())?;
    let nonce = stage
        .path
        .file_name()
        .unwrap()
        .to_string_lossy()
        .replace('.', "-");
    let workspace = parent.join(format!("build-{nonce}"));
    stage.publish(&workspace)?;
    let held = crate::native_file_ops::hold_directory(&workspace)?;
    let mut env = BTreeMap::new();
    env.insert(
        "CARGO_TARGET_DIR".into(),
        host_path(&workspace.join("target")).display().to_string(),
    );
    // Cargo itself must use the compiler whose bytes/version we sealed, even
    // if another rustc shim appears earlier on the inherited PATH later.
    env.insert(
        "RUSTC".into(),
        host_path(&compiler.rustc).display().to_string(),
    );
    // A fresh target directory means Cargo's mtime cache cannot bless an old
    // executable. Reuse is only through our source/tool/config/hash receipt.
    let metadata = child(
        &compiler.cargo,
        &metadata_args(root),
        root,
        &env,
        &workspace.join("metadata.log"),
        cancel,
    )?;
    let package = package(&metadata.stdout, root)?;
    let args = vec![
        "test".into(),
        "--no-run".into(),
        "--locked".into(),
        "--message-format=json".into(),
        "--manifest-path".into(),
        host_path(&root.join("tools/bentoo-cli/Cargo.toml"))
            .display()
            .to_string(),
        "--jobs=1".into(),
    ];
    let output = child(
        &compiler.cargo,
        &args,
        root,
        &env,
        &workspace.join("compile.log"),
        cancel,
    )?;
    let binaries = parse_cargo(&output.stdout, root, &workspace, &package)?;
    environment.verify()?;
    compiler.verify()?;
    held.check()?;
    directory.check()?;
    if crate::check_runner::test_source_seal(root)? != source {
        return Err(invalid("native test source changed while Cargo compiled"));
    }
    let receipt = Receipt {
        format: 1,
        root: root.into(),
        source_sha256: source,
        recipe: env!("BENTOO_COMPILED_RECIPE").into(),
        compiler,
        environment: environment_proof,
        package,
        workspace,
        binaries,
    };
    write_new(
        &receipt.workspace.join("receipt.json"),
        &serde_json::to_vec_pretty(&receipt)?,
    )?;
    let previous = crate::home_web_serve::read_verified_file(&pointer, 8 << 20)?;
    crate::artifact_output::write_artifact_unaliased(
        root,
        &pointer,
        &serde_json::to_vec_pretty(&receipt)?,
        previous.as_deref(),
        &[
            root.join("tools/bentoo-cli/Cargo.toml"),
            root.join("tools/bentoo-cli/Cargo.lock"),
        ],
        None,
        &mut || {
            environment.verify()?;
            if crate::check_runner::test_source_seal(root)? != receipt.source_sha256 {
                return Err(invalid(
                    "native Rust source changed before receipt publication",
                ));
            }
            Ok(())
        },
    )?;
    let prepared = Prepared {
        receipt,
        environment,
        _root: held,
    };
    prepared.verify()?;
    Ok(prepared)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cargo_json_requires_every_metadata_target_and_actual_local_images() {
        let stage =
            crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize().unwrap()).unwrap();
        let root = stage.path.join("root");
        let work = stage.path.join("build");
        for dir in [
            root.join("tools/bentoo-cli/src"),
            root.join("tools/bentoo-cli/tests"),
            work.join("target"),
        ] {
            fs::create_dir_all(dir).unwrap();
        }
        let manifest = root.join("tools/bentoo-cli/Cargo.toml");
        fs::write(&manifest, "[package]\nname='bentoo-cli'\nversion='0.1.0'\n").unwrap();
        let mut targets = vec![];
        let mut frames = vec![];
        for (name, kind, test, source) in [
            ("bentoo", "bin", true, "src/main.rs"),
            ("fixture", "test", true, "tests/fixture.rs"),
            ("bentoo", "bin", false, "src/main.rs"),
        ] {
            let source = root.join("tools/bentoo-cli").join(source);
            fs::write(&source, "// fixture").unwrap();
            let exe = work.join("target").join(format!("{name}-{test}.exe"));
            fs::write(&exe, b"MZfixture image").unwrap();
            let target = json!({"name":name,"kind":[kind],"src_path":source,"test":true});
            if test {
                targets.push(target.clone());
            }
            frames.push(json!({"reason":"compiler-artifact","package_id":"local","manifest_path":manifest,"executable":exe,"target":target,"profile":{"test":test}}));
        }
        let package =
            json!({"id":"local","name":"bentoo-cli","manifest_path":manifest,"targets":targets});
        let encode = |frames: &[Value]| {
            let mut s = frames
                .iter()
                .map(|e| serde_json::to_string(e).unwrap())
                .collect::<Vec<_>>()
                .join("\n");
            s.push_str("\n{\"reason\":\"build-finished\",\"success\":true}\n");
            s
        };
        let complete = encode(&frames);
        let registry = parse_cargo(complete.as_bytes(), &root, &work, &package).unwrap();
        assert_eq!(registry.len(), 3);
        validate_registry(&root, &work, &package, &registry).unwrap();
        for index in 0..registry.len() {
            let mut truncated = registry.clone();
            truncated.remove(index);
            assert!(validate_registry(&root, &work, &package, &truncated).is_err());
        }
        let mut repeated = registry.clone();
        repeated.push(registry[0].clone());
        assert!(validate_registry(&root, &work, &package, &repeated).is_err());
        for index in 0..frames.len() {
            let mut missing = frames.clone();
            missing.remove(index);
            assert!(parse_cargo(encode(&missing).as_bytes(), &root, &work, &package).is_err());
        }
        let mut duplicate = frames.clone();
        duplicate.push(frames[0].clone());
        assert!(parse_cargo(encode(&duplicate).as_bytes(), &root, &work, &package).is_err());
        let mut escaped = frames;
        escaped[0]["executable"] = json!(std::env::current_exe().unwrap());
        assert!(parse_cargo(encode(&escaped).as_bytes(), &root, &work, &package).is_err());
        assert!(parse_cargo(
            b"{\"reason\":\"build-finished\",\"success\":true}\n",
            &root,
            &work,
            &package
        )
        .is_err());
        assert!(parse_cargo(b"not-json", &root, &work, &package).is_err());
        let metadata = json!({"packages":[package]});
        assert!(super::package(&serde_json::to_vec(&metadata).unwrap(), &root).is_ok());
        let mut library = metadata;
        library["packages"][0]["targets"][0]["kind"] = json!(["lib"]);
        assert!(super::package(&serde_json::to_vec(&library).unwrap(), &root).is_err());
    }
}
