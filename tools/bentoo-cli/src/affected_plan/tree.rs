// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Immutable Git/working-tree byte views. No checkout, fetch or shell execution.
use super::{invalid, normalize};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    io::{self, BufRead, Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::atomic::{AtomicU64, Ordering},
};
const MAX_FILE: usize = 64 << 20;
const MAX_TOTAL: usize = 512 << 20;
pub fn git(root: &Path, args: &[&str]) -> io::Result<Vec<u8>> {
    let out = Command::new(git_binary())
        .arg("-C")
        .arg(root)
        .args(args)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .output()?;
    if !out.status.success() {
        return Err(invalid(format!(
            "git {}: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr)
        )));
    }
    if out.stdout.len() > MAX_TOTAL {
        return Err(invalid("Git output exceeds the plan byte budget"));
    }
    Ok(out.stdout)
}
fn git_binary() -> std::ffi::OsString {
    std::env::var_os("BENTOO_GIT").unwrap_or_else(|| "git".into())
}
fn text(root: &Path, args: &[&str]) -> io::Result<String> {
    String::from_utf8(git(root, args)?).map_err(invalid)
}
pub fn commit(root: &Path, revision: &str) -> io::Result<String> {
    let value = text(
        root,
        &[
            "rev-parse",
            "--verify",
            "--end-of-options",
            &format!("{revision}^{{commit}}"),
        ],
    )?;
    let value = value.trim();
    if !matches!(value.len(), 40 | 64) || !value.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(invalid("Git did not return an exact commit id"));
    }
    Ok(value.into())
}
#[derive(Debug, Clone, Serialize)]
pub struct Base {
    pub sha: String,
    pub how: String,
    pub shallow: bool,
}
pub const REPAIR:&str="This clone is SHALLOW: its history is cut off. To repair it, run: git fetch --unshallow origin main. That changes the shared clone; the native planner never fetches for you.";
pub fn base_for(root: &Path, reference: Option<&str>, head: &str) -> io::Result<Base> {
    let explicit = reference.filter(|r| !r.is_empty());
    let name = explicit.unwrap_or("refs/remotes/origin/main");
    let shallow = text(root, &["rev-parse", "--is-shallow-repository"])?.trim() == "true";
    let fix = if shallow {
        format!("\n{REPAIR}")
    } else {
        String::new()
    };
    let tip = commit(root, name).map_err(|_| invalid(format!("no commit {name}{fix}")))?;
    let at = commit(root, head)?;
    let common = text(root, &["merge-base", &tip, &at])
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    if common.is_none() && !(explicit.is_some() && shallow) {
        return Err(invalid(format!(
            "{name} and {head} have no common ancestor{fix}"
        )));
    }
    if explicit.is_none() && shallow {
        return Err(invalid(format!(
            "the merge-base with origin/main cannot be trusted{fix}"
        )));
    }
    Ok(Base {
        sha: if explicit.is_some() {
            tip.clone()
        } else {
            common.unwrap()
        },
        how: if explicit.is_some() {
            format!("given: {name}")
        } else {
            format!("merge-base of {head} and origin/main {}", &tip[..10])
        },
        shallow,
    })
}
pub fn changed_files(root: &Path, reference: &str, head: Option<&str>) -> io::Result<Vec<String>> {
    let base = commit(root, reference)?;
    let at = commit(root, head.unwrap_or("HEAD"))?;
    let mut files = std::collections::BTreeSet::new();
    for bytes in [
        Some(git(
            root,
            &["diff", "--name-only", "--no-renames", "-z", &base, &at],
        )?),
        if head.is_none() {
            Some(git(
                root,
                &["diff", "--name-only", "--no-renames", "-z", "HEAD"],
            )?)
        } else {
            None
        },
        if head.is_none() {
            Some(git(root, &["ls-files", "-o", "--exclude-standard", "-z"])?)
        } else {
            None
        },
    ]
    .into_iter()
    .flatten()
    {
        for item in bytes.split(|b| *b == 0).filter(|b| !b.is_empty()) {
            let name = String::from_utf8(item.to_vec()).map_err(invalid)?;
            files.insert(safe_name(&name)?);
        }
    }
    Ok(files.into_iter().collect())
}
fn safe_name(name: &str) -> io::Result<String> {
    if name.is_empty()
        || name.contains(['\0', '\\'])
        || name.starts_with('/')
        || name.contains(':')
        || normalize(name).as_deref() != Some(name)
    {
        return Err(invalid(format!("unsupported Git path {name:?}")));
    }
    Ok(name.into())
}
pub fn previous_tag(root: &Path, app: &str, head: &str) -> io::Result<Option<String>> {
    let at = commit(root, head)?;
    let prefix = if app == "slides" {
        String::new()
    } else {
        format!("{app}-")
    };
    let raw = text(
        root,
        &[
            "tag",
            "--merged",
            &at,
            "--list",
            &format!("{prefix}v[0-9]*"),
        ],
    )?;
    let mut tags = vec![];
    for tag in raw.lines() {
        let Some(version) = tag.strip_prefix(&format!("{prefix}v")) else {
            continue;
        };
        let fields: Vec<_> = version.split('.').collect();
        if fields.len() != 3
            || fields
                .iter()
                .any(|f| f.is_empty() || !f.bytes().all(|b| b.is_ascii_digit()))
        {
            continue;
        }
        // Compare arbitrarily large decimal components without JS floating point loss.
        tags.push((
            tag.to_string(),
            fields
                .iter()
                .map(|s| {
                    let v = s.trim_start_matches('0');
                    if v.is_empty() {
                        "0".to_string()
                    } else {
                        v.to_string()
                    }
                })
                .collect::<Vec<_>>(),
        ));
    }
    tags.sort_by(|a, b| {
        for (x, y) in a.1.iter().zip(&b.1) {
            let order = y.len().cmp(&x.len()).then_with(|| y.cmp(x));
            if order != std::cmp::Ordering::Equal {
                return order;
            }
        }
        a.0.cmp(&b.0)
    });
    for (tag, _) in tags {
        if commit(root, &tag)? != at {
            return Ok(Some(tag));
        }
    }
    Ok(None)
}
#[derive(Debug, Clone, Serialize)]
pub struct TreeView {
    pub files: Vec<String>,
    pub commit: Option<String>,
    pub sha256: String,
    #[serde(skip)]
    pub contents: BTreeMap<String, Vec<u8>>,
}
impl TreeView {
    pub fn load(root: &Path, head: Option<&str>) -> io::Result<Self> {
        if let Some(head) = head {
            return Self::historical(root, &commit(root, head)?);
        }
        if !git(root, &["ls-files", "-u", "-z"])?.is_empty() {
            return Err(invalid("cannot plan an unresolved index"));
        }
        let listed = git(root, &["ls-files", "-co", "--exclude-standard", "-z"])?;
        let mut contents = BTreeMap::new();
        let mut total = 0usize;
        for raw in listed.split(|b| *b == 0).filter(|b| !b.is_empty()) {
            let name = safe_name(std::str::from_utf8(raw).map_err(invalid)?)?;
            let path = root.join(&name);
            let mut ancestor = root.to_path_buf();
            let mut missing = false;
            for part in name.split('/') {
                ancestor.push(part);
                let meta = match fs::symlink_metadata(&ancestor) {
                    Ok(m) => m,
                    Err(e) if e.kind() == io::ErrorKind::NotFound => {
                        missing = true;
                        break;
                    }
                    Err(e) => return Err(e),
                };
                if meta.file_type().is_symlink() {
                    return Err(invalid(format!(
                        "source view refuses a linked path: {name}"
                    )));
                }
            }
            if missing || !path.is_file() {
                continue;
            }
            let file = fs::File::open(&path)?;
            if file.metadata()?.len() > MAX_FILE as u64 {
                return Err(invalid(format!("source exceeds file budget: {name}")));
            }
            let mut bytes = vec![];
            file.take((MAX_FILE + 1) as u64).read_to_end(&mut bytes)?;
            total = total
                .checked_add(bytes.len())
                .ok_or_else(|| invalid("source byte overflow"))?;
            if bytes.len() > MAX_FILE || total > MAX_TOTAL {
                return Err(invalid("source view exceeds bounded budget"));
            }
            contents.insert(name, bytes);
        }
        Self::new(contents, None)
    }
    fn historical(root: &Path, head: &str) -> io::Result<Self> {
        let tree = git(root, &["ls-tree", "-rz", "--full-tree", head])?;
        let mut objects = vec![];
        for row in tree.split(|b| *b == 0).filter(|b| !b.is_empty()) {
            let row = std::str::from_utf8(row).map_err(invalid)?;
            let (header, name) = row
                .split_once('\t')
                .ok_or_else(|| invalid("malformed Git tree record"))?;
            let fields: Vec<_> = header.split(' ').collect();
            if fields.len() != 3 || fields[1] != "blob" || !matches!(fields[0], "100644" | "100755")
            {
                return Err(invalid(format!(
                    "historical source view refuses a link or submodule: {name}"
                )));
            }
            objects.push((safe_name(name)?, fields[2].to_string()));
        }
        if objects.len() > 100_000 {
            return Err(invalid("source view exceeds file-count budget"));
        }
        let mut child = Command::new(git_binary())
            .arg("-C")
            .arg(root)
            .args(["cat-file", "--batch"])
            .env("GIT_OPTIONAL_LOCKS", "0")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let input = objects
            .iter()
            .map(|(_, oid)| format!("{oid}\n"))
            .collect::<String>();
        let mut stdin = child
            .stdin
            .take()
            .ok_or_else(|| invalid("Git batch stdin unavailable"))?;
        let writer = std::thread::spawn(move || stdin.write_all(input.as_bytes()));
        let mut stdout = io::BufReader::new(
            child
                .stdout
                .take()
                .ok_or_else(|| invalid("Git batch stdout unavailable"))?,
        );
        let result = (|| {
            let mut contents = BTreeMap::new();
            let mut total = 0usize;
            for (name, oid) in objects {
                let mut line = String::new();
                stdout.by_ref().take(4097).read_line(&mut line)?;
                let f: Vec<_> = line.split_whitespace().collect();
                if line.len() > 4096 || f.len() != 3 || f[0] != oid || f[1] != "blob" {
                    return Err(invalid("malformed Git batch frame"));
                }
                let size = f[2].parse::<usize>().map_err(invalid)?;
                total = total
                    .checked_add(size)
                    .ok_or_else(|| invalid("source byte overflow"))?;
                if size > MAX_FILE || total > MAX_TOTAL {
                    return Err(invalid("historical source view exceeds byte budget"));
                }
                let mut bytes = vec![0; size];
                stdout.read_exact(&mut bytes)?;
                let mut newline = [0];
                stdout.read_exact(&mut newline)?;
                if newline[0] != b'\n' {
                    return Err(invalid("Git batch blob terminator missing"));
                }
                contents.insert(name, bytes);
            }
            Ok(contents)
        })();
        if result.is_err() {
            let _ = child.kill();
        }
        writer
            .join()
            .map_err(|_| invalid("Git batch writer panicked"))??;
        let status = child.wait()?;
        if !status.success() {
            return Err(invalid("Git batch process failed"));
        }
        Self::new(result?, Some(head.into()))
    }
    pub fn new(contents: BTreeMap<String, Vec<u8>>, commit: Option<String>) -> io::Result<Self> {
        let mut digest = Sha256::new();
        for (name, bytes) in &contents {
            safe_name(name)?;
            digest.update(name.as_bytes());
            digest.update([0]);
            digest.update((bytes.len() as u64).to_be_bytes());
            digest.update(bytes);
        }
        Ok(Self {
            files: contents.keys().cloned().collect(),
            commit,
            sha256: format!("{:x}", digest.finalize()),
            contents,
        })
    }
    pub fn read(&self, name: &str) -> Option<String> {
        self.contents
            .get(name)
            .map(|b| String::from_utf8_lossy(b).into_owned())
    }
}
pub struct Snapshot {
    pub path: PathBuf,
    parent: PathBuf,
}
impl Snapshot {
    pub fn new(view: &TreeView) -> io::Result<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let parent = std::env::temp_dir().canonicalize()?;
        let path = parent.join(format!(
            "bentoo-plan-snapshot-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path)?;
        let snapshot = Self { path, parent };
        for (name, bytes) in &view.contents {
            let file = snapshot.path.join(name);
            if let Some(dir) = file.parent() {
                fs::create_dir_all(dir)?;
            }
            fs::write(file, bytes)?;
        }
        Ok(snapshot)
    }
}
impl Drop for Snapshot {
    fn drop(&mut self) {
        if self.path.parent() == Some(self.parent.as_path())
            && self
                .path
                .file_name()
                .is_some_and(|s| s.to_string_lossy().starts_with("bentoo-plan-snapshot-"))
        {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}
