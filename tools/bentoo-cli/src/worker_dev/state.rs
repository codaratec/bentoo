// SPDX-License-Identifier: AGPL-3.0-only
//! One explicit local Worker profile. Failed initialization is retained and
//! refused on restart; no production discovery, adoption, deletion or repair.
use super::{config, options::Options};
use crate::native_file_ops::{self, FileIdentity, HeldDirectory, PinnedLock};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use p256::elliptic_curve::rand_core::{OsRng, RngCore};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::{Path, PathBuf},
};

const OWNER: &str = ".bentoo-worker-owner.json";
const LOCK: &str = ".bentoo-worker.lock";
const VARS: &str = "vars.json";
const MAX_VARIABLES: u64 = 64 * 1024;
fn invalid(message: &str) -> io::Error {
    io::Error::other(message)
}
fn hash(bytes: impl AsRef<[u8]>) -> String {
    crate::build_receipt::hash(bytes.as_ref())
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Record {
    identity: FileIdentity,
    sha256: String,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Owner {
    schema: String,
    service: String,
    namespace: String,
    directory: crate::deck_assets::DirectoryIdentity,
    database: crate::deck_assets::DirectoryIdentity,
    generations: crate::deck_assets::DirectoryIdentity,
    lock: FileIdentity,
    files: BTreeMap<String, Record>,
    override_sha256: Option<String>,
}
pub struct State {
    directory: HeldDirectory,
    database: HeldDirectory,
    generations: HeldDirectory,
    lock: PinnedLock,
    snapshot: crate::home_signing::InputSnapshot,
    private_ids: BTreeMap<PathBuf, FileIdentity>,
    variables: BTreeMap<String, String>,
    service: String,
    namespace: String,
}
fn random() -> io::Result<[u8; 32]> {
    let mut bytes = [0; 32];
    OsRng
        .try_fill_bytes(&mut bytes)
        .map_err(|_| invalid("OS entropy unavailable for local Worker profile"))?;
    Ok(bytes)
}
pub(super) fn private_directory(path: &Path) -> io::Result<HeldDirectory> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        fs::DirBuilder::new().mode(0o700).create(path)?;
    }
    #[cfg(not(unix))]
    fs::create_dir(path)?;
    let held = native_file_ops::hold_directory(path)?;
    // Hold the child and all ancestors before an ACL tool can touch its path.
    crate::guestbook::protect_private_dir(path)?;
    held.check()?;
    Ok(held)
}
fn write_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = crate::private_file::NewPrivateFile::create(path)?;
    // State has no automatic cleanup contract. Preserve partial owners/files
    // for explicit inspection, even when initialization fails.
    file.write_all(bytes)?;
    file.finish()
}
fn direct_file(path: &Path) -> io::Result<FileIdentity> {
    crate::private_file::verify_private_path(path)?;
    let (held, id) = native_file_ops::file_identity(path)?;
    held.check()?;
    if native_file_ops::file_link_count(path)? != 1 {
        return Err(invalid("local Worker state contains a hardlink alias"));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if fs::metadata(path)?.permissions().mode() & 0o077 != 0 {
            return Err(invalid(
                "local Worker state secret file permissions are not private",
            ));
        }
    }
    Ok(id)
}
fn layout(path: &Path, service: &str) -> io::Result<()> {
    let mut required = BTreeSet::from([
        OWNER.to_owned(),
        LOCK.to_owned(),
        VARS.to_owned(),
        "db".to_owned(),
        "generations".to_owned(),
    ]);
    if service == "directory" {
        required.insert("dev.vars".into());
        required.insert("lever-key.jwk".into());
    }
    for entry in fs::read_dir(path)? {
        let entry = entry?;
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| invalid("nonUTF8 local Worker state entry"))?;
        if !required.remove(&name) {
            return Err(invalid(
                "foreign/duplicate entry at local Worker state root",
            ));
        }
    }
    if !required.is_empty() {
        return Err(invalid(
            "partial/unowned local Worker state; initialization is never silently resumed",
        ));
    }
    Ok(())
}
fn tree_safety(path: &Path, depth: usize, count: &mut usize) -> io::Result<()> {
    if depth > 32 {
        return Err(invalid("local Worker storage depth limit"));
    }
    let directory = native_file_ops::hold_directory(path)?;
    for entry in fs::read_dir(path)? {
        *count += 1;
        if *count > 20_000 {
            return Err(invalid("local Worker storage entry limit"));
        }
        let entry = entry?;
        let metadata = fs::symlink_metadata(entry.path())?;
        #[cfg(windows)]
        let reparse = {
            use std::os::windows::fs::MetadataExt;
            metadata.file_attributes() & 0x400 != 0
        };
        #[cfg(not(windows))]
        let reparse = false;
        if metadata.file_type().is_symlink() || reparse {
            return Err(invalid(
                "local Worker storage links/reparse points are refused",
            ));
        }
        if metadata.is_dir() {
            tree_safety(&entry.path(), depth + 1, count)?
        } else if metadata.is_file() {
            if native_file_ops::file_link_count(&entry.path())? != 1 {
                return Err(invalid("local Worker storage hardlinks are refused"));
            }
        } else {
            return Err(invalid("nonregular local Worker storage object"));
        }
    }
    directory.check()
}
fn parse_variables(bytes: &[u8]) -> io::Result<BTreeMap<String, String>> {
    let value: serde_json::Value = serde_json::from_slice(bytes)
        .map_err(|_| invalid("explicit Worker variables need a bounded JSON string map"))?;
    let object = value
        .as_object()
        .filter(|o| o.len() <= 256)
        .ok_or_else(|| invalid("explicit Worker variables need a bounded JSON string map"))?;
    let mut result = BTreeMap::new();
    for (key, value) in object {
        if key.is_empty()
            || key.len() > 128
            || !key.as_bytes()[0].is_ascii_uppercase()
            || !key
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
        {
            return Err(invalid(
                "Worker variable names must be bounded uppercase identifiers",
            ));
        }
        let value = value
            .as_str()
            .filter(|v| v.len() <= 65536)
            .ok_or_else(|| invalid("Worker variable values must be bounded strings"))?;
        validate_url(key, value)?;
        result.insert(key.clone(), value.to_owned());
    }
    Ok(result)
}
fn validate_url(key: &str, value: &str) -> io::Result<()> {
    let text = value.trim();
    let known = matches!(key, "SHELL_URL" | "ORIGIN_FALLBACK" | "SYNC_HOST");
    if known
        || ["http:", "https:", "ws:", "wss:"]
            .iter()
            .any(|p| text.starts_with(p))
    {
        let url = reqwest::Url::parse(text)
            .map_err(|_| invalid("local Worker URL variable is not a literal loopback URL"))?;
        if !matches!(url.scheme(), "http" | "https" | "ws" | "wss")
            || !matches!(url.host_str(), Some("127.0.0.1" | "[::1]"))
            || !url.username().is_empty()
            || url.password().is_some()
        {
            return Err(invalid("local Worker URL variables must use literal 127.0.0.1 or [::1]; external/default production URLs are refused"));
        }
    }
    Ok(())
}
fn explicit(path: &Path) -> io::Result<(BTreeMap<String, String>, String)> {
    let mut snapshot = crate::home_signing::InputSnapshot::new();
    let bytes = snapshot.read(path, MAX_VARIABLES)?;
    let result = parse_variables(&bytes)?;
    snapshot.verify()?;
    Ok((result, hash(bytes)))
}
/// Parse only the exact ten-line generated devvars format, never shell code.
fn dotenv(bytes: &[u8]) -> io::Result<BTreeMap<String, String>> {
    let text = std::str::from_utf8(bytes).map_err(|_| invalid("native devvars UTF8 contract"))?;
    let mut result = BTreeMap::new();
    for line in text.lines() {
        let (key, value) = line
            .split_once('=')
            .ok_or_else(|| invalid("native devvars line contract"))?;
        let value = if let Some(inner) = value.strip_prefix('\'') {
            inner
                .strip_suffix('\'')
                .ok_or_else(|| invalid("native devvars quote contract"))?
        } else {
            value
        };
        if result.insert(key.to_owned(), value.to_owned()).is_some() {
            return Err(invalid("duplicate native devvars key"));
        }
    }
    let expected = BTreeSet::from([
        "DEV",
        "MAILER",
        "DIR_KID",
        "DIR_KEY_JWK",
        "DIR_PUBKEYS",
        "CHALLENGE_KEY",
        "LEVER_PUBKEY",
        "MIN_COUNTERSIGN_AT",
        "LOG_KEY_JWK",
        "VRF_KEY",
    ]);
    if result.keys().map(String::as_str).collect::<BTreeSet<_>>() != expected
        || result.get("DEV").map(String::as_str) != Some("1")
        || result.get("MAILER").map(String::as_str) != Some("log")
    {
        return Err(invalid("native devvars complete key/default contract"));
    }
    Ok(result)
}
impl State {
    pub fn open(options: &Options) -> io::Result<Self> {
        config::verify(&options.root, &options.service)?;
        let path = &options.state;
        let parent = path
            .parent()
            .ok_or_else(|| invalid("local Worker state needs an existing parent"))?;
        let _parent = native_file_ops::hold_directory(parent)?;
        let created = match fs::symlink_metadata(path) {
            Ok(_) => false,
            Err(e) if e.kind() == io::ErrorKind::NotFound => true,
            Err(e) => return Err(e),
        };
        let directory = if created {
            private_directory(path)?
        } else {
            native_file_ops::hold_directory(path)?
        };
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if directory.handle().metadata()?.permissions().mode() & 0o077 != 0 {
                return Err(invalid("local Worker state directory is not private"));
            }
        }
        if created {
            Self::initialize(options, &directory)?
        }
        layout(path, &options.service)?;
        let lock_id = direct_file(&path.join(LOCK))?;
        let lock = native_file_ops::open_pinned_lock(&path.join(LOCK), &lock_id)?;
        let mut snapshot = crate::home_signing::InputSnapshot::new();
        let owner_id = direct_file(&path.join(OWNER))?;
        let mut private_ids = BTreeMap::from([(path.join(OWNER), owner_id)]);
        let owner: Owner =
            serde_json::from_slice(&snapshot.read(&path.join(OWNER), MAX_VARIABLES)?)
                .map_err(|_| invalid("invalid local Worker ownership record"))?;
        if owner.schema != "bentoo/local-worker-state/1"
            || owner.service != options.service
            || owner.namespace.len() != 32
            || !owner.namespace.bytes().all(|b| b.is_ascii_hexdigit())
            || owner.directory != crate::deck_assets::handle_identity(directory.handle())?
            || owner.lock != lock_id
        {
            return Err(invalid(
                "local Worker ownership/service/namespace/OS identity mismatch",
            ));
        }
        let database = native_file_ops::hold_directory(&path.join("db"))?;
        let generations = native_file_ops::hold_directory(&path.join("generations"))?;
        if owner.database != crate::deck_assets::handle_identity(database.handle())?
            || owner.generations != crate::deck_assets::handle_identity(generations.handle())?
        {
            return Err(invalid(
                "local Worker storage/generation directory identity changed",
            ));
        }
        let expected = if options.service == "directory" {
            BTreeSet::from([VARS, "dev.vars", "lever-key.jwk"])
        } else {
            BTreeSet::from([VARS])
        };
        if owner
            .files
            .keys()
            .map(String::as_str)
            .collect::<BTreeSet<_>>()
            != expected
        {
            return Err(invalid("local Worker private file ownership set changed"));
        }
        for (name, record) in &owner.files {
            let file = path.join(name);
            if direct_file(&file)? != record.identity
                || hash(snapshot.read(&file, MAX_VARIABLES)?) != record.sha256
            {
                return Err(invalid("local Worker private file identity/bytes changed"));
            }
            private_ids.insert(file, record.identity.clone());
        }
        if let Some(path) = &options.vars {
            let (_, sha) = explicit(path)?;
            if owner.override_sha256.as_ref() != Some(&sha) {
                return Err(invalid("existing local Worker state has frozen variables; choose a new state for a different override input"));
            }
        }
        let variables = parse_variables(&snapshot.read(&path.join(VARS), MAX_VARIABLES)?)?;
        if options.service == "directory"
            && (variables.get("DEV").map(String::as_str) != Some("1")
                || variables.get("MAILER").map(String::as_str) != Some("log"))
        {
            return Err(invalid(
                "directory local state must remain DEV=1 MAILER=log",
            ));
        }
        let mut count = 0;
        tree_safety(database.path(), 0, &mut count)?;
        tree_safety(generations.path(), 0, &mut count)?;
        let result = Self {
            directory,
            database,
            generations,
            lock,
            snapshot,
            private_ids,
            variables,
            service: options.service.clone(),
            namespace: owner.namespace,
        };
        result.check()?;
        Ok(result)
    }
    fn initialize(options: &Options, directory: &HeldDirectory) -> io::Result<()> {
        if fs::read_dir(directory.path())?.next().is_some() {
            return Err(invalid(
                "fresh local Worker state unexpectedly contains foreign entries",
            ));
        }
        let overrides = options.vars.as_ref().map(|p| explicit(p)).transpose()?;
        let path = directory.path();
        let database = private_directory(&path.join("db"))?;
        let generations = private_directory(&path.join("generations"))?;
        write_private(&path.join(LOCK), b"")?;
        let lock_id = direct_file(&path.join(LOCK))?;
        let lock = native_file_ops::open_pinned_lock(&path.join(LOCK), &lock_id)?;
        let mut variables = config::default_vars(&options.service)?;
        if options.service == "directory" {
            let generated = crate::directory_devvars::generate(
                &options.root,
                &crate::directory_devvars::Options {
                    out: path.join("dev.vars"),
                    key: path.join("lever-key.jwk"),
                },
            )?;
            if generated.code != 0 {
                return Err(invalid(
                    "could not initialize fresh local directory credentials",
                ));
            }
            let bytes =
                crate::home_web_serve::read_verified_file(&path.join("dev.vars"), MAX_VARIABLES)?
                    .ok_or_else(|| invalid("fresh native devvars missing"))?;
            variables.extend(dotenv(&bytes)?);
        } else if options.service == "guestbook" {
            variables.insert("ADMIN_KEY".into(), URL_SAFE_NO_PAD.encode(random()?));
        }
        if let Some((values, _)) = &overrides {
            for (key, value) in values {
                let protected = options.service == "directory"
                    && matches!(
                        key.as_str(),
                        "DIR_KID"
                            | "DIR_KEY_JWK"
                            | "DIR_PUBKEYS"
                            | "CHALLENGE_KEY"
                            | "LEVER_PUBKEY"
                            | "LOG_KEY_JWK"
                            | "VRF_KEY"
                    )
                    || options.service == "guestbook" && key == "ADMIN_KEY";
                if protected
                    || options.service == "directory"
                        && (key == "DEV" && value != "1" || key == "MAILER" && value != "log")
                {
                    return Err(invalid("explicit variables may not replace fresh local credentials or directory DEV=1 MAILER=log"));
                }
                variables.insert(key.clone(), value.clone());
            }
        }
        let raw = serde_json::to_vec(&variables)?;
        if raw.len() as u64 > MAX_VARIABLES {
            return Err(invalid(
                "local Worker combined variables exceed byte budget",
            ));
        }
        parse_variables(&raw)?;
        write_private(&path.join(VARS), &raw)?;
        let mut files = BTreeMap::new();
        for name in if options.service == "directory" {
            vec![VARS, "dev.vars", "lever-key.jwk"]
        } else {
            vec![VARS]
        } {
            let file = path.join(name);
            let identity = direct_file(&file)?;
            let bytes = crate::home_web_serve::read_verified_file(&file, MAX_VARIABLES)?
                .ok_or_else(|| invalid("fresh local Worker private file missing"))?;
            files.insert(
                name.to_owned(),
                Record {
                    identity,
                    sha256: hash(bytes),
                },
            );
        }
        let namespace = random()?[..16]
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>();
        let owner = Owner {
            schema: "bentoo/local-worker-state/1".into(),
            service: options.service.clone(),
            namespace,
            directory: crate::deck_assets::handle_identity(directory.handle())?,
            database: crate::deck_assets::handle_identity(database.handle())?,
            generations: crate::deck_assets::handle_identity(generations.handle())?,
            lock: lock_id,
            files,
            override_sha256: overrides.map(|(_, sha)| sha),
        };
        lock.check()?;
        directory.check()?;
        write_private(&path.join(OWNER), &serde_json::to_vec(&owner)?)?;
        lock.check()?;
        directory.check()?;
        #[cfg(target_os = "linux")]
        directory.handle().sync_all()?;
        Ok(())
    }
    pub fn path(&self) -> &Path {
        self.directory.path()
    }
    pub fn database_path(&self) -> &Path {
        self.database.path()
    }
    pub fn variables(&self) -> &BTreeMap<String, String> {
        &self.variables
    }
    pub fn namespace(&self) -> &str {
        &self.namespace
    }
    pub fn check(&self) -> io::Result<()> {
        self.directory.check()?;
        self.database.check()?;
        self.generations.check()?;
        self.lock.check()?;
        layout(self.path(), &self.service)?;
        direct_file(&self.path().join(LOCK))?;
        for (path, expected) in &self.private_ids {
            if direct_file(path)? != *expected {
                return Err(invalid("local Worker immutable file OS identity changed"));
            }
        }
        self.snapshot.verify()
    }
}
#[cfg(test)]
#[path = "state_tests.rs"]
mod tests;
