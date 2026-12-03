// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Local owned output trees. Rebuilds journal ten individually atomic file
//! replacements; they are deliberately not advertised as one atomic site swap.
//! Prior generations remain in bounded private archives, outside both sites.
use super::inputs::{direct, hash, invalid, read};
use crate::deck_assets::{directory_identity, owned_stage, DirectoryIdentity};
use p256::elliptic_curve::rand_core::{OsRng, RngCore};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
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

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Owner {
    format: String,
    nonce: String,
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
    owner: String,
    archive: String,
    old: String,
    new: String,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Archive {
    format: String,
    owner: String,
    old: String,
    new: String,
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
}
impl Owned {
    fn open(path: &Path) -> io::Result<Self> {
        let root = Held::new(path)?;
        let owner: Owner = decode(&path.join(OWNER))?;
        if owner.format != "bentoo/home-native-owned/1" || !valid_nonce(&owner.nonce) {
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
        };
        s.check()?;
        Ok(s)
    }
    fn check(&self) -> io::Result<()> {
        for d in [&self.root, &self.library, &self.frame, &self.archives] {
            d.check()?;
        }
        let owner: Owner = decode(&self.root.path.join(OWNER))?;
        if owner.format != "bentoo/home-native-owned/1"
            || owner.nonce != self.nonce
            || read(&self.archives.path.join(ARCHIVE_OWNER), 256)? != self.nonce.as_bytes()
        {
            return Err(invalid("home output ownership changed"));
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
    fn lock(&self) -> io::Result<File> {
        self.check()?;
        let p = self.root.path.join(LOCK);
        direct(&p)?;
        if fs::symlink_metadata(&p)?.len() != 0 || !fs::symlink_metadata(&p)?.is_file() {
            return Err(invalid("invalid home rebuild lock"));
        }
        let lock = OpenOptions::new().read(true).write(true).open(p)?;
        lock.try_lock()
            .map_err(|_| invalid("another native home rebuild holds the workspace lock"))?;
        self.check()?;
        Ok(lock)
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
        if bundle.format != "bentoo/home-native-archive/1"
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
fn replace(
    owned: &Owned,
    name: &str,
    bytes: &[u8],
    new_hash: &str,
    allowed: &[&str],
) -> io::Result<()> {
    if hash(bytes) != new_hash {
        return Err(invalid(
            "home replacement source no longer matches its journal",
        ));
    }
    owned.check()?;
    let target = owned.root.path.join(name);
    let expected = digest(&target)?;
    if !allowed.contains(&expected.as_str()) {
        return Err(invalid(format!(
            "home rebuild refuses third-party modified file: {name}"
        )));
    }
    let temporary = target
        .parent()
        .unwrap()
        .join(format!(".bentoo-home-replace-{}", token()?));
    create(&temporary, bytes)?;
    owned.check()?;
    if digest(&target)? != expected {
        return Err(invalid("home output changed before its atomic replacement"));
    }
    // std::fs::rename uses the OS's same-filesystem atomic file replacement;
    // no directory is replaced, recursively removed or moved across volumes.
    fs::rename(&temporary, &target)?;
    sync_directory(target.parent().unwrap())?;
    owned.check()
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
fn recover(owned: &Owned) -> io::Result<()> {
    owned.check()?;
    let jp = owned.root.path.join(JOURNAL);
    let raw = match read(&jp, 16 * 1024 * 1024) {
        Ok(b) => b,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    let j: Journal = serde_json::from_slice(&raw).map_err(invalid)?;
    if j.format != "bentoo/home-native-journal/1"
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
    if a.format != "bentoo/home-native-archive/1"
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
        for name in FILES {
            archive.check()?;
            replace(
                owned,
                name,
                &file_bytes(&path.join("old").join(name))?,
                &old.files[name].sha256,
                &[&old.files[name].sha256, &new.files[name].sha256],
            )?;
        }
        replace(
            owned,
            MANIFEST,
            &read(&path.join("old").join(MANIFEST), 16 * 1024 * 1024)?,
            &j.old,
            &[&j.old, &j.new],
        )?;
    }
    archive.check()?;
    owned.check()?;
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
    let required = old.files.values().map(|v| v.bytes).sum::<u64>()
        + files.values().map(|v| v.len() as u64).sum::<u64>()
        + old_bytes.len() as u64
        + new_bytes.len() as u64
        + 4096;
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
    let archive_name = format!("generation-{}-{}", old.generation, token()?);
    let j = Journal {
        format: "bentoo/home-native-journal/1".into(),
        owner: owned.nonce.clone(),
        archive: archive_name.clone(),
        old: hash(&old_bytes),
        new: hash(&new_bytes),
    };
    create(
        &stage.path.join(BUNDLE),
        &encode(&Archive {
            format: "bentoo/home-native-archive/1".into(),
            owner: j.owner.clone(),
            old: j.old.clone(),
            new: j.new.clone(),
        })?,
    )?;
    archive_manifest(&stage.path, "old", &owned.nonce, &j.old)?;
    archive_manifest(&stage.path, "new", &owned.nonce, &j.new)?;
    stage.owned()?;
    owned.check()?;
    if owned.manifest()? != old || digest(&owned.root.path.join(MANIFEST))? != j.old {
        return Err(invalid("home manifest changed before the rebuild journal"));
    }
    stage.publish(&owned.archives.path.join(&archive_name))?;
    sync_directory(&owned.archives.path)?;
    checkpoint("archive-published")?;
    create(&owned.root.path.join(JOURNAL), &encode(&j)?)?;
    sync_directory(&owned.root.path)?;
    checkpoint("journal-created")?;
    for (index, name) in FILES.iter().enumerate() {
        checkpoint(&format!("before-file-{index}"))?;
        replace(
            owned,
            name,
            &files[*name],
            &new.files[*name].sha256,
            &[&old.files[*name].sha256],
        )?;
        checkpoint(&format!("after-file-{index}"))?;
    }
    checkpoint("before-manifest")?;
    replace(owned, MANIFEST, &new_bytes, &j.new, &[&j.old])?;
    checkpoint("after-manifest")?;
    owned.manifest()?;
    let raw = read(&owned.root.path.join(JOURNAL), 16 * 1024 * 1024)?;
    if raw != encode(&j)? {
        return Err(invalid("home output journal changed during rebuild"));
    }
    fs::remove_file(owned.root.path.join(JOURNAL))?;
    sync_directory(&owned.root.path)
}

/// Build only under this checkout's owned cache. A repeated explicit --out
/// keeps unrelated files and creates a bounded immutable prior-generation
/// archive. Unowned legacy output directories are deliberately not adopted.
pub fn publish(
    root: &Path,
    requested: Option<&Path>,
    workspace: Option<&str>,
    files: &BTreeMap<String, Vec<u8>>,
    receipts: &Value,
) -> io::Result<PathBuf> {
    files_valid(files)?;
    let (parent, target) = destination(root, requested, workspace, true)?;
    let cache_guard = Held::new(&parent)?;
    match fs::symlink_metadata(&target) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            let stage = owned_stage(&parent)?;
            let nonce = token()?;
            fill(&stage.path, files)?;
            create(
                &stage.path.join(OWNER),
                &encode(&Owner {
                    format: "bentoo/home-native-owned/1".into(),
                    nonce: nonce.clone(),
                })?,
            )?;
            create(
                &stage.path.join(MANIFEST),
                &encode(&make_manifest(&nonce, 1, files, receipts)?)?,
            )?;
            create(&stage.path.join(LOCK), &[])?;
            crate::guestbook::private_dir(&stage.path.join(ARCHIVES))?;
            create(
                &stage.path.join(ARCHIVES).join(ARCHIVE_OWNER),
                nonce.as_bytes(),
            )?;
            stage.owned()?;
            sync_directory(&stage.path)?;
            cache_guard.check()?;
            stage.publish(&target)?;
            sync_directory(&parent)?;
            cache_guard.check()?;
            Ok(target)
        }
        Err(e) => Err(e),
        Ok(_) => {
            if requested.is_none() {
                return Err(invalid(
                    "home workspace already exists; repeat rebuilds require explicit --out",
                ));
            }
            let owned = Owned::open(&target)?;
            let _lock = owned.lock()?;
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
            Ok(target)
        }
    }
}

#[cfg(test)]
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
            publish(
                self.root(),
                None,
                Some("fixture"),
                &files(1),
                &json!({"test":1}),
            )
            .unwrap()
        }
    }
    fn files(n: u8) -> BTreeMap<String, Vec<u8>> {
        FILES
            .iter()
            .map(|p| (p.to_string(), format!("{p}: {n}\n").into_bytes()))
            .collect()
    }
    fn snapshot(path: &Path) -> BTreeMap<String, String> {
        FILES
            .iter()
            .chain([MANIFEST, OWNER, LOCK].iter())
            .map(|p| (p.to_string(), digest(&path.join(p)).unwrap()))
            .collect()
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
        assert_eq!(
            publish(f.root(), Some(&out), None, &files(2), &json!({"test":2})).unwrap(),
            out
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
            let _lock = owned.lock().unwrap();
            let error = update_inner(&owned, &files(2), &json!({"next":true}), &mut |p| {
                if p == point {
                    Err(invalid("injected crash"))
                } else {
                    Ok(())
                }
            });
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
        let _lock = owned.lock().unwrap();
        assert!(update_inner(
            &owned,
            &files(2),
            &Value::Null,
            &mut |p| if p == "after-file-0" {
                Err(invalid("crash"))
            } else {
                Ok(())
            }
        )
        .is_err());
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
        let _lock = owned.lock().unwrap();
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
        let _lock = owned.lock().unwrap();
        let before = snapshot(&out);
        let old = owned.manifest().unwrap();
        assert!(replace(
            &owned,
            FILES[0],
            b"different source",
            &old.files[FILES[0]].sha256,
            &[&old.files[FILES[0]].sha256]
        )
        .is_err());
        assert_eq!(snapshot(&out), before);
        assert!(update_inner(
            &owned,
            &files(2),
            &Value::Null,
            &mut |p| if p == "after-file-0" {
                Err(invalid("crash"))
            } else {
                Ok(())
            }
        )
        .is_err());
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
        publish(f.root(), Some(&out), None, &files(2), &Value::Null).unwrap();
        assert_eq!(
            file_bytes(&orphan.join("sentinel")).unwrap(),
            b"prior process stage retained"
        );
        assert_eq!(Owned::open(&out).unwrap().manifest().unwrap().generation, 2);
    }
}
