// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! File primitives for an already-owned, bounded private workspace.
//!
//! These functions never delete a file and never invent a fourth pathname.
//! Before replacing anything, callers must durably journal all three supplied
//! paths. On ANY error they must retain source, target and displaced: an OS
//! replacement can fail after moving an object. These are file operations, not
//! a multi-file transaction or a portable power-loss durability guarantee.
use crate::deck_assets::{checked_direct_path, handle_identity, DirectoryIdentity};
use serde::{Deserialize, Serialize};
#[cfg(windows)]
use std::fs::OpenOptions;
use std::{
    error::Error,
    fmt,
    fs::{self, File},
    io,
    path::{Component, Path, PathBuf},
};

const MAX_FILE: u64 = 128 * 1024 * 1024;
const MAX_DEPTH: usize = 96;

fn invalid(message: impl fmt::Display) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message.to_string())
}
fn unsupported() -> io::Error {
    io::Error::new(
        io::ErrorKind::Unsupported,
        "retaining native file operations have only been reviewed on Windows and Linux",
    )
}
/// Check BEFORE creating a rebuild archive or journal. Windows identity/locks
/// are supported, but retaining replacement is deliberately not admitted:
/// actual ReplaceFileW controls followed a raced source symlink and overwrote
/// a raced backup. Another metadata check cannot close either race.
/// https://learn.microsoft.com/windows/win32/api/winbase/nf-winbase-replacefilew
pub fn check_retaining_replace_supported() -> io::Result<()> {
    if cfg!(target_os = "linux") {
        Ok(())
    } else {
        Err(io::Error::new(io::ErrorKind::Unsupported, "retaining replacement is unavailable on this platform; no safe backup/no-follow primitive is admitted"))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InPlacePhase {
    Preflight,
    Backup,
    Write,
    Verify,
}
#[derive(Debug)]
pub struct InPlaceReplacement {
    pub source_identity: FileIdentity,
    /// The target keeps its original identity: this operation is NOT atomic.
    pub target_identity: FileIdentity,
    /// This is a newly created, verified copy of the prior bytes, not the old
    /// target object moved to a new name as in retaining replacement.
    pub backup_identity: FileIdentity,
}
#[derive(Debug)]
pub struct InPlaceError {
    pub error: io::Error,
    pub phase: InPlacePhase,
    /// Once true, interruption can leave neither the complete old nor complete
    /// new target. Retain all evidence; never assume an automatic rollback.
    pub writes_started: bool,
    pub preserved_paths: Vec<PathBuf>,
}
impl fmt::Display for InPlaceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "pinned non-atomic in-place update {:?}: {} (writes_started={}; retain source, target and backup)", self.phase, self.error, self.writes_started)
    }
}
impl Error for InPlaceError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        Some(&self.error)
    }
}
fn in_place_failure(
    error: io::Error,
    phase: InPlacePhase,
    writes_started: bool,
    paths: &[&Path; 3],
) -> InPlaceError {
    InPlaceError {
        error,
        phase,
        writes_started,
        preserved_paths: paths.iter().map(|p| p.to_path_buf()).collect(),
    }
}

/// Windows-only, explicitly NON-ATOMIC update of one pinned regular file.
///
/// Source is retained. The target and source handles deny ordinary file-write,
/// delete and rename opens; all ancestors remain held against rename. Both
/// expected SHA-256 values are checked through those SAME handles, and a
/// CREATE_NEW backup is fully written/synced before the first target write.
/// A failure after writes_started requires evidence-preserving manual recovery.
///
/// This provides no power-loss certification or multi-file atomicity. Windows
/// byte locks do not exclude an already-existing writable memory-mapped view;
/// callers must not claim isolation from such non-cooperative mapped writers.
/// https://learn.microsoft.com/windows/win32/api/fileapi/nf-fileapi-lockfileex
pub fn pinned_in_place(
    source: &Path,
    target: &Path,
    displaced: &Path,
    expected_old_sha: &str,
    expected_new_sha: &str,
) -> Result<InPlaceReplacement, InPlaceError> {
    #[cfg(windows)]
    {
        in_place_inner(
            source,
            target,
            displaced,
            expected_old_sha,
            expected_new_sha,
            &mut |_| Ok(()),
        )
    }
    #[cfg(not(windows))]
    {
        let _ = (expected_old_sha, expected_new_sha);
        Err(in_place_failure(
            io::Error::new(
                io::ErrorKind::Unsupported,
                "pinned non-atomic in-place updates are reviewed only on Windows",
            ),
            InPlacePhase::Preflight,
            false,
            &[source, target, displaced],
        ))
    }
}

/// Explicit strict variant: reject a target with any other hard-link name.
/// The final checks use the SAME locked, deny-write/delete target handle that
/// supplies the backup bytes and receives the write. The default API keeps its
/// existing same-file/hard-link behavior.
pub fn pinned_in_place_unaliased(
    source: &Path,
    target: &Path,
    displaced: &Path,
    expected_old_sha: &str,
    expected_new_sha: &str,
) -> Result<InPlaceReplacement, InPlaceError> {
    #[cfg(windows)]
    {
        in_place_inner_mode(
            source,
            target,
            displaced,
            expected_old_sha,
            expected_new_sha,
            true,
            &mut |_| Ok(()),
        )
    }
    #[cfg(not(windows))]
    {
        let _ = (expected_old_sha, expected_new_sha);
        Err(in_place_failure(
            io::Error::new(
                io::ErrorKind::Unsupported,
                "pinned single-link in-place updates are reviewed only on Windows",
            ),
            InPlacePhase::Preflight,
            false,
            &[source, target, displaced],
        ))
    }
}

#[cfg(windows)]
fn in_place_inner(
    source: &Path,
    target: &Path,
    displaced: &Path,
    expected_old_sha: &str,
    expected_new_sha: &str,
    checkpoint: &mut dyn FnMut(&str) -> io::Result<()>,
) -> Result<InPlaceReplacement, InPlaceError> {
    in_place_inner_mode(
        source,
        target,
        displaced,
        expected_old_sha,
        expected_new_sha,
        false,
        checkpoint,
    )
}

#[cfg(windows)]
fn in_place_inner_mode(
    source: &Path,
    target: &Path,
    displaced: &Path,
    expected_old_sha: &str,
    expected_new_sha: &str,
    unaliased: bool,
    checkpoint: &mut dyn FnMut(&str) -> io::Result<()>,
) -> Result<InPlaceReplacement, InPlaceError> {
    use std::io::{Read, Seek, SeekFrom, Write};
    use std::os::windows::fs::OpenOptionsExt;
    let paths = [source, target, displaced];
    let map = |error, phase, started| in_place_failure(error, phase, started, &paths);
    let valid_sha = |s: &str| {
        s.len() == 64
            && s.bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    };
    let preparation = || -> io::Result<_> {
        if !valid_sha(expected_old_sha) || !valid_sha(expected_new_sha) {
            return Err(invalid(
                "in-place update requires two lowercase SHA-256 values",
            ));
        }
        let names = [
            normalize(source)?,
            normalize(target)?,
            normalize(displaced)?,
        ];
        if names[0] == names[1] || names[0] == names[2] || names[1] == names[2] {
            return Err(invalid("in-place update requires three distinct paths"));
        }
        let parents = [parent(&names[0])?, parent(&names[1])?, parent(&names[2])?];
        let open = |index: usize, write: bool| -> io::Result<File> {
            let file = OpenOptions::new()
                .read(true)
                .write(write)
                .share_mode(1)
                .custom_flags(0x00200000)
                .open(&names[index])?;
            let meta = file.metadata()?;
            if !meta.is_file() || linked(&meta) || meta.len() > MAX_FILE {
                return Err(invalid(
                    "in-place update needs bounded direct regular files",
                ));
            }
            Ok(file)
        };
        let source_file = open(0, false)?;
        let target_file = open(1, true)?;
        let source_id = identity(&source_file)?;
        let target_id = identity(&target_file)?;
        if source_id == target_id {
            return Err(invalid("in-place source and target are the same object"));
        }
        same_volume(&source_file, &target_file, &parents[2].handle)?;
        target_file.try_lock().map_err(|error| {
            io::Error::new(
                io::ErrorKind::WouldBlock,
                format!("in-place target lock unavailable: {error}"),
            )
        })?;
        if unaliased && handle_link_count(&target_file)? != 1 {
            return Err(invalid("strict in-place target has multiple hard links"));
        }
        for p in &parents {
            p.check()?;
        }
        Ok((
            names,
            parents,
            source_file,
            target_file,
            source_id,
            target_id,
        ))
    };
    let (names, parents, mut source_file, mut target_file, source_id, target_id) =
        preparation().map_err(|e| map(e, InPlacePhase::Preflight, false))?;
    let read_same = |file: &mut File| -> io::Result<Vec<u8>> {
        file.seek(SeekFrom::Start(0))?;
        let mut bytes = vec![];
        (&mut *file).take(MAX_FILE + 1).read_to_end(&mut bytes)?;
        if bytes.len() as u64 > MAX_FILE || file.metadata()?.len() != bytes.len() as u64 {
            return Err(invalid(
                "in-place file changed length or exceeded its bound",
            ));
        }
        Ok(bytes)
    };
    let old = read_same(&mut target_file).map_err(|e| map(e, InPlacePhase::Preflight, false))?;
    let new = read_same(&mut source_file).map_err(|e| map(e, InPlacePhase::Preflight, false))?;
    if sha256(&old) != expected_old_sha || sha256(&new) != expected_new_sha {
        return Err(map(
            invalid("in-place expected old/new SHA-256 does not match held file bytes"),
            InPlacePhase::Preflight,
            false,
        ));
    }
    checkpoint("verified").map_err(|e| map(e, InPlacePhase::Preflight, false))?;
    if unaliased
        && handle_link_count(&target_file).map_err(|e| map(e, InPlacePhase::Preflight, false))? != 1
    {
        return Err(map(
            invalid("strict in-place target acquired a hard-link alias before backup"),
            InPlacePhase::Preflight,
            false,
        ));
    }

    // CREATE_NEW must be the first write to this pathname. The backup handle
    // also denies WRITE/DELETE sharing, so it cannot be substituted mid-copy.
    let mut backup = OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .share_mode(1)
        .custom_flags(0x00200000)
        .open(&names[2])
        .map_err(|e| map(e, InPlacePhase::Backup, false))?;
    let backup_id = identity(&backup).map_err(|e| map(e, InPlacePhase::Backup, false))?;
    backup
        .write_all(&old)
        .and_then(|_| backup.sync_all())
        .map_err(|e| map(e, InPlacePhase::Backup, false))?;
    if sha256(&read_same(&mut backup).map_err(|e| map(e, InPlacePhase::Backup, false))?)
        != expected_old_sha
    {
        return Err(map(
            invalid("in-place backup verification failed"),
            InPlacePhase::Backup,
            false,
        ));
    }
    checkpoint("backed-up").map_err(|e| map(e, InPlacePhase::Backup, false))?;
    for p in &parents {
        p.check().map_err(|e| map(e, InPlacePhase::Backup, false))?;
    }
    if unaliased
        && handle_link_count(&target_file).map_err(|e| map(e, InPlacePhase::Backup, false))? != 1
    {
        return Err(map(
            invalid("strict in-place target acquired a hard-link alias before writing"),
            InPlacePhase::Backup,
            false,
        ));
    }

    target_file
        .seek(SeekFrom::Start(0))
        .map_err(|e| map(e, InPlacePhase::Write, false))?;
    // The checkpoint permits an actual partial-write control. writes_started
    // is conservative even if an OS write returns an error before writing.
    let prefix = new.len().min(64 * 1024);
    target_file
        .write_all(&new[..prefix])
        .map_err(|e| map(e, InPlacePhase::Write, true))?;
    checkpoint("after-prefix").map_err(|e| map(e, InPlacePhase::Write, true))?;
    target_file
        .write_all(&new[prefix..])
        .and_then(|_| target_file.set_len(new.len() as u64))
        .and_then(|_| target_file.sync_all())
        .map_err(|e| map(e, InPlacePhase::Write, true))?;
    if sha256(&read_same(&mut target_file).map_err(|e| map(e, InPlacePhase::Verify, true))?)
        != expected_new_sha
        || identity(&target_file).map_err(|e| map(e, InPlacePhase::Verify, true))? != target_id
        || identity(&source_file).map_err(|e| map(e, InPlacePhase::Verify, true))? != source_id
        || identity(&backup).map_err(|e| map(e, InPlacePhase::Verify, true))? != backup_id
    {
        return Err(map(
            invalid("in-place final held-file identity or SHA-256 mismatch"),
            InPlacePhase::Verify,
            true,
        ));
    }
    for p in &parents {
        p.check().map_err(|e| map(e, InPlacePhase::Verify, true))?;
    }
    Ok(InPlaceReplacement {
        source_identity: source_id,
        target_identity: target_id,
        backup_identity: backup_id,
    })
}
#[cfg(windows)]
fn sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    format!("{:x}", Sha256::digest(bytes))
}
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

/// Stable object identity, not a content hash or an authorization token. Its
/// platform and OS identity fields are intentionally opaque to callers.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileIdentity {
    platform: String,
    object: DirectoryIdentity,
}
fn identity(file: &File) -> io::Result<FileIdentity> {
    let platform = if cfg!(windows) {
        "windows-file-id-128/1"
    } else if cfg!(target_os = "linux") {
        "linux-dev-ino/1"
    } else {
        return Err(unsupported());
    };
    Ok(FileIdentity {
        platform: platform.into(),
        object: handle_identity(file)?,
    })
}

/// Validate the caller's spelling before any OS open. In particular a Windows
/// verbatim Normal component may contain multiple slash-separated segments.
fn normalize(path: &Path) -> io::Result<PathBuf> {
    let text = path
        .to_str()
        .ok_or_else(|| invalid("native file paths must be UTF-8"))?;
    if !path.is_absolute() || text.len() > 32768 || text.contains('\0') {
        return Err(invalid("native file paths must be bounded absolute paths"));
    }
    #[cfg(windows)]
    if text.split(['/', '\\']).any(|p| matches!(p, "." | "..")) {
        return Err(invalid("relative components in native file path"));
    }
    #[cfg(not(windows))]
    if text.split('/').any(|p| matches!(p, "." | "..")) {
        return Err(invalid("relative components in native file path"));
    }
    let mut out = PathBuf::new();
    let mut depth = 0;
    for component in path.components() {
        match component {
            Component::CurDir | Component::ParentDir => {
                return Err(invalid("relative components in native file path"));
            }
            #[cfg(windows)]
            Component::Prefix(prefix) => {
                use std::path::Prefix;
                if !matches!(prefix.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_)) {
                    return Err(invalid("native file operations require a local disk path"));
                }
                out.push(prefix.as_os_str());
            }
            Component::Normal(name) => {
                #[cfg(windows)]
                let parts = name.to_str().unwrap().split(['/', '\\']);
                #[cfg(not(windows))]
                let parts = std::iter::once(name.to_str().unwrap());
                for part in parts {
                    if part.is_empty() || matches!(part, "." | "..") {
                        return Err(invalid("non-normal native file path"));
                    }
                    #[cfg(windows)]
                    {
                        let base = part.split('.').next().unwrap().to_ascii_uppercase();
                        if part.ends_with(['.', ' '])
                            || part.chars().any(|c| c < ' ' || "<>:\"|?*".contains(c))
                            || matches!(base.as_str(), "CON" | "PRN" | "AUX" | "NUL")
                            || ["COM", "LPT"].iter().any(|prefix| {
                                base.strip_prefix(prefix).is_some_and(|number| {
                                    matches!(
                                        number,
                                        "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9"
                                    )
                                })
                            })
                        {
                            return Err(invalid("ambiguous Windows native file component"));
                        }
                    }
                    out.push(part);
                    depth += 1;
                }
            }
            _ => out.push(component.as_os_str()),
        }
    }
    if depth == 0 || depth > MAX_DEPTH {
        return Err(invalid("native file path depth exceeded"));
    }
    Ok(out)
}

struct Parent {
    path: PathBuf,
    handle: File,
    id: FileIdentity,
    _ancestors: Vec<File>,
}

/// A held direct output directory, including the existing ancestor protections.
/// The opaque guard supports descriptor-relative creation of a new leaf.
pub struct HeldDirectory {
    parent: Parent,
}
impl HeldDirectory {
    pub fn check(&self) -> io::Result<()> {
        self.parent.check()
    }
    pub fn path(&self) -> &Path {
        &self.parent.path
    }
    pub fn handle(&self) -> &File {
        &self.parent.handle
    }
}
pub fn hold_directory(path: &Path) -> io::Result<HeldDirectory> {
    let parent = parent(&path.join(".bentoo-held-directory-leaf"))?;
    parent.check()?;
    Ok(HeldDirectory { parent })
}
pub fn normalized_file_path(path: &Path) -> io::Result<PathBuf> {
    normalize(path)
}
impl Parent {
    fn check(&self) -> io::Result<()> {
        let current = parent(&self.path.join(".bentoo-identity-probe"))?;
        if current.id != self.id || identity(&self.handle)? != self.id {
            return Err(invalid("native file parent identity changed"));
        }
        Ok(())
    }
}
fn parent(path: &Path) -> io::Result<Parent> {
    let path = normalize(path)?;
    let directory = path
        .parent()
        .ok_or_else(|| invalid("native file has no parent"))?;
    // This also checks hidden Windows verbatim ancestors. Actual opens below
    // still use no-follow flags / held ancestors; this is not the race guard.
    let directory = checked_direct_path(directory)?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        let mut current = PathBuf::new();
        let mut handles = vec![];
        for component in directory.components() {
            current.push(component.as_os_str());
            if matches!(component, Component::Prefix(_)) {
                continue;
            }
            let file = OpenOptions::new()
                .read(true)
                .share_mode(1 | 2) // No FILE_SHARE_DELETE: ancestors cannot move.
                .custom_flags(0x02000000 | 0x00200000)
                .open(&current)?;
            let meta = file.metadata()?;
            if !meta.is_dir() || linked(&meta) {
                return Err(invalid("native file ancestor is not a direct directory"));
            }
            handles.push(file);
        }
        let handle = handles
            .pop()
            .ok_or_else(|| invalid("native file has no held directory"))?;
        Ok(Parent {
            path: directory,
            id: identity(&handle)?,
            handle,
            _ancestors: handles,
        })
    }
    #[cfg(target_os = "linux")]
    {
        let mut file = File::open("/")?;
        let mut ancestors = vec![];
        for component in directory.components() {
            if let Component::Normal(name) = component {
                let next = linux::open_at(&file, name, true, false)?;
                let meta = next.metadata()?;
                if !meta.is_dir() || linked(&meta) {
                    return Err(invalid("native file ancestor is not a direct directory"));
                }
                ancestors.push(file);
                file = next;
            }
        }
        Ok(Parent {
            path: directory,
            id: identity(&file)?,
            handle: file,
            _ancestors: ancestors,
        })
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = directory;
        Err(unsupported())
    }
}
#[cfg(any(windows, target_os = "linux"))]
fn open_file(parent: &Parent, name: &std::ffi::OsStr, lock: bool) -> io::Result<File> {
    #[cfg(windows)]
    let file = {
        use std::os::windows::fs::OpenOptionsExt;
        let mut options = OpenOptions::new();
        options.read(true).custom_flags(0x00200000); // OPEN_REPARSE_POINT
        if lock {
            options.write(true).share_mode(1 | 2);
        } else {
            // Metadata-only probes do not conflict with ReplaceFileW's
            // exclusive opening of the candidate source. Ancestors stay held.
            options.access_mode(0).share_mode(1 | 2 | 4);
        }
        options.open(parent.path.join(name))?
    };
    #[cfg(target_os = "linux")]
    let file = linux::open_at(&parent.handle, name, false, lock)?;
    let meta = file.metadata()?;
    if !meta.is_file() || linked(&meta) || meta.len() > MAX_FILE {
        return Err(invalid("native file must be a bounded direct regular file"));
    }
    Ok(file)
}
#[cfg(not(any(windows, target_os = "linux")))]
fn open_file(parent: &Parent, name: &std::ffi::OsStr, lock: bool) -> io::Result<File> {
    let _ = (parent, name, lock);
    Err(unsupported())
}

/// Holds the exact opened file and its checked ancestor chain. An ordinary
/// identity probe does not prevent replacement of that final file on Windows;
/// the separate PinnedLock does. No held type performs filesystem cleanup.
pub struct HeldFile {
    file: File,
    path: PathBuf,
    parent: Parent,
    id: FileIdentity,
}
impl HeldFile {
    pub fn check(&self) -> io::Result<()> {
        self.parent.check()?;
        let current = open_file(&self.parent, self.path.file_name().unwrap(), false)?;
        if identity(&current)? != self.id || identity(&self.file)? != self.id {
            return Err(invalid("native file identity changed"));
        }
        Ok(())
    }
}
fn held(path: &Path, lock: bool) -> io::Result<HeldFile> {
    if !cfg!(any(windows, target_os = "linux")) {
        return Err(unsupported());
    }
    let path = normalize(path)?;
    let parent = parent(&path)?;
    let file = open_file(&parent, path.file_name().unwrap(), lock)?;
    let held = HeldFile {
        id: identity(&file)?,
        path,
        parent,
        file,
    };
    held.check()?;
    Ok(held)
}
pub fn file_identity(path: &Path) -> io::Result<(HeldFile, FileIdentity)> {
    let held = held(path, false)?;
    let id = held.id.clone();
    Ok((held, id))
}

/// Query metadata only, through the exact no-follow held regular file. Path
/// identity is checked on both sides; this never reads file contents.
pub fn file_link_count(path: &Path) -> io::Result<u64> {
    let held = held(path, false)?;
    held.check()?;
    let count = handle_link_count(&held.file)?;
    held.check()?;
    Ok(count)
}
fn handle_link_count(file: &File) -> io::Result<u64> {
    let metadata = file.metadata()?;
    if !metadata.is_file() || linked(&metadata) {
        return Err(invalid("link count requires a direct regular file"));
    }
    #[cfg(windows)]
    {
        use std::{ffi::c_void, os::windows::io::AsRawHandle};
        // FILE_STANDARD_INFO / FileStandardInfo=1, including C tail padding.
        // https://learn.microsoft.com/windows/win32/api/winbase/ns-winbase-file_standard_info
        #[repr(C)]
        struct StandardInfo {
            _allocation: i64,
            _end: i64,
            links: u32,
            delete_pending: u8,
            directory: u8,
        }
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetFileInformationByHandleEx(
                handle: *mut c_void,
                class: i32,
                info: *mut c_void,
                size: u32,
            ) -> i32;
        }
        let mut info = StandardInfo {
            _allocation: 0,
            _end: 0,
            links: 0,
            delete_pending: 0,
            directory: 0,
        };
        // SAFETY: live held file handle; correctly aligned/sized writable C
        // FILE_STANDARD_INFO remains live for this synchronous metadata query.
        if unsafe {
            GetFileInformationByHandleEx(
                file.as_raw_handle(),
                1,
                (&mut info as *mut StandardInfo).cast(),
                std::mem::size_of::<StandardInfo>() as u32,
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        if info.links == 0 || info.delete_pending != 0 || info.directory != 0 {
            return Err(invalid(
                "link count file is deleted, pending deletion, or a directory",
            ));
        }
        Ok(u64::from(info.links))
    }
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::MetadataExt;
        let count = metadata.nlink();
        if count == 0 {
            return Err(invalid("link count file has been unlinked"));
        }
        Ok(count)
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        Err(unsupported())
    }
}

/// A cooperative workspace lock bound to its persisted exact OS object.
/// Call check() before AND after each mutating operation. On Unix an external
/// rename is possible, but it can never authorize a second lock on a new inode.
pub struct PinnedLock {
    held: HeldFile,
}
impl PinnedLock {
    pub fn check(&self) -> io::Result<()> {
        self.held.check()?;
        if self.held.file.metadata()?.len() != 0 {
            return Err(invalid("native pinned lock is no longer an empty file"));
        }
        Ok(())
    }
}
pub fn open_pinned_lock(path: &Path, expected: &FileIdentity) -> io::Result<PinnedLock> {
    let held = held(path, true)?;
    if held.id != *expected || held.file.metadata()?.len() != 0 {
        return Err(invalid(
            "native workspace lock differs from its pinned identity",
        ));
    }
    held.file.try_lock().map_err(|error| {
        io::Error::new(
            io::ErrorKind::WouldBlock,
            format!("native workspace lock unavailable: {error}"),
        )
    })?;
    let lock = PinnedLock { held };
    lock.check()?;
    Ok(lock)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReplacePhase {
    Preflight,
    Exchange,
    Preserve,
    Verify,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreviousLocation {
    Target,
    Source,
    Displaced,
    Unknown,
}
#[derive(Debug)]
pub struct Replacement {
    /// Identity of the ACTUAL object displaced at the OS replacement point,
    /// which can differ from a caller's earlier expected-content check.
    pub previous_identity: FileIdentity,
}
#[derive(Debug)]
pub struct ReplacementError {
    pub error: io::Error,
    pub phase: ReplacePhase,
    pub previous_location: PreviousLocation,
    /// Always all three caller-supplied paths, even if a path looks absent.
    /// No path in this list may be automatically deleted after an error.
    pub preserved_paths: Vec<PathBuf>,
}
impl fmt::Display for ReplacementError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "retaining replacement {:?}: {} (previous object {:?}; retain all three journal paths)",
            self.phase, self.error, self.previous_location
        )
    }
}
impl Error for ReplacementError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        Some(&self.error)
    }
}
fn failure(
    error: io::Error,
    phase: ReplacePhase,
    previous_location: PreviousLocation,
    paths: &[&Path; 3],
) -> ReplacementError {
    ReplacementError {
        error,
        phase,
        previous_location,
        preserved_paths: paths.iter().map(|p| p.to_path_buf()).collect(),
    }
}

/// Atomically install source at target while retaining the ACTUAL prior target
/// object. Supply three distinct paths on one volume, under caller-owned private
/// directories. displaced must not exist. No unreviewed rename/copy fallback.
///
/// Linux first exchanges source/target, then moves prior source->displaced with
/// NOREPLACE. A failure between these phases leaves the previous object at
/// source and reports it explicitly. Other platforms are refused before IO.
pub fn atomic_replace_retaining(
    source: &Path,
    target: &Path,
    displaced: &Path,
) -> Result<Replacement, ReplacementError> {
    replace_inner(source, target, displaced, &mut || Ok(()), &mut || Ok(()))
}
fn replace_inner(
    source: &Path,
    target: &Path,
    displaced: &Path,
    before: &mut dyn FnMut() -> io::Result<()>,
    exchanged: &mut dyn FnMut() -> io::Result<()>,
) -> Result<Replacement, ReplacementError> {
    let paths = [source, target, displaced];
    let preflight = || -> io::Result<_> {
        check_retaining_replace_supported()?;
        let names = [
            normalize(source)?,
            normalize(target)?,
            normalize(displaced)?,
        ];
        if names[0] == names[1] || names[0] == names[2] || names[1] == names[2] {
            return Err(invalid("retaining replacement needs three distinct paths"));
        }
        let parents = [parent(&names[0])?, parent(&names[1])?, parent(&names[2])?];
        let new = open_file(&parents[0], names[0].file_name().unwrap(), false)?;
        let old = open_file(&parents[1], names[1].file_name().unwrap(), false)?;
        let new_id = identity(&new)?;
        let old_id = identity(&old)?;
        if new_id == old_id {
            return Err(invalid("source and target name the same file object"));
        }
        // DirectoryIdentity is opaque; same-volume admission uses stable OS
        // metadata, not path prefixes or an assumed common drive spelling.
        same_volume(&new, &old, &parents[2].handle)?;
        match fs::symlink_metadata(&names[2]) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
            Ok(_) => {
                return Err(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    "displaced file already exists",
                ))
            }
        }
        for p in &parents {
            p.check()?;
        }
        Ok((names, parents, new_id, old_id))
    };
    let (names, parents, new_id, old_id) = preflight().map_err(|e| {
        failure(
            e,
            ReplacePhase::Preflight,
            PreviousLocation::Unknown,
            &paths,
        )
    })?;
    before().map_err(|e| {
        failure(
            e,
            ReplacePhase::Preflight,
            PreviousLocation::Unknown,
            &paths,
        )
    })?;

    #[cfg(target_os = "linux")]
    {
        linux::rename(&parents[0], &names[0], &parents[1], &names[1], 2).map_err(|e| {
            failure(
                e,
                ReplacePhase::Exchange,
                locate_previous(&parents, &names, &old_id),
                &paths,
            )
        })?;
        // A crash can now find the actual old target at the pre-journaled
        // source path. Persist BOTH exchanged directory entries before phase2.
        for p in [&parents[0], &parents[1]] {
            p.handle
                .sync_all()
                .map_err(|e| failure(e, ReplacePhase::Verify, PreviousLocation::Source, &paths))?;
        }
        exchanged()
            .map_err(|e| failure(e, ReplacePhase::Preserve, PreviousLocation::Source, &paths))?;
        let prior = open_file(&parents[0], names[0].file_name().unwrap(), false)
            .and_then(|f| identity(&f))
            .map_err(|e| failure(e, ReplacePhase::Verify, PreviousLocation::Source, &paths))?;
        let installed = open_file(&parents[1], names[1].file_name().unwrap(), false)
            .and_then(|f| identity(&f))
            .map_err(|e| failure(e, ReplacePhase::Verify, PreviousLocation::Source, &paths))?;
        if installed != new_id {
            return Err(failure(
                invalid("replacement source changed at exchange"),
                ReplacePhase::Verify,
                PreviousLocation::Source,
                &paths,
            ));
        }
        linux::rename(&parents[0], &names[0], &parents[2], &names[2], 1)
            .map_err(|e| failure(e, ReplacePhase::Preserve, PreviousLocation::Source, &paths))?;
        for p in [&parents[0], &parents[2]] {
            p.handle.sync_all().map_err(|e| {
                failure(e, ReplacePhase::Verify, PreviousLocation::Displaced, &paths)
            })?;
        }
        verify_replacement(&parents, &names, &new_id, Some(&prior))
            .map_err(|e| failure(e, ReplacePhase::Verify, PreviousLocation::Displaced, &paths))
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (names, parents, new_id, old_id, exchanged);
        Err(failure(
            unsupported(),
            ReplacePhase::Preflight,
            PreviousLocation::Target,
            &paths,
        ))
    }
}
#[cfg(target_os = "linux")]
fn verify_replacement(
    parents: &[Parent; 3],
    names: &[PathBuf; 3],
    new_id: &FileIdentity,
    prior: Option<&FileIdentity>,
) -> io::Result<Replacement> {
    let actual_new = open_file(&parents[1], names[1].file_name().unwrap(), false)?;
    let actual_old = open_file(&parents[2], names[2].file_name().unwrap(), false)?;
    let old_id = identity(&actual_old)?;
    if identity(&actual_new)? != *new_id || prior.is_some_and(|id| *id != old_id) {
        return Err(invalid("retaining replacement object identity mismatch"));
    }
    match fs::symlink_metadata(&names[0]) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
        Ok(_) => {
            return Err(invalid(
                "replacement source path unexpectedly remains; retain it",
            ))
        }
    }
    for parent in parents {
        parent.check()?;
    }
    Ok(Replacement {
        previous_identity: old_id,
    })
}
#[cfg(target_os = "linux")]
fn locate_previous(
    parents: &[Parent; 3],
    names: &[PathBuf; 3],
    expected: &FileIdentity,
) -> PreviousLocation {
    for (index, location) in [
        (2, PreviousLocation::Displaced),
        (0, PreviousLocation::Source),
        (1, PreviousLocation::Target),
    ] {
        if open_file(&parents[index], names[index].file_name().unwrap(), false)
            .and_then(|f| identity(&f))
            .is_ok_and(|id| id == *expected)
        {
            return location;
        }
    }
    PreviousLocation::Unknown
}
pub fn check_same_volume(a: &File, b: &File) -> io::Result<()> {
    same_volume(a, b, b)
}

fn same_volume(a: &File, b: &File, directory: &File) -> io::Result<()> {
    #[cfg(windows)]
    {
        // Reuse the existing 128-bit ID probe. Its serialized volume member is
        // the OS VolumeSerialNumber; no pathname/drive-letter approximation.
        let volume = |f: &File| -> io::Result<serde_json::Value> {
            let value = serde_json::to_value(handle_identity(f)?).map_err(io::Error::other)?;
            value
                .get("volume")
                .cloned()
                .ok_or_else(|| invalid("OS identity has no volume"))
        };
        if volume(a)? != volume(b)? || volume(a)? != volume(directory)? {
            return Err(invalid("retaining replacement must remain on one volume"));
        }
    }
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::MetadataExt;
        if a.metadata()?.dev() != b.metadata()?.dev()
            || a.metadata()?.dev() != directory.metadata()?.dev()
        {
            return Err(invalid("retaining replacement must remain on one volume"));
        }
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = (a, b, directory);
        Err(unsupported())
    }
    #[cfg(any(windows, target_os = "linux"))]
    Ok(())
}

#[cfg(target_os = "linux")]
mod linux {
    use super::*;
    use std::{
        ffi::{c_char, c_int, c_uint, CString, OsStr},
        os::fd::{AsRawFd, FromRawFd},
        os::unix::ffi::OsStrExt,
    };
    unsafe extern "C" {
        fn openat(directory: c_int, path: *const c_char, flags: c_int, ...) -> c_int;
        fn renameat2(
            from: c_int,
            source: *const c_char,
            to: c_int,
            target: *const c_char,
            flags: c_uint,
        ) -> c_int;
    }
    pub(super) fn open_at(
        directory: &File,
        name: &OsStr,
        is_dir: bool,
        write: bool,
    ) -> io::Result<File> {
        let name = CString::new(name.as_bytes()).map_err(invalid)?;
        // Linux UAPI asm-generic/fcntl.h: NOFOLLOW|CLOEXEC|NONBLOCK and
        // DIRECTORY for ancestors. No create/truncate flags, hence no mode.
        // https://man7.org/linux/man-pages/man2/open.2.html
        let flags = 0x20000
            | 0x80000
            | 0x800
            | if is_dir { 0x10000 } else { 0 }
            | if write { 2 } else { 0 };
        // SAFETY: live dirfd, nul-terminated leaf, no O_CREAT/O_TMPFILE.
        let fd = unsafe { openat(directory.as_raw_fd(), name.as_ptr(), flags) };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: openat returned a new owned descriptor.
        Ok(unsafe { File::from_raw_fd(fd) })
    }
    pub(super) fn rename(
        from: &Parent,
        source: &Path,
        to: &Parent,
        target: &Path,
        flags: u32,
    ) -> io::Result<()> {
        let source = CString::new(source.file_name().unwrap().as_bytes()).map_err(invalid)?;
        let target = CString::new(target.file_name().unwrap().as_bytes()).map_err(invalid)?;
        // Linux renameat2: EXCHANGE=2 and NOREPLACE=1, never a plain rename.
        // Unsupported kernels/filesystems fail closed; no fallback.
        // https://man7.org/linux/man-pages/man2/rename.2.html
        // SAFETY: live held parent FDs and two normal nul-terminated leaves.
        if unsafe {
            renameat2(
                from.handle.as_raw_fd(),
                source.as_ptr(),
                to.handle.as_raw_fd(),
                target.as_ptr(),
                flags,
            )
        } != 0
        {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }
}
#[cfg(all(test, windows))]
#[path = "native_file_ops/in_place_tests.rs"]
mod in_place_tests;
#[cfg(all(test, any(windows, target_os = "linux")))]
#[path = "native_file_ops/tests.rs"]
mod tests;

#[cfg(all(test, not(any(windows, target_os = "linux"))))]
mod unsupported_tests {
    use super::*;

    #[test]
    fn native_file_operations_unreviewed_platform_refuses_before_io() {
        let source = Path::new("/bentoo-absent-native-file-ops/source");
        let target = Path::new("/bentoo-absent-native-file-ops/target");
        let displaced = Path::new("/bentoo-absent-native-file-ops/displaced");
        assert!(matches!(file_identity(source), Err(e) if e.kind() == io::ErrorKind::Unsupported));
        assert!(
            matches!(file_link_count(source), Err(e) if e.kind() == io::ErrorKind::Unsupported)
        );
        assert_eq!(
            atomic_replace_retaining(source, target, displaced)
                .unwrap_err()
                .error
                .kind(),
            io::ErrorKind::Unsupported
        );
        assert_eq!(
            pinned_in_place(source, target, displaced, "", "")
                .unwrap_err()
                .error
                .kind(),
            io::ErrorKind::Unsupported
        );
        assert!(!source.parent().unwrap().exists());
        assert_eq!(
            pinned_in_place_unaliased(source, target, displaced, "", "")
                .unwrap_err()
                .error
                .kind(),
            io::ErrorKind::Unsupported
        );
    }
}
