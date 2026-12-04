// SPDX-License-Identifier: AGPL-3.0-only
// Closed source graph for the original AGPL directory tooling, not the apps.
// See server/directory/LICENSE.
//! Test-only closed original module graph; never a generic JavaScript runner.
use super::*;
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    fs,
    path::Component,
};
use swc_common::{sync::Lrc, FileName, Globals, SourceMap, GLOBALS};
use swc_ecma_ast::*;
use swc_ecma_parser::{lexer::Lexer, EsSyntax, Parser, StringInput, Syntax, TsSyntax};
use swc_ecma_visit::{Visit, VisitWith};

pub(super) struct Graph {
    snapshot: crate::home_signing::InputSnapshot,
    pub(super) files: BTreeMap<String, Vec<u8>>,
}
fn walk(
    snapshot: &mut crate::home_signing::InputSnapshot,
    root: &Path,
    relative: &str,
    files: &mut BTreeMap<String, Vec<u8>>,
    depth: usize,
) -> io::Result<()> {
    if depth > 8 || files.len() > 256 {
        return Err(invalid("devvars original module set budget"));
    }
    for (name, directory) in snapshot.directory(&root.join(relative))? {
        let relative = format!("{relative}/{name}");
        if directory {
            walk(snapshot, root, &relative, files, depth + 1)?;
        } else {
            files.insert(
                relative.clone(),
                snapshot.read(&root.join(relative), 2 * 1024 * 1024)?,
            );
        }
    }
    Ok(())
}
impl Graph {
    pub(super) fn capture(root: &Path) -> io::Result<Self> {
        let mut snapshot = crate::home_signing::InputSnapshot::new();
        let mut files = BTreeMap::new();
        for directory in ["kernel/src", "server/directory/src"] {
            walk(&mut snapshot, root, directory, &mut files, 0)?;
        }
        for name in [
            "server/directory/lever.mjs",
            "server/directory/logkeys.mjs",
            "server/directory/drill.mjs",
        ] {
            files.insert(name.into(), snapshot.read(&root.join(name), 1024 * 1024)?);
        }
        let mut recipe = String::new();
        for (name, bytes) in &files {
            let text = std::str::from_utf8(bytes)
                .map_err(invalid)?
                .replace("\r\n", "\n");
            if text.contains('\r') {
                return Err(invalid("original graph has lone CR"));
            }
            recipe.push_str(&format!("{name} {}\n", hash(text.as_bytes())));
        }
        if files.len() != 80
            || hash(recipe.as_bytes())
                != "5d165332f5408f1ba541f6f03a46a18ee8cea9d49b35dc42126ee77867cd8264"
        {
            return Err(invalid(
                "complete original devvars module source set changed",
            ));
        }
        let out = Self { snapshot, files };
        out.admit()?;
        Ok(out)
    }
    pub(super) fn admit(&self) -> io::Result<()> {
        let mut queue = VecDeque::from(["server/directory/lever.mjs".to_string()]);
        let mut seen = BTreeSet::new();
        while let Some(name) = queue.pop_front() {
            if !seen.insert(name.clone()) {
                continue;
            }
            let source = self
                .files
                .get(&name)
                .ok_or_else(|| invalid("original dependency not captured"))?;
            for specifier in dependencies(source, name.ends_with(".ts"))? {
                if matches!(specifier.as_str(), "node:fs/promises" | "node:url") {
                    continue;
                }
                if !specifier.starts_with('.') || specifier.contains(['\\', ':', '\0', '?', '#']) {
                    return Err(invalid("unreviewed original dependency provider"));
                }
                let mut path = Path::new(&name).parent().unwrap().to_path_buf();
                for component in Path::new(&specifier).components() {
                    match component {
                        Component::CurDir => {}
                        Component::ParentDir => {
                            if !path.pop() {
                                return Err(invalid("original graph escapes root"));
                            }
                        }
                        Component::Normal(v) => path.push(v),
                        _ => return Err(invalid("absolute original graph dependency")),
                    }
                }
                let path = path
                    .to_str()
                    .ok_or_else(|| invalid("original graph path encoding"))?
                    .replace('\\', "/");
                if !self.files.contains_key(&path) {
                    return Err(invalid(format!(
                        "original graph dependency is not a captured explicit module: {path}"
                    )));
                }
                queue.push_back(path);
            }
        }
        Ok(())
    }
    pub(super) fn copy(&self, stage: &Path) -> io::Result<()> {
        for (name, bytes) in &self.files {
            let path = stage.join(name);
            fs::create_dir_all(path.parent().unwrap())?;
            fs::write(path, bytes)?;
        }
        Ok(())
    }
    pub(super) fn verify(&self, stage: &Path) -> io::Result<()> {
        self.snapshot.verify()?;
        for (name, bytes) in &self.files {
            if fs::read(stage.join(name))? != *bytes {
                return Err(invalid("staged original module changed"));
            }
        }
        Ok(())
    }
}
#[derive(Default)]
struct Imports {
    names: Vec<String>,
    refused: bool,
}
impl Imports {
    fn source(&mut self, value: &Str) {
        if let Some(name) = value.value.as_str() {
            self.names.push(name.into());
        } else {
            self.refused = true;
        }
    }
}
impl Visit for Imports {
    fn visit_import_decl(&mut self, n: &ImportDecl) {
        self.source(&n.src);
    }
    fn visit_named_export(&mut self, n: &NamedExport) {
        if let Some(s) = &n.src {
            self.source(s);
        }
    }
    fn visit_export_all(&mut self, n: &ExportAll) {
        self.source(&n.src);
    }
    fn visit_expr(&mut self, n: &Expr) {
        if matches!(n, Expr::Ident(i) if i.sym == *"require") {
            self.refused = true;
        }
        n.visit_children_with(self);
    }
    fn visit_call_expr(&mut self, n: &CallExpr) {
        if matches!(n.callee, Callee::Import(_)) {
            self.refused = true;
        }
        n.visit_children_with(self);
    }
    fn visit_ts_import_equals_decl(&mut self, _: &TsImportEqualsDecl) {
        self.refused = true;
    }
}
fn dependencies(bytes: &[u8], typescript: bool) -> io::Result<Vec<String>> {
    GLOBALS.set(&Globals::new(), || {
        let cm: Lrc<SourceMap> = Default::default();
        let file = cm.new_source_file(
            FileName::Custom("original-devvars-module".into()).into(),
            std::str::from_utf8(bytes).map_err(invalid)?.to_owned(),
        );
        let syntax = if typescript {
            Syntax::Typescript(TsSyntax::default())
        } else {
            Syntax::Es(EsSyntax::default())
        };
        let mut parser = Parser::new_from(Lexer::new(
            syntax,
            EsVersion::latest(),
            StringInput::from(&*file),
            None,
        ));
        let module = parser
            .parse_module()
            .map_err(|e| invalid(format!("original devvars graph parse: {e:?}")))?;
        if !parser.take_errors().is_empty() {
            return Err(invalid("original devvars module recoverable parse errors"));
        }
        let mut imports = Imports::default();
        module.visit_with(&mut imports);
        if imports.refused {
            return Err(invalid("original devvars graph dynamic provider refused"));
        }
        Ok(imports.names)
    })
}
