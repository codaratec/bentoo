// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
use super::{invalid, SOURCE, SOURCE_PIN};
use crate::deck_assets::{directory_identity, DirectoryIdentity};
use p256::elliptic_curve::rand_core::{OsRng, RngCore};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io,
    path::{Path, PathBuf},
};
const MAX_FILE: u64 = 16 * 1024 * 1024;
const MAX_TREE: usize = 128 * 1024 * 1024;
const MAX_NAMES: usize = 4096;
pub fn hash(bytes: impl AsRef<[u8]>) -> String {
    format!("{:x}", Sha256::digest(bytes.as_ref()))
}
pub fn direct(path: &Path) -> io::Result<()> {
    crate::deck_assets::direct(path)
}
pub fn read(path: &Path, limit: u64) -> io::Result<Vec<u8>> {
    crate::home_web_serve::read_verified_file(path, limit)?
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "extension package input missing"))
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
fn safe_component(s: &str) -> io::Result<()> {
    if s.is_empty()
        || s == "."
        || s == ".."
        || s.chars()
            .any(|c| c.is_control() || matches!(c, '/' | '\\' | ':' | '\0'))
    {
        Err(invalid("unsafe extension source filename"))
    } else {
        Ok(())
    }
}
pub fn js_sort(a: &str, b: &str) -> std::cmp::Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}
#[derive(Clone, Serialize)]
pub struct FileReceipt {
    pub path: String,
    pub bytes: usize,
    pub sha256: String,
}
struct Directory {
    path: PathBuf,
    _handle: File,
    identity: DirectoryIdentity,
    names: Vec<(String, u8)>,
}
pub struct Tree {
    pub root: PathBuf,
    pub all: Vec<String>,
    pub files: BTreeMap<String, Vec<u8>>,
    #[cfg(test)]
    pub authority: String,
    pub authority_sha256: String,
    directories: Vec<Directory>,
    authority_path: PathBuf,
}
fn directory(path: &Path) -> io::Result<Vec<(String, u8)>> {
    direct(path)?;
    let mut out = vec![];
    for e in fs::read_dir(path)? {
        let e = e?;
        let name = e
            .file_name()
            .into_string()
            .map_err(|_| invalid("extension source names must be UTF-8"))?;
        safe_component(&name)?;
        let meta = fs::symlink_metadata(e.path())?;
        if linked(&meta) {
            return Err(invalid("linked extension source input is refused"));
        }
        let kind = if meta.is_dir() {
            1
        } else if meta.is_file() {
            2
        } else {
            return Err(invalid("special extension source input is refused"));
        };
        out.push((name, kind));
        if out.len() > MAX_NAMES {
            return Err(invalid("too many extension source entries"));
        }
    }
    out.sort_by(|a, b| js_sort(&a.0, &b.0));
    Ok(out)
}
impl Tree {
    pub fn capture(root: &Path) -> io::Result<Self> {
        direct(root)?;
        let root = root.canonicalize()?;
        let authority_path = root.join(SOURCE);
        let authority_bytes = read(&authority_path, 512 * 1024)?;
        let authority = String::from_utf8(authority_bytes.clone()).map_err(invalid)?;
        if hash(authority.replace("\r\n", "\n")) != SOURCE_PIN {
            return Err(invalid("complete original extension packer changed; review every validation/output rule before updating its authority pin"));
        }
        let mut tree = Self {
            root,
            all: vec![],
            files: BTreeMap::new(),
            #[cfg(test)]
            authority,
            authority_sha256: hash(authority_bytes),
            directories: vec![],
            authority_path,
        };
        tree.walk("", 0)?;
        // Read the union of payload and validation inputs. Normally excluded
        // probes/docs remain metadata-only; a manifest-declared icon is also
        // checked by the original even when it will not reach the package.
        let (include, exclude) = super::validate::patterns()?;
        let names = tree.all.clone();
        let mut total = 0usize;
        for name in names {
            let wanted = !exclude.iter().any(|r| r.is_match(&name))
                && include.iter().any(|r| r.is_match(&name));
            let png = name.starts_with("icons/") && name.ends_with(".png");
            let locale = name.starts_with("_locales/")
                && name.split('/').count() == 3
                && name.ends_with("/messages.json");
            if wanted || png || locale {
                let bytes = read(&tree.source(&name), MAX_FILE)?;
                total = total
                    .checked_add(bytes.len())
                    .ok_or_else(|| invalid("extension source size overflow"))?;
                if total > MAX_TREE {
                    return Err(invalid("extension source bytes exceed their budget"));
                }
                tree.files.insert(name, bytes);
            }
        }
        if let Some(manifest) = tree
            .files
            .get("manifest.json")
            .and_then(|b| serde_json::from_slice::<serde_json::Value>(b).ok())
        {
            if let Some(icons) = manifest["icons"].as_object() {
                for value in icons.values() {
                    if let Some(name) = value.as_str().and_then(normalized_icon) {
                        if !tree.files.contains_key(&name) && tree.all.contains(&name) {
                            let bytes = read(&tree.source(&name), MAX_FILE)?;
                            total = total
                                .checked_add(bytes.len())
                                .ok_or_else(|| invalid("extension source size overflow"))?;
                            if total > MAX_TREE {
                                return Err(invalid("extension source bytes exceed their budget"));
                            }
                            tree.files.insert(name, bytes);
                        }
                    }
                }
            }
        }
        tree.recheck()?;
        Ok(tree)
    }
    fn source(&self, name: &str) -> PathBuf {
        let mut p = self.root.join("home").join("webext");
        for part in name.split('/').filter(|p| !p.is_empty()) {
            p.push(part);
        }
        p
    }
    fn walk(&mut self, relative: &str, depth: usize) -> io::Result<()> {
        if depth > 16
            || self
                .directories
                .len()
                .saturating_add(self.all.len())
                .saturating_add(depth)
                > MAX_NAMES
        {
            return Err(invalid("extension source nesting exceeds its budget"));
        }
        let path = self.source(relative);
        let (handle, identity) = directory_identity(&path)?;
        let before = directory(&path)?;
        for (name, kind) in &before {
            let name = if relative.is_empty() {
                name.clone()
            } else {
                format!("{relative}/{name}")
            };
            if *kind == 1 {
                self.walk(&name, depth + 1)?
            } else {
                self.all.push(name);
                if self.all.len() > MAX_NAMES {
                    return Err(invalid("extension source tree exceeds its entry budget"));
                }
            }
        }
        if directory_identity(&path)?.1 != identity || directory(&path)? != before {
            return Err(invalid("extension source directory changed during capture"));
        }
        self.directories.push(Directory {
            path,
            _handle: handle,
            identity,
            names: before,
        });
        Ok(())
    }
    pub fn bytes(&self, name: &str) -> io::Result<&[u8]> {
        self.files
            .get(name)
            .map(Vec::as_slice)
            .ok_or_else(|| invalid(format!("extension package input not available: {name}")))
    }
    pub fn text(&self, name: &str) -> io::Result<String> {
        String::from_utf8(self.bytes(name)?.to_vec()).map_err(invalid)
    }
    pub fn receipt(&self, name: &str) -> io::Result<FileReceipt> {
        let bytes = self.bytes(name)?;
        Ok(FileReceipt {
            path: name.into(),
            bytes: bytes.len(),
            sha256: hash(bytes),
        })
    }
    pub fn recheck(&self) -> io::Result<()> {
        for d in &self.directories {
            if directory_identity(&d.path)?.1 != d.identity || directory(&d.path)? != d.names {
                return Err(invalid(
                    "extension source directory membership or identity changed",
                ));
            }
        }
        if hash(read(&self.authority_path, 512 * 1024)?) != self.authority_sha256 {
            return Err(invalid("extension packer source changed while packaging"));
        }
        for (name, bytes) in &self.files {
            if read(&self.source(name), MAX_FILE)? != *bytes {
                return Err(invalid(format!(
                    "extension source changed while packaging: {name}"
                )));
            }
        }
        Ok(())
    }
    #[cfg(test)]
    pub fn fixture(all: Vec<String>, files: BTreeMap<String, Vec<u8>>, authority: String) -> Self {
        Self {
            root: PathBuf::new(),
            all,
            files,
            authority_sha256: hash(authority.as_bytes()),
            authority,
            authority_path: PathBuf::new(),
            directories: vec![],
        }
    }
}
fn normalized_icon(path: &str) -> Option<String> {
    let mut parts = vec![];
    for p in path.split('/') {
        match p {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            p => {
                safe_component(p).ok()?;
                parts.push(p);
            }
        }
    }
    Some(parts.join("/"))
}
pub fn workspace(name: &str) -> io::Result<()> {
    if name.is_empty()
        || name.len() > 100
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        Err(invalid(
            "webext workspace must use 1–100 ASCII letters, digits, '_' or '-'",
        ))
    } else {
        Ok(())
    }
}
pub fn fresh_name() -> String {
    let mut b = [0; 16];
    OsRng.fill_bytes(&mut b);
    format!(
        "pack-{}",
        b.iter().map(|b| format!("{b:02x}")).collect::<String>()
    )
}
pub fn cache(root: &Path) -> io::Result<PathBuf> {
    let mut p = root.canonicalize()?;
    direct(&p)?;
    for name in ["tools", "bentoo-cli", ".cache", "webext-pack"] {
        p.push(name);
        match fs::symlink_metadata(&p) {
            Ok(m) if m.is_dir() => direct(&p)?,
            Ok(_) => return Err(invalid("webext cache parent is not a direct directory")),
            Err(e) if e.kind() == io::ErrorKind::NotFound => crate::guestbook::private_dir(&p)?,
            Err(e) => return Err(e),
        }
    }
    Ok(p)
}
