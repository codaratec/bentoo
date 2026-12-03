// SPDX-License-Identifier: MIT
//! Evaluate actual worker module exports in the existing private-auth worker.
//! esbuild first externalizes every import, permitting graph admission before
//! the final compiler can read any imported file. Only bounded relative ESM
//! source modules are staged; Node, packages, computed imports and IO refuse.
use super::*;
use std::{
    collections::{BTreeSet, VecDeque},
    fs,
    process::Command,
};
fn compile(
    executable: &Path,
    input: &Path,
    output: &Path,
    metafile: &Path,
    extra: &[String],
) -> io::Result<Value> {
    let result = Command::new(executable)
        .arg(input)
        .args([
            "--bundle",
            "--format=esm",
            "--platform=browser",
            "--target=chrome120",
            "--tree-shaking=false",
            "--supported:dynamic-import=false",
            "--log-level=warning",
        ])
        .args(extra)
        .arg(format!("--metafile={}", metafile.display()))
        .arg(format!("--outfile={}", output.display()))
        .env_remove("NODE_OPTIONS")
        .env_remove("NODE_PATH")
        .output()?;
    if !result.status.success() {
        return Err(invalid(format!(
            "sign-in native module compiler refused source: {}",
            String::from_utf8_lossy(&result.stderr)
        )));
    }
    // Diagnostics are never an alternative module provider or ignored fallback.
    if !result.stderr.is_empty() {
        return Err(invalid(format!(
            "sign-in source needs an unsupported compiler capability: {}",
            String::from_utf8_lossy(&result.stderr)
        )));
    }
    serde_json::from_slice(&fs::read(metafile)?).map_err(invalid)
}
fn module_path(parent: &Path, specifier: &str) -> io::Result<PathBuf> {
    if !specifier.starts_with("./") && !specifier.starts_with("../") {
        return Err(invalid(
            "sign-in worker imports must be relative ESM modules",
        ));
    }
    if specifier.contains(['\\', ':', '?', '#', '\0']) {
        return Err(invalid("unsupported sign-in module specifier"));
    }
    let mut out = parent.to_path_buf();
    for part in specifier.split('/') {
        match part {
            "." => {}
            ".." => {
                if !out.pop() {
                    return Err(invalid("sign-in module escaped its src directory"));
                }
            }
            "" => return Err(invalid("empty sign-in module component")),
            part => out.push(part),
        }
    }
    if !out.starts_with("src")
        || !matches!(out.extension().and_then(|v| v.to_str()), Some("js" | "mjs"))
    {
        return Err(invalid(
            "sign-in module graph permits only src-relative .js/.mjs sources",
        ));
    }
    Ok(out)
}
pub(super) fn bundle(
    root: &Path,
    dir: &Path,
    snapshot: &mut InputSnapshot,
    stage: &crate::deck_assets::Stage,
) -> io::Result<String> {
    let native = crate::deps::prepare(root)?;
    let executable = stage.path.join(if cfg!(windows) {
        "esbuild.exe"
    } else {
        "esbuild"
    });
    let bytes = snapshot.read(&native.esbuild, 64 * 1024 * 1024)?;
    if hash(&bytes) != native.esbuild_sha256 {
        return Err(invalid(
            "sign-in native compiler differs from its locked source archive",
        ));
    }
    stage.owned()?;
    fs::write(&executable, &bytes)?;
    fs::set_permissions(&executable, fs::metadata(&native.esbuild)?.permissions())?;
    let raw = stage.path.join("raw");
    let transformed = stage.path.join("modules");
    fs::create_dir(&raw)?;
    fs::create_dir(&transformed)?;
    let mut pending = VecDeque::from([PathBuf::from("src/worker.js")]);
    let mut seen = BTreeSet::new();
    let mut directories = BTreeSet::new();
    let mut count = 0;
    while let Some(relative) = pending.pop_front() {
        if !seen.insert(relative.clone()) {
            continue;
        }
        count += 1;
        if count > 128 {
            return Err(invalid("sign-in source module count exceeds128"));
        }
        let source_path = dir.join(&relative);
        let mut parent = source_path.parent();
        while let Some(p) = parent {
            if !p.starts_with(dir) {
                return Err(invalid("sign-in source ancestor escaped root"));
            }
            if directories.insert(p.to_path_buf()) {
                snapshot.directory(p)?;
            }
            if p == dir {
                break;
            }
            parent = p.parent();
        }
        let source = snapshot.read(&source_path, 2 * 1024 * 1024)?;
        std::str::from_utf8(&source).map_err(|_| invalid("sign-in module is not UTF-8"))?;
        let input = raw.join(&relative);
        let output = transformed.join(&relative);
        fs::create_dir_all(input.parent().unwrap())?;
        fs::create_dir_all(output.parent().unwrap())?;
        stage.owned()?;
        fs::write(&input, source)?;
        let metafile = stage.path.join(format!("external-{count}.json"));
        let original_url = reqwest::Url::from_file_path(&source_path)
            .map_err(|_| invalid("sign-in original module URL cannot be represented"))?;
        let meta = compile(
            &executable,
            &input,
            &output,
            &metafile,
            &[
                "--external:*".into(),
                format!("--define:import.meta.url={}", json!(original_url.as_str())),
            ],
        )?;
        let text = fs::read_to_string(&output)?;
        // Computed imports/require cannot be silently frozen to undefined or a
        // caught runtime error. The native AST lowering leaves this helper for
        // every unbundled dynamic import. Unknown import.meta APIs also refuse.
        if text.contains("__require") || text.contains("import.meta") {
            return Err(invalid(
                "sign-in module uses unsupported dynamic import/require or import.meta capability",
            ));
        }
        let inputs = meta["inputs"]
            .as_object()
            .ok_or_else(|| invalid("sign-in compiler has no source graph"))?;
        if inputs.len() != 1 {
            return Err(invalid(
                "external-all compiler read unexpected source inputs",
            ));
        }
        for module in inputs.values() {
            for import in module["imports"]
                .as_array()
                .ok_or_else(|| invalid("sign-in compiler source import list missing"))?
            {
                if import["kind"] != "import-statement" || import["external"] != true {
                    return Err(invalid("unsupported sign-in source import kind/provider"));
                }
                let specifier = import["path"]
                    .as_str()
                    .ok_or_else(|| invalid("sign-in import path is not literal"))?;
                pending.push_back(module_path(relative.parent().unwrap(), specifier)?);
            }
        }
    }
    let output = stage.path.join("worker.mjs");
    let meta = compile(
        &executable,
        &transformed.join("src/worker.js"),
        &output,
        &stage.path.join("bundle-meta.json"),
        &[],
    )?;
    if meta["outputs"].as_object().is_none_or(|outputs| {
        outputs
            .values()
            .any(|v| v["imports"].as_array().is_none_or(|i| !i.is_empty()))
    }) {
        return Err(invalid("sign-in final module retains an external import"));
    }
    let expected = seen
        .iter()
        .map(|p| transformed.join(p).canonicalize())
        .collect::<io::Result<BTreeSet<_>>>()?;
    let actual = meta["inputs"]
        .as_object()
        .ok_or_else(|| invalid("sign-in final input graph missing"))?
        .keys()
        .map(|p| {
            let p = PathBuf::from(p);
            if p.is_absolute() {
                p.canonicalize()
            } else {
                std::env::current_dir()?.join(p).canonicalize()
            }
        })
        .collect::<io::Result<BTreeSet<_>>>()?;
    if actual != expected {
        return Err(invalid(
            "sign-in final module graph differs from admitted sources",
        ));
    }
    stage.owned()?;
    let bundled = fs::read_to_string(output)?;
    if bundled.len() > 8 * 1024 * 1024 {
        return Err(invalid("sign-in compiled module exceeds8MiB"));
    }
    snapshot.verify()?;
    Ok(bundled)
}
pub(super) fn read(root: &Path, dir: &Path, snapshot: &mut InputSnapshot) -> io::Result<Value> {
    let stage = crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize()?)?;
    let source = bundle(root, dir, snapshot, &stage)?;
    let browser = crate::browser::Browser::launch()?;
    let mut page = browser.page()?;
    for method in ["Page.enable", "Runtime.enable", "Network.enable"] {
        page.command(method, json!({}))?;
    }
    let driver = stage.path.join("driver.html");
    fs::write(
        &driver,
        "<!doctype html><meta charset=utf-8><title>owned sign-in source data</title>",
    )?;
    let url = reqwest::Url::from_file_path(&driver)
        .map_err(|_| invalid("sign-in private driver URL cannot be represented"))?;
    page.command("Page.navigate", json!({"url":url.as_str()}))?;
    page.wait("document.readyState==='complete'")?;
    page.command("Fetch.enable",json!({"patterns":[{"urlPattern":"http://*"},{"urlPattern":"https://*"},{"urlPattern":"file://*"}]}))?;
    let script = format!(
        "const moduleSource={};\n{}",
        json!(source),
        include_str!("module_data.js")
    );
    let result = crate::home_web_build::bounded_worker(&mut page, &script)?;
    if result["ok"] != true {
        return Err(invalid(format!(
            "sign-in worker data exports refused: {}",
            result["error"]
        )));
    }
    snapshot.verify()?;
    stage.owned()?;
    Ok(result["value"].clone())
}
