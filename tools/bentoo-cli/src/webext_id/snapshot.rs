// SPDX-License-Identifier: MIT
use super::{hash, invalid, SOURCE, SOURCE_PIN};
use crate::deck_assets::{directory_identity, DirectoryIdentity};
use serde::Serialize;
use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
};
pub const MAX_FILE: u64 = 2 * 1024 * 1024;
const MAX_TOTAL: usize = 16 * 1024 * 1024;
#[derive(Clone, Debug, Serialize)]
pub struct Receipt {
    pub path: String,
    pub bytes: usize,
    pub sha256: String,
}
pub fn read(path: &Path, limit: u64) -> io::Result<Option<Vec<u8>>> {
    crate::home_web_serve::read_verified_file(path, limit)
}
pub struct Snapshot {
    pub root: PathBuf,
    files: BTreeMap<String, Vec<u8>>,
    total: usize,
}
impl Snapshot {
    pub fn new(root: &Path) -> io::Result<Self> {
        crate::deck_assets::direct(root)?;
        let root = root.canonicalize()?;
        let mut result = Self {
            root,
            files: BTreeMap::new(),
            total: 0,
        };
        let authority = result.file(SOURCE, 128 * 1024)?;
        let authority = std::str::from_utf8(&authority).map_err(invalid)?;
        if hash(authority.replace("\r\n", "\n")) != SOURCE_PIN {
            return Err(invalid("complete original webext identity generator changed; review its entire closure/erasure/output recipe"));
        }
        Ok(result)
    }
    pub fn file(&mut self, relative: &str, limit: u64) -> io::Result<Vec<u8>> {
        let path = join(&self.root, relative)?;
        let bytes = read(&path, limit)?
            .ok_or_else(|| invalid(format!("webext identity input missing: {relative}")))?;
        if let Some(old) = self.files.get(relative) {
            if bytes != *old {
                return Err(invalid("webext identity input changed during generation"));
            }
            return Ok(bytes);
        }
        self.total = self
            .total
            .checked_add(bytes.len())
            .ok_or_else(|| invalid("webext identity input byte overflow"))?;
        if self.total > MAX_TOTAL || self.files.len() >= 128 {
            return Err(invalid(
                "webext identity closure exceeds its bounded input budget",
            ));
        }
        self.files.insert(relative.into(), bytes.clone());
        Ok(bytes)
    }
    pub fn verify(&self) -> io::Result<()> {
        for (name, before) in &self.files {
            let current = read(&join(&self.root, name)?, MAX_FILE)?
                .ok_or_else(|| invalid("webext identity input disappeared"))?;
            if &current != before {
                return Err(invalid(format!("webext identity input changed: {name}")));
            }
        }
        Ok(())
    }
    pub fn receipts(&self) -> Vec<Receipt> {
        self.files
            .iter()
            .map(|(path, bytes)| Receipt {
                path: path.clone(),
                bytes: bytes.len(),
                sha256: hash(bytes),
            })
            .collect()
    }
    #[cfg(test)]
    pub fn authority(&self) -> &str {
        std::str::from_utf8(&self.files[SOURCE]).expect("authority admitted as UTF-8")
    }
    #[cfg(test)]
    pub fn vectors(&self) -> BTreeMap<String, String> {
        self.files
            .iter()
            .map(|(name, bytes)| {
                (
                    format!("/repo/{name}"),
                    String::from_utf8(bytes.clone()).expect("fixture source UTF-8"),
                )
            })
            .collect()
    }
}
pub fn join(root: &Path, relative: &str) -> io::Result<PathBuf> {
    let mut p = root.to_path_buf();
    for part in relative.split('/') {
        if part.is_empty() || matches!(part, "." | "..") || part.contains(['\\', ':', '\0']) {
            return Err(invalid("unsafe identity input path"));
        }
        p.push(part);
    }
    Ok(p)
}
pub fn source_name(name: &str) -> io::Result<()> {
    let stem = name
        .strip_suffix(".ts")
        .ok_or_else(|| invalid("kernel closure source must end in .ts"))?;
    if stem.is_empty()
        || !stem
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    {
        return Err(invalid("unsafe kernel closure source name"));
    }
    Ok(())
}
fn directory(path: &Path) -> io::Result<Option<(DirectoryIdentity, Vec<String>)>> {
    match crate::deck_assets::direct(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        result => result?,
    }
    let (_held, id) = directory_identity(path)?;
    let mut names = vec![];
    for entry in fs::read_dir(path)? {
        let entry = entry?;
        crate::deck_assets::direct(&entry.path())?;
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| invalid("identity generated filename must be UTF-8"))?;
        if !entry.file_type()?.is_file() || name.contains(['/', '\\', ':', '\0']) {
            return Err(invalid(
                "generated identity directory must contain direct regular files only",
            ));
        }
        names.push(name);
        if names.len() > 128 {
            return Err(invalid("too many generated identity files"));
        }
    }
    names.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
    if directory_identity(path)?.1 != id {
        return Err(invalid(
            "generated identity directory changed during enumeration",
        ));
    }
    Ok(Some((id, names)))
}
pub struct Generated {
    path: PathBuf,
    state: Option<(DirectoryIdentity, Vec<String>)>,
    pub bytes: BTreeMap<String, Option<Vec<u8>>>,
}
impl Generated {
    pub fn capture(root: &Path, names: impl Iterator<Item = String>) -> io::Result<Self> {
        let path = join(root, "home/webext/src/id/gen")?;
        let state = directory(&path)?;
        let mut bytes = BTreeMap::new();
        for name in names {
            bytes.insert(name.clone(), read(&path.join(&name), MAX_FILE)?);
        }
        let result = Self { path, state, bytes };
        result.verify()?;
        Ok(result)
    }
    pub fn extras(&self, names: &std::collections::BTreeSet<String>) -> Vec<String> {
        self.state.as_ref().map_or_else(Vec::new, |(_, all)| {
            all.iter()
                .filter(|name| !names.contains(*name))
                .cloned()
                .collect()
        })
    }
    pub fn verify(&self) -> io::Result<()> {
        if directory(&self.path)? != self.state {
            return Err(invalid(
                "generated identity directory membership or identity changed",
            ));
        }
        for (name, before) in &self.bytes {
            if read(&self.path.join(name), MAX_FILE)? != *before {
                return Err(invalid("generated identity bytes changed during check"));
            }
        }
        Ok(())
    }
}
