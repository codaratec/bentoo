// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Download immutable source archives and native tools. Never execute package scripts.
use base64::{engine::general_purpose::STANDARD, Engine};
use flate2::read::GzDecoder;
use serde_json::{json, Value};
use sha2::{Digest, Sha256, Sha512};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{self, Read},
    path::{Component, Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

pub struct NativeDeps {
    pub esbuild: PathBuf,
    /// Expected bytes from the lock-SRI-verified archive, not the current exe.
    pub esbuild_sha256: String,
    pub typescript: PathBuf,
    pub modules: PathBuf,
}
fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.to_string())
}
fn json_file(path: &Path) -> io::Result<Value> {
    serde_json::from_slice(&fs::read(path)?).map_err(invalid)
}

pub fn prepare(root: &Path) -> io::Result<NativeDeps> {
    prepare_with_sources(root, &[])
}

/// Additional browser sources use the same pinned lock resolution, archive
/// verification and install-script veto as the editor dependencies.
pub fn prepare_with_sources(root: &Path, extra: &[&str]) -> io::Result<NativeDeps> {
    resolve_installed(root, extra, true)
}

/// Verify the same complete archive/file contracts without creating, repairing,
/// downloading or deleting anything. Call prepare explicitly to install tools.
pub fn verify_installed(root: &Path) -> io::Result<NativeDeps> {
    resolve_installed(root, &[], false)
}

fn resolve_installed(root: &Path, extra: &[&str], install_missing: bool) -> io::Result<NativeDeps> {
    let root = root.canonicalize()?;
    let lock = json_file(&root.join("slides/package-lock.json"))?;
    let packages = lock["packages"]
        .as_object()
        .ok_or_else(|| invalid("package lock has no package map"))?;
    let cache = if install_missing {
        ensure_dirs(&root, Path::new("tools/bentoo-cli/.cache"))?
    } else {
        let path = checked_path(&root, Path::new("tools/bentoo-cli/.cache"), false)?;
        let meta = fs::symlink_metadata(&path)?;
        if linked(&meta) || !meta.is_dir() {
            return Err(invalid(
                "native tool cache must be a direct existing directory",
            ));
        }
        path
    };
    let mut closure = BTreeSet::new();
    let mut pending = Vec::new();
    for name in ["moveable", "reveal.js", "selecto", "@types/reveal.js"]
        .into_iter()
        .chain(extra.iter().copied())
    {
        pending.push(resolve_package(packages, "", name)?);
    }
    while let Some(key) = pending.pop() {
        if !closure.insert(key.clone()) {
            continue;
        }
        let package = &packages[&key];
        if package["hasInstallScript"].as_bool() == Some(true) {
            return Err(invalid(format!(
                "browser source package {key} requires an install script"
            )));
        }
        if let Some(dependencies) = package["dependencies"].as_object() {
            for name in dependencies.keys() {
                pending.push(resolve_package(packages, &key, name)?);
            }
        }
    }
    for key in &closure {
        admit_package(&cache, Path::new(key), &packages[key], install_missing)?;
    }
    let platform = platform()?;
    let esbuild_key = format!("node_modules/@esbuild/{platform}");
    let esbuild_spec = packages
        .get(&esbuild_key)
        .ok_or_else(|| invalid(format!("esbuild platform {platform} is not locked")))?;
    let esbuild_dir = cache.join(&esbuild_key);
    admit_package(
        &cache,
        Path::new(&esbuild_key),
        esbuild_spec,
        install_missing,
    )?;
    let tools = json_file(&root.join("tools/bentoo-cli/native-tools.lock.json"))?;
    let ts_name = format!("@typescript/typescript-{platform}");
    let ts_spec = tools["packages"]
        .as_array()
        .and_then(|entries| entries.iter().find(|v| v["name"] == ts_name))
        .ok_or_else(|| invalid("native TypeScript platform is not locked"))?;
    let ts_dir = cache.join("node_modules").join(&ts_name);
    admit_package(
        &cache,
        &Path::new("node_modules").join(&ts_name),
        ts_spec,
        install_missing,
    )?;
    let esbuild = esbuild_dir.join(if cfg!(windows) {
        "esbuild.exe"
    } else {
        "bin/esbuild"
    });
    let esbuild_sha256 = archived_file_hash(
        &cache,
        Path::new(&esbuild_key),
        esbuild_spec,
        if cfg!(windows) {
            "esbuild.exe"
        } else {
            "bin/esbuild"
        },
    )?;
    let typescript = ts_dir.join(if cfg!(windows) {
        "lib/tsc.exe"
    } else {
        "lib/tsc"
    });
    if !esbuild.is_file() || !typescript.is_file() {
        return Err(invalid(
            "locked native tool package has an unexpected executable layout",
        ));
    }
    eprintln!(
        "native tools: esbuild {}, TypeScript {}; {} locked browser/type source packages",
        esbuild_spec["version"],
        ts_spec["version"],
        closure.len()
    );
    Ok(NativeDeps {
        esbuild,
        esbuild_sha256,
        typescript,
        modules: cache.join("node_modules"),
    })
}

fn archived_file_hash(
    cache: &Path,
    relative: &Path,
    spec: &Value,
    file: &str,
) -> io::Result<String> {
    let integrity = spec["integrity"]
        .as_str()
        .ok_or_else(|| invalid("locked archive has no integrity"))?;
    let expected = expected_digest(integrity)?;
    let destination = checked_path(cache, relative, false)?;
    let archive = checked_path(&destination, Path::new(SOURCE), false)?;
    let bytes = bounded_read(&archive, ARCHIVE_LIMIT)?;
    if !verified_archive(&bytes, &expected) {
        return Err(invalid(
            "tool source archive no longer matches its lock SRI",
        ));
    }
    let manifest = inspect_archive(&bytes, spec, |_, _, _| Ok(()))?;
    manifest
        .files
        .get(file)
        .cloned()
        .ok_or_else(|| invalid("locked archive has no declared native executable"))
}

fn admit_package(
    cache: &Path,
    relative: &Path,
    spec: &Value,
    install_missing: bool,
) -> io::Result<()> {
    if install_missing {
        return install(cache, relative, spec);
    }
    let integrity = spec["integrity"]
        .as_str()
        .ok_or_else(|| invalid("locked dependency has no integrity"))?;
    if !cached(cache, relative, spec, integrity)? {
        return Err(invalid(format!(
            "native dependency {} is missing or changed; install explicitly with bentoo tools",
            relative.display()
        )));
    }
    Ok(())
}

fn platform() -> io::Result<String> {
    let os = match std::env::consts::OS {
        "windows" => "win32",
        "macos" => "darwin",
        "linux" => "linux",
        _ => {
            return Err(invalid(
                "native tool bootstrap supports Windows, macOS and Linux",
            ))
        }
    };
    let arch = match std::env::consts::ARCH {
        "x86_64" => "x64",
        "aarch64" => "arm64",
        _ => return Err(invalid("native tool bootstrap supports x64 and arm64")),
    };
    Ok(format!("{os}-{arch}"))
}

fn resolve_package(
    packages: &serde_json::Map<String, Value>,
    from: &str,
    name: &str,
) -> io::Result<String> {
    let parts = name.split('/').collect::<Vec<_>>();
    let package_name = parts.len() == 1 && !name.starts_with('@')
        || parts.len() == 2 && parts[0].starts_with('@') && parts[0].len() > 1;
    if !package_name
        || !safe_relative(Path::new(name))
        || name.ends_with('/')
        || name.contains("..")
        || name.contains('\\')
    {
        return Err(invalid("invalid locked package name"));
    }
    let mut parent = from.to_string();
    loop {
        let key = if parent.is_empty() {
            format!("node_modules/{name}")
        } else {
            format!("{parent}/node_modules/{name}")
        };
        if packages.contains_key(&key) {
            return Ok(key);
        }
        if parent.is_empty() {
            return Err(invalid(format!(
                "dependency {name} from {from} has no locked resolution"
            )));
        }
        parent = parent
            .rsplit_once("/node_modules/")
            .map_or(String::new(), |(a, _)| a.to_string());
    }
}

fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

const SOURCE: &str = ".bentoo-source.tgz";
const MARKER: &str = ".bentoo-integrity.json";
const ARCHIVE_LIMIT: usize = 64 * 1024 * 1024;
const FILE_LIMIT: u64 = 96 * 1024 * 1024;
const TOTAL_LIMIT: u64 = 256 * 1024 * 1024;
const ENTRY_LIMIT: usize = 20_000;

fn linked(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        meta.file_type().is_symlink() || meta.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        meta.file_type().is_symlink()
    }
}
fn normal_component(name: &str) -> bool {
    if name.is_empty()
        || name == "."
        || name == ".."
        || name.ends_with(['.', ' '])
        || name
            .chars()
            .any(|c| c.is_control() || matches!(c, ':' | '/' | '\\'))
    {
        return false;
    }
    let base = name.split('.').next().unwrap().to_ascii_uppercase();
    !matches!(base.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        && !(base.len() == 4
            && (base.starts_with("COM") || base.starts_with("LPT"))
            && matches!(base.as_bytes()[3], b'1'..=b'9'))
}
fn safe_relative(path: &Path) -> bool {
    let Some(text) = path.to_str() else {
        return false;
    };
    let normalized = text.replace('\\', "/");
    let normalized = normalized.trim_end_matches('/');
    !normalized.is_empty()
        && path.components().all(|c| matches!(c, Component::Normal(_)))
        && normalized.split('/').all(normal_component)
}
/// The root is canonical. Walk every component; a final-leaf check alone
/// follows a junction in node_modules or in a package's lib directory.
fn checked_path(base: &Path, relative: &Path, create_dirs: bool) -> io::Result<PathBuf> {
    if !safe_relative(relative) {
        return Err(invalid("unsafe cache-relative path"));
    }
    let mut path = base.to_path_buf();
    for component in relative.components() {
        path.push(component.as_os_str());
        match fs::symlink_metadata(&path) {
            Ok(meta) => {
                if linked(&meta) {
                    return Err(invalid("linked cache ancestor or entry is forbidden"));
                }
                if !meta.is_dir() && path != base.join(relative) {
                    return Err(invalid("cache ancestor is not a directory"));
                }
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                if create_dirs {
                    fs::create_dir(&path)?;
                }
            }
            Err(e) => return Err(e),
        }
    }
    if path.exists() && !path.canonicalize()?.starts_with(base) {
        return Err(invalid("cache path resolves outside its root"));
    }
    Ok(path)
}
fn ensure_dirs(base: &Path, relative: &Path) -> io::Result<PathBuf> {
    let path = checked_path(base, relative, true)?;
    let meta = fs::symlink_metadata(&path)?;
    if linked(&meta) || !meta.is_dir() {
        return Err(invalid("cache parent must be a direct directory"));
    }
    Ok(path)
}
fn bounded_read(path: &Path, limit: usize) -> io::Result<Vec<u8>> {
    let meta = fs::symlink_metadata(path)?;
    if linked(&meta) || !meta.is_file() || meta.len() > limit as u64 {
        return Err(invalid("invalid or oversized cached file"));
    }
    let mut bytes = Vec::new();
    fs::File::open(path)?
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > limit {
        return Err(invalid("cached file grew beyond its budget"));
    }
    Ok(bytes)
}
fn expected_digest(integrity: &str) -> io::Result<Vec<u8>> {
    let expected = STANDARD
        .decode(
            integrity
                .strip_prefix("sha512-")
                .ok_or_else(|| invalid("archive must have SHA-512 integrity"))?,
        )
        .map_err(invalid)?;
    if expected.len() != 64 {
        return Err(invalid("archive SHA-512 integrity has the wrong length"));
    }
    Ok(expected)
}
fn verified_archive(bytes: &[u8], expected: &[u8]) -> bool {
    bytes.len() <= ARCHIVE_LIMIT && Sha512::digest(bytes)[..] == *expected
}
#[derive(Default, Debug)]
struct Manifest {
    files: BTreeMap<String, String>,
    dirs: BTreeSet<String>,
}
fn inspect_archive(
    bytes: &[u8],
    spec: &Value,
    mut consume: impl FnMut(&Path, &[u8], u32) -> io::Result<()>,
) -> io::Result<Manifest> {
    // Bound decompression itself, including GNU/PAX metadata consumed by tar
    // before an ordinary entry becomes visible to the caller.
    let inflated = GzDecoder::new(bytes).take(TOTAL_LIMIT + ENTRY_LIMIT as u64 * 1024);
    let mut archive = tar::Archive::new(inflated);
    let mut manifest = Manifest::default();
    let mut total = 0u64;
    let mut names: BTreeMap<String, (String, bool)> = BTreeMap::new();
    let mut package = None;
    let mut archive_root = None;
    for (index, entry) in archive.entries()?.enumerate() {
        if index >= ENTRY_LIMIT {
            return Err(invalid("archive entry budget exceeded"));
        }
        let mut entry = entry?;
        if entry.path_bytes().contains(&b'\\') {
            return Err(invalid("backslash archive paths are forbidden"));
        }
        let path = entry.path()?.to_path_buf();
        if !safe_relative(&path) {
            return Err(invalid("unsafe archive entry path"));
        }
        let mut components = path.components();
        let Some(Component::Normal(top)) = components.next() else {
            return Err(invalid("archive has no package root"));
        };
        if archive_root.as_ref().is_some_and(|root| root != top) {
            return Err(invalid(
                "archive entries disagree on their single package root",
            ));
        }
        archive_root.get_or_insert_with(|| top.to_os_string());
        let relative: PathBuf = components.collect();
        if relative.as_os_str().is_empty() {
            continue;
        }
        if !safe_relative(&relative) {
            return Err(invalid("unsafe archive package path"));
        }
        let kind = entry.header().entry_type();
        if !kind.is_dir() && !kind.is_file() {
            return Err(invalid("archive links and special files are forbidden"));
        }
        let name = relative
            .to_str()
            .ok_or_else(|| invalid("archive path is not UTF-8"))?
            .replace('\\', "/");
        if name == SOURCE || name == MARKER {
            return Err(invalid("archive collides with reserved cache metadata"));
        }
        let parts: Vec<_> = name.split('/').collect();
        for count in 1..=parts.len() {
            let part = parts[..count].join("/");
            let directory = count < parts.len() || kind.is_dir();
            if let Some((previous, was_dir)) = names.get(&part.to_ascii_lowercase()) {
                if previous != &part || *was_dir != directory || !directory {
                    return Err(invalid("duplicate or ambiguous archive path"));
                }
            } else {
                names.insert(part.to_ascii_lowercase(), (part.clone(), directory));
            }
            if directory {
                manifest.dirs.insert(part);
            }
        }
        if kind.is_dir() {
            continue;
        }
        let length = entry.size();
        total = total
            .checked_add(length)
            .ok_or_else(|| invalid("archive length overflow"))?;
        if length > FILE_LIMIT || total > TOTAL_LIMIT {
            return Err(invalid("expanded archive budget exceeded"));
        }
        let mut content = Vec::new();
        entry.read_to_end(&mut content)?;
        if content.len() as u64 != length {
            return Err(invalid("archive entry length mismatch"));
        }
        if name == "package.json" {
            package = Some(serde_json::from_slice::<Value>(&content).map_err(invalid)?);
        }
        consume(&relative, &content, entry.header().mode()?)?;
        manifest.files.insert(name, digest(&content));
    }
    let package = package.ok_or_else(|| invalid("archive package.json is absent"))?;
    if package["version"] != spec["version"] {
        return Err(invalid("archive package version differs from lock"));
    }
    if spec.get("name").is_some() && package["name"] != spec["name"] {
        return Err(invalid("archive package name differs from lock"));
    }
    Ok(manifest)
}
fn tree(dir: &Path, relative: &Path, result: &mut Manifest) -> io::Result<()> {
    let path = if relative.as_os_str().is_empty() {
        dir.to_path_buf()
    } else {
        checked_path(dir, relative, false)?
    };
    for entry in fs::read_dir(path)? {
        let entry = entry?;
        let child = relative.join(entry.file_name());
        if !safe_relative(&child) {
            return Err(invalid("unsafe cached tree path"));
        }
        let meta = fs::symlink_metadata(entry.path())?;
        if linked(&meta) {
            return Err(invalid("linked cached tree entry is forbidden"));
        }
        let name = child
            .to_str()
            .ok_or_else(|| invalid("cached filename is not UTF-8"))?
            .replace('\\', "/");
        if meta.is_dir() {
            result.dirs.insert(name);
            tree(dir, &child, result)?;
        } else if meta.is_file() {
            result.files.insert(name, String::new());
        } else {
            return Err(invalid("special cached tree entry is forbidden"));
        }
    }
    Ok(())
}
fn cached(cache: &Path, relative: &Path, spec: &Value, integrity: &str) -> io::Result<bool> {
    let destination = checked_path(cache, relative, false)?;
    let meta = match fs::symlink_metadata(&destination) {
        Ok(meta) => meta,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e),
    };
    if linked(&meta) || !meta.is_dir() {
        return Err(invalid("dependency cache must be a direct directory"));
    }
    let expected = expected_digest(integrity)?;
    let archive_path = checked_path(&destination, Path::new(SOURCE), false)?;
    let bytes = match bounded_read(&archive_path, ARCHIVE_LIMIT) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e),
    };
    if !verified_archive(&bytes, &expected) {
        return Ok(false);
    }
    let mut same = true;
    let manifest = inspect_archive(&bytes, spec, |path, content, _| {
        let path = checked_path(&destination, path, false)?;
        match bounded_read(&path, FILE_LIMIT as usize) {
            Ok(actual) if actual == content => {}
            Ok(_) => same = false,
            Err(e) if e.kind() == io::ErrorKind::NotFound => same = false,
            Err(e) => return Err(e),
        }
        Ok(())
    })?;
    let mut actual = Manifest::default();
    tree(&destination, Path::new(""), &mut actual)?;
    actual.files.remove(SOURCE);
    actual.files.remove(MARKER);
    Ok(same && actual.files.keys().eq(manifest.files.keys()) && actual.dirs == manifest.dirs)
}
fn extract(bytes: &[u8], staging: &Path, spec: &Value, integrity: &str) -> io::Result<()> {
    let manifest = inspect_archive(bytes, spec, |relative, content, mode| {
        if let Some(parent) = relative
            .parent()
            .filter(|path| !path.as_os_str().is_empty())
        {
            ensure_dirs(staging, parent)?;
        }
        let target = checked_path(staging, relative, false)?;
        fs::write(&target, content)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&target, fs::Permissions::from_mode(mode & 0o755))?;
        }
        #[cfg(not(unix))]
        let _ = mode;
        Ok(())
    })?;
    // Empty authored directories are part of the exact tree as well.
    for name in &manifest.dirs {
        ensure_dirs(staging, Path::new(name))?;
    }
    fs::write(staging.join(SOURCE), bytes)?;
    fs::write(
        staging.join(MARKER),
        serde_json::to_vec(&json!({"integrity":integrity,"files":manifest.files}))
            .map_err(invalid)?,
    )?;
    Ok(())
}
fn remove_tree(cache: &Path, relative: &Path) -> io::Result<()> {
    let destination = checked_path(cache, relative, false)?;
    if destination == cache || !destination.canonicalize()?.starts_with(cache) {
        return Err(invalid("refusing cache cleanup outside its root"));
    }
    let mut entries = Manifest::default();
    tree(&destination, Path::new(""), &mut entries)?;
    fs::remove_dir_all(destination)
}
fn install(cache: &Path, relative: &Path, spec: &Value) -> io::Result<()> {
    if !safe_relative(relative) {
        return Err(invalid("unsafe locked cache destination"));
    }
    let integrity = spec["integrity"]
        .as_str()
        .ok_or_else(|| invalid("locked archive lacks integrity"))?;
    let expected = expected_digest(integrity)?;
    let url = spec["resolved"]
        .as_str()
        .ok_or_else(|| invalid("locked archive lacks URL"))?;
    if !url.starts_with("https://registry.npmjs.org/") || url.contains('?') || url.contains('#') {
        return Err(invalid(
            "locked archives must use the immutable npm registry HTTPS URL",
        ));
    }
    if cached(cache, relative, spec, integrity)? {
        return Ok(());
    }
    println!("fetching locked source/native archive: {url}");
    let response = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(120))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(invalid)?
        .get(url)
        .send()
        .map_err(invalid)?
        .error_for_status()
        .map_err(invalid)?;
    let mut bytes = Vec::new();
    response
        .take(ARCHIVE_LIMIT as u64 + 1)
        .read_to_end(&mut bytes)?;
    if !verified_archive(&bytes, &expected) {
        return Err(invalid("locked archive size or SHA-512 integrity mismatch"));
    }
    let parent_relative = relative
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .ok_or_else(|| invalid("archive destination has no cache parent"))?;
    let parent = ensure_dirs(cache, parent_relative)?;
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(invalid)?
        .as_nanos();
    let staged_name = format!(".bentoo-extract-{}-{nonce}", std::process::id());
    let staged_relative = parent_relative.join(&staged_name);
    let staging = parent.join(staged_name);
    fs::create_dir(&staging)?;
    let result = (|| {
        extract(&bytes, &staging, spec, integrity)?;
        if !cached(cache, &staged_relative, spec, integrity)? {
            return Err(invalid(
                "fresh dependency tree did not verify against its locked archive",
            ));
        }
        let destination = checked_path(cache, relative, false)?;
        if destination.exists() {
            remove_tree(cache, relative)?;
        }
        fs::rename(&staging, destination)
    })();
    if staging.exists() {
        remove_tree(cache, &staged_relative)?;
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Fixture {
        root: PathBuf,
        cache: PathBuf,
    }
    impl Fixture {
        fn new() -> Self {
            let root = std::env::temp_dir().join(format!(
                "bentoo-deps-{}-{}",
                std::process::id(),
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            fs::create_dir(&root).unwrap();
            let root = root.canonicalize().unwrap();
            let cache = ensure_dirs(&root, Path::new("cache")).unwrap();
            Self { root, cache }
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let temp = std::env::temp_dir().canonicalize().unwrap();
            assert!(
                self.root.parent() == Some(temp.as_path())
                    && self
                        .root
                        .file_name()
                        .unwrap()
                        .to_string_lossy()
                        .starts_with("bentoo-deps-")
            );
            fs::remove_dir_all(&self.root).unwrap();
        }
    }
    fn spec() -> Value {
        json!({"name":"fixture","version":"1.0.0"})
    }
    fn archive(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let gzip = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        let mut builder = tar::Builder::new(gzip);
        for (path, bytes) in entries {
            let mut header = tar::Header::new_gnu();
            header.set_size(bytes.len() as u64);
            header.set_mode(0o755);
            // A raw header lets the path refusal be tested before any filesystem API.
            header.as_mut_bytes()[..100].fill(0);
            header.as_mut_bytes()[..path.len()].copy_from_slice(path.as_bytes());
            header.set_cksum();
            builder.append(&header, *bytes).unwrap();
        }
        builder.into_inner().unwrap().finish().unwrap()
    }
    fn good() -> Vec<u8> {
        archive(&[
            (
                "package/package.json",
                br#"{"name":"fixture","version":"1.0.0"}"#,
            ),
            ("package/lib/tool.js", b"export const safe=1"),
        ])
    }
    fn sri(bytes: &[u8]) -> String {
        format!("sha512-{}", STANDARD.encode(Sha512::digest(bytes)))
    }
    fn installed(fixture: &Fixture, bytes: &[u8]) -> PathBuf {
        let path = ensure_dirs(&fixture.cache, Path::new("node_modules/pkg")).unwrap();
        extract(bytes, &path, &spec(), &sri(bytes)).unwrap();
        path
    }
    #[test]
    fn readonly_admission_never_installs_repairs_or_removes_package_bytes() {
        let fixture = Fixture::new();
        let bytes = good();
        let mut locked = spec();
        locked["integrity"] = json!(sri(&bytes));
        locked["resolved"] = json!("https://must-not-fetch.invalid/package.tgz");
        let relative = Path::new("node_modules/pkg");
        assert!(admit_package(&fixture.cache, relative, &locked, false).is_err());
        assert!(!fixture.cache.join("node_modules").exists());
        let destination = installed(&fixture, &bytes);
        let snapshot = || {
            let mut manifest = Manifest::default();
            tree(&destination, Path::new(""), &mut manifest).unwrap();
            (manifest.files, manifest.dirs)
        };
        let before = snapshot();
        admit_package(&fixture.cache, relative, &locked, false).unwrap();
        assert_eq!(before, snapshot());
        fs::write(destination.join("lib/tool.js"), b"changed").unwrap();
        let changed = snapshot();
        assert!(admit_package(&fixture.cache, relative, &locked, false).is_err());
        assert_eq!(
            changed,
            snapshot(),
            "verification must not repair corruption"
        );
        fs::write(destination.join("extra.txt"), b"keep").unwrap();
        let extra = snapshot();
        assert!(admit_package(&fixture.cache, relative, &locked, false).is_err());
        assert_eq!(
            extra,
            snapshot(),
            "verification must not remove unknown files"
        );
        fs::remove_file(destination.join(SOURCE)).unwrap();
        let missing = snapshot();
        assert!(admit_package(&fixture.cache, relative, &locked, false).is_err());
        assert_eq!(
            missing,
            snapshot(),
            "verification must not restore an archive"
        );
    }
    #[test]
    fn readonly_tool_lookup_does_not_create_a_missing_cache_tree() {
        let fixture = Fixture::new();
        fs::create_dir(fixture.root.join("slides")).unwrap();
        fs::write(
            fixture.root.join("slides/package-lock.json"),
            br#"{"packages":{}}"#,
        )
        .unwrap();
        assert!(verify_installed(&fixture.root).is_err());
        assert!(!fixture.root.join("tools").exists());
    }
    #[test]
    fn executable_digest_is_bound_to_archive_bytes_not_the_mutable_installed_file() {
        let fixture = Fixture::new();
        let bytes = good();
        let destination = installed(&fixture, &bytes);
        let mut locked = spec();
        locked["integrity"] = json!(sri(&bytes));
        let expected = digest(b"export const safe=1");
        assert_eq!(
            archived_file_hash(
                &fixture.cache,
                Path::new("node_modules/pkg"),
                &locked,
                "lib/tool.js"
            )
            .unwrap(),
            expected
        );
        fs::write(
            destination.join("lib/tool.js"),
            b"changed between verification and copy",
        )
        .unwrap();
        assert_eq!(
            archived_file_hash(
                &fixture.cache,
                Path::new("node_modules/pkg"),
                &locked,
                "lib/tool.js"
            )
            .unwrap(),
            expected
        );
        assert_ne!(
            digest(&fs::read(destination.join("lib/tool.js")).unwrap()),
            expected
        );
        assert!(archived_file_hash(
            &fixture.cache,
            Path::new("node_modules/pkg"),
            &locked,
            "unknown.exe"
        )
        .is_err());
        fs::write(destination.join(SOURCE), b"changed archive").unwrap();
        assert!(archived_file_hash(
            &fixture.cache,
            Path::new("node_modules/pkg"),
            &locked,
            "lib/tool.js"
        )
        .is_err());
    }
    #[test]
    fn locked_nested_dependency_resolution() {
        let map =
            json!({"node_modules/a":{},"node_modules/b":{},"node_modules/a/node_modules/b":{}})
                .as_object()
                .unwrap()
                .clone();
        assert_eq!(
            resolve_package(&map, "node_modules/a", "b").unwrap(),
            "node_modules/a/node_modules/b"
        );
        assert_eq!(
            resolve_package(&map, "node_modules/b", "a").unwrap(),
            "node_modules/a"
        );
        for name in [
            "missing",
            "../escape",
            "/absolute",
            "C:/evil",
            "a/./b",
            "a\\b",
        ] {
            assert!(resolve_package(&map, "", name).is_err());
        }
    }
    #[test]
    fn portable_archive_paths_and_duplicates_are_refused_before_extraction() {
        // DefinitelyTyped's pinned archive uses reveal.js/, rather than package/.
        // Strip one consistent safe root without trusting a particular spelling.
        let manifest = inspect_archive(
            &archive(&[
                (
                    "reveal.js/package.json",
                    br#"{"name":"fixture","version":"1.0.0"}"#,
                ),
                ("reveal.js/index.d.ts", b"export {}"),
            ]),
            &spec(),
            |_, _, _| Ok(()),
        )
        .unwrap();
        assert!(manifest.files.contains_key("index.d.ts"));
        for name in [
            "../escape",
            "/absolute",
            "C:/evil",
            "package/../evil",
            "package/.. /evil",
            "package/CON",
            "package/NUL.txt",
            "package/file.",
            "package/file ",
            "",
        ] {
            assert!(!safe_relative(Path::new(name)), "{name}");
        }
        assert!(safe_relative(Path::new("package/lib/tool.exe")));
        for name in [
            "package/../escape",
            "package/.. /escape",
            "package/lib\\escape",
            "package/CON",
            "foreign/tool.js",
        ] {
            assert!(
                inspect_archive(
                    &archive(&[
                        ("package/package.json", br#"{"version":"1.0.0"}"#),
                        (name, b"bad")
                    ]),
                    &spec(),
                    |_, _, _| Ok(())
                )
                .is_err(),
                "{name}"
            );
        }
        for paths in [
            ["package/a", "package/a"],
            ["package/A", "package/a"],
            ["package/Dir/a", "package/dir/b"],
        ] {
            assert!(inspect_archive(
                &archive(&[(paths[0], b"a"), (paths[1], b"b")]),
                &spec(),
                |_, _, _| Ok(())
            )
            .unwrap_err()
            .to_string()
            .contains("ambiguous"));
        }
    }
    #[test]
    fn cache_rederives_trust_from_archive_and_ignores_forged_marker() {
        let f = Fixture::new();
        let bytes = good();
        let destination = installed(&f, &bytes);
        let integrity = sri(&bytes);
        let relative = Path::new("node_modules/pkg");
        assert!(cached(&f.cache, relative, &spec(), &integrity).unwrap());
        fs::write(destination.join("lib/tool.js"), b"malicious replacement").unwrap();
        fs::write(destination.join(MARKER),serde_json::to_vec(&json!({"integrity":integrity,"files":{"package.json":digest(br#"{"name":"fixture","version":"1.0.0"}"#),"lib/tool.js":digest(b"malicious replacement")}})).unwrap()).unwrap();
        assert!(
            !cached(&f.cache, relative, &spec(), &integrity).unwrap(),
            "rewriting executable and marker must not forge pinned archive integrity"
        );
        fs::write(destination.join("lib/tool.js"), b"export const safe=1").unwrap();
        assert!(
            cached(&f.cache, relative, &spec(), &integrity).unwrap(),
            "marker contents are diagnostic only"
        );
        fs::write(
            destination.join("lib/unlisted.ts"),
            b"export const injected=1",
        )
        .unwrap();
        assert!(
            !cached(&f.cache, relative, &spec(), &integrity).unwrap(),
            "unlisted injected files must not enter frontend staging"
        );
        fs::remove_file(destination.join("lib/unlisted.ts")).unwrap();
        fs::create_dir(destination.join("extra-empty-directory")).unwrap();
        assert!(
            !cached(&f.cache, relative, &spec(), &integrity).unwrap(),
            "unlisted directories must not be accepted either"
        );
        fs::remove_dir(destination.join("extra-empty-directory")).unwrap();
        let mut altered = bytes.clone();
        altered[0] ^= 1;
        fs::write(destination.join(SOURCE), altered).unwrap();
        assert!(
            !cached(&f.cache, relative, &spec(), &integrity).unwrap(),
            "retained archive itself is rehashed on every reuse"
        );
    }
    #[test]
    fn missing_original_archive_never_falls_back_to_a_marker() {
        let f = Fixture::new();
        let bytes = good();
        let destination = installed(&f, &bytes);
        fs::remove_file(destination.join(SOURCE)).unwrap();
        assert!(!cached(
            &f.cache,
            Path::new("node_modules/pkg"),
            &spec(),
            &sri(&bytes)
        )
        .unwrap());
        assert!(expected_digest("sha512-fixture").is_err());
        assert!(expected_digest("sha256-anything").is_err());
    }
    fn link_dir(target: &Path, link: &Path) {
        #[cfg(unix)]
        std::os::unix::fs::symlink(target, link).unwrap();
        #[cfg(windows)]
        {
            if std::os::windows::fs::symlink_dir(target, link).is_err() {
                let status = std::process::Command::new("cmd")
                    .args(["/c", "mklink", "/J"])
                    .arg(link)
                    .arg(target)
                    .stdout(std::process::Stdio::null())
                    .status()
                    .unwrap();
                assert!(status.success());
            }
        }
    }
    fn unlink_dir(link: &Path) {
        #[cfg(unix)]
        fs::remove_file(link).unwrap();
        #[cfg(windows)]
        fs::remove_dir(link).unwrap();
    }
    #[test]
    fn no_linked_cache_ancestor_can_be_read_created_or_deleted_through() {
        let f = Fixture::new();
        let outside = f.root.join("outside");
        fs::create_dir(&outside).unwrap();
        fs::write(outside.join("sentinel"), b"keep").unwrap();
        let link = f.cache.join("node_modules");
        link_dir(&outside, &link);
        assert!(cached(
            &f.cache,
            Path::new("node_modules/pkg"),
            &spec(),
            &sri(&good())
        )
        .unwrap_err()
        .to_string()
        .contains("linked"));
        assert!(ensure_dirs(&f.cache, Path::new("node_modules/pkg")).is_err());
        assert!(remove_tree(&f.cache, Path::new("node_modules/pkg")).is_err());
        assert_eq!(fs::read(outside.join("sentinel")).unwrap(), b"keep");
        unlink_dir(&link);
    }
    #[test]
    fn a_link_inside_a_previously_valid_package_is_also_refused() {
        let f = Fixture::new();
        let bytes = good();
        let destination = installed(&f, &bytes);
        let outside = f.root.join("outside");
        fs::create_dir(&outside).unwrap();
        fs::write(outside.join("tool.js"), b"export const safe=1").unwrap();
        fs::remove_file(destination.join("lib/tool.js")).unwrap();
        fs::remove_dir(destination.join("lib")).unwrap();
        let link = destination.join("lib");
        link_dir(&outside, &link);
        assert!(cached(
            &f.cache,
            Path::new("node_modules/pkg"),
            &spec(),
            &sri(&bytes)
        )
        .is_err());
        assert!(remove_tree(&f.cache, Path::new("node_modules/pkg")).is_err());
        unlink_dir(&link);
        assert_eq!(
            fs::read(outside.join("tool.js")).unwrap(),
            b"export const safe=1"
        );
    }
}
