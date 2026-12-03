// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Local owned output trees. Linux uses retaining file exchange; Windows uses
//! explicitly non-atomic, pinned in-place writes with verified byte backups.
//! Neither mode is one atomic site swap. Prior generations and all interrupted
//! operation evidence remain in bounded private archives outside both sites.
use super::inputs::{direct, hash, invalid, read};
use crate::deck_assets::{directory_identity, owned_stage, DirectoryIdentity};
use crate::native_file_ops::{self, FileIdentity, PinnedLock};
use p256::elliptic_curve::rand_core::{OsRng, RngCore};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    cell::RefCell,
    collections::BTreeMap,
    fs::{self, File, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
};

pub const FILES: [&str; 10] = [
    "library/index.html",
    "library/404.html",
    "library/_headers",
    "library/sw.js",
    "library/manifest.webmanifest",
    "library/icon-192.png",
    "library/icon-512.png",
    "frame/frame.html",
    "frame/_headers",
    "build.json",
];
const OWNER: &str = ".bentoo-home-owner.json";
const MANIFEST: &str = ".bentoo-home-manifest.json";
const JOURNAL: &str = ".bentoo-home-journal.json";
const LOCK: &str = ".bentoo-home-build.lock";
const ARCHIVES: &str = "_bentoo-archive";
const ARCHIVE_OWNER: &str = ".bentoo-home-archive-owner";
const BUNDLE: &str = ".bentoo-home-archive.json";
const MAX_FILE: u64 = 128 * 1024 * 1024;
const MAX_TREE: u64 = 256 * 1024 * 1024;
const MAX_ARCHIVE: u64 = 512 * 1024 * 1024;
const MAX_GENERATIONS: usize = 128;
// Paths for every possible replacement are part of journal/2's fixed recipe,
// including bounded retries after a process interrupts a rollback primitive.
const RECOVERY_ATTEMPTS: usize = 4;
const EXCHANGE_DIR: &str = "exchange";
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum Mode {
    #[serde(rename = "linux-retaining-exchange/1")]
    Exchange,
    #[serde(rename = "windows-pinned-in-place/1")]
    PinnedInPlace,
}
impl Mode {
    fn current() -> io::Result<Self> {
        if cfg!(target_os = "linux") {
            Ok(Self::Exchange)
        } else if cfg!(windows) {
            Ok(Self::PinnedInPlace)
        } else {
            Err(invalid("same-output home rebuilds have only been reviewed on Windows and Linux; use a fresh supported owned workspace"))
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Owner {
    format: String,
    nonce: String,
    lock_identity: FileIdentity,
}
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Artifact {
    bytes: u64,
    sha256: String,
}
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    format: String,
    owner: String,
    generation: u64,
    files: BTreeMap<String, Artifact>,
    receipts: Value,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Journal {
    format: String,
    mode: Mode,
    owner: String,
    archive: String,
    old: String,
    new: String,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Archive {
    format: String,
    mode: Mode,
    owner: String,
    old: String,
    new: String,
}
#[derive(PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Intent {
    format: String,
    mode: Mode,
    owner: String,
    operation: String,
    old_hash: String,
    new_hash: String,
    source_identity: FileIdentity,
    previous_identity: FileIdentity,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Failure {
    format: String,
    mode: Mode,
    owner: String,
    operation: String,
    phase: String,
    previous_location: String,
    writes_started: bool,
    preserved_paths: Vec<PathBuf>,
}

fn token() -> io::Result<String> {
    let mut bytes = [0; 16];
    OsRng
        .try_fill_bytes(&mut bytes)
        .map_err(|_| invalid("OS randomness failed"))?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}
fn safe_name(s: &str) -> bool {
    let upper = s.to_ascii_uppercase();
    !s.is_empty()
        && s.len() <= 80
        && s.as_bytes()[0].is_ascii_alphanumeric()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        && !matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        && !["COM", "LPT"].iter().any(|p| {
            upper
                .strip_prefix(p)
                .is_some_and(|n| matches!(n, "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9"))
        })
}
fn valid_hash(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
fn valid_nonce(s: &str) -> bool {
    s.len() == 32
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
fn encode<T: Serialize>(v: &T) -> io::Result<Vec<u8>> {
    let mut b = serde_json::to_vec_pretty(v).map_err(invalid)?;
    b.push(b'\n');
    Ok(b)
}
fn decode<T: for<'a> Deserialize<'a>>(p: &Path) -> io::Result<T> {
    serde_json::from_slice(&read(p, 16 * 1024 * 1024)?).map_err(invalid)
}
fn create(path: &Path, bytes: &[u8]) -> io::Result<()> {
    direct(
        path.parent()
            .ok_or_else(|| invalid("missing owned file parent"))?,
    )?;
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}
fn sync_directory(path: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        File::open(path)?.sync_all()?;
    }
    #[cfg(not(unix))]
    {
        let _ = path;
    }
    Ok(())
}
fn file_bytes(path: &Path) -> io::Result<Vec<u8>> {
    read(path, MAX_FILE)
}
fn digest(path: &Path) -> io::Result<String> {
    Ok(hash(file_bytes(path)?))
}
fn files_valid(files: &BTreeMap<String, Vec<u8>>) -> io::Result<()> {
    if files.len() != FILES.len()
        || FILES.iter().any(|p| !files.contains_key(*p))
        || files.values().any(|v| v.len() as u64 > MAX_FILE)
        || files.values().map(|v| v.len() as u64).sum::<u64>() > MAX_TREE
    {
        return Err(invalid(
            "home output must contain the exact bounded ten-file site tree",
        ));
    }
    Ok(())
}
fn make_manifest(
    owner: &str,
    generation: u64,
    files: &BTreeMap<String, Vec<u8>>,
    receipts: &Value,
) -> io::Result<Manifest> {
    files_valid(files)?;
    let m = Manifest {
        format: "bentoo/home-native-manifest/1".into(),
        owner: owner.into(),
        generation,
        files: files
            .iter()
            .map(|(k, v)| {
                (
                    k.clone(),
                    Artifact {
                        bytes: v.len() as u64,
                        sha256: hash(v),
                    },
                )
            })
            .collect(),
        receipts: receipts.clone(),
    };
    if encode(&m)?.len() > 16 * 1024 * 1024 {
        return Err(invalid("home input receipt budget exceeded"));
    }
    Ok(m)
}
fn manifest_shape(m: &Manifest, owner: &str) -> io::Result<()> {
    if m.format != "bentoo/home-native-manifest/1"
        || m.owner != owner
        || m.generation == 0
        || m.files.len() != FILES.len()
        || FILES.iter().any(|p| !m.files.contains_key(*p))
        || m.files
            .values()
            .any(|v| v.bytes > MAX_FILE || !valid_hash(&v.sha256))
        || m.files.values().map(|v| v.bytes).sum::<u64>() > MAX_TREE
    {
        return Err(invalid("invalid owned home output manifest"));
    }
    Ok(())
}
fn verify_files(root: &Path, m: &Manifest) -> io::Result<()> {
    for (name, want) in &m.files {
        let bytes = file_bytes(&root.join(name))?;
        if bytes.len() as u64 != want.bytes || hash(bytes) != want.sha256 {
            return Err(invalid(format!("owned home output was modified: {name}")));
        }
    }
    Ok(())
}

struct Held {
    path: PathBuf,
    id: DirectoryIdentity,
    _handle: File,
}
impl Held {
    fn new(path: &Path) -> io::Result<Self> {
        let (h, id) = directory_identity(path)?;
        Ok(Self {
            path: path.into(),
            id,
            _handle: h,
        })
    }
    fn check(&self) -> io::Result<()> {
        if directory_identity(&self.path)?.1 != self.id {
            return Err(invalid("owned home directory identity changed"));
        }
        Ok(())
    }
}
struct Owned {
    root: Held,
    library: Held,
    frame: Held,
    archives: Held,
    nonce: String,
    lock_identity: FileIdentity,
    lock: RefCell<Option<PinnedLock>>,
}
impl Owned {
    fn open(path: &Path) -> io::Result<Self> {
        let root = Held::new(path)?;
        let owner: Owner = decode(&path.join(OWNER))?;
        if owner.format != "bentoo/home-native-owned/2" || !valid_nonce(&owner.nonce) {
            return Err(invalid(
                "--out requires this native home builder's owned workspace",
            ));
        }
        let archives = Held::new(&path.join(ARCHIVES))?;
        if read(&archives.path.join(ARCHIVE_OWNER), 256)? != owner.nonce.as_bytes() {
            return Err(invalid("home archive ownership changed"));
        }
        let s = Self {
            root,
            library: Held::new(&path.join("library"))?,
            frame: Held::new(&path.join("frame"))?,
            archives,
            nonce: owner.nonce,
            lock_identity: owner.lock_identity,
            lock: RefCell::new(None),
        };
        s.check()?;
        Ok(s)
    }
    fn check(&self) -> io::Result<()> {
        for d in [&self.root, &self.library, &self.frame, &self.archives] {
            d.check()?;
        }
        let owner: Owner = decode(&self.root.path.join(OWNER))?;
        if owner.format != "bentoo/home-native-owned/2"
            || owner.nonce != self.nonce
            || owner.lock_identity != self.lock_identity
            || native_file_ops::file_identity(&self.root.path.join(LOCK))?.1 != self.lock_identity
            || read(&self.archives.path.join(ARCHIVE_OWNER), 256)? != self.nonce.as_bytes()
        {
            return Err(invalid("home output ownership changed"));
        }
        if let Some(lock) = self.lock.borrow().as_ref() {
            lock.check()?;
        }
        Ok(())
    }
    fn manifest(&self) -> io::Result<Manifest> {
        self.check()?;
        let m: Manifest = decode(&self.root.path.join(MANIFEST))?;
        manifest_shape(&m, &self.nonce)?;
        verify_files(&self.root.path, &m)?;
        self.check()?;
        Ok(m)
    }
    fn lock(&self) -> io::Result<()> {
        self.check()?;
        if self.lock.borrow().is_some() {
            return Err(invalid(
                "home workspace lock is already held by this builder",
            ));
        }
        let p = self.root.path.join(LOCK);
        direct(&p)?;
        if fs::symlink_metadata(&p)?.len() != 0 || !fs::symlink_metadata(&p)?.is_file() {
            return Err(invalid("invalid home rebuild lock"));
        }
        let lock = native_file_ops::open_pinned_lock(&p, &self.lock_identity)?;
        lock.check()?;
        *self.lock.borrow_mut() = Some(lock);
        self.check()?;
        Ok(())
    }
}
fn cache(root: &Path, create_missing: bool) -> io::Result<PathBuf> {
    direct(root)?;
    let mut p = root.canonicalize()?;
    for part in ["tools", "bentoo-cli", ".cache", "home-web-build"] {
        p.push(part);
        match fs::symlink_metadata(&p) {
            Ok(m) if m.is_dir() => direct(&p)?,
            Ok(_) => return Err(invalid("native home cache parent is not a directory")),
            Err(e) if e.kind() == io::ErrorKind::NotFound && create_missing => {
                crate::guestbook::private_dir(&p)?;
                direct(&p)?;
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
    }
    Ok(p)
}
fn canonical_future(path: &Path) -> io::Result<PathBuf> {
    match direct(path) {
        Ok(()) => return path.canonicalize(),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    // --check must also accept a not-yet-created owned cache, while neither
    // creating it nor canonicalizing away an existing ancestor link.
    let mut cursor = path;
    let mut tail = Vec::new();
    loop {
        match fs::symlink_metadata(cursor) {
            Ok(_) => {
                direct(cursor)?;
                let mut result = cursor.canonicalize()?;
                for segment in tail.iter().rev() {
                    result.push(segment);
                }
                return Ok(result);
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                let segment = cursor
                    .file_name()
                    .and_then(|s| s.to_str())
                    .ok_or_else(|| invalid("invalid future home cache parent"))?;
                if matches!(segment, "." | "..")
                    || segment.is_empty()
                    || segment
                        .bytes()
                        .any(|b| matches!(b, b'/' | b'\\' | b':' | 0))
                {
                    return Err(invalid("unsafe future home cache parent component"));
                }
                tail.push(segment.to_string());
                cursor = cursor
                    .parent()
                    .ok_or_else(|| invalid("future home cache has no existing parent"))?;
            }
            Err(e) => return Err(e),
        }
    }
}
fn destination(
    root: &Path,
    requested: Option<&Path>,
    workspace: Option<&str>,
    create_missing: bool,
) -> io::Result<(PathBuf, PathBuf)> {
    if requested.is_some() && workspace.is_some() {
        return Err(invalid("use --out or --workspace, not both"));
    }
    let parent = cache(root, false)?;
    let name = if let Some(path) = requested {
        let raw = if path.is_absolute() {
            path.to_path_buf()
        } else {
            std::env::current_dir()?.join(path)
        };
        let name = raw
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or_else(|| invalid("--out must name one owned home cache workspace"))?;
        if !safe_name(name) {
            return Err(invalid("invalid home workspace name"));
        }
        let raw_parent = raw
            .parent()
            .ok_or_else(|| invalid("invalid home --out parent"))?;
        // Check the caller's original spelling before canonicalizing: a link
        // hidden by canonicalization must not grant access to an owned tree.
        if canonical_future(raw_parent)? != canonical_future(&parent)? {
            return Err(invalid("--out is limited to this checkout's owned home-web-build cache; arbitrary legacy output trees cannot be adopted"));
        }
        name.to_string()
    } else if let Some(name) = workspace {
        if !safe_name(name) {
            return Err(invalid("invalid home workspace name"));
        }
        name.into()
    } else {
        format!("local-{}", token()?)
    };
    if create_missing {
        // Validate the complete selection before creating even cache parents.
        if cache(root, true)? != parent {
            return Err(invalid(
                "home output cache identity changed while selecting its destination",
            ));
        }
    }
    Ok((parent.clone(), parent.join(name)))
}

/// Validate an explicitly selected existing destination without creating,
/// repairing, recovering, locking-for-write or otherwise changing its tree.
/// No destination means the original --check has no output tree to inspect.
pub fn check_target(
    root: &Path,
    requested: Option<&Path>,
    workspace: Option<&str>,
) -> io::Result<Option<PathBuf>> {
    if requested.is_none() && workspace.is_none() {
        return Ok(None);
    }
    let (_, path) = destination(root, requested, workspace, false)?;
    match fs::symlink_metadata(&path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Some(path)),
        Err(e) => Err(e),
        Ok(_) => {
            let owned = Owned::open(&path)?;
            match fs::symlink_metadata(path.join(JOURNAL)) {
                Err(e) if e.kind()==io::ErrorKind::NotFound=>{},
                Err(e)=>return Err(e),
                Ok(_)=>return Err(invalid("home output has an interrupted rebuild; --check is read-only and will not recover it")),
            }
            owned.manifest()?;
            Ok(Some(path))
        }
    }
}
fn archive_budget(owned: &Owned, required: u64) -> io::Result<()> {
    let path = &owned.archives.path;
    fn count(path: &Path, depth: usize, bytes: &mut u64, entries: &mut usize) -> io::Result<()> {
        if depth > 5 {
            return Err(invalid("unexpected native home archive layout"));
        }
        direct(path)?;
        for entry in fs::read_dir(path)? {
            let entry = entry?;
            let p = entry.path();
            direct(&p)?;
            let m = fs::symlink_metadata(&p)?;
            *entries += 1;
            if *entries > 10000 {
                return Err(invalid("native home archive entry budget exceeded"));
            }
            if m.is_dir() {
                count(&p, depth + 1, bytes, entries)?;
            } else if m.is_file() {
                *bytes = bytes
                    .checked_add(m.len())
                    .ok_or_else(|| invalid("archive size overflow"))?;
            } else {
                return Err(invalid("special native home archive entry"));
            }
        }
        Ok(())
    }
    let mut generations = 0;
    for entry in fs::read_dir(path)? {
        let e = entry?;
        if e.file_name() == ARCHIVE_OWNER {
            continue;
        }
        let name = e
            .file_name()
            .into_string()
            .map_err(|_| invalid("non-UTF8 home archive name"))?;
        if let Some(nonce) = name.strip_prefix(".pending-") {
            // A process can die before publishing its archive. Such a
            // recognizable, bounded staging tree is retained, never adopted,
            // resumed or recursively deleted by a subsequent invocation.
            if !valid_nonce(nonce) || !fs::symlink_metadata(e.path())?.is_dir() {
                return Err(invalid("invalid interrupted home archive stage"));
            }
            let marker = read(&e.path().join(".bentoo-stage-owner"), 256)?;
            if !std::str::from_utf8(&marker).is_ok_and(valid_nonce) {
                return Err(invalid("unowned interrupted home archive stage"));
            }
            generations += 1;
            continue;
        }
        if !name.starts_with("generation-")
            || !safe_name(&name)
            || !fs::symlink_metadata(e.path())?.is_dir()
        {
            return Err(invalid("unknown entry in private home archives"));
        }
        let held = Held::new(&e.path())?;
        let bundle: Archive = decode(&e.path().join(BUNDLE))?;
        if bundle.format != "bentoo/home-native-archive/2"
            || bundle.mode != Mode::current()?
            || bundle.owner != owned.nonce
            || !valid_hash(&bundle.old)
            || !valid_hash(&bundle.new)
        {
            return Err(invalid("private home archive was modified"));
        }
        let old = archive_manifest(&e.path(), "old", &owned.nonce, &bundle.old)?;
        let new = archive_manifest(&e.path(), "new", &owned.nonce, &bundle.new)?;
        if old.generation.checked_add(1) != Some(new.generation) {
            return Err(invalid("private home archive generation changed"));
        }
        verify_exchanges(
            &e.path(),
            &old,
            &new,
            &Journal {
                format: "bentoo/home-native-journal/2".into(),
                mode: bundle.mode,
                owner: owned.nonce.clone(),
                archive: name,
                old: bundle.old,
                new: bundle.new,
            },
            None,
        )?;
        held.check()?;
        generations += 1;
    }
    let mut bytes = 0;
    count(path, 0, &mut bytes, &mut 0)?;
    if generations >= MAX_GENERATIONS || bytes.checked_add(required).is_none_or(|v| v > MAX_ARCHIVE)
    {
        return Err(invalid(
            "native home archive budget is full; use a fresh owned workspace",
        ));
    }
    Ok(())
}
fn fill(path: &Path, files: &BTreeMap<String, Vec<u8>>) -> io::Result<()> {
    for name in ["library", "frame"] {
        crate::guestbook::private_dir(&path.join(name))?;
    }
    for (name, bytes) in files {
        create(&path.join(name), bytes)?;
    }
    sync_directory(&path.join("library"))?;
    sync_directory(&path.join("frame"))?;
    sync_directory(path)
}
fn operation_name(index: usize) -> io::Result<&'static str> {
    if index < FILES.len() {
        Ok(FILES[index])
    } else if index == FILES.len() {
        Ok(MANIFEST)
    } else {
        Err(invalid("invalid home replacement operation"))
    }
}
fn operation_hashes<'a>(
    old: &'a Manifest,
    new: &'a Manifest,
    journal: &'a Journal,
    index: usize,
) -> io::Result<(&'a str, &'a str)> {
    if index == FILES.len() {
        return Ok((&journal.old, &journal.new));
    }
    let name = operation_name(index)?;
    Ok((&old.files[name].sha256, &new.files[name].sha256))
}
fn operation_paths(
    archive: &Path,
    index: usize,
    rollback: Option<usize>,
) -> io::Result<(PathBuf, PathBuf)> {
    operation_name(index)?;
    let prefix = if let Some(attempt) = rollback {
        if attempt >= RECOVERY_ATTEMPTS {
            return Err(invalid("home rollback retry budget exhausted"));
        }
        format!("rollback-{index}-{attempt}")
    } else {
        format!("forward-{index}")
    };
    Ok((
        archive.join(EXCHANGE_DIR).join(format!("{prefix}-source")),
        archive
            .join(EXCHANGE_DIR)
            .join(format!("{prefix}-displaced")),
    ))
}
fn operation_records(source: &Path) -> io::Result<(PathBuf, PathBuf)> {
    let name = source
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| invalid("invalid home exchange source"))?;
    let prefix = name
        .strip_suffix("-source")
        .ok_or_else(|| invalid("invalid home exchange source suffix"))?;
    Ok((
        source.with_file_name(format!("{prefix}-intent.json")),
        source.with_file_name(format!("{prefix}-failure.json")),
    ))
}
fn optional_digest(path: &Path) -> io::Result<Option<String>> {
    match digest(path) {
        Ok(value) => Ok(Some(value)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}
fn verify_exchanges(
    path: &Path,
    old: &Manifest,
    new: &Manifest,
    journal: &Journal,
    active_root: Option<&Path>,
) -> io::Result<()> {
    let held = Held::new(&path.join(EXCHANGE_DIR))?;
    let mut known = std::collections::BTreeSet::new();
    for index in 0..=FILES.len() {
        let mut target_identities = Vec::new();
        let (old_hash, new_hash) = operation_hashes(old, new, journal, index)?;
        for direction in std::iter::once(None).chain((0..RECOVERY_ATTEMPTS).map(Some)) {
            let (source, displaced) = operation_paths(path, index, direction)?;
            let (intent_path, failure_path) = operation_records(&source)?;
            known.insert(source.file_name().unwrap().to_owned());
            known.insert(displaced.file_name().unwrap().to_owned());
            known.insert(intent_path.file_name().unwrap().to_owned());
            known.insert(failure_path.file_name().unwrap().to_owned());
            match fs::symlink_metadata(&failure_path) {
                Ok(_) => return Err(invalid("home exchange has sticky native failure evidence; automatic recovery is refused")),
                Err(e) if e.kind() == io::ErrorKind::NotFound => {},
                Err(e) => return Err(e),
            }
            let (expected_old, expected_new) = if direction.is_some() {
                (new_hash, old_hash)
            } else {
                (old_hash, new_hash)
            };
            let intent = match read(&intent_path, 1024 * 1024) {
                Ok(bytes) => {
                    let intent: Intent = serde_json::from_slice(&bytes).map_err(invalid)?;
                    if intent.format != "bentoo/home-native-exchange/1"
                        || intent.mode != journal.mode
                        || intent.owner != journal.owner
                        || intent.operation != source.file_name().unwrap().to_string_lossy()
                        || intent.old_hash != expected_old
                        || intent.new_hash != expected_new
                    {
                        return Err(invalid("home exchange intent changed"));
                    }
                    target_identities.push(intent.previous_identity.clone());
                    if journal.mode == Mode::Exchange {
                        target_identities.push(intent.source_identity.clone());
                    }
                    Some(intent)
                }
                Err(e) if e.kind() == io::ErrorKind::NotFound => None,
                Err(e) => return Err(e),
            };
            let source_hash = optional_digest(&source)?;
            let displaced_hash = optional_digest(&displaced)?;
            if let Some(found) = source_hash.as_ref() {
                if found != expected_new {
                    return Err(invalid("home exchange source contains unexpected or partially displaced bytes; all objects are retained"));
                }
                if let Some(intent) = intent.as_ref() {
                    if native_file_ops::file_identity(&source)?.1 != intent.source_identity {
                        return Err(invalid(
                            "home exchange source object changed; automatic recovery is refused",
                        ));
                    }
                }
            }
            if let Some(found) = displaced_hash.as_ref() {
                let intent = intent
                    .as_ref()
                    .ok_or_else(|| invalid("home exchange has an unregistered retained object"))?;
                if found != expected_old
                    || (journal.mode == Mode::Exchange
                        && native_file_ops::file_identity(&displaced)?.1
                            != intent.previous_identity)
                {
                    return Err(invalid("home exchange retained a third-party object; automatic recovery is refused"));
                }
            }
            if journal.mode == Mode::Exchange
                && intent.is_some()
                && source_hash.is_some() == displaced_hash.is_some()
            {
                return Err(invalid("home native replacement has a partial or ambiguous object layout; automatic recovery is refused"));
            }
            if journal.mode == Mode::PinnedInPlace && intent.is_some() && source_hash.is_none() {
                return Err(invalid("pinned in-place update lost its retained candidate; automatic recovery is refused"));
            }
        }
        if let Some(root) = active_root {
            if !target_identities.is_empty()
                && !target_identities.contains(
                    &native_file_ops::file_identity(&root.join(operation_name(index)?))?.1,
                )
            {
                return Err(invalid(
                    "active home journal target object changed; automatic recovery is refused",
                ));
            }
        }
    }
    for entry in fs::read_dir(&held.path)? {
        if !known.contains(&entry?.file_name()) {
            return Err(invalid("unknown file in home exchange evidence"));
        }
    }
    held.check()
}
struct Swap<'a> {
    mode: Mode,
    archive: &'a Path,
    index: usize,
    rollback: Option<usize>,
    bytes: &'a [u8],
    new_hash: &'a str,
    allowed: &'a [&'a str],
}
fn record_failure(
    owned: &Owned,
    source: &Path,
    mode: Mode,
    phase: String,
    previous_location: String,
    writes_started: bool,
    preserved_paths: Vec<PathBuf>,
) -> io::Result<()> {
    let (_, path) = operation_records(source)?;
    let record = Failure {
        format: "bentoo/home-native-exchange-failure/1".into(),
        mode,
        owner: owned.nonce.clone(),
        operation: source.file_name().unwrap().to_string_lossy().into_owned(),
        phase,
        previous_location,
        writes_started,
        preserved_paths,
    };
    create(&path, &encode(&record)?)?;
    sync_directory(path.parent().unwrap())
}
fn replace(
    owned: &Owned,
    swap: Swap<'_>,
    checkpoint: &mut dyn FnMut(&str) -> io::Result<()>,
) -> io::Result<()> {
    let Swap {
        mode,
        archive,
        index,
        rollback,
        bytes,
        new_hash,
        allowed,
    } = swap;
    if hash(bytes) != new_hash {
        return Err(invalid(
            "home replacement source no longer matches its journal",
        ));
    }
    owned.check()?;
    let held = Held::new(&archive.join(EXCHANGE_DIR))?;
    let name = operation_name(index)?;
    let target = owned.root.path.join(name);
    let expected = digest(&target)?;
    if !allowed.contains(&expected.as_str()) {
        return Err(invalid(format!(
            "home rebuild refuses third-party modified file: {name}"
        )));
    }
    let (source, displaced) = operation_paths(archive, index, rollback)?;
    let (intent_path, failure_path) = operation_records(&source)?;
    if fs::symlink_metadata(&displaced).is_ok() || fs::symlink_metadata(&failure_path).is_ok() {
        return Err(invalid(
            "home replacement slot has retained evidence and cannot be reused",
        ));
    }
    match optional_digest(&source)? {
        Some(value) if value == new_hash => {}
        Some(_) => return Err(invalid("home replacement candidate was modified")),
        None if rollback.is_some() => create(&source, bytes)?,
        None => return Err(invalid("missing journaled forward replacement candidate")),
    }
    let intent = Intent {
        format: "bentoo/home-native-exchange/1".into(),
        mode,
        owner: owned.nonce.clone(),
        operation: source.file_name().unwrap().to_string_lossy().into_owned(),
        old_hash: expected.clone(),
        new_hash: new_hash.into(),
        source_identity: native_file_ops::file_identity(&source)?.1,
        previous_identity: native_file_ops::file_identity(&target)?.1,
    };
    match read(&intent_path, 1024 * 1024) {
        Ok(raw) => {
            if serde_json::from_slice::<Intent>(&raw).map_err(invalid)? != intent {
                return Err(invalid(
                    "home replacement intent no longer describes the pinned objects",
                ));
            }
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => create(&intent_path, &encode(&intent)?)?,
        Err(e) => return Err(e),
    }
    sync_directory(&held.path)?;
    owned.check()?;
    held.check()?;
    if digest(&target)? != expected {
        return Err(invalid("home output changed before its atomic replacement"));
    }
    // The negative control runs at the exact old race: after our final digest
    // and before the native primitive. The primitive must retain the ACTUAL
    // displaced object, including bytes an intervening writer just supplied.
    checkpoint(&format!("after-final-digest-{index}"))?;
    let identity_valid = match mode {
        Mode::Exchange => {
            let replaced = match native_file_ops::atomic_replace_retaining(
                &source, &target, &displaced,
            ) {
                Ok(value) => value,
                Err(error) => {
                    let phase = format!("{:?}", error.phase);
                    let location = format!("{:?}", error.previous_location);
                    let detail = error.error.to_string();
                    record_failure(
                        owned,
                        &source,
                        mode,
                        phase,
                        location,
                        true,
                        error.preserved_paths,
                    )?;
                    return Err(invalid(format!("native home replacement failed without deleting retained objects: {detail}")));
                }
            };
            replaced.previous_identity == intent.previous_identity
                && native_file_ops::file_identity(&displaced)?.1 == replaced.previous_identity
        }
        Mode::PinnedInPlace => {
            let replaced = match native_file_ops::pinned_in_place(
                &source, &target, &displaced, &expected, new_hash,
            ) {
                Ok(value) => value,
                Err(error) => {
                    let phase = format!("{:?}", error.phase);
                    let detail = error.error.to_string();
                    record_failure(
                        owned,
                        &source,
                        mode,
                        phase,
                        "Target".into(),
                        error.writes_started,
                        error.preserved_paths,
                    )?;
                    return Err(invalid(format!("pinned NON-ATOMIC home update failed; candidate, target and backup are retained: {detail}")));
                }
            };
            replaced.source_identity == intent.source_identity
                && replaced.target_identity == intent.previous_identity
                && native_file_ops::file_identity(&source)?.1 == replaced.source_identity
                && native_file_ops::file_identity(&target)?.1 == replaced.target_identity
                && native_file_ops::file_identity(&displaced)?.1 == replaced.backup_identity
        }
    };
    sync_directory(&held.path)?;
    sync_directory(target.parent().unwrap())?;
    held.check()?;
    owned.check()?;
    let valid = identity_valid
        && digest(&displaced)? == expected
        && digest(&target)? == new_hash
        && (mode != Mode::PinnedInPlace || digest(&source)? == new_hash);
    if !valid {
        record_failure(
            owned,
            &source,
            mode,
            "ContentVerify".into(),
            "Displaced".into(),
            true,
            vec![source.clone(), target, displaced],
        )?;
        return Err(invalid("native home exchange retained a conflicting object; journal and all objects are preserved"));
    }
    Ok(())
}
fn archive_manifest(path: &Path, name: &str, owner: &str, want: &str) -> io::Result<Manifest> {
    let b = read(&path.join(name).join(MANIFEST), 16 * 1024 * 1024)?;
    if hash(&b) != want {
        return Err(invalid("home recovery archive manifest changed"));
    }
    let m: Manifest = serde_json::from_slice(&b).map_err(invalid)?;
    manifest_shape(&m, owner)?;
    verify_files(&path.join(name), &m)?;
    Ok(m)
}
fn rollback(
    owned: &Owned,
    archive: &Path,
    mode: Mode,
    index: usize,
    bytes: &[u8],
    old_hash: &str,
    new_hash: &str,
) -> io::Result<()> {
    if digest(&owned.root.path.join(operation_name(index)?))? == old_hash {
        return Ok(());
    }
    for attempt in 0..RECOVERY_ATTEMPTS {
        let (source, displaced) = operation_paths(archive, index, Some(attempt))?;
        let (_, failure) = operation_records(&source)?;
        if fs::symlink_metadata(&displaced).is_ok() || fs::symlink_metadata(&failure).is_ok() {
            continue;
        }
        return replace(
            owned,
            Swap {
                mode,
                archive,
                index,
                rollback: Some(attempt),
                bytes,
                new_hash: old_hash,
                allowed: &[old_hash, new_hash],
            },
            &mut |_| Ok(()),
        );
    }
    Err(invalid(
        "home rollback exhausted its bounded retained-object slots; nothing is deleted",
    ))
}
fn recover(owned: &Owned) -> io::Result<()> {
    owned.check()?;
    let jp = owned.root.path.join(JOURNAL);
    let raw = match read(&jp, 16 * 1024 * 1024) {
        Ok(b) => b,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    let j: Journal = serde_json::from_slice(&raw).map_err(invalid)?;
    if j.format != "bentoo/home-native-journal/2"
        || j.mode != Mode::current()?
        || j.owner != owned.nonce
        || !safe_name(&j.archive)
        || !j.archive.starts_with("generation-")
        || !valid_hash(&j.old)
        || !valid_hash(&j.new)
    {
        return Err(invalid("invalid home recovery journal"));
    }
    let path = owned.archives.path.join(&j.archive);
    let archive = Held::new(&path)?;
    let a: Archive = decode(&path.join(BUNDLE))?;
    if a.format != "bentoo/home-native-archive/2"
        || a.mode != j.mode
        || a.owner != j.owner
        || a.old != j.old
        || a.new != j.new
    {
        return Err(invalid("home recovery archive owner changed"));
    }
    let old = archive_manifest(&path, "old", &j.owner, &j.old)?;
    let new = archive_manifest(&path, "new", &j.owner, &j.new)?;
    if new.generation
        != old
            .generation
            .checked_add(1)
            .ok_or_else(|| invalid("home generation overflow"))?
    {
        return Err(invalid("invalid home recovery generation"));
    }
    // Check every retained object before the first recovery write. A process
    // may have died immediately after an exchange captured foreign bytes,
    // before the original caller was able to report that conflict.
    verify_exchanges(&path, &old, &new, &j, Some(&owned.root.path))?;
    let current = digest(&owned.root.path.join(MANIFEST))?;
    if current != j.old && current != j.new {
        return Err(invalid(
            "home manifest changed outside the interrupted rebuild",
        ));
    }
    let mut all_new = true;
    for name in FILES {
        let got = digest(&owned.root.path.join(name))?;
        if got != old.files[name].sha256 && got != new.files[name].sha256 {
            return Err(invalid("home recovery refuses third-party output changes"));
        }
        all_new &= got == new.files[name].sha256;
    }
    if current != j.new || !all_new {
        for (index, name) in FILES.iter().enumerate() {
            archive.check()?;
            rollback(
                owned,
                &path,
                j.mode,
                index,
                &file_bytes(&path.join("old").join(name))?,
                &old.files[*name].sha256,
                &new.files[*name].sha256,
            )?;
        }
        rollback(
            owned,
            &path,
            j.mode,
            FILES.len(),
            &read(&path.join("old").join(MANIFEST), 16 * 1024 * 1024)?,
            &j.old,
            &j.new,
        )?;
    }
    archive.check()?;
    owned.check()?;
    verify_exchanges(&path, &old, &new, &j, Some(&owned.root.path))?;
    if read(&jp, 16 * 1024 * 1024)? != raw {
        return Err(invalid("home recovery journal changed"));
    }
    fs::remove_file(jp)?;
    sync_directory(&owned.root.path)
}

fn update_inner(
    owned: &Owned,
    files: &BTreeMap<String, Vec<u8>>,
    receipts: &Value,
    checkpoint: &mut dyn FnMut(&str) -> io::Result<()>,
) -> io::Result<()> {
    let mode = Mode::current()?;
    let old = owned.manifest()?;
    let new = make_manifest(
        &owned.nonce,
        old.generation
            .checked_add(1)
            .ok_or_else(|| invalid("home generation overflow"))?,
        files,
        receipts,
    )?;
    let old_bytes = read(&owned.root.path.join(MANIFEST), 16 * 1024 * 1024)?;
    if serde_json::from_slice::<Manifest>(&old_bytes).map_err(invalid)? != old {
        return Err(invalid("home manifest changed while preparing the rebuild"));
    }
    let new_bytes = encode(&new)?;
    let required = (old.files.values().map(|v| v.bytes).sum::<u64>()
        + files.values().map(|v| v.len() as u64).sum::<u64>()
        + old_bytes.len() as u64
        + new_bytes.len() as u64
        + 4096)
        .checked_mul(RECOVERY_ATTEMPTS as u64 + 2)
        .and_then(|v| {
            v.checked_add((FILES.len() as u64 + 1) * (RECOVERY_ATTEMPTS as u64 + 1) * 16 * 1024)
        })
        .ok_or_else(|| invalid("home exchange evidence budget overflow"))?;
    archive_budget(owned, required)?;
    let stage = owned_stage(&owned.archives.path)?;
    crate::guestbook::private_dir(&stage.path.join("old"))?;
    crate::guestbook::private_dir(&stage.path.join("new"))?;
    let mut old_files = BTreeMap::new();
    for name in FILES {
        let bytes = file_bytes(&owned.root.path.join(name))?;
        if bytes.len() as u64 != old.files[name].bytes || hash(&bytes) != old.files[name].sha256 {
            return Err(invalid(
                "home source changed while archiving its prior generation",
            ));
        }
        old_files.insert(name.into(), bytes);
    }
    verify_files(&owned.root.path, &old)?;
    fill(&stage.path.join("old"), &old_files)?;
    fill(&stage.path.join("new"), files)?;
    create(&stage.path.join("old").join(MANIFEST), &old_bytes)?;
    create(&stage.path.join("new").join(MANIFEST), &new_bytes)?;
    crate::guestbook::private_dir(&stage.path.join(EXCHANGE_DIR))?;
    for index in 0..=FILES.len() {
        let (source, _) = operation_paths(&stage.path, index, None)?;
        let name = operation_name(index)?;
        create(
            &source,
            if name == MANIFEST {
                &new_bytes
            } else {
                &files[name]
            },
        )?;
    }
    let archive_name = format!("generation-{}-{}", old.generation, token()?);
    let j = Journal {
        format: "bentoo/home-native-journal/2".into(),
        mode,
        owner: owned.nonce.clone(),
        archive: archive_name.clone(),
        old: hash(&old_bytes),
        new: hash(&new_bytes),
    };
    create(
        &stage.path.join(BUNDLE),
        &encode(&Archive {
            format: "bentoo/home-native-archive/2".into(),
            mode,
            owner: j.owner.clone(),
            old: j.old.clone(),
            new: j.new.clone(),
        })?,
    )?;
    // The directory entries for the manifests and bundle were created after
    // fill() synced the data files. Persist these metadata entries before the
    // archive is published and, critically, before any rebuild journal exists.
    sync_directory(&stage.path.join("old"))?;
    sync_directory(&stage.path.join("new"))?;
    sync_directory(&stage.path.join(EXCHANGE_DIR))?;
    sync_directory(&stage.path)?;
    archive_manifest(&stage.path, "old", &owned.nonce, &j.old)?;
    archive_manifest(&stage.path, "new", &owned.nonce, &j.new)?;
    verify_exchanges(&stage.path, &old, &new, &j, None)?;
    stage.owned()?;
    owned.check()?;
    if owned.manifest()? != old || digest(&owned.root.path.join(MANIFEST))? != j.old {
        return Err(invalid("home manifest changed before the rebuild journal"));
    }
    let archive_path = owned.archives.path.join(&archive_name);
    stage.publish(&archive_path)?;
    sync_directory(&owned.archives.path)?;
    checkpoint("archive-published")?;
    create(&owned.root.path.join(JOURNAL), &encode(&j)?)?;
    sync_directory(&owned.root.path)?;
    checkpoint("journal-created")?;
    for (index, name) in FILES.iter().enumerate() {
        checkpoint(&format!("before-file-{index}"))?;
        replace(
            owned,
            Swap {
                mode,
                archive: &archive_path,
                index,
                rollback: None,
                bytes: &files[*name],
                new_hash: &new.files[*name].sha256,
                allowed: &[&old.files[*name].sha256],
            },
            checkpoint,
        )?;
        checkpoint(&format!("after-file-{index}"))?;
    }
    checkpoint("before-manifest")?;
    replace(
        owned,
        Swap {
            mode,
            archive: &archive_path,
            index: FILES.len(),
            rollback: None,
            bytes: &new_bytes,
            new_hash: &j.new,
            allowed: &[&j.old],
        },
        checkpoint,
    )?;
    checkpoint("after-manifest")?;
    owned.manifest()?;
    verify_exchanges(&archive_path, &old, &new, &j, Some(&owned.root.path))?;
    let raw = read(&owned.root.path.join(JOURNAL), 16 * 1024 * 1024)?;
    if raw != encode(&j)? {
        return Err(invalid("home output journal changed during rebuild"));
    }
    fs::remove_file(owned.root.path.join(JOURNAL))?;
    sync_directory(&owned.root.path)
}

/// Build only under this checkout's owned cache. A repeated explicit --out
/// keeps unrelated files and a bounded prior-generation archive. Linux retains
/// displaced objects; Windows retains candidate and backup bytes while writing
/// the pinned target non-atomically. Unowned legacy trees are not adopted.
pub fn publish_with_mode(
    root: &Path,
    requested: Option<&Path>,
    workspace: Option<&str>,
    files: &BTreeMap<String, Vec<u8>>,
    receipts: &Value,
) -> io::Result<(PathBuf, bool)> {
    files_valid(files)?;
    let (parent, target) = destination(root, requested, workspace, true)?;
    let cache_guard = Held::new(&parent)?;
    match fs::symlink_metadata(&target) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            let stage = owned_stage(&parent)?;
            let nonce = token()?;
            fill(&stage.path, files)?;
            create(&stage.path.join(LOCK), &[])?;
            let (_, lock_identity) = native_file_ops::file_identity(&stage.path.join(LOCK))?;
            create(
                &stage.path.join(OWNER),
                &encode(&Owner {
                    format: "bentoo/home-native-owned/2".into(),
                    nonce: nonce.clone(),
                    lock_identity,
                })?,
            )?;
            create(
                &stage.path.join(MANIFEST),
                &encode(&make_manifest(&nonce, 1, files, receipts)?)?,
            )?;
            crate::guestbook::private_dir(&stage.path.join(ARCHIVES))?;
            create(
                &stage.path.join(ARCHIVES).join(ARCHIVE_OWNER),
                nonce.as_bytes(),
            )?;
            sync_directory(&stage.path.join(ARCHIVES))?;
            stage.owned()?;
            sync_directory(&stage.path)?;
            cache_guard.check()?;
            stage.publish(&target)?;
            sync_directory(&parent)?;
            cache_guard.check()?;
            Ok((target, false))
        }
        Err(e) => Err(e),
        Ok(_) => {
            if requested.is_none() {
                return Err(invalid(
                    "home workspace already exists; repeat rebuilds require explicit --out",
                ));
            }
            Mode::current()?;
            let owned = Owned::open(&target)?;
            owned.lock()?;
            cache_guard.check()?;
            recover(&owned)?;
            if let Err(primary) = update_inner(&owned, files, receipts, &mut |_| Ok(())) {
                if let Err(recovery) = recover(&owned) {
                    return Err(invalid(format!(
                        "home rebuild failed: {primary}; recovery refused: {recovery}"
                    )));
                }
                return Err(primary);
            }
            cache_guard.check()?;
            Ok((target, true))
        }
    }
}

#[cfg(all(test, any(windows, target_os = "linux")))]
fn publish(
    root: &Path,
    requested: Option<&Path>,
    workspace: Option<&str>,
    files: &BTreeMap<String, Vec<u8>>,
    receipts: &Value,
) -> io::Result<PathBuf> {
    publish_with_mode(root, requested, workspace, files, receipts).map(|(path, _)| path)
}

#[cfg(all(test, any(windows, target_os = "linux")))]
mod tests {
    use super::*;
    use serde_json::json;
    struct Fixture {
        stage: crate::deck_assets::Stage,
    }
    impl Fixture {
        fn new() -> Self {
            let temp = std::env::temp_dir().canonicalize().unwrap();
            Self {
                stage: owned_stage(&temp).unwrap(),
            }
        }
        fn root(&self) -> &Path {
            &self.stage.path
        }
        fn initial(&self) -> PathBuf {
            let (path, replaced) = publish_with_mode(
                self.root(),
                None,
                Some("fixture"),
                &files(1),
                &json!({"test":1}),
            )
            .unwrap();
            assert!(!replaced);
            path
        }
    }
    fn files(n: u8) -> BTreeMap<String, Vec<u8>> {
        FILES
            .iter()
            .map(|p| (p.to_string(), format!("{p}: {n}\n").into_bytes()))
            .collect()
    }
    fn lock_evidence(path: &Path) -> String {
        direct(path).unwrap();
        let metadata = fs::symlink_metadata(path).unwrap();
        assert!(metadata.is_file());
        assert_eq!(metadata.len(), 0);
        // A Windows exclusive byte-range lock deliberately prevents ReadFile,
        // including an otherwise harmless empty read. Metadata-only identity
        // evidence verifies the exact object without bypassing that lock.
        serde_json::to_string(&native_file_ops::file_identity(path).unwrap().1).unwrap()
    }
    fn snapshot(path: &Path) -> BTreeMap<String, String> {
        FILES
            .iter()
            .chain([MANIFEST, OWNER, LOCK].iter())
            .map(|p| {
                (
                    p.to_string(),
                    if *p == LOCK {
                        lock_evidence(&path.join(p))
                    } else {
                        digest(&path.join(p)).unwrap()
                    },
                )
            })
            .collect()
    }
    #[test]
    fn home_output_fresh_tree_and_existing_check_are_exact_and_readonly() {
        let f = Fixture::new();
        let out = f.initial();
        let owned = Owned::open(&out).unwrap();
        let manifest = owned.manifest().unwrap();
        assert_eq!(manifest.generation, 1);
        for (name, expected) in files(1) {
            assert_eq!(file_bytes(&out.join(name)).unwrap(), expected);
        }
        let before = snapshot(&out);
        assert_eq!(
            check_target(f.root(), Some(&out), None).unwrap(),
            Some(out.clone())
        );
        assert_eq!(snapshot(&out), before);
        assert!(!out.join(JOURNAL).exists());
    }
    #[test]
    fn home_output_owned_repeat_preserves_unrelated_and_archives() {
        let f = Fixture::new();
        let out = f.initial();
        create(
            &out.join("library").join("unrelated.txt"),
            b"third-party, retained",
        )
        .unwrap();
        let before = snapshot(&out);
        let relative = Path::new("tools/bentoo-cli/.cache/home-web-build/fixture");
        let (published, replaced) = publish_with_mode(
            f.root(),
            Some(relative),
            None,
            &files(2),
            &json!({"test":2}),
        )
        .unwrap();
        assert_eq!(published, out);
        assert!(
            replaced,
            "relative --out is resolved against the repository root"
        );
        let owned = Owned::open(&out).unwrap();
        assert_eq!(owned.manifest().unwrap().generation, 2);
        assert_eq!(
            file_bytes(&out.join("library/unrelated.txt")).unwrap(),
            b"third-party, retained"
        );
        let entries = fs::read_dir(out.join(ARCHIVES))
            .unwrap()
            .map(Result::unwrap)
            .filter(|e| e.file_name() != ARCHIVE_OWNER)
            .collect::<Vec<_>>();
        assert_eq!(entries.len(), 1);
        assert_eq!(
            digest(&entries[0].path().join("old/library/index.html")).unwrap(),
            before["library/index.html"]
        );
        assert_eq!(check_target(f.root(), Some(&out), None).unwrap(), Some(out));
    }
    #[test]
    fn home_output_refuses_unowned_modified_or_outside_targets() {
        let f = Fixture::new();
        let out = f.initial();
        assert!(publish(f.root(), None, Some("fixture"), &files(2), &Value::Null).is_err());
        fs::write(out.join("library/index.html"), b"external edit").unwrap();
        assert!(Owned::open(&out).unwrap().manifest().is_err());
        assert!(check_target(f.root(), Some(&out), None).is_err());
        assert!(publish(f.root(), Some(&out), None, &files(2), &Value::Null).is_err());
        assert_eq!(
            file_bytes(&out.join("library/index.html")).unwrap(),
            b"external edit"
        );
        assert!(publish(f.root(), Some(f.root()), None, &files(2), &Value::Null).is_err());
        assert!(publish(f.root(), None, Some("CON"), &files(2), &Value::Null).is_err());
        let mut missing = files(1);
        missing.remove(FILES[0]);
        assert!(publish(f.root(), None, Some("missing"), &missing, &Value::Null).is_err());
    }
    #[test]
    fn home_output_all_interruption_points_recover_known_generations() {
        let points = [
            "archive-published".to_string(),
            "journal-created".to_string(),
        ]
        .into_iter()
        .chain(
            (0..FILES.len()).flat_map(|i| [format!("before-file-{i}"), format!("after-file-{i}")]),
        )
        .chain(["before-manifest".to_string(), "after-manifest".to_string()]);
        for point in points {
            let f = Fixture::new();
            let out = f.initial();
            let before = snapshot(&out);
            let owned = Owned::open(&out).unwrap();
            owned.lock().unwrap();
            let mut reached = false;
            let error = update_inner(&owned, &files(2), &json!({"next":true}), &mut |p| {
                if p == point {
                    reached = true;
                    Err(invalid("injected crash"))
                } else {
                    Ok(())
                }
            });
            assert!(
                reached,
                "an earlier unrelated error prevented checkpoint {point}"
            );
            assert!(error.is_err(), "missing checkpoint {point}");
            let interrupted = snapshot(&out);
            if point == "archive-published" {
                assert!(check_target(f.root(), Some(&out), None).is_ok());
            } else {
                assert!(check_target(f.root(), Some(&out), None).is_err());
            }
            assert_eq!(snapshot(&out), interrupted, "--check wrote during {point}");
            recover(&owned).unwrap();
            let m = owned.manifest().unwrap();
            if point == "after-manifest" {
                assert_eq!(m.generation, 2);
                verify_files(
                    &out,
                    &make_manifest(&owned.nonce, 2, &files(2), &Value::Null).unwrap(),
                )
                .unwrap();
            } else {
                assert_eq!(m.generation, 1);
                assert_eq!(snapshot(&out), before, "failed rollback {point}");
            }
            assert!(!out.join(JOURNAL).exists());
        }
    }
    #[test]
    fn home_output_interrupted_third_party_changes_are_never_overwritten() {
        let f = Fixture::new();
        let out = f.initial();
        let owned = Owned::open(&out).unwrap();
        owned.lock().unwrap();
        let mut reached = false;
        assert!(update_inner(
            &owned,
            &files(2),
            &Value::Null,
            &mut |p| if p == "after-file-0" {
                reached = true;
                Err(invalid("crash"))
            } else {
                Ok(())
            }
        )
        .is_err());
        assert!(reached, "first real native exchange never completed");
        fs::write(out.join(FILES[3]), b"external concurrent change").unwrap();
        let before = snapshot(&out);
        assert!(recover(&owned).is_err());
        assert_eq!(snapshot(&out), before);
        assert!(out.join(JOURNAL).exists());
    }
    #[test]
    fn home_output_directory_replacement_and_live_lock_refused() {
        let f = Fixture::new();
        let out = f.initial();
        let owned = Owned::open(&out).unwrap();
        owned.lock().unwrap();
        assert!(Owned::open(&out).unwrap().lock().is_err());
        let original = out.join("frame-original");
        fs::rename(out.join("frame"), &original).unwrap();
        crate::guestbook::private_dir(&out.join("frame")).unwrap();
        create(&out.join("frame/sentinel"), b"must retain").unwrap();
        assert!(owned.check().is_err());
        assert_eq!(
            file_bytes(&out.join("frame/sentinel")).unwrap(),
            b"must retain"
        );
    }
    #[test]
    fn home_output_archive_budget_refuses_without_output_changes() {
        let f = Fixture::new();
        let out = f.initial();
        let owned = Owned::open(&out).unwrap();
        let before = snapshot(&out);
        create(&owned.archives.path.join("foreign"), b"unowned").unwrap();
        assert!(archive_budget(&owned, 0).is_err());
        assert!(publish(f.root(), Some(&out), None, &files(2), &Value::Null).is_err());
        assert_eq!(snapshot(&out), before);
    }
    #[test]
    fn home_output_cold_check_does_not_create_cache() {
        let f = Fixture::new();
        let out = f.root().join("tools/bentoo-cli/.cache/home-web-build/cold");
        assert_eq!(check_target(f.root(), Some(&out), None).unwrap(), Some(out));
        assert!(!f.root().join("tools").exists());
        assert_eq!(
            check_target(f.root(), None, Some("cold")).unwrap(),
            Some(f.root().join("tools/bentoo-cli/.cache/home-web-build/cold"))
        );
        assert!(!f.root().join("tools").exists());
    }
    #[test]
    fn home_output_replacement_source_and_replaced_archive_refused() {
        let f = Fixture::new();
        let out = f.initial();
        let owned = Owned::open(&out).unwrap();
        owned.lock().unwrap();
        let before = snapshot(&out);
        let old = owned.manifest().unwrap();
        assert!(replace(
            &owned,
            Swap {
                mode: Mode::current().unwrap(),
                archive: &out.join(ARCHIVES),
                index: 0,
                rollback: None,
                bytes: b"different source",
                new_hash: &old.files[FILES[0]].sha256,
                allowed: &[&old.files[FILES[0]].sha256],
            },
            &mut |_| Ok(())
        )
        .is_err());
        assert_eq!(snapshot(&out), before);
        let mut reached = false;
        assert!(update_inner(
            &owned,
            &files(2),
            &Value::Null,
            &mut |p| if p == "after-file-0" {
                reached = true;
                Err(invalid("crash"))
            } else {
                Ok(())
            }
        )
        .is_err());
        assert!(reached, "first real native exchange never completed");
        let journal: Journal = decode(&out.join(JOURNAL)).unwrap();
        let archive = out.join(ARCHIVES).join(&journal.archive);
        let saved = out.join(ARCHIVES).join("moved-original");
        fs::rename(&archive, &saved).unwrap();
        crate::guestbook::private_dir(&archive).unwrap();
        create(&archive.join("sentinel"), b"replacement must remain").unwrap();
        let interrupted = snapshot(&out);
        assert!(recover(&owned).is_err());
        assert_eq!(snapshot(&out), interrupted);
        assert_eq!(
            file_bytes(&archive.join("sentinel")).unwrap(),
            b"replacement must remain"
        );
        assert!(saved.join("old").join(FILES[0]).exists());
    }
    #[test]
    fn home_output_pre_journal_stage_is_retained_and_bounded() {
        let f = Fixture::new();
        let out = f.initial();
        let root = out.join(ARCHIVES);
        let stage = owned_stage(&root).unwrap();
        create(
            &stage.path.join("sentinel"),
            b"prior process stage retained",
        )
        .unwrap();
        let orphan = root.join(format!(".pending-{}", token().unwrap()));
        stage.publish(&orphan).unwrap();
        drop(stage);
        archive_budget(&Owned::open(&out).unwrap(), 0).unwrap();
        publish(f.root(), Some(&out), None, &files(2), &Value::Null).unwrap();
        assert_eq!(Owned::open(&out).unwrap().manifest().unwrap().generation, 2);
        assert_eq!(
            file_bytes(&orphan.join("sentinel")).unwrap(),
            b"prior process stage retained"
        );
    }
    #[test]
    fn home_output_replaced_lock_cannot_admit_second_writer() {
        let f = Fixture::new();
        let out = f.initial();
        let owned = Owned::open(&out).unwrap();
        owned.lock().unwrap();
        let moved = out.join("lock-moved-by-third-party");
        match fs::rename(out.join(LOCK), &moved) {
            Ok(()) => {
                create(&out.join(LOCK), &[]).unwrap();
                assert!(
                    Owned::open(&out).is_err(),
                    "a replacement lock with identical bytes was accepted"
                );
                assert!(owned.check().is_err());
                assert!(moved.is_file());
                assert_ne!(
                    lock_evidence(&out.join(LOCK)),
                    serde_json::to_string(&owned.lock_identity).unwrap()
                );
            }
            Err(_) => {
                // Windows' pinned handle forbids deleting/renaming the lock.
                assert!(
                    cfg!(windows),
                    "Unix lock pathname unexpectedly could not be renamed"
                );
                owned.check().unwrap();
                assert_eq!(
                    lock_evidence(&out.join(LOCK)),
                    serde_json::to_string(&owned.lock_identity).unwrap()
                );
                assert!(Owned::open(&out).unwrap().lock().is_err());
            }
        }
    }
    #[cfg(windows)]
    #[test]
    fn home_output_pinned_after_final_digest_conflicts_preserve_bytes_and_are_sticky() {
        for replace_identity in [false, true] {
            let f = Fixture::new();
            let out = f.initial();
            let owned = Owned::open(&out).unwrap();
            owned.lock().unwrap();
            let original = file_bytes(&out.join(FILES[0])).unwrap();
            let foreign = if replace_identity {
                original
            } else {
                b"foreign late ordinary write".to_vec()
            };
            let mut reached = false;
            let mut injected_identity = None;
            let error = update_inner(&owned, &files(2), &Value::Null, &mut |phase| {
                if phase == "after-final-digest-0" {
                    reached = true;
                    if replace_identity {
                        fs::rename(
                            out.join(FILES[0]),
                            out.join("original-before-foreign-replacement"),
                        )?;
                        create(&out.join(FILES[0]), &foreign)?;
                    } else {
                        fs::write(out.join(FILES[0]), &foreign)?;
                    }
                    injected_identity =
                        Some(native_file_ops::file_identity(&out.join(FILES[0]))?.1);
                }
                Ok(())
            });
            assert!(reached, "the final digest control was never executed");
            assert!(error.is_err());
            let journal: Journal = decode(&out.join(JOURNAL)).unwrap();
            assert_eq!(journal.mode, Mode::PinnedInPlace);
            let archive = out.join(ARCHIVES).join(&journal.archive);
            let (source, backup) = operation_paths(&archive, 0, None).unwrap();
            assert_eq!(
                file_bytes(&source).unwrap(),
                files(2)[FILES[0]],
                "pinned candidate must remain available"
            );
            let failure: Failure = decode(&operation_records(&source).unwrap().1).unwrap();
            assert_eq!(failure.mode, Mode::PinnedInPlace);
            assert_eq!(
                native_file_ops::file_identity(&out.join(FILES[0]))
                    .unwrap()
                    .1,
                injected_identity.unwrap(),
                "pinned mode unexpectedly replaced the target object"
            );
            if replace_identity {
                assert!(failure.writes_started);
                assert_eq!(
                    file_bytes(&backup).unwrap(),
                    foreign,
                    "the same-byte foreign object's prior bytes were lost"
                );
            } else {
                assert!(!failure.writes_started);
                assert_eq!(
                    file_bytes(&out.join(FILES[0])).unwrap(),
                    foreign,
                    "a last-moment ordinary write was clobbered"
                );
                assert!(!backup.exists());
            }
            let interrupted = snapshot(&out);
            assert!(recover(&owned).is_err());
            assert_eq!(snapshot(&out), interrupted);
            assert!(out.join(JOURNAL).is_file());
        }
    }
    #[cfg(target_os = "linux")]
    #[test]
    fn home_output_after_final_digest_mutation_retains_actual_object_and_is_sticky() {
        for replace_identity in [false, true] {
            let f = Fixture::new();
            let out = f.initial();
            let owned = Owned::open(&out).unwrap();
            owned.lock().unwrap();
            let before = file_bytes(&out.join(FILES[0])).unwrap();
            let foreign = if replace_identity {
                before.clone()
            } else {
                b"third-party bytes written after the last digest".to_vec()
            };
            let mut injected_identity = None;
            let error = update_inner(&owned, &files(2), &Value::Null, &mut |phase| {
                if phase == "after-final-digest-0" {
                    if replace_identity {
                        fs::rename(
                            out.join(FILES[0]),
                            out.join("original-before-foreign-replacement"),
                        )?;
                        create(&out.join(FILES[0]), &foreign)?;
                    } else {
                        fs::write(out.join(FILES[0]), &foreign)?;
                    }
                    injected_identity =
                        Some(native_file_ops::file_identity(&out.join(FILES[0]))?.1);
                }
                Ok(())
            });
            assert!(
                error.is_err(),
                "intervening third-party object was silently accepted"
            );
            let journal: Journal = decode(&out.join(JOURNAL)).unwrap();
            let archive = out.join(ARCHIVES).join(&journal.archive);
            let (source, displaced) = operation_paths(&archive, 0, None).unwrap();
            assert_eq!(
                file_bytes(&displaced).unwrap(),
                foreign,
                "the actual displaced third-party bytes were lost"
            );
            assert_eq!(
                native_file_ops::file_identity(&displaced).unwrap().1,
                injected_identity.unwrap(),
                "a copy was retained instead of the actual third-party object"
            );
            assert!(operation_records(&source).unwrap().1.is_file());
            let interrupted = snapshot(&out);
            assert!(recover(&owned).is_err());
            assert_eq!(
                snapshot(&out),
                interrupted,
                "recovery changed a conflicting tree"
            );
            assert_eq!(file_bytes(&displaced).unwrap(), foreign);
            assert!(out.join(JOURNAL).is_file());
        }
    }
}
