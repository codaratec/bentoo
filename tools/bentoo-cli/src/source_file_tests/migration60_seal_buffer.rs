// SPDX-License-Identifier: MIT
//! Exact-pin closed lenient base64url Buffer bridge for `form-seal`.
//! SWC audits the complete module graph for its five `Buffer` references and
//! exact call shapes. Rust independently re-decodes every base64url input
//! (including the deliberately noncanonical spare-bit spellings the rig builds),
//! re-encodes canonical base64url and verifies every toString/equals event.
use super::*;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use swc_common::{sync::Lrc, FileName, Globals, SourceMap, GLOBALS};
use swc_ecma_ast::*;
use swc_ecma_parser::{lexer::Lexer, Parser, StringInput, Syntax, TsSyntax};
use swc_ecma_visit::{Visit, VisitWith};

const ENTRY: &str = "scripts/test-form-seal.ts";
const PIN: &str = "60f3a8800aabb90aa879fb4c87f9f5a41746d8ecb4850bf2187d30a833f54b41";
const LIMIT: usize = 1024 * 1024;
const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

#[derive(Default)]
struct Shapes {
    references: usize,
    from_single: usize,
    from_base64url: usize,
    to_base64url: usize,
    equals: usize,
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
fn is_buffer_from(node: &Expr) -> bool {
    let Expr::Call(call) = node else {
        return false;
    };
    let Some((object, name)) = member_callee(call) else {
        return false;
    };
    name.sym == "from"
        && matches!(object, Expr::Ident(id) if id.sym == "Buffer")
        && call.args.iter().all(|arg| arg.spread.is_none())
        && call.type_args.is_none()
}
fn literal_is(node: Option<&Expr>, text: &str) -> bool {
    matches!(node, Some(Expr::Lit(Lit::Str(s))) if s.value.to_string_lossy() == text)
}
impl Visit for Shapes {
    fn visit_ident(&mut self, node: &Ident) {
        self.references += usize::from(node.sym == "Buffer");
    }
    fn visit_call_expr(&mut self, node: &CallExpr) {
        if let Some((object, name)) = member_callee(node) {
            let args_ok =
                node.args.iter().all(|arg| arg.spread.is_none()) && node.type_args.is_none();
            if name.sym == "from"
                && matches!(object, Expr::Ident(id) if id.sym == "Buffer")
                && args_ok
            {
                match node.args.len() {
                    1 => self.from_single += 1,
                    2 if literal_is(node.args.get(1).map(|arg| arg.expr.as_ref()), "base64url") => {
                        self.from_base64url += 1
                    }
                    _ => self.unreviewed += 1,
                }
            }
            if name.sym == "toString" && args_ok && node.args.len() == 1 {
                if let Expr::Call(from) = object {
                    if is_buffer_from(&Expr::Call(from.clone())) {
                        if literal_is(node.args.first().map(|arg| arg.expr.as_ref()), "base64url") {
                            self.to_base64url += 1;
                        } else {
                            self.unreviewed += 1;
                        }
                    }
                }
            }
            if name.sym == "equals" && args_ok && is_buffer_from(object) {
                if node.args.len() == 1 && is_buffer_from(&node.args[0].expr) {
                    self.equals += 1;
                } else {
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
            Syntax::Typescript(TsSyntax::default()),
            EsVersion::latest(),
            StringInput::from(&*file),
            None,
        ));
        let module = parser
            .parse_module()
            .map_err(|e| invalid(format!("form-seal buffer syntax: {e:?}")))?;
        if !parser.take_errors().is_empty() {
            return Err(invalid("form-seal buffer recoverable syntax error"));
        }
        let mut shapes = Shapes::default();
        module.visit_with(&mut shapes);
        if path == ENTRY {
            if shapes.references != 5
                || shapes.references != shapes.from_single + shapes.from_base64url
                || shapes.from_single != 2
                || shapes.from_base64url != 3
                || shapes.to_base64url != 2
                || shapes.equals != 1
                || shapes.unreviewed != 0
            {
                return Err(invalid(format!(
                    "unreviewed form-seal Buffer reference/call shape: refs={} from_bytes={} from_b64u={} to_b64u={} equals={} unreviewed={}",
                    shapes.references,
                    shapes.from_single,
                    shapes.from_base64url,
                    shapes.to_base64url,
                    shapes.equals,
                    shapes.unreviewed
                )));
            }
        } else if shapes.references != 0 || shapes.unreviewed != 0 {
            return Err(invalid(format!(
                "form-seal Buffer reference outside the reviewed entry: {path}"
            )));
        }
        Ok(shapes)
    })
}
fn encode_hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(DIGITS[(byte >> 4) as usize] as char);
        out.push(DIGITS[(byte & 15) as usize] as char);
    }
    out
}
fn decode_hex(text: &str) -> io::Result<Vec<u8>> {
    if !text.len().is_multiple_of(2)
        || text.len() / 2 > LIMIT
        || !text.bytes().all(|b| b.is_ascii_hexdigit())
        || text.bytes().any(|b| b.is_ascii_uppercase())
    {
        return Err(invalid("noncanonical form-seal buffer hex evidence"));
    }
    let mut out = Vec::with_capacity(text.len() / 2);
    for chunk in text.as_bytes().chunks(2) {
        let hi = (chunk[0] as char).to_digit(16).unwrap_or_default() as u8;
        let lo = (chunk[1] as char).to_digit(16).unwrap_or_default() as u8;
        out.push((hi << 4) | lo);
    }
    Ok(out)
}
fn value_index(byte: u8) -> Option<u8> {
    ALPHABET.iter().position(|b| *b == byte).map(|at| at as u8)
}
fn decode_lenient_b64u(text: &str) -> io::Result<Vec<u8>> {
    if text.is_empty() || text.len() > LIMIT || text.len() % 4 == 1 {
        return Err(invalid("form-seal base64url length drift"));
    }
    let mut bits = 0u32;
    let mut acc = 0u32;
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    for byte in text.bytes() {
        let value =
            value_index(byte).ok_or_else(|| invalid("form-seal base64url alphabet drift"))?;
        acc = (acc << 6) | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((acc >> bits) & 255) as u8);
        }
    }
    let canonical = URL_SAFE_NO_PAD.encode(&out);
    if canonical.len() != text.len() {
        return Err(invalid("form-seal base64url canonical length drift"));
    }
    if canonical.as_bytes()[..text.len() - 1] != text.as_bytes()[..text.len() - 1] {
        return Err(invalid("form-seal base64url payload drift"));
    }
    let spare_bits = match text.len() % 4 {
        2 => 4,
        3 => 2,
        _ => 0,
    };
    let keep_mask = !((1u8 << spare_bits) - 1);
    let input_last = value_index(text.as_bytes()[text.len() - 1])
        .ok_or_else(|| invalid("form-seal base64url final alphabet drift"))?;
    let canonical_last = value_index(canonical.as_bytes()[text.len() - 1])
        .ok_or_else(|| invalid("form-seal base64url final canonical drift"))?;
    if input_last & keep_mask != canonical_last {
        return Err(invalid("form-seal base64url spare-bit drift"));
    }
    Ok(out)
}
pub(super) struct Contract {
    bootstrap: String,
}
impl Contract {
    pub(super) fn capture(rig: &Rig, snapshot: &Snapshot, key: &str) -> io::Result<Option<Self>> {
        if !super::registry::seal_buffer(rig) || !rig.terminal {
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
            return Err(invalid("form-seal Buffer requires private audit key"));
        }
        let bootstrap = include_str!("migration60_seal_buffer.js")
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
        json!({"id":"form-seal-lenient-base64url-buffer","refs":5,"from_bytes":2,"from_utf8":1,"from_base64url":3,"to_base64url":2,"equals":1,"max_input_bytes":LIMIT,"audit":"every lenient base64url input is independently re-decoded and its spare trailing bits checked against canonical base64url; every copied byte input, toString output and equals operand/result is re-checked by Rust"})
    }
    /// Validates every closed Buffer event and returns the remaining audit
    /// events with renumbered sequence numbers for the standard read contract.
    pub(super) fn validate(&self, result: &Value) -> io::Result<Value> {
        let events = result["fileAudits"]
            .as_array()
            .ok_or_else(|| invalid("form-seal Buffer missing authenticated events"))?;
        let mut reads = Vec::new();
        let mut from_bytes = 0;
        let mut from_utf8 = 0;
        let mut from_b64u = 0;
        let mut to_b64u = 0;
        let mut equals = 0;
        let mut next_id = 1u64;
        let mut buffers: BTreeMap<u64, Vec<u8>> = BTreeMap::new();
        for (at, event) in events.iter().enumerate() {
            if event["kind"] != "source-file-audit" || event["seq"].as_u64() != Some(at as u64 + 1)
            {
                return Err(invalid("form-seal Buffer audit ordering/shape drift"));
            }
            match event["op"].as_str() {
                Some("formseal-buffer-from") => {
                    let id = event["id"]
                        .as_u64()
                        .ok_or_else(|| invalid("missing form-seal buffer id"))?;
                    if id != next_id {
                        return Err(invalid("form-seal buffer id ordering drift"));
                    }
                    next_id += 1;
                    let bytes = match event["source"].as_str() {
                        Some("bytes") => decode_hex(
                            event["output_hex"]
                                .as_str()
                                .ok_or_else(|| invalid("missing form-seal buffer output"))?,
                        )?,
                        Some("utf8-text") => {
                            let text = event["input"]
                                .as_str()
                                .ok_or_else(|| invalid("missing form-seal utf8 input"))?;
                            let decoded = decode_hex(
                                event["output_hex"]
                                    .as_str()
                                    .ok_or_else(|| invalid("missing form-seal buffer output"))?,
                            )?;
                            if std::str::from_utf8(&decoded).unwrap_or_default() != text {
                                return Err(invalid("form-seal utf8 evidence drift"));
                            }
                            from_utf8 += 1;
                            decoded
                        }
                        Some("base64url-text") => {
                            let text = event["input"]
                                .as_str()
                                .ok_or_else(|| invalid("missing form-seal base64url input"))?;
                            let decoded = decode_lenient_b64u(text)?;
                            from_b64u += 1;
                            decoded
                        }
                        _ => return Err(invalid("form-seal buffer source drift")),
                    };
                    if event["source"] == "bytes" {
                        from_bytes += 1;
                    }
                    if event["bytes"].as_u64() != Some(bytes.len() as u64)
                        || event["output_hex"].as_str() != Some(encode_hex(&bytes).as_str())
                        || buffers.insert(id, bytes).is_some()
                    {
                        return Err(invalid("form-seal buffer evidence drift"));
                    }
                }
                Some("formseal-buffer-tostring") => {
                    let id = event["id"]
                        .as_u64()
                        .ok_or_else(|| invalid("missing form-seal buffer id"))?;
                    let Some(bytes) = buffers.get(&id) else {
                        return Err(invalid("form-seal buffer toString unknown id"));
                    };
                    if event["encoding"].as_str() != Some("base64url")
                        || event["bytes"].as_u64() != Some(bytes.len() as u64)
                        || event["input_hex"].as_str() != Some(encode_hex(bytes).as_str())
                        || event["output"].as_str() != Some(URL_SAFE_NO_PAD.encode(bytes).as_str())
                    {
                        return Err(invalid("form-seal buffer toString evidence drift"));
                    }
                    to_b64u += 1;
                }
                Some("formseal-buffer-equals") => {
                    let id = event["id"]
                        .as_u64()
                        .ok_or_else(|| invalid("missing form-seal equals id"))?;
                    let other_id = event["other_id"]
                        .as_u64()
                        .ok_or_else(|| invalid("missing form-seal equals operand"))?;
                    let (Some(left), Some(right)) = (buffers.get(&id), buffers.get(&other_id))
                    else {
                        return Err(invalid("form-seal equals unknown buffer id"));
                    };
                    let equal = event["equal"]
                        .as_bool()
                        .ok_or_else(|| invalid("missing form-seal equals verdict"))?;
                    if event["left_hex"].as_str() != Some(encode_hex(left).as_str())
                        || event["right_hex"].as_str() != Some(encode_hex(right).as_str())
                        || equal != (left == right)
                    {
                        return Err(invalid("form-seal equals evidence drift"));
                    }
                    equals += 1;
                }
                _ => {
                    let mut read = event.clone();
                    read["seq"] = json!(reads.len() + 1);
                    reads.push(read);
                }
            }
        }
        if from_bytes < 2 || from_utf8 < 1 || from_b64u < 3 || to_b64u < 2 || equals < 1 {
            return Err(invalid(
                "form-seal Buffer capability did not exercise every reviewed shape",
            ));
        }
        let mut projected = result.clone();
        projected["fileAudits"] = Value::Array(reads);
        Ok(projected)
    }
}
