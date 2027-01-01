// SPDX-License-Identifier: MIT
//! Finite actual-directory snapshots. Never hide an entry because Git ignores it.
use super::*;
use serde::Serialize;

const MAX_DIRS: usize = 512;
const MAX_ENTRIES: usize = 8192;
#[derive(Clone, Copy)]
pub(super) struct Rule {
    pub path: &'static str,
    pub recursive: bool,
    /// This bounds file reading; it never filters the recorded directory listing.
    pub extensions: &'static [&'static str],
}
#[derive(Clone, PartialEq, Eq, Serialize)]
pub(super) struct Entry {
    pub name: String,
    pub kind: &'static str,
}
#[derive(Clone, PartialEq, Eq, Serialize)]
pub(super) struct Directory {
    pub entries: Vec<Entry>,
    pub sha256: String,
    pub order_mode: &'static str,
}
pub(super) fn safe_dir(root: &Path, name: &str) -> io::Result<PathBuf> {
    if name == "." {
        return Ok(root.to_path_buf());
    }
    if name.is_empty()
        || name.contains(['\\', ':'])
        || name
            .split('/')
            .any(|p| p.is_empty() || p == "." || p == "..")
    {
        return Err(invalid("non-normal source directory"));
    }
    let mut path = root.to_path_buf();
    for part in name.split('/') {
        path.push(part);
        let metadata = fs::symlink_metadata(&path)?;
        reject_link(&metadata)?;
        if !metadata.is_dir() {
            return Err(invalid("source directory ancestor is not a directory"));
        }
    }
    Ok(path)
}
fn reject_link(meta: &fs::Metadata) -> io::Result<()> {
    if meta.file_type().is_symlink() {
        return Err(invalid("source directory contains a link"));
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return Err(invalid("source directory contains a reparse point"));
        }
    }
    Ok(())
}
pub(super) fn read(root: &Path, name: &str) -> io::Result<Directory> {
    if !cfg!(any(windows, target_os = "linux")) {
        return Err(invalid("directory order is unproved on this platform"));
    }
    let path = safe_dir(root, name)?;
    let mut entries = vec![];
    for entry in fs::read_dir(path)? {
        let entry = entry?;
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| invalid("non-UTF8/WTF8 directory entry is not admitted"))?;
        if name.contains(['/', '\\', ':', '\0']) || matches!(name.as_str(), "." | "..") {
            return Err(invalid("non-normal source directory entry"));
        }
        let meta = fs::symlink_metadata(entry.path())?;
        reject_link(&meta)?;
        let kind = if meta.is_dir() {
            "directory"
        } else if meta.is_file() {
            "file"
        } else {
            return Err(invalid("nonregular source directory entry"));
        };
        entries.push(Entry { name, kind });
        if entries.len() > MAX_ENTRIES {
            return Err(invalid("source directory entry budget"));
        }
    }
    // Node v23.6.0 src/node_file.cc ReadDir uses uv_fs_scandir. The bundled
    // deps/uv/src/unix/fs.c uv__fs_scandir_sort is strcmp(d_name); Windows
    // deps/uv/src/win/fs.c fs__scandir preserves NtQueryDirectoryFile order.
    // https://github.com/nodejs/node/tree/v23.6.0/deps/uv/src
    // This reproduces that API's platform order, not an assertion-side sort.
    #[cfg(target_os = "linux")]
    entries.sort_by(|a, b| a.name.as_bytes().cmp(b.name.as_bytes()));
    let order_mode = if cfg!(windows) {
        "node-libuv-native-windows"
    } else {
        "node-libuv-strcmp-utf8"
    };
    let sha256 = hash(serde_json::to_vec(&entries).map_err(invalid)?);
    Ok(Directory {
        entries,
        sha256,
        order_mode,
    })
}
fn readable(rule: &Rule, path: &str) -> bool {
    let Some(relative) = path.strip_prefix(&format!("{}/", rule.path)) else {
        return false;
    };
    if !rule.recursive && relative.contains('/') {
        return false;
    }
    rule.extensions.contains(&"*")
        || Path::new(path)
            .extension()
            .and_then(|s| s.to_str())
            .is_some_and(|ext| rule.extensions.contains(&ext))
}
pub(super) fn allows(rules: &[Rule], path: &str) -> bool {
    rules.iter().any(|rule| readable(rule, path))
}
pub(super) fn contains_dir(rules: &[Rule], path: &str) -> bool {
    rules.iter().any(|rule| {
        path == rule.path || (rule.recursive && path.starts_with(&format!("{}/", rule.path)))
    })
}
pub(super) fn capture(
    root: &Path,
    names: &BTreeSet<String>,
    rules: &[Rule],
) -> io::Result<(BTreeMap<String, Directory>, BTreeSet<String>)> {
    let mut directories = BTreeMap::new();
    let mut files = BTreeSet::new();
    let mut total = 0;
    for rule in rules {
        let mut pending = vec![(rule.path.to_string(), 0usize)];
        while let Some((path, depth)) = pending.pop() {
            if depth > 32 {
                return Err(invalid("source directory depth budget"));
            }
            let directory = read(root, &path)?;
            total += directory.entries.len();
            if total > MAX_ENTRIES || directories.len() >= MAX_DIRS {
                return Err(invalid("source directory snapshot budget"));
            }
            for entry in &directory.entries {
                let child = format!("{path}/{}", entry.name);
                if entry.kind == "directory" {
                    if rule.recursive {
                        pending.push((child, depth + 1));
                    }
                } else if readable(rule, &child) {
                    if !names.contains(&child) {
                        return Err(invalid(format!(
                            "directory read scope contains ignored/unknown input: {child}"
                        )));
                    }
                    files.insert(child);
                }
            }
            if directories.get(&path).is_some_and(|old| old != &directory) {
                return Err(invalid("directory changed during snapshot capture"));
            }
            directories.insert(path, directory);
        }
    }
    Ok((directories, files))
}
