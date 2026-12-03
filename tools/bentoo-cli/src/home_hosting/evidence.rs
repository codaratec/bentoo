// SPDX-License-Identifier: MIT
use super::*;
use crate::home_signing::InputSnapshot;
use std::fs;
pub(super) struct ReadSet {
    pub snapshot: InputSnapshot,
    missing: BTreeSet<PathBuf>,
    directories: BTreeSet<PathBuf>,
}
impl ReadSet {
    pub fn new(root: &Path) -> io::Result<Self> {
        let mut out = Self {
            snapshot: InputSnapshot::new(),
            missing: BTreeSet::new(),
            directories: BTreeSet::new(),
        };
        for (name, pin) in [
            (
                "scripts/check-home-web-hosting.mjs",
                "311803e571c4e506ef8752ed83135ad9d6736777487217a694cbc70675771167",
            ),
            (
                "scripts/check-id-hosting.mjs",
                "815b28cc8441f296f9f02a15d8bb6c614582d62c65197b9fd3db407dd9066392",
            ),
            (
                "scripts/lib/id-hosting-rules.mjs",
                "f980f8850330c0acd51bb0bb2d65c4ac34124a1e9306b8e23b71c61e54ad960c",
            ),
            (
                "home/web/serve.mjs",
                "ba19ca6d54e1bc4f8cf19ff60b7ec0ef1460c4e7137be88a5c49ee062ad8c013",
            ),
        ] {
            if hash(
                out.text(&root.join(name), 1024 * 1024)?
                    .replace("\r\n", "\n"),
            ) != pin
            {
                return Err(invalid(format!(
                    "complete original hosting authority changed: {name}"
                )));
            }
        }
        Ok(out)
    }
    pub fn text(&mut self, path: &Path, limit: u64) -> io::Result<String> {
        self.snapshot.text(path, limit)
    }
    pub fn directory(&mut self, path: &Path) -> io::Result<Vec<(String, bool)>> {
        let path = crate::deck_assets::checked_direct_path(path)?;
        if self.directories.insert(path.clone()) {
            self.snapshot.directory(&path)?;
        }
        let mut entries = vec![];
        for entry in fs::read_dir(&path)? {
            let entry = entry?;
            crate::deck_assets::direct(&entry.path())?;
            let meta = fs::symlink_metadata(entry.path())?;
            if !meta.is_file() && !meta.is_dir() {
                return Err(invalid("hosting input contains a nonregular entry"));
            }
            let name = entry
                .file_name()
                .into_string()
                .map_err(|_| invalid("hosting input filename is not UTF-8"))?;
            entries.push((name, meta.is_dir()));
            if entries.len() > 8192 {
                return Err(invalid("hosting directory entry budget exceeded"));
            }
        }
        // Node/libuv fs_scandir uses UTF-8 strcmp on Unix and native Windows
        // enumeration order on Windows (same reviewed source-file driver rule).
        #[cfg(unix)]
        entries.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));
        Ok(entries)
    }
    pub fn exists(&mut self, path: &Path) -> io::Result<bool> {
        let path = crate::native_file_ops::normalized_file_path(path)?;
        match fs::symlink_metadata(&path) {
            Ok(_) => {
                crate::deck_assets::direct(&path)?;
                if let Some(parent) = path.parent() {
                    self.directory(parent)?;
                }
                Ok(true)
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                self.missing.insert(path.clone());
                let mut parent = path.parent();
                while let Some(p) = parent {
                    match fs::symlink_metadata(p) {
                        Ok(_) => {
                            self.directory(p)?;
                            break;
                        }
                        Err(e) if e.kind() == io::ErrorKind::NotFound => parent = p.parent(),
                        Err(e) => return Err(e),
                    }
                }
                Ok(false)
            }
            Err(e) => Err(e),
        }
    }
    pub fn verify(&self) -> io::Result<()> {
        self.snapshot.verify()?;
        for p in &self.missing {
            match fs::symlink_metadata(p) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(e),
                Ok(_) => return Err(invalid("a missing hosting input appeared during the check")),
            }
        }
        Ok(())
    }
}
pub(super) fn absolute(value: &str) -> io::Result<PathBuf> {
    let p = PathBuf::from(value);
    if value == "." {
        return std::env::current_dir();
    }
    Ok(if p.is_absolute() {
        p
    } else {
        std::env::current_dir()?.join(p)
    })
}
