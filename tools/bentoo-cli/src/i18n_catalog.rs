// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Shared SWC AST helpers for the native slides i18n gates.
use std::{collections::BTreeMap, io};
use swc_common::{
    errors::{Handler, HANDLER},
    sync::Lrc,
    FileName, Globals, SourceMap, GLOBALS,
};
use swc_ecma_ast::*;
use swc_ecma_parser::{lexer::Lexer, Parser, StringInput, Syntax, TsSyntax};
use swc_ecma_visit::{Visit, VisitWith};

pub fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}

/// Parse TypeScript/JavaScript with SWC, refusing recovered syntax errors.
pub fn parse(source: &str, filename: &str) -> io::Result<Module> {
    GLOBALS.set(&Globals::new(), || {
        let cm: Lrc<SourceMap> = Default::default();
        let handler = Handler::with_emitter_writer(Box::new(io::sink()), Some(cm.clone()));
        let file = cm.new_source_file(FileName::Custom(filename.into()).into(), source.to_string());
        let syntax = Syntax::Typescript(TsSyntax {
            decorators: true,
            ..Default::default()
        });
        let lexer = Lexer::new(syntax, EsVersion::latest(), StringInput::from(&*file), None);
        let mut parser = Parser::new_from(lexer);
        let module = HANDLER.set(&handler, || {
            parser
                .parse_module()
                .map_err(|e| invalid(format!("{filename}: invalid syntax: {e:?}")))
        })?;
        if !parser.take_errors().is_empty() || handler.has_errors() {
            return Err(invalid(format!(
                "{filename}: recovered parser errors are refused"
            )));
        }
        Ok(module)
    })
}

fn unwrap_expr(mut expr: &Expr) -> &Expr {
    loop {
        match expr {
            Expr::TsAs(e) => expr = &e.expr,
            Expr::TsTypeAssertion(e) => expr = &e.expr,
            Expr::TsConstAssertion(e) => expr = &e.expr,
            Expr::TsNonNull(e) => expr = &e.expr,
            Expr::Paren(e) => expr = &e.expr,
            _ => return expr,
        }
    }
}

#[derive(Default)]
struct Decls {
    found: BTreeMap<String, Expr>,
}

impl Visit for Decls {
    fn visit_var_declarator(&mut self, n: &VarDeclarator) {
        if let Pat::Ident(id) = &n.name {
            if let Some(init) = &n.init {
                if matches!(
                    id.id.sym.as_ref(),
                    "PACKED_LOCALES" | "CELL" | "ROW" | "GROUPS"
                ) {
                    self.found.insert(id.id.sym.to_string(), (**init).clone());
                }
            }
        }
        n.visit_children_with(self);
    }
}

pub struct Packed {
    pub locales: Vec<String>,
    pub table: BTreeMap<String, Vec<Option<String>>>,
}

/// Decode the generated column-major `slides/src/i18n/packed.ts` table exactly
/// as its `unpack()` function does, without executing JavaScript.
pub fn decode_packed(source: &str) -> io::Result<Packed> {
    let module = parse(source, "slides/src/i18n/packed.ts")?;
    let mut decls = Decls::default();
    module.visit_with(&mut decls);
    let get = |name: &str| -> io::Result<&Expr> {
        decls
            .found
            .get(name)
            .map(unwrap_expr)
            .ok_or_else(|| invalid(format!("packed.ts: missing {name}")))
    };
    let str_of = |expr: &Expr| -> io::Result<String> {
        match unwrap_expr(expr) {
            Expr::Lit(Lit::Str(s)) => Ok(s.value.to_string_lossy().into_owned()),
            other => Err(invalid(format!(
                "packed.ts: expected string, got {other:?}"
            ))),
        }
    };
    let locales = match get("PACKED_LOCALES")? {
        Expr::Array(arr) => arr
            .elems
            .iter()
            .filter_map(|e| e.as_ref())
            .map(|e| {
                if e.spread.is_some() {
                    return Err(invalid("packed.ts: spread in PACKED_LOCALES"));
                }
                str_of(&e.expr)
            })
            .collect::<io::Result<Vec<_>>>()?,
        other => return Err(invalid(format!("packed.ts: bad PACKED_LOCALES: {other:?}"))),
    };
    let cell = str_of(get("CELL")?)?;
    let row = str_of(get("ROW")?)?;
    let groups = match get("GROUPS")? {
        Expr::Array(arr) => &arr.elems,
        other => return Err(invalid(format!("packed.ts: bad GROUPS: {other:?}"))),
    };
    let mut rows: Vec<Vec<Option<String>>> = Vec::new();
    for group in groups.iter().filter_map(|e| e.as_ref()) {
        let pair = match &*group.expr {
            Expr::Array(pair) => &pair.elems,
            other => return Err(invalid(format!("packed.ts: bad group: {other:?}"))),
        };
        if pair.len() != 2 {
            return Err(invalid("packed.ts: group is not a [cols, text] pair"));
        }
        let cols = match &*pair[0].as_ref().unwrap().expr {
            Expr::Array(cols) => cols
                .elems
                .iter()
                .filter_map(|e| e.as_ref())
                .map(|e| match &*e.expr {
                    Expr::Lit(Lit::Num(n)) => Ok(n.value as usize),
                    other => Err(invalid(format!("packed.ts: bad column: {other:?}"))),
                })
                .collect::<io::Result<Vec<_>>>()?,
            other => return Err(invalid(format!("packed.ts: bad cols: {other:?}"))),
        };
        let text = str_of(&pair[1].as_ref().unwrap().expr)?;
        for (n, line) in text.split(&row).enumerate() {
            let cells: Vec<&str> = line.split(&cell).collect();
            let target = if n < rows.len() {
                &mut rows[n]
            } else {
                rows.push(Vec::new());
                rows.last_mut().unwrap()
            };
            for (j, &col) in cols.iter().enumerate() {
                let value = cells
                    .get(j)
                    .copied()
                    .filter(|s| !s.is_empty())
                    .map(String::from);
                if col >= target.len() {
                    target.resize(col + 1, None);
                }
                target[col] = value;
            }
        }
    }
    let mut table = BTreeMap::new();
    for r in rows {
        if let Some(Some(key)) = r.first() {
            table.insert(key.clone(), r[1..].to_vec());
        }
    }
    Ok(Packed { locales, table })
}

/// Keys of an object literal (`Object.keys(obj)` on string/identifier keys).
pub fn object_literal_keys(obj: &ObjectLit) -> Vec<String> {
    obj.props
        .iter()
        .filter_map(|prop| match prop {
            PropOrSpread::Prop(p) => match &**p {
                Prop::KeyValue(kv) => match &kv.key {
                    PropName::Str(s) => Some(s.value.to_string_lossy().into_owned()),
                    PropName::Ident(i) => Some(i.sym.to_string()),
                    PropName::Num(n) => Some(n.value.to_string()),
                    _ => None,
                },
                Prop::Shorthand(i) => Some(i.sym.to_string()),
                _ => None,
            },
            _ => None,
        })
        .collect()
}

/// Find `export const <name> = { ... }` (or `export let/var`) in a module.
pub fn exported_object(module: &Module, name: &str) -> io::Result<Option<ObjectLit>> {
    #[derive(Default)]
    struct Finder<'a> {
        name: &'a str,
        found: Option<ObjectLit>,
    }
    impl Visit for Finder<'_> {
        fn visit_export_decl(&mut self, n: &ExportDecl) {
            if let Decl::Var(var) = &n.decl {
                for d in &var.decls {
                    if let Pat::Ident(id) = &d.name {
                        if id.id.sym.as_ref() == self.name {
                            if let Some(init) = &d.init {
                                if let Expr::Object(obj) = unwrap_expr(init) {
                                    self.found = Some(obj.clone());
                                }
                            }
                        }
                    }
                }
            }
            n.visit_children_with(self);
        }
    }
    let mut finder = Finder { name, found: None };
    module.visit_with(&mut finder);
    Ok(finder.found)
}
