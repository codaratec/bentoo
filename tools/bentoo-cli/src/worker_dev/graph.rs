// SPDX-License-Identifier: MIT
//! Read-only, relative runtime-import closure for the three local Workers.
use super::*;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use swc_common::{sync::Lrc, FileName, SourceMap};
use swc_ecma_ast::*;
use swc_ecma_parser::{lexer::Lexer, EsSyntax, Parser, StringInput, Syntax, TsSyntax};
use swc_ecma_visit::{Visit, VisitWith};

#[derive(Clone, serde::Serialize)]
pub(super) struct Receipt {
    pub path: String,
    pub bytes: usize,
    pub sha256: String,
}
pub(super) struct Graph {
    root: PathBuf,
    pub files: BTreeMap<String, Vec<u8>>,
    pub fingerprint: String,
    pub receipts: Vec<Receipt>,
}
pub(super) fn entry(service: &str) -> io::Result<&'static str> {
    match service {
        "directory" => Ok("server/directory/src/worker.js"),
        "sync" => Ok("server/sync-worker/src/worker.js"),
        "guestbook" => Ok("server/guestbook-daemon/src/worker.js"),
        _ => Err(invalid("unknown local Worker service")),
    }
}
pub(super) fn manifest(service: &str) -> io::Result<&'static str> {
    match service {
        "directory" => Ok("server/directory/wrangler.toml"),
        "sync" => Ok("server/sync-worker/wrangler.toml"),
        "guestbook" => Ok("server/guestbook-daemon/wrangler.toml"),
        _ => Err(invalid("unknown local Worker service")),
    }
}
pub(super) fn classes(service: &str) -> &'static [&'static str] {
    match service {
        "directory" => &["Ledger", "Roster", "ObIndex", "RosterLog"],
        "sync" => &["Room"],
        _ => &[],
    }
}
fn permitted(service: &str, name: &str) -> bool {
    let prefix = match service {
        "directory" => "server/directory/src/",
        "sync" => "server/sync-worker/src/",
        "guestbook" => "server/guestbook-daemon/src/",
        _ => return false,
    };
    name.starts_with(prefix)
        || name.starts_with("kernel/src/")
        || service == "guestbook"
            && (name.starts_with("slides/src/sync/")
                || name == "slides/src/docclass.ts"
                || name == "scripts/guestbook-deck.mjs")
}
fn resolve(service: &str, from: &str, specifier: &str) -> io::Result<String> {
    if !specifier.starts_with('.')
        || specifier.contains(['\\', ':', '\0', '?', '#', '%'])
        || specifier.len() > 1024
    {
        return Err(invalid("local Worker imports must be reviewed relative JavaScript/TypeScript modules; Node, packages and network modules are unsupported"));
    }
    let mut components = from.split('/').collect::<Vec<_>>();
    components.pop();
    for part in specifier.split('/') {
        match part {
            "." => {}
            ".." => {
                components
                    .pop()
                    .ok_or_else(|| invalid("Worker import escapes its source root"))?;
            }
            "" => return Err(invalid("empty Worker import path component")),
            _ => components.push(part),
        }
    }
    let name = components.join("/");
    if !permitted(service, &name)
        || ![".js", ".mjs", ".ts"]
            .iter()
            .any(|suffix| name.ends_with(suffix))
    {
        return Err(invalid(format!(
            "local Worker import is outside its source profile: {name}"
        )));
    }
    Ok(name)
}
#[derive(Default)]
struct Imports {
    names: Vec<String>,
    unsupported: bool,
}
impl Imports {
    fn name(&mut self, text: &swc_ecma_ast::Str) {
        match text.value.as_str() {
            Some(name) => self.names.push(name.into()),
            None => self.unsupported = true,
        }
    }
}
impl Visit for Imports {
    fn visit_import_decl(&mut self, node: &ImportDecl) {
        if node.type_only
            || !node.specifiers.is_empty()
                && node
                    .specifiers
                    .iter()
                    .all(|item| matches!(item, ImportSpecifier::Named(name) if name.is_type_only))
        {
            return;
        }
        self.name(&node.src);
    }
    fn visit_named_export(&mut self, node: &NamedExport) {
        if !node.type_only {
            if let Some(name) = &node.src {
                self.name(name);
            }
        }
    }
    fn visit_export_all(&mut self, node: &ExportAll) {
        if !node.type_only {
            self.name(&node.src);
        }
    }
    fn visit_call_expr(&mut self, node: &CallExpr) {
        if matches!(node.callee, Callee::Import(_)) {
            match &node.args[..] {
                [argument] if argument.spread.is_none() => match &*argument.expr {
                    Expr::Lit(Lit::Str(name)) => self.name(name),
                    _ => self.unsupported = true,
                },
                _ => self.unsupported = true,
            }
        }
        node.visit_children_with(self);
    }
    fn visit_ts_type(&mut self, _: &TsType) {}
    fn visit_ts_import_equals_decl(&mut self, _: &TsImportEqualsDecl) {
        self.unsupported = true;
    }
}
fn imports(name: &str, bytes: &[u8]) -> io::Result<Vec<String>> {
    let source = std::str::from_utf8(bytes).map_err(|_| invalid("Worker source is not UTF-8"))?;
    let map: Lrc<SourceMap> = Default::default();
    let file = map.new_source_file(FileName::Custom(name.into()).into(), source.to_owned());
    let syntax = if name.ends_with(".ts") {
        Syntax::Typescript(TsSyntax::default())
    } else {
        Syntax::Es(EsSyntax::default())
    };
    let lexer = Lexer::new(syntax, EsVersion::Es2022, StringInput::from(&*file), None);
    let mut parser = Parser::new_from(lexer);
    let module = parser
        .parse_module()
        .map_err(|_| invalid(format!("Worker syntax is invalid: {name}")))?;
    if !parser.take_errors().is_empty() {
        return Err(invalid(format!("Worker syntax diagnostics: {name}")));
    }
    let mut visitor = Imports::default();
    module.visit_with(&mut visitor);
    if visitor.unsupported {
        return Err(invalid(
            "nonliteral/dynamic Worker import providers are unsupported",
        ));
    }
    Ok(visitor.names)
}
impl Graph {
    pub fn capture(root: &Path, service: &str) -> io::Result<Self> {
        let mut files = BTreeMap::new();
        let mut queue = VecDeque::from([entry(service)?.to_string()]);
        let mut seen = BTreeSet::new();
        let mut total = 0usize;
        while let Some(name) = queue.pop_front() {
            if !seen.insert(name.clone()) {
                continue;
            }
            if seen.len() > 256 {
                return Err(invalid("Worker source graph exceeds 256 modules"));
            }
            let bytes = crate::home_web_serve::read_verified_file(&root.join(&name), 2 << 20)?
                .ok_or_else(|| invalid(format!("Worker source missing: {name}")))?;
            total += bytes.len();
            if total > 16 << 20 {
                return Err(invalid("Worker source graph exceeds16MiB"));
            }
            for specifier in imports(&name, &bytes)? {
                queue.push_back(resolve(service, &name, &specifier)?);
            }
            files.insert(name, bytes);
        }
        let name = manifest(service)?;
        files.insert(
            name.into(),
            crate::home_web_serve::read_verified_file(&root.join(name), 1 << 20)?
                .ok_or_else(|| invalid("Worker configuration is missing"))?,
        );
        let mut fingerprint = String::new();
        let receipts = files
            .iter()
            .map(|(path, bytes)| {
                let sha256 = hash(bytes);
                fingerprint.push_str(&format!("{path}\0{}\0{sha256}\n", bytes.len()));
                Receipt {
                    path: path.clone(),
                    bytes: bytes.len(),
                    sha256,
                }
            })
            .collect();
        Ok(Self {
            root: root.to_path_buf(),
            files,
            fingerprint: hash(fingerprint),
            receipts,
        })
    }
    pub fn verify(&self) -> io::Result<()> {
        for (name, expected) in &self.files {
            let actual = crate::home_web_serve::read_verified_file(&self.root.join(name), 2 << 20)?;
            if actual.as_ref() != Some(expected) {
                return Err(invalid(
                    "Worker source changed during its native build; retry after the edit completes",
                ));
            }
        }
        Ok(())
    }
    pub fn stage(&self, path: &Path) -> io::Result<()> {
        for (name, bytes) in &self.files {
            if name.ends_with(".toml") {
                continue;
            }
            let target = path.join(name);
            fs::create_dir_all(
                target
                    .parent()
                    .ok_or_else(|| invalid("Worker source parent missing"))?,
            )?;
            fs::write(target, bytes)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn worker_relative_provider_admission_is_closed_and_types_do_not_add_runtime_imports() {
        let code=b"import type {T} from 'node:fs';import{type X,y}from'./real.js';export*from'./more.ts';const z=import('./lazy.js');";
        assert_eq!(
            imports("entry.ts", code).unwrap(),
            ["./real.js", "./more.ts", "./lazy.js"]
        );
        for source in [
            "import(name)",
            "import('./x.js',{})",
            "import X = require('node:fs')",
        ] {
            assert!(imports("entry.ts", source.as_bytes()).is_err());
        }
        for name in [
            "node:fs",
            "https://host/x.js",
            "../../../../outside.js",
            "./bad%2ejs",
            "./x.css",
            "./x.js?raw",
        ] {
            assert!(resolve("sync", "server/sync-worker/src/worker.js", name).is_err());
        }
        assert_eq!(
            resolve(
                "directory",
                "server/directory/src/worker.js",
                "../../../kernel/src/statements.ts"
            )
            .unwrap(),
            "kernel/src/statements.ts"
        );
    }
}
