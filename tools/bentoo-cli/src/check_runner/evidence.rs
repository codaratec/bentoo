// SPDX-License-Identifier: MIT
use super::*;
use std::{
    io::Read,
    path::Component,
    process::{Command, Stdio},
    sync::atomic::AtomicU64,
};
const MAX_FILES: usize = 100_000;
const MAX_FILE: u64 = 256 * 1024 * 1024;
const MAX_TOTAL: u64 = 2 * 1024 * 1024 * 1024;
static NEXT: AtomicU64 = AtomicU64::new(0);
fn git_path(path: &Path) -> PathBuf {
    #[cfg(windows)]
    {
        let text = path.to_string_lossy();
        if let Some(path) = text.strip_prefix("\\\\?\\UNC\\") {
            return PathBuf::from(format!("\\\\{path}"));
        }
        if let Some(path) = text.strip_prefix("\\\\?\\") {
            return PathBuf::from(path);
        }
    }
    path.to_path_buf()
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Snapshot {
    pub commit: String,
    pub sha256: String,
    pub files: BTreeMap<String, String>,
}
pub(super) fn git(root: &Path, program: &Path, args: &[&str]) -> io::Result<Vec<u8>> {
    let out = Command::new(program)
        .arg("-C")
        .arg(git_path(root))
        .args(args)
        .stdin(Stdio::null())
        .output()?;
    if !out.status.success() {
        return Err(invalid(format!(
            "native git {}: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr)
        )));
    }
    if out.stdout.len() > 64 * 1024 * 1024 {
        return Err(invalid("native git output budget exceeded"));
    }
    Ok(out.stdout)
}
pub fn snapshot(root: &Path, program: &Path) -> io::Result<Snapshot> {
    let root = root.canonicalize()?;
    if !git(&root, program, &["ls-files", "--unmerged", "-z"])?.is_empty() {
        return Err(invalid("unmerged index cannot be certified"));
    }
    let commit = String::from_utf8(git(
        &root,
        program,
        &["rev-parse", "--verify", "HEAD^{commit}"],
    )?)
    .map_err(invalid)?
    .trim()
    .to_string();
    if !matches!(commit.len(), 40 | 64) || !commit.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(invalid("invalid source commit"));
    }
    let names = git(
        &root,
        program,
        &[
            "ls-files",
            "--cached",
            "--others",
            "--exclude-standard",
            "-z",
        ],
    )?;
    let mut paths = BTreeSet::new();
    for name in names.split(|b| *b == 0).filter(|b| !b.is_empty()) {
        paths.insert(std::str::from_utf8(name).map_err(invalid)?.to_string());
    }
    if paths.len() > MAX_FILES {
        return Err(invalid("native source file-count budget exceeded"));
    }
    let mut files = BTreeMap::new();
    let mut total = 0;
    for name in paths {
        let path = match safe_file(&root, &name) {
            Ok(path) => path,
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e),
        };
        let bytes = read(&path)?;
        total += bytes.len() as u64;
        if total > MAX_TOTAL {
            return Err(invalid("native source byte budget exceeded"));
        }
        files.insert(name, format!("{:x}", Sha256::digest(bytes)));
    }
    let sha256 = digest(&(&commit, &files))?;
    Ok(Snapshot {
        commit,
        sha256,
        files,
    })
}
pub fn current_recipe(root: &Path) -> io::Result<String> {
    // Execution has its own bounded seal. If the compiler's recipe format ever
    // changes, this comparison refuses until the reader is migrated too.
    fn walk(path: &Path, paths: &mut Vec<PathBuf>) -> io::Result<()> {
        for entry in fs::read_dir(path)? {
            let entry = entry?;
            let kind = entry.file_type()?;
            if kind.is_symlink() {
                return Err(invalid("native runner recipe contains a link"));
            }
            if kind.is_dir() {
                walk(&entry.path(), paths)?;
            } else {
                paths.push(entry.path());
            }
            if paths.len() > MAX_FILES {
                return Err(invalid("native runner recipe file budget"));
            }
        }
        Ok(())
    }
    let directory = root.join("tools/bentoo-cli");
    let mut paths = vec![];
    walk(&directory.join("src"), &mut paths)?;
    paths.extend(
        [
            "Cargo.toml",
            "Cargo.lock",
            "native-tools.lock.json",
            "worker-tools.lock.json",
            "browser-assets.d.ts",
            "build.rs",
            "recipe_hash.rs",
        ]
        .map(|p| directory.join(p)),
    );
    paths.sort();
    let mut hash = Sha256::new();
    for path in paths {
        let name = path
            .strip_prefix(&directory)
            .map_err(invalid)?
            .to_string_lossy()
            .replace('\\', "/");
        let bytes = read(&path)?;
        hash.update(name.as_bytes());
        hash.update(b"\0");
        hash.update((bytes.len() as u64).to_be_bytes());
        hash.update(bytes);
    }
    let recipe = format!("{:x}", hash.finalize());
    if recipe != env!("BENTOO_COMPILED_RECIPE") {
        return Err(invalid(
            "native runner source differs from the current executable; rebuild the CLI",
        ));
    }
    Ok(recipe)
}
fn read(path: &Path) -> io::Result<Vec<u8>> {
    let file = fs::File::open(path)?;
    let meta = file.metadata()?;
    if !meta.is_file() || meta.len() > MAX_FILE {
        return Err(invalid("proof input is not a bounded regular file"));
    }
    let mut bytes = vec![];
    file.take(MAX_FILE + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_FILE {
        return Err(invalid("proof input grew beyond its byte budget"));
    }
    Ok(bytes)
}
pub fn hash_file(path: &Path) -> io::Result<String> {
    Ok(format!("{:x}", Sha256::digest(read(path)?)))
}
fn normal(path: &str) -> io::Result<()> {
    if path.is_empty()
        || path.contains(['\\', '\0', ':'])
        || Path::new(path)
            .components()
            .any(|c| !matches!(c, Component::Normal(_)))
    {
        return Err(invalid(format!("non-normal proof path {path:?}")));
    }
    Ok(())
}
pub fn safe_file(root: &Path, name: &str) -> io::Result<PathBuf> {
    normal(name)?;
    let mut path = root.to_path_buf();
    for component in Path::new(name).components() {
        path.push(component);
        if fs::symlink_metadata(&path)?.file_type().is_symlink() {
            return Err(invalid(format!(
                "native proof source contains a link: {name}"
            )));
        }
    }
    if !fs::metadata(&path)?.is_file() {
        return Err(invalid(format!(
            "native proof input is not a regular file: {name}"
        )));
    }
    Ok(path)
}
pub fn safe_dir(root: &Path, name: &str) -> io::Result<PathBuf> {
    if name == "." || name.is_empty() {
        return Ok(root.to_path_buf());
    }
    normal(name)?;
    let mut path = root.to_path_buf();
    for component in Path::new(name).components() {
        path.push(component);
        let metadata = fs::symlink_metadata(&path)?;
        if metadata.file_type().is_symlink() || !metadata.is_dir() {
            return Err(invalid(
                "native process cwd contains a non-directory or link",
            ));
        }
    }
    Ok(path)
}
pub fn environment() -> io::Result<String> {
    // Hash values without exposing tokens or other ambient secrets in reports.
    let values = std::env::vars_os()
        .map(|(key, value)| {
            (
                key.to_string_lossy().into_owned(),
                value.to_string_lossy().into_owned(),
            )
        })
        .collect::<BTreeMap<_, _>>();
    digest(&values)
}
pub struct Temp {
    pub path: PathBuf,
    parent: PathBuf,
}
impl Temp {
    pub fn new() -> io::Result<Self> {
        let parent = std::env::temp_dir().canonicalize()?;
        // The native providers compile whole dependency trees inside this
        // directory, so the directory name must stay short: with the old
        // nanosecond-stamped name the longest rustc artifact path on Windows
        // crossed the 260-character MAX_PATH limit and link.exe failed with
        // LNK1104. Uniqueness comes from the process id plus a per-process
        // counter; a recycled process id can only collide with a stale
        // directory, which create_dir reports instead of silently reusing.
        for _ in 0..64 {
            let path = parent.join(format!(
                "bntck-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Self { path, parent }),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        }
        Err(invalid(
            "native temp directory naming collided too often; inspect the stale bntck-* directories",
        ))
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        if self.path.parent() == Some(self.parent.as_path())
            && self
                .path
                .file_name()
                .is_some_and(|p| p.to_string_lossy().starts_with("bntck-"))
        {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}
pub fn log_dir(root: &Path, explicit: Option<&Path>) -> io::Result<PathBuf> {
    let requested = explicit.map_or_else(
        || {
            root.join(format!(
                "tools/bentoo-cli/.cache/check-runs/{}-{}-{}",
                std::process::id(),
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map_or(0, |d| d.as_millis()),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ))
        },
        |p| root.join(p),
    );
    let mut ancestor = requested.as_path();
    while !ancestor.exists() {
        ancestor = ancestor
            .parent()
            .ok_or_else(|| invalid("native log root has no ancestor"))?;
    }
    let mut check = ancestor.to_path_buf();
    while let Some(parent) = check.parent() {
        if fs::symlink_metadata(&check)?.file_type().is_symlink() {
            return Err(invalid("native log directory contains a link"));
        }
        check = parent.into();
    }
    fs::create_dir_all(&requested)?;
    requested.canonicalize()
}
pub fn write_json(path: &Path, value: &impl Serialize) -> io::Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| invalid("proof output has no parent"))?;
    fs::create_dir_all(parent)?;
    let temporary = parent.join(format!(
        ".native-proof-{}-{}.tmp",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let bytes = serde_json::to_vec_pretty(value).map_err(invalid)?;
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary)?;
    use std::io::Write;
    file.write_all(&bytes)?;
    file.write_all(b"\n")?;
    file.sync_all()?;
    // Reports get unique paths; never remove another writer's destination.
    if let Err(error) = fs::rename(&temporary, path) {
        let _ = fs::remove_file(&temporary);
        return Err(error);
    }
    Ok(())
}
pub fn browser() -> io::Result<PathBuf> {
    if let Some(path) = std::env::var_os("CHROME_PATH") {
        let path = PathBuf::from(path);
        if path.is_file() {
            return path.canonicalize();
        }
        return Err(invalid("CHROME_PATH is not a file"));
    }
    [
        "C:/Program Files/Google/Chrome/Application/chrome.exe",
        "C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe",
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
        "/usr/bin/google-chrome",
        "/usr/bin/chromium",
        "/usr/bin/chromium-browser",
    ]
    .iter()
    .map(PathBuf::from)
    .find(|p| p.is_file())
    .ok_or_else(|| invalid("native Chrome provider unavailable; set CHROME_PATH"))
}
pub struct Stage {
    _work: Temp,
    pub root: PathBuf,
    pub copied_artifacts: BTreeMap<String, String>,
}
impl Stage {
    pub fn create(root: &Path, source: &Snapshot, git_program: &Path) -> io::Result<Self> {
        let work = Temp::new()?;
        let target = work.path.join("tree");
        let output = Command::new(git_program)
            .args(["clone", "--shared", "--no-checkout", "--no-hardlinks", "--"])
            .arg(git_path(root))
            .arg(git_path(&target))
            .stdin(Stdio::null())
            .output()?;
        if !output.status.success() {
            return Err(invalid(format!(
                "native isolated clone: {}",
                String::from_utf8_lossy(&output.stderr)
            )));
        }
        let target = target.canonicalize()?;
        git(
            &target,
            git_program,
            &["update-ref", "HEAD", &source.commit],
        )?;
        git(&target, git_program, &["read-tree", "HEAD"])?;
        for (name, expected) in &source.files {
            let bytes = read(&safe_file(root, name)?)?;
            if format!("{:x}", Sha256::digest(&bytes)) != *expected {
                return Err(invalid(format!(
                    "source changed while sealing native execution input: {name}"
                )));
            }
            let to = target.join(name);
            fs::create_dir_all(to.parent().unwrap())?;
            fs::write(&to, bytes)?;
            fs::set_permissions(&to, fs::metadata(root.join(name))?.permissions())?;
        }
        let mut copied_artifacts = BTreeMap::new();
        let mut total = 0;
        for app in crate::runtime::APPS {
            let dir = root.join(app).join("dist-single");
            if dir.exists() {
                copy_extras(root, &dir, &target, &mut copied_artifacts, &mut total)?;
            }
        }
        let cache = root.join("tools/bentoo-cli/.cache");
        for name in ["node_modules", "archives", "native-tools"] {
            let dir = cache.join(name);
            if dir.exists() {
                copy_extras(root, &dir, &target, &mut copied_artifacts, &mut total)?;
            }
        }
        if snapshot(&target, git_program)?.sha256 != source.sha256 {
            return Err(invalid("sealed clone differs from planned source bytes"));
        }
        Ok(Self {
            _work: work,
            root: target,
            copied_artifacts,
        })
    }
}
fn copy_extras(
    root: &Path,
    from: &Path,
    target: &Path,
    hashes: &mut BTreeMap<String, String>,
    total: &mut u64,
) -> io::Result<()> {
    let metadata = fs::symlink_metadata(from)?;
    if metadata.file_type().is_symlink() {
        return Err(invalid("native artifact/cache copy refuses links"));
    }
    if metadata.is_dir() {
        for entry in fs::read_dir(from)? {
            copy_extras(root, &entry?.path(), target, hashes, total)?;
        }
        return Ok(());
    }
    let bytes = read(from)?;
    *total += bytes.len() as u64;
    if *total > MAX_TOTAL || hashes.len() >= MAX_FILES {
        return Err(invalid("native artifact/cache staging budget exceeded"));
    }
    let name = from
        .strip_prefix(root)
        .map_err(invalid)?
        .to_string_lossy()
        .replace('\\', "/");
    normal(&name)?;
    let out = target.join(&name);
    fs::create_dir_all(out.parent().unwrap())?;
    fs::write(&out, &bytes)?;
    fs::set_permissions(out, metadata.permissions())?;
    hashes.insert(name, format!("{:x}", Sha256::digest(bytes)));
    Ok(())
}
pub fn generated_delta(
    before: &Snapshot,
    after: &Snapshot,
) -> io::Result<BTreeMap<String, String>> {
    let mut changed = BTreeMap::new();
    for key in before
        .files
        .keys()
        .chain(after.files.keys())
        .collect::<BTreeSet<_>>()
    {
        if before.files.get(key) == after.files.get(key) {
            continue;
        }
        let allowed = crate::runtime::APPS.iter().any(|app| {
            key == &format!("{app}/src/runtime-bytes.generated.ts")
                || key == &format!("{app}/src/i18n/packed.ts")
        });
        if !allowed {
            return Err(invalid(format!(
                "native provider modified an authored source input: {key}"
            )));
        }
        changed.insert(
            key.clone(),
            after
                .files
                .get(key)
                .cloned()
                .unwrap_or_else(|| "deleted".into()),
        );
    }
    Ok(changed)
}
pub fn artifacts(root: &Path) -> io::Result<BTreeMap<String, String>> {
    fn walk(
        root: &Path,
        path: &Path,
        out: &mut BTreeMap<String, String>,
        total: &mut u64,
    ) -> io::Result<()> {
        let metadata = fs::symlink_metadata(path)?;
        if metadata.file_type().is_symlink() {
            return Err(invalid("native artifact proof refuses links"));
        }
        if metadata.is_dir() {
            for entry in fs::read_dir(path)? {
                walk(root, &entry?.path(), out, total)?;
            }
            return Ok(());
        }
        *total += metadata.len();
        if *total > MAX_TOTAL || out.len() >= MAX_FILES {
            return Err(invalid("native artifact proof budget exceeded"));
        }
        out.insert(
            path.strip_prefix(root)
                .map_err(invalid)?
                .to_string_lossy()
                .replace('\\', "/"),
            hash_file(path)?,
        );
        Ok(())
    }
    let mut out = BTreeMap::new();
    let mut total = 0;
    for app in crate::runtime::APPS {
        let dir = root.join(app).join("dist-single");
        if dir.exists() {
            walk(root, &dir, &mut out, &mut total)?;
        }
    }
    let cache = root.join("tools/bentoo-cli/.cache");
    for name in ["node_modules", "archives", "native-tools"] {
        let dir = cache.join(name);
        if dir.exists() {
            walk(root, &dir, &mut out, &mut total)?;
        }
    }
    Ok(out)
}
