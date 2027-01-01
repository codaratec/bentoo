// SPDX-License-Identifier: MIT
use super::*;
use serde::Serialize;
use std::io::Read;

const MAX_FILES: usize = 1280;
const MAX_FILE: u64 = 4 * 1024 * 1024;
const MAX_TOTAL: usize = 32 * 1024 * 1024;

#[derive(Serialize)]
pub(super) struct Input {
    pub sha256: String,
    pub bytes: usize,
    #[serde(skip)]
    pub content: Vec<u8>,
}
pub(super) struct Snapshot {
    pub root: PathBuf,
    pub files: BTreeMap<String, Input>,
    pub directories: BTreeMap<String, directories::Directory>,
    names: BTreeSet<String>,
    missing: BTreeSet<String>,
}
fn names(root: &Path) -> io::Result<BTreeSet<String>> {
    let program = std::env::var_os("BENTOO_GIT").unwrap_or_else(|| "git".into());
    let output = Command::new(program)
        .arg("-C")
        .arg(host_path(root))
        .args([
            "ls-files",
            "--cached",
            "--others",
            "--exclude-standard",
            "-z",
        ])
        .stdin(std::process::Stdio::null())
        .output()?;
    if !output.status.success() || output.stdout.len() > 32 * 1024 * 1024 {
        return Err(invalid(
            "cannot obtain bounded tracked/nonignored source inventory",
        ));
    }
    let mut names = BTreeSet::new();
    for name in output.stdout.split(|b| *b == 0).filter(|n| !n.is_empty()) {
        names.insert(std::str::from_utf8(name).map_err(invalid)?.to_string());
    }
    if names.len() > 100_000 {
        return Err(invalid("source inventory file budget"));
    }
    Ok(names)
}
pub(super) fn host_path(path: &Path) -> PathBuf {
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
pub(super) fn safe_path(root: &Path, name: &str) -> io::Result<PathBuf> {
    if name.is_empty()
        || name.contains(['\\', ':'])
        || name
            .split('/')
            .any(|p| p.is_empty() || p == "." || p == "..")
    {
        return Err(invalid("non-normal source-file path"));
    }
    let mut path = root.to_path_buf();
    for part in name.split('/') {
        path.push(part);
        let meta = fs::symlink_metadata(&path)?;
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if meta.file_attributes() & 0x400 != 0 {
                return Err(invalid("source-file reparse point refused"));
            }
        }
        if meta.file_type().is_symlink() {
            return Err(invalid("source-file link refused"));
        }
    }
    if !fs::metadata(&path)?.is_file() {
        return Err(invalid("source-file input is not regular"));
    }
    Ok(path)
}
fn read(root: &Path, name: &str) -> io::Result<Vec<u8>> {
    let path = safe_path(root, name)?;
    let mut file = fs::File::open(&path)?;
    if file.metadata()?.len() > MAX_FILE {
        return Err(invalid("source-file byte budget"));
    }
    let mut bytes = vec![];
    file.by_ref().take(MAX_FILE + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_FILE {
        return Err(invalid("source-file byte budget"));
    }
    Ok(bytes)
}
fn absent(root: &Path, name: &str) -> io::Result<()> {
    match safe_path(root, name) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            // safe_path has checked every existing ancestor for links/reparse
            // points. Require the direct parent to exist too: absence is an
            // explicit leaf state, never a wildcard for an absent subtree.
            let path = root.join(name);
            let parent = fs::symlink_metadata(
                path.parent()
                    .ok_or_else(|| invalid("missing source parent"))?,
            )?;
            if !parent.is_dir() || parent.file_type().is_symlink() {
                return Err(invalid("declared missing source has an invalid parent"));
            }
            Ok(())
        }
        _ => Err(invalid(format!(
            "reviewed missing source-file must remain absent and nonlinked: {name}"
        ))),
    }
}
impl Snapshot {
    #[cfg(test)]
    pub fn capture(root: &Path, paths: impl IntoIterator<Item = String>) -> io::Result<Self> {
        Self::capture_with_missing(root, paths, [])
    }
    #[cfg(test)]
    pub fn capture_with_missing(
        root: &Path,
        paths: impl IntoIterator<Item = String>,
        missing: impl IntoIterator<Item = String>,
    ) -> io::Result<Self> {
        Self::capture_with_rules(root, paths, missing, &[], false)
    }
    pub fn capture_with_rules(
        root: &Path,
        paths: impl IntoIterator<Item = String>,
        missing: impl IntoIterator<Item = String>,
        rules: &[directories::Rule],
        stat_only: bool,
    ) -> io::Result<Self> {
        let root = root.canonicalize()?;
        let names = names(&root)?;
        let (directories, dynamic) = directories::capture(&root, &names, rules)?;
        let mut requested: Vec<String> = paths.into_iter().collect();
        // Every captured directory entry is available for bounded `statSync`
        // classification, even when its extension is outside the reviewed
        // read scope; only its hash and byte count enter the audit table.
        if stat_only {
            for (name, directory) in &directories {
                if *name == "." || !directories::contains_dir(rules, name) {
                    continue;
                }
                for entry in &directory.entries {
                    if entry.kind == "file" {
                        requested.push(format!("{name}/{}", entry.name));
                    }
                }
            }
        }
        let mut files = BTreeMap::new();
        let mut total = 0;
        for path in requested.into_iter().chain(dynamic) {
            if files.contains_key(&path) {
                continue;
            }
            if !names.contains(&path) {
                return Err(invalid(format!(
                    "source is ignored or outside tracked/nonignored inventory: {path}"
                )));
            }
            let content = read(&root, &path)?;
            total += content.len();
            if total > MAX_TOTAL || files.len() >= MAX_FILES {
                return Err(invalid("source-file snapshot budget"));
            }
            files.insert(
                path,
                Input {
                    sha256: hash(&content),
                    bytes: content.len(),
                    content,
                },
            );
        }
        let missing = missing.into_iter().collect::<BTreeSet<_>>();
        if files.len() + missing.len() > MAX_FILES {
            return Err(invalid("source-file snapshot count budget"));
        }
        for path in &missing {
            if files.contains_key(path) {
                return Err(invalid(
                    "source-file cannot be both present and declared missing",
                ));
            }
            absent(&root, path)?;
        }
        Ok(Self {
            root,
            files,
            directories,
            names,
            missing,
        })
    }
    pub fn verify(&self) -> io::Result<()> {
        let current = names(&self.root)?;
        for (path, input) in &self.files {
            if !current.contains(path)
                || !self.names.contains(path)
                || hash(&read(&self.root, path)?) != input.sha256
            {
                return Err(invalid(format!(
                    "original source bytes changed during source-file rig: {path}"
                )));
            }
        }
        for path in &self.missing {
            absent(&self.root, path)?;
        }
        for (path, expected) in &self.directories {
            if directories::read(&self.root, path)? != *expected {
                return Err(invalid(format!(
                    "actual directory entries changed during source-file rig: {path}"
                )));
            }
        }
        Ok(())
    }
    pub fn is_missing(&self, name: &str) -> bool {
        self.missing.contains(name)
    }
    pub fn text(&self, name: &str) -> io::Result<&str> {
        let input = self
            .files
            .get(name)
            .ok_or_else(|| invalid("source absent from snapshot"))?;
        std::str::from_utf8(&input.content).map_err(invalid)
    }
    pub fn file_url(&self, name: &str) -> io::Result<String> {
        reqwest::Url::from_file_path(host_path(&self.root).join(name))
            .map(|url| url.to_string())
            .map_err(|_| invalid("original source file URL"))
    }
    #[cfg(test)]
    pub fn table(&self, reads: &[&str], missing: &[&str]) -> io::Result<Value> {
        self.table_with_directories(reads, missing, &[])
    }
    #[cfg(test)]
    pub fn table_with_directories(
        &self,
        reads: &[&str],
        missing: &[&str],
        rules: &[directories::Rule],
    ) -> io::Result<Value> {
        self.table_with_binary(reads, missing, rules, &[])
    }
    /// Admitted binary reads carry their complete base64 content next to the
    /// usual text/sha evidence; only explicitly reviewed paths may be listed.
    pub fn table_with_binary(
        &self,
        reads: &[&str],
        missing: &[&str],
        rules: &[directories::Rule],
        binary: &[&str],
    ) -> io::Result<Value> {
        use base64::{engine::general_purpose, Engine as _};
        let mut entries = serde_json::Map::new();
        for name in reads {
            let input = self
                .files
                .get(*name)
                .ok_or_else(|| invalid("read input absent from snapshot"))?;
            let path = host_path(&self.root)
                .join(name)
                .to_string_lossy()
                .into_owned();
            // Rust's lossy UTF-8 decoding preserves U+FEFF (unlike TextDecoder's default BOM stripping).
            let mut entry = json!({"path":name,"text":String::from_utf8_lossy(&input.content),"sha256":input.sha256,"bytes":input.bytes});
            if binary.contains(name) {
                entry["binary"] = json!(true);
                entry["base64"] = json!(general_purpose::STANDARD.encode(&input.content));
            }
            entries.insert(path, entry);
        }
        for name in missing {
            if !self.missing.contains(*name) {
                return Err(invalid("missing path was not captured as absent"));
            }
            let path = host_path(&self.root)
                .join(name)
                .to_string_lossy()
                .into_owned();
            entries.insert(path, json!({"path":name,"missing":true}));
        }
        for (name, directory) in &self.directories {
            if !directories::contains_dir(rules, name) {
                continue;
            }
            let path = if *name == "." {
                host_path(&self.root).to_string_lossy().into_owned()
            } else {
                host_path(&self.root)
                    .join(name)
                    .to_string_lossy()
                    .into_owned()
            };
            entries.insert(path,json!({"path":name,"directory":true,"sha256":directory.sha256,"entries":directory.entries,"order_mode":directory.order_mode}));
            if *name == "." {
                continue;
            }
            for child in &directory.entries {
                if child.kind != "file" {
                    continue;
                }
                let rel = format!("{name}/{}", child.name);
                if entries.contains_key(
                    &host_path(&self.root)
                        .join(&rel)
                        .to_string_lossy()
                        .into_owned(),
                ) {
                    continue;
                }
                if let Some(input) = self.files.get(&rel) {
                    let path = host_path(&self.root)
                        .join(&rel)
                        .to_string_lossy()
                        .into_owned();
                    entries.insert(
                        path,
                        json!({"path":rel,"stat_only":true,"sha256":input.sha256,"bytes":input.bytes}),
                    );
                }
            }
        }
        Ok(Value::Object(entries))
    }
}
