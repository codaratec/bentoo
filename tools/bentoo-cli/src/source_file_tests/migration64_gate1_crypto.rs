// SPDX-License-Identifier: MIT
//! Exact-pin closed ECDSA P-256 verify and UTF-8/base64 Buffer capability for
//! `scripts/test-gate1.ts`. SWC audits the whole module graph for its exact
//! `createPublicKey({key: JSON.parse(...), format: 'jwk'})` and
//! `verify('sha256', Buffer.from(text,'utf8'), {key, dsaEncoding:'ieee-p1363'},
//! Buffer.from(text,'base64'))` shapes; Rust independently re-decodes every
//! key and buffer and re-verifies every signature with p256::ecdsa.
use super::*;
use p256::ecdsa::{signature::Verifier, Signature, VerifyingKey};
use swc_common::{sync::Lrc, FileName, Globals, SourceMap, GLOBALS};
use swc_ecma_ast::*;
use swc_ecma_parser::{lexer::Lexer, Parser, StringInput, Syntax, TsSyntax};
use swc_ecma_visit::{Visit, VisitWith};

const ENTRY: &str = "scripts/test-gate1.ts";
const MODULE: &str = "kernel/src/gate1.ts";
const PIN: &str = "dbbc8a7f078a5c4811f76547b800ccbce98146cb768e367b03e6ed23ddd043cb";
const MODULE_PIN: &str = "c4433f6787235d0c4b0debe28a81aebc19372e891b5bd09b233c9506b4d35c0c";
const LIMIT: usize = 8 * 1024 * 1024;

#[derive(Default)]
struct Shapes {
    imports: usize,
    import_unreviewed: usize,
    references: usize,
    from_utf8: usize,
    from_base64: usize,
    public_keys: usize,
    verifies: usize,
    unreviewed: usize,
}
fn literal_is(node: Option<&Expr>, text: &str) -> bool {
    matches!(node, Some(Expr::Lit(Lit::Str(s))) if s.value.to_string_lossy().as_ref() == text)
}
fn prop_name(prop: &PropOrSpread) -> Option<String> {
    match prop {
        PropOrSpread::Prop(prop) => match &**prop {
            Prop::Shorthand(id) => Some(id.sym.to_string()),
            Prop::KeyValue(kv) => match &kv.key {
                PropName::Ident(id) => Some(id.sym.to_string()),
                PropName::Str(s) => Some(s.value.to_string_lossy().into_owned()),
                _ => None,
            },
            _ => None,
        },
        _ => None,
    }
}
fn prop_value<'a>(object: &'a ObjectLit, name: &str) -> Option<&'a Expr> {
    object.props.iter().find_map(|prop| match prop {
        PropOrSpread::Prop(p) => match &**p {
            Prop::KeyValue(kv) if prop_name(prop).as_deref() == Some(name) => Some(&*kv.value),
            _ => None,
        },
        _ => None,
    })
}
fn object_with<'a>(expr: &'a Expr, names: &[&str]) -> Option<&'a ObjectLit> {
    let Expr::Object(object) = expr else {
        return None;
    };
    let mut actual = object
        .props
        .iter()
        .map(prop_name)
        .collect::<Option<Vec<_>>>()?;
    actual.sort_unstable();
    let mut expected = names.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    expected.sort_unstable();
    (actual == expected).then_some(object)
}
fn is_buffer_from(node: &Expr, encoding: &str) -> bool {
    let Expr::Call(call) = node else {
        return false;
    };
    let Callee::Expr(callee) = &call.callee else {
        return false;
    };
    let Expr::Member(member) = &**callee else {
        return false;
    };
    if !matches!(&*member.obj, Expr::Ident(id) if id.sym == "Buffer")
        || !matches!(&member.prop, MemberProp::Ident(id) if id.sym == "from")
        || call.args.len() != 2
        || call.args.iter().any(|arg| arg.spread.is_some())
        || call.type_args.is_some()
    {
        return false;
    }
    literal_is(Some(&*call.args[1].expr), encoding)
}
fn is_public_key_call(node: &CallExpr) -> bool {
    if !matches!(&node.callee, Callee::Expr(callee) if matches!(&**callee, Expr::Ident(id) if id.sym == "createPublicKey"))
        || node.args.len() != 1
        || node.args[0].spread.is_some()
        || node.type_args.is_some()
    {
        return false;
    }
    let Some(object) = object_with(&node.args[0].expr, &["key", "format"]) else {
        return false;
    };
    if !literal_is(prop_value(object, "format"), "jwk") {
        return false;
    }
    matches!(prop_value(object, "key"), Some(Expr::Call(_)))
}
fn is_verify_call(node: &CallExpr) -> bool {
    if !matches!(&node.callee, Callee::Expr(callee) if matches!(&**callee, Expr::Ident(id) if id.sym == "verify"))
        || node.args.len() != 4
        || node.args.iter().any(|arg| arg.spread.is_some())
        || node.type_args.is_some()
        || !literal_is(Some(&*node.args[0].expr), "sha256")
        || !is_buffer_from(&node.args[1].expr, "utf8")
        || !is_buffer_from(&node.args[3].expr, "base64")
    {
        return false;
    }
    let Some(options) = object_with(&node.args[2].expr, &["key", "dsaEncoding"]) else {
        return false;
    };
    literal_is(prop_value(options, "dsaEncoding"), "ieee-p1363")
}
impl Visit for Shapes {
    fn visit_ident(&mut self, node: &Ident) {
        self.references += usize::from(node.sym == "Buffer");
    }
    fn visit_import_decl(&mut self, node: &ImportDecl) {
        if node.src.value == "node:crypto" {
            self.imports += 1;
            let names = node
                .specifiers
                .iter()
                .filter_map(|spec| match spec {
                    ImportSpecifier::Named(named) => Some(named.local.sym.as_ref()),
                    _ => None,
                })
                .collect::<Vec<_>>();
            if node.specifiers.len() != 2 || names != ["createPublicKey", "verify"] {
                self.import_unreviewed += 1;
            }
        }
        node.visit_children_with(self);
    }
    fn visit_call_expr(&mut self, node: &CallExpr) {
        if is_public_key_call(node) {
            self.public_keys += 1;
        } else if is_verify_call(node) {
            self.verifies += 1;
        } else if let Callee::Expr(callee) = &node.callee {
            if let Expr::Member(member) = &**callee {
                if matches!(&*member.obj, Expr::Ident(id) if id.sym == "Buffer")
                    && matches!(&member.prop, MemberProp::Ident(id) if id.sym == "from")
                    && node.args.len() == 2
                    && node.args.iter().all(|arg| arg.spread.is_none())
                    && node.type_args.is_none()
                {
                    if literal_is(Some(&*node.args[1].expr), "utf8") {
                        self.from_utf8 += 1;
                    } else if literal_is(Some(&*node.args[1].expr), "base64") {
                        self.from_base64 += 1;
                    } else {
                        self.unreviewed += 1;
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
            .map_err(|e| invalid(format!("gate1 crypto source syntax: {e:?}")))?;
        if !parser.take_errors().is_empty() {
            return Err(invalid("gate1 crypto source recoverable syntax error"));
        }
        let mut shapes = Shapes::default();
        module.visit_with(&mut shapes);
        Ok(shapes)
    })
}
pub(super) struct Contract {
    bootstrap: String,
}
impl Contract {
    pub(super) fn capture(rig: &Rig, snapshot: &Snapshot, key: &str) -> io::Result<Option<Self>> {
        if !super::registry::gate1_crypto(rig) {
            return Ok(None);
        }
        if !rig.terminal {
            return Err(invalid("gate1 crypto profile entry/terminal drift"));
        }
        approval(snapshot.text(ENTRY)?, PIN)?;
        approval(snapshot.text(MODULE)?, MODULE_PIN)?;
        let shapes = audit_source(snapshot.text(ENTRY)?, ENTRY)?;
        if shapes.imports != 1
            || shapes.import_unreviewed != 0
            || shapes.references != 6
            || shapes.from_utf8 != 3
            || shapes.from_base64 != 3
            || shapes.public_keys != 2
            || shapes.verifies != 3
            || shapes.unreviewed != 0
        {
            return Err(invalid("unreviewed gate1 crypto/Buffer shape"));
        }
        let module_shapes = audit_source(snapshot.text(MODULE)?, MODULE)?;
        if module_shapes.references != 0 || module_shapes.unreviewed != 0 {
            return Err(invalid("unreviewed gate1 module crypto/Buffer shape"));
        }
        let bootstrap = include_str!("migration64_gate1_crypto.js")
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
        json!({"id":"gate1-crypto-verify","curve":"P-256","hash":"sha256","dsa_encoding":"ieee-p1363","max_input_bytes":LIMIT,"audit":"every JWK point, UTF-8/base64 buffer and ECDSA signature verdict is independently re-decoded and re-verified by Rust"})
    }
    pub(super) fn validate(&self, result: &Value) -> io::Result<Value> {
        let events = result["fileAudits"]
            .as_array()
            .ok_or_else(|| invalid("gate1 crypto missing authenticated events"))?;
        let mut reads = Vec::new();
        let mut keys = BTreeSet::new();
        let mut key_imports = 0;
        let mut utf8 = 0;
        let mut base64 = 0;
        let mut verifies = 0;
        let mut verified_true = 0;
        let mut verified_false = 0;
        for (at, event) in events.iter().enumerate() {
            if event["kind"] != "source-file-audit" || event["seq"].as_u64() != Some(at as u64 + 1)
            {
                return Err(invalid("gate1 crypto audit ordering/shape drift"));
            }
            match event["op"].as_str() {
                Some("gate1-key") => {
                    event_fields(event, &["op", "kty", "crv", "x", "y", "raw_hex"])?;
                    if event["kty"] != "EC" || event["crv"] != "P-256" {
                        return Err(invalid("gate1 key is not EC P-256"));
                    }
                    let x = canonical_b64u32(
                        event["x"]
                            .as_str()
                            .ok_or_else(|| invalid("gate1 key x missing"))?,
                    )?;
                    let y = canonical_b64u32(
                        event["y"]
                            .as_str()
                            .ok_or_else(|| invalid("gate1 key y missing"))?,
                    )?;
                    let mut raw = vec![4u8];
                    raw.extend_from_slice(&x);
                    raw.extend_from_slice(&y);
                    let raw_hex = hex_string(&raw);
                    if event["raw_hex"] != raw_hex || VerifyingKey::from_sec1_bytes(&raw).is_err() {
                        return Err(invalid("gate1 key point is not a valid P-256 public key"));
                    }
                    keys.insert(raw_hex);
                    key_imports += 1;
                }
                Some("gate1-buffer") => {
                    event_fields(event, &["op", "source", "input", "bytes", "output_hex"])?;
                    let bytes = event["bytes"]
                        .as_u64()
                        .filter(|n| *n <= LIMIT as u64)
                        .ok_or_else(|| invalid("gate1 buffer length not admitted"))?
                        as usize;
                    let input = event["input"]
                        .as_str()
                        .ok_or_else(|| invalid("gate1 buffer input missing"))?;
                    let expected = match event["source"].as_str() {
                        Some("utf8-text") => {
                            utf8 += 1;
                            input.as_bytes().to_vec()
                        }
                        Some("base64-text") => {
                            base64 += 1;
                            canonical_b64(input)?
                        }
                        _ => return Err(invalid("unadmitted gate1 buffer source")),
                    };
                    if expected.len() != bytes || event["output_hex"] != hex_string(&expected) {
                        return Err(invalid("gate1 buffer byte evidence drift"));
                    }
                }
                Some("gate1-verify") => {
                    event_fields(
                        event,
                        &[
                            "op",
                            "algorithm",
                            "dsa_encoding",
                            "data_hex",
                            "sig_hex",
                            "raw_hex",
                            "result",
                        ],
                    )?;
                    if event["algorithm"] != "sha256" || event["dsa_encoding"] != "ieee-p1363" {
                        return Err(invalid("unreviewed gate1 verify algorithm"));
                    }
                    let raw_hex = event["raw_hex"]
                        .as_str()
                        .ok_or_else(|| invalid("gate1 verify key missing"))?;
                    if !keys.contains(raw_hex) {
                        return Err(invalid("gate1 verify with an unimported key"));
                    }
                    let raw = hex_bytes(raw_hex)?;
                    let data = hex_bytes(
                        event["data_hex"]
                            .as_str()
                            .ok_or_else(|| invalid("gate1 verify data missing"))?,
                    )?;
                    let sig = hex_bytes(
                        event["sig_hex"]
                            .as_str()
                            .ok_or_else(|| invalid("gate1 verify signature missing"))?,
                    )?;
                    let expected = VerifyingKey::from_sec1_bytes(&raw)
                        .ok()
                        .and_then(|key| {
                            Signature::from_slice(&sig)
                                .ok()
                                .map(|signature| key.verify(&data, &signature).is_ok())
                        })
                        .unwrap_or(false);
                    if event["result"] != expected {
                        return Err(invalid("gate1 signature verdict drift"));
                    }
                    if expected {
                        verified_true += 1;
                    } else {
                        verified_false += 1;
                    }
                    verifies += 1;
                }
                _ => {
                    let mut read = event.clone();
                    read["seq"] = json!(reads.len() + 1);
                    reads.push(read);
                }
            }
        }
        if keys.len() != 2
            || key_imports != 3
            || utf8 != 4
            || base64 != 4
            || verifies != 4
            || verified_true != 3
            || verified_false != 1
        {
            return Err(invalid(
                "gate1 crypto did not exercise every reviewed call shape",
            ));
        }
        let mut projected = result.clone();
        projected["fileAudits"] = Value::Array(reads);
        Ok(projected)
    }
}
fn event_fields(event: &Value, expected: &[&str]) -> io::Result<()> {
    let object = event
        .as_object()
        .ok_or_else(|| invalid("gate1 event is not a record"))?;
    if object.len() != expected.len() + 2
        || !expected
            .iter()
            .chain([&"kind", &"seq"])
            .all(|key| object.contains_key(*key))
        || event["kind"] != "source-file-audit"
    {
        return Err(invalid("unreviewed gate1 event shape"));
    }
    Ok(())
}
fn hex_bytes(hex: &str) -> io::Result<Vec<u8>> {
    if !hex.len().is_multiple_of(2) || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(invalid("gate1 evidence is not hex"));
    }
    (0..hex.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&hex[at..at + 2], 16).map_err(invalid))
        .collect()
}
fn hex_string(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}
fn canonical_b64u32(text: &str) -> io::Result<Vec<u8>> {
    if text.len() != 43
        || !text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err(invalid("gate1 JWK coordinate is not canonical base64url"));
    }
    let mut accumulator = 0u32;
    let mut bits = 0;
    let mut out = Vec::with_capacity(32);
    for byte in text.bytes() {
        let value = match byte {
            b'A'..=b'Z' => (byte - b'A') as u32,
            b'a'..=b'z' => (byte - b'a') as u32 + 26,
            b'0'..=b'9' => (byte - b'0') as u32 + 52,
            b'-' => 62,
            b'_' => 63,
            _ => return Err(invalid("gate1 JWK coordinate alphabet")),
        };
        accumulator = (accumulator << 6) | value;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((accumulator >> bits) as u8);
        }
    }
    if out.len() != 32 || (accumulator & ((1 << bits) - 1)) != 0 {
        return Err(invalid("gate1 JWK coordinate trailing bits"));
    }
    Ok(out)
}
fn canonical_b64(text: &str) -> io::Result<Vec<u8>> {
    if text.len() > LIMIT
        || !text.len().is_multiple_of(4)
        || !text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'+' || b == b'/' || b == b'=')
    {
        return Err(invalid("gate1 base64 evidence alphabet"));
    }
    let padding = if text.ends_with("==") {
        2
    } else if text.ends_with('=') {
        1
    } else {
        0
    };
    let body = text.len() - padding;
    let mut out = Vec::with_capacity((text.len() / 4) * 3 - padding);
    let mut accumulator = 0u32;
    let mut bits = 0;
    for byte in text[..body].bytes() {
        let value = match byte {
            b'A'..=b'Z' => (byte - b'A') as u32,
            b'a'..=b'z' => (byte - b'a') as u32 + 26,
            b'0'..=b'9' => (byte - b'0') as u32 + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return Err(invalid("gate1 base64 evidence alphabet")),
        };
        accumulator = (accumulator << 6) | value;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((accumulator >> bits) as u8);
        }
    }
    if bits > 0 && (accumulator & ((1 << bits) - 1)) != 0 {
        return Err(invalid("gate1 base64 canonical trailing bits"));
    }
    Ok(out)
}
