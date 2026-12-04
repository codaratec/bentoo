// SPDX-License-Identifier: MIT
use super::*;
use crate::native_file_ops::{self, FileIdentity, HeldDirectory, PinnedLock};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
};

const LOCK: &str = ".bentoo-archive-pull.lock";
const OWNER: &str = ".bentoo-archive-pull.owner.json";
const PENDING: &str = ".bentoo-archive-pull.pending.json";
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Owner {
    schema: String,
    lock_identity: FileIdentity,
}
pub(super) struct Store {
    directory: HeldDirectory,
    lock: PinnedLock,
    pub initial_names: BTreeSet<String>,
}
pub(super) struct WriteRequest<'a> {
    pub root: &'a Path,
    pub name: &'a str,
    pub bytes: &'a [u8],
    pub prior: Option<&'a [u8]>,
    pub backup: Option<&'a Path>,
    pub protected_key: &'a Path,
}
fn create(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}
fn sync(directory: &HeldDirectory) -> io::Result<()> {
    directory.check()?;
    #[cfg(target_os = "linux")]
    directory.handle().sync_all()?;
    Ok(())
}
fn direct_file(path: &Path) -> io::Result<()> {
    let metadata = fs::symlink_metadata(path)?;
    #[cfg(windows)]
    let reparse = {
        use std::os::windows::fs::MetadataExt;
        metadata.file_attributes() & 0x400 != 0
    };
    #[cfg(not(windows))]
    let reparse = false;
    if !metadata.is_file() || metadata.file_type().is_symlink() || reparse {
        return Err(invalid(
            "archive output contains a link/reparse point or nonregular entry",
        ));
    }
    Ok(())
}
pub(super) fn local_name(key: &str) -> io::Result<String> {
    let name = key
        .strip_prefix("archives/")
        .ok_or_else(|| invalid("daemon archive key lacks the reviewed archives/ prefix"))?;
    if name.is_empty()
        || name.len() > 240
        || !name.as_bytes()[0].is_ascii_alphanumeric()
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
        || name.ends_with('.')
    {
        return Err(invalid("daemon archive key is not a portable single ASCII filename; no URL/path controls are admitted"));
    }
    let stem = name.split('.').next().unwrap().to_ascii_uppercase();
    if matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ["COM", "LPT"].iter().any(|prefix| {
            stem.strip_prefix(prefix).is_some_and(|suffix| {
                matches!(suffix, "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9")
            })
        })
    {
        return Err(invalid("daemon archive filename is a reserved device name"));
    }
    Ok(name.into())
}
impl Store {
    pub fn open(path: &Path, key_path: &Path, key_id: &FileIdentity) -> io::Result<Self> {
        let directory = crate::artifact_output::ensure_directory(path)?;
        let lock_path = directory.path().join(LOCK);
        let created = match create(&lock_path, b"") {
            Ok(()) => true,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => false,
            Err(e) => return Err(e),
        };
        direct_file(&lock_path)?;
        let (_held, id) = native_file_ops::file_identity(&lock_path)?;
        if &id == key_id || native_file_ops::file_link_count(&lock_path)? != 1 {
            return Err(invalid("archive lock aliases a protected or foreign file"));
        }
        let lock = native_file_ops::open_pinned_lock(&lock_path, &id)?;
        let owner_path = directory.path().join(OWNER);
        if created {
            let owner = Owner {
                schema: "bentoo/guestbook-archive-output/1".into(),
                lock_identity: id.clone(),
            };
            create(&owner_path, &serde_json::to_vec(&owner)?)?;
            sync(&directory)?;
        }
        direct_file(&owner_path)?;
        if native_file_ops::file_identity(&owner_path)?.1 == *key_id {
            return Err(invalid(
                "archive ownership file aliases the explicit admin key",
            ));
        }
        let owner_bytes = crate::home_web_serve::read_verified_file(&owner_path, 4096)?
            .ok_or_else(|| {
                invalid("archive ownership record missing; no unknown lock is adopted")
            })?;
        let owner: Owner = serde_json::from_slice(&owner_bytes)
            .map_err(|_| invalid("invalid archive ownership record"))?;
        if owner.schema != "bentoo/guestbook-archive-output/1" || owner.lock_identity != id {
            return Err(invalid("archive lock ownership identity changed"));
        }
        match fs::symlink_metadata(directory.path().join(PENDING)) {
            Ok(_) => return Err(invalid("archive has an unresolved local write intent; retained target/evidence require explicit review before another pull")),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {},
            Err(error) => return Err(error),
        }
        let mut names = BTreeSet::new();
        for entry in fs::read_dir(directory.path())? {
            let entry = entry?;
            let name = entry
                .file_name()
                .into_string()
                .map_err(|_| invalid("non-UTF8 archive output name"))?;
            direct_file(&entry.path())?;
            let (_held, identity) = native_file_ops::file_identity(&entry.path())?;
            if identity == *key_id || entry.path() == key_path {
                return Err(invalid(
                    "archive output contains an alias of the explicit admin key",
                ));
            }
            if !names.insert(name) || names.len() > 50_000 {
                return Err(invalid("archive output filename budget/collision exceeded"));
            }
        }
        let result = Self {
            directory,
            lock,
            initial_names: names,
        };
        result.check()?;
        Ok(result)
    }
    pub fn check(&self) -> io::Result<()> {
        self.directory.check()?;
        self.lock.check()
    }
    pub fn path(&self, name: &str) -> PathBuf {
        self.directory.path().join(name)
    }
    pub fn identity(&self, name: &str) -> io::Result<FileIdentity> {
        direct_file(&self.path(name))?;
        Ok(native_file_ops::file_identity(&self.path(name))?.1)
    }
    pub fn require_identity(&self, name: &str, expected: &FileIdentity) -> io::Result<()> {
        if self.identity(name)? != *expected {
            return Err(invalid(
                "new archive was replaced by another file object during this pull",
            ));
        }
        Ok(())
    }
    pub fn protect(&self, name: &str, protected: &FileIdentity) -> io::Result<()> {
        match fs::symlink_metadata(self.path(name)) {
            Ok(_) => {
                if self.identity(name)? == *protected {
                    return Err(invalid(
                        "archive destination aliases the explicit admin key",
                    ));
                }
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
        Ok(())
    }
    pub fn total(&self) -> io::Result<usize> {
        self.check()?;
        let mut count = 0;
        for entry in fs::read_dir(self.directory.path())? {
            let entry = entry?;
            direct_file(&entry.path())?;
            let name = entry
                .file_name()
                .into_string()
                .map_err(|_| invalid("non-UTF8 archive output name"))?;
            count += usize::from(name.ends_with(".bento.html"));
        }
        self.check()?;
        Ok(count)
    }
    pub fn write(
        &self,
        request: WriteRequest<'_>,
        before_commit: &mut dyn FnMut() -> io::Result<()>,
    ) -> io::Result<Value> {
        let WriteRequest {
            root,
            name,
            bytes,
            prior,
            backup,
            protected_key,
        } = request;
        self.check()?;
        let marker = self.directory.path().join(PENDING);
        let intent = serde_json::to_vec(
            &json!({"schema":"bentoo/guestbook-archive-write/1","target":name,"newSha256":hash(bytes),"priorSha256":prior.map(hash),"automaticRecovery":false}),
        )?;
        create(&marker, &intent)?;
        sync(&self.directory)?;
        let (marker_held, marker_id) = native_file_ops::file_identity(&marker)?;
        let protected = [protected_key.to_owned()];
        let mut callback = || {
            self.check()?;
            marker_held.check()?;
            if crate::home_web_serve::read_verified_file(&marker, 4096)?.as_ref() != Some(&intent) {
                return Err(invalid("archive pending intent changed before mutation"));
            }
            before_commit()
        };
        let evidence = crate::artifact_output::write_artifact_unaliased(
            root,
            &self.path(name),
            bytes,
            prior,
            &protected,
            backup,
            &mut callback,
        )?;
        self.check()?;
        if crate::home_web_serve::read_verified_file(&self.path(name), BODY_LIMIT as u64)?
            .as_deref()
            != Some(bytes)
        {
            return Err(invalid(
                "archive output differs after write; retained intent/evidence require review",
            ));
        }
        marker_held.check()?;
        if native_file_ops::file_identity(&marker)?.1 != marker_id
            || crate::home_web_serve::read_verified_file(&marker, 4096)?.as_ref() != Some(&intent)
        {
            return Err(invalid("archive pending intent changed after mutation"));
        }
        fs::remove_file(&marker)?;
        sync(&self.directory)?;
        Ok(serde_json::to_value(evidence)?)
    }
}
