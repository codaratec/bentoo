// SPDX-License-Identifier: MIT
//! Source inventories remain immutable. All writes below target fresh owned
//! copies, and metadata replay is explicit rather than a checksum-copy claim.
use super::*;
use std::{
    fs::{File, FileTimes, OpenOptions},
    io::Write,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Metadata {
    pub bytes: u64,
    pub modified_seconds: i64,
    pub modified_nanos: u32,
    pub readonly: bool,
    pub unix_mode: Option<u32>,
    pub unix_uid: Option<u32>,
    pub unix_gid: Option<u32>,
}
impl Metadata {
    fn capture(path: &Path, directory: bool) -> io::Result<Self> {
        crate::deck_assets::direct(path)?;
        let metadata = fs::symlink_metadata(path)?;
        if metadata.file_type().is_symlink()
            || metadata.is_dir() != directory
            || (!directory && !metadata.is_file())
        {
            return Err(invalid("site metadata requires a direct regular object"));
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if metadata.file_attributes() & 0x400 != 0 {
                return Err(invalid("site metadata refuses reparse points"));
            }
        }
        let time = metadata.modified()?;
        let (seconds, nanos) = match time.duration_since(UNIX_EPOCH) {
            Ok(d) => (
                i64::try_from(d.as_secs()).map_err(invalid)?,
                d.subsec_nanos(),
            ),
            Err(e) => {
                let d = e.duration();
                let s = i64::try_from(d.as_secs()).map_err(invalid)?;
                if d.subsec_nanos() == 0 {
                    (-s, 0)
                } else {
                    (-s - 1, 1_000_000_000 - d.subsec_nanos())
                }
            }
        };
        #[cfg(unix)]
        let (mode, uid, gid) = {
            use std::os::unix::fs::MetadataExt;
            (
                Some(metadata.mode() & 0o7777),
                Some(metadata.uid()),
                Some(metadata.gid()),
            )
        };
        #[cfg(not(unix))]
        let (mode, uid, gid) = (None, None, None);
        if mode.is_some_and(|m| m & 0o7000 != 0) {
            return Err(invalid("site snapshots refuse special permission bits"));
        }
        Ok(Self {
            bytes: if directory { 0 } else { metadata.len() },
            modified_seconds: seconds,
            modified_nanos: nanos,
            readonly: metadata.permissions().readonly(),
            unix_mode: mode,
            unix_uid: uid,
            unix_gid: gid,
        })
    }
    fn time(&self) -> io::Result<SystemTime> {
        if self.modified_seconds >= 0 {
            UNIX_EPOCH.checked_add(Duration::new(
                self.modified_seconds as u64,
                self.modified_nanos,
            ))
        } else {
            let magnitude = self.modified_seconds.unsigned_abs();
            if self.modified_nanos == 0 {
                UNIX_EPOCH.checked_sub(Duration::from_secs(magnitude))
            } else {
                UNIX_EPOCH.checked_sub(Duration::new(
                    magnitude - 1,
                    1_000_000_000 - self.modified_nanos,
                ))
            }
        }
        .ok_or_else(|| invalid("site metadata timestamp is outside the OS range"))
    }
}
pub struct Tree {
    pub snapshot: crate::site_inventory::Snapshot,
    pub files: BTreeMap<String, (crate::site_inventory::FileEntry, Metadata)>,
    pub directories: BTreeMap<String, Metadata>,
}
pub fn path(root: &Path, relative: &str) -> io::Result<PathBuf> {
    let mut out = root.to_path_buf();
    if relative.is_empty() {
        return Ok(out);
    }
    for part in relative.split('/') {
        if part.is_empty() || matches!(part, "." | "..") || part.contains(['\\', ':', '\0']) {
            return Err(invalid("site path contains an unsafe component"));
        }
        out.push(part);
    }
    Ok(out)
}
fn normalized(relative: &str) -> io::Result<String> {
    #[cfg(windows)]
    let relative = relative.replace('\\', "/");
    #[cfg(not(windows))]
    let relative = relative.to_string();
    path(Path::new("/"), &relative)?;
    Ok(relative)
}
impl Tree {
    pub fn capture(directory: &Path) -> io::Result<Self> {
        let snapshot = crate::site_inventory::Snapshot::capture(directory)?;
        let mut files = BTreeMap::new();
        let mut directories = BTreeMap::new();
        for file in &snapshot.files {
            let key = normalized(&file.path)?;
            let meta = Metadata::capture(&path(&snapshot.root, &key)?, false)?;
            if meta.bytes != file.bytes {
                return Err(invalid("site file size changed while capturing metadata"));
            }
            if files.insert(key, (file.clone(), meta)).is_some() {
                return Err(invalid("site normalized paths collide"));
            }
        }
        for directory in &snapshot.directories {
            let key = normalized(&directory.path)?;
            directories.insert(
                key.clone(),
                Metadata::capture(&path(&snapshot.root, &key)?, true)?,
            );
        }
        let tree = Self {
            snapshot,
            files,
            directories,
        };
        tree.verify()?;
        Ok(tree)
    }
    pub fn verify(&self) -> io::Result<()> {
        self.snapshot.verify()?;
        for (key, (_, want)) in &self.files {
            if Metadata::capture(&path(&self.snapshot.root, key)?, false)? != *want {
                return Err(invalid("site file metadata changed during preparation"));
            }
        }
        for (key, want) in &self.directories {
            if Metadata::capture(&path(&self.snapshot.root, key)?, true)? != *want {
                return Err(invalid(
                    "site directory metadata changed during preparation",
                ));
            }
        }
        Ok(())
    }
    pub fn read(&self, key: &str) -> io::Result<Vec<u8>> {
        let (want, _) = self
            .files
            .get(key)
            .ok_or_else(|| invalid(format!("site file is not in captured inventory: {key}")))?;
        let bytes = read(&path(&self.snapshot.root, key)?, 512 << 20)?;
        if bytes.len() as u64 != want.bytes || hash(&bytes) != want.sha256 {
            return Err(invalid("site bytes differ from captured inventory"));
        }
        Ok(bytes)
    }
    pub fn text(&self, key: &str) -> io::Result<String> {
        Ok(String::from_utf8_lossy(&self.read(key)?).into_owned())
    }
    pub fn has(&self, key: &str) -> bool {
        self.files.contains_key(key) || self.directories.contains_key(key)
    }
    pub fn copy(&self, target: &Path) -> io::Result<()> {
        fs::create_dir(target)?;
        for key in self.directories.keys().filter(|s| !s.is_empty()) {
            fs::create_dir_all(path(target, key)?)?;
        }
        for (key, (_, meta)) in &self.files {
            write_new(&path(target, key)?, &self.read(key)?)?;
            apply_metadata(&path(target, key)?, meta, false)?;
        }
        let mut dirs = self.directories.iter().collect::<Vec<_>>();
        dirs.sort_by_key(|(p, _)| {
            std::cmp::Reverse(p.matches('/').count() + usize::from(!p.is_empty()))
        });
        for (key, meta) in dirs {
            apply_metadata(&path(target, key)?, meta, true)?;
        }
        self.verify()?;
        Ok(())
    }
    pub fn legacy_paths(&self) -> Vec<String> {
        self.snapshot.paths()
    }
}
pub fn write_new(path: &Path, content: &[u8]) -> io::Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| invalid("site output has no parent"))?;
    crate::deck_assets::direct(parent)?;
    let held = crate::native_file_ops::hold_directory(parent)?;
    held.check()?;
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(path)?;
    file.write_all(content)?;
    file.sync_all()?;
    held.check()
}
pub fn apply_metadata(path: &Path, meta: &Metadata, directory: bool) -> io::Result<()> {
    crate::deck_assets::direct(path)?;
    let mut options = OpenOptions::new();
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options
            .access_mode(0x100)
            .share_mode(7)
            .custom_flags(0x00200000 | if directory { 0x02000000 } else { 0 });
    }
    #[cfg(not(windows))]
    options.write(!directory).read(directory);
    let file = options.open(path)?;
    file.set_times(FileTimes::new().set_modified(meta.time()?))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        let actual = file.metadata()?;
        if Some(actual.uid()) != meta.unix_uid || Some(actual.gid()) != meta.unix_gid {
            return Err(invalid(
                "owned site replay refuses foreign owner/group metadata",
            ));
        }
        file.set_permissions(fs::Permissions::from_mode(
            meta.unix_mode.ok_or_else(|| invalid("missing Unix mode"))?,
        ))?;
    }
    #[cfg(not(unix))]
    {
        let mut permissions = file.metadata()?.permissions();
        permissions.set_readonly(meta.readonly);
        file.set_permissions(permissions)?;
    }
    Ok(())
}
