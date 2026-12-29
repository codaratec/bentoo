// SPDX-License-Identifier: MIT
//! Exact-pin closed SHA-256 and Buffer capability for `scripts/test-roster.ts`.
//! SWC audits the whole module graph for its `createHash('sha256')` and
//! `Buffer.from`/`Buffer.concat`/`subarray`/`toString` shapes; Rust
//! independently recomputes every SHA-256 digest, hex/base64url string, buffer
//! creation, concatenation and slice from the authenticated event stream.
use super::*;
use swc_common::{sync::Lrc, FileName, Globals, SourceMap, GLOBALS};
use swc_ecma_ast::*;
use swc_ecma_parser::{lexer::Lexer, Parser, StringInput, Syntax, TsSyntax};
use swc_ecma_visit::{Visit, VisitWith};

const ENTRY: &str = "scripts/test-roster.ts";
const PIN: &str = "17453f8ba3cb784bd500a07060e9ac65ce9bf6d5eb6fa6f1e9ab46ad5fcf8370";
const LIMIT: usize = 8 * 1024 * 1024;

#[derive(Default)]
struct Shapes {
    allow_chains: bool,
    imports: usize,
    create_hash_refs: usize,
    buffer_refs: usize,
    from_hex: usize,
    from_bytes: usize,
    concat: usize,
    subarray: usize,
    to_hex: usize,
    to_b64u: usize,
    digest_bytes: usize,
    digest_utf8: usize,
    unreviewed: usize,
}
fn literal_is(node: Option<&Expr>, text: &str) -> bool {
    matches!(node, Some(Expr::Lit(Lit::Str(s))) if s.value.to_string_lossy().as_ref() == text)
}
fn literal_num(node: Option<&Expr>, value: usize) -> bool {
    matches!(node, Some(Expr::Lit(Lit::Num(n))) if n.value as usize == value && n.value >= 0.0)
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
fn clean_args(node: &CallExpr) -> bool {
    node.args.iter().all(|arg| arg.spread.is_none()) && node.type_args.is_none()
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
        if node.sym == "Buffer" {
            self.buffer_refs += 1;
        }
    }
    fn visit_call_expr(&mut self, node: &CallExpr) {
        if let Callee::Expr(callee) = &node.callee {
            if let Expr::Ident(id) = &**callee {
                if id.sym == "createHash"
                    && (node.args.len() != 1
                        || !clean_args(node)
                        || !literal_is(Some(&*node.args[0].expr), "sha256"))
                {
                    self.unreviewed += 1;
                }
            } else if let Expr::Member(member) = &**callee {
                if matches!(&*member.obj, Expr::Ident(id) if id.sym == "Buffer") {
                    match &member.prop {
                        MemberProp::Ident(name) if name.sym == "from" => {
                            if !clean_args(node) || !(1..=2).contains(&node.args.len()) {
                                self.unreviewed += 1;
                            } else if node.args.len() == 2
                                && literal_is(Some(&*node.args[1].expr), "hex")
                            {
                                self.from_hex += 1;
                            } else if node.args.len() == 1 {
                                self.from_bytes += 1;
                            } else {
                                self.unreviewed += 1;
                            }
                        }
                        MemberProp::Ident(name) if name.sym == "concat" => {
                            if !clean_args(node)
                                || node.args.len() != 1
                                || !matches!(&*node.args[0].expr, Expr::Array(array)
                                    if array.elems.len() == 2
                                        && array.elems.iter().all(|e| e.as_ref().is_some_and(|e| e.spread.is_none())))
                            {
                                self.unreviewed += 1;
                            } else {
                                self.concat += 1;
                            }
                        }
                        _ => self.unreviewed += 1,
                    }
                } else if let MemberProp::Ident(name) = &member.prop {
                    if self.allow_chains && name.sym == "subarray" {
                        if clean_args(node)
                            && node.args.len() == 2
                            && literal_num(Some(&*node.args[0].expr), 0)
                            && literal_num(Some(&*node.args[1].expr), 32)
                        {
                            self.subarray += 1;
                        } else {
                            self.unreviewed += 1;
                        }
                    } else if self.allow_chains && name.sym == "toString" {
                        if clean_args(node)
                            && node.args.len() == 1
                            && literal_is(Some(&*node.args[0].expr), "hex")
                        {
                            self.to_hex += 1;
                        } else if clean_args(node)
                            && node.args.len() == 1
                            && literal_is(Some(&*node.args[0].expr), "base64url")
                        {
                            self.to_b64u += 1;
                        }
                    } else {
                        match (root_ident(&member.obj), name.sym.as_ref()) {
                            (Some("createHash"), "update") => {
                                if !clean_args(node)
                                    || !(1..=2).contains(&node.args.len())
                                    || (node.args.len() == 2
                                        && !literal_is(Some(&*node.args[1].expr), "utf8"))
                                {
                                    self.unreviewed += 1;
                                }
                            }
                            (Some("createHash"), "digest") => {
                                if clean_args(node) && node.args.is_empty() {
                                    if matches!(&*member.obj, Expr::Call(update)
                                    if matches!(member_callee(update), Some((_, name)) if name.sym == "update")
                                        && update.args.len() == 2)
                                    {
                                        self.digest_utf8 += 1;
                                    } else {
                                        self.digest_bytes += 1;
                                    }
                                } else {
                                    self.unreviewed += 1;
                                }
                            }
                            _ => {}
                        }
                    }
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
            .map_err(|e| invalid(format!("roster crypto source syntax: {e:?}")))?;
        if !parser.take_errors().is_empty() {
            return Err(invalid("roster crypto source recoverable syntax error"));
        }
        let mut shapes = Shapes {
            allow_chains: path == ENTRY,
            ..Default::default()
        };
        module.visit_with(&mut shapes);
        match path {
            ENTRY => {
                if shapes.imports != 1
                    || shapes.create_hash_refs != 3
                    || shapes.buffer_refs != 4
                    || shapes.from_hex != 1
                    || shapes.from_bytes != 2
                    || shapes.concat != 1
                    || shapes.subarray != 1
                    || shapes.to_hex != 2
                    || shapes.to_b64u != 1
                    || shapes.digest_bytes != 1
                    || shapes.digest_utf8 != 1
                    || shapes.unreviewed != 0
                {
                    return Err(invalid(format!(
                        "unreviewed roster crypto/Buffer entry shape: imports={} hash={} buffer={} from_hex={} from_bytes={} concat={} subarray={} to_hex={} to_b64u={} digest_bytes={} digest_utf8={} unreviewed={}",
                        shapes.imports, shapes.create_hash_refs, shapes.buffer_refs,
                        shapes.from_hex, shapes.from_bytes, shapes.concat, shapes.subarray,
                        shapes.to_hex, shapes.to_b64u, shapes.digest_bytes,
                        shapes.digest_utf8, shapes.unreviewed
                    )));
                }
            }
            _ => {
                if shapes.imports != 0
                    || shapes.create_hash_refs != 0
                    || shapes.buffer_refs != 0
                    || shapes.unreviewed != 0
                {
                    return Err(invalid(format!(
                        "crypto reference outside the reviewed roster entry: {path}"
                    )));
                }
            }
        }
        Ok(shapes)
    })
}
fn hex_bytes(hex: &str) -> io::Result<Vec<u8>> {
    if !hex.len().is_multiple_of(2)
        || hex.len() / 2 > LIMIT
        || !hex
            .bytes()
            .all(|b| b.is_ascii_hexdigit() || b.is_ascii_uppercase())
    {
        return Err(invalid("roster evidence is not hex"));
    }
    (0..hex.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&hex[at..at + 2], 16).map_err(invalid))
        .collect()
}
fn canonical_hex_bytes(hex: &str) -> io::Result<Vec<u8>> {
    if hex.bytes().any(|b| b.is_ascii_uppercase()) {
        return Err(invalid("roster hex evidence is not canonical"));
    }
    hex_bytes(hex)
}
fn hex_string(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}
fn base64url(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = (chunk[0] as u32) << 16
            | (chunk.get(1).copied().unwrap_or(0) as u32) << 8
            | chunk.get(2).copied().unwrap_or(0) as u32;
        out.push(ALPHABET[((n >> 18) & 63) as usize] as char);
        out.push(ALPHABET[((n >> 12) & 63) as usize] as char);
        if chunk.len() > 1 {
            out.push(ALPHABET[((n >> 6) & 63) as usize] as char);
        }
        if chunk.len() > 2 {
            out.push(ALPHABET[(n & 63) as usize] as char);
        }
    }
    out
}
fn event_fields(event: &Value, expected: &[&str]) -> io::Result<()> {
    let object = event
        .as_object()
        .ok_or_else(|| invalid("roster event is not a record"))?;
    if object.len() != expected.len() + 2
        || !expected
            .iter()
            .chain([&"kind", &"seq"])
            .all(|key| object.contains_key(*key))
        || event["kind"] != "source-file-audit"
    {
        return Err(invalid("unreviewed roster event shape"));
    }
    Ok(())
}
pub(super) struct Contract {
    bootstrap: String,
}
impl Contract {
    pub(super) fn capture(rig: &Rig, snapshot: &Snapshot, key: &str) -> io::Result<Option<Self>> {
        if !super::registry::roster_crypto(rig) {
            return Ok(None);
        }
        if !rig.terminal {
            return Err(invalid("roster crypto profile entry/terminal drift"));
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
            return Err(invalid("roster SHA-256 requires private audit key"));
        }
        let bootstrap = include_str!("migration64_roster_crypto.js")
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
        json!({"id":"roster-closed-sha256-buffer","create_hash":1,"max_input_bytes":LIMIT,"audit":"every SHA-256 digest, hex/base64url string, buffer creation, concatenation and slice is independently recomputed by Rust against sha2::Sha256"})
    }
    pub(super) fn validate(&self, result: &Value) -> io::Result<Value> {
        let events = result["fileAudits"]
            .as_array()
            .ok_or_else(|| invalid("roster crypto missing authenticated events"))?;
        let mut reads = Vec::new();
        let mut buffers: BTreeMap<u64, Vec<u8>> = BTreeMap::new();
        let mut from_hex = 0;
        let mut from_bytes = 0;
        let mut concat = 0;
        let mut subarray = 0;
        let mut to_hex = 0;
        let mut to_b64u = 0;
        let mut digests = 0;
        for (at, event) in events.iter().enumerate() {
            if event["kind"] != "source-file-audit" || event["seq"].as_u64() != Some(at as u64 + 1)
            {
                return Err(invalid("roster crypto audit ordering/shape drift"));
            }
            match event["op"].as_str() {
                Some("roster-buffer-from") => {
                    event_fields(
                        event,
                        &["op", "source", "input", "bytes", "output_hex", "buffer_id"],
                    )?;
                    let id = event["buffer_id"]
                        .as_u64()
                        .ok_or_else(|| invalid("roster buffer id missing"))?;
                    if buffers.contains_key(&id) {
                        return Err(invalid("roster buffer id reused"));
                    }
                    let input = event["input"]
                        .as_str()
                        .ok_or_else(|| invalid("roster buffer input missing"))?;
                    let expected = match event["source"].as_str() {
                        Some("hex-text") => {
                            from_hex += 1;
                            canonical_hex_bytes(input)?
                        }
                        Some("bytes") => {
                            from_bytes += 1;
                            canonical_hex_bytes(input)?
                        }
                        _ => return Err(invalid("unadmitted roster buffer source")),
                    };
                    let output = hex_bytes(
                        event["output_hex"]
                            .as_str()
                            .ok_or_else(|| invalid("roster buffer output missing"))?,
                    )?;
                    if expected.len() > LIMIT
                        || event["bytes"] != expected.len()
                        || output != expected
                    {
                        return Err(invalid("roster buffer byte evidence drift"));
                    }
                    buffers.insert(id, expected);
                }
                Some("roster-buffer-concat") => {
                    event_fields(event, &["op", "parts", "bytes", "output_hex", "buffer_id"])?;
                    let id = event["buffer_id"]
                        .as_u64()
                        .ok_or_else(|| invalid("roster buffer id missing"))?;
                    if buffers.contains_key(&id) {
                        return Err(invalid("roster buffer id reused"));
                    }
                    let parts = event["parts"]
                        .as_array()
                        .filter(|parts| parts.len() == 2)
                        .ok_or_else(|| invalid("roster concat parts missing"))?;
                    let mut joined = Vec::new();
                    for part in parts {
                        let part_id = part
                            .as_u64()
                            .ok_or_else(|| invalid("roster concat part is not a tracked buffer"))?;
                        let bytes = buffers
                            .get(&part_id)
                            .ok_or_else(|| invalid("roster concat part was not created"))?;
                        joined.extend_from_slice(bytes);
                    }
                    let output = hex_bytes(
                        event["output_hex"]
                            .as_str()
                            .ok_or_else(|| invalid("roster concat output missing"))?,
                    )?;
                    if joined.len() > LIMIT || event["bytes"] != joined.len() || output != joined {
                        return Err(invalid("roster concat byte evidence drift"));
                    }
                    buffers.insert(id, joined);
                    concat += 1;
                }
                Some("roster-buffer-subarray") => {
                    event_fields(
                        event,
                        &[
                            "op",
                            "parent_id",
                            "start",
                            "end",
                            "bytes",
                            "output_hex",
                            "buffer_id",
                        ],
                    )?;
                    let id = event["buffer_id"]
                        .as_u64()
                        .ok_or_else(|| invalid("roster buffer id missing"))?;
                    let parent_id = event["parent_id"]
                        .as_u64()
                        .ok_or_else(|| invalid("roster subarray parent missing"))?;
                    if buffers.contains_key(&id) || event["start"] != 0 || event["end"] != 32 {
                        return Err(invalid("roster subarray is outside the reviewed shape"));
                    }
                    let parent = buffers
                        .get(&parent_id)
                        .ok_or_else(|| invalid("roster subarray parent was not created"))?;
                    if parent.len() < 32 {
                        return Err(invalid("roster subarray parent is too short"));
                    }
                    let expected = &parent[0..32];
                    let output = hex_bytes(
                        event["output_hex"]
                            .as_str()
                            .ok_or_else(|| invalid("roster subarray output missing"))?,
                    )?;
                    if event["bytes"] != 32 || output != expected {
                        return Err(invalid("roster subarray byte evidence drift"));
                    }
                    buffers.insert(id, expected.to_vec());
                    subarray += 1;
                }
                Some("roster-buffer-tostring") => {
                    event_fields(event, &["op", "buffer_id", "encoding", "bytes", "output"])?;
                    let id = event["buffer_id"]
                        .as_u64()
                        .ok_or_else(|| invalid("roster buffer id missing"))?;
                    let bytes = buffers
                        .get(&id)
                        .ok_or_else(|| invalid("roster toString buffer was not created"))?;
                    let expected = match event["encoding"].as_str() {
                        Some("hex") => {
                            to_hex += 1;
                            hex_string(bytes)
                        }
                        Some("base64url") => {
                            to_b64u += 1;
                            base64url(bytes)
                        }
                        _ => return Err(invalid("unadmitted roster toString encoding")),
                    };
                    if event["bytes"] != bytes.len() || event["output"] != expected {
                        return Err(invalid("roster toString evidence drift"));
                    }
                }
                Some("roster-sha256") => {
                    let with_text = event.get("input_text").is_some();
                    let expected_keys: &[&str] = if with_text {
                        &[
                            "op",
                            "bytes",
                            "input_hex",
                            "output_hex",
                            "encoding",
                            "input_text",
                        ]
                    } else {
                        &["op", "bytes", "input_hex", "output_hex", "encoding"]
                    };
                    event_fields(event, expected_keys)?;
                    let input = canonical_hex_bytes(
                        event["input_hex"]
                            .as_str()
                            .ok_or_else(|| invalid("roster hash input missing"))?,
                    )?;
                    let encoding = event["encoding"]
                        .as_str()
                        .ok_or_else(|| invalid("roster hash encoding missing"))?;
                    if with_text {
                        if encoding != "utf8" {
                            return Err(invalid("roster hash input_text without utf8 encoding"));
                        }
                        let text = event["input_text"]
                            .as_str()
                            .ok_or_else(|| invalid("roster hash input_text is not a string"))?;
                        if input != text.as_bytes() {
                            return Err(invalid("roster hash utf8 input drift"));
                        }
                    } else if encoding != "bytes" {
                        return Err(invalid("roster hash bytes encoding without input_text"));
                    }
                    let output = hex_string(&Sha256::digest(&input));
                    if input.len() > LIMIT
                        || event["bytes"] != input.len()
                        || event["output_hex"] != output
                    {
                        return Err(invalid("roster SHA-256 evidence drift"));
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
        if from_hex != 6
            || from_bytes != 9
            || concat != 3
            || subarray != 3
            || to_hex != 6
            || to_b64u != 3
            || digests != 4
        {
            return Err(invalid(
                "roster crypto did not exercise every reviewed call shape",
            ));
        }
        let mut projected = result.clone();
        projected["fileAudits"] = Value::Array(reads);
        Ok(projected)
    }
}
