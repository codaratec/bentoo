// SPDX-License-Identifier: MIT
//! Exact-pin acknowledged dead `--browser` branch in
//! `scripts/test-dash-rust-formula.ts`. SWC verifies the branch is the final
//! top-level `if (process.argv.includes('--browser'))` statement and contains
//! the only dynamic imports and Node/browser-tool references in the whole
//! module graph; esbuild maps the two imported Node specifiers to inert stubs,
//! and the worker never supplies `--browser`.
use super::*;
use swc_common::{sync::Lrc, FileName, Globals, SourceMap, GLOBALS};
use swc_ecma_ast::*;
use swc_ecma_parser::{lexer::Lexer, Parser, StringInput, Syntax, TsSyntax};
use swc_ecma_visit::{Visit, VisitWith};

const ENTRY: &str = "scripts/test-dash-rust-formula.ts";
const PIN: &str = "3bc520a24f8645bb878aaffb7ff9a4ecb39f50aee05c7f7a62036c5d44a20891";

fn test_is_browser_guard(test: &Expr) -> bool {
    let Expr::Call(call) = test else {
        return false;
    };
    let Callee::Expr(callee) = &call.callee else {
        return false;
    };
    let Expr::Member(member) = &**callee else {
        return false;
    };
    if !matches!(&member.prop, MemberProp::Ident(name) if name.sym == "includes")
        || call.args.len() != 1
        || call.args[0].spread.is_some()
    {
        return false;
    }
    let Expr::Lit(Lit::Str(arg)) = &*call.args[0].expr else {
        return false;
    };
    if arg.value != "--browser" {
        return false;
    }
    let Expr::Member(argv) = &*member.obj else {
        return false;
    };
    matches!(&argv.prop, MemberProp::Ident(name) if name.sym == "argv")
        && matches!(&*argv.obj, Expr::Ident(id) if id.sym == "process")
}
fn import_shape(call: &CallExpr) -> &'static str {
    let Some(ExprOrSpread { spread: None, expr }) = call.args.first() else {
        return "";
    };
    match &**expr {
        Expr::Lit(Lit::Str(value)) => match value.value.to_string_lossy().as_ref() {
            "node:fs/promises" => "fs/promises",
            "node:url" => "url",
            _ => "",
        },
        Expr::Bin(bin) if bin.op == BinaryOp::NullishCoalescing => {
            let left_ok = matches!(&*bin.left, Expr::Member(member)
                if matches!(&member.prop, MemberProp::Ident(name) if name.sym == "PLAYWRIGHT_MODULE")
                    && matches!(&*member.obj, Expr::Member(env)
                        if matches!(&env.prop, MemberProp::Ident(name) if name.sym == "env")
                            && matches!(&*env.obj, Expr::Ident(id) if id.sym == "process")));
            let right_ok = matches!(&*bin.right, Expr::Lit(Lit::Str(s)) if s.value == "playwright");
            if left_ok && right_ok {
                "playwright"
            } else {
                ""
            }
        }
        _ => "",
    }
}
#[derive(Default)]
struct Shapes {
    guard: Option<(usize, usize)>,
    imports: Vec<(&'static str, usize)>,
    flagged_strings: usize,
    dynamic_imports: usize,
    last_statement_is_guard: bool,
}
impl Visit for Shapes {
    fn visit_str(&mut self, node: &Str) {
        if matches!(
            node.value.to_string_lossy().as_ref(),
            "node:fs/promises" | "node:url" | "playwright" | "PLAYWRIGHT_MODULE"
        ) {
            self.flagged_strings += 1;
        }
    }
    fn visit_call_expr(&mut self, node: &CallExpr) {
        if matches!(node.callee, Callee::Import(_)) {
            self.dynamic_imports += 1;
            let shape = import_shape(node);
            self.imports.push((shape, node.span.lo.0 as usize));
        }
        node.visit_children_with(self);
    }
}
fn audit_source(source: &str, path: &str) -> io::Result<Shapes> {
    GLOBALS.set(&Globals::new(), || {
        let map: Lrc<SourceMap> = Default::default();
        let file = map.new_source_file(FileName::Custom(path.to_owned()).into(), source.to_owned());
        let mut parser = Parser::new_from(Lexer::new(
            Syntax::Typescript(TsSyntax::default()),
            EsVersion::latest(),
            StringInput::from(&*file),
            None,
        ));
        let module = parser
            .parse_module()
            .map_err(|e| invalid(format!("dash-rust-formula guard syntax: {e:?}")))?;
        if !parser.take_errors().is_empty() {
            return Err(invalid("dash-rust-formula guard recoverable syntax error"));
        }
        let mut shapes = Shapes::default();
        if path == ENTRY {
            let guards = module
                .body
                .iter()
                .filter_map(|item| match item {
                    ModuleItem::Stmt(Stmt::If(if_stmt)) if test_is_browser_guard(&if_stmt.test) => {
                        Some((if_stmt.span.lo.0 as usize, if_stmt.span.hi.0 as usize))
                    }
                    _ => None,
                })
                .collect::<Vec<_>>();
            if guards.len() != 1 {
                return Err(invalid("dash-rust-formula browser guard shape drift"));
            }
            shapes.guard = Some(guards[0]);
            shapes.last_statement_is_guard = matches!(
                module.body.last(),
                Some(ModuleItem::Stmt(Stmt::If(if_stmt))) if test_is_browser_guard(&if_stmt.test)
            );
        }
        module.visit_with(&mut shapes);
        if path == ENTRY {
            let (lo, hi) = shapes.guard.ok_or_else(|| invalid("missing reviewed browser guard"))?;
            if !shapes.last_statement_is_guard
                || shapes.flagged_strings != 3
                || shapes.dynamic_imports != 3
            {
                return Err(invalid(format!(
                    "unreviewed dash-rust-formula browser guard: last={} strings={} imports={} kinds={:?}",
                    shapes.last_statement_is_guard,
                    shapes.flagged_strings,
                    shapes.dynamic_imports,
                    shapes.imports
                )));
            }
            let mut kinds = shapes
                .imports
                .iter()
                .map(|(kind, at)| (*kind, *at >= lo && *at < hi))
                .collect::<Vec<_>>();
            kinds.sort_by_key(|(_, at)| *at);
            if kinds
                != vec![
                    ("playwright", true),
                    ("fs/promises", true),
                    ("url", true),
                ]
            {
                return Err(invalid("unreviewed dash-rust-formula browser imports"));
            }
        } else if shapes.dynamic_imports != 0 || shapes.flagged_strings != 0 {
            return Err(invalid(format!(
                "browser branch reference outside the reviewed entry: {path}"
            )));
        }
        Ok(shapes)
    })
}
pub(super) fn audit(rig: &Rig, snapshot: &Snapshot) -> io::Result<()> {
    if !super::registry::guarded_browser_branch(rig) || rig.terminal {
        return Ok(());
    }
    approval(snapshot.text(ENTRY)?, PIN)?;
    for path in std::iter::once(ENTRY).chain(rig.modules.iter().map(|(p, _)| *p)) {
        audit_source(snapshot.text(path)?, path)?;
    }
    Ok(())
}
pub(super) fn evidence() -> Value {
    json!({"id":"guarded-browser-branch","entry":ENTRY,"guard":"if (process.argv.includes('--browser'))","imports":["process.env.PLAYWRIGHT_MODULE ?? 'playwright'","node:fs/promises","node:url"],"stub_exports":{"node:fs/promises":["mkdir","writeFile"],"node:url":["fileURLToPath"]},"audit":"SWC proves the guarded branch is the final top-level statement and holds all dynamic imports and flagged specifiers; inert stubs are never reached"})
}
