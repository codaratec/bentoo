// SPDX-License-Identifier: MIT
//! Shared by build.rs and the running CLI. Bind this executable to the actual
//! builder source, instead of allowing an old executable to attest new code.
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::{Path, PathBuf},
};
fn walk(dir: &Path, out: &mut Vec<PathBuf>) -> io::Result<()> {
    for e in fs::read_dir(dir)? {
        let e = e?;
        if e.file_type()?.is_symlink() {
            return Err(io::Error::other("builder source links are unsupported"));
        }
        if e.file_type()?.is_dir() {
            walk(&e.path(), out)?;
        } else {
            out.push(e.path());
        }
    }
    Ok(())
}
pub fn fingerprint(root: &Path) -> io::Result<String> {
    let mut paths = vec![];
    walk(&root.join("src"), &mut paths)?;
    paths.extend(
        [
            "Cargo.toml",
            "Cargo.lock",
            "native-tools.lock.json",
            "worker-tools.lock.json",
            "browser-assets.d.ts",
            "build.rs",
            "recipe_hash.rs",
        ]
        .map(|s| root.join(s)),
    );
    paths.sort();
    let mut hash = Sha256::new();
    for path in paths {
        let name = path
            .strip_prefix(root)
            .map_err(io::Error::other)?
            .to_string_lossy()
            .replace('\\', "/");
        hash.update(name.as_bytes());
        hash.update(b"\0");
        let bytes = fs::read(path)?;
        hash.update((bytes.len() as u64).to_be_bytes());
        hash.update(bytes);
    }
    Ok(format!("{:x}", hash.finalize()))
}
