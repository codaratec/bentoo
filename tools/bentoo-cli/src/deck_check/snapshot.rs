// SPDX-License-Identifier: MIT
//! Bounded actual source copies and pre-compiler, AST-based graph admission.
//! The compiler never supplies its own input allowlist. This gate does not run
//! a compiler or claim isolation from arbitrary same-user process tampering.
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    fs::{self, File, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    sync::Mutex,
};
use swc_common::{
    comments::SingleThreadedComments, sync::Lrc, FileName, Globals, SourceMap, GLOBALS,
};
use swc_ecma_ast::{
    CallExpr, Callee, EsVersion, ExportAll, ExportSpecifier, ImportDecl, ImportSpecifier,
    NamedExport, TsImportEqualsDecl,
};
use swc_ecma_parser::{lexer::Lexer, EsSyntax, Parser, StringInput, Syntax, TsSyntax};
use swc_ecma_visit::{Visit, VisitWith};
const MAX_FILE: u64 = 64 * 1024 * 1024;
const MAX_ENTRY: u64 = 256 * 1024 * 1024;
const MAX_TOTAL: usize = 512 * 1024 * 1024;
const MAX_FILES: usize = 20_000;
const MAX_DIRS: usize = 4096;
fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}
fn hash(bytes: impl AsRef<[u8]>) -> String {
    format!("{:x}", Sha256::digest(bytes.as_ref()))
}
fn bytes(path: &Path) -> io::Result<Vec<u8>> {
    limited(path, MAX_FILE)
}
fn limited(path: &Path, limit: u64) -> io::Result<Vec<u8>> {
    crate::home_web_serve::read_verified_file(path, limit)?
        .ok_or_else(|| invalid(format!("deck source is missing: {}", path.display())))
}
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    File,
    Directory,
    Link,
    Other,
}
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Entry {
    name: String,
    kind: Kind,
}
fn members(path: &Path) -> io::Result<Vec<Entry>> {
    let mut out = vec![];
    for entry in fs::read_dir(path)? {
        let entry = entry?;
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| invalid("deck source names must be UTF-8"))?;
        if name.contains(['/', '\\', '\0', ':']) || matches!(name.as_str(), "." | "..") {
            return Err(invalid("deck source has an unsafe component"));
        }
        let ty = entry.file_type()?;
        out.push(Entry {
            name,
            kind: if ty.is_symlink() {
                Kind::Link
            } else if ty.is_dir() {
                Kind::Directory
            } else if ty.is_file() {
                Kind::File
            } else {
                Kind::Other
            },
        });
        if out.len() > MAX_FILES {
            return Err(invalid("deck directory membership exceeds its bound"));
        }
    }
    out.sort();
    Ok(out)
}
struct Directory {
    path: PathBuf,
    _handle: File,
    identity: crate::deck_assets::DirectoryIdentity,
    entries: Vec<Entry>,
}
impl Directory {
    fn capture(path: &Path) -> io::Result<Self> {
        let (handle, identity) = crate::deck_assets::directory_identity(path)?;
        let entries = members(path)?;
        if crate::deck_assets::directory_identity(path)?.1 != identity {
            return Err(invalid("deck directory changed during membership capture"));
        }
        Ok(Self {
            path: path.into(),
            _handle: handle,
            identity,
            entries,
        })
    }
    fn verify(&self) -> io::Result<()> {
        if crate::deck_assets::directory_identity(&self.path)?.1 != self.identity
            || members(&self.path)? != self.entries
        {
            return Err(invalid(format!(
                "deck source directory identity/membership changed: {}",
                self.path.display()
            )));
        }
        Ok(())
    }
}
#[derive(Default)]
struct Graph {
    entry: Option<(PathBuf, String)>,
    admitted: BTreeSet<PathBuf>,
}
pub(crate) struct Snapshot {
    pub(crate) original_hashes: BTreeMap<PathBuf, String>,
    staged_hashes: BTreeMap<PathBuf, String>,
    original_directories: Vec<Directory>,
    staged_directories: Vec<Directory>,
    stage: PathBuf,
    _stage_handle: File,
    stage_identity: crate::deck_assets::DirectoryIdentity,
    stage_entries: Vec<Entry>,
    total: usize,
    directories_seen: usize,
    graph: Mutex<Graph>,
}
impl Snapshot {
    pub(crate) fn capture(root: &Path, stage: &Path) -> io::Result<Self> {
        let root = crate::native_file_ops::normalized_file_path(root)?;
        let stage = crate::native_file_ops::normalized_file_path(stage)?;
        let (handle, identity) = crate::deck_assets::directory_identity(&stage)?;
        let mut out = Self {
            original_hashes: BTreeMap::new(),
            staged_hashes: BTreeMap::new(),
            original_directories: vec![],
            staged_directories: vec![],
            stage: stage.clone(),
            _stage_handle: handle,
            stage_identity: identity,
            stage_entries: vec![],
            total: 0,
            directories_seen: 0,
            graph: Mutex::new(Graph::default()),
        };
        for app in ["slides", "kernel"] {
            out.copy(&root.join(app), &stage.join(app), true, 0)?;
        }
        // Terminate compiler ancestor searches inside the owned stage. The JS
        // entry has no custom TS options; imported app/kernel sources retain
        // their captured nearer configurations. No ambient OS-temp package or
        // tsconfig can become a new import provider.
        for (name, content) in [
            ("package.json", b"{\"private\":true}".as_slice()),
            ("tsconfig.json", b"{\"compilerOptions\":{}}".as_slice()),
        ] {
            let path = stage.join(name);
            let held = crate::native_file_ops::hold_directory(&stage)?;
            held.check()?;
            let mut file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)?;
            file.write_all(content)?;
            held.check()?;
            out.staged_hashes.insert(path, hash(content));
        }
        out.stage_entries = members(&stage)?;
        out.verify()?;
        Ok(out)
    }
    fn copy(
        &mut self,
        source: &Path,
        target: &Path,
        workspace: bool,
        depth: usize,
    ) -> io::Result<()> {
        self.directories_seen += 1;
        if self.directories_seen > MAX_DIRS || depth > 128 {
            return Err(invalid("deck source directory count exceeds4096"));
        }
        let original = Directory::capture(source)?;
        // Exact historical copied-scope exclusions. Membership still includes
        // excluded entries, so inserting/removing one cannot hide a changed tree.
        fs::create_dir(target)?;
        let held = crate::native_file_ops::hold_directory(target)?;
        for entry in &original.entries {
            if matches!(
                entry.name.as_str(),
                "node_modules" | ".git" | "target" | ".cache" | "probe"
            ) || (workspace && entry.name.starts_with("dist"))
            {
                continue;
            }
            let from = source.join(&entry.name);
            let to = target.join(&entry.name);
            match entry.kind {
                Kind::Directory => self.copy(&from, &to, false, depth + 1)?,
                Kind::File => {
                    if self.original_hashes.len() >= MAX_FILES {
                        return Err(invalid("deck source file count exceeds20000"));
                    }
                    let content = bytes(&from)?;
                    self.total = self
                        .total
                        .checked_add(content.len())
                        .ok_or_else(|| invalid("deck source byte budget overflow"))?;
                    if self.total > MAX_TOTAL {
                        return Err(invalid("deck source snapshot exceeds512MiB"));
                    }
                    held.check()?;
                    let mut file = OpenOptions::new().write(true).create_new(true).open(&to)?;
                    file.write_all(&content)?;
                    held.check()?;
                    let digest = hash(&content);
                    if hash(bytes(&to)?) != digest {
                        return Err(invalid("deck staged source differs from captured bytes"));
                    }
                    self.original_hashes.insert(from, digest.clone());
                    self.staged_hashes.insert(to, digest);
                }
                Kind::Link | Kind::Other => {
                    return Err(invalid(format!(
                        "deck source refuses links and special files: {}",
                        from.display()
                    )))
                }
            }
        }
        original.verify()?;
        self.original_directories.push(original);
        self.staged_directories.push(Directory::capture(target)?);
        Ok(())
    }
    pub(crate) fn verify(&self) -> io::Result<()> {
        if crate::deck_assets::directory_identity(&self.stage)?.1 != self.stage_identity {
            return Err(invalid("deck staging directory identity changed"));
        }
        let current = members(&self.stage)?;
        if self.stage_entries.iter().any(|e| !current.contains(e))
            || current.iter().any(|e| {
                !(self.stage_entries.contains(e)
                    || (e.kind == Kind::File
                        && matches!(
                            e.name.as_str(),
                            "probe.js"
                                | "probe-bundle.js"
                                | "probe-meta.json"
                                | "esbuild"
                                | "esbuild.exe"
                        )))
            })
        {
            return Err(invalid(
                "deck stage gained an unreviewed root entry or lost captured membership",
            ));
        }
        for dir in self
            .original_directories
            .iter()
            .chain(self.staged_directories.iter())
        {
            dir.verify()?;
        }
        for (path, want) in self.original_hashes.iter().chain(self.staged_hashes.iter()) {
            if hash(bytes(path)?) != *want {
                return Err(invalid(format!(
                    "deck source byte snapshot changed: {}",
                    path.display()
                )));
            }
        }
        if let Some((path, want)) = &self
            .graph
            .lock()
            .map_err(|_| invalid("deck graph state unavailable"))?
            .entry
        {
            if hash(limited(path, MAX_ENTRY)?) != *want {
                return Err(invalid(
                    "generated deck probe changed after graph admission",
                ));
            }
        }
        Ok(())
    }
    fn check_configs(&self) -> io::Result<()> {
        for path in self.staged_hashes.keys() {
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if !matches!(name, "package.json" | "tsconfig.json" | "jsconfig.json") {
                continue;
            }
            // JSONC is not accepted as a new implicit provider. The current
            // actual two project configurations and package data are strict JSON.
            let value: serde_json::Value = serde_json::from_slice(&bytes(path)?).map_err(|e| {
                invalid(format!(
                    "unreviewed deck compiler configuration {}: {e}",
                    path.display()
                ))
            })?;
            let fields: Vec<&str> = if name == "package.json" {
                vec!["browser", "exports", "imports", "main", "module"]
            } else {
                vec!["extends", "references"]
            };
            if fields.iter().any(|k| value.get(k).is_some()) {
                return Err(invalid(format!(
                    "deck compiler configuration has an unreviewed resolver provider: {}",
                    path.display()
                )));
            }
            if name != "package.json" {
                let c = &value["compilerOptions"];
                if ["baseUrl", "paths", "plugins", "jsxImportSource"]
                    .iter()
                    .any(|k| c.get(k).is_some())
                    || matches!(c["jsx"].as_str(), Some("react-jsx" | "react-jsxdev"))
                {
                    return Err(invalid(
                        "deck TypeScript configuration has an unreviewed import provider",
                    ));
                }
            }
        }
        Ok(())
    }
    /// The executable argument is retained for the shared caller API; compiler
    /// archive/version verification belongs to that caller. This method itself
    /// never executes the compiler, and SWC parses source without evaluating it.
    pub(crate) fn admit_graph(&self, _executable: &Path, generated_entry: &Path) -> io::Result<()> {
        self.verify()?;
        self.check_configs()?;
        let entry = crate::native_file_ops::normalized_file_path(generated_entry)?;
        if entry.parent() != Some(self.stage.as_path())
            || entry.file_name().and_then(|v| v.to_str()) != Some("probe.js")
        {
            return Err(invalid("deck generated entry must be stage/probe.js"));
        }
        let initial = limited(&entry, MAX_ENTRY)?;
        let mut pending = VecDeque::from([entry.clone()]);
        let mut seen = BTreeSet::new();
        while let Some(path) = pending.pop_front() {
            if !seen.insert(path.clone()) {
                continue;
            }
            if seen.len() > 2048 {
                return Err(invalid("deck probe module graph exceeds2048 files"));
            }
            let content = if path == entry {
                limited(&path, MAX_ENTRY)?
            } else {
                bytes(&path)?
            };
            if path != entry
                && self
                    .staged_hashes
                    .get(&path)
                    .is_none_or(|want| hash(&content) != *want)
            {
                return Err(invalid(
                    "deck graph module was not captured in staged sources",
                ));
            }
            let ext = path.extension().and_then(|v| v.to_str()).unwrap_or("");
            if ext == "css" {
                continue;
            } // Root's --loader:.css=empty must remain fixed.
            if ext == "json" {
                serde_json::from_slice::<serde_json::Value>(&content).map_err(invalid)?;
                continue;
            }
            let dependencies = imports(&content, ext)?;
            for specifier in dependencies {
                pending.push_back(self.resolve(&path, &specifier)?);
            }
        }
        self.verify()?;
        if limited(&entry, MAX_ENTRY)? != initial {
            return Err(invalid(
                "generated deck entry changed during graph admission",
            ));
        }
        let mut graph = self
            .graph
            .lock()
            .map_err(|_| invalid("deck graph state unavailable"))?;
        let entry = (entry, hash(initial));
        if graph.entry.as_ref().is_some_and(|old| old != &entry) {
            return Err(invalid(
                "deck graph cannot silently admit a changed generated probe",
            ));
        }
        graph.entry = Some(entry);
        graph.admitted = seen;
        Ok(())
    }
    /// Corroborate the real final compiler's read graph against the independently
    /// admitted set. This is evidence after compilation, not an IO sandbox.
    pub(crate) fn verify_compiler_inputs(&self, metadata: &serde_json::Value) -> io::Result<()> {
        self.verify()?;
        let graph = self
            .graph
            .lock()
            .map_err(|_| invalid("deck graph state unavailable"))?;
        let (entry, _) = graph
            .entry
            .as_ref()
            .ok_or_else(|| invalid("deck compiler graph was never admitted"))?;
        let inputs = metadata["inputs"]
            .as_object()
            .filter(|v| !v.is_empty())
            .ok_or_else(|| invalid("deck compiler has no actual input graph"))?;
        let mut actual = BTreeSet::new();
        for (name, details) in inputs {
            if name.is_empty()
                || name.contains(['\\', ':', '\0'])
                || Path::new(name).is_absolute()
                || !details.is_object()
            {
                return Err(invalid(
                    "deck compiler metadata has an unreviewed/virtual path",
                ));
            }
            let mut path = self.stage.clone();
            for component in name.split('/') {
                match component {
                    "." => {}
                    "" | ".." => {
                        return Err(invalid("deck compiler metadata escapes its staged graph"))
                    }
                    component => path.push(component),
                }
            }
            if !graph.admitted.contains(&path) || !actual.insert(path) {
                return Err(invalid(
                    "deck compiler read a module outside the independently admitted graph",
                ));
            }
        }
        if !actual.contains(entry) {
            return Err(invalid(
                "deck compiler input graph omits the generated entry",
            ));
        }
        Ok(())
    }
    fn resolve(&self, parent: &Path, specifier: &str) -> io::Result<PathBuf> {
        if !(specifier.starts_with("./") || specifier.starts_with("../"))
            || specifier.contains(['\\', ':', '\0', '?', '#'])
        {
            return Err(invalid(format!(
                "deck probe refuses absolute/package/URL/computed import {specifier:?}"
            )));
        }
        let mut path = parent
            .parent()
            .ok_or_else(|| invalid("deck graph module has no directory"))?
            .to_path_buf();
        for part in specifier.split('/') {
            match part {
                "." => {}
                ".." => {
                    if path == self.stage || !path.pop() {
                        return Err(invalid("deck import escapes staged sources"));
                    }
                }
                "" => return Err(invalid("deck import has an empty component")),
                part => path.push(part),
            }
        }
        if !path.starts_with(self.stage.join("slides"))
            && !path.starts_with(self.stage.join("kernel"))
        {
            return Err(invalid("deck module import is outside slides/kernel"));
        }
        if self.staged_hashes.contains_key(&path) {
            return Ok(path);
        }
        // esbuild's documented default resolve extensions, in exact order:
        // https://esbuild.github.io/api/#resolve-extensions
        for ext in [".tsx", ".ts", ".jsx", ".js", ".css", ".json"] {
            let mut candidate = path.as_os_str().to_os_string();
            candidate.push(ext);
            let candidate = PathBuf::from(candidate);
            if self.staged_hashes.contains_key(&candidate) {
                return Ok(candidate);
            }
        }
        if self.staged_directories.iter().any(|d| d.path == path) {
            if self.staged_hashes.contains_key(&path.join("package.json")) {
                return Err(invalid(
                    "deck directory import has an unsupported package resolver",
                ));
            }
            for ext in [".tsx", ".ts", ".jsx", ".js", ".css", ".json"] {
                let candidate = path.join(format!("index{ext}"));
                if self.staged_hashes.contains_key(&candidate) {
                    return Ok(candidate);
                }
            }
        }
        Err(invalid(format!(
            "deck import does not resolve within captured sources: {specifier}"
        )))
    }
}
#[derive(Default)]
struct Dependencies {
    paths: Vec<String>,
    forbidden: bool,
}
impl Dependencies {
    fn path(&mut self, s: &swc_ecma_ast::Str) {
        match s.value.as_str() {
            Some(s) => self.paths.push(s.into()),
            None => self.forbidden = true,
        }
    }
}
impl Visit for Dependencies {
    fn visit_expr(&mut self, n: &swc_ecma_ast::Expr) {
        // Includes require.resolve and aliases of require, not just direct calls.
        if matches!(n,swc_ecma_ast::Expr::Ident(i)if i.sym==*"require") {
            self.forbidden = true;
        }
        n.visit_children_with(self)
    }
    fn visit_import_decl(&mut self, n: &ImportDecl) {
        let type_only = !n.specifiers.is_empty()
            && n.specifiers
                .iter()
                .all(|s| matches!(s,ImportSpecifier::Named(n)if n.is_type_only));
        if !n.type_only && !type_only {
            self.path(&n.src)
        }
    }
    fn visit_named_export(&mut self, n: &NamedExport) {
        let type_only = !n.specifiers.is_empty()
            && n.specifiers
                .iter()
                .all(|s| matches!(s,ExportSpecifier::Named(n)if n.is_type_only));
        if !n.type_only && !type_only {
            if let Some(s) = &n.src {
                self.path(s)
            }
        }
    }
    fn visit_export_all(&mut self, n: &ExportAll) {
        if !n.type_only {
            self.path(&n.src)
        }
    }
    fn visit_ts_import_equals_decl(&mut self, n: &TsImportEqualsDecl) {
        if !n.is_type_only {
            self.forbidden = true
        }
    }
    fn visit_call_expr(&mut self, n: &CallExpr) {
        if matches!(n.callee, Callee::Import(_))
            || matches!(&n.callee,Callee::Expr(e)if matches!(&**e,swc_ecma_ast::Expr::Ident(i)if i.sym==*"require"))
        {
            self.forbidden = true;
        }
        n.visit_children_with(self)
    }
}
fn imports(bytes: &[u8], extension: &str) -> io::Result<Vec<String>> {
    if !matches!(extension, "js" | "mjs" | "cjs" | "jsx" | "ts" | "tsx") {
        return Err(invalid("deck module requires an unsupported source loader"));
    }
    let source = std::str::from_utf8(bytes).map_err(invalid)?;
    GLOBALS.set(&Globals::new(),||{
        let cm:Lrc<SourceMap>=Default::default();let file=cm.new_source_file(FileName::Custom(format!("deck-probe.{extension}")).into(),source.to_string());
        let syntax=if matches!(extension,"ts"|"tsx"){Syntax::Typescript(TsSyntax{tsx:extension=="tsx",decorators:true,..Default::default()})}else{Syntax::Es(EsSyntax{jsx:extension=="jsx",..Default::default()})};
        let comments=SingleThreadedComments::default();
        let lexer=Lexer::new(syntax,EsVersion::latest(),StringInput::from(&*file),Some(&comments));let mut parser=Parser::new_from(lexer);
        let module=parser.parse_module().map_err(|e|invalid(format!("deck source graph syntax refused: {e:?}")))?;
        if !parser.take_errors().is_empty(){return Err(invalid("deck source graph has recoverable syntax errors"));}
        let(leading,trailing)=comments.borrow_all();
        if leading.values().chain(trailing.values()).flatten().any(|c|c.text.contains("sourceMappingURL=")){return Err(invalid("deck graph does not admit compiler source-map file providers"));}
        let mut dependencies=Dependencies::default();module.visit_with(&mut dependencies);
        if dependencies.forbidden{return Err(invalid("deck graph uses dynamic import, require or an unreviewed TypeScript module provider"));}
        Ok(dependencies.paths)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixtures() -> (crate::deck_assets::Stage, PathBuf, PathBuf) {
        let stage =
            crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize().unwrap()).unwrap();
        let root = stage.path.join("root");
        let output = stage.path.join("output");
        fs::create_dir(&root).unwrap();
        fs::create_dir(&output).unwrap();
        for app in ["slides", "kernel"] {
            fs::create_dir(root.join(app)).unwrap();
            fs::create_dir(root.join(app).join("src")).unwrap();
        }
        fs::write(
            root.join("slides").join("src").join("first.ts"),
            "export const x=1;",
        )
        .unwrap();
        (stage, root, output)
    }
    fn make_entry(stage: &Path, source: &str) -> PathBuf {
        let path = stage.join("probe.js");
        fs::write(&path, source).unwrap();
        path
    }
    #[test]
    fn snapshot_add_remove_priority_and_byte_changes_refuse() {
        for mutation in ["insert", "remove", "modify", "stage-insert", "stage-modify"] {
            let (_owned, root, output) = fixtures();
            let snapshot = Snapshot::capture(&root, &output).unwrap();
            snapshot.verify().unwrap();
            let src = root.join("slides").join("src");
            let dst = output.join("slides").join("src");
            match mutation {
                "insert" => fs::write(src.join("first.tsx"), "export const x=2;").unwrap(),
                "remove" => fs::rename(src.join("first.ts"), src.join("renamed.ts")).unwrap(),
                "modify" => fs::write(src.join("first.ts"), "export const x=3;").unwrap(),
                "stage-insert" => fs::write(dst.join("first.tsx"), "export const x=4;").unwrap(),
                _ => fs::write(dst.join("first.ts"), "export const x=5;").unwrap(),
            }
            assert!(
                snapshot.verify().is_err(),
                "snapshot mutation must fail: {mutation}"
            );
        }
    }
    #[test]
    fn graph_admission_has_real_imports_and_never_reads_outside_sources() {
        for source in [
            "import './slides/src/first';",
            "import {x} from './slides/src/first.ts';void x;",
            "export {x} from './slides/src/first.ts';",
        ] {
            let (_owned, root, output) = fixtures();
            // The generated entry is JavaScript. Type-only syntax belongs in
            // the actual TypeScript module whose import graph is inspected.
            fs::write(
                root.join("slides").join("src").join("first.ts"),
                "import type {X} from 'unknown';export const x=1;",
            )
            .unwrap();
            let snapshot = Snapshot::capture(&root, &output).unwrap();
            let entry = make_entry(&output, source);
            snapshot
                .admit_graph(Path::new("unused-native-compiler"), &entry)
                .unwrap();
            snapshot.verify().unwrap();
            snapshot
                .verify_compiler_inputs(
                    &serde_json::json!({"inputs":{"probe.js":{},"slides/src/first.ts":{}}}),
                )
                .unwrap();
            for metadata in [
                serde_json::json!({"inputs":{}}),
                serde_json::json!({"inputs":{"../outside.ts":{}}}),
                serde_json::json!({"inputs":{"probe.js":{},"slides/src/unknown.ts":{}}}),
                serde_json::json!({"inputs":{"slides/src/first.ts":{}}}),
            ] {
                assert!(snapshot.verify_compiler_inputs(&metadata).is_err());
            }
            fs::write(&entry, "changed").unwrap();
            assert!(snapshot.verify().is_err());
        }
        for source in [
            "import '/outside/secret.ts';",
            "import './slides/src/../../../outside.ts';",
            "import 'package';",
            "import('./slides/src/first.ts');",
            "const x=require('./slides/src/first.ts');",
            "const x=require.resolve('./slides/src/first.ts');",
            "const loader=require;loader('./slides/src/first.ts');",
            "export * from '../secret.ts';",
            "import './slides/src/first.ts';\n//# sourceMappingURL=../../outside.map",
        ] {
            let (_owned, root, output) = fixtures();
            let snapshot = Snapshot::capture(&root, &output).unwrap();
            let entry = make_entry(&output, source);
            assert!(
                snapshot
                    .admit_graph(Path::new("must-not-execute"), &entry)
                    .is_err(),
                "graph must reject: {source}"
            );
        }
        let (_owned, root, output) = fixtures();
        let snapshot = Snapshot::capture(&root, &output).unwrap();
        let entry = make_entry(
            &output,
            "const code='//# sourceMappingURL=../../outside.map';import './slides/src/first.ts';",
        );
        snapshot.admit_graph(Path::new("unused"), &entry).unwrap();
    }
    #[test]
    fn graph_refuses_resolver_provider_and_keeps_empty_css_loader() {
        let (_owned, root, output) = fixtures();
        fs::write(
            root.join("slides").join("src").join("theme.css"),
            "@import 'untrusted-package';",
        )
        .unwrap();
        let snapshot = Snapshot::capture(&root, &output).unwrap();
        let entry = make_entry(&output, "import './slides/src/theme.css';");
        snapshot.admit_graph(Path::new("unused"), &entry).unwrap();
        let (_owned, root, output) = fixtures();
        fs::write(
            root.join("slides").join("tsconfig.json"),
            r#"{"compilerOptions":{"paths":{"* ":["../../secret"]}}}"#,
        )
        .unwrap();
        let snapshot = Snapshot::capture(&root, &output).unwrap();
        let entry = make_entry(&output, "import './slides/src/first.ts';");
        assert!(snapshot.admit_graph(Path::new("unused"), &entry).is_err());
    }
    #[test]
    fn snapshot_ignored_membership_and_special_inputs_stay_visible() {
        let (_owned, root, output) = fixtures();
        fs::create_dir(root.join("slides").join("node_modules")).unwrap();
        let snapshot = Snapshot::capture(&root, &output).unwrap();
        assert!(!output.join("slides").join("node_modules").exists());
        fs::rename(
            root.join("slides").join("node_modules"),
            root.join("slides").join("old_modules"),
        )
        .unwrap();
        assert!(snapshot.verify().is_err());
        let (_owned, root, output) = fixtures();
        let external = root.join("outside.ts");
        fs::write(&external, "secret").unwrap();
        let alias = root.join("slides").join("src").join("alias.ts");
        #[cfg(windows)]
        std::os::windows::fs::symlink_file(&external, &alias).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&external, &alias).unwrap();
        assert!(Snapshot::capture(&root, &output).is_err());
    }
}
