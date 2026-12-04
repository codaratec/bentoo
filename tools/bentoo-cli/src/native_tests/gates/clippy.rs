// SPDX-License-Identifier: MIT
use super::*;
fn expected(package: &Value) -> io::Result<BTreeSet<(String, String, PathBuf, bool)>> {
    let mut expected = BTreeSet::new();
    for target in package["targets"]
        .as_array()
        .ok_or_else(|| invalid("Clippy metadata targets missing"))?
    {
        let kind = target["kind"][0]
            .as_str()
            .ok_or_else(|| invalid("Clippy target kind missing"))?;
        if kind == "custom-build" {
            continue;
        }
        if !matches!(kind, "bin" | "test") || target["test"] != true {
            return Err(invalid("Clippy target coverage changed"));
        }
        let name = target["name"]
            .as_str()
            .ok_or_else(|| invalid("Clippy target name missing"))?
            .to_string();
        let path = PathBuf::from(
            target["src_path"]
                .as_str()
                .ok_or_else(|| invalid("Clippy source missing"))?,
        )
        .canonicalize()?;
        expected.insert((name.clone(), kind.to_string(), path.clone(), true));
        if kind == "bin" {
            expected.insert((name, kind.to_string(), path, false));
        }
    }
    if expected.is_empty() {
        return Err(invalid("Clippy selected no reviewed targets"));
    }
    Ok(expected)
}
fn compilation(bytes: &[u8], root: &Path, target_dir: &Path, package: &Value) -> io::Result<Value> {
    let mut finished = false;
    let mut seen = BTreeSet::new();
    let mut artifacts = vec![];
    for line in std::str::from_utf8(bytes)
        .map_err(invalid)?
        .lines()
        .filter(|l| !l.trim().is_empty())
    {
        if finished {
            return Err(invalid("Clippy output followed its final build frame"));
        }
        let frame: Value = serde_json::from_str(line)
            .map_err(|_| invalid("Clippy did not emit complete Cargo JSON"))?;
        match frame["reason"].as_str() {
            Some("build-finished") => {
                if frame["success"] != true {
                    return Err(invalid("Clippy compilation did not pass"));
                }
                finished = true;
            }
            Some("compiler-artifact") => {
                if frame["package_id"] != package["id"] {
                    continue;
                }
                let kind = frame["target"]["kind"]
                    .as_array()
                    .filter(|a| a.len() == 1)
                    .and_then(|a| a[0].as_str())
                    .ok_or_else(|| invalid("Clippy artifact kind missing"))?;
                if kind == "custom-build" {
                    continue;
                }
                let manifest = PathBuf::from(
                    frame["manifest_path"]
                        .as_str()
                        .ok_or_else(|| invalid("Clippy manifest missing"))?,
                )
                .canonicalize()?;
                if manifest != root.join("tools/bentoo-cli/Cargo.toml").canonicalize()? {
                    return Err(invalid("Clippy artifact has another manifest"));
                }
                let source = PathBuf::from(
                    frame["target"]["src_path"]
                        .as_str()
                        .ok_or_else(|| invalid("Clippy artifact source missing"))?,
                )
                .canonicalize()?;
                let name = frame["target"]["name"]
                    .as_str()
                    .ok_or_else(|| invalid("Clippy artifact name missing"))?;
                let test = frame["profile"]["test"]
                    .as_bool()
                    .ok_or_else(|| invalid("Clippy profile missing"))?;
                if !seen.insert((name.to_string(), kind.to_string(), source.clone(), test)) {
                    return Err(invalid("repeated Clippy target artifact"));
                }
                let filenames = frame["filenames"]
                    .as_array()
                    .filter(|a| !a.is_empty())
                    .ok_or_else(|| invalid("Clippy artifact filenames missing"))?;
                let mut outputs = vec![];
                for filename in filenames {
                    let path = PathBuf::from(
                        filename
                            .as_str()
                            .ok_or_else(|| invalid("Clippy output filename missing"))?,
                    )
                    .canonicalize()?;
                    if !path.starts_with(target_dir) {
                        return Err(invalid("Clippy output escaped its owned target directory"));
                    }
                    let contents = read(&path, 256 << 20)?;
                    outputs
                        .push(json!({"path":path,"sha256":hash(&contents),"bytes":contents.len()}));
                }
                artifacts.push(
                    json!({"name":name,"kind":kind,"source":source,"test":test,"outputs":outputs}),
                );
            }
            Some("compiler-message" | "build-script-executed") => {}
            _ => return Err(invalid("unreviewed Clippy Cargo frame")),
        }
    }
    if !finished || seen != expected(package)? {
        return Err(invalid("Clippy omitted or added a whole package target"));
    }
    Ok(json!({"artifacts":artifacts,"build_finished":true}))
}
pub(super) fn run(
    root: &Path,
    compiler: &Compiler,
    tools: &GateTools,
    workspace: &Path,
    cancel: &AtomicBool,
) -> io::Result<Value> {
    let target = workspace.join("clippy-target");
    if target.exists() {
        return Err(invalid("Clippy requires a fresh owned target directory"));
    }
    let env = compiler_env(compiler, &target);
    let metadata = child(
        &compiler.cargo,
        &build::metadata_args(root),
        root,
        &env,
        &workspace.join("clippy-metadata.log"),
        cancel,
    )?;
    let package = build::package(&metadata.stdout, root)?;
    let args = vec![
        "clippy".into(),
        "--locked".into(),
        "--manifest-path".into(),
        host_path(&root.join("tools/bentoo-cli/Cargo.toml"))
            .display()
            .to_string(),
        "--all-targets".into(),
        "--message-format=json".into(),
        "--".into(),
        "-Dwarnings".into(),
    ];
    let log = workspace.join("clippy.log");
    let output = child(
        tools.path(Tool::CargoClippy)?,
        &args,
        root,
        &env,
        &log,
        cancel,
    )?;
    let target = target.canonicalize()?;
    let proof = compilation(&output.stdout, root, &target, &package)?;
    Ok(
        json!({"phase":"cli-clippy","original_run":CORE_LINES[3],"program":tools.path(Tool::CargoClippy)?,"driver":tools.path(Tool::ClippyDriver)?,"arguments":args,"compilation":proof,"exit_code":output.code,"milliseconds":output.ms,"log":log,"log_sha256":hash(read(&log,LIMIT)?),"complete":true}),
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clippy_full_target_registry_and_success_frame_are_required() {
        let stage =
            crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize().unwrap()).unwrap();
        let root = stage.path.join("root");
        let target = stage.path.join("target");
        fs::create_dir_all(root.join("tools/bentoo-cli/src")).unwrap();
        fs::create_dir(&target).unwrap();
        let manifest = root.join("tools/bentoo-cli/Cargo.toml");
        fs::write(&manifest, b"fixture").unwrap();
        let source = root.join("tools/bentoo-cli/src/main.rs");
        fs::write(&source, b"fn main(){}").unwrap();
        let metadata = json!({"id":"local","targets":[{"name":"bentoo","kind":["bin"],"src_path":source,"test":true}]});
        let mut frames = vec![];
        for test in [false, true] {
            let path = target.join(format!("artifact-{test}.rmeta"));
            fs::write(&path, b"real fixture metadata").unwrap();
            frames.push(json!({"reason":"compiler-artifact","package_id":"local","manifest_path":manifest,"target":{"name":"bentoo","kind":["bin"],"src_path":source},"profile":{"test":test},"filenames":[path]}));
        }
        let encode = |frames: &[Value]| {
            format!(
                "{}\n{{\"reason\":\"build-finished\",\"success\":true}}\n",
                frames
                    .iter()
                    .map(|f| f.to_string())
                    .collect::<Vec<_>>()
                    .join("\n")
            )
        };
        assert!(compilation(encode(&frames).as_bytes(), &root, &target, &metadata).is_ok());
        for i in 0..2 {
            let mut missing = frames.clone();
            missing.remove(i);
            assert!(compilation(encode(&missing).as_bytes(), &root, &target, &metadata).is_err());
        }
        let mut duplicate = frames.clone();
        duplicate.push(frames[0].clone());
        assert!(compilation(encode(&duplicate).as_bytes(), &root, &target, &metadata).is_err());
        assert!(compilation(
            b"{\"reason\":\"build-finished\",\"success\":true}\n",
            &root,
            &target,
            &metadata
        )
        .is_err());
        assert!(compilation(b"", &root, &target, &metadata).is_err());
        assert!(compilation(
            encode(&frames)
                .replace("\"success\":true", "\"success\":false")
                .as_bytes(),
            &root,
            &target,
            &metadata
        )
        .is_err());
    }
}
