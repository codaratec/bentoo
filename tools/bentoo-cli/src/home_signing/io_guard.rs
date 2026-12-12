// SPDX-License-Identifier: MIT
use super::*;
use std::fs;
const AUTHORITIES: [(&str, &str); 7] = [
    (
        "scripts/sign-home-status.mjs",
        "c54650827315704f0184bdea0126f0ef2b924e24fd7e02ac88d398ffc1b42016",
    ),
    (
        "scripts/sign-home-web-served.mjs",
        "5cab363a8666fb05d22851cf441e78fdfe25bb2a684e4640aadb5cefef9923ed",
    ),
    (
        "scripts/lib/home-web-served.mjs",
        "161a98543ec08f778be96cf5305fcaa5470b23e6ff1e9265e3bc73681067deab",
    ),
    (
        "scripts/sign-payload.mjs",
        "6f2c66d694ed87cd5a4864a5acbb0746db31803bc46784b21976d63d01166104",
    ),
    (
        "kernel/src/gate1.ts",
        "c4433f6787235d0c4b0debe28a81aebc19372e891b5bd09b233c9506b4d35c0c",
    ),
    (
        "home/webext/src/tripwire-judge.js",
        "0dfdbfa79b4d0d5a5a2487dca016860508690010e0591a9ac2bd9773003a8b04",
    ),
    (
        "home/webext/src/release.js",
        "b9288d0c28e679394d6d4ae776d2a3f06c01b247931562f7c692844aac980c37",
    ),
    (
        "home/webext/src/release.js",
        "b9288d0c28e679394d6d4ae776d2a3f06c01b247931562f7c692844aac980c37",
    ),
];
#[derive(Debug, Serialize)]
pub struct Receipt {
    pub path: PathBuf,
    pub bytes: usize,
    pub sha256: String,
}
struct Frozen {
    path: PathBuf,
    bytes: Vec<u8>,
    limit: u64,
}
#[derive(PartialEq, Eq, Clone)]
struct DirEntry {
    name: String,
    directory: bool,
}
struct Directory {
    path: PathBuf,
    entries: Vec<DirEntry>,
    identity: crate::deck_assets::DirectoryIdentity,
}
pub(super) struct Inputs {
    files: BTreeMap<PathBuf, Frozen>,
    directories: Vec<Directory>,
    total: usize,
    entries: usize,
}
impl fmt::Debug for Inputs {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("InputSnapshots")
            .field("files", &self.files.len())
            .field("directories", &self.directories.len())
            .field("bytes", &self.total)
            .finish_non_exhaustive()
    }
}
impl Inputs {
    pub fn new() -> Self {
        Self {
            files: BTreeMap::new(),
            directories: vec![],
            total: 0,
            entries: 0,
        }
    }
    pub fn authorities(root: &Path) -> io::Result<Self> {
        let mut out = Self::new();
        for (path, pin) in AUTHORITIES {
            let bytes = out.read(&root.join(path), 1024 * 1024)?;
            let text = std::str::from_utf8(&bytes).map_err(invalid)?;
            if hash(text.replace("\r\n", "\n")) != pin {
                return Err(invalid(format!(
                    "complete original home signing authority changed: {path}"
                )));
            }
        }
        Ok(out)
    }
    pub fn read(&mut self, path: &Path, limit: u64) -> io::Result<Vec<u8>> {
        if limit > 64 * 1024 * 1024 {
            return Err(invalid("home signing input limit exceeds its bound"));
        }
        let bytes = crate::home_web_serve::read_verified_file(path, limit)?.ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                format!("home signing input missing: {}", path.display()),
            )
        })?;
        if let Some(old) = self.files.get(path) {
            if old.bytes != bytes {
                return Err(invalid("home signing input changed during construction"));
            }
            return Ok(bytes);
        }
        self.total = self
            .total
            .checked_add(bytes.len())
            .ok_or_else(|| invalid("input byte overflow"))?;
        if self.total > 128 * 1024 * 1024 || self.files.len() >= 4096 {
            return Err(invalid("home signing snapshot budget exceeded"));
        }
        self.files.insert(
            path.into(),
            Frozen {
                path: path.into(),
                bytes: bytes.clone(),
                limit,
            },
        );
        Ok(bytes)
    }
    pub fn text(&mut self, path: &Path, limit: u64) -> io::Result<String> {
        Ok(String::from_utf8_lossy(&self.read(path, limit)?).into_owned())
    }
    pub fn json(&mut self, path: &Path, limit: u64) -> io::Result<Value> {
        serde_json::from_str(&self.text(path, limit)?).map_err(invalid)
    }
    pub fn public_anchor(&mut self, root: &Path) -> io::Result<Value> {
        let src = self.text(&root.join("kernel/src/update.ts"), JSON_LIMIT)?;
        let block = regex::Regex::new(r"const PUBLIC_KEY_JWK = \{([\s\S]*?)\} as const")
            .unwrap()
            .captures(&src)
            .ok_or_else(|| invalid("updater has no PUBLIC_KEY_JWK"))?;
        let mut key = json!({});
        for p in regex::Regex::new(r"(\w+):\s*'([^']*)'")
            .unwrap()
            .captures_iter(&block[1])
        {
            key[&p[1]] = json!(&p[2]);
        }
        if key["kty"] != "EC"
            || key["crv"] != "P-256"
            || !key["x"].is_string()
            || !key["y"].is_string()
        {
            return Err(invalid("updater public anchor is not EC P-256"));
        }
        Ok(key)
    }
    pub fn directory(&mut self, path: &Path) -> io::Result<Vec<(String, bool)>> {
        let (entries, identity) = directory(path)?;
        self.entries += entries.len();
        if self.directories.len() >= 512 || self.entries > 8192 {
            return Err(invalid("home served directory budget exceeded"));
        }
        self.directories.push(Directory {
            path: path.into(),
            entries: entries.clone(),
            identity,
        });
        Ok(entries.into_iter().map(|e| (e.name, e.directory)).collect())
    }
    pub fn verify(&self) -> io::Result<()> {
        for f in self.files.values() {
            let bytes = crate::home_web_serve::read_verified_file(&f.path, f.limit)?
                .ok_or_else(|| invalid("home signing input disappeared"))?;
            if bytes != f.bytes {
                return Err(invalid("home signing input bytes changed"));
            }
        }
        for d in &self.directories {
            let (entries, id) = directory(&d.path)?;
            if entries != d.entries || id != d.identity {
                return Err(invalid("home served directory changed"));
            }
        }
        Ok(())
    }
    pub fn check_output_destination(&self, destination: &Path) -> io::Result<()> {
        // This shared normalizer inspects raw Windows verbatim components;
        // never canonicalize first and hide an intermediate link or `..`.
        let destination = crate::native_file_ops::normalized_file_path(destination)?;
        let target_key = destination_key(&destination)?;
        for source in &self.directories {
            // The shared API normalizes files, so use a future-child probe to
            // normalize directory roots as well (including drive/root dirs).
            let probe = crate::native_file_ops::normalized_file_path(
                &source.path.join("__bentoo_source_directory_probe__"),
            )?;
            let source_key = destination_key(
                probe
                    .parent()
                    .ok_or_else(|| invalid("captured input directory has no root"))?,
            )?;
            if within_directory(&target_key, &source_key) {
                return Err(invalid(
                    "home signing output is inside a captured build/input directory",
                ));
            }
        }
        // Lexical checks alone cannot identify every platform path alias.
        // Compare REAL OS identities of all existing destination ancestors,
        // including the destination itself when it is a directory. Missing
        // tails are fine; dangling links and every other error are not absence.
        for ancestor in destination.ancestors() {
            let metadata = match fs::symlink_metadata(ancestor) {
                Ok(meta) => meta,
                Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                Err(error) => return Err(error),
            };
            crate::deck_assets::direct(ancestor)?;
            if metadata.is_dir() {
                let (_held, id) = crate::deck_assets::directory_identity(ancestor)?;
                if self.directories.iter().any(|source| source.identity == id) {
                    return Err(invalid(
                        "home signing output aliases a captured build/input directory",
                    ));
                }
            } else if !metadata.is_file() {
                return Err(invalid(
                    "home signing output ancestor is not a direct regular file or directory",
                ));
            }
        }
        Ok(())
    }
    pub fn receipts(&self) -> Vec<Receipt> {
        self.files
            .values()
            .map(|f| Receipt {
                path: f.path.clone(),
                bytes: f.bytes.len(),
                sha256: hash(&f.bytes),
            })
            .collect()
    }
    pub fn envelope(&self, path: Option<&Path>) -> Option<EnvelopeSnapshot> {
        path.and_then(|p| self.files.get(p))
            .map(|f| EnvelopeSnapshot {
                path: f.path.clone(),
                sha256: hash(&f.bytes),
                bytes: f.bytes.clone(),
            })
    }
}
fn destination_key(path: &Path) -> io::Result<String> {
    let text = path
        .to_str()
        .ok_or_else(|| invalid("home signing output path is not UTF-8"))?;
    #[cfg(windows)]
    let text = {
        let text = text.replace('\\', "/");
        text.strip_prefix("//?/")
            .unwrap_or(&text)
            .to_ascii_lowercase()
    };
    #[cfg(not(windows))]
    let text = text.to_string();
    Ok(text.trim_end_matches('/').to_string())
}
fn within_directory(target: &str, source: &str) -> bool {
    target == source
        || target
            .strip_prefix(source)
            .is_some_and(|tail| tail.starts_with('/'))
}
fn directory(path: &Path) -> io::Result<(Vec<DirEntry>, crate::deck_assets::DirectoryIdentity)> {
    let (path_handle, identity) = crate::deck_assets::directory_identity(path)?;
    let normalized = crate::deck_assets::checked_direct_path(path)?;
    let mut entries = vec![];
    for e in fs::read_dir(&normalized)? {
        let e = e?;
        let name = e
            .file_name()
            .into_string()
            .map_err(|_| invalid("non-UTF8/WTF8 served filename"))?;
        if name.contains(['/', '\\', ':', '\0']) || matches!(name.as_str(), "." | "..") {
            return Err(invalid("unsafe served entry name"));
        }
        let p = e.path();
        crate::deck_assets::direct(&p)?;
        let m = fs::symlink_metadata(&p)?;
        if !m.is_file() && !m.is_dir() {
            return Err(invalid("nonregular served entry"));
        }
        entries.push(DirEntry {
            name,
            directory: m.is_dir(),
        });
        if entries.len() > 8192 {
            return Err(invalid("served entry budget exceeded"));
        }
    }
    // The original calls readdirSync(...).sort(), ECMAScript UTF-16 order.
    entries.sort_by(|a, b| a.name.encode_utf16().cmp(b.name.encode_utf16()));
    let (_, after) = crate::deck_assets::directory_identity(path)?;
    if after != identity {
        return Err(invalid("served directory replaced during enumeration"));
    }
    drop(path_handle);
    Ok((entries, identity))
}

#[cfg(test)]
mod output_destination_tests {
    use super::*;
    #[test]
    fn output_cannot_equal_or_descend_from_the_captured_root_and_missing_tails() {
        let stage = crate::frontend::Stage::new().unwrap();
        let captured = stage.path.join("library");
        fs::create_dir(&captured).unwrap();
        fs::write(
            captured.join("served.json"),
            b"verified public prior fixture",
        )
        .unwrap();
        let mut snapshot = Inputs::new();
        snapshot.directory(&captured).unwrap();
        for target in [
            &captured,
            &captured.join("served.json"),
            &captured.join("missing/nested/served.json"),
        ] {
            assert!(
                snapshot.check_output_destination(target).is_err(),
                "{}",
                target.display()
            );
        }
        assert!(snapshot
            .check_output_destination(&stage.path.join("release-channel/served.json"))
            .is_ok());
        assert!(snapshot
            .check_output_destination(&stage.path.join("library-sibling/served.json"))
            .is_ok());
        assert!(snapshot
            .check_output_destination(&captured.join("../outside.json"))
            .is_err());
        #[cfg(windows)]
        assert!(snapshot
            .check_output_destination(&PathBuf::from(
                format!("{}\\MISSING\\served.json", captured.display()).to_ascii_uppercase()
            ))
            .is_err());
    }
    #[test]
    fn real_ancestor_identity_refuses_an_alias_even_when_lexical_provenance_differs() {
        let stage = crate::frontend::Stage::new().unwrap();
        let captured = stage.path.join("captured");
        fs::create_dir(&captured).unwrap();
        let mut snapshot = Inputs::new();
        snapshot.directory(&captured).unwrap();
        // Isolate the identity branch: retain the genuinely captured OS ID,
        // while giving its lexical provenance a distinct synthetic spelling.
        // The target's actual on-disk ancestor must still be rejected by ID.
        snapshot.directories[0].path = stage.path.join("different-spelling");
        assert!(snapshot
            .check_output_destination(&captured.join("new/envelope.json"))
            .unwrap_err()
            .to_string()
            .contains("aliases"));
        assert!(snapshot
            .check_output_destination(&stage.path.join("other/new.json"))
            .is_ok());
    }
    #[test]
    fn directory_alias_links_are_refused_without_creating_output() {
        let stage = crate::frontend::Stage::new().unwrap();
        let captured = stage.path.join("captured");
        fs::create_dir(&captured).unwrap();
        let alias = stage.path.join("alias");
        #[cfg(windows)]
        std::os::windows::fs::symlink_dir(&captured, &alias).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&captured, &alias).unwrap();
        let mut snapshot = Inputs::new();
        snapshot.directory(&captured).unwrap();
        assert!(snapshot
            .check_output_destination(&alias.join("new.json"))
            .is_err());
        assert!(!captured.join("new.json").exists());
    }
}
