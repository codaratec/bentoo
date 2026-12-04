// SPDX-License-Identifier: MIT
use super::*;
use std::{
    collections::BTreeMap,
    fs,
    path::{Component, PathBuf},
    sync::atomic::Ordering,
    thread,
    time::{Duration, Instant},
};

const INTERVAL: Duration = Duration::from_millis(250);
const MAX_FILES: usize = 50_000;
const MAX_BYTES: u64 = 512 << 20;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Snapshot {
    records: BTreeMap<String, String>,
}
impl Snapshot {
    fn source_view(&self, app: &str) -> BTreeMap<String, String> {
        let generated = [
            format!("{app}/src/runtime-bytes.generated.ts"),
            format!("{app}/src/i18n/packed.ts"),
        ];
        self.records
            .iter()
            .filter(|(name, _)| !generated.contains(name))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect()
    }
}
fn key(root: &Path, path: &Path) -> io::Result<String> {
    path.strip_prefix(root)
        .map_err(invalid)?
        .to_str()
        .map(|s| s.replace('\\', "/"))
        .ok_or_else(|| invalid("non-UTF8 development source path"))
}
fn linked(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        metadata.file_type().is_symlink() || metadata.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        metadata.file_type().is_symlink()
    }
}
fn parent_chain(root: &Path, relative: &Path) -> io::Result<()> {
    let mut at = root.to_owned();
    for part in relative.components() {
        if !matches!(part, Component::Normal(_)) {
            return Err(invalid("invalid development input path"));
        }
        at.push(part);
        match fs::symlink_metadata(&at) {
            Ok(metadata) if linked(&metadata) => {
                return Err(invalid(
                    "development input redirects through a link/reparse point",
                ))
            }
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => break,
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

struct Capture<'a> {
    root: &'a Path,
    records: BTreeMap<String, String>,
    bytes: u64,
    files: usize,
}
impl Capture<'_> {
    fn add(
        &mut self,
        path: &Path,
        workspace: bool,
        dependency: bool,
        depth: usize,
    ) -> io::Result<()> {
        if depth > 64 {
            return Err(invalid("development source directory depth exceeded"));
        }
        let name = key(self.root, path)?;
        if self.records.contains_key(&name) {
            return Ok(());
        }
        let metadata = match fs::symlink_metadata(path) {
            Ok(metadata) => metadata,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                parent_chain(self.root, path.strip_prefix(self.root).map_err(invalid)?)?;
                self.records.insert(name, "missing".into());
                return Ok(());
            }
            Err(e) => return Err(e),
        };
        if linked(&metadata) {
            return Err(invalid(format!(
                "development input is a link/reparse point: {name}"
            )));
        }
        if metadata.is_dir() {
            let held = crate::native_file_ops::hold_directory(path)?;
            let before = entries(path, workspace, dependency)?;
            self.records.insert(
                name,
                format!("directory:{}", serde_json::to_string(&before)?),
            );
            if self.records.len() > MAX_FILES {
                return Err(invalid("development source entry budget exceeded"));
            }
            for (entry, _) in &before {
                self.add(&path.join(entry), false, dependency, depth + 1)?;
            }
            if before != entries(path, workspace, dependency)? {
                return Err(invalid(
                    "source directory changed during development snapshot",
                ));
            }
            held.check()?;
        } else if metadata.is_file() {
            self.files += 1;
            self.bytes = self
                .bytes
                .checked_add(metadata.len())
                .ok_or_else(|| invalid("development source byte overflow"))?;
            if self.files > MAX_FILES || self.bytes > MAX_BYTES {
                return Err(invalid(
                    "development source snapshot exceeds its file/byte budget",
                ));
            }
            let (held, identity) = crate::native_file_ops::file_identity(path)?;
            let bytes = crate::home_web_serve::read_verified_file(path, MAX_BYTES)?
                .ok_or_else(|| invalid("development source disappeared"))?;
            held.check()?;
            self.records.insert(
                name,
                format!("file:{}:{}", serde_json::to_string(&identity)?, hash(bytes)),
            );
        } else {
            return Err(invalid(format!(
                "development source is not a regular file/directory: {name}"
            )));
        }
        Ok(())
    }
}
fn entries(path: &Path, workspace: bool, dependency: bool) -> io::Result<Vec<(String, u8)>> {
    let mut entries = Vec::new();
    for entry in fs::read_dir(path)? {
        let entry = entry?;
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| invalid("non-UTF8 development source filename"))?;
        // These are exactly non-input workspace outputs/caches, not unknown
        // source entries. Everything else contributes name, kind and content.
        if matches!(name.as_str(), ".git" | ".cache" | "target" | "probe")
            || (!dependency && name == "node_modules")
            || (workspace && name.starts_with("dist"))
        {
            continue;
        }
        let metadata = fs::symlink_metadata(entry.path())?;
        if linked(&metadata) {
            return Err(invalid(
                "development source directory contains a link/reparse point",
            ));
        }
        let kind = if metadata.is_dir() {
            1
        } else if metadata.is_file() {
            2
        } else {
            return Err(invalid(
                "development source directory contains a special file",
            ));
        };
        entries.push((name, kind));
        if entries.len() > MAX_FILES {
            return Err(invalid("development directory entry budget exceeded"));
        }
    }
    entries.sort();
    #[cfg(windows)]
    {
        let mut names = std::collections::BTreeSet::new();
        for (name, _) in &entries {
            if !names.insert(name.to_ascii_lowercase()) {
                return Err(invalid("development source names collide on Windows"));
            }
        }
    }
    Ok(entries)
}
pub(super) fn capture(root: &Path, app: &str) -> io::Result<Snapshot> {
    if !crate::runtime::APPS.contains(&app) {
        return Err(invalid("unknown development app"));
    }
    crate::deck_assets::direct(root)?;
    let mut capture = Capture {
        root,
        records: BTreeMap::new(),
        bytes: 0,
        files: 0,
    };
    let mut trees = vec![
        PathBuf::from(app),
        PathBuf::from("kernel"),
        PathBuf::from("tools/bentoo-cli/src"),
        PathBuf::from("runtime/core/src"),
        PathBuf::from(format!("runtime/apps/{app}/src")),
    ];
    if app == "type" {
        trees.push("convert/src".into());
    }
    for relative in trees {
        capture.add(&root.join(relative), true, false, 0)?;
    }
    capture.add(
        &root.join("tools/bentoo-cli/.cache/node_modules"),
        false,
        true,
        0,
    )?;
    let generator = match app {
        "slides" => "build-i18n.mjs".into(),
        "dash" => "test-dash-i18n.ts".into(),
        _ => format!("build-{app}-i18n.mjs"),
    };
    let mut files = vec![
        "runtime/Cargo.toml".into(),
        "runtime/Cargo.lock".into(),
        "runtime/core/Cargo.toml".into(),
        "slides/package-lock.json".into(),
        "tools/bentoo-cli/Cargo.toml".into(),
        "tools/bentoo-cli/Cargo.lock".into(),
        "tools/bentoo-cli/native-tools.lock.json".into(),
        "tools/bentoo-cli/worker-tools.lock.json".into(),
        "tools/bentoo-cli/browser-assets.d.ts".into(),
        "tools/bentoo-cli/build.rs".into(),
        "tools/bentoo-cli/recipe_hash.rs".into(),
        "scripts/build-app.mjs".into(),
        "scripts/build-runtime.mjs".into(),
        "scripts/lib/app-artifacts.mjs".into(),
        "scripts/lib/runtime-artifacts.mjs".into(),
        "scripts/postbuild-compress.mjs".into(),
        "scripts/lib/b86.mjs".into(),
        "scripts/lib/b91.mjs".into(),
        "scripts/lib/unlzma.js".into(),
        ".npmrc".into(),
        "package.json".into(),
        "tsconfig.json".into(),
        "convert/tsconfig.json".into(),
        "rust-toolchain".into(),
        "rust-toolchain.toml".into(),
        ".cargo/config".into(),
        ".cargo/config.toml".into(),
        "runtime/.cargo/config".into(),
        "runtime/.cargo/config.toml".into(),
        format!("scripts/{generator}"),
    ];
    files.extend(
        crate::runtime::APPS
            .iter()
            .map(|name| format!("runtime/apps/{name}/Cargo.toml")),
    );
    if app == "slides" {
        files.push("scripts/build-modelkeys.mjs".into());
    }
    for relative in files {
        capture.add(&root.join(relative), false, false, 0)?;
    }
    Ok(Snapshot {
        records: capture.records,
    })
}

pub(super) fn run(
    options: &options::Options,
    builder: &build::Builder,
    shared: &Shared,
    cancel: &AtomicBool,
) -> io::Result<()> {
    run_with(options, shared, cancel, &mut || {
        builder.build(options, cancel)
    })
}
pub(super) fn run_with(
    options: &options::Options,
    shared: &Shared,
    cancel: &AtomicBool,
    build: &mut dyn FnMut() -> io::Result<String>,
) -> io::Result<()> {
    let mut observed: Option<Snapshot> = None;
    let mut pending: Option<Snapshot> = None;
    let mut settled = Instant::now();
    while !cancel.load(Ordering::Acquire) {
        match capture(&options.root, &options.app) {
            Err(error) => {
                shared.lock().map_err(invalid)?.failed(&error.to_string());
                observed = None;
                pending = None;
            }
            Ok(current) => {
                if observed.as_ref() != Some(&current) {
                    observed = Some(current.clone());
                    pending = Some(current);
                    settled = Instant::now();
                } else if settled.elapsed() >= INTERVAL {
                    if let Some(before) = pending.take() {
                        shared.lock().map_err(invalid)?.begin();
                        println!("bentoo/{}: building native generation", options.app);
                        let built = build();
                        if cancel.load(Ordering::Acquire) {
                            break;
                        }
                        match capture(&options.root, &options.app) {
                            Ok(after) => {
                                let changed = before.source_view(&options.app)
                                    != after.source_view(&options.app);
                                observed = Some(after.clone());
                                if changed {
                                    shared.lock().map_err(invalid)?.failed("Source inputs changed while building; waiting for a stable rebuild.");
                                    pending = Some(after);
                                    settled = Instant::now();
                                } else {
                                    match built {
                                        Ok(html) => {
                                            shared.lock().map_err(invalid)?.publish(html)?;
                                            println!("bentoo/{}: build ready; refresh explicitly to load it", options.app);
                                        }
                                        Err(error) => {
                                            eprintln!("bentoo/{}: {error}", options.app);
                                            shared
                                                .lock()
                                                .map_err(invalid)?
                                                .failed(&error.to_string());
                                        }
                                    }
                                }
                            }
                            Err(error) => {
                                observed = None;
                                shared.lock().map_err(invalid)?.failed(&error.to_string());
                            }
                        }
                    }
                }
            }
        }
        // Short sleeps keep cancellation responsive even while no source changes.
        for _ in 0..10 {
            if cancel.load(Ordering::Acquire) {
                break;
            }
            thread::sleep(INTERVAL / 10);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn worker_tool_lock_content_changes_invalidate_the_dev_snapshot() {
        let stage =
            crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize().unwrap()).unwrap();
        fs::create_dir_all(stage.path.join("tools/bentoo-cli")).unwrap();
        let absent = capture(&stage.path, "dash").unwrap();
        let lock = stage.path.join("tools/bentoo-cli/worker-tools.lock.json");
        fs::write(&lock, b"old").unwrap();
        let original = capture(&stage.path, "dash").unwrap();
        assert_ne!(absent, original);
        fs::write(&lock, b"new").unwrap();
        assert_ne!(original, capture(&stage.path, "dash").unwrap());
    }
}
