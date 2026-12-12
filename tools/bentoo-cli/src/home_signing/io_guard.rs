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
