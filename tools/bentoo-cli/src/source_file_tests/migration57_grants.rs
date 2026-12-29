// SPDX-License-Identifier: MIT
//! Exact-pin closed Buffer capability for `scripts/test-mail-grants.ts`.
//! The whole entry is audited with SWC for its 5 `Buffer.from`, 1 `Buffer.concat`,
//! 1 `.includes` and 3 `.toString` shapes; every runtime byte input, encoded
//! output and boolean membership result is independently re-checked by Rust.
use super::*;
use swc_common::{sync::Lrc, FileName, Globals, SourceMap, GLOBALS};
use swc_ecma_ast::*;
use swc_ecma_parser::{lexer::Lexer, Parser, StringInput, Syntax, TsSyntax};
use swc_ecma_visit::{Visit, VisitWith};

const ENTRY: &str = "scripts/test-mail-grants.ts";
const PIN: &str = "ffe8585eacb33e7a713ca0e0e80182c86fc3ef79111cb1961722617ef7bd3c08";
const LIMIT: usize = 8 * 1024 * 1024;

#[derive(Default)]
struct Shapes {
    created_names: BTreeSet<String>,
    refs: usize,
    imports: usize,
    from: usize,
    concat: usize,
    includes: usize,
    to_hex: usize,
    to_latin1: usize,
    to_utf8: usize,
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
    matches!(node, Some(Expr::Lit(Lit::Str(s))) if s.value.to_string_lossy() == text)
}
fn is_from(node: &Expr) -> bool {
    let Expr::Call(call) = node else {
        return false;
    };
    let Some((obj, name)) = member_callee(call) else {
        return false;
    };
    name.sym == "from"
        && matches!(obj, Expr::Ident(i) if i.sym == "Buffer")
        && call.args.len() == 1
        && call.args[0].spread.is_none()
        && call.type_args.is_none()
}
fn is_concat(node: &Expr) -> bool {
    let Expr::Call(call) = node else {
        return false;
    };
    let Some((obj, name)) = member_callee(call) else {
        return false;
    };
    name.sym == "concat"
        && matches!(obj, Expr::Ident(i) if i.sym == "Buffer")
        && call.args.len() == 1
        && call.args[0].spread.is_none()
        && call.type_args.is_none()
        && matches!(&*call.args[0].expr, Expr::Array(array) if array.elems.len() == 2
            && array.elems.iter().all(|e| e.as_ref().is_some_and(|e| e.spread.is_none())))
}
fn is_created(node: &Expr) -> bool {
    is_from(node) || is_concat(node)
}
impl Visit for Shapes {
    fn visit_ident(&mut self, node: &Ident) {
        self.refs += usize::from(node.sym == "Buffer");
    }
    fn visit_import_specifier(&mut self, node: &ImportSpecifier) {
        let local = match node {
            ImportSpecifier::Named(named) => &named.local,
            ImportSpecifier::Default(default) => &default.local,
            ImportSpecifier::Namespace(ns) => &ns.local,
        };
        self.imports += usize::from(local.sym == "Buffer");
        node.visit_children_with(self);
    }
    fn visit_var_declarator(&mut self, node: &VarDeclarator) {
        if let (Pat::Ident(id), Some(init)) = (&node.name, &node.init) {
            if is_from(init) || is_concat(init) {
                self.created_names.insert(id.id.sym.to_string());
            }
        }
        node.visit_children_with(self);
    }
    fn visit_call_expr(&mut self, node: &CallExpr) {
        if let Some((obj, name)) = member_callee(node) {
            if name.sym == "from"
                && matches!(obj, Expr::Ident(i) if i.sym == "Buffer")
                && node.args.len() == 1
                && node.args[0].spread.is_none()
                && node.type_args.is_none()
            {
                self.from += 1;
            }
            if name.sym == "concat"
                && matches!(obj, Expr::Ident(i) if i.sym == "Buffer")
                && node.args.len() == 1
                && node.args[0].spread.is_none()
                && node.type_args.is_none()
                && matches!(&*node.args[0].expr, Expr::Array(array) if array.elems.len() == 2
                    && array.elems.iter().all(|e| e.as_ref().is_some_and(|e| e.spread.is_none())))
            {
                self.concat += 1;
            }
            let bound =
                matches!(obj, Expr::Ident(id) if self.created_names.contains(id.sym.as_ref()));
            if is_created(obj) || bound {
                match name.sym.as_ref() {
                    "includes" => {
                        if node.args.len() == 1
                            && node.args[0].spread.is_none()
                            && node.type_args.is_none()
                            && is_from(&node.args[0].expr)
                        {
                            self.includes += 1;
                        } else {
                            self.unreviewed += 1;
                        }
                    }
                    "toString" => {
                        if node.args.iter().all(|arg| arg.spread.is_none())
                            && node.type_args.is_none()
                        {
                            match node.args.len() {
                                0 => self.to_utf8 += 1,
                                1 if literal_is(
                                    node.args.first().map(|arg| arg.expr.as_ref()),
                                    "hex",
                                ) =>
                                {
                                    self.to_hex += 1
                                }
                                1 if literal_is(
                                    node.args.first().map(|arg| arg.expr.as_ref()),
                                    "latin1",
                                ) =>
                                {
                                    self.to_latin1 += 1
                                }
                                _ => self.unreviewed += 1,
                            }
                        } else {
                            self.unreviewed += 1;
                        }
                    }
                    _ => self.unreviewed += 1,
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
            Syntax::Typescript(TsSyntax::default()),
            EsVersion::latest(),
            StringInput::from(&*file),
            None,
        ));
        let module = parser
            .parse_module()
            .map_err(|e| invalid(format!("grants buffer source syntax: {e:?}")))?;
        if !parser.take_errors().is_empty() {
            return Err(invalid("grants buffer source recoverable syntax error"));
        }
        let mut shapes = Shapes::default();
        module.visit_with(&mut shapes);
        if path == ENTRY {
            let uses = shapes.refs - shapes.imports;
            if uses != shapes.from + shapes.concat
                || shapes.imports > 1
                || shapes.from != 5
                || shapes.concat != 1
                || shapes.includes != 1
                || shapes.to_hex != 2
                || shapes.to_latin1 != 1
                || shapes.to_utf8 != 0
                || shapes.unreviewed != 0
            {
                return Err(invalid(
                    "unreviewed mail-grants Buffer reference/call shape",
                ));
            }
        } else if shapes.refs != 0 {
            return Err(invalid(format!(
                "Buffer reference outside the reviewed entry: {path}"
            )));
        }
        Ok(shapes)
    })
}
fn decode_hex(text: &str) -> io::Result<Vec<u8>> {
    if !text.len().is_multiple_of(2)
        || text.len() / 2 > LIMIT
        || !text.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err(invalid("noncanonical grants buffer hex evidence"));
    }
    let mut out = Vec::with_capacity(text.len() / 2);
    for chunk in text.as_bytes().chunks(2) {
        let hi = (chunk[0] as char).to_digit(16).unwrap_or_default() as u8;
        let lo = (chunk[1] as char).to_digit(16).unwrap_or_default() as u8;
        out.push((hi << 4) | lo);
    }
    if text.bytes().any(|b| b.is_ascii_uppercase()) {
        return Err(invalid("grants buffer hex evidence is not lowercase"));
    }
    Ok(out)
}
fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    needle.is_empty()
        || haystack
            .windows(needle.len())
            .any(|window| window == needle)
}
pub(super) struct Contract {
    bootstrap: String,
}
impl Contract {
    pub(super) fn capture(rig: &Rig, snapshot: &Snapshot, key: &str) -> io::Result<Option<Self>> {
        if !super::registry::grants_buffer(rig) || rig.terminal {
            return Ok(None);
        }
        approval(snapshot.text(ENTRY)?, PIN)?;
        for path in std::iter::once(ENTRY).chain(rig.modules.iter().map(|(p, _)| *p)) {
            audit_source(snapshot.text(path)?, path)?;
        }
        if key.len() != 64
            || !key
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return Err(invalid("mail-grants Buffer requires private audit key"));
        }
        let bootstrap = include_str!("migration57_grants.js")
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
        json!({"id":"mail-grants-closed-buffer","from":5,"concat":1,"includes":1,"to_hex":2,"to_latin1":1,"storage":"copied","encodings":["utf8","hex","latin1"],"max_input_bytes":LIMIT,"audit":"UTF-8/Uint8Array/ArrayBuffer byte copies, concat operands, every hex/latin1/utf8 toString output and every includes membership result are independently checked by Rust against lowercase hex; existing total audit transport limits also apply"})
    }
    /// Validates every closed Buffer event and returns the remaining audit
    /// events with renumbered sequence numbers for the standard read contract.
    pub(super) fn validate(&self, result: &Value) -> io::Result<Value> {
        let events = result["fileAudits"]
            .as_array()
            .ok_or_else(|| invalid("mail-grants Buffer missing authenticated events"))?;
        let mut created: BTreeMap<u64, String> = BTreeMap::new();
        let mut reads = Vec::new();
        let mut from = 0;
        let mut concat = 0;
        let mut to_hex = 0;
        let mut to_latin1 = 0;
        let mut includes = 0;
        let fresh_id = |event: &Value, created: &BTreeMap<u64, String>| {
            event["id"]
                .as_u64()
                .filter(|id| *id > 0 && *id <= 1_000_000 && !created.contains_key(id))
                .ok_or_else(|| invalid("mail-grants Buffer identity missing or repeated"))
        };
        for (at, event) in events.iter().enumerate() {
            if event["kind"] != "source-file-audit" || event["seq"].as_u64() != Some(at as u64 + 1)
            {
                return Err(invalid("mail-grants Buffer audit ordering/shape drift"));
            }
            match event["op"].as_str() {
                Some("grants-from") => {
                    let id = fresh_id(event, &created)?;
                    let source = event["source"]
                        .as_str()
                        .ok_or_else(|| invalid("unadmitted grants Buffer source"))?;
                    if !matches!(source, "utf8" | "bytes" | "arraybuffer") {
                        return Err(invalid("unadmitted grants Buffer source"));
                    }
                    let bytes = decode_hex(
                        event["output_hex"]
                            .as_str()
                            .ok_or_else(|| invalid("missing grants Buffer hex"))?,
                    )?;
                    if event["bytes"].as_u64() != Some(bytes.len() as u64) {
                        return Err(invalid("grants Buffer from byte count drift"));
                    }
                    if source == "utf8" && String::from_utf8(bytes).is_err() {
                        return Err(invalid("grants Buffer utf8 input is not valid UTF-8"));
                    }
                    created.insert(id, event["output_hex"].as_str().unwrap().to_owned());
                    from += 1;
                }
                Some("grants-concat") => {
                    let id = fresh_id(event, &created)?;
                    let left = event["left_id"]
                        .as_u64()
                        .and_then(|id| created.get(&id))
                        .ok_or_else(|| invalid("grants Buffer concat left operand unknown"))?;
                    let right = event["right_id"]
                        .as_u64()
                        .and_then(|id| created.get(&id))
                        .ok_or_else(|| invalid("grants Buffer concat right operand unknown"))?;
                    let expected = format!("{left}{right}");
                    if event["output_hex"].as_str() != Some(expected.as_str())
                        || event["bytes"].as_u64() != Some((expected.len() / 2) as u64)
                    {
                        return Err(invalid("grants Buffer concat output drift"));
                    }
                    created.insert(id, expected);
                    concat += 1;
                }
                Some("grants-tostring") => {
                    let id = event["id"]
                        .as_u64()
                        .and_then(|id| created.get(&id))
                        .ok_or_else(|| invalid("grants Buffer toString identity unknown"))?;
                    let bytes = decode_hex(id)?;
                    let expected = match event["encoding"].as_str() {
                        Some("hex") => {
                            to_hex += 1;
                            id.clone()
                        }
                        Some("latin1") => {
                            to_latin1 += 1;
                            bytes.iter().map(|b| *b as char).collect::<String>()
                        }
                        Some("utf8") => String::from_utf8_lossy(&bytes).into_owned(),
                        _ => return Err(invalid("unadmitted grants Buffer encoding")),
                    };
                    if event["output"].as_str() != Some(expected.as_str()) {
                        return Err(invalid("grants Buffer toString output drift"));
                    }
                }
                Some("grants-includes") => {
                    let haystack = event["haystack_id"]
                        .as_u64()
                        .and_then(|id| created.get(&id))
                        .ok_or_else(|| invalid("grants Buffer includes haystack unknown"))?;
                    let needle = event["needle_id"]
                        .as_u64()
                        .and_then(|id| created.get(&id))
                        .ok_or_else(|| invalid("grants Buffer includes needle unknown"))?;
                    let haystack_bytes = decode_hex(haystack)?;
                    let needle_bytes = decode_hex(needle)?;
                    if event["haystack_hex"].as_str() != Some(haystack.as_str())
                        || event["needle_hex"].as_str() != Some(needle.as_str())
                        || event["result"].as_bool()
                            != Some(contains(&haystack_bytes, &needle_bytes))
                    {
                        return Err(invalid("grants Buffer includes evidence drift"));
                    }
                    includes += 1;
                }
                _ => {
                    let mut read = event.clone();
                    read["seq"] = json!(reads.len() + 1);
                    reads.push(read);
                }
            }
        }
        if from < 5 || concat < 1 || to_hex < 2 || to_latin1 < 1 || includes < 1 {
            return Err(invalid(
                "mail-grants Buffer capability did not exercise every reviewed call shape",
            ));
        }
        let mut projected = result.clone();
        projected["fileAudits"] = Value::Array(reads);
        Ok(projected)
    }
}
