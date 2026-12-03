// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Actual, bounded source snapshots. Receipts describe bytes that the compiler
//! consumes, including the optional absence of the kernel's public key module.
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::{Component, Path, PathBuf},
};
pub const AUTHORITIES: [(&str, &str); 7] = [
    (
        "home/web/build.mjs",
        "6dfa3788a31ea256e1656d2b15cc36c11c3d9e093860789d8f50c81dc0db03b6",
    ),
    (
        "home/web/offline.mjs",
        "d2812f38420737dd83fe53a124e0136490e1ecb366712d9dc8e68198d0635498",
    ),
    (
        "scripts/lib/id-origins.mjs",
        "e3a4425850a6bb7b316ffeba2ea5c1438b632f488cd709ec6c88c68acdfd9c4b",
    ),
    (
        "scripts/lib/directory-keys-pin.mjs",
        "8645e113dbe8f6ebec85e46207e471880ac5b0861ab9bf88a21c94344603071e",
    ),
    (
        "home/web/src/verify.ts",
        "006da5ea5262d2c820e5449f5f532342539d3b1a3a1f2f47c493645cd165ac75",
    ),
    (
        "home/webext/src/release.js",
        "b9288d0c28e679394d6d4ae776d2a3f06c01b247931562f7c692844aac980c37",
    ),
    (
        "kernel/src/gate1.ts",
        "c4433f6787235d0c4b0debe28a81aebc19372e891b5bd09b233c9506b4d35c0c",
    ),
];
pub const PACKAGE_LOCK_HASH: &str =
    "26233d076348fee7823a8411828bc73cf56e47ecde6540d64b52335279356bc7";
pub const DIRECTORY_MODULE: &str = "kernel/src/directory-keys.ts";
pub const HTML_TEMPLATES: [&str; 3] = [
    "home/web/library.html",
    "home/web/frame.html",
    "home/web/identity.html",
];
pub fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}
pub fn hash(bytes: impl AsRef<[u8]>) -> String {
    format!("{:x}", Sha256::digest(bytes.as_ref()))
}
pub fn linked(meta: &fs::Metadata) -> bool {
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
pub fn direct(path: &Path) -> io::Result<()> {
    crate::deck_assets::direct(path)
}
pub fn read(path: &Path, limit: u64) -> io::Result<Vec<u8>> {
    crate::home_web_serve::read_verified_file(path, limit)?
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "home build input missing"))
}
pub fn text(bytes: &[u8]) -> io::Result<String> {
    String::from_utf8(bytes.to_vec()).map_err(invalid)
}
pub fn canonical_template(bytes: &[u8]) -> io::Result<String> {
    let s = text(bytes)?.replace("\r\n", "\n");
    if s.contains('\r') {
        return Err(invalid(
            "home HTML templates must not contain lone carriage returns",
        ));
    }
    Ok(s)
}
#[derive(Clone, Serialize)]
pub struct InputReceipt {
    pub path: String,
    pub bytes: u64,
    pub sha256: String,
    pub canonical_lf: bool,
}
#[derive(Clone)]
pub struct Snapshot {
    pub root: PathBuf,
    pub files: BTreeMap<String, Vec<u8>>,
    pub absent: BTreeSet<String>,
    // Every immediate name and kind is evidence, including ignored entries.
    // An insertion can change extension/package resolution without touching an
    // existing compiler input, so byte receipts alone do not close the graph.
    directories: BTreeMap<String, Vec<(String, u8)>>,
    ambient_absent: Vec<PathBuf>,
}
impl Snapshot {
    pub fn capture(root: &Path) -> io::Result<Self> {
        direct(root)?;
        let mut s = Self {
            root: root.to_path_buf(),
            files: BTreeMap::new(),
            absent: BTreeSet::new(),
            directories: BTreeMap::new(),
            ambient_absent: absent_ancestors(root.parent())?,
        };
        for (path, want) in AUTHORITIES {
            let b = s.take(path, 512 * 1024)?;
            if hash(text(&b)?.replace("\r\n", "\n")) != want {
                return Err(invalid(format!(
                    "original home builder authority changed: {path}"
                )));
            }
        }
        let lock = s.take("slides/package-lock.json", 8 * 1024 * 1024)?;
        if hash(text(&lock)?.replace("\r\n", "\n")) != PACKAGE_LOCK_HASH {
            return Err(invalid("home builder's reviewed native compiler lock changed; re-prove compiler/output parity"));
        }
        s.take("tools/bentoo-cli/native-tools.lock.json", 1024 * 1024)?;
        for dir in ["home/web/src", "home/webext/src", "kernel/src"] {
            s.walk(dir)?;
        }
        for dir in ["", "home", "home/web", "home/webext", "kernel"] {
            for name in ["package.json", "tsconfig.json"] {
                let path = if dir.is_empty() {
                    name.to_string()
                } else {
                    format!("{dir}/{name}")
                };
                match fs::symlink_metadata(root.join(&path)) {
                    Ok(_) => {
                        s.take(&path, 4 * 1024 * 1024)?;
                    }
                    Err(e) if e.kind() == io::ErrorKind::NotFound => {
                        direct(root.join(&path).parent().unwrap())?;
                        s.absent.insert(path);
                    }
                    Err(e) => return Err(e),
                }
            }
        }
        for p in HTML_TEMPLATES {
            s.take(p, 4 * 1024 * 1024)?;
            canonical_template(&s.files[p])?;
        }
        for p in [
            "home/web/manifest.webmanifest",
            "home/web/icons/icon-192.png",
            "home/web/icons/icon-512.png",
        ] {
            s.take(p, 4 * 1024 * 1024)?;
        }
        if !s.files.contains_key(DIRECTORY_MODULE) {
            match fs::symlink_metadata(root.join(DIRECTORY_MODULE)) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => {
                    direct(&root.join("kernel/src"))?;
                    s.absent.insert(DIRECTORY_MODULE.into());
                }
                Err(e) => return Err(e),
                Ok(_) => {
                    s.take(DIRECTORY_MODULE, 1024 * 1024)?;
                }
            }
        }
        if s.files.len() > 4096 || s.files.values().map(Vec::len).sum::<usize>() > 96 * 1024 * 1024
        {
            return Err(invalid("home source snapshot exceeds its budget"));
        }
        s.recheck_directories()?;
        Ok(s)
    }
    fn walk(&mut self, relative: &str) -> io::Result<()> {
        let dir = self.root.join(relative);
        direct(&dir)?;
        let before = directory_manifest(&dir)?;
        let mut entries = fs::read_dir(&dir)?.collect::<Result<Vec<_>, _>>()?;
        entries.sort_by_key(|e| e.file_name());
        for entry in entries {
            let name = entry
                .file_name()
                .into_string()
                .map_err(|_| invalid("non-UTF8 home source filename"))?;
            if name.starts_with('.') || matches!(name.as_str(), "node_modules" | "dist" | "target")
            {
                continue;
            }
            let path = format!("{relative}/{name}");
            let meta = fs::symlink_metadata(entry.path())?;
            if linked(&meta) {
                return Err(invalid(format!("linked home source: {path}")));
            }
            if meta.is_dir() {
                self.walk(&path)?;
            } else if meta.is_file() {
                self.take(&path, 8 * 1024 * 1024)?;
            } else {
                return Err(invalid("special file in home source snapshot"));
            }
            if self.files.len() > 4096 {
                return Err(invalid("too many home source files"));
            }
        }
        if directory_manifest(&dir)? != before {
            return Err(invalid("home source directory changed during capture"));
        }
        self.directories.insert(relative.into(), before);
        Ok(())
    }
    pub fn take(&mut self, path: &str, limit: u64) -> io::Result<Vec<u8>> {
        if let Some(b) = self.files.get(path) {
            return Ok(b.clone());
        }
        if Path::new(path).is_absolute()
            || Path::new(path)
                .components()
                .any(|c| !matches!(c, Component::Normal(_)))
        {
            return Err(invalid("unsafe repository-relative home source path"));
        }
        let b = read(&self.root.join(path), limit)?;
        self.files.insert(path.into(), b.clone());
        Ok(b)
    }
    pub fn source(&self, path: &str) -> io::Result<String> {
        text(
            self.files
                .get(path)
                .ok_or_else(|| invalid(format!("missing home snapshot input: {path}")))?,
        )
    }
    pub fn template(&self, path: &str) -> io::Result<String> {
        canonical_template(
            self.files
                .get(path)
                .ok_or_else(|| invalid("missing home HTML template"))?,
        )
    }
    pub fn receipts(&self) -> Vec<InputReceipt> {
        self.files
            .iter()
            .map(|(path, b)| InputReceipt {
                path: path.clone(),
                bytes: b.len() as u64,
                sha256: hash(b),
                canonical_lf: HTML_TEMPLATES.contains(&path.as_str()),
            })
            .collect()
    }
    pub fn recheck(&self) -> io::Result<()> {
        recheck_absent(&self.ambient_absent)?;
        self.recheck_directories()?;
        for (path, b) in &self.files {
            if hash(read(&self.root.join(path), 96 * 1024 * 1024)?) != hash(b) {
                return Err(invalid(format!(
                    "home source changed while building: {path}"
                )));
            }
        }
        for path in &self.absent {
            direct(self.root.join(path).parent().unwrap())?;
            match fs::symlink_metadata(self.root.join(path)) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                _ => {
                    return Err(invalid(format!(
                        "missing home source appeared while building: {path}"
                    )))
                }
            }
        }
        self.recheck_directories()?;
        Ok(())
    }
    fn recheck_directories(&self) -> io::Result<()> {
        for (relative, expected) in &self.directories {
            if directory_manifest(&self.root.join(relative))? != *expected {
                return Err(invalid(format!(
                    "home source directory membership changed: {relative}"
                )));
            }
        }
        Ok(())
    }
    pub fn write_sources(
        &self,
        target: &Path,
        brand: bool,
    ) -> io::Result<BTreeMap<PathBuf, String>> {
        let mut staged = BTreeMap::new();
        for (path, b) in &self.files {
            let ancestor_config = path.ends_with("/package.json")
                || path.ends_with("/tsconfig.json")
                || path == "package.json"
                || path == "tsconfig.json";
            if !(ancestor_config
                || path.starts_with("home/web/src/")
                || path.starts_with("home/webext/src/")
                || path.starts_with("kernel/src/")
                || path == "scripts/lib/id-origins.mjs")
            {
                continue;
            }
            let mut b = b.clone();
            if brand && path == "home/web/src/verify.ts" {
                let mut s = text(&b)?;
                for app in ["slides", "spaces", "dash", "type"] {
                    let old = format!("name: 'bento/{app}'");
                    if s.matches(&old).count() != 1 {
                        return Err(invalid("reviewed home app display label changed"));
                    }
                    s = s.replacen(&old, &format!("name: 'bentoo/{app}'"), 1);
                }
                let old = "the document block is not a Bento data block";
                if s.matches(old).count() != 1 {
                    return Err(invalid("reviewed home data-block diagnostic changed"));
                }
                s = s.replacen(old, "the document block is not a bentoo data block", 1);
                b = s.into_bytes();
            }
            let out = target.join(path);
            fs::create_dir_all(out.parent().unwrap())?;
            fs::write(&out, &b)?;
            staged.insert(out, hash(b));
        }
        Ok(staged)
    }
}
/// esbuild can discover ancestor configs without listing them as graph inputs.
/// Ancestors outside the captured repository are deliberately unsupported,
/// rather than silently changing module/class semantics from ambient files.
pub fn absent_ancestors(mut parent: Option<&Path>) -> io::Result<Vec<PathBuf>> {
    let mut absent = Vec::new();
    while let Some(dir) = parent {
        direct(dir)?;
        for name in ["package.json", "tsconfig.json"] {
            let path = dir.join(name);
            match fs::symlink_metadata(&path){Err(e)if e.kind()==io::ErrorKind::NotFound=>absent.push(path),Err(e)=>return Err(e),Ok(_)=>return Err(invalid("home compiler refuses ambient ancestor package/tsconfig files outside its captured source tree"))}
        }
        parent = dir.parent();
    }
    Ok(absent)
}
pub fn recheck_absent(paths: &[PathBuf]) -> io::Result<()> {
    for path in paths {
        direct(path.parent().unwrap())?;
        if !matches!(fs::symlink_metadata(path),Err(e)if e.kind()==io::ErrorKind::NotFound) {
            return Err(invalid(
                "ambient compiler configuration appeared while building",
            ));
        }
    }
    Ok(())
}
fn directory_manifest(path: &Path) -> io::Result<Vec<(String, u8)>> {
    direct(path)?;
    let mut entries = Vec::new();
    for entry in fs::read_dir(path)? {
        let entry = entry?;
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| invalid("non-UTF8 home source filename"))?;
        let meta = fs::symlink_metadata(entry.path())?;
        let kind = if linked(&meta) {
            3
        } else if meta.is_dir() {
            1
        } else if meta.is_file() {
            2
        } else {
            4
        };
        entries.push((name, kind));
        if entries.len() > 4096 {
            return Err(invalid(
                "home source directory exceeds its membership budget",
            ));
        }
    }
    entries.sort();
    Ok(entries)
}
#[cfg(test)]
pub fn test_directory_manifest(path: &Path) -> io::Result<Vec<(String, u8)>> {
    directory_manifest(path)
}
#[cfg(test)]
pub fn test_tree(root: &Path) -> io::Result<Snapshot> {
    let mut s = Snapshot {
        root: root.to_path_buf(),
        files: BTreeMap::new(),
        absent: BTreeSet::new(),
        directories: BTreeMap::new(),
        ambient_absent: vec![],
    };
    s.walk("source")?;
    Ok(s)
}
