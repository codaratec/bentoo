// SPDX-License-Identifier: MIT
//! Content-based native build provenance. A successful typecheck cannot make
//! an old HTML file current. No timestamps or app-installed Node tools are used.
use crate::recipe_hash;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{self, Read},
    path::{Component, Path},
    sync::OnceLock,
};

pub type Snapshot = BTreeMap<String, String>;
const MAX_FILES: usize = 50_000;
const MAX_BYTES: u64 = 512 * 1024 * 1024;
fn invalid(s: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, s.into())
}
pub fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn digest(path: &Path) -> io::Result<String> {
    let mut file = fs::File::open(path)?;
    let mut sha = Sha256::new();
    let mut buf = [0u8; 65536];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        sha.update(&buf[..n]);
    }
    Ok(format!("{:x}", sha.finalize()))
}
pub(crate) fn native_path(path: &Path) -> std::path::PathBuf {
    #[cfg(windows)]
    {
        let text = path.to_string_lossy();
        if let Some(unc) = text.strip_prefix(r"\\?\UNC\") {
            return std::path::PathBuf::from(format!(r"\\{unc}"));
        }
        if let Some(disk) = text.strip_prefix(r"\\?\") {
            return std::path::PathBuf::from(disk);
        }
    }
    path.to_path_buf()
}
fn safe(root: &Path, path: &Path) -> io::Result<String> {
    // Frontend staging returns canonical Windows verbatim paths; CLI roots use
    // normal disk/UNC paths. Normalize spelling without resolving any links.
    let root = native_path(root);
    let path = native_path(path);
    let relative = path
        .strip_prefix(&root)
        .map_err(|_| invalid("build input escapes repository"))?;
    if relative
        .components()
        .any(|c| !matches!(c, Component::Normal(_)))
    {
        return Err(invalid("nonportable build input path"));
    }
    let mut at = root;
    for c in relative.components() {
        at.push(c);
        let m = fs::symlink_metadata(&at)?;
        #[cfg(windows)]
        let link = {
            use std::os::windows::fs::MetadataExt;
            m.file_attributes() & 0x400 != 0
        };
        #[cfg(not(windows))]
        let link = false;
        if m.file_type().is_symlink() || link {
            return Err(invalid(format!(
                "build input is a symlink/junction: {}",
                path.display()
            )));
        }
    }
    Ok(relative
        .to_str()
        .ok_or_else(|| invalid("build input path is not UTF-8"))?
        .replace('\\', "/"))
}
fn add(root: &Path, path: &Path, out: &mut Snapshot, total: &mut u64) -> io::Result<()> {
    let key = safe(root, path)?;
    if out.contains_key(&key) {
        return Ok(());
    }
    let meta = fs::metadata(path)?;
    if !meta.is_file() {
        return Err(invalid("build input must be a file"));
    }
    *total = total.saturating_add(meta.len());
    if out.len() >= MAX_FILES || *total > MAX_BYTES {
        return Err(invalid("build provenance input budget exceeded"));
    }
    out.insert(key, digest(path)?);
    Ok(())
}
fn walk(
    root: &Path,
    dir: &Path,
    out: &mut Snapshot,
    total: &mut u64,
    workspace: bool,
    dependency: bool,
) -> io::Result<()> {
    safe(root, dir)?;
    let mut entries = fs::read_dir(dir)?.collect::<Result<Vec<_>, _>>()?;
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let name = e.file_name();
        let name = name.to_string_lossy();
        if matches!(name.as_ref(), ".git" | ".cache" | "target" | "probe")
            || (!dependency && name == "node_modules")
            || (workspace && name.starts_with("dist"))
        {
            continue;
        }
        let path = e.path();
        safe(root, &path)?;
        if e.file_type()?.is_dir() {
            walk(root, &path, out, total, false, dependency)?;
        } else {
            add(root, &path, out, total)?;
        }
    }
    Ok(())
}
/// Include the entire staged app/kernel tree, not just last build's imports:
/// additions, deleted imports and raw/url assets must invalidate the old file.
/// Native cache sources are included too; package version alone proves no bytes.
pub fn snapshot(root: &Path, app: &str) -> io::Result<Snapshot> {
    if !crate::runtime::APPS.contains(&app) {
        return Err(invalid("unknown build app"));
    }
    let actual = recipe_hash::fingerprint(&root.join("tools/bentoo-cli"))?;
    if actual != env!("BENTOO_COMPILED_RECIPE") {
        return Err(invalid("native CLI source differs from this executable; rebuild bentoo before building or checking apps"));
    }
    let mut out = Snapshot::new();
    let mut total = 0;
    for dir in [
        root.join(app),
        root.join("kernel"),
        root.join("tools/bentoo-cli/src"),
    ] {
        walk(root, &dir, &mut out, &mut total, true, false)?;
    }
    if app == "type" {
        walk(
            root,
            &root.join("convert/src"),
            &mut out,
            &mut total,
            false,
            false,
        )?;
    }
    for p in [
        "slides/package-lock.json",
        "tools/bentoo-cli/Cargo.toml",
        "tools/bentoo-cli/Cargo.lock",
        "tools/bentoo-cli/native-tools.lock.json",
        "tools/bentoo-cli/worker-tools.lock.json",
        "tools/bentoo-cli/browser-assets.d.ts",
        "tools/bentoo-cli/build.rs",
        "tools/bentoo-cli/recipe_hash.rs",
    ] {
        add(root, &root.join(p), &mut out, &mut total)?;
    }
    walk(
        root,
        &root.join("tools/bentoo-cli/.cache/node_modules"),
        &mut out,
        &mut total,
        false,
        true,
    )?;
    Ok(out)
}
fn executable() -> io::Result<String> {
    static VALUE: OnceLock<Result<String, String>> = OnceLock::new();
    VALUE
        .get_or_init(|| {
            std::env::current_exe()
                .and_then(|p| digest(&p))
                .map_err(|e| e.to_string())
        })
        .clone()
        .map_err(invalid)
}
pub fn stable(before: &Snapshot, after: &Snapshot) -> io::Result<()> {
    if before != after {
        return Err(invalid(
            "source inputs changed during native build; no fresh build receipt was written",
        ));
    }
    Ok(())
}
pub fn create(
    root: &Path,
    app: &str,
    before: &Snapshot,
    built: &crate::frontend::FrontendBuild,
    html: &str,
    js: &str,
    css: &str,
) -> io::Result<Value> {
    let current = snapshot(root, app)?;
    stable(before, &current)?;
    let mut staged = Snapshot::new();
    for (path, sha) in &built.staged_inputs {
        staged.insert(safe(root, path)?, sha.clone());
    }
    bind_staged(before, &staged)?;
    let mut bundler = BTreeSet::new();
    for input in &built.inputs {
        let key = safe(root, input)?;
        if !current.contains_key(&key) {
            return Err(invalid(format!(
                "bundler input was outside the captured source set: {key}"
            )));
        }
        bundler.insert(key);
    }
    Ok(
        json!({"format":2,"builder":"bentoo native Rust CLI","app":app,"builder_sha256":executable()?,"html_sha256":hash(html.as_bytes()),"javascript_sha256":hash(js.as_bytes()),"css_sha256":hash(css.as_bytes()),"source_inputs":current.iter().map(|(path,sha256)|json!({"path":path,"sha256":sha256})).collect::<Vec<_>>(),"bundler_inputs":bundler}),
    )
}
fn bind_staged(before: &Snapshot, staged: &Snapshot) -> io::Result<()> {
    if staged.is_empty()
        || staged
            .iter()
            .any(|(path, sha)| before.get(path) != Some(sha))
    {
        return Err(invalid("actual staged source bytes differ from the captured source; rebuild after edits settle"));
    }
    Ok(())
}
fn stored(value: &Value) -> io::Result<Snapshot> {
    let list = value["source_inputs"]
        .as_array()
        .ok_or_else(|| invalid("build receipt has no source hashes"))?;
    if list.is_empty() || list.len() > MAX_FILES {
        return Err(invalid("invalid build receipt input count"));
    }
    let mut out = Snapshot::new();
    for item in list {
        let path = item["path"]
            .as_str()
            .ok_or_else(|| invalid("invalid receipt path"))?;
        let sha = item["sha256"]
            .as_str()
            .ok_or_else(|| invalid("missing receipt source hash"))?;
        if path.contains('\\')
            || path
                .split('/')
                .any(|p| p.is_empty() || matches!(p, "." | "..") || p.contains(':'))
            || sha.len() != 64
            || !sha
                .bytes()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
            || out.insert(path.to_owned(), sha.to_owned()).is_some()
        {
            return Err(invalid("noncanonical or duplicate build receipt input"));
        }
    }
    Ok(out)
}
fn compare(
    value: &Value,
    app: &str,
    current: &Snapshot,
    exe: &str,
    html: &str,
    js: &str,
    css: &str,
) -> io::Result<()> {
    if value["format"] != 2 || value["builder"] != "bentoo native Rust CLI" || value["app"] != app {
        return Err(invalid(
            "missing, legacy or wrong-app native build receipt; run bentoo build",
        ));
    }
    for (key, want) in [
        ("builder_sha256", exe.to_owned()),
        ("html_sha256", hash(html.as_bytes())),
        ("javascript_sha256", hash(js.as_bytes())),
        ("css_sha256", hash(css.as_bytes())),
    ] {
        if value[key].as_str() != Some(want.as_str()) {
            return Err(invalid(format!(
                "native build receipt {key} differs; rebuild {app}"
            )));
        }
    }
    let recorded = stored(value)?;
    if &recorded != current {
        let changed = current
            .keys()
            .chain(recorded.keys())
            .find(|key| current.get(*key) != recorded.get(*key))
            .map(String::as_str)
            .unwrap_or("source set");
        return Err(invalid(format!(
            "stale native build: {changed}; rebuild {app}"
        )));
    }
    let inputs = value["bundler_inputs"]
        .as_array()
        .ok_or_else(|| invalid("missing bundler input provenance"))?;
    let mut seen = BTreeSet::new();
    if inputs.is_empty()
        || inputs.len() > MAX_FILES
        || inputs.iter().any(|p| {
            p.as_str()
                .is_none_or(|s| !current.contains_key(s) || !seen.insert(s))
        })
    {
        return Err(invalid("invalid bundler input provenance"));
    }
    Ok(())
}
pub fn verify(root: &Path, app: &str, html: &str, js: &str, css: &str) -> io::Result<()> {
    let path = root.join(format!("{app}/dist-single/native-build.json"));
    safe(root, &path).map_err(|_| {
        invalid(format!(
            "missing or unsafe build receipt for {app}; run bentoo build"
        ))
    })?;
    if fs::metadata(&path)?.len() > 16 * 1024 * 1024 {
        return Err(invalid("build receipt exceeds budget"));
    }
    let receipt: Value = serde_json::from_slice(&fs::read(path)?)
        .map_err(|_| invalid("invalid native build receipt JSON"))?;
    compare(
        &receipt,
        app,
        &snapshot(root, app)?,
        &executable()?,
        html,
        js,
        css,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> (Value, Snapshot) {
        let inputs = Snapshot::from([
            ("app/src/main.ts".into(), hash(b"first")),
            ("kernel/src/save.ts".into(), hash(b"save")),
        ]);
        let v = json!({"format":2,"builder":"bentoo native Rust CLI","app":"type","builder_sha256":"tool","html_sha256":hash(b"html"),"javascript_sha256":hash(b"js"),"css_sha256":hash(b"css"),"source_inputs":inputs.iter().map(|(path,sha256)|json!({"path":path,"sha256":sha256})).collect::<Vec<_>>(),"bundler_inputs":["app/src/main.ts"]});
        (v, inputs)
    }
    #[test]
    fn content_not_mtime_controls_freshness() {
        let (v, mut s) = sample();
        assert!(compare(&v, "type", &s, "tool", "html", "js", "css").is_ok());
        s.insert("app/src/main.ts".into(), hash(b"second"));
        assert!(compare(&v, "type", &s, "tool", "html", "js", "css")
            .unwrap_err()
            .to_string()
            .contains("stale native build"));
    }
    #[test]
    fn intermediate_edit_and_revert_cannot_attest_different_staged_bytes() {
        let (_, before) = sample();
        let after = before.clone();
        assert!(stable(&before, &after).is_ok());
        let mut staged = before.clone();
        staged.insert("app/src/main.ts".into(), hash(b"temporary source B"));
        assert!(bind_staged(&before, &staged).is_err());
        assert!(bind_staged(&before, &before).is_ok());
    }
    #[test]
    fn additions_deletions_raw_assets_and_recipe_changes_are_not_invisible() {
        for path in [
            "app/src/new.ts",
            "app/icon.svg",
            "tools/bentoo-cli/src/pack.rs",
        ] {
            let (v, mut s) = sample();
            s.insert(path.into(), hash(b"new"));
            assert!(compare(&v, "type", &s, "tool", "html", "js", "css").is_err());
            assert!(stable(&s, &stored(&v).unwrap()).is_err());
        }
        let (v, mut s) = sample();
        s.remove("app/src/main.ts");
        assert!(compare(&v, "type", &s, "tool", "html", "js", "css").is_err());
    }
    #[test]
    fn html_script_css_tool_and_app_are_independently_checked() {
        let (v, s) = sample();
        for (app, tool, html, js, css) in [
            ("mail", "tool", "html", "js", "css"),
            ("type", "different", "html", "js", "css"),
            ("type", "tool", "edited", "js", "css"),
            ("type", "tool", "html", "edited", "css"),
            ("type", "tool", "html", "js", "edited"),
        ] {
            assert!(compare(&v, app, &s, tool, html, js, css).is_err());
        }
    }
    #[test]
    fn missing_old_and_forged_receipts_do_not_pass() {
        let (v, s) = sample();
        let mut old = v.clone();
        old["format"] = json!(1);
        assert!(compare(&old, "type", &s, "tool", "html", "js", "css").is_err());
        for path in [
            "../secret",
            "C:/secret",
            "/secret",
            "app//file",
            "app/./x",
            "app\\x",
        ] {
            let mut bad = v.clone();
            bad["source_inputs"][0]["path"] = json!(path);
            assert!(compare(&bad, "type", &s, "tool", "html", "js", "css").is_err());
        }
        let mut bad = v.clone();
        bad["source_inputs"]
            .as_array_mut()
            .unwrap()
            .push(v["source_inputs"][0].clone());
        assert!(compare(&bad, "type", &s, "tool", "html", "js", "css").is_err());
        let mut bad = v;
        bad["bundler_inputs"] = json!(["not/captured"]);
        assert!(compare(&bad, "type", &s, "tool", "html", "js", "css").is_err());
    }
}
