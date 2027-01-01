// SPDX-License-Identifier: MIT
//! Closed base64/hex Buffer profiles: whole-source-pinned rigs whose complete
//! original `Buffer` usage is exactly `Buffer.from(bytes)`,
//! `Buffer.from(text,'base64'|'hex')` with
//! `toString()`/`toString('base64'|'hex')` and optional `.equals()`.
//! Every runtime input/output is independently re-checked here.
use super::*;
use base64::{engine::general_purpose, Engine as _};
use swc_common::{sync::Lrc, FileName, Globals, SourceMap, GLOBALS};
use swc_ecma_ast::*;
use swc_ecma_parser::{lexer::Lexer, Parser, StringInput, Syntax, TsSyntax};
use swc_ecma_visit::{Visit, VisitWith};

const LIMIT: usize = 8 * 1024 * 1024;
#[derive(Clone, Copy)]
struct Profile {
    name: &'static str,
    entry_pin: &'static str,
    terminal: bool,
    /// `Buffer.from(value)` byte copies in the entry.
    from_single: usize,
    /// `Buffer.from(value,'base64')` decodes in the entry.
    from_base64: usize,
    /// `Buffer.from(value,'base64url')` decodes in the entry.
    from_base64url: usize,
    /// `Buffer.from(value,'hex')` decodes in the entry.
    from_hex: usize,
    /// `toString()` (UTF-8 default) calls on those buffers in the entry.
    to_plain: usize,
    /// `toString('base64')` calls on those buffers in the entry.
    to_base64: usize,
    /// `toString('base64url')` calls on those buffers in the entry.
    to_base64url: usize,
    /// `toString('hex')` calls on those buffers in the entry.
    to_hex: usize,
    /// `Buffer.from(x).equals(Buffer.from(y))` byte comparisons in the entry.
    equals: usize,
}
impl Profile {
    fn for_name(name: &str) -> Option<Self> {
        Some(match name {
            // The talk differential rig decodes its embedded WASM exactly once.
            // The draw routing differential rig decodes its embedded WASM
            // exactly once for the raw owned-buffer ABI probes.
            "draw-rust-routing" => Self {
                name: "draw-rust-routing-base64-buffer",
                entry_pin: "a65f98f0dec604d750f454c7d355065ac923447b14d3ccb5e1416dc119d7958f",
                terminal: false,
                from_single: 0,
                from_base64: 1,
                from_base64url: 0,
                from_hex: 0,
                to_plain: 0,
                to_base64: 0,
                to_base64url: 0,
                to_hex: 0,
                equals: 0,
            },
            "talk-rust-text" => Self {
                name: "talk-rust-text-base64-buffer",
                entry_pin: "d5356f9ae4470c74c800b3fb54b6cb027ba0298e16f03e13b4f72cdfad6d4a78",
                terminal: false,
                from_single: 0,
                from_base64: 1,
                from_base64url: 0,
                from_hex: 0,
                to_plain: 0,
                to_base64: 0,
                to_base64url: 0,
                to_hex: 0,
                equals: 0,
            },
            "dash-xlsx-package" => Self {
                name: "dash-xlsx-package-base64-buffer",
                entry_pin: "95fff81daffebaf3ce929ddee5a8c74865af372ec30a791fd3910ce099702060",
                terminal: false,
                from_single: 16,
                from_base64: 0,
                from_base64url: 0,
                from_hex: 0,
                to_plain: 0,
                to_base64: 0,
                to_base64url: 0,
                to_hex: 0,
                equals: 8,
            },
            "dash-xlsx-metadata" => Self {
                name: "dash-xlsx-metadata-base64-buffer",
                entry_pin: "d9555ee05eb92bdff738d8d428fb05e2498f01381ba41a26c529b0563596f73d",
                terminal: false,
                from_single: 2,
                from_base64: 0,
                from_base64url: 0,
                from_hex: 0,
                to_plain: 0,
                to_base64: 0,
                to_base64url: 0,
                to_hex: 0,
                equals: 1,
            },
            "dash-rust-formula" => Self {
                name: "dash-rust-formula-base64-buffer",
                entry_pin: "3bc520a24f8645bb878aaffb7ff9a4ecb39f50aee05c7f7a62036c5d44a20891",
                terminal: false,
                from_single: 0,
                from_base64: 2,
                from_base64url: 0,
                from_hex: 0,
                to_plain: 0,
                to_base64: 0,
                to_base64url: 0,
                to_hex: 0,
                equals: 0,
            },
            "dash-xlsx-roundtrip" => Self {
                name: "dash-xlsx-roundtrip-base64-buffer",
                entry_pin: "7e2c19fa93cb88154b04b905dce583706556f4363ab33366fce77d303c2d64b9",
                terminal: false,
                from_single: 13,
                from_base64: 1,
                from_base64url: 0,
                from_hex: 0,
                to_plain: 0,
                to_base64: 1,
                to_base64url: 0,
                to_hex: 0,
                equals: 6,
            },
            "dash-xlsx-edits" => Self {
                name: "dash-xlsx-edits-base64-buffer",
                entry_pin: "f2527b0f04529f866744da3944fce38030c7c46ff74e2b2dad7efcbf7598a363",
                terminal: false,
                from_single: 2,
                from_base64: 0,
                from_base64url: 0,
                from_hex: 0,
                to_plain: 0,
                to_base64: 0,
                to_base64url: 0,
                to_hex: 0,
                equals: 1,
            },
            "convert/media" => Self {
                name: "convert-media-base64-buffer",
                entry_pin: "9ea9994cda3f89ed9b25d43ca6a02ab4bc90993d3dde94812e1a457895fc4f37",
                terminal: false,
                from_single: 4,
                from_base64: 1,
                from_base64url: 0,
                from_hex: 0,
                to_plain: 2,
                to_base64: 3,
                to_base64url: 0,
                to_hex: 0,
                equals: 0,
            },
            "slides-font-weight" => Self {
                name: "slides-font-weight-base64-buffer",
                entry_pin: "359723b0e049b5ecf41413e3feb6566db3857681081a999ee55a4d8efffed8c7",
                terminal: false,
                from_single: 0,
                from_base64: 1,
                from_base64url: 0,
                from_hex: 0,
                to_plain: 0,
                to_base64: 0,
                to_base64url: 0,
                to_hex: 0,
                equals: 0,
            },
            "sync-session" => Self {
                name: "sync-session-base64-buffer",
                entry_pin: "b81c6e7077c414e9192de43ddde8e63afde7495ea868c17ef67ef2054bc3f0e7",
                terminal: true,
                from_single: 1,
                from_base64: 0,
                from_base64url: 0,
                from_hex: 0,
                to_plain: 0,
                to_base64: 1,
                to_base64url: 0,
                to_hex: 0,
                equals: 0,
            },
            "dash-xlsx-drawings" => Self {
                name: "dash-xlsx-drawings-base64-buffer",
                entry_pin: "0c26b12e5f36958038ec55b58f7ac8b63c7a240b535e5ed2a8a1dcbd214bd34a",
                terminal: false,
                from_single: 1,
                from_base64: 0,
                from_base64url: 0,
                from_hex: 0,
                to_plain: 0,
                to_base64: 1,
                to_base64url: 0,
                to_hex: 0,
                equals: 0,
            },
            "link" => Self {
                name: "link-hex-buffer",
                entry_pin: "4cd65f7237e6f168af923dcc1d71b75a5c674072453d69dc6b48fb82d6854178",
                terminal: true,
                from_single: 1,
                from_base64: 0,
                from_base64url: 0,
                from_hex: 1,
                to_plain: 0,
                to_base64: 0,
                to_base64url: 0,
                to_hex: 1,
                equals: 0,
            },
            "packs" => Self {
                name: "packs-base64-buffer",
                entry_pin: "a7dbc89ec842ccd5b4e5fa2af6e13763196068d699123157d647a311f59abfff",
                terminal: false,
                from_single: 1,
                from_base64: 0,
                from_base64url: 0,
                from_hex: 0,
                to_plain: 0,
                to_base64: 1,
                to_base64url: 0,
                to_hex: 0,
                equals: 0,
            },
            "type-canon" => Self {
                name: "type-canon-base64url-buffer",
                entry_pin: "ff28ee0465e8e81857e056065d388111cc132416a9be01b63edb4eef6cf4c78a",
                terminal: false,
                from_single: 3,
                from_base64: 0,
                from_base64url: 2,
                from_hex: 1,
                to_plain: 0,
                to_base64: 0,
                to_base64url: 1,
                to_hex: 2,
                equals: 0,
            },
            // The entry has no Buffer calls; the only reviewed Buffer surface
            // is an exact-pinned helper module whose three shapes are audited
            // separately and whose every runtime event is re-decoded by Rust.
            // Runtime floor: only `unb` (base64url) is called by this rig;
            // `big` and `be32` are AST-pinned but unreachable call shapes.
            "identityport" => Self {
                name: "identityport-roster-buffer",
                entry_pin: "60eb222770ab04bf322676c2833423727cb28d22d7414a1b0d944c423e527860",
                terminal: false,
                from_single: 0,
                from_base64: 0,
                from_base64url: 1,
                from_hex: 0,
                to_plain: 0,
                to_base64: 0,
                to_base64url: 0,
                to_hex: 0,
                equals: 0,
            },
            _ => return None,
        })
    }
}

#[derive(Default)]
struct Shapes {
    references: usize,
    imports: usize,
    from_single: usize,
    from_base64: usize,
    from_base64url: usize,
    from_hex: usize,
    to_plain: usize,
    to_base64: usize,
    to_base64url: usize,
    to_hex: usize,
    equals: usize,
    equals_unreviewed: usize,
}
fn literal_is(node: Option<&Expr>, text: &str) -> bool {
    matches!(node, Some(expr) if matches!(expr, Expr::Lit(Lit::Str(s)) if s.value.to_string_lossy()==text))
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
        && matches!(object, Expr::Ident(ident) if ident.sym == "Buffer")
        && call.args.iter().all(|arg| arg.spread.is_none())
        && call.type_args.is_none()
}
impl Visit for Shapes {
    fn visit_ident(&mut self, node: &Ident) {
        self.references += usize::from(node.sym == "Buffer");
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
    fn visit_call_expr(&mut self, node: &CallExpr) {
        if let Some((object, name)) = member_callee(node) {
            if name.sym == "from"
                && matches!(object, Expr::Ident(ident) if ident.sym=="Buffer")
                && node.args.iter().all(|arg| arg.spread.is_none())
                && node.type_args.is_none()
            {
                match node.args.len() {
                    1 => self.from_single += 1,
                    2 if literal_is(node.args.get(1).map(|arg| arg.expr.as_ref()), "base64") => {
                        self.from_base64 += 1
                    }
                    2 if literal_is(node.args.get(1).map(|arg| arg.expr.as_ref()), "base64url") => {
                        self.from_base64url += 1
                    }
                    2 if literal_is(node.args.get(1).map(|arg| arg.expr.as_ref()), "hex") => {
                        self.from_hex += 1
                    }
                    _ => {}
                }
            }
            // An equals on a Buffer.from result: both operands must be
            // Buffer.from results created inside the closed capability.
            if name.sym == "equals" && is_buffer_from(object) {
                if node.args.len() == 1
                    && node.args[0].spread.is_none()
                    && is_buffer_from(&node.args[0].expr)
                {
                    self.equals += 1;
                } else {
                    self.equals_unreviewed += 1;
                }
            }
            // A toString on a Buffer.from result: the only reviewed consumer.
            if name.sym == "toString" {
                if let Expr::Call(from) = object {
                    if let Some((from_object, from_name)) = member_callee(from) {
                        if from_name.sym == "from"
                            && matches!(from_object, Expr::Ident(ident) if ident.sym=="Buffer")
                            && node.args.iter().all(|arg| arg.spread.is_none())
                            && node.type_args.is_none()
                        {
                            match node.args.len() {
                                0 => self.to_plain += 1,
                                1 if literal_is(
                                    node.args.first().map(|arg| arg.expr.as_ref()),
                                    "base64",
                                ) =>
                                {
                                    self.to_base64 += 1
                                }
                                1 if literal_is(
                                    node.args.first().map(|arg| arg.expr.as_ref()),
                                    "base64url",
                                ) =>
                                {
                                    self.to_base64url += 1
                                }
                                1 if literal_is(
                                    node.args.first().map(|arg| arg.expr.as_ref()),
                                    "hex",
                                ) =>
                                {
                                    self.to_hex += 1
                                }
                                _ => {}
                            }
                        }
                    }
                }
            }
        }
        node.visit_children_with(self);
    }
}
/// Exact-pin module-level Buffer admission: no general module capability.
fn reviewed_module_buffer(rig_name: &str, path: &str) -> Option<(&'static str, Shapes)> {
    const ROSTER_BUILD: &str = "e306bec12511e168f2b7ecca3c16f10095e042fe2e917e40462479a10ea6b383";
    (rig_name == "identityport" && path == "scripts/lib/roster-build.ts").then_some({
        (
            ROSTER_BUILD,
            Shapes {
                references: 3,
                imports: 0,
                from_single: 1,
                from_base64: 0,
                from_base64url: 1,
                from_hex: 1,
                to_plain: 0,
                to_base64: 0,
                to_base64url: 0,
                to_hex: 1,
                equals: 0,
                equals_unreviewed: 0,
            },
        )
    })
}
fn audit_source(source: &str, path: &str, profile: &Profile, rig_name: &str) -> io::Result<Shapes> {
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
            .map_err(|e| invalid(format!("buffer source syntax: {e:?}")))?;
        if !parser.take_errors().is_empty() {
            return Err(invalid("buffer source recoverable syntax error"));
        }
        let mut shapes = Shapes::default();
        module.visit_with(&mut shapes);
        if path == entry_of(profile) {
            let uses = shapes.references - shapes.imports;
            let base64url = if profile.name == "identityport-roster-buffer" {
                0
            } else {
                profile.from_base64url
            };
            if uses
                != shapes.from_single + shapes.from_base64 + shapes.from_base64url + shapes.from_hex
                || (profile.name != "identityport-roster-buffer" && uses == 0)
                || shapes.imports > 1
                || shapes.from_single != profile.from_single
                || shapes.from_base64 != profile.from_base64
                || shapes.from_base64url != base64url
                || shapes.from_hex != profile.from_hex
                || shapes.to_plain != profile.to_plain
                || shapes.to_base64 != profile.to_base64
                || shapes.to_base64url != profile.to_base64url
                || shapes.to_hex != profile.to_hex
                || shapes.equals != profile.equals
                || shapes.equals_unreviewed != 0
            {
                return Err(invalid("unreviewed Buffer reference/call shape"));
            }
        } else if let Some((pin, expected)) = reviewed_module_buffer(rig_name, path) {
            approval(source, pin)?;
            if shapes.references != expected.references
                || shapes.imports != expected.imports
                || shapes.from_single != expected.from_single
                || shapes.from_base64 != expected.from_base64
                || shapes.from_base64url != expected.from_base64url
                || shapes.from_hex != expected.from_hex
                || shapes.to_plain != expected.to_plain
                || shapes.to_base64 != expected.to_base64
                || shapes.to_base64url != expected.to_base64url
                || shapes.to_hex != expected.to_hex
                || shapes.equals != expected.equals
                || shapes.equals_unreviewed != expected.equals_unreviewed
            {
                return Err(invalid("unreviewed module Buffer reference/call shape"));
            }
        } else if shapes.references != 0 {
            return Err(invalid(format!(
                "Buffer reference outside the reviewed entry: {path}"
            )));
        }
        Ok(shapes)
    })
}
fn entry_of(profile: &Profile) -> &'static str {
    match profile.name {
        "convert-media-base64-buffer" => "scripts/test-convert/media.ts",
        "slides-font-weight-base64-buffer" => "scripts/test-slides-font-weight.ts",
        "sync-session-base64-buffer" => "scripts/test-sync-session.ts",
        "dash-xlsx-drawings-base64-buffer" => "scripts/test-dash-xlsx-drawings.ts",
        "dash-xlsx-package-base64-buffer" => "scripts/test-dash-xlsx-package.ts",
        "dash-xlsx-metadata-base64-buffer" => "scripts/test-dash-xlsx-metadata.ts",
        "dash-xlsx-roundtrip-base64-buffer" => "scripts/test-dash-xlsx-roundtrip.ts",
        "dash-xlsx-edits-base64-buffer" => "scripts/test-dash-xlsx-edits.ts",
        "link-hex-buffer" => "scripts/test-link.ts",
        "packs-base64-buffer" => "scripts/test-packs.ts",
        "type-canon-base64url-buffer" => "scripts/test-type-canon.ts",
        "dash-rust-formula-base64-buffer" => "scripts/test-dash-rust-formula.ts",
        "identityport-roster-buffer" => "scripts/test-identityport.ts",
        "talk-rust-text-base64-buffer" => "scripts/test-talk-rust-text.ts",
        "draw-rust-routing-base64-buffer" => "scripts/test-draw-rust-routing.ts",
        _ => unreachable!(),
    }
}
pub(super) struct Contract {
    profile: Profile,
    pub(super) bootstrap: String,
}
impl Contract {
    pub(super) fn capture(rig: &Rig, snapshot: &Snapshot, key: &str) -> io::Result<Option<Self>> {
        let Some(profile) = Profile::for_name(rig.name) else {
            return Ok(None);
        };
        if rig.pin != profile.entry_pin || rig.terminal != profile.terminal {
            return Err(invalid("buffer profile entry/terminal drift"));
        }
        approval(snapshot.text(&entry_path(rig))?, profile.entry_pin)?;
        for path in std::iter::once(entry_path(rig))
            .chain(rig.modules.iter().map(|(p, _)| p.to_string()))
            .filter(|path| !path.ends_with(".css"))
        {
            audit_source(snapshot.text(&path)?, &path, &profile, rig.name)?;
        }
        Ok(Some(Self::new(profile, key)?))
    }
    fn new(profile: Profile, key: &str) -> io::Result<Self> {
        if key.len() != 64
            || !key
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return Err(invalid("buffer profile requires private audit key"));
        }
        let bootstrap = include_str!("migration43_buffer.js")
            .replace(
                "__AUDIT_KEY__",
                &serde_json::to_string(key).map_err(invalid)?,
            )
            .replace("__LIMIT__", &LIMIT.to_string());
        Ok(Self { profile, bootstrap })
    }
    pub(super) fn evidence(&self) -> Value {
        json!({"id":self.profile.name,"from_single":self.profile.from_single,"from_base64":self.profile.from_base64,"from_base64url":self.profile.from_base64url,"from_hex":self.profile.from_hex,"to_plain":self.profile.to_plain,"to_base64":self.profile.to_base64,"to_base64url":self.profile.to_base64url,"to_hex":self.profile.to_hex,"equals":self.profile.equals,"storage":"copied","encodings":["utf8","base64","base64url","hex"],"max_input_bytes":LIMIT,"audit":"base64/base64url/hex inputs, copied Uint8Array/ArrayBuffer byte inputs, every toString output and every equals operand/result are independently checked by Rust against canonical alphabets and lowercase hex; existing total audit transport limits also apply"})
    }
    pub(super) fn validate(&self, result: &Value) -> io::Result<Value> {
        let events = result["fileAudits"]
            .as_array()
            .ok_or_else(|| invalid("buffer profile missing authenticated events"))?;
        let mut reads = Vec::new();
        let mut created: BTreeMap<u64, String> = BTreeMap::new();
        let mut from_single = 0;
        let mut from_base64 = 0;
        let mut from_base64url = 0;
        let mut from_hex = 0;
        let mut to_plain = 0;
        let mut to_base64 = 0;
        let mut to_base64url = 0;
        let mut to_hex = 0;
        let mut equals = 0;
        for (at, event) in events.iter().enumerate() {
            if event["kind"] != "source-file-audit" || event["seq"].as_u64() != Some(at as u64 + 1)
            {
                return Err(invalid("buffer profile audit ordering/shape drift"));
            }
            match event["op"].as_str() {
                Some("buffer-from") => {
                    let id = event["id"]
                        .as_u64()
                        .filter(|id| !created.contains_key(id) && *id > 0 && *id <= 1_000_000)
                        .ok_or_else(|| invalid("buffer identity missing or repeated"))?;
                    let bytes = validate_from(event, id)?;
                    created.insert(id, bytes);
                    match event["source"].as_str() {
                        Some("bytes" | "arraybuffer") => from_single += 1,
                        Some("base64-text") => from_base64 += 1,
                        Some("base64url-text") => from_base64url += 1,
                        Some("hex-text") => from_hex += 1,
                        _ => return Err(invalid("unadmitted buffer source")),
                    }
                }
                Some("buffer-tostring") => {
                    validate_tostring(event, &created)?;
                    match event["encoding"].as_str() {
                        Some("utf8") => to_plain += 1,
                        Some("base64") => to_base64 += 1,
                        Some("base64url") => to_base64url += 1,
                        Some("hex") => to_hex += 1,
                        _ => return Err(invalid("unadmitted buffer encoding")),
                    }
                }
                Some("buffer-equals") => {
                    validate_equals(event, &created)?;
                    equals += 1;
                }
                _ => {
                    let mut read = event.clone();
                    read["seq"] = json!(reads.len() + 1);
                    reads.push(read);
                }
            }
        }
        // Runtime events may repeat a reviewed call site (loops); the floor
        // below only proves the entry executed each reviewed shape at all.
        // `dash-rust-formula`'s second `Buffer.from(WASM_BASE64,'base64')` call
        // sits inside its SWC-audited dead `--browser` branch, so only the
        // active call site can emit an event.
        let from_floor = if self.profile.name == "dash-rust-formula-base64-buffer" {
            1
        } else {
            self.profile.from_single
                + self.profile.from_base64
                + self.profile.from_base64url
                + self.profile.from_hex
        };
        if from_single + from_base64 + from_base64url + from_hex < from_floor
            || to_plain + to_base64 + to_base64url + to_hex
                < self.profile.to_plain
                    + self.profile.to_base64
                    + self.profile.to_base64url
                    + self.profile.to_hex
            || equals < self.profile.equals
        {
            return Err(invalid(
                "buffer profile did not exercise every reviewed call shape",
            ));
        }
        let mut projected = result.clone();
        projected["fileAudits"] = Value::Array(reads);
        Ok(projected)
    }
}

fn hex_bytes(hex: &str) -> io::Result<Vec<u8>> {
    if !hex.len().is_multiple_of(2)
        || !hex
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err(invalid("buffer byte evidence is not lowercase hex"));
    }
    (0..hex.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&hex[at..at + 2], 16).map_err(invalid))
        .collect()
}
fn event_fields(event: &Value, expected: &[&str]) -> io::Result<()> {
    let object = event
        .as_object()
        .ok_or_else(|| invalid("buffer event is not a record"))?;
    if object.len() != expected.len() + 2
        || !expected
            .iter()
            .chain([&"kind", &"seq"])
            .all(|key| object.contains_key(*key))
    {
        return Err(invalid("unreviewed buffer event shape"));
    }
    if event["kind"] != "source-file-audit" {
        return Err(invalid("buffer event is not an authenticated audit"));
    }
    Ok(())
}
fn validate_from(event: &Value, id: u64) -> io::Result<String> {
    event_fields(
        event,
        &["op", "id", "source", "input", "bytes", "output_hex"],
    )?;
    if event["op"] != "buffer-from" || event["id"].as_u64() != Some(id) {
        return Err(invalid("unreviewed buffer-from event"));
    }
    let bytes = event["bytes"]
        .as_u64()
        .filter(|n| *n <= LIMIT as u64)
        .ok_or_else(|| invalid("buffer input length not admitted"))? as usize;
    let hex = event["output_hex"]
        .as_str()
        .ok_or_else(|| invalid("buffer output hex missing"))?;
    let output = hex_bytes(hex)?;
    if output.len() != bytes {
        return Err(invalid("buffer output hex/length mismatch"));
    }
    match event["source"].as_str() {
        Some("bytes" | "arraybuffer") => {
            let input = hex_bytes(
                event["input"]
                    .as_str()
                    .ok_or_else(|| invalid("buffer byte input missing"))?,
            )?;
            if input != output {
                return Err(invalid("buffer byte copy differs from its audited input"));
            }
        }
        Some("base64-text") => {
            let input = event["input"]
                .as_str()
                .ok_or_else(|| invalid("buffer base64 input missing"))?;
            let decoded = general_purpose::STANDARD.decode(input).map_err(|_| {
                invalid("buffer base64 input is not canonical padded standard base64")
            })?;
            if decoded.len() != bytes || decoded != output {
                return Err(invalid(
                    "buffer base64 decode differs from independent Rust implementation",
                ));
            }
        }
        Some("base64url-text") => {
            let input = event["input"]
                .as_str()
                .ok_or_else(|| invalid("buffer base64url input missing"))?;
            let decoded = general_purpose::URL_SAFE_NO_PAD
                .decode(input)
                .map_err(|_| {
                    invalid("buffer base64url input is not canonical unpadded URL-safe base64")
                })?;
            if decoded.len() != bytes || decoded != output {
                return Err(invalid(
                    "buffer base64url decode differs from independent Rust implementation",
                ));
            }
        }
        Some("hex-text") => {
            let input = event["input"]
                .as_str()
                .ok_or_else(|| invalid("buffer hex input missing"))?;
            let decoded = hex_bytes(input)?;
            if decoded.len() != bytes || decoded != output {
                return Err(invalid(
                    "buffer hex decode differs from independent Rust implementation",
                ));
            }
        }
        _ => return Err(invalid("unadmitted buffer source")),
    }
    Ok(hex.to_owned())
}
fn validate_equals(event: &Value, created: &BTreeMap<u64, String>) -> io::Result<()> {
    event_fields(
        event,
        &["op", "id", "other_id", "left_hex", "right_hex", "result"],
    )?;
    if event["op"] != "buffer-equals" {
        return Err(invalid("unreviewed buffer-equals event"));
    }
    let id = event["id"]
        .as_u64()
        .ok_or_else(|| invalid("buffer-equals left identity missing"))?;
    let other_id = event["other_id"]
        .as_u64()
        .ok_or_else(|| invalid("buffer-equals right identity missing"))?;
    let left = created
        .get(&id)
        .ok_or_else(|| invalid("buffer-equals references an uncreated left buffer"))?;
    let right = created
        .get(&other_id)
        .ok_or_else(|| invalid("buffer-equals references an uncreated right buffer"))?;
    if event["left_hex"].as_str() != Some(left.as_str())
        || event["right_hex"].as_str() != Some(right.as_str())
        || event["result"].as_bool() != Some(left == right)
    {
        return Err(invalid(
            "buffer-equals result differs from Rust byte comparison",
        ));
    }
    Ok(())
}
fn validate_tostring(event: &Value, created: &BTreeMap<u64, String>) -> io::Result<()> {
    event_fields(
        event,
        &["op", "id", "encoding", "bytes", "input_hex", "output"],
    )?;
    if event["op"] != "buffer-tostring" {
        return Err(invalid("unreviewed buffer-tostring event"));
    }
    let id = event["id"]
        .as_u64()
        .ok_or_else(|| invalid("buffer-tostring identity missing"))?;
    let expected = created
        .get(&id)
        .ok_or_else(|| invalid("buffer-tostring references an uncreated buffer"))?;
    let input = event["input_hex"]
        .as_str()
        .ok_or_else(|| invalid("buffer-tostring input hex missing"))?;
    if hex_bytes(input)? != hex_bytes(expected)? {
        return Err(invalid(
            "buffer-tostring input differs from the created buffer",
        ));
    }
    let bytes = event["bytes"]
        .as_u64()
        .filter(|n| *n <= LIMIT as u64)
        .ok_or_else(|| invalid("buffer-tostring length not admitted"))? as usize;
    if bytes * 2 != input.len() {
        return Err(invalid("buffer-tostring length/hex mismatch"));
    }
    let raw = hex_bytes(input)?;
    let output = event["output"]
        .as_str()
        .ok_or_else(|| invalid("buffer-tostring output missing"))?;
    match event["encoding"].as_str() {
        Some("utf8") => {
            let text = String::from_utf8(raw)
                .map_err(|_| invalid("buffer utf8 output differs from Rust UTF-8 decoding"))?;
            if text != output {
                return Err(invalid("buffer utf8 output differs from Rust decoding"));
            }
        }
        Some("base64") => {
            if general_purpose::STANDARD.encode(raw) != output {
                return Err(invalid(
                    "buffer base64 output differs from independent Rust implementation",
                ));
            }
        }
        Some("base64url") => {
            if general_purpose::URL_SAFE_NO_PAD.encode(raw) != output {
                return Err(invalid(
                    "buffer base64url output differs from independent Rust implementation",
                ));
            }
        }
        Some("hex") => {
            let expected: String = raw.iter().map(|b| format!("{b:02x}")).collect();
            if expected != output {
                return Err(invalid(
                    "buffer hex output differs from independent Rust implementation",
                ));
            }
        }
        _ => return Err(invalid("unadmitted buffer encoding")),
    }
    Ok(())
}
