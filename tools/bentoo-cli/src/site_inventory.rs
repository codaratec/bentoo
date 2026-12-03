// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Read-only site inventories. These algorithms preserve the original module's
//! literal strings and ordering; this command is never a publisher/release gate.
use regex::Regex;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet},
    fs::{self, File},
    io::{self, Read},
    path::{Component, Path, PathBuf},
    sync::OnceLock,
    time::SystemTime,
};

pub const AUTHORITY: &str = "scripts/site-inventory.mjs";
pub const AUTHORITY_SHA256: &str =
    "f2ae928ca238503c017ed84727203f2df80d1276ecb0e1ff9cb5f795e2bb801c";
const MAX_FILES: usize = 100_000;
const MAX_DIRECTORIES: usize = 16_384;
const MAX_ENTRIES: usize = 150_000;
const MAX_DEPTH: usize = 64;
const MAX_FILE_BYTES: u64 = 512 * 1024 * 1024;
const MAX_TOTAL_BYTES: u64 = 8 * 1024 * 1024 * 1024;

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}
fn hash(bytes: impl AsRef<[u8]>) -> String {
    format!("{:x}", Sha256::digest(bytes.as_ref()))
}

pub fn planned_deletions(
    published: &[String],
    staged: &[String],
    excluded: &[String],
) -> Vec<String> {
    let have: HashSet<&str> = staged.iter().map(String::as_str).collect();
    published
        .iter()
        .filter(|path| !have.contains(path.as_str()))
        .filter(|path| {
            !excluded
                .iter()
                .any(|excluded| *path == excluded || path.starts_with(&format!("{excluded}/")))
        })
        .cloned()
        .collect()
}

fn pack_pattern() -> &'static Regex {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    // JavaScript's \d is ASCII; its dot excludes all four line terminators.
    // m[1] is deliberately NOT compared with m[2], and m[2] stays greedy.
    PATTERN.get_or_init(|| Regex::new(
        r"^releases/([^/]+)/packs/bento-([^/]+)-([0-9]+\.[0-9]+\.[0-9]+)-([^\r\n\u{2028}\u{2029}]+)\.pack\.json$"
    ).expect("fixed original pack expression"))
}
pub fn superseded_packs(published: &[String], staged: &[String]) -> Vec<String> {
    let mut staged_keys = HashMap::new();
    for path in staged {
        if let Some(m) = pack_pattern().captures(path) {
            // Keep the original separator collision and last-write-wins rule.
            staged_keys.insert(format!("{}\u{1f}{}", &m[2], &m[4]), m[3].to_string());
        }
    }
    published
        .iter()
        .filter(|path| {
            pack_pattern().captures(path).is_some_and(|m| {
                staged_keys
                    .get(&format!("{}\u{1f}{}", &m[2], &m[4]))
                    .is_some_and(|version| version != &m[3])
            })
        })
        .cloned()
        .collect()
}
pub fn group_deletions(deletions: &[String]) -> Vec<(String, usize)> {
    let mut groups: Vec<(String, usize)> = vec![];
    let mut positions = HashMap::new();
    for path in deletions {
        let top = path.split_once('/').map_or(path.as_str(), |(top, _)| top);
        let at = *positions.entry(top).or_insert_with(|| {
            groups.push((top.to_string(), 0));
            groups.len() - 1
        });
        groups[at].1 += 1;
    }
    groups
}

fn linked(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        metadata.file_type().is_symlink() || metadata.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        metadata.file_type().is_symlink()
    }
}
fn git_component(name: &str) -> bool {
    name == ".git" || cfg!(windows) && name.eq_ignore_ascii_case(".git")
}
fn normal_path(path: &Path) -> io::Result<()> {
    if !path.is_absolute() {
        return Err(invalid("inventory paths must be absolute"));
    }
    for component in path.components() {
        if matches!(component, Component::ParentDir | Component::CurDir) {
            return Err(invalid(
                "inventory paths cannot contain relative components",
            ));
        }
        if let Component::Normal(name) = component {
            let name = name
                .to_str()
                .ok_or_else(|| invalid("non-UTF8/WTF8 inventory path"))?;
            if matches!(name, "." | "..") {
                return Err(invalid("inventory paths cannot hide dot components"));
            }
            if cfg!(windows) && name.contains(['/', '\\']) {
                return Err(invalid(
                    "separator hidden inside a verbatim inventory component",
                ));
            }
            if git_component(name) {
                return Err(invalid("Git metadata is outside the inventory capability"));
            }
        }
    }
    Ok(())
}
fn canonical_directory(path: &Path) -> io::Result<PathBuf> {
    let original = open(path, true)?;
    let before = stamp(&original)?;
    let canonical = path.canonicalize()?;
    if stamp(&open(&canonical, true)?)? != before || stamp(&open(path, true)?)? != before {
        return Err(invalid(
            "inventory root changed while resolving its canonical path",
        ));
    }
    Ok(canonical)
}
fn host_path(path: &Path) -> PathBuf {
    #[cfg(windows)]
    {
        let text = path.to_string_lossy();
        if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
            return PathBuf::from(format!(r"\\{rest}"));
        }
        if let Some(rest) = text.strip_prefix(r"\\?\") {
            return PathBuf::from(rest);
        }
    }
    path.to_path_buf()
}
struct Opened {
    file: File,
    _ancestors: Vec<File>,
}
impl std::ops::Deref for Opened {
    type Target = File;
    fn deref(&self) -> &File {
        &self.file
    }
}
impl std::ops::DerefMut for Opened {
    fn deref_mut(&mut self) -> &mut File {
        &mut self.file
    }
}
fn open(path: &Path, directory: bool) -> io::Result<Opened> {
    normal_path(path)?;
    #[cfg(windows)]
    let (file, held) = {
        use std::os::windows::fs::OpenOptionsExt;
        let mut current = PathBuf::new();
        let mut held = vec![];
        let components = path.components().collect::<Vec<_>>();
        let mut last = None;
        for (at, component) in components.iter().enumerate() {
            current.push(component.as_os_str());
            if matches!(component, Component::Prefix(_)) {
                continue;
            }
            let is_directory = at + 1 < components.len() || directory;
            let file = fs::OpenOptions::new()
                .read(true)
                .share_mode(3)
                .custom_flags(0x00200000 | if is_directory { 0x02000000 } else { 0 })
                .open(&current)?;
            let metadata = file.metadata()?;
            if linked(&metadata) || is_directory && !metadata.is_dir() {
                return Err(invalid(
                    "inventory ancestor changed type or became a reparse point",
                ));
            }
            if at + 1 == components.len() {
                last = Some(file);
            } else {
                held.push(file);
            }
        }
        (
            last.ok_or_else(|| invalid("missing inventory path handle"))?,
            held,
        )
    };
    #[cfg(target_os = "linux")]
    let (file, held) = {
        use std::{
            ffi::CString,
            os::{
                fd::{AsRawFd, FromRawFd},
                unix::ffi::OsStrExt,
            },
        };
        unsafe extern "C" {
            fn openat(fd: i32, name: *const std::ffi::c_char, flags: i32, ...) -> i32;
        }
        let mut held = vec![File::open("/")?];
        let parts = path
            .components()
            .filter_map(|part| {
                if let Component::Normal(name) = part {
                    Some(name)
                } else {
                    None
                }
            })
            .collect::<Vec<_>>();
        if parts.is_empty() {
            return Ok(Opened {
                file: held.pop().unwrap(),
                _ancestors: held,
            });
        }
        for (at, name) in parts.iter().enumerate() {
            let name = CString::new(name.as_bytes()).map_err(invalid)?;
            // SAFETY: each descriptor owns a verified directory; paths contain
            // one component only. NOFOLLOW applies to EVERY component,
            // NONBLOCK refuses a raced FIFO before reading, CLOEXEC avoids leaks.
            let fd = unsafe {
                openat(
                    held.last().unwrap().as_raw_fd(),
                    name.as_ptr(),
                    0x20000
                        | 0x800
                        | 0x80000
                        | if at + 1 < parts.len() || directory {
                            0x10000
                        } else {
                            0
                        },
                )
            };
            if fd < 0 {
                return Err(io::Error::last_os_error());
            }
            // SAFETY: openat returned a fresh, uniquely owned descriptor.
            held.push(unsafe { File::from_raw_fd(fd) });
        }
        (held.pop().unwrap(), held)
    };
    #[cfg(not(any(windows, target_os = "linux")))]
    return Err(invalid(
        "safe inventory opens are unreviewed on this platform",
    ));
    #[cfg(any(windows, target_os = "linux"))]
    {
        let metadata = file.metadata()?;
        if linked(&metadata)
            || if directory {
                !metadata.is_dir()
            } else {
                !metadata.is_file()
            }
        {
            return Err(invalid("inventory input changed type or became linked"));
        }
        Ok(Opened {
            file,
            _ancestors: held,
        })
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
struct Stamp {
    volume: u64,
    identity: [u8; 16],
    bytes: u64,
    modified: SystemTime,
}
fn stamp(file: &Opened) -> io::Result<Stamp> {
    let metadata = file.metadata()?;
    #[cfg(windows)]
    let (volume, identity) = {
        use std::{ffi::c_void, os::windows::io::AsRawHandle};
        #[repr(C)]
        struct FileIdInfo {
            volume: u64,
            id: [u8; 16],
        }
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetFileInformationByHandleEx(
                handle: *mut c_void,
                class: i32,
                info: *mut c_void,
                size: u32,
            ) -> i32;
        }
        let mut info = FileIdInfo {
            volume: 0,
            id: [0; 16],
        };
        // SAFETY: the live handle and aligned FILE_ID_INFO buffer have the
        // documented FileIdInfo=18 layout, including 128-bit ReFS identifiers.
        if unsafe {
            GetFileInformationByHandleEx(
                file.as_raw_handle(),
                18,
                (&mut info as *mut FileIdInfo).cast(),
                std::mem::size_of::<FileIdInfo>() as u32,
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        (info.volume, info.id)
    };
    #[cfg(target_os = "linux")]
    let (volume, identity) = {
        use std::os::unix::fs::MetadataExt;
        let mut id = [0; 16];
        id[..8].copy_from_slice(&metadata.ino().to_le_bytes());
        (metadata.dev(), id)
    };
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = metadata;
        return Err(invalid(
            "inventory identity/order is not reviewed on this platform",
        ));
    }
    #[cfg(any(windows, target_os = "linux"))]
    Ok(Stamp {
        volume,
        identity,
        bytes: metadata.len(),
        modified: metadata.modified()?,
    })
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct FileEntry {
    pub path: String,
    pub bytes: u64,
    pub sha256: String,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct DirectoryEntry {
    pub name: String,
    pub kind: &'static str,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Directory {
    pub path: String,
    pub entries: Vec<DirectoryEntry>,
    pub sha256: String,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub root: PathBuf,
    pub files: Vec<FileEntry>,
    pub directories: Vec<Directory>,
    file_stamps: Vec<Stamp>,
    directory_stamps: Vec<Stamp>,
}
struct Capture {
    snapshot: Snapshot,
    total_bytes: u64,
    total_entries: usize,
}
fn relative(root: &Path, path: &Path) -> io::Result<String> {
    path.strip_prefix(root)
        .map_err(invalid)?
        .to_str()
        .map(str::to_string)
        .ok_or_else(|| invalid("non-UTF8/WTF8 relative inventory path"))
}
fn read_directory(path: &Path) -> io::Result<(Vec<DirectoryEntry>, Stamp)> {
    let file = open(path, true)?;
    let before = stamp(&file)?;
    let mut entries = vec![];
    #[cfg(target_os = "linux")]
    let scan = {
        use std::os::fd::AsRawFd;
        PathBuf::from(format!("/proc/self/fd/{}", file.as_raw_fd()))
    };
    #[cfg(not(target_os = "linux"))]
    let scan = path.to_path_buf();
    for entry in fs::read_dir(scan)? {
        let entry = entry?;
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| invalid("non-UTF8/WTF8 inventory entry"))?;
        // The original rule skips this exact name without stat'ing or entering
        // it. Other case aliases on Windows fail closed instead of exposing Git.
        let kind = if name == ".git" {
            "git-metadata-not-read"
        } else {
            if cfg!(windows) && git_component(&name) {
                return Err(invalid("unreviewed Git metadata case alias"));
            }
            let metadata = fs::symlink_metadata(entry.path())?;
            if linked(&metadata) {
                return Err(invalid("inventory contains a link/reparse point"));
            }
            if metadata.is_file() {
                "file"
            } else if metadata.is_dir() {
                "directory"
            } else {
                return Err(invalid("inventory contains a nonregular filesystem entry"));
            }
        };
        entries.push(DirectoryEntry { name, kind });
        if entries.len() > MAX_ENTRIES {
            return Err(invalid("inventory directory entry budget"));
        }
    }
    #[cfg(target_os = "linux")]
    entries.sort_by(|a, b| a.name.as_bytes().cmp(b.name.as_bytes()));
    if stamp(&file)? != before || stamp(&open(path, true)?)? != before {
        return Err(invalid("directory changed while it was inventoried"));
    }
    Ok((entries, before))
}
fn read_file(root: &Path, path: &Path) -> io::Result<(FileEntry, Stamp)> {
    let mut file = open(path, false)?;
    let before = stamp(&file)?;
    if before.bytes > MAX_FILE_BYTES {
        return Err(invalid("inventory file byte budget"));
    }
    let mut sha = Sha256::new();
    let mut bytes = 0u64;
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        bytes = bytes
            .checked_add(n as u64)
            .ok_or_else(|| invalid("inventory byte overflow"))?;
        if bytes > MAX_FILE_BYTES {
            return Err(invalid("inventory file grew beyond its byte budget"));
        }
        sha.update(&buffer[..n]);
    }
    if bytes != before.bytes || stamp(&file)? != before || stamp(&open(path, false)?)? != before {
        return Err(invalid("file changed while it was hashed"));
    }
    Ok((
        FileEntry {
            path: relative(root, path)?,
            bytes,
            sha256: format!("{:x}", sha.finalize()),
        },
        before,
    ))
}
impl Capture {
    fn directory(&mut self, path: &Path, depth: usize) -> io::Result<()> {
        if depth > MAX_DEPTH || self.snapshot.directories.len() >= MAX_DIRECTORIES {
            return Err(invalid("inventory directory/depth budget"));
        }
        let (entries, stamp) = read_directory(path)?;
        self.total_entries += entries.len();
        if self.total_entries > MAX_ENTRIES {
            return Err(invalid("inventory total entry budget"));
        }
        self.snapshot.directories.push(Directory {
            path: relative(&self.snapshot.root, path)?,
            sha256: hash(serde_json::to_vec(&entries).map_err(invalid)?),
            entries: entries.clone(),
        });
        self.snapshot.directory_stamps.push(stamp);
        for entry in entries {
            let child = path.join(entry.name);
            match entry.kind {
                "git-metadata-not-read" => {}
                "directory" => self.directory(&child, depth + 1)?,
                "file" => {
                    if self.snapshot.files.len() >= MAX_FILES {
                        return Err(invalid("inventory file count budget"));
                    }
                    let (file, stamp) = read_file(&self.snapshot.root, &child)?;
                    self.total_bytes = self
                        .total_bytes
                        .checked_add(file.bytes)
                        .ok_or_else(|| invalid("inventory total byte overflow"))?;
                    if self.total_bytes > MAX_TOTAL_BYTES {
                        return Err(invalid("inventory total byte budget"));
                    }
                    self.snapshot.files.push(file);
                    self.snapshot.file_stamps.push(stamp);
                }
                _ => return Err(invalid("unknown inventory entry kind")),
            }
        }
        Ok(())
    }
}
impl Snapshot {
    pub fn capture(root: &Path) -> io::Result<Self> {
        if !cfg!(any(windows, target_os = "linux")) {
            return Err(invalid(
                "native inventory order is reviewed only on Windows/Linux",
            ));
        }
        let root = canonical_directory(root)?;
        let mut capture = Capture {
            snapshot: Self {
                root,
                files: vec![],
                directories: vec![],
                file_stamps: vec![],
                directory_stamps: vec![],
            },
            total_bytes: 0,
            total_entries: 0,
        };
        let root = capture.snapshot.root.clone();
        capture.directory(&root, 0)?;
        Ok(capture.snapshot)
    }
    pub fn verify(&self) -> io::Result<()> {
        if *self != Self::capture(&self.root)? {
            return Err(invalid("inventory tree changed during preflight"));
        }
        Ok(())
    }
    pub fn paths(&self) -> Vec<String> {
        self.files.iter().map(|file| file.path.clone()).collect()
    }
}
pub fn walk(root: &Path) -> io::Result<Vec<String>> {
    let snapshot = Snapshot::capture(root)?;
    snapshot.verify()?;
    Ok(snapshot.paths())
}

pub fn check_authority(root: &Path) -> io::Result<()> {
    let path = root.join(Path::new(AUTHORITY).components().collect::<PathBuf>());
    let mut file = open(&path, false)?;
    let mut bytes = vec![];
    file.by_ref().take(128 * 1024 + 1).read_to_end(&mut bytes)?;
    if bytes.len() > 128 * 1024 {
        return Err(invalid("site inventory authority byte budget"));
    }
    let source = String::from_utf8(bytes).map_err(invalid)?;
    if hash(source.replace("\r\n", "\n")) != AUTHORITY_SHA256 {
        return Err(invalid("complete original site-inventory authority changed; review before updating its fixed pin"));
    }
    Ok(())
}
#[derive(Clone, Debug, Default)]
pub struct Options {
    pub staged: Option<PathBuf>,
    pub published: Option<PathBuf>,
    pub excluded: Vec<String>,
    pub json: bool,
}
#[derive(Serialize)]
pub struct TreeReport {
    pub root: PathBuf,
    pub files: Vec<FileEntry>,
    pub directories: Vec<Directory>,
}
#[derive(Serialize)]
pub struct Report {
    pub read_only: bool,
    pub inventory_complete: bool,
    pub is_release_gate: bool,
    pub release_eligible: bool,
    pub scope: &'static str,
    pub path_semantics: &'static str,
    pub authority: &'static str,
    pub authority_sha256: &'static str,
    pub staged: TreeReport,
    pub published: TreeReport,
    pub excluded: Vec<String>,
    pub planned_deletions: Vec<String>,
    pub superseded_packs: Vec<String>,
    pub deletions: Vec<String>,
    pub groups: Vec<(String, usize)>,
}
pub fn inspect(root: &Path, options: &Options) -> io::Result<Report> {
    check_authority(root)?;
    let staged = Snapshot::capture(
        options
            .staged
            .as_deref()
            .ok_or_else(|| invalid("--staged DIR is required"))?,
    )?;
    let published = Snapshot::capture(
        options
            .published
            .as_deref()
            .ok_or_else(|| invalid("--published DIR is required"))?,
    )?;
    let staged_paths = staged.paths();
    let published_paths = published.paths();
    let planned = planned_deletions(&published_paths, &staged_paths, &options.excluded);
    let superseded = superseded_packs(&published_paths, &staged_paths);
    let superseded_set: HashSet<&str> = superseded.iter().map(String::as_str).collect();
    let deletions: Vec<String> = planned
        .iter()
        .filter(|path| !superseded_set.contains(path.as_str()))
        .cloned()
        .collect();
    let groups = group_deletions(&deletions);
    staged.verify()?;
    published.verify()?;
    check_authority(root)?;
    Ok(Report {read_only:true,inventory_complete:true,is_release_gate:false,release_eligible:false,
        scope:"inventory only; no publisher, signing, account, monotonicity, release, or deployment gate is attested",
        path_semantics:if cfg!(windows){"original native Windows backslashes; excludes and pack/group expressions still use literal forward slashes"}else{"original native Linux paths; exact case and literal forward-slash matching"},
        authority:AUTHORITY,authority_sha256:AUTHORITY_SHA256,
        staged:TreeReport {root:host_path(&staged.root),files:staged.files,directories:staged.directories},
        published:TreeReport {root:host_path(&published.root),files:published.files,directories:published.directories},
        excluded:options.excluded.clone(),planned_deletions:planned,superseded_packs:superseded,deletions,groups})
}
pub fn handles(command: &str) -> bool {
    command == "site-inventory"
}
fn source_root(path: &Path) -> io::Result<PathBuf> {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()?.join(path)
    };
    let mut current = PathBuf::new();
    for component in absolute.components() {
        match component {
            Component::ParentDir => {
                if !current.pop() {
                    return Err(invalid("source root escapes its volume"));
                }
            }
            Component::CurDir => {}
            Component::Prefix(_) | Component::RootDir => current.push(component),
            Component::Normal(_) => {
                current.push(component);
                let _verified = open(&current, true)?;
            }
        }
    }
    canonical_directory(&current)
}
pub fn run(args: &[String], default_root: &Path) -> io::Result<()> {
    if args.first().is_none_or(|arg| !handles(arg)) {
        return Err(invalid("expected site-inventory command"));
    }
    let mut root = default_root.to_path_buf();
    let mut options = Options::default();
    let mut seen = HashSet::new();
    let mut at = 1;
    while at < args.len() {
        let flag = args[at].as_str();
        if flag != "--exclude" && !seen.insert(flag) {
            return Err(invalid(format!("duplicate site-inventory option {flag}")));
        }
        match flag {
            "--json" => {
                options.json = true;
                at += 1;
            }
            "--root" | "--staged" | "--published" | "--exclude" => {
                let value = args
                    .get(at + 1)
                    .filter(|value| !value.is_empty() && !value.starts_with('-'))
                    .ok_or_else(|| invalid(format!("{flag} requires a value")))?;
                match flag {
                    "--root" => root = value.into(),
                    "--staged" => options.staged = Some(value.into()),
                    "--published" => options.published = Some(value.into()),
                    _ => {
                        if value
                            .split('/')
                            .any(|part| part.is_empty() || part == "." || part == "..")
                            || Path::new(value).is_absolute()
                        {
                            return Err(invalid(
                                "exclusion must be a literal nonescaping relative prefix",
                            ));
                        }
                        options.excluded.push(value.clone());
                    }
                }
                at += 2;
            }
            _ => return Err(invalid(format!("unknown site-inventory option {flag}"))),
        }
    }
    let root = source_root(&root)?;
    // Remove only Windows' canonical verbatim carrier before joining caller
    // paths; ordinary Win32 path parsing then treats native separators exactly.
    // Inventory OUTPUT strings and pure algorithms are never slash-normalized.
    let base = host_path(&root);
    options.staged = options.staged.map(|path| base.join(path));
    options.published = options.published.map(|path| base.join(path));
    let report = inspect(&root, &options)?;
    if options.json {
        println!("{}", serde_json::to_string(&report).map_err(invalid)?);
    } else {
        println!("read-only inventory: {} staged, {} published files; {} planned deletions, {} superseded packs, {} remaining deletion candidates",report.staged.files.len(),report.published.files.len(),report.planned_deletions.len(),report.superseded_packs.len(),report.deletions.len());
        println!("{}", report.path_semantics);
        for (name, tree) in [("staged", &report.staged), ("published", &report.published)] {
            println!("{name} files (SHA-256, bytes, literal path):");
            for file in &tree.files {
                println!(
                    "  {} {} {}",
                    file.sha256,
                    file.bytes,
                    serde_json::to_string(&file.path).map_err(invalid)?
                );
            }
        }
        for (name, paths) in [
            ("planned deletions", &report.planned_deletions),
            ("superseded packs", &report.superseded_packs),
            ("remaining deletion candidates", &report.deletions),
        ] {
            println!("{name}:");
            for path in paths {
                println!("  {}", serde_json::to_string(path).map_err(invalid)?);
            }
        }
        for (group, count) in &report.groups {
            println!(
                "  {}: {count}",
                serde_json::to_string(group).map_err(invalid)?
            );
        }
        println!(
            "Inventory only. This is not a publisher or a release gate; no files were changed."
        );
    }
    Ok(())
}
