// SPDX-License-Identifier: MIT
//! Original WebExtension identity generator over the real kernel import graph.
//! Production type erasure is native Rust SWC; no generated JS is an input to
//! that algorithm and no JavaScript runtime, subprocess or package install runs.
#[cfg(test)]
#[path = "webext_id/oracle.rs"]
mod oracle;
#[path = "webext_id/snapshot.rs"]
mod snapshot;
#[path = "webext_id/strip.rs"]
pub(crate) mod strip;
#[cfg(test)]
#[path = "webext_id/tests.rs"]
mod tests;
use regex::Regex;
use serde::Serialize;
use serde_json::json;
use sha2::{Digest, Sha256};
#[cfg(test)]
use std::collections::BTreeMap;
use std::{
    collections::{BTreeSet, VecDeque},
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

pub const SOURCE: &str = "scripts/gen-webext-id.mjs";
pub const SOURCE_PIN: &str = "2536711e5bd2726a6425e8ba6b416549e2e7fa8446c45dd2287b8dec1fa29d26";
const ENTRY: [&str; 5] = [
    "statements.ts",
    "address.ts",
    "recovery.ts",
    "link.ts",
    "gate1.ts",
];
fn invalid(e: impl std::fmt::Display) -> io::Error {
    io::Error::other(e.to_string())
}
fn hash(bytes: impl AsRef<[u8]>) -> String {
    format!("{:x}", Sha256::digest(bytes.as_ref()))
}

pub struct Artifacts {
    pub files: Vec<(String, String)>,
    pub inputs: Vec<snapshot::Receipt>,
    source: snapshot::Snapshot,
    #[cfg(test)]
    erased: BTreeMap<String, String>,
}
impl Artifacts {
    pub fn verify_inputs(&self) -> io::Result<()> {
        self.source.verify()
    }
}

fn dependencies(source: &str) -> io::Result<Vec<String>> {
    // Exact original discovery, followed by an independent AST completeness
    // check. This regex discovers imports; it never erases TypeScript syntax.
    let pattern = Regex::new(r"^import [^;]*?from '\./([a-z0-9-]+)\.ts'").map_err(invalid)?;
    let (mut out, mut consumed) = (vec![], 0);
    for (start, _) in source.match_indices("import ") {
        // JavaScript multiline ^ recognizes all four line terminators, while
        // regex's multiline mode recognizes LF. Keep the original JS rule.
        if start != 0 && !source[..start].chars().next_back().is_some_and(js_line_end) {
            continue;
        }
        // Apply the original negative lookahead BEFORE matching across lines;
        // filtering an already matched `import type` could swallow the next
        // value import when the type-only line names an external module.
        if start < consumed || source[start + "import ".len()..].starts_with("type ") {
            continue;
        }
        if let Some(found) = pattern.captures(&source[start..]) {
            consumed = start + found.get(0).unwrap().end();
            out.push(format!("{}.ts", &found[1]));
        }
    }
    Ok(out)
}
fn js_line_end(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}')
}
fn postprocess(source: &str) -> io::Result<String> {
    let mut without_type_lines = String::new();
    let mut start = 0;
    for (end, c) in source.char_indices().filter(|(_, c)| js_line_end(*c)) {
        if !source[start..end].starts_with("import type ") {
            without_type_lines.push_str(&source[start..end]);
        }
        without_type_lines.push(c);
        start = end + c.len_utf8();
    }
    if !source[start..].starts_with("import type ") {
        without_type_lines.push_str(&source[start..]);
    }
    let rewrite = Regex::new(r"from '\./([a-z0-9-]+)\.ts'").map_err(invalid)?;
    let result = rewrite
        .replace_all(&without_type_lines, "from './$1.js'")
        .into_owned();
    if Regex::new(r"from '[^']*\.ts'")
        .map_err(invalid)?
        .is_match(&result)
    {
        return Err(invalid("an erased import still points at a .ts file"));
    }
    Ok(result)
}
pub fn generate(root: &Path) -> io::Result<Artifacts> {
    let mut source = snapshot::Snapshot::new(root)?;
    let mut todo = ENTRY
        .into_iter()
        .map(str::to_string)
        .collect::<VecDeque<_>>();
    let mut seen = BTreeSet::new();
    let mut files = vec![];
    #[cfg(test)]
    let mut erased = BTreeMap::new();
    while let Some(name) = todo.pop_front() {
        snapshot::source_name(&name)?;
        if !seen.insert(name.clone()) {
            continue;
        }
        if seen.len() > 64 {
            return Err(invalid("kernel identity closure exceeds 64 modules"));
        }
        let raw = source.file(&format!("kernel/src/{name}"), snapshot::MAX_FILE)?;
        let normalized = std::str::from_utf8(&raw)
            .map_err(invalid)?
            .replace("\r\n", "\n");
        let imports = dependencies(&normalized)?;
        strip::audit_imports(&normalized, &name, &imports)?;
        todo.extend(imports);
        if todo.len() > 512 {
            return Err(invalid("kernel identity import queue exceeds its budget"));
        }
        let js = strip::erase(&normalized, &name)?;
        #[cfg(test)]
        erased.insert(normalized, js.clone());
        let js = postprocess(&js)?;
        let output = name.strip_suffix(".ts").unwrap().to_string() + ".js";
        files.push((output,format!("// GENERATED from kernel/src/{name} by scripts/gen-webext-id.mjs — do not edit.\n{js}")));
    }
    let names = files
        .iter()
        .map(|(n, _)| n.clone())
        .collect::<BTreeSet<_>>();
    for (name, text) in &files {
        strip::audit_output(text, name, &names)?;
    }
    source.verify()?;
    Ok(Artifacts {
        files,
        inputs: source.receipts(),
        source,
        #[cfg(test)]
        erased,
    })
}

#[derive(Clone, Default)]
pub struct Options {
    /// None checks the actual generated directory without creating output.
    /// Some explicitly generates into a fresh named, owned cache workspace.
    pub workspace: Option<String>,
}
#[derive(Serialize)]
pub struct OutputFile {
    pub name: String,
    pub bytes: usize,
    pub sha256: String,
    pub current_sha256: Option<String>,
    pub stale: bool,
}
#[derive(Serialize)]
pub struct Report {
    pub command: &'static str,
    pub check: bool,
    pub eraser: &'static str,
    pub original_authority: &'static str,
    pub files: Vec<OutputFile>,
    pub extra_files: Vec<String>,
    pub inputs: Vec<snapshot::Receipt>,
    pub output: Option<PathBuf>,
    pub problems: Vec<String>,
}
fn workspace(name: &str) -> io::Result<()> {
    if name.is_empty()
        || name.len() > 100
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
    {
        return Err(invalid(
            "identity workspace requires 1–100 ASCII letters, digits, '_' or '-'",
        ));
    }
    Ok(())
}
fn cache(root: &Path) -> io::Result<PathBuf> {
    let mut path = root.canonicalize()?;
    for part in ["tools", "bentoo-cli", ".cache", "webext-id"] {
        path.push(part);
        match fs::symlink_metadata(&path) {
            Ok(m) if m.is_dir() => crate::deck_assets::direct(&path)?,
            Ok(_) => return Err(invalid("identity output parent is not a direct directory")),
            Err(e) if e.kind() == io::ErrorKind::NotFound => crate::guestbook::private_dir(&path)?,
            Err(e) => return Err(e),
        }
    }
    Ok(path)
}
fn write_new(path: &Path, bytes: &[u8]) -> io::Result<()> {
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?
        .write_all(bytes)
}
pub fn build(root: &Path, options: &Options) -> io::Result<Report> {
    if let Some(name) = &options.workspace {
        workspace(name)?;
    }
    crate::deck_assets::direct(root)?;
    if crate::recipe_hash::fingerprint(&root.join("tools/bentoo-cli"))?
        != env!("BENTOO_COMPILED_RECIPE")
    {
        return Err(invalid(
            "native identity generator is stale; rebuild bentoo",
        ));
    }
    let artifacts = generate(root)?;
    let current =
        snapshot::Generated::capture(root, artifacts.files.iter().map(|(name, _)| name.clone()))?;
    let names = artifacts
        .files
        .iter()
        .map(|(name, _)| name.clone())
        .collect::<BTreeSet<_>>();
    let extra_files = current.extras(&names);
    let files = artifacts
        .files
        .iter()
        .map(|(name, js)| {
            let before = current.bytes[name].as_deref();
            OutputFile {
                name: name.clone(),
                bytes: js.len(),
                sha256: hash(js),
                current_sha256: before.map(hash),
                stale: before != Some(js.as_bytes()),
            }
        })
        .collect::<Vec<_>>();
    let mut problems = vec![];
    if options.workspace.is_none() {
        for file in &files {
            if file.stale {
                problems.push(format!("stale: home/webext/src/id/gen/{}", file.name));
            }
        }
        for name in &extra_files {
            problems.push(format!("leftover: home/webext/src/id/gen/{name}"));
        }
    }
    let mut report = Report {
        command: "webext-id",
        check: options.workspace.is_none(),
        eraser:
            "native Rust SWC fast-strip 52.0.0; strip-only; legacy byte layout; no JS/WASM host",
        original_authority: SOURCE,
        files,
        extra_files,
        inputs: artifacts.inputs.clone(),
        output: None,
        problems,
    };
    if let Some(name) = &options.workspace {
        let parent = cache(root)?;
        let stage = crate::deck_assets::owned_stage(&parent)?;
        // The payload folder must contain exactly the generated siblings:
        // ownership/receipt sidecars stay outside it so the original no-leftover
        // contract can check or consume this directory directly.
        let generated = stage.path.join("gen");
        fs::create_dir(&generated)?;
        for (name, js) in &artifacts.files {
            write_new(&generated.join(name), js.as_bytes())?;
        }
        write_new(&stage.path.join(".bentoo-webext-id.json"),&serde_json::to_vec_pretty(&json!({"format":"bentoo/webext-id-workspace/1","recipe":env!("BENTOO_COMPILED_RECIPE"),"inputs":report.inputs,"files":report.files})).map_err(invalid)?)?;
        artifacts.verify_inputs()?;
        current.verify()?;
        stage.owned()?;
        let target = parent.join(name);
        stage.publish(&target)?;
        report.output = Some(target.join("gen"));
    }
    artifacts.verify_inputs()?;
    current.verify()?;
    Ok(report)
}
pub fn handles(command: &str) -> bool {
    command == "webext-id"
}
pub fn run(args: &[String], default_root: &Path) -> io::Result<()> {
    if args.first().is_none_or(|c| !handles(c)) {
        return Err(invalid("expected webext-id command"));
    }
    let (mut root, mut options, mut machine, mut explicit_check) =
        (default_root.to_path_buf(), Options::default(), false, false);
    let mut at = 1;
    while at < args.len() {
        match args[at].as_str() {
            "--check" => explicit_check = true,
            "--json" => machine = true,
            "--root" | "--workspace" => {
                let flag = args[at].clone();
                at += 1;
                let value = args
                    .get(at)
                    .filter(|v| !v.is_empty() && !v.starts_with("--"))
                    .ok_or_else(|| invalid(format!("{flag} requires a value")))?;
                if flag == "--root" {
                    root = value.into();
                } else if options.workspace.replace(value.clone()).is_some() {
                    return Err(invalid("--workspace repeated"));
                }
            }
            other => return Err(invalid(format!("unknown webext-id option: {other}"))),
        }
        at += 1;
    }
    if explicit_check && options.workspace.is_some() {
        return Err(invalid(
            "--check is read-only and cannot be combined with --workspace",
        ));
    }
    let report = build(&root, &options)?;
    if machine {
        println!(
            "{}",
            serde_json::to_string_pretty(&report).map_err(invalid)?
        );
    } else {
        for problem in &report.problems {
            eprintln!("{problem}");
        }
        if let Some(path) = &report.output {
            println!(
                "generated {} identity modules in {}",
                report.files.len(),
                path.display()
            );
        } else if report.problems.is_empty() {
            println!(
                "home/webext/src/id/gen is current ({} modules, read-only)",
                report.files.len()
            );
        }
    }
    if report.problems.is_empty() {
        Ok(())
    } else {
        Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("{} generated identity differences", report.problems.len()),
        ))
    }
}
