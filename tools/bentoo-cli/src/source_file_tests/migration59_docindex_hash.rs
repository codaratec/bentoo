// SPDX-License-Identifier: MIT
//! Exact-pin closed SHA-256 capability for `scripts/test-doc-index.mjs`.
//! SWC audits the whole module graph for its single
//! `createHash('sha256').update(string, 'utf8').digest('hex')` call shape;
//! Rust independently computes SHA-256 over every digested input and verifies
//! every digest output.
use super::*;
use swc_common::{sync::Lrc, FileName, Globals, SourceMap, GLOBALS};
use swc_ecma_ast::*;
use swc_ecma_parser::{lexer::Lexer, EsSyntax, Parser, StringInput, Syntax};
use swc_ecma_visit::{Visit, VisitWith};

const ENTRY: &str = "scripts/test-doc-index.mjs";
const MODULE: &str = "home/doc-index.mjs";
const PIN: &str = "cfffa4272dec186e2e07aacb38ec8c3a5f716bf8223d9ad46a776797c3bdac3b";
const LIMIT: usize = 1024 * 1024;

#[derive(Default)]
struct Shapes {
    imports: usize,
    create_hash_refs: usize,
    digests: usize,
    unreviewed: usize,
}
fn member_callee(node: &CallExpr) -> Option<(&Expr, &IdentName)> {
    let Callee::Expr(callee) = &node.callee else {
        return None;
    };
    let Expr::Member(member) = &**callee else {
        return None;
    };
    let MemberProp::Ident(name) = &member.prop else {
        return None;
    };
    Some((&member.obj, name))
}
fn literal_is(node: Option<&Expr>, text: &str) -> bool {
    matches!(node, Some(Expr::Lit(Lit::Str(s))) if s.value.to_string_lossy().as_ref() == text)
}
fn reviewed_digest_chain(node: &CallExpr) -> bool {
    let Some((digest_obj, digest_name)) = member_callee(node) else {
        return false;
    };
    if digest_name.sym != "digest"
        || node.type_args.is_some()
        || node.args.len() != 1
        || node.args[0].spread.is_some()
        || !literal_is(Some(&*node.args[0].expr), "hex")
    {
        return false;
    }
    let Expr::Call(update) = digest_obj else {
        return false;
    };
    let Some((hash_obj, update_name)) = member_callee(update) else {
        return false;
    };
    if update_name.sym != "update"
        || update.args.len() != 2
        || update.args.iter().any(|arg| arg.spread.is_some())
        || update.type_args.is_some()
        || !literal_is(Some(&*update.args[1].expr), "utf8")
    {
        return false;
    }
    let Expr::Call(create) = hash_obj else {
        return false;
    };
    matches!(&create.callee, Callee::Expr(inner) if matches!(&**inner, Expr::Ident(id) if id.sym == "createHash"))
        && create.args.len() == 1
        && create.args[0].spread.is_none()
        && create.type_args.is_none()
        && literal_is(Some(&*create.args[0].expr), "sha256")
}
fn is_digest_chain_subcall(node: &CallExpr) -> bool {
    match &node.callee {
        Callee::Expr(callee) => match &**callee {
            Expr::Ident(id) => id.sym == "createHash",
            Expr::Member(member) => matches!(&*member.obj, Expr::Call(inner)
                if matches!(&inner.callee, Callee::Expr(callee) if root_ident(callee) == Some("createHash"))),
            _ => false,
        },
        _ => false,
    }
}
fn root_ident(expr: &Expr) -> Option<&str> {
    match expr {
        Expr::Ident(id) => Some(id.sym.as_ref()),
        Expr::Member(member) => root_ident(&member.obj),
        Expr::Call(call) => match &call.callee {
            Callee::Expr(inner) => root_ident(inner),
            _ => None,
        },
        _ => None,
    }
}
impl Visit for Shapes {
    fn visit_import_decl(&mut self, node: &ImportDecl) {
        if node.src.value == "node:crypto" {
            self.imports += 1;
            let allowed = node.specifiers.len() == 1
                && matches!(&node.specifiers[0], ImportSpecifier::Named(named)
                if named.local.sym == "createHash"
                    && named.imported.as_ref().is_none_or(|imported| match imported {
                        ModuleExportName::Ident(id) => id.sym == "createHash",
                        ModuleExportName::Str(s) => s.value.to_string_lossy() == "createHash",
                    }));
            if !allowed {
                self.unreviewed += 1;
            }
        }
        node.visit_children_with(self);
    }
    fn visit_ident(&mut self, node: &Ident) {
        if node.sym == "createHash" {
            self.create_hash_refs += 1;
        }
    }
    fn visit_call_expr(&mut self, node: &CallExpr) {
        if let Callee::Expr(callee) = &node.callee {
            if root_ident(callee) == Some("createHash") {
                if reviewed_digest_chain(node) {
                    self.digests += 1;
                } else if !is_digest_chain_subcall(node) {
                    self.unreviewed += 1;
                }
            }
        }
        node.visit_children_with(self);
    }
}
fn audit_source(source: &str, path: &str) -> io::Result<Shapes> {
    GLOBALS.set(&Globals::new(), || {
        let map: Lrc<SourceMap> = Default::default();
        let file = map.new_source_file(FileName::Custom(path.to_owned()).into(), source.to_owned());
        let mut parser = Parser::new_from(Lexer::new(
            Syntax::Es(EsSyntax::default()),
            EsVersion::latest(),
            StringInput::from(&*file),
            None,
        ));
        let module = parser
            .parse_module()
            .map_err(|e| invalid(format!("doc-index hash source syntax: {e:?}")))?;
        if !parser.take_errors().is_empty() {
            return Err(invalid("doc-index hash source recoverable syntax error"));
        }
        let mut shapes = Shapes::default();
        module.visit_with(&mut shapes);
        match path {
            ENTRY => {
                if shapes.imports != 1
                    || shapes.create_hash_refs != 2
                    || shapes.digests != 1
                    || shapes.unreviewed != 0
                {
                    return Err(invalid(format!(
                        "unreviewed doc-index entry hash shape: imports={} refs={} digests={} unreviewed={}",
                        shapes.imports, shapes.create_hash_refs, shapes.digests, shapes.unreviewed
                    )));
                }
            }
            _ => {
                if shapes.imports != 0
                    || shapes.create_hash_refs != 0
                    || shapes.digests != 0
                    || shapes.unreviewed != 0
                {
                    return Err(invalid(format!(
                        "crypto reference outside the reviewed doc-index entry: {path}"
                    )));
                }
            }
        }
        Ok(shapes)
    })
}
fn decode_hex(text: &str) -> io::Result<Vec<u8>> {
    if !text.len().is_multiple_of(2)
        || text.len() / 2 > LIMIT
        || !text.bytes().all(|b| b.is_ascii_hexdigit())
        || text.bytes().any(|b| b.is_ascii_uppercase())
    {
        return Err(invalid("noncanonical doc-index hash hex evidence"));
    }
    let mut out = Vec::with_capacity(text.len() / 2);
    for chunk in text.as_bytes().chunks(2) {
        let hi = (chunk[0] as char).to_digit(16).unwrap_or_default() as u8;
        let lo = (chunk[1] as char).to_digit(16).unwrap_or_default() as u8;
        out.push((hi << 4) | lo);
    }
    Ok(out)
}
pub(super) struct Contract {
    bootstrap: String,
}
impl Contract {
    pub(super) fn capture(rig: &Rig, snapshot: &Snapshot, key: &str) -> io::Result<Option<Self>> {
        if !super::registry::docindex_hash(rig) {
            return Ok(None);
        }
        approval(snapshot.text(ENTRY)?, PIN)?;
        if !rig.modules.is_empty() && rig.modules[0].0 != MODULE {
            return Err(invalid("doc-index module graph drift"));
        }
        for path in std::iter::once(ENTRY).chain(rig.modules.iter().map(|(p, _)| *p)) {
            audit_source(snapshot.text(path)?, path)?;
        }
        if key.len() != 64
            || !key
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return Err(invalid("doc-index SHA-256 requires private audit key"));
        }
        let bootstrap = include_str!("migration59_docindex_hash.js")
            .replace(
                "__AUDIT_KEY__",
                &serde_json::to_string(key).map_err(invalid)?,
            )
            .replace("__LIMIT__", &LIMIT.to_string());
        Ok(Some(Self { bootstrap }))
    }
    pub(super) fn bootstrap(&self) -> &str {
        &self.bootstrap
    }
    pub(super) fn evidence() -> Value {
        json!({"id":"doc-index-closed-sha256","create_hash":1,"digest_shapes":["hex"],"max_input_bytes":LIMIT,"audit":"every digested input byte sequence and SHA-256 digest output is independently re-checked by Rust against sha2::Sha256"})
    }
    /// Validates every closed SHA-256 event and returns the remaining audit
    /// events with renumbered sequence numbers for the standard read contract.
    pub(super) fn validate(&self, result: &Value) -> io::Result<Value> {
        let events = result["fileAudits"]
            .as_array()
            .ok_or_else(|| invalid("doc-index SHA-256 missing authenticated events"))?;
        let mut reads = Vec::new();
        let mut digests = 0;
        for (at, event) in events.iter().enumerate() {
            if event["kind"] != "source-file-audit" || event["seq"].as_u64() != Some(at as u64 + 1)
            {
                return Err(invalid("doc-index SHA-256 audit ordering/shape drift"));
            }
            match event["op"].as_str() {
                Some("docindex-sha256") => {
                    let input = decode_hex(
                        event["input_hex"]
                            .as_str()
                            .ok_or_else(|| invalid("missing doc-index hash input"))?,
                    )?;
                    let expected = format!("{:x}", Sha256::digest(&input));
                    if event["bytes"].as_u64() != Some(input.len() as u64)
                        || event["output_hex"].as_str() != Some(expected.as_str())
                        || event["encoding"].as_str() != Some("hex")
                    {
                        return Err(invalid("doc-index SHA-256 evidence drift"));
                    }
                    digests += 1;
                }
                _ => {
                    let mut read = event.clone();
                    read["seq"] = json!(reads.len() + 1);
                    reads.push(read);
                }
            }
        }
        if digests < 2 {
            return Err(invalid(
                "doc-index SHA-256 capability did not exercise the fixture corpus",
            ));
        }
        let mut projected = result.clone();
        projected["fileAudits"] = Value::Array(reads);
        Ok(projected)
    }
}
