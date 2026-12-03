// SPDX-License-Identifier: MIT
//! The same Rust SWC eraser family used by Amaro, with no JS/WASM host.
use super::invalid;
use std::{collections::BTreeSet, io};
use swc_common::{
    errors::{Handler, HANDLER},
    sync::Lrc,
    FileName, Globals, SourceMap, GLOBALS,
};
use swc_ecma_ast::{CallExpr, Callee, EsVersion, ExportAll, ImportDecl, NamedExport};
use swc_ecma_parser::{lexer::Lexer, EsSyntax, Parser, StringInput, Syntax, TsSyntax};
use swc_ecma_visit::{Visit, VisitWith};

#[derive(Default)]
struct Imports {
    paths: Vec<String>,
    dynamic: bool,
}
impl Visit for Imports {
    fn visit_import_decl(&mut self, n: &ImportDecl) {
        if !n.type_only {
            self.paths.push(n.src.value.to_string_lossy().into_owned());
        }
    }
    fn visit_named_export(&mut self, n: &NamedExport) {
        if !n.type_only {
            if let Some(src) = &n.src {
                self.paths.push(src.value.to_string_lossy().into_owned());
            }
        }
    }
    fn visit_export_all(&mut self, n: &ExportAll) {
        if !n.type_only {
            self.paths.push(n.src.value.to_string_lossy().into_owned());
        }
    }
    fn visit_call_expr(&mut self, n: &CallExpr) {
        if matches!(n.callee, Callee::Import(_))
            || matches!(&n.callee,Callee::Expr(e) if matches!(&**e,swc_ecma_ast::Expr::Ident(i) if i.sym==*"require"))
        {
            self.dynamic = true;
        }
        n.visit_children_with(self);
    }
}

/// Inspect real syntax before erasure. A new dependency spelling that the
/// original generator's fixed recipe cannot discover fails closed.
pub fn audit_imports(source: &str, filename: &str, discovered: &[String]) -> io::Result<()> {
    let expected = discovered
        .iter()
        .map(|f| format!("./{f}"))
        .collect::<BTreeSet<_>>();
    let imports = parse_imports(source, filename, true)?;
    if imports.dynamic {
        return Err(invalid(
            "dynamic import/require is outside the generated kernel closure",
        ));
    }
    for path in imports.paths {
        if !expected.contains(&path) {
            return Err(invalid(format!(
                "{filename}: runtime dependency {path:?} is not admitted by the complete original closure recipe"
            )));
        }
    }
    Ok(())
}

fn parse_imports(source: &str, filename: &str, typescript: bool) -> io::Result<Imports> {
    GLOBALS.set(&Globals::new(), || {
        let cm: Lrc<SourceMap> = Default::default();
        let file = cm.new_source_file(FileName::Custom(filename.into()).into(), source.to_string());
        let syntax = if typescript {
            Syntax::Typescript(TsSyntax {
                decorators: true,
                ..Default::default()
            })
        } else {
            Syntax::Es(EsSyntax::default())
        };
        let lexer = Lexer::new(syntax, EsVersion::latest(), StringInput::from(&*file), None);
        let mut parser = Parser::new_from(lexer);
        let module = parser
            .parse_module()
            .map_err(|e| invalid(format!("{filename}: invalid module syntax: {e:?}")))?;
        if !parser.take_errors().is_empty() {
            return Err(invalid(format!(
                "{filename}: recovered parser errors are refused"
            )));
        }
        let mut found = Imports::default();
        module.visit_with(&mut found);
        Ok(found)
    })
}

pub fn erase(source: &str, filename: &str) -> io::Result<String> {
    // Version 52 preserves the shipped Node/Amaro byte layout: erased non-ASCII
    // text uses same-width Unicode whitespace and ASI guards are conditional.
    // Newer erasers have different bytes even when their JS behavior agrees.
    GLOBALS.set(&Globals::new(), || {
        let cm: Lrc<SourceMap> = Default::default();
        let handler = Handler::with_emitter_writer(Box::new(io::sink()), Some(cm.clone()));
        // SWC 52's erasure visitor emits unsupported-syntax diagnostics through
        // this scoped handler, independently of operate's parser-handler arg.
        // Without binding it, enum/namespace/parameter-property diagnostics are
        // silently absent even though handler.has_errors() is checked below.
        let result = HANDLER
            .set(&handler, || {
                swc_ts_fast_strip::operate(
                    &cm,
                    &handler,
                    source.to_string(),
                    swc_ts_fast_strip::Options {
                        module: Some(true),
                        filename: Some(filename.into()),
                        mode: swc_ts_fast_strip::Mode::StripOnly,
                        ..Default::default()
                    },
                )
            })
            .map_err(|e| invalid(format!("{filename}: {e}")))?;
        if handler.has_errors() || result.map.is_some() {
            return Err(invalid(format!(
                "{filename}: type erasure reported errors or an unexpected source map"
            )));
        }
        Ok(result.code)
    })
}

pub fn audit_output(source: &str, filename: &str, names: &BTreeSet<String>) -> io::Result<()> {
    let imports = parse_imports(source, filename, false)?;
    if imports.dynamic {
        return Err(invalid("generated module has a dynamic runtime dependency"));
    }
    for path in imports.paths {
        if !path.strip_prefix("./").is_some_and(|p| names.contains(p)) {
            return Err(invalid(format!(
                "{filename}: generated runtime import {path:?} has no generated sibling"
            )));
        }
    }
    Ok(())
}
