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
#[cfg(test)]
#[path = "native_file_ops/tests.rs"]
mod tests;
