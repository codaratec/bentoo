// SPDX-License-Identifier: MIT
//! Read only literal Git objects, never a checkout, a textconv/filter, pager,
//! signature helper or network operation. History is bound to an exact commit.
use super::*;
use crate::native_file_ops::{self, HeldDirectory};
use std::{
    io::Read,
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};

const MAX_PUBLICATIONS: usize = 10_000;
const MAX_TOTAL: usize = 2 << 30;
#[derive(Debug, Serialize)]
pub struct BlobReceipt {
    pub path: String,
    pub oid: String,
    pub sha256: String,
    pub bytes: usize,
}
pub struct Blob {
    pub bytes: Vec<u8>,
    pub receipt: BlobReceipt,
}
struct AdministrativeDirectory {
    held: HeldDirectory,
    key: String,
}
pub struct History {
    directory: HeldDirectory,
    reference: String,
    head: String,
    administrative: Vec<AdministrativeDirectory>,
    total: usize,
    pointer: Option<Vec<u8>>,
}
fn normalized_key(path: &Path) -> io::Result<String> {
    let p = native_file_ops::normalized_file_path(&path.join(".backfill-directory-probe"))?;
    let key = p
        .parent()
        .ok_or_else(|| invalid("Git directory has no parent"))?
        .to_str()
        .ok_or_else(|| invalid("non-UTF8 Git path"))?
        .replace('\\', "/");
    #[cfg(windows)]
    let key = key
        .strip_prefix("//?/")
        .unwrap_or(&key)
        .to_ascii_lowercase();
    Ok(key.trim_end_matches('/').to_string())
}
fn within(target: &str, source: &str) -> bool {
    target == source
        || target
            .strip_prefix(source)
            .is_some_and(|s| s.starts_with('/'))
}
fn drain(mut pipe: impl Read, limit: usize, overflow: &AtomicBool) -> io::Result<Vec<u8>> {
    let mut bytes = vec![];
    let mut chunk = [0; 8192];
    loop {
        let n = pipe.read(&mut chunk)?;
        if n == 0 {
            break;
        }
        let remaining = limit.saturating_sub(bytes.len());
        bytes.extend_from_slice(&chunk[..n.min(remaining)]);
        if n > remaining {
            overflow.store(true, Ordering::Release);
        }
    }
    Ok(bytes)
}
fn git(path: &Path, args: &[&str], limit: usize) -> io::Result<Vec<u8>> {
    let program = std::env::var_os("BENTOO_GIT").unwrap_or_else(|| "git".into());
    let mut child = Command::new(program)
        .args(["--no-pager", "--literal-pathspecs"])
        .args([
            "-c",
            "core.fsmonitor=false",
            "-c",
            "protocol.allow=never",
            "-c",
            "log.showSignature=false",
            "-c",
            "core.hooksPath=",
        ])
        .arg("-C")
        .arg(path)
        .args(args)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_COMMON_DIR")
        .env_remove("GIT_OBJECT_DIRECTORY")
        .env_remove("GIT_ALTERNATE_OBJECT_DIRECTORIES")
        .env_remove("GIT_INDEX_FILE")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_NO_REPLACE_OBJECTS", "1")
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| invalid("Git stdout unavailable"))?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| invalid("Git stderr unavailable"))?;
    let overflow = Arc::new(AtomicBool::new(false));
    let out_flag = Arc::clone(&overflow);
    let err_flag = Arc::clone(&overflow);
    let out = std::thread::spawn(move || drain(stdout, limit, &out_flag));
    let err = std::thread::spawn(move || drain(stderr, 64 << 10, &err_flag));
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Ok(status),
            Ok(None)
                if !overflow.load(Ordering::Acquire)
                    && start.elapsed() < Duration::from_secs(60) =>
            {
                std::thread::sleep(Duration::from_millis(10))
            }
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                break Err(invalid("Git exceeded its byte/time budget"));
            }
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                break Err(e);
            }
        }
    };
    let stdout = out
        .join()
        .map_err(|_| invalid("Git stdout reader panicked"))??;
    let stderr = err
        .join()
        .map_err(|_| invalid("Git stderr reader panicked"))??;
    let status = status?;
    if overflow.load(Ordering::Acquire) {
        return Err(invalid("Git output exceeded its byte budget"));
    }
    if !status.success() {
        return Err(invalid(format!(
            "read-only Git command failed: {}",
            String::from_utf8_lossy(&stderr).trim()
        )));
    }
    Ok(stdout)
}
fn text(path: &Path, args: &[&str], limit: usize) -> io::Result<String> {
    String::from_utf8(git(path, args, limit)?).map_err(invalid)
}
fn oid(value: &str) -> io::Result<String> {
    let s = value.trim();
    if !matches!(s.len(), 40 | 64) || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(invalid("Git did not return an exact object ID"));
    }
    Ok(s.into())
}
impl History {
    pub fn open(path: &Path, reference: &str) -> io::Result<Self> {
        if reference.is_empty() || reference.len() > 4096 || reference.chars().any(char::is_control)
        {
            return Err(invalid("invalid history revision"));
        }
        let directory = native_file_ops::hold_directory(path)?;
        let path = directory.path().to_path_buf();
        let pointer = if fs::symlink_metadata(path.join(".git")).is_ok_and(|m| m.is_file()) {
            crate::home_web_serve::read_verified_file(&path.join(".git"), 64 << 10)?
        } else {
            None
        };
        if text(&path, &["rev-parse", "--is-shallow-repository"], 128)?.trim() != "false" {
            return Err(invalid(
                "history backfill refuses a shallow repository; provide complete local history",
            ));
        }
        let head = oid(&text(
            &path,
            &[
                "rev-parse",
                "--verify",
                "--end-of-options",
                &format!("{reference}^{{commit}}"),
            ],
            128,
        )?)?;
        let git_dir = text(&path, &["rev-parse", "--absolute-git-dir"], 32768)?;
        let common = text(
            &path,
            &["rev-parse", "--path-format=absolute", "--git-common-dir"],
            32768,
        )?;
        let mut administrative = vec![];
        for value in [git_dir.trim(), common.trim()] {
            let p = PathBuf::from(value);
            if !p.is_absolute() {
                return Err(invalid("Git administrative path must be absolute"));
            }
            let held = native_file_ops::hold_directory(&p)?;
            let key = normalized_key(held.path())?;
            if !administrative
                .iter()
                .any(|d: &AdministrativeDirectory| d.key == key)
            {
                administrative.push(AdministrativeDirectory { held, key });
            }
        }
        let history = Self {
            directory,
            reference: reference.into(),
            head,
            administrative,
            total: 0,
            pointer,
        };
        history.verify()?;
        Ok(history)
    }
    pub fn path(&self) -> &Path {
        self.directory.path()
    }
    pub fn head(&self) -> &str {
        &self.head
    }
    pub fn verify(&self) -> io::Result<()> {
        self.directory.check()?;
        for d in &self.administrative {
            d.held.check()?;
        }
        if let Some(expected) = &self.pointer {
            if crate::home_web_serve::read_verified_file(&self.path().join(".git"), 64 << 10)?
                .as_deref()
                != Some(expected.as_slice())
            {
                return Err(invalid(
                    "Git worktree administrative pointer changed during collection",
                ));
            }
        }
        let now = oid(&text(
            self.path(),
            &[
                "rev-parse",
                "--verify",
                "--end-of-options",
                &format!("{}^{{commit}}", self.reference),
            ],
            128,
        )?)?;
        if now != self.head {
            return Err(invalid("Git history revision changed during collection"));
        }
        Ok(())
    }
    pub fn publications(&self, path: &str) -> io::Result<Vec<String>> {
        let result = text(
            self.path(),
            &["log", "--reverse", "--format=%H", &self.head, "--", path],
            (MAX_PUBLICATIONS + 1) * 65,
        )?;
        let commits = result
            .lines()
            .filter(|s| !s.trim().is_empty())
            .map(oid)
            .collect::<io::Result<Vec<_>>>()?;
        if commits.len() > MAX_PUBLICATIONS {
            return Err(invalid("history exceeds 10,000 publication budget"));
        }
        Ok(commits)
    }
    pub fn blob(&mut self, commit: &str, path: &str, limit: usize) -> io::Result<Option<Blob>> {
        self.directory.check()?;
        let rows = git(
            self.path(),
            &["ls-tree", "-z", "--full-tree", commit, "--", path],
            32 << 10,
        )?;
        let rows = rows
            .split(|b| *b == 0)
            .filter(|r| !r.is_empty())
            .collect::<Vec<_>>();
        if rows.is_empty() {
            return Ok(None);
        }
        if rows.len() != 1 {
            return Err(invalid("literal Git path returned multiple entries"));
        }
        let row = std::str::from_utf8(rows[0]).map_err(invalid)?;
        let (header, name) = row
            .split_once('\t')
            .ok_or_else(|| invalid("invalid Git tree row"))?;
        let fields = header.split(' ').collect::<Vec<_>>();
        if name != path
            || fields.len() != 3
            || fields[1] != "blob"
            || !matches!(fields[0], "100644" | "100755")
        {
            return Err(invalid("history input is not a literal regular Git blob"));
        }
        let object = oid(fields[2])?;
        let size = text(self.path(), &["cat-file", "-s", &object], 128)?
            .trim()
            .parse::<usize>()
            .map_err(invalid)?;
        self.total = self
            .total
            .checked_add(size)
            .ok_or_else(|| invalid("Git blob byte overflow"))?;
        if size > limit || self.total > MAX_TOTAL {
            return Err(invalid(
                "historical Git blobs exceed the per-file/2 GiB total budget",
            ));
        }
        let bytes = git(self.path(), &["cat-file", "blob", &object], limit)?;
        if bytes.len() != size {
            return Err(invalid("Git blob length changed while reading"));
        }
        self.directory.check()?;
        Ok(Some(Blob {
            receipt: BlobReceipt {
                path: path.into(),
                oid: object,
                sha256: sha(&bytes),
                bytes: size,
            },
            bytes,
        }))
    }
    pub fn protected_files(&self) -> Vec<PathBuf> {
        let marker = self.path().join(".git");
        if marker.is_file() {
            vec![marker]
        } else {
            vec![]
        }
    }
    pub fn check_output(&self, path: &Path) -> io::Result<()> {
        let normalized = native_file_ops::normalized_file_path(path)?;
        match native_file_ops::file_link_count(&normalized) {
            Ok(1) => {}
            Ok(_) => {
                return Err(invalid(
                    "unsigned history output must have exactly one hard link",
                ))
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
        let key = normalized_key(&normalized)?;
        for d in &self.administrative {
            if within(&key, &d.key) {
                return Err(invalid(
                    "unsigned history output may not enter Git administrative data",
                ));
            }
        }
        let mut current = Some(normalized.as_path());
        while let Some(p) = current {
            match fs::symlink_metadata(p) {
                Ok(m) if m.is_dir() => {
                    let held = native_file_ops::hold_directory(p)?;
                    for d in &self.administrative {
                        // Use the existing volume/object identity comparison;
                        // aliases do not gain an output exemption.
                        let (_, a) = crate::deck_assets::directory_identity(held.path())?;
                        let (_, b) = crate::deck_assets::directory_identity(d.held.path())?;
                        if a == b {
                            return Err(invalid(
                                "unsigned history output aliases Git administrative data",
                            ));
                        }
                    }
                }
                Ok(m) if m.is_file() => {
                    native_file_ops::file_identity(p)?;
                }
                Ok(_) => return Err(invalid("history output traverses a nonregular entry")),
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(e),
            }
            current = p.parent();
        }
        Ok(())
    }
}
