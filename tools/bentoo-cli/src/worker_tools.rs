// SPDX-License-Identifier: MIT
//! One immutable native workerd profile. Never install the Node umbrella,
//! execute package scripts, discover PATH tools or silently repair bad caches.
mod archive;
mod cache;
#[cfg(all(test, any(windows, target_os = "linux")))]
mod tests;
use base64::{engine::general_purpose::STANDARD, Engine};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256, Sha512};
#[cfg(windows)]
use std::fs::File;
use std::{
    collections::BTreeMap,
    io::{self, Read},
    path::{Path, PathBuf},
    time::Duration,
};

pub const VERSION: &str = "1.20261202.1";
const LOCK: &str = include_str!("../worker-tools.lock.json");
const ARCHIVE_LIMIT: usize = 128 * 1024 * 1024;
const FILE_LIMIT: u64 = 192 * 1024 * 1024;
const TOTAL_LIMIT: u64 = 200 * 1024 * 1024;
const SOURCE: &str = ".bentoo-source.tgz";
const RECEIPT: &str = ".bentoo-worker-tool.json";
const OWNER: &str = ".bentoo-stage-owner";
fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.to_string())
}
fn hash(bytes: impl AsRef<[u8]>) -> String {
    format!("{:x}", Sha256::digest(bytes.as_ref()))
}
fn unsupported() -> io::Error {
    io::Error::new(io::ErrorKind::Unsupported,"native workerd bootstrap is reviewed only for Windows x86_64 and Linux x86_64/aarch64; macOS metadata is pinned but execution/bootstrap is not admitted")
}
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Profile {
    platform: String,
    os: String,
    cpu: String,
    admitted: bool,
    name: String,
    executable: String,
    url: String,
    integrity: String,
    unpacked_size: u64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Lock {
    schema: String,
    version: String,
    runtime_date: String,
    upstream_commit: String,
    documentation: String,
    packages: Vec<Profile>,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Member {
    pub bytes: u64,
    pub sha256: String,
    pub archive_mode: u32,
    pub installed_mode: Option<u32>,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ToolReceipt {
    pub schema: String,
    pub package: String,
    pub version: String,
    pub runtime_date: String,
    pub platform: String,
    pub source_url: String,
    pub integrity: String,
    pub archive_bytes: u64,
    pub archive_sha256: String,
    pub executable_sha256: String,
    pub lock_normalized_sha256: String,
    pub owner_sha256: String,
    pub files: BTreeMap<String, Member>,
}
pub struct VerifiedTool {
    pub executable: PathBuf,
    pub expected_exe_sha256: String,
    pub version: String,
    pub receipt: ToolReceipt,
    root: PathBuf,
    profile: Profile,
    trusted: ToolReceipt,
    directory: crate::native_file_ops::HeldDirectory,
    // Deny ordinary image writes/deletes throughout use on Windows. Linux
    // identity/content is checked on both sides, not a same-user isolation claim.
    #[cfg(windows)]
    _image: File,
}
impl VerifiedTool {
    /// Re-derive expected executable bytes from the SRI-verified source archive
    /// before every launch. Mutable installed binaries/marker files never supply
    /// their own expected digest. No subprocess is executed here.
    pub fn verify(&self) -> io::Result<()> {
        self.directory.check()?;
        let lock = lock(&self.root)?;
        let actual = cache::verify(self.directory.path(), &self.profile, &lock)?;
        if actual != self.trusted
            || self.receipt != self.trusted
            || self.version != VERSION
            || self.expected_exe_sha256 != self.trusted.executable_sha256
            || self.executable != self.directory.path().join(&self.profile.executable)
        {
            return Err(invalid("verified native workerd receipt/image changed"));
        }
        self.directory.check()
    }
}
pub fn prepare(root: &Path, install_missing: bool) -> io::Result<VerifiedTool> {
    prepare_with_source(root, install_missing, None)
}
/// Import only the fixed host profile's official source archive. The file is
/// data, never a discovered executable or a substitute unlocked tool profile.
/// Explicit archive validation remains read-only even when a valid cache exists.
pub fn prepare_from_archive(root: &Path, archive: &Path) -> io::Result<VerifiedTool> {
    prepare_with_source(root, true, Some(archive))
}
fn prepare_with_source(
    root: &Path,
    install_missing: bool,
    archive_path: Option<&Path>,
) -> io::Result<VerifiedTool> {
    let platform = platform()?;
    let root = crate::deck_assets::checked_direct_path(root)?;
    let lock = lock(&root)?;
    let profile = lock
        .packages
        .iter()
        .find(|p| p.platform == platform && p.admitted)
        .ok_or_else(unsupported)?
        .clone();
    let parent = root.join("tools/bentoo-cli/.cache/worker-tools");
    let destination = parent.join(format!("workerd-{VERSION}-{}", profile.platform));
    let missing = match std::fs::symlink_metadata(&destination) {
        Ok(_) => false,
        Err(e) if e.kind() == io::ErrorKind::NotFound => true,
        Err(e) => return Err(e),
    };
    // A local archive is never a repair route. Reject an existing bad bundle
    // before reading the optional input, and hold its directory during admission.
    let existing = if archive_path.is_some() && !missing {
        let directory = crate::native_file_ops::hold_directory(&destination)?;
        let receipt = cache::verify(directory.path(), &profile, &lock)?;
        Some((directory, receipt))
    } else {
        None
    };
    let local = archive_path
        .map(|path| local_archive(path, &profile))
        .transpose()?;
    if missing {
        if !install_missing {
            return Err(io::Error::new(io::ErrorKind::NotFound,"locked native workerd cache is absent; read-only preparation never creates/downloads/repairs it"));
        }
        let directory = crate::artifact_output::ensure_directory(&parent)?;
        directory.check()?;
        let bytes = match local {
            Some(bytes) => bytes,
            None => download(&profile)?,
        };
        cache::install(&root, &directory, &destination, &profile, &lock, &bytes)?;
    }
    let (directory, trusted) = match existing {
        Some(value) => value,
        None => {
            let directory = crate::native_file_ops::hold_directory(&destination)?;
            let trusted = cache::verify(directory.path(), &profile, &lock)?;
            (directory, trusted)
        }
    };
    let executable = directory.path().join(&profile.executable);
    #[cfg(windows)]
    let image = {
        use std::os::windows::fs::OpenOptionsExt;
        std::fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .custom_flags(0x00200000)
            .open(&executable)?
    };
    let out = VerifiedTool {
        executable,
        expected_exe_sha256: trusted.executable_sha256.clone(),
        version: VERSION.into(),
        receipt: trusted.clone(),
        root,
        profile,
        trusted,
        directory,
        #[cfg(windows)]
        _image: image,
    };
    out.verify()?;
    Ok(out)
}
fn local_archive(path: &Path, profile: &Profile) -> io::Result<Vec<u8>> {
    let bytes = crate::home_web_serve::read_verified_file(path, ARCHIVE_LIMIT as u64)?.ok_or_else(
        || {
            io::Error::new(
                io::ErrorKind::NotFound,
                "explicit native workerd archive is absent",
            )
        },
    )?;
    sri(&bytes, profile)?;
    // Inspect with no extraction destination. SRI, all three regular members,
    // metadata, architecture/native header and bounds precede every cache write.
    archive::inspect(&bytes, profile, None)?;
    Ok(bytes)
}
fn platform() -> io::Result<&'static str> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => Ok("windows-x86_64"),
        ("linux", "x86_64") => Ok("linux-x86_64"),
        ("linux", "aarch64") => Ok("linux-aarch64"),
        _ => Err(unsupported()),
    }
}
fn normalized(source: &str) -> io::Result<String> {
    let text = source.replace("\r\n", "\n");
    if text.contains('\r') {
        Err(invalid("worker-tools lock contains lone CR"))
    } else {
        Ok(text)
    }
}
fn lock(root: &Path) -> io::Result<Lock> {
    let bytes = crate::home_web_serve::read_verified_file(
        &root.join("tools/bentoo-cli/worker-tools.lock.json"),
        64 * 1024,
    )?
    .ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            "worker-tools source lock is absent",
        )
    })?;
    if normalized(std::str::from_utf8(&bytes).map_err(invalid)?)? != normalized(LOCK)? {
        return Err(invalid(
            "worker-tools lock differs from the compiled reviewed profile",
        ));
    }
    let lock: Lock = serde_json::from_str(LOCK).map_err(invalid)?;
    if lock.schema!="bentoo/native-worker-tools/1"||lock.version!=VERSION||lock.runtime_date!="2026-12-02"||lock.upstream_commit!="2358d16361402f5f378d05940fdda4a46e5e8df7"||lock.documentation!="https://github.com/cloudflare/workerd/blob/2358d16361402f5f378d05940fdda4a46e5e8df7/README.md"||lock.packages.len()!=5{return Err(invalid("compiled native workerd lock schema/version/source changed"))}
    Ok(lock)
}
fn read(path: &Path, limit: u64) -> io::Result<Vec<u8>> {
    let bytes = crate::home_web_serve::read_verified_file(path, limit)?.ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            "native worker tool input is absent",
        )
    })?;
    if crate::native_file_ops::file_link_count(path)? != 1 {
        return Err(invalid(
            "native workerd cache files must not have hard-link aliases",
        ));
    }
    Ok(bytes)
}
fn sri(bytes: &[u8], profile: &Profile) -> io::Result<()> {
    let encoded = profile
        .integrity
        .strip_prefix("sha512-")
        .ok_or_else(|| invalid("workerd profile requires SHA512 SRI"))?;
    let expected = STANDARD
        .decode(encoded)
        .map_err(|_| invalid("invalid workerd SHA512 SRI"))?;
    if bytes.len() > ARCHIVE_LIMIT
        || expected.len() != 64
        || STANDARD.encode(&expected) != encoded
        || Sha512::digest(bytes)[..] != expected[..]
    {
        return Err(invalid(
            "native workerd source archive differs from its fixed SRI",
        ));
    }
    Ok(())
}
fn download(profile: &Profile) -> io::Result<Vec<u8>> {
    let expected = format!(
        "https://registry.npmjs.org/{}/-/{}-{VERSION}.tgz",
        profile.name,
        profile.name.rsplit('/').next().unwrap()
    );
    if profile.url != expected {
        return Err(invalid(
            "workerd download is not its fixed official registry archive",
        ));
    }
    let client = reqwest::blocking::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(300))
        .build()
        .map_err(invalid)?;
    eprintln!(
        "native workerd: fetching {} {VERSION} (no package scripts)",
        profile.name
    );
    let response = client
        .get(&profile.url)
        .send()
        .map_err(invalid)?
        .error_for_status()
        .map_err(invalid)?;
    let mut bytes = vec![];
    response
        .take(ARCHIVE_LIMIT as u64 + 1)
        .read_to_end(&mut bytes)?;
    sri(&bytes, profile)?;
    Ok(bytes)
}
