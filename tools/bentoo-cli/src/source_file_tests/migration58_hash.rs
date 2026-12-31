// SPDX-License-Identifier: MIT
//! Exact-pin closed SHA-256 capability for `scripts/test-form-box.ts`.
//! SWC audits the whole module graph for its two `createHash('sha256')` call
//! shapes and three browser-WebCrypto uses; Rust independently computes
//! SHA-256 over every digested input and verifies every digest output.
use super::*;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use swc_common::{sync::Lrc, FileName, Globals, SourceMap, GLOBALS};
use swc_ecma_ast::*;
use swc_ecma_parser::{lexer::Lexer, Parser, StringInput, Syntax, TsSyntax};
use swc_ecma_visit::{Visit, VisitWith};

const ENTRY: &str = "scripts/test-form-box.ts";
const MAILBOX: &str = "scripts/lib/mock-mailbox.mjs";
const PIN: &str = "6ed6d540b3d5b55118d57bfc675138f593ef0708b90e40ced4c0e8bce72f18b7";
const LIMIT: usize = 1024 * 1024;
// The apphash fingerprint rig reuses the same closed bridge: one
// createHash('sha256') chain in the shared helper, and the payload module's
// reviewed-but-dead Buffer uses (its inflate/pack functions are never on the
// hashed path).
const APPHASH_ENTRY: &str = "scripts/test-apphash.ts";
const APPHASH_PIN: &str = "91864cdbfdf2e14d55e709b5ec2de2b26a67b5860cdc42d33ae571d99af06d23";
const APPHASH_LIB: &str = "scripts/lib/apphash.mjs";
const APPHASH_PAYLOAD: &str = "scripts/lib/payload.mjs";

#[derive(Default)]
struct Shapes {
    imports: usize,
    create_hash_refs: usize,
    webcrypto_refs: usize,
    digests: usize,
    webcrypto_calls: usize,
    created_names: BTreeSet<String>,
    buffer_refs: usize,
    from_bytes: usize,
    from_b64u: usize,
    to_b64u: usize,
    unreviewed: usize,
    unreviewed_buffer: usize,
    debug: Vec<String>,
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
fn reviewed_digest_chain(node: &CallExpr) -> Result<(), &'static str> {
    let (digest_obj, digest_name) = member_callee(node).ok_or("digest not member")?;
    if digest_name.sym != "digest" {
        return Err("digest name");
    }
    if node.type_args.is_some() || node.args.iter().any(|arg| arg.spread.is_some()) {
        return Err("digest trailing");
    }
    match node.args.len() {
        0 => {}
        1 if literal_is(Some(&*node.args[0].expr), "hex") => {}
        _ => return Err("digest encoding"),
    }
    let Expr::Call(update) = digest_obj else {
        return Err("update not call");
    };
    let (hash_obj, update_name) = member_callee(update).ok_or("update not member")?;
    if update_name.sym != "update"
        || update.args.len() != 1
        || update.args[0].spread.is_some()
        || update.type_args.is_some()
    {
        return Err("update shape");
    }
    let Expr::Call(create) = hash_obj else {
        return Err("create not call");
    };
    if !matches!(&create.callee, Callee::Expr(inner) if matches!(&**inner, Expr::Ident(id) if id.sym == "createHash"))
    {
        return Err("create name");
    }
    if create.args.len() != 1
        || create.args[0].spread.is_some()
        || create.type_args.is_some()
        || !literal_is(Some(&*create.args[0].expr), "sha256")
    {
        return Err("create args");
    }
    Ok(())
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
fn reviewed_webcrypto_call(node: &CallExpr) -> bool {
    let Some((obj, name)) = member_callee(node) else {
        return false;
    };
    match name.sym.as_ref() {
        "getRandomValues" => matches!(obj, Expr::Ident(id) if id.sym == "webcrypto"),
        "importKey" | "verify" => {
            let Expr::Member(subtle) = obj else {
                return false;
            };
            matches!(&subtle.prop, MemberProp::Ident(name) if name.sym == "subtle")
        }
        _ => false,
    }
}
impl Visit for Shapes {
    fn visit_import_decl(&mut self, node: &ImportDecl) {
        if node.src.value == "node:crypto" {
            self.imports += 1;
            let allowed = node.specifiers.iter().all(|spec| match spec {
                ImportSpecifier::Named(named) => {
                    let lossy;
                    let name = match &named.imported {
                        Some(ModuleExportName::Ident(id)) => id.sym.as_ref(),
                        Some(ModuleExportName::Str(s)) => {
                            lossy = s.value.to_string_lossy();
                            lossy.as_ref()
                        }
                        None => named.local.sym.as_ref(),
                    };
                    matches!(name, "createHash" | "webcrypto")
                }
                _ => false,
            });
            if !allowed {
                self.debug
                    .push(format!("import specifiers={:?}", node.specifiers));
                self.unreviewed += 1;
            }
        }
        node.visit_children_with(self);
    }
    fn visit_ident(&mut self, node: &Ident) {
        if node.sym == "createHash" {
            self.create_hash_refs += 1;
        }
        if node.sym == "webcrypto" {
            self.webcrypto_refs += 1;
        }
        if node.sym == "Buffer" {
            self.buffer_refs += 1;
        }
    }
    fn visit_var_declarator(&mut self, node: &VarDeclarator) {
        if let (Pat::Ident(id), Some(init)) = (&node.name, &node.init) {
            if root_ident(init) == Some("Buffer") {
                self.created_names.insert(id.id.sym.to_string());
            }
        }
        node.visit_children_with(self);
    }
    fn visit_call_expr(&mut self, node: &CallExpr) {
        if let Some((obj, name)) = member_callee(node) {
            let created = root_ident(obj) == Some("Buffer")
                || matches!(obj, Expr::Ident(id) if self.created_names.contains(id.sym.as_ref()));
            if created
                && name.sym == "toString"
                && node.args.len() == 1
                && node.args[0].spread.is_none()
                && node.type_args.is_none()
                && literal_is(Some(&*node.args[0].expr), "base64url")
            {
                self.to_b64u += 1;
            }
        }
        if let Callee::Expr(callee) = &node.callee {
            if let Expr::Member(member) = &**callee {
                if matches!(&*member.obj, Expr::Ident(id) if id.sym == "Buffer") {
                    match &member.prop {
                        MemberProp::Ident(name)
                            if name.sym == "from" && node.type_args.is_none() =>
                        {
                            match node.args.len() {
                                1 if node.args[0].spread.is_none() => self.from_bytes += 1,
                                2 if node.args.iter().all(|a| a.spread.is_none())
                                    && literal_is(Some(&*node.args[1].expr), "base64url") =>
                                {
                                    self.from_b64u += 1
                                }
                                _ => self.unreviewed_buffer += 1,
                            }
                        }
                        _ => self.unreviewed_buffer += 1,
                    }
                }
            }
            match root_ident(callee) {
                Some("createHash") => {
                    let reviewed = reviewed_digest_chain(node);
                    self.debug.push(format!(
                        "{}:{} {:?}",
                        node.span.lo.0, node.span.hi.0, reviewed
                    ));
                    if reviewed.is_ok() {
                        self.digests += 1;
                    } else if !is_digest_chain_subcall(node) {
                        self.unreviewed += 1;
                    }
                }
                Some("webcrypto") => {
                    if reviewed_webcrypto_call(node) {
                        self.webcrypto_calls += 1;
                    } else {
                        self.unreviewed += 1;
                    }
                }
                _ => {}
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
            .map_err(|e| invalid(format!("form-box hash source syntax: {e:?}")))?;
        if !parser.take_errors().is_empty() {
            return Err(invalid("form-box hash source recoverable syntax error"));
        }
        let mut shapes = Shapes::default();
        module.visit_with(&mut shapes);
        match path {
            ENTRY => {
                if shapes.imports != 1
                    || shapes.create_hash_refs != 2
                    || shapes.webcrypto_refs != 0
                    || shapes.digests != 1
                    || shapes.buffer_refs != 0
                    || shapes.unreviewed != 0
                    || shapes.unreviewed_buffer != 0
                {
                    return Err(invalid(format!(
                        "unreviewed form-box entry hash shape: imports={} create_hash_refs={} webcrypto_refs={} digests={} unreviewed={} debug={:?}",
                        shapes.imports, shapes.create_hash_refs, shapes.webcrypto_refs, shapes.digests, shapes.unreviewed, shapes.debug
                    )));
                }
            }
            APPHASH_LIB => {
                if shapes.imports != 1
                    || shapes.create_hash_refs != 2
                    || shapes.webcrypto_refs != 0
                    || shapes.digests != 1
                    || shapes.webcrypto_calls != 0
                    || shapes.buffer_refs != 0
                    || shapes.from_bytes != 0
                    || shapes.from_b64u != 0
                    || shapes.to_b64u != 0
                    || shapes.unreviewed != 0
                    || shapes.unreviewed_buffer != 0
                {
                    return Err(invalid(format!(
                        "unreviewed apphash helper hash shape: imports={} create_hash_refs={} webcrypto_refs={} digests={} unreviewed={} debug={:?}",
                        shapes.imports, shapes.create_hash_refs, shapes.webcrypto_refs, shapes.digests, shapes.unreviewed, shapes.debug
                    )));
                }
            }
            APPHASH_PAYLOAD => {
                if shapes.imports != 0
                    || shapes.create_hash_refs != 0
                    || shapes.webcrypto_refs != 0
                    || shapes.digests != 0
                    || shapes.webcrypto_calls != 0
                    || shapes.buffer_refs != 4
                    || shapes.from_bytes != 2
                    || shapes.from_b64u != 0
                    || shapes.to_b64u != 0
                    || shapes.unreviewed != 0
                    || shapes.unreviewed_buffer != 2
                {
                    return Err(invalid(format!(
                        "unreviewed apphash payload shape: imports={} create_hash_refs={} webcrypto_refs={} buffer_refs={} from_bytes={} to_b64u={} unreviewed={} unreviewed_buffer={} debug={:?}",
                        shapes.imports, shapes.create_hash_refs, shapes.webcrypto_refs, shapes.buffer_refs, shapes.from_bytes, shapes.to_b64u, shapes.unreviewed, shapes.unreviewed_buffer, shapes.debug
                    )));
                }
            }
            MAILBOX => {
                if shapes.imports != 1
                    || shapes.create_hash_refs != 2
                    || shapes.webcrypto_refs != 4
                    || shapes.digests != 1
                    || shapes.webcrypto_calls != 3
                    || shapes.buffer_refs != 2
                    || shapes.from_bytes != 1
                    || shapes.from_b64u != 1
                    || shapes.to_b64u != 2
                    || shapes.unreviewed != 0
                    || shapes.unreviewed_buffer != 0
                {
                    return Err(invalid(format!(
                        "unreviewed form-box mock-mailbox crypto shape: imports={} create_hash_refs={} webcrypto_refs={} digests={} webcrypto_calls={} buffer_refs={} from_bytes={} from_b64u={} to_b64u={} unreviewed={} unreviewed_buffer={} debug={:?}",
                        shapes.imports, shapes.create_hash_refs, shapes.webcrypto_refs, shapes.digests, shapes.webcrypto_calls, shapes.buffer_refs, shapes.from_bytes, shapes.from_b64u, shapes.to_b64u, shapes.unreviewed, shapes.unreviewed_buffer, shapes.debug
                    )));
                }
            }
            _ => {
                if shapes.imports != 0
                    || shapes.create_hash_refs != 0
                    || shapes.webcrypto_refs != 0
                    || shapes.buffer_refs != 0
                    || shapes.unreviewed != 0
                    || shapes.unreviewed_buffer != 0
                {
                    return Err(invalid(format!(
                        "crypto reference outside the reviewed form-box files: {path}"
                    )));
                }
            }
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
        return Err(invalid("noncanonical form-box hash hex evidence"));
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
    apphash: bool,
}
impl Contract {
    pub(super) fn capture(rig: &Rig, snapshot: &Snapshot, key: &str) -> io::Result<Option<Self>> {
        let apphash = super::registry::apphash_hash(rig);
        if !super::registry::formbox_hash(rig) && !apphash {
            return Ok(None);
        }
        if super::registry::formbox_hash(rig) && !rig.terminal {
            return Ok(None);
        }
        let (entry, pin) = if apphash {
            (APPHASH_ENTRY, APPHASH_PIN)
        } else {
            (ENTRY, PIN)
        };
        approval(snapshot.text(entry)?, pin)?;
        for path in std::iter::once(entry).chain(rig.modules.iter().map(|(p, _)| *p)) {
            audit_source(snapshot.text(path)?, path)?;
        }
        if key.len() != 64
            || !key
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return Err(invalid("form-box SHA-256 requires private audit key"));
        }
        let bootstrap = include_str!("migration58_hash.js")
            .replace(
                "__AUDIT_KEY__",
                &serde_json::to_string(key).map_err(invalid)?,
            )
            .replace("__LIMIT__", &LIMIT.to_string());
        Ok(Some(Self { bootstrap, apphash }))
    }
    pub(super) fn bootstrap(&self) -> &str {
        &self.bootstrap
    }
    pub(super) fn evidence() -> Value {
        json!({"id":"form-box-closed-sha256","create_hash":1,"digest_shapes":["bytes","hex"],"buffer":["from(bytes)","from(base64url)","toString(base64url)"],"webcrypto":["subtle.importKey","subtle.verify","getRandomValues"],"max_input_bytes":LIMIT,"audit":"every digested input byte sequence, SHA-256 digest output and closed Buffer base64url encoding is independently re-checked by Rust against sha2::Sha256 and strict base64url; browser WebCrypto is native"})
    }
    pub(super) fn apphash_evidence() -> Value {
        json!({"id":"apphash-closed-sha256","create_hash":1,"digest_shapes":["hex"],"buffer":["from(bytes)"],"webcrypto":[],"max_input_bytes":LIMIT,"audit":"every digested input byte sequence and SHA-256 digest output is independently re-checked by Rust against sha2::Sha256; the payload module's inflate/pack Buffer uses are reviewed shapes that the hashed path never calls"})
    }
    /// Validates every closed SHA-256 and Buffer event and returns the remaining
    /// audit events with renumbered sequence numbers for the standard read contract.
    pub(super) fn validate(&self, result: &Value) -> io::Result<Value> {
        let events = result["fileAudits"]
            .as_array()
            .ok_or_else(|| invalid("form-box SHA-256 missing authenticated events"))?;
        let mut reads = Vec::new();
        let mut digests = 0;
        let mut from_bytes = 0;
        let mut from_b64u = 0;
        let mut to_b64u = 0;
        let mut next_id = 1u64;
        let mut buffers: BTreeMap<u64, Vec<u8>> = BTreeMap::new();
        for (at, event) in events.iter().enumerate() {
            if event["kind"] != "source-file-audit" || event["seq"].as_u64() != Some(at as u64 + 1)
            {
                return Err(invalid("form-box SHA-256 audit ordering/shape drift"));
            }
            match event["op"].as_str() {
                Some("formbox-sha256") => {
                    let input = decode_hex(
                        event["input_hex"]
                            .as_str()
                            .ok_or_else(|| invalid("missing form-box hash input"))?,
                    )?;
                    let expected = format!("{:x}", Sha256::digest(&input));
                    if event["bytes"].as_u64() != Some(input.len() as u64)
                        || event["output_hex"].as_str() != Some(expected.as_str())
                        || !matches!(event["encoding"].as_str(), Some("bytes" | "hex"))
                    {
                        return Err(invalid("form-box SHA-256 evidence drift"));
                    }
                    digests += 1;
                }
                Some("formbox-buffer-from") => {
                    let id = event["id"]
                        .as_u64()
                        .ok_or_else(|| invalid("missing form-box buffer id"))?;
                    if id != next_id {
                        return Err(invalid("form-box buffer id ordering drift"));
                    }
                    next_id += 1;
                    let bytes = match event["source"].as_str() {
                        Some("bytes") => decode_hex(
                            event["output_hex"]
                                .as_str()
                                .ok_or_else(|| invalid("missing form-box buffer output"))?,
                        )?,
                        Some("base64url") => {
                            let text = event["input"]
                                .as_str()
                                .ok_or_else(|| invalid("missing form-box base64url input"))?;
                            if text.len() > LIMIT {
                                return Err(invalid("form-box base64url input exceeds limit"));
                            }
                            let decoded = URL_SAFE_NO_PAD
                                .decode(text)
                                .map_err(|_| invalid("form-box base64url decode failed"))?;
                            if URL_SAFE_NO_PAD.encode(&decoded) != text {
                                return Err(invalid("noncanonical form-box base64url input"));
                            }
                            from_b64u += 1;
                            decoded
                        }
                        _ => return Err(invalid("form-box buffer source drift")),
                    };
                    if event["source"] == "bytes" {
                        from_bytes += 1;
                    }
                    if event["bytes"].as_u64() != Some(bytes.len() as u64)
                        || event["output_hex"].as_str() != Some(encode_hex(&bytes).as_str())
                        || buffers.insert(id, bytes).is_some()
                    {
                        return Err(invalid("form-box buffer evidence drift"));
                    }
                }
                Some("formbox-buffer-tostring") => {
                    let id = event["id"]
                        .as_u64()
                        .ok_or_else(|| invalid("missing form-box buffer id"))?;
                    let Some(bytes) = buffers.get(&id) else {
                        return Err(invalid("form-box buffer toString unknown id"));
                    };
                    if event["encoding"].as_str() != Some("base64url")
                        || event["output"].as_str() != Some(URL_SAFE_NO_PAD.encode(bytes).as_str())
                    {
                        return Err(invalid("form-box buffer toString evidence drift"));
                    }
                    to_b64u += 1;
                }
                _ => {
                    let mut read = event.clone();
                    read["seq"] = json!(reads.len() + 1);
                    reads.push(read);
                }
            }
        }
        if self.apphash {
            if digests != 9
                || from_bytes != 0
                || from_b64u != 0
                || to_b64u != 0
                || !buffers.is_empty()
            {
                return Err(invalid(
                    "apphash SHA-256 capability did not exercise its exact reviewed shape",
                ));
            }
        } else if digests < 2
            || from_bytes < 1
            || from_b64u < 1
            || to_b64u < 2
            || buffers.len() != (next_id - 1) as usize
        {
            return Err(invalid(
                "form-box SHA-256 capability did not exercise every reviewed shape",
            ));
        }
        let mut projected = result.clone();
        projected["fileAudits"] = Value::Array(reads);
        Ok(projected)
    }
}
