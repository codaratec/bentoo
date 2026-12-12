// SPDX-License-Identifier: MIT
//! Direct, bounded reads. Re-open per request so deployment can replace dirs.
use super::*;
use std::{
    fs::{self, File},
    io::Read,
    path::Component,
};
pub(super) fn no_link(meta: &fs::Metadata) -> io::Result<()> {
    #[cfg(windows)]
    let reparse = {
        use std::os::windows::fs::MetadataExt;
        meta.file_attributes() & 0x400 != 0
    };
    #[cfg(not(windows))]
    let reparse = false;
    if meta.file_type().is_symlink() || reparse {
        return Err(invalid(
            "home/web assets must not use links or reparse points",
        ));
    }
    Ok(())
}
pub(super) fn relative(path: &str) -> io::Result<()> {
    if path.is_empty()
        || path.contains(['\\', ':', '\0'])
        || path
            .split('/')
            .any(|p| p.is_empty() || p == "." || p == "..")
        || Path::new(path).is_absolute()
    {
        return Err(invalid("non-normal home/web relative path"));
    }
    Ok(())
}
pub(super) fn root(path: &Path) -> io::Result<PathBuf> {
    let path = deployment(path)?;
    let metadata = fs::symlink_metadata(&path)?;
    no_link(&metadata)?;
    if !metadata.is_dir() {
        return Err(invalid("home/web root is not a directory"));
    }
    path.canonicalize()
}
pub(super) fn deployment(path: &Path) -> io::Result<PathBuf> {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()?.join(path)
    };
    let mut current = PathBuf::new();
    for c in absolute.components() {
        // Validate each ancestor before walking back (default roots use ../..).
        if matches!(c, Component::ParentDir) {
            if !current.pop() {
                return Err(invalid("home/web root escapes its volume"));
            }
            continue;
        }
        // A verbatim Windows prefix keeps '/' inside Component::Normal.
        // Win32 resolves that separator, so stat'ing the entire component
        // could skip a junction or conceal link/../real before canonicalize.
        #[cfg(windows)]
        if let Component::Normal(name) = c {
            let text = name
                .to_str()
                .ok_or_else(|| invalid("non-UTF8/WTF8 home/web directory component"))?;
            for part in text.split(['/', '\\']) {
                if part.is_empty() || matches!(part, "." | "..") || part.contains(':') {
                    return Err(invalid(
                        "hidden relative or non-normal home/web directory component",
                    ));
                }
                current.push(part);
                deployment_directory(&current)?;
            }
            continue;
        }
        current.push(c);
        if matches!(c, Component::Prefix(_)) {
            continue;
        }
        deployment_directory(&current)?;
    }
    Ok(current)
}
fn deployment_directory(path: &Path) -> io::Result<()> {
    let m = match fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    no_link(&m)?;
    if !m.is_dir() {
        return Err(invalid("home/web root ancestor is not a directory"));
    }
    Ok(())
}

#[cfg(windows)]
fn open_direct(root: &Path, name: &str) -> io::Result<(File, Vec<File>)> {
    use std::os::windows::fs::OpenOptionsExt;
    let mut current = PathBuf::new();
    let mut held = vec![];
    // Omitting FILE_SHARE_DELETE pins every ancestor only for this read. This
    // closes a junction/rename race without pinning a deployment between reads.
    for c in root.components() {
        if matches!(c, Component::ParentDir) {
            return Err(invalid("home/web root traversal"));
        }
        current.push(c);
        if matches!(c, Component::Prefix(_)) {
            continue;
        }
        let f = fs::OpenOptions::new()
            .read(true)
            .share_mode(3)
            .custom_flags(0x02000000 | 0x00200000)
            .open(&current)?;
        let m = f.metadata()?;
        no_link(&m)?;
        if !m.is_dir() {
            return Err(invalid("home/web ancestor is not direct directory"));
        }
        held.push(f);
    }
    let mut parts = name.split('/').peekable();
    while let Some(part) = parts.next() {
        current.push(part);
        let dir = parts.peek().is_some();
        let f = fs::OpenOptions::new()
            .read(true)
            .share_mode(3)
            .custom_flags(0x00200000 | if dir { 0x02000000 } else { 0 })
            .open(&current)?;
        let m = f.metadata()?;
        no_link(&m)?;
        if dir {
            if !m.is_dir() {
                return Err(invalid("home/web path ancestor is not directory"));
            }
            held.push(f);
        } else {
            return Ok((f, held));
        }
    }
    Err(invalid("empty home/web asset"))
}
#[cfg(target_os = "linux")]
fn open_direct(root: &Path, name: &str) -> io::Result<(File, Vec<File>)> {
    use std::{
        ffi::CString,
        os::{
            fd::{AsRawFd, FromRawFd},
            unix::ffi::OsStrExt,
        },
    };
    unsafe extern "C" {
        fn openat(fd: i32, path: *const std::ffi::c_char, flags: i32, ...) -> i32;
    }
    const DIRECTORY: i32 = 0x10000;
    const NOFOLLOW: i32 = 0x20000;
    const CLOEXEC: i32 = 0x80000;
    const NONBLOCK: i32 = 0x800;
    let mut held = vec![File::open("/")?];
    let components = root
        .components()
        .filter_map(|c| match c {
            Component::Normal(v) => Some(Ok(v)),
            Component::RootDir => None,
            _ => Some(Err(invalid("non-normal home/web root"))),
        })
        .collect::<io::Result<Vec<_>>>()?;
    let parts = components
        .into_iter()
        .chain(Path::new(name).components().filter_map(|c| match c {
            Component::Normal(v) => Some(v),
            _ => None,
        }))
        .collect::<Vec<_>>();
    for (index, part) in parts.iter().enumerate() {
        let value = CString::new(part.as_bytes()).map_err(invalid)?;
        // SAFETY: live owned directory descriptor and a NUL-terminated component;
        // NOFOLLOW rejects links, DIRECTORY enforces each ancestor, NONBLOCK
        // prevents a planted FIFO/device from blocking before metadata refusal.
        let fd = unsafe {
            openat(
                held.last().unwrap().as_raw_fd(),
                value.as_ptr(),
                NOFOLLOW
                    | CLOEXEC
                    | NONBLOCK
                    | if index + 1 < parts.len() {
                        DIRECTORY
                    } else {
                        0
                    },
            )
        };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: openat returned a fresh owned descriptor.
        let file = unsafe { File::from_raw_fd(fd) };
        no_link(&file.metadata()?)?;
        held.push(file);
    }
    let file = held.pop().ok_or_else(|| invalid("empty asset path"))?;
    for ancestor in &held {
        if !ancestor.metadata()?.is_dir() {
            return Err(invalid("home/web ancestor is not directory"));
        }
    }
    Ok((file, held))
}
#[cfg(not(any(windows, target_os = "linux")))]
fn open_direct(_root: &Path, _name: &str) -> io::Result<(File, Vec<File>)> {
    Err(invalid(
        "safe direct home/web reads are unimplemented on this platform",
    ))
}

pub(super) fn read(root: &Path, name: &str, limit: u64) -> io::Result<Option<Vec<u8>>> {
    read_inner(root, name, limit, true)
}

pub(super) fn read_regular(root: &Path, name: &str, limit: u64) -> io::Result<Option<Vec<u8>>> {
    read_inner(root, name, limit, false)
}

fn read_inner(
    root: &Path,
    name: &str,
    limit: u64,
    directory_is_missing: bool,
) -> io::Result<Option<Vec<u8>>> {
    relative(name)?;
    let (mut file, _held) = match open_direct(root, name) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let before = file.metadata()?;
    no_link(&before)?;
    if before.is_dir() {
        return if directory_is_missing {
            Ok(None)
        } else {
            Err(invalid(
                "a regular input file was required, found a directory",
            ))
        };
    }
    if !before.is_file() || before.len() > limit {
        return Err(invalid("nonregular or oversized home/web asset"));
    }
    let mut bytes = Vec::new();
    (&mut file).take(limit + 1).read_to_end(&mut bytes)?;
    let after = file.metadata()?;
    if bytes.len() as u64 > limit
        || after.len() != before.len()
        || after.modified()? != before.modified()?
        || bytes.len() as u64 != after.len()
    {
        return Err(invalid("home/web asset changed during read"));
    }
    Ok(Some(bytes))
}
