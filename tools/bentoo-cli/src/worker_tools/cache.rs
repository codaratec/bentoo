// SPDX-License-Identifier: MIT
use super::*;
use std::{
    collections::BTreeSet,
    fs::{self, OpenOptions},
    io::Write,
};

fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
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
fn owner(path: &Path) -> io::Result<Vec<u8>> {
    let bytes = read(&path.join(OWNER), 256)?;
    if bytes.len() != 32 || !bytes.iter().all(|b| b.is_ascii_hexdigit()) {
        return Err(invalid(
            "workerd bundle ownership marker has an unexpected shape",
        ));
    }
    Ok(bytes)
}
fn receipt(
    profile: &Profile,
    lock: &Lock,
    bytes: &[u8],
    owner: &[u8],
    files: BTreeMap<String, Member>,
) -> io::Result<ToolReceipt> {
    Ok(ToolReceipt {
        schema: "bentoo/native-workerd-cache/1".into(),
        package: profile.name.clone(),
        version: lock.version.clone(),
        runtime_date: lock.runtime_date.clone(),
        platform: profile.platform.clone(),
        source_url: profile.url.clone(),
        integrity: profile.integrity.clone(),
        archive_bytes: bytes.len() as u64,
        archive_sha256: hash(bytes),
        executable_sha256: files
            .get(&profile.executable)
            .ok_or_else(|| invalid("workerd source archive omitted the declared executable"))?
            .sha256
            .clone(),
        lock_normalized_sha256: hash(normalized(LOCK)?),
        owner_sha256: hash(owner),
        files,
    })
}
fn tree(directory: &Path, profile: &Profile) -> io::Result<()> {
    let mut expected = BTreeSet::from([
        SOURCE.to_string(),
        RECEIPT.to_string(),
        OWNER.to_string(),
        "package.json".to_string(),
        "README.md".to_string(),
        "bin".to_string(),
    ]);
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| invalid("workerd cache filename is not Unicode"))?;
        if !expected.remove(&name) {
            return Err(invalid("workerd cache contains an unknown/duplicate entry"));
        }
        crate::deck_assets::direct(&entry.path())?;
        let metadata = fs::symlink_metadata(entry.path())?;
        if name == "bin" {
            if !metadata.is_dir() {
                return Err(invalid("workerd bin is not a direct directory"));
            }
            let mut bin = fs::read_dir(entry.path())?;
            let image = bin
                .next()
                .ok_or_else(|| invalid("workerd executable directory is empty"))??;
            if bin.next().is_some()
                || image.file_name() != Path::new(&profile.executable).file_name().unwrap()
            {
                return Err(invalid(
                    "workerd bin directory has an unexpected member set",
                ));
            }
            crate::deck_assets::direct(&image.path())?;
            if !fs::symlink_metadata(image.path())?.is_file() {
                return Err(invalid("workerd native executable is not a regular file"));
            }
        } else if !metadata.is_file() {
            return Err(invalid("workerd cache contains a nonregular input"));
        }
    }
    if !expected.is_empty() {
        return Err(invalid("workerd cache member set is incomplete"));
    }
    Ok(())
}
pub(super) fn verify(directory: &Path, profile: &Profile, lock: &Lock) -> io::Result<ToolReceipt> {
    let held = crate::native_file_ops::hold_directory(directory)?;
    held.check()?;
    tree(held.path(), profile)?;
    let source = read(&held.path().join(SOURCE), ARCHIVE_LIMIT as u64)?;
    let files = archive::inspect(&source, profile, None)?;
    for (name, expected) in &files {
        let path = held.path().join(name);
        let bytes = read(
            &path,
            if name == &profile.executable {
                FILE_LIMIT
            } else {
                64 * 1024
            },
        )?;
        if bytes.len() as u64 != expected.bytes || hash(&bytes) != expected.sha256 {
            return Err(invalid(
                "installed workerd package bytes differ from the SRI-verified archive",
            ));
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if fs::metadata(&path)?.permissions().mode() & 0o777 != expected.installed_mode.unwrap()
            {
                return Err(invalid("workerd installed executable/data mode changed"));
            }
        }
    }
    let actual = receipt(profile, lock, &source, &owner(held.path())?, files)?;
    let stored: ToolReceipt = serde_json::from_slice(&read(&held.path().join(RECEIPT), 64 * 1024)?)
        .map_err(|_| invalid("workerd cache receipt is not admitted JSON"))?;
    if stored != actual {
        return Err(invalid(
            "workerd cache receipt differs from independently derived archive evidence",
        ));
    }
    held.check()?;
    Ok(actual)
}
pub(super) fn install(
    root: &Path,
    parent: &crate::native_file_ops::HeldDirectory,
    destination: &Path,
    profile: &Profile,
    lock_data: &Lock,
    bytes: &[u8],
) -> io::Result<()> {
    parent.check()?;
    let stage = crate::deck_assets::owned_stage(parent.path())?;
    let files = archive::inspect(bytes, profile, Some(&stage.path))?;
    write(&stage.path.join(SOURCE), bytes)?;
    let receipt = receipt(profile, lock_data, bytes, &owner(&stage.path)?, files)?;
    write(
        &stage.path.join(RECEIPT),
        &serde_json::to_vec_pretty(&receipt).map_err(invalid)?,
    )?;
    // Verify the complete staged bundle before atomically publishing a new
    // path. Do not hold child no-delete handles across the directory rename.
    verify(&stage.path, profile, lock_data)?;
    super::lock(root)?;
    parent.check()?;
    stage.owned()?;
    match stage.publish(destination) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
            verify(destination, profile, lock_data)?;
            Ok(())
        }
        Err(error) => Err(error),
    }
}
