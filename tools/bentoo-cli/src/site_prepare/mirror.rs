// SPDX-License-Identifier: MIT
//! Replay the original rsync -a default quick check over owned byte trees.
//! This is a local file/metadata profile, never a network rsync implementation.
use super::*;
#[derive(Clone, Debug, Serialize)]
pub struct Change {
    pub path: String,
    pub action: &'static str,
    pub source_sha256: Option<String>,
    pub published_sha256: Option<String>,
    pub mirror_sha256: Option<String>,
    pub source_metadata: Option<tree::Metadata>,
    pub published_metadata: Option<tree::Metadata>,
    pub mirror_metadata: Option<tree::Metadata>,
    pub quick_check_hidden_difference: bool,
}
#[derive(Clone)]
pub struct Selection {
    pub source: bool,
    pub metadata: tree::Metadata,
    pub sha256: String,
}
pub struct Replay {
    pub files: BTreeMap<String, Selection>,
    pub directories: BTreeMap<String, tree::Metadata>,
    pub changes: Vec<Change>,
    pub deleted: Vec<String>,
    pub preserved: Vec<String>,
    pub hidden_differences: Vec<String>,
}
fn excluded(path: &str, patterns: &[String]) -> bool {
    // Every old --exclude pattern has no slash, so rsync matches a component
    // anywhere. The original deletion gate intentionally uses a different,
    // literal exact/prefix rule; the report retains both rather than merging.
    path.split('/')
        .any(|component| patterns.iter().any(|p| component == p))
}
fn attributes(source: &tree::Metadata, prior: &tree::Metadata, transfer: bool) -> tree::Metadata {
    let mut out = source.clone();
    if !transfer && source.modified_seconds == prior.modified_seconds {
        out.modified_nanos = prior.modified_nanos;
    }
    out
}
pub fn plan(
    source: &tree::Tree,
    published: &tree::Tree,
    patterns: &[String],
) -> io::Result<Replay> {
    let mut files = BTreeMap::new();
    let mut directories = BTreeMap::new();
    let mut changes = vec![];
    let mut deleted = vec![];
    let mut preserved = vec![];
    let mut hidden_differences = vec![];
    for (key, (entry, meta)) in &published.files {
        if excluded(key, patterns) {
            files.insert(
                key.clone(),
                Selection {
                    source: false,
                    metadata: meta.clone(),
                    sha256: entry.sha256.clone(),
                },
            );
            preserved.push(key.clone());
            changes.push(Change {
                path: key.clone(),
                action: "preserved-exclusion",
                source_sha256: source.files.get(key).map(|v| v.0.sha256.clone()),
                published_sha256: Some(entry.sha256.clone()),
                mirror_sha256: Some(entry.sha256.clone()),
                source_metadata: source.files.get(key).map(|v| v.1.clone()),
                published_metadata: Some(meta.clone()),
                mirror_metadata: Some(meta.clone()),
                quick_check_hidden_difference: false,
            });
        } else if !source.files.contains_key(key) {
            deleted.push(key.clone());
            changes.push(Change {
                path: key.clone(),
                action: "delete",
                source_sha256: None,
                published_sha256: Some(entry.sha256.clone()),
                mirror_sha256: None,
                source_metadata: None,
                published_metadata: Some(meta.clone()),
                mirror_metadata: None,
                quick_check_hidden_difference: false,
            });
        }
    }
    for (key, (entry, meta)) in &source.files {
        if excluded(key, patterns) {
            continue;
        }
        let prior = published.files.get(key);
        let transfer = prior.is_none_or(|(_, old)| {
            old.bytes != meta.bytes || old.modified_seconds != meta.modified_seconds
        });
        let hidden = !transfer && prior.is_some_and(|(old, _)| old.sha256 != entry.sha256);
        if hidden {
            hidden_differences.push(key.clone());
        }
        let next_meta =
            prior.map_or_else(|| meta.clone(), |(_, old)| attributes(meta, old, transfer));
        let sha = if transfer {
            entry.sha256.clone()
        } else {
            prior.unwrap().0.sha256.clone()
        };
        files.insert(
            key.clone(),
            Selection {
                source: transfer,
                metadata: next_meta.clone(),
                sha256: sha.clone(),
            },
        );
        changes.push(Change {
            path: key.clone(),
            action: if prior.is_none() {
                "create"
            } else if transfer {
                "transfer"
            } else if prior.is_some_and(|(_, old)| *old != next_meta) {
                "metadata"
            } else {
                "quick-check-skip"
            },
            source_sha256: Some(entry.sha256.clone()),
            published_sha256: prior.map(|v| v.0.sha256.clone()),
            mirror_sha256: Some(sha),
            source_metadata: Some(meta.clone()),
            published_metadata: prior.map(|v| v.1.clone()),
            mirror_metadata: Some(next_meta),
            quick_check_hidden_difference: hidden,
        });
    }
    for (key, meta) in &source.directories {
        if !excluded(key, patterns) {
            let next = published.directories.get(key).map_or_else(
                || meta.clone(),
                |old| attributes(meta, old, meta.modified_seconds != old.modified_seconds),
            );
            directories.insert(key.clone(), next);
        }
    }
    for (key, meta) in &published.directories {
        if excluded(key, patterns)
            || files.keys().any(|p| {
                p.strip_prefix(key).is_some_and(|s| s.starts_with('/')) && excluded(p, patterns)
            })
        {
            directories
                .entry(key.clone())
                .or_insert_with(|| meta.clone());
        }
    }
    // Exclusion-protected descendants cannot be discarded to satisfy a new
    // source file. Native preparation fails instead of fabricating a tree an
    // actual rsync receiver could not produce.
    for key in files.keys() {
        if files
            .keys()
            .any(|other| other.strip_prefix(key).is_some_and(|s| s.starts_with('/')))
            || directories.contains_key(key)
        {
            return Err(invalid(format!(
                "mirror file/directory or protected-exclusion conflict: {key}"
            )));
        }
    }
    if !directories.contains_key("") {
        directories.insert(
            String::new(),
            source
                .directories
                .get("")
                .ok_or_else(|| invalid("staged inventory has no root directory"))?
                .clone(),
        );
    }
    Ok(Replay {
        files,
        directories,
        changes,
        deleted,
        preserved,
        hidden_differences,
    })
}
impl Replay {
    pub fn materialize(
        &self,
        source: &tree::Tree,
        published: &tree::Tree,
        target: &Path,
    ) -> io::Result<()> {
        fs::create_dir(target)?;
        for key in self.directories.keys().filter(|k| !k.is_empty()) {
            fs::create_dir_all(tree::path(target, key)?)?;
        }
        for (key, selection) in &self.files {
            let bytes = if selection.source {
                source.read(key)?
            } else {
                published.read(key)?
            };
            if hash(&bytes) != selection.sha256 {
                return Err(invalid("mirror selected bytes differ from planned digest"));
            }
            let file = tree::path(target, key)?;
            if let Some(parent) = file.parent() {
                fs::create_dir_all(parent)?;
            }
            tree::write_new(&file, &bytes)?;
            tree::apply_metadata(&file, &selection.metadata, false)?;
        }
        let mut directories = self.directories.iter().collect::<Vec<_>>();
        directories.sort_by_key(|(key, _)| {
            std::cmp::Reverse(key.matches('/').count() + usize::from(!key.is_empty()))
        });
        for (key, metadata) in directories {
            tree::apply_metadata(&tree::path(target, key)?, metadata, true)?;
        }
        source.verify()?;
        published.verify()?;
        Ok(())
    }
}
