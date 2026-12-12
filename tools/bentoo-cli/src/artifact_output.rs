// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Bounded, evidence-retaining local artifact output. This is neither a
//! publisher nor an automatic rollback/recovery transaction. In particular the
//! Windows existing-file mode is explicitly non-atomic; an interrupted write
//! can require manual recovery from the retained old/new/current evidence.
use crate::{
    deck_assets::sha256,
    home_web_serve::read_verified_file,
    native_file_ops::{self, FileIdentity, HeldDirectory, HeldFile},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    ffi::OsStr,
    fs::{self, File},
    io::{self, Write},
    path::{Path, PathBuf},
};

const MAX_ARTIFACT: usize = 16 * 1024 * 1024;
const MAX_BATCH: usize = 128 * 1024 * 1024;
const MAX_SCRIPTS: usize = 512;
const MAX_PROTECTED: usize = 4096;
const MAX_HISTORY_BYTES: u64 = 512 * 1024 * 1024;
const MAX_HISTORY_ENTRIES: usize = 4096;
const MAX_GENERATIONS: usize = 128;
const MAX_DEPTH: usize = 96;
const MAX_INTENT: usize = 1024 * 1024;

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message.to_string())
}
fn supported() -> io::Result<()> {
    if cfg!(any(windows, target_os = "linux")) {
        Ok(())
    } else {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "artifact output is reviewed only on Windows and Linux",
        ))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Mode {
    NewNoReplace,
    LinuxRetainingExchange,
    WindowsPinnedInPlace,
}
#[derive(Debug, Serialize)]
pub struct Report {
    pub mode: Mode,
    pub target: PathBuf,
    pub archive: PathBuf,
    pub before_sha256: Option<String>,
    pub after_sha256: String,
    pub retained_paths: Vec<PathBuf>,
    pub atomic: bool,
    pub automatic_recovery: bool,
}
#[derive(Debug, Default, Serialize)]
pub struct ContentAddressedReport {
    pub created: Vec<PathBuf>,
    pub retained_identical: Vec<PathBuf>,
}

fn leaf(path: &Path) -> io::Result<&OsStr> {
    path.file_name()
        .ok_or_else(|| invalid("artifact path has no filename"))
}
fn linked(meta: &fs::Metadata) -> bool {
    if meta.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return true;
        }
    }
    false
}
fn sync_directory(directory: &HeldDirectory) -> io::Result<()> {
    directory.check()?;
    #[cfg(target_os = "linux")]
    directory.handle().sync_all()?;
    // Windows does not offer the directory fsync contract used on Linux. Do
    // not claim power-loss durability or cross-file atomicity on either OS.
    Ok(())
}
fn create_file(
    directory: &HeldDirectory,
    name: &OsStr,
    bytes: &[u8],
    private: bool,
) -> io::Result<File> {
    directory.check()?;
    let mut file = create_new(directory, name, private)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    directory.check()?;
    sync_directory(directory)?;
    Ok(file)
}
fn create_directory(
    parent: &HeldDirectory,
    name: &OsStr,
    private: bool,
) -> io::Result<HeldDirectory> {
    parent.check()?;
    let path = parent.path().join(name);
    #[cfg(windows)]
    fs::create_dir(&path)?;
    #[cfg(target_os = "linux")]
    linux::mkdir(parent, name, private)?;
    #[cfg(not(any(windows, target_os = "linux")))]
    return Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "unsupported artifact directory creation",
    ));
    parent.check()?;
    let directory = native_file_ops::hold_directory(&path)?;
    // Pin the newly-created child itself BEFORE a path-based ACL command.
    // Its held Windows handle/ancestor chain denies rename/delete; if it was
    // replaced by a reparse object before the open, holding fails with no ACL
    // operation performed on that object or an external destination.
    #[cfg(windows)]
    if private {
        crate::guestbook::protect_private_dir(directory.path())?;
        directory.check()?;
    }
    sync_directory(&directory)?;
    sync_directory(parent)?;
    Ok(directory)
}
pub(crate) fn ensure_directory(path: &Path) -> io::Result<HeldDirectory> {
    // Find the closest existing direct ancestor, then create only one bounded
    // leaf at a time. A link or other error is never treated as absence.
    // Normalize the whole spelling before extracting absent components; a
    // Windows verbatim Normal component can hide multiple '/' segments.
    let normalized = normalize(&path.join(".artifact-directory-normalization-probe"))?;
    let mut current = normalized.parent().unwrap().to_path_buf();
    let mut missing = vec![];
    let mut held = loop {
        match native_file_ops::hold_directory(&current) {
            Ok(held) => break held,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                missing.push(leaf(&current)?.to_os_string());
                if missing.len() > MAX_DEPTH {
                    return Err(invalid("artifact directory depth exceeded"));
                }
                current = current
                    .parent()
                    .ok_or_else(|| invalid("missing artifact root"))?
                    .to_path_buf();
            }
            Err(e) => return Err(e),
        }
    };
    for name in missing.into_iter().rev() {
        match create_directory(&held, &name, false) {
            Ok(next) => held = next,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                held = native_file_ops::hold_directory(&held.path().join(name))?;
            }
            Err(e) => return Err(e),
        }
    }
    Ok(held)
}
fn normalize(path: &Path) -> io::Result<PathBuf> {
    native_file_ops::normalized_file_path(path)
}
fn bounded(bytes: &[u8]) -> io::Result<()> {
    if bytes.len() > MAX_ARTIFACT {
        return Err(invalid("artifact exceeds the 16 MiB limit"));
    }
    Ok(())
}
fn read(path: &Path) -> io::Result<Vec<u8>> {
    read_verified_file(path, MAX_ARTIFACT as u64)?
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "artifact disappeared"))
}
struct Protected {
    path: PathBuf,
    held: HeldFile,
    id: FileIdentity,
}
fn protected_inputs(paths: &[PathBuf]) -> io::Result<Vec<Protected>> {
    if paths.len() > MAX_PROTECTED {
        return Err(invalid("too many protected artifact inputs"));
    }
    paths
        .iter()
        .map(|path| {
            let path = normalize(path)?;
            // Metadata only: never load a protected signing key into this writer.
            let (held, id) = native_file_ops::file_identity(&path)?;
            Ok(Protected { path, held, id })
        })
        .collect()
}
fn probe(path: &Path) -> io::Result<Option<(HeldFile, FileIdentity)>> {
    match native_file_ops::file_identity(path) {
        Ok(value) => Ok(Some(value)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}
fn guard_protected(
    target: &Path,
    target_id: Option<&FileIdentity>,
    protected: &[Protected],
) -> io::Result<()> {
    for input in protected {
        input.held.check()?;
        if target == input.path || target_id.is_some_and(|id| id == &input.id) {
            return Err(invalid(
                "artifact target is a protected input path or file object",
            ));
        }
    }
    Ok(())
}
fn token() -> io::Result<String> {
    use p256::elliptic_curve::rand_core::{OsRng, RngCore};
    let mut bytes = [0; 16];
    OsRng
        .try_fill_bytes(&mut bytes)
        .map_err(|_| invalid("artifact archive randomness unavailable"))?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Owner {
    schema: String,
    lock_identity: FileIdentity,
}
fn owned_lock(history: &HeldDirectory) -> io::Result<native_file_ops::PinnedLock> {
    let lock_path = history.path().join(".artifact-output.lock");
    let owner_path = history.path().join("owner.json");
    match create_file(history, OsStr::new(".artifact-output.lock"), b"", true) {
        Ok(_) => {}
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
        Err(e) => return Err(e),
    }
    let (_file, lock_id) = native_file_ops::file_identity(&lock_path)?;
    let lock = native_file_ops::open_pinned_lock(&lock_path, &lock_id)?;
    match read_verified_file(&owner_path, 4096)? {
        Some(bytes) => {
            let owner: Owner = serde_json::from_slice(&bytes)?;
            if owner.schema != "bentoo/artifact-output-owner/1" || owner.lock_identity != lock_id {
                return Err(invalid(
                    "artifact output lock differs from persisted owner identity",
                ));
            }
        }
        None => {
            // Never claim an arbitrary preexisting directory as our cache.
            for entry in fs::read_dir(history.path())? {
                if entry?.file_name() != OsStr::new(".artifact-output.lock") {
                    return Err(invalid("unowned artifact archive directory is not empty"));
                }
            }
            let owner = Owner {
                schema: "bentoo/artifact-output-owner/1".into(),
                lock_identity: lock_id,
            };
            create_file(
                history,
                OsStr::new("owner.json"),
                &serde_json::to_vec(&owner)?,
                true,
            )?;
        }
    }
    lock.check()?;
    Ok(lock)
}
fn history_budget(parent: &HeldDirectory, additional: u64) -> io::Result<()> {
    let mut entries = 0usize;
    let mut bytes = additional;
    let mut generations = 0usize;
    let mut pending = vec![(parent.path().to_path_buf(), 0usize)];
    while let Some((path, depth)) = pending.pop() {
        let held = native_file_ops::hold_directory(&path)?;
        for entry in fs::read_dir(&path)? {
            let entry = entry?;
            entries += 1;
            if entries > MAX_HISTORY_ENTRIES {
                return Err(invalid("artifact archive entry budget exceeded"));
            }
            let name = entry.file_name();
            let name = name
                .to_str()
                .ok_or_else(|| invalid("non-UTF8 artifact archive name"))?;
            let meta = fs::symlink_metadata(entry.path())?;
            if linked(&meta) {
                return Err(invalid("artifact archive contains a link or reparse point"));
            }
            if meta.is_dir() {
                if depth != 0
                    || !name.strip_prefix("artifact-").is_some_and(|s| {
                        s.len() == 32
                            && s.bytes()
                                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
                    })
                {
                    return Err(invalid("artifact archive contains an unknown directory"));
                }
                generations += 1;
                pending.push((entry.path(), depth + 1));
            } else if meta.is_file() {
                let allowed = if depth == 0 {
                    matches!(name, "owner.json" | ".artifact-output.lock")
                } else {
                    matches!(
                        name,
                        "candidate"
                            | "new-reference"
                            | "old-reference"
                            | "intent.json"
                            | "displaced"
                    )
                };
                if !allowed {
                    return Err(invalid(
                        "artifact archive contains an unknown file; retained unchanged",
                    ));
                }
                bytes = bytes
                    .checked_add(meta.len())
                    .ok_or_else(|| invalid("artifact archive size overflow"))?;
            } else {
                return Err(invalid("artifact archive contains a nonregular object"));
            }
            if bytes > MAX_HISTORY_BYTES || generations >= MAX_GENERATIONS {
                return Err(invalid(
                    "artifact archive exceeds 512 MiB or 128 generations",
                ));
            }
        }
        held.check()?;
    }
    if entries + 6 > MAX_HISTORY_ENTRIES {
        return Err(invalid(
            "artifact archive has no entry budget for another generation",
        ));
    }
    parent.check()
}
fn outside_history(output: &HeldDirectory, history: &HeldDirectory) -> io::Result<()> {
    let history_id = crate::deck_assets::handle_identity(history.handle())?;
    let mut path = Some(output.path());
    while let Some(parent) = path {
        let held = native_file_ops::hold_directory(parent)?;
        if crate::deck_assets::handle_identity(held.handle())? == history_id {
            return Err(invalid(
                "artifact target must be outside its retained archive tree",
            ));
        }
        path = parent.parent();
    }
    Ok(())
}
fn retain_error(error: io::Error, archive: &Path, paths: &[PathBuf]) -> io::Error {
    io::Error::new(error.kind(), format!("{error}; artifact evidence retained in {} (source/target/displaced: {}); no automatic rollback", archive.display(), paths.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join(", ")))
}

/// The caller must exclude only an explicitly authorized same-file public prior
/// envelope from `protected`; keys and all other protected inputs must remain.
/// `None` authorizes only a missing target. `Some` must match the current raw
/// bytes exactly. The callback runs once, after permanent refs/intent exist and
/// before target mutation, so a prior input may deliberately equal the output.
pub fn write_artifact(
    root: &Path,
    target: &Path,
    bytes: &[u8],
    expected_prior: Option<&[u8]>,
    protected: &[PathBuf],
    backup_dir: Option<&Path>,
    before_commit: &mut dyn FnMut() -> io::Result<()>,
) -> io::Result<Report> {
    write_artifact_inner(
        ArtifactRequest {
            root,
            target,
            bytes,
            expected_prior,
            protected,
            backup_dir,
        },
        before_commit,
        false,
    )
}

/// Strict single-link output for callers protecting administrative or other
/// unenumerated files. Existing hard-link aliases are refused before reading
/// prior bytes, after the callback, and at the native Windows locked handle.
/// The default writer deliberately keeps its prior alias behavior unchanged.
pub fn write_artifact_unaliased(
    root: &Path,
    target: &Path,
    bytes: &[u8],
    expected_prior: Option<&[u8]>,
    protected: &[PathBuf],
    backup_dir: Option<&Path>,
    before_commit: &mut dyn FnMut() -> io::Result<()>,
) -> io::Result<Report> {
    write_artifact_inner(
        ArtifactRequest {
            root,
            target,
            bytes,
            expected_prior,
            protected,
            backup_dir,
        },
        before_commit,
        true,
    )
}
struct ArtifactRequest<'a> {
    root: &'a Path,
    target: &'a Path,
    bytes: &'a [u8],
    expected_prior: Option<&'a [u8]>,
    protected: &'a [PathBuf],
    backup_dir: Option<&'a Path>,
}
fn single_link_target(path: &Path) -> io::Result<()> {
    if native_file_ops::file_link_count(path)? != 1 {
        return Err(invalid(
            "strict artifact target must have exactly one hard link",
        ));
    }
    Ok(())
}
fn write_artifact_inner(
    request: ArtifactRequest<'_>,
    before_commit: &mut dyn FnMut() -> io::Result<()>,
    unaliased: bool,
) -> io::Result<Report> {
    let ArtifactRequest {
        root,
        target,
        bytes,
        expected_prior,
        protected,
        backup_dir,
    } = request;
    supported()?;
    bounded(bytes)?;
    if let Some(old) = expected_prior {
        bounded(old)?;
    }
    let target = normalize(target)?;
    let root = native_file_ops::hold_directory(root)?;
    let protected = protected_inputs(protected)?;
    let output = ensure_directory(
        target
            .parent()
            .ok_or_else(|| invalid("artifact output has no parent"))?,
    )?;
    let prior = probe(&target)?;
    guard_protected(&target, prior.as_ref().map(|(_, id)| id), &protected)?;
    if unaliased && prior.is_some() {
        single_link_target(&target)?;
    }
    match (expected_prior, &prior) {
        (None, None) => {}
        (Some(expected), Some((held, _))) if read(&target)? == expected => held.check()?,
        _ => {
            return Err(invalid(
                "artifact target does not match the explicitly authorized prior state",
            ))
        }
    }
    let history_path = match backup_dir {
        Some(path) => normalize(&path.join(".artifact-root-probe"))?
            .parent()
            .unwrap()
            .to_path_buf(),
        None => root.path().join("tools/bentoo-cli/.cache/artifact-output"),
    };
    let history = ensure_directory(&history_path)?;
    outside_history(&output, &history)?;
    // Fresh output must obey the same retained-evidence volume contract as
    // repeat output; otherwise its first write succeeds but a later update
    // cannot retain the actual displaced object. Explicit --backup-dir can
    // select a local archive on the output volume.
    native_file_ops::check_same_volume(output.handle(), history.handle())?;
    let lock = owned_lock(&history)?;
    let additional =
        (bytes.len() * 2 + expected_prior.map_or(0, <[u8]>::len) * 2 + MAX_INTENT) as u64;
    history_budget(&history, additional)?;
    let archive = create_directory(
        &history,
        OsStr::new(&format!("artifact-{}", token()?)),
        true,
    )?;
    let archive_path = archive.path().to_path_buf();
    let source = archive_path.join("candidate");
    let displaced = archive_path.join("displaced");
    let paths = vec![source.clone(), target.clone(), displaced.clone()];
    let result = (|| {
        lock.check()?;
        // On Linux the candidate becomes the public output inode at exchange;
        // give it normal output mode inside the still-private archive.
        create_file(&archive, OsStr::new("candidate"), bytes, false)?;
        create_file(&archive, OsStr::new("new-reference"), bytes, true)?;
        if let Some(old) = expected_prior {
            create_file(&archive, OsStr::new("old-reference"), old, true)?;
        }
        let mode = if expected_prior.is_none() {
            Mode::NewNoReplace
        } else if cfg!(windows) {
            Mode::WindowsPinnedInPlace
        } else {
            Mode::LinuxRetainingExchange
        };
        let before_sha256 = expected_prior.map(sha256);
        let after_sha256 = sha256(bytes);
        let mut intent_value = serde_json::json!({
            "schema":"bentoo/artifact-output/1", "mode":mode, "target":target,
            "source":source,"displaced":displaced,"beforeSha256":before_sha256,
            "afterSha256":after_sha256,"previousIdentity":prior.as_ref().map(|(_,id)|id),
            "automaticRecovery":false,"powerLossCertified":false
        });
        if unaliased {
            intent_value["targetLinkPolicy"] = serde_json::json!("single-link");
        }
        let intent = serde_json::to_vec_pretty(&intent_value)?;
        if intent.len() > MAX_INTENT {
            return Err(invalid("artifact intent exceeds its 1 MiB bound"));
        }
        create_file(&archive, OsStr::new("intent.json"), &intent, true)?;
        sync_directory(&archive)?;
        sync_directory(&history)?;
        before_commit()?;
        lock.check()?;
        root.check()?;
        output.check()?;
        archive.check()?;
        if read(&source)? != bytes
            || read(&archive_path.join("new-reference"))? != bytes
            || read(&archive_path.join("intent.json"))? != intent
        {
            return Err(invalid("artifact archive reference changed before commit"));
        }
        if let Some(old) = expected_prior {
            if read(&archive_path.join("old-reference"))? != old {
                return Err(invalid(
                    "artifact archived prior reference changed before commit",
                ));
            }
        }
        let current = probe(&target)?;
        guard_protected(&target, current.as_ref().map(|(_, id)| id), &protected)?;
        if unaliased && current.is_some() {
            single_link_target(&target)?;
        }
        match (&prior, &current, expected_prior) {
            (None, None, None) => {}
            (Some((held, old_id)), Some((_, now_id)), Some(old))
                if old_id == now_id && read(&target)? == old =>
            {
                held.check()?
            }
            _ => {
                return Err(invalid(
                    "artifact prior changed before commit; retained evidence requires review",
                ))
            }
        }
        match mode {
            Mode::NewNoReplace => {
                create_file(&output, leaf(&target)?, bytes, false)?;
            }
            Mode::WindowsPinnedInPlace => {
                let replace = if unaliased {
                    native_file_ops::pinned_in_place_unaliased
                } else {
                    native_file_ops::pinned_in_place
                };
                let replaced = replace(
                    &source,
                    &target,
                    &displaced,
                    before_sha256.as_ref().unwrap(),
                    &after_sha256,
                )
                .map_err(|e| io::Error::new(e.error.kind(), e.to_string()))?;
                if Some(&replaced.target_identity) != prior.as_ref().map(|(_, id)| id)
                    || read(&displaced)? != expected_prior.unwrap()
                {
                    return Err(invalid(
                        "in-place old object or retained backup differs; manual review required",
                    ));
                }
            }
            Mode::LinuxRetainingExchange => {
                let replaced =
                    native_file_ops::atomic_replace_retaining(&source, &target, &displaced)
                        .map_err(|e| io::Error::new(e.error.kind(), e.to_string()))?;
                if Some(&replaced.previous_identity) != prior.as_ref().map(|(_, id)| id)
                    || read(&displaced)? != expected_prior.unwrap()
                {
                    return Err(invalid("actual displaced object differs from authorized prior; all evidence retained"));
                }
                if unaliased && native_file_ops::file_link_count(&displaced)? != 1 {
                    return Err(invalid(
                        "actual displaced strict target has a hard-link alias; evidence retained",
                    ));
                }
            }
        }
        if unaliased {
            single_link_target(&target)?;
        }
        if read(&target)? != bytes {
            return Err(invalid(
                "artifact output verification failed; retain all evidence",
            ));
        }
        lock.check()?;
        output.check()?;
        archive.check()?;
        let mut retained_paths = vec![
            archive_path.join("new-reference"),
            archive_path.join("intent.json"),
        ];
        if expected_prior.is_some() {
            retained_paths.extend([archive_path.join("old-reference"), displaced.clone()]);
        }
        if mode != Mode::LinuxRetainingExchange {
            retained_paths.push(source.clone());
        }
        Ok(Report {
            mode,
            target: target.clone(),
            archive: archive_path.clone(),
            before_sha256,
            after_sha256,
            retained_paths,
            atomic: mode == Mode::LinuxRetainingExchange,
            automatic_recovery: false,
        })
    })();
    result.map_err(|e| retain_error(e, &archive_path, &paths))
}

/// Content-addressed public script sidecars are never overwritten. Existing
/// files must contain exactly the supplied UTF-8 bytes and match their name.
pub fn write_content_addressed(
    dir: &Path,
    scripts: &BTreeMap<String, String>,
) -> io::Result<ContentAddressedReport> {
    supported()?;
    if scripts.len() > MAX_SCRIPTS {
        return Err(invalid("too many content-addressed scripts"));
    }
    let mut total = 0usize;
    for (sha, script) in scripts {
        bounded(script.as_bytes())?;
        total = total
            .checked_add(script.len())
            .ok_or_else(|| invalid("script byte budget overflow"))?;
        if total > MAX_BATCH
            || sha.len() != 64
            || !sha
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            || sha256(script) != *sha
        {
            return Err(invalid(
                "invalid content-addressed SHA-256 or 128 MiB batch budget",
            ));
        }
    }
    let path = normalize(&dir.join(".artifact-directory-probe"))?
        .parent()
        .unwrap()
        .to_path_buf();
    let directory = ensure_directory(&path)?;
    let mut report = ContentAddressedReport::default();
    for (sha, script) in scripts {
        let path = directory.path().join(format!("{sha}.js"));
        match create_file(&directory, leaf(&path)?, script.as_bytes(), false) {
            Ok(_) => report.created.push(path),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                let (held, id) = native_file_ops::file_identity(&path)?;
                if read(&path)? != script.as_bytes() {
                    return Err(invalid(
                        "existing content-addressed script has different bytes; retained unchanged",
                    ));
                }
                held.check()?;
                if native_file_ops::file_identity(&path)?.1 != id {
                    return Err(invalid("content-addressed script identity changed"));
                }
                report.retained_identical.push(path);
            }
            Err(e) => return Err(e),
        }
    }
    directory.check()?;
    Ok(report)
}

#[cfg(windows)]
fn create_new(directory: &HeldDirectory, name: &OsStr, _private: bool) -> io::Result<File> {
    use std::{fs::OpenOptions, os::windows::fs::OpenOptionsExt};
    OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .share_mode(1)
        .custom_flags(0x00200000)
        .open(directory.path().join(name))
}
#[cfg(target_os = "linux")]
fn create_new(directory: &HeldDirectory, name: &OsStr, private: bool) -> io::Result<File> {
    linux::create(directory, name, private)
}
#[cfg(not(any(windows, target_os = "linux")))]
fn create_new(_directory: &HeldDirectory, _name: &OsStr, _private: bool) -> io::Result<File> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "unsupported artifact file creation",
    ))
}

#[cfg(target_os = "linux")]
mod linux {
    use super::*;
    use std::{
        ffi::{c_char, c_int, c_uint, CString},
        os::{
            fd::{AsRawFd, FromRawFd},
            unix::ffi::OsStrExt,
        },
    };
    unsafe extern "C" {
        fn openat(dirfd: c_int, name: *const c_char, flags: c_int, ...) -> c_int;
        fn mkdirat(dirfd: c_int, name: *const c_char, mode: c_uint) -> c_int;
    }
    fn name(name: &OsStr) -> io::Result<CString> {
        if Path::new(name).components().count() != 1
            || !matches!(
                Path::new(name).components().next(),
                Some(std::path::Component::Normal(_))
            )
        {
            return Err(invalid("artifact creation requires one normal filename"));
        }
        CString::new(name.as_bytes()).map_err(invalid)
    }
    pub(super) fn create(
        directory: &HeldDirectory,
        leaf: &OsStr,
        private: bool,
    ) -> io::Result<File> {
        let name = name(leaf)?;
        // https://man7.org/linux/man-pages/man2/open.2.html
        // O_RDWR|CREAT|EXCL|NOFOLLOW|CLOEXEC|NONBLOCK. Descriptor-relative
        // creation stays in the held directory even if its path is renamed.
        let flags = 2 | 0o100 | 0o200 | 0o400000 | 0o2000000 | 0o4000;
        // SAFETY: live directory fd and NUL-terminated single relative leaf;
        // O_CREAT requires the supplied mode_t, result becomes owned once.
        let fd = unsafe {
            openat(
                directory.handle().as_raw_fd(),
                name.as_ptr(),
                flags,
                if private { 0o600u32 } else { 0o666u32 },
            )
        };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: successful openat returned a fresh owned descriptor.
        Ok(unsafe { File::from_raw_fd(fd) })
    }
    pub(super) fn mkdir(directory: &HeldDirectory, leaf: &OsStr, private: bool) -> io::Result<()> {
        let name = name(leaf)?;
        // https://man7.org/linux/man-pages/man2/mkdir.2.html
        // SAFETY: live dirfd, relative normal leaf; never follows a final link.
        if unsafe {
            mkdirat(
                directory.handle().as_raw_fd(),
                name.as_ptr(),
                if private { 0o700 } else { 0o777 },
            )
        } != 0
        {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "artifact_output/tests.rs"]
mod tests;
