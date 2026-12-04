// SPDX-License-Identifier: MIT
//! Literal first-party entry declarations, not a transitive runtime proof.
#[path = "node_entry_audit/commands.rs"]
mod commands;
#[path = "node_entry_audit/formats.rs"]
mod formats;
#[cfg(test)]
#[path = "node_entry_audit/tests.rs"]
mod tests;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::Path,
};
const MAX_FILES: usize = 100_000;
const MAX_FILE: u64 = 2 << 20;
const MAX_TOTAL: usize = 32 << 20;
const EXCLUDED: &[&str] = &[
    ".git",
    ".worktrees",
    ".cache",
    "node_modules",
    "target",
    "dist",
    "dist-single",
    "dist-sealtest",
    "site",
    "fixtures",
    "__fixtures__",
    "vendor",
    "vendored",
    "third_party",
    "third-party",
    "working",
    "testing",
    ".gradle",
    "DerivedData",
];
fn invalid(s: impl std::fmt::Display) -> io::Error {
    io::Error::other(s.to_string())
}
fn hash(b: impl AsRef<[u8]>) -> String {
    format!("{:x}", Sha256::digest(b.as_ref()))
}
fn pointer(s: &str) -> String {
    s.replace('~', "~0").replace('/', "~1")
}
fn text(bytes: &[u8]) -> io::Result<&str> {
    std::str::from_utf8(bytes).map_err(invalid)
}

#[derive(Default)]
struct Files {
    candidates: BTreeSet<String>,
    excluded: BTreeMap<String, usize>,
    visited: usize,
}
fn source_launcher(path: &str) -> bool {
    if path.split('/').any(|p| p == "src") {
        return false;
    }
    let name = path.rsplit('/').next().unwrap_or(path);
    let extension = name.rsplit('.').next().unwrap_or("");
    if !matches!(
        extension,
        "mjs" | "cjs" | "js" | "ts" | "sh" | "ps1" | "cmd" | "bat"
    ) {
        return false;
    }
    true
}
fn candidate(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    name == "package.json"
        || name == "package-lock.json"
        || name.starts_with("Dockerfile")
        || name.ends_with(".Dockerfile")
        || name.starts_with("Procfile")
        || matches!(
            name,
            "compose.yml" | "compose.yaml" | "docker-compose.yml" | "docker-compose.yaml"
        )
        || matches!(path, ".claude/launch.json" | ".vscode/launch.json")
        || source_launcher(path)
}
fn walk(root: &Path, relative: &str, depth: usize, out: &mut Files) -> io::Result<()> {
    if depth > 48 {
        return Err(invalid("entry inventory directory-depth budget"));
    }
    let held = crate::native_file_ops::hold_directory(&root.join(relative))?;
    for entry in fs::read_dir(held.path())? {
        let entry = entry?;
        out.visited += 1;
        if out.visited > MAX_FILES {
            return Err(invalid("entry inventory file-count budget"));
        }
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| invalid("entry inventory requires UTF-8 paths"))?;
        if EXCLUDED.contains(&name.as_str()) {
            *out.excluded.entry(name).or_default() += 1;
            continue;
        }
        let path = if relative.is_empty() {
            name
        } else {
            format!("{relative}/{name}")
        };
        let kind = entry.file_type()?;
        if kind.is_symlink() {
            return Err(invalid(format!(
                "entry inventory refuses linked source: {path}"
            )));
        }
        if kind.is_dir() {
            walk(root, &path, depth + 1, out)?;
        } else if kind.is_file() && candidate(&path) {
            out.candidates.insert(path);
        }
    }
    held.check()
}
#[derive(Default)]
pub(super) struct Packages {
    docs: BTreeMap<String, Value>,
    locks: BTreeMap<String, (String, Value)>,
}
impl Packages {
    fn insert(&mut self, path: &str, data: Value) {
        let dir = path.rsplit_once('/').map_or("", |p| p.0).to_string();
        if path.ends_with("package-lock.json") {
            self.locks.insert(dir, (path.into(), data));
        } else {
            self.docs.insert(dir, data);
        }
    }
    fn directory<'a>(&'a self, cwd: &str) -> Option<&'a str> {
        self.docs
            .keys()
            .filter(|d| d.is_empty() || cwd == d.as_str() || cwd.starts_with(&format!("{d}/")))
            .max_by_key(|d| d.len())
            .map(String::as_str)
    }
    pub(super) fn bin_evidence(&self, cwd: &str, bin: &str) -> Vec<Value> {
        let Some(dir) = self.directory(cwd) else {
            return vec![];
        };
        let Some((path, lock)) = self.locks.get(dir) else {
            return vec![];
        };
        let Some(packages) = lock.get("packages").and_then(Value::as_object) else {
            return vec![];
        };
        let mut found = vec![];
        for (package_path, package) in packages {
            if !package_path.contains("node_modules/") {
                continue;
            }
            let target = match package.get("bin") {
                Some(Value::Object(bins)) => bins.get(bin).and_then(Value::as_str),
                Some(Value::String(s)) if package_path.rsplit('/').next() == Some(bin) => {
                    Some(s.as_str())
                }
                _ => None,
            };
            if let Some(target) = target {
                found.push(json!({"file":path,"pointer":format!("/packages/{}",pointer(package_path)),
                    "package":package_path,"bin":bin,"target":target,"version":package.get("version"),
                    "node_engine":package.pointer("/engines/node"),"integrity":package.get("integrity"),"resolved":package.get("resolved")}));
            }
        }
        found
    }
}
pub(super) struct Collector<'a> {
    entries: Vec<Value>,
    packages: &'a Packages,
    native_sources: &'a BTreeSet<String>,
}
impl Collector<'_> {
    pub(super) fn command(
        &mut self,
        file: &str,
        location: &str,
        kind: &str,
        command: Value,
        cwd: &str,
    ) {
        let mut body = commands::classify(&command, cwd, self.packages);
        // npm script hosting itself is Node-bound, independently of whether
        // its literal body could also be invoked directly as a native command.
        if kind == "package-script" {
            body["body_classification"] = body["classification"].clone();
            body["classification"] = json!("node-bound");
            body["package_script_host"] =
                json!("npm run requires Node; the declared body is classified separately and may have a direct native alternative");
        }
        body["file"] = json!(file);
        body["location"] = json!(location);
        body["kind"] = json!(kind);
        body["command"] = commands::display(&command);
        body["cwd"] = json!(cwd);
        self.entries.push(body);
    }
    pub(super) fn declaration(
        &mut self,
        file: &str,
        location: &str,
        kind: &str,
        command: Value,
        classification: &str,
        reason: &str,
    ) {
        self.entries.push(
            json!({"file":file,"location":location,"kind":kind,"command":command,
            "classification":classification,"reason":reason,"execution_credit":false}),
        );
    }
}

pub fn inventory(root: &Path) -> io::Result<Value> {
    let root = root.canonicalize()?;
    let mut discovered = Files::default();
    walk(&root, "", 0, &mut discovered)?;
    let mut bytes = BTreeMap::new();
    let mut receipts = BTreeMap::new();
    let mut total = 0usize;
    let mut packages = Packages::default();
    for path in &discovered.candidates {
        let contents = crate::home_web_serve::read_verified_file(&root.join(path), MAX_FILE)?
            .ok_or_else(|| invalid(format!("entry source disappeared: {path}")))?;
        total = total
            .checked_add(contents.len())
            .ok_or_else(|| invalid("entry byte overflow"))?;
        if total > MAX_TOTAL {
            return Err(invalid("entry source byte budget exceeded"));
        }
        receipts.insert(
            path.clone(),
            json!({"sha256":hash(&contents),"bytes":contents.len()}),
        );
        if path
            .rsplit('/')
            .next()
            .is_some_and(|p| p == "package.json" || p == "package-lock.json")
        {
            let doc: Value =
                serde_json::from_slice(&contents).map_err(|e| invalid(format!("{path}: {e}")))?;
            if !doc.is_object() {
                return Err(invalid(format!("{path}: expected object")));
            }
            packages.insert(path, doc);
        }
        bytes.insert(path.clone(), contents);
    }
    let mut native_sources = crate::script_tests::available_sources()
        .into_iter()
        .collect::<BTreeSet<_>>();
    native_sources.extend(crate::source_file_tests::available_sources());
    let mut out = Collector {
        entries: vec![],
        packages: &packages,
        native_sources: &native_sources,
    };
    for (dir, doc) in &packages.docs {
        let file = if dir.is_empty() {
            "package.json".into()
        } else {
            format!("{dir}/package.json")
        };
        if let Some(scripts) = doc.get("scripts") {
            let scripts = scripts
                .as_object()
                .ok_or_else(|| invalid(format!("{file}: scripts must be an object")))?;
            for (name, command) in scripts {
                if !command.is_string() {
                    return Err(invalid(format!("{file}: script must be literal text")));
                }
                out.command(
                    &file,
                    &format!("/scripts/{}", pointer(name)),
                    "package-script",
                    command.clone(),
                    dir,
                );
            }
        }
    }
    for (path, content) in &bytes {
        let name = path.rsplit('/').next().unwrap_or(path);
        let source = text(content)?;
        if name.starts_with("Dockerfile") || name.ends_with(".Dockerfile") {
            formats::docker(path, source, &mut out)?;
        } else if matches!(
            name,
            "compose.yml" | "compose.yaml" | "docker-compose.yml" | "docker-compose.yaml"
        ) {
            formats::compose(path, source, &mut out)?;
        } else if name.starts_with("Procfile") {
            formats::procfile(path, source, &mut out);
        } else if matches!(path.as_str(), ".claude/launch.json" | ".vscode/launch.json") {
            formats::launch(path, source, &mut out)?;
        } else if source_launcher(path) {
            formats::source(path, source, &mut out);
        }
    }
    let mut again = Files::default();
    walk(&root, "", 0, &mut again)?;
    if discovered.candidates != again.candidates {
        return Err(invalid("entry declarations changed during inventory"));
    }
    for (path, expected) in &receipts {
        let now = crate::home_web_serve::read_verified_file(&root.join(path), MAX_FILE)?
            .ok_or_else(|| invalid("entry source disappeared"))?;
        if hash(now) != expected["sha256"].as_str().unwrap() {
            return Err(invalid("entry source changed during inventory"));
        }
    }
    let source_marker = |e: &&Value| {
        matches!(
            e["kind"].as_str(),
            Some("node-shebang" | "node-tool-module" | "tool-source" | "shell-tool-source")
        )
    };
    let count = |kind: &str| {
        out.entries
            .iter()
            .filter(|e| !source_marker(e) && e["classification"] == kind)
            .count()
    };
    let mut per_kind: BTreeMap<String, BTreeMap<String, usize>> = BTreeMap::new();
    for entry in &out.entries {
        *per_kind
            .entry(entry["kind"].as_str().unwrap().into())
            .or_default()
            .entry(entry["classification"].as_str().unwrap().into())
            .or_default() += 1;
    }
    Ok(
        json!({"format":1,"scope":"first-party literal package/development/service/tool entry declarations; no commands executed",
        "complete":false,"transitive_runtime_proof":false,"execution_credit":false,"release_eligible":false,
        "counts":{"package_manifests":packages.docs.len(),"package_locks":packages.locks.len(),"entries":out.entries.len(),
            "command_declarations":out.entries.iter().filter(|e|!source_marker(e)).count(),
            "node_shebang_declarations":out.entries.iter().filter(|e|e["kind"]=="node-shebang").count(),
            "source_module_markers":out.entries.iter().filter(|e|e["kind"]=="node-tool-module").count(),
            "unreviewed_source_markers":out.entries.iter().filter(source_marker).filter(|e|e["classification"]=="unreviewed").count(),
            "package_scripts":out.entries.iter().filter(|e|e["kind"]=="package-script").count(),"node_bound_entry_declarations":count("node-bound"),
            "declared_native_entry_declarations":count("declared-native"),"unreviewed_entry_declarations":count("unreviewed"),
            "source_markers":out.entries.iter().filter(source_marker).count(),
            "source_markers_with_native_equivalent":out.entries.iter().filter(source_marker).filter(|e|e["native_equivalent_available"]==true).count(),
            "source_markers_are_active_dependency_counts":false},
        "exclusions":{"component_names":EXCLUDED,"observed":discovered.excluded,"browser_source_policy":"generic src modules are not entrypoints; no JavaScript-extension inference",
            "source_launcher_policy":"Node shebang declarations and AST runtime node:* imports in tooling outside src; source-module markers are not remaining workflow counts"},
        "per_kind_classifications":per_kind,"visited_entries":discovered.visited,"source_receipt_sha256":hash(serde_json::to_vec(&receipts).map_err(invalid)?),"source_files":receipts,"entries":out.entries}),
    )
}
