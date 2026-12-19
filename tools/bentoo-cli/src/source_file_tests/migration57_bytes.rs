// SPDX-License-Identifier: MIT
//! Closed byte-compare Buffer profiles: five whole-source-pinned xlsx rigs
//! whose complete original `Buffer` usage is `Buffer.from(bytes)`,
//! `Buffer.from(text,'base64')`, `toString('base64')` and
//! `Buffer.from(a).equals(Buffer.from(b))`.
//! Every runtime input, output and comparison is independently re-checked here.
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
    /// `Buffer.from(value)` byte copies in the entry.
    from_single: usize,
    /// `Buffer.from(value,'base64')` decodes in the entry.
    from_base64: usize,
    /// `toString('base64')` calls on those buffers in the entry.
    to_base64: usize,
    /// `Buffer.from(a).equals(Buffer.from(b))` comparisons in the entry.
    equals: usize,
}
impl Profile {
    fn for_name(name: &str) -> Option<Self> {
        Some(match name {
            "dash-xlsx-style-overlay" => Self {
                name: "dash-xlsx-style-overlay-byte-compare",
                entry_pin: "eb7344fd7dd6449c35e62a04d65da69a4a73c678191dc3c9ab64afe2e455c41c",
                from_single: 4,
                from_base64: 0,
                to_base64: 0,
                equals: 2,
            },
            "dash-xlsx-roundtrip" => Self {
                name: "dash-xlsx-roundtrip-byte-compare",
                entry_pin: "7e2c19fa93cb88154b04b905dce583706556f4363ab33366fce77d303c2d64b9",
                from_single: 13,
                from_base64: 1,
                to_base64: 1,
                equals: 6,
            },
            "dash-xlsx-edits" => Self {
                name: "dash-xlsx-edits-byte-compare",
                entry_pin: "f2527b0f04529f866744da3944fce38030c7c46ff74e2b2dad7efcbf7598a363",
                from_single: 2,
                from_base64: 0,
                to_base64: 0,
                equals: 1,
            },
            "dash-xlsx-drawings" => Self {
                name: "dash-xlsx-drawings-byte-compare",
                entry_pin: "0c26b12e5f36958038ec55b58f7ac8b63c7a240b535e5ed2a8a1dcbd214bd34a",
                from_single: 1,
                from_base64: 0,
                to_base64: 1,
                equals: 0,
            },
            // Migration 58: sixteen `Buffer.from(bytes)` paired into eight
            // byte-for-byte `equals` comparisons of preserved package parts.
            "dash-xlsx-package" => Self {
                name: "dash-xlsx-package-byte-compare",
                entry_pin: "95fff81daffebaf3ce929ddee5a8c74865af372ec30a791fd3910ce099702060",
                from_single: 16,
                from_base64: 0,
                to_base64: 0,
                equals: 8,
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
    to_base64: usize,
    equals: usize,
    /// Every method call on a `Buffer.from` result, reviewed or not.
    methods: usize,
    /// Method calls on a `Buffer.from` result through a computed or private
    /// name, which cannot be read as a reviewed shape.
    opaque: usize,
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
/// A call written without spread arguments or type arguments.
fn plain_call(node: &CallExpr) -> bool {
    node.args.iter().all(|arg| arg.spread.is_none()) && node.type_args.is_none()
}
fn buffer_from(node: &CallExpr) -> bool {
    member_callee(node).is_some_and(|(object, name)| {
        name.sym == "from"
            && matches!(object, Expr::Ident(ident) if ident.sym=="Buffer")
            && plain_call(node)
    })
}
/// The `Buffer.from` call a method is invoked on, behind parentheses and a
/// TypeScript non-null assertion.
fn created_call(node: &Expr) -> Option<&CallExpr> {
    let mut node = node;
    loop {
        match node {
            Expr::Paren(inner) => node = &*inner.expr,
            Expr::TsNonNull(inner) => node = &*inner.expr,
            Expr::Call(call) => return buffer_from(call).then_some(call),
            _ => return None,
        }
    }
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
                && plain_call(node)
            {
                match node.args.len() {
                    1 => self.from_single += 1,
                    2 if literal_is(node.args.get(1).map(|arg| arg.expr.as_ref()), "base64") => {
                        self.from_base64 += 1
                    }
                    _ => {}
                }
            }
            // Every method call on a Buffer.from result must be a reviewed
            // consumer: toString('base64'), or equals against another created
            // buffer. Any other method is counted here and refused below.
            if created_call(object).is_some() {
                self.methods += 1;
                if plain_call(node) {
                    match name.sym.as_ref() {
                        "toString" => {
                            if node.args.len() == 1
                                && literal_is(
                                    node.args.first().map(|arg| arg.expr.as_ref()),
                                    "base64",
                                )
                            {
                                self.to_base64 += 1
                            }
                        }
                        "equals"
                            if node.args.len() == 1
                                && node.args.first().is_some_and(|arg| {
                                    created_call(arg.expr.as_ref()).is_some()
                                }) =>
                        {
                            self.equals += 1
                        }
                        _ => {}
                    }
                }
            }
        }
        if let Callee::Expr(callee) = &node.callee {
            if let Expr::Member(member) = &**callee {
                if !matches!(member.prop, MemberProp::Ident(_))
                    && created_call(&member.obj).is_some()
                {
                    self.opaque += 1;
                }
            }
        }
        node.visit_children_with(self);
    }
}
fn audit_source(source: &str, path: &str, profile: &Profile) -> io::Result<Shapes> {
    // Stylesheets ride the staged graph as data and are not parsed, but a
    // Buffer identifier in one is still outside the reviewed entry.
    if path.ends_with(".css") {
        let word = |c: char| c.is_alphanumeric() || c == '_' || c == '$';
        if source
            .split(|c: char| !word(c))
            .any(|word| word == "Buffer")
        {
            return Err(invalid(format!(
                "Buffer reference outside the reviewed entry: {path}"
            )));
        }
        return Ok(Shapes::default());
    }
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
            .map_err(|e| invalid(format!("byte-compare source syntax: {path}: {e:?}")))?;
        if !parser.take_errors().is_empty() {
            return Err(invalid("byte-compare source recoverable syntax error"));
        }
        let mut shapes = Shapes::default();
        module.visit_with(&mut shapes);
        if path == entry_of(profile) {
            let uses = shapes.references - shapes.imports;
            if uses != shapes.from_single + shapes.from_base64
                || uses == 0
                || shapes.imports > 1
                || shapes.from_single != profile.from_single
                || shapes.from_base64 != profile.from_base64
                || shapes.to_base64 != profile.to_base64
                || shapes.equals != profile.equals
                || shapes.methods != shapes.to_base64 + shapes.equals
                || shapes.opaque != 0
            {
                return Err(invalid("unreviewed Buffer reference/call shape"));
            }
        } else if shapes.references != 0 {
            return Err(invalid(format!(
                "Buffer reference outside the reviewed entry: {path}"
            )));
        }
        Ok(shapes)
    })
}
fn entry_of(profile: &Profile) -> String {
    format!("scripts/test-{}.ts", profile_entry(profile))
}
fn profile_entry(profile: &Profile) -> &'static str {
    match profile.name {
        "dash-xlsx-style-overlay-byte-compare" => "dash-xlsx-style-overlay",
        "dash-xlsx-roundtrip-byte-compare" => "dash-xlsx-roundtrip",
        "dash-xlsx-edits-byte-compare" => "dash-xlsx-edits",
        "dash-xlsx-drawings-byte-compare" => "dash-xlsx-drawings",
        "dash-xlsx-package-byte-compare" => "dash-xlsx-package",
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
        // Each rig ends with `if (failures) process.exitCode = 1`, so none is
        // terminal and the driver's manual completion publishes its counters.
        if rig.pin != profile.entry_pin || rig.terminal {
            return Err(invalid("byte-compare profile entry/terminal drift"));
        }
        approval(snapshot.text(&entry_path(rig))?, profile.entry_pin)?;
        for path in
            std::iter::once(entry_path(rig)).chain(rig.modules.iter().map(|(p, _)| p.to_string()))
        {
            audit_source(snapshot.text(&path)?, &path, &profile)?;
        }
        Ok(Some(Self::new(profile, key)?))
    }
    fn new(profile: Profile, key: &str) -> io::Result<Self> {
        if key.len() != 64
            || !key
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return Err(invalid("byte-compare profile requires private audit key"));
        }
        let bootstrap = include_str!("migration57_bytes.js")
            .replace(
                "__AUDIT_KEY__",
                &serde_json::to_string(key).map_err(invalid)?,
            )
            .replace("__LIMIT__", &LIMIT.to_string())
            .replace(
                "__EQUALS__",
                if profile.equals > 0 { "true" } else { "false" },
            );
        Ok(Self { profile, bootstrap })
    }
    pub(super) fn evidence(&self) -> Value {
        json!({"id":self.profile.name,"from_single":self.profile.from_single,"from_base64":self.profile.from_base64,"to_base64":self.profile.to_base64,"equals":self.profile.equals,"storage":"copied+frozen","encodings":["base64"],"max_input_bytes":LIMIT,"audit":"each distinct byte string crosses the audit channel once; every from, toString and equals event refers to created buffers and byte strings by number, a toString or equals event names the byte string each operand holds at that moment and it must be the one audited at creation; base64 inputs and outputs are recomputed and every equals result is recomputed by Rust from the audited byte strings; the entry's Buffer surface is audited as an AST and every method call on a created buffer must be a reviewed shape; existing total audit transport limits also apply"})
    }
    pub(super) fn validate(&self, result: &Value) -> io::Result<Value> {
        let events = result["fileAudits"]
            .as_array()
            .ok_or_else(|| invalid("byte-compare profile missing authenticated events"))?;
        let mut reads = Vec::new();
        // A created buffer is frozen, so the byte string audited at its
        // creation is the one every later event reads; each distinct string
        // arrives once, by number.
        let mut contents: BTreeMap<u64, Vec<u8>> = BTreeMap::new();
        let mut created: BTreeMap<u64, u64> = BTreeMap::new();
        let mut from_single = 0;
        let mut from_base64 = 0;
        let mut to_base64 = 0;
        let mut equals = 0;
        for (at, event) in events.iter().enumerate() {
            if event["kind"] != "source-file-audit" || event["seq"].as_u64() != Some(at as u64 + 1)
            {
                return Err(invalid("byte-compare profile audit ordering/shape drift"));
            }
            match event["op"].as_str() {
                Some("buffer-content") => validate_content(event, &mut contents)?,
                Some("buffer-from") => {
                    let id = fresh_id(event, "id", &created)?;
                    match event["source"].as_str() {
                        Some("bytes") => {
                            created.insert(id, validate_from(event, &contents, false)?);
                            from_single += 1;
                        }
                        Some("base64-text") => {
                            created.insert(id, validate_from(event, &contents, true)?);
                            from_base64 += 1;
                        }
                        _ => return Err(invalid("unadmitted buffer source")),
                    }
                }
                Some("buffer-tostring") => {
                    if event["encoding"] != "base64" {
                        return Err(invalid("unadmitted buffer encoding"));
                    }
                    validate_tostring(event, &created, &contents)?;
                    to_base64 += 1;
                }
                Some("buffer-equals") => {
                    // Drawings' profile admits no comparison; its bridge
                    // refuses one before an event could exist.
                    if self.profile.equals == 0 {
                        return Err(invalid("byte-compare profile admits no comparison"));
                    }
                    validate_equals(event, &created, &contents)?;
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
        if from_single + from_base64 < self.profile.from_single + self.profile.from_base64
            || to_base64 < self.profile.to_base64
            || equals < self.profile.equals
        {
            return Err(invalid(
                "byte-compare profile did not exercise every reviewed call shape",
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
const FROM_BYTES: &[&str] = &["op", "id", "source", "content"];
const FROM_BASE64: &[&str] = &["op", "id", "source", "input", "content"];
/// A buffer or byte-string number that no earlier event used.
fn fresh_id<V>(event: &Value, field: &str, used: &BTreeMap<u64, V>) -> io::Result<u64> {
    event[field]
        .as_u64()
        .filter(|id| !used.contains_key(id) && *id > 0 && *id <= 1_000_000)
        .ok_or_else(|| invalid("buffer identity missing or repeated"))
}
fn admitted_length(event: &Value) -> io::Result<usize> {
    Ok(event["bytes"]
        .as_u64()
        .filter(|n| *n <= LIMIT as u64)
        .ok_or_else(|| invalid("buffer length not admitted"))? as usize)
}
fn validate_content(event: &Value, contents: &mut BTreeMap<u64, Vec<u8>>) -> io::Result<()> {
    event_fields(event, &["op", "content", "bytes", "hex"])?;
    if event["op"] != "buffer-content" {
        return Err(invalid("unreviewed buffer-content event"));
    }
    let content = fresh_id(event, "content", contents)?;
    let bytes = admitted_length(event)?;
    let hex = event["hex"]
        .as_str()
        .ok_or_else(|| invalid("buffer byte string missing"))?;
    let decoded = hex_bytes(hex)?;
    if decoded.len() != bytes {
        return Err(invalid("buffer byte string/length mismatch"));
    }
    contents.insert(content, decoded);
    Ok(())
}
/// Returns the byte string the new buffer holds.
fn validate_from(
    event: &Value,
    contents: &BTreeMap<u64, Vec<u8>>,
    base64: bool,
) -> io::Result<u64> {
    event_fields(event, if base64 { FROM_BASE64 } else { FROM_BYTES })?;
    if event["op"] != "buffer-from" {
        return Err(invalid("unreviewed buffer-from event"));
    }
    let content = event["content"]
        .as_u64()
        .ok_or_else(|| invalid("buffer byte string reference missing"))?;
    let bytes = contents
        .get(&content)
        .ok_or_else(|| invalid("buffer event references an unaudited byte string"))?;
    if base64 {
        let input = event["input"]
            .as_str()
            .ok_or_else(|| invalid("buffer base64 input missing"))?;
        let decoded = general_purpose::STANDARD
            .decode(input)
            .map_err(|_| invalid("buffer base64 input is not canonical padded standard base64"))?;
        if decoded != *bytes {
            return Err(invalid(
                "buffer base64 decode differs from independent Rust implementation",
            ));
        }
    }
    Ok(content)
}
/// The byte string the created buffer an event names was created from.
fn created_content(event: &Value, field: &str, created: &BTreeMap<u64, u64>) -> io::Result<u64> {
    event[field]
        .as_u64()
        .and_then(|id| created.get(&id).copied())
        .ok_or_else(|| invalid("buffer event references an uncreated buffer"))
}
fn audited_bytes(content: u64, contents: &BTreeMap<u64, Vec<u8>>) -> io::Result<&[u8]> {
    contents
        .get(&content)
        .map(Vec::as_slice)
        .ok_or_else(|| invalid("buffer event references an unaudited byte string"))
}
fn validate_tostring(
    event: &Value,
    created: &BTreeMap<u64, u64>,
    contents: &BTreeMap<u64, Vec<u8>>,
) -> io::Result<()> {
    event_fields(event, &["op", "id", "encoding", "output", "content"])?;
    if event["op"] != "buffer-tostring" {
        return Err(invalid("unreviewed buffer-tostring event"));
    }
    // The buffer must still hold the byte string audited at its creation.
    let content = created_content(event, "id", created)?;
    if event["content"].as_u64() != Some(content) {
        return Err(invalid("buffer changed between its creation and toString"));
    }
    let raw = audited_bytes(content, contents)?;
    let output = event["output"]
        .as_str()
        .ok_or_else(|| invalid("buffer-tostring output missing"))?;
    if event["encoding"] != "base64" || general_purpose::STANDARD.encode(raw) != output {
        return Err(invalid(
            "buffer base64 output differs from independent Rust implementation",
        ));
    }
    Ok(())
}
fn validate_equals(
    event: &Value,
    created: &BTreeMap<u64, u64>,
    contents: &BTreeMap<u64, Vec<u8>>,
) -> io::Result<()> {
    event_fields(event, &["op", "id", "other", "equal", "left", "right"])?;
    if event["op"] != "buffer-equals" {
        return Err(invalid("unreviewed buffer-equals event"));
    }
    // Both buffers must still hold the byte strings audited at their creation.
    let (left, right) = (
        created_content(event, "id", created)?,
        created_content(event, "other", created)?,
    );
    if event["left"].as_u64() != Some(left) || event["right"].as_u64() != Some(right) {
        return Err(invalid("buffer changed between its creation and equals"));
    }
    let (left, right) = (
        audited_bytes(left, contents)?,
        audited_bytes(right, contents)?,
    );
    if event["equal"].as_bool() != Some(left == right) {
        return Err(invalid(
            "buffer equals result differs from Rust byte comparison",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    fn contract(name: &str) -> Contract {
        Contract::new(Profile::for_name(name).unwrap(), KEY).unwrap()
    }
    fn content(seq: usize, index: u64, hex: &str) -> Value {
        json!({"kind":"source-file-audit","seq":seq,"op":"buffer-content","content":index,"bytes":hex.len()/2,"hex":hex})
    }
    fn from(seq: usize, id: u64, index: u64) -> Value {
        json!({"kind":"source-file-audit","seq":seq,"op":"buffer-from","id":id,"source":"bytes","content":index})
    }
    fn equals(seq: usize, id: u64, other: u64, left: u64, right: u64, equal: bool) -> Value {
        json!({"kind":"source-file-audit","seq":seq,"op":"buffer-equals","id":id,"other":other,"equal":equal,"left":left,"right":right})
    }
    fn result(events: Vec<Value>) -> Value {
        json!({"checks":7,"fileAudits":events})
    }
    fn renumber(events: &mut [Value]) {
        for (at, event) in events.iter_mut().enumerate() {
            event["seq"] = json!(at + 1);
        }
    }
    /// One real read, three byte strings and two comparisons; the second
    /// comparison reuses byte strings without a second content event.
    fn honest() -> Vec<Value> {
        vec![
            json!({"kind":"source-file-audit","seq":1,"op":"read","path":"scripts/fixtures/dash-excel-independent.xlsx","binary":true,"sha256":"ab","bytes":2}),
            content(2, 1, "00ff10"),
            content(3, 2, "00ff"),
            content(4, 3, "00fe"),
            from(5, 1, 1),
            from(6, 2, 1),
            equals(7, 1, 2, 1, 1, true),
            from(8, 3, 2),
            from(9, 4, 3),
            equals(10, 3, 4, 2, 3, false),
        ]
    }
    /// Roundtrip's complete reviewed shapes: thirteen byte copies, six
    /// comparisons, one base64 decode and one base64 encoding.
    fn roundtrip() -> Vec<Value> {
        // "AAH/AA==" decodes to these four bytes.
        let mut events = vec![content(1, 1, "0001ff00"), content(2, 2, "00")];
        let (mut seq, mut id) = (3, 0);
        for _ in 0..6 {
            events.push(from(seq, id + 1, 1));
            events.push(from(seq + 1, id + 2, 2));
            events.push(equals(seq + 2, id + 1, id + 2, 1, 2, false));
            seq += 3;
            id += 2;
        }
        events.push(from(seq, id + 1, 1));
        events.push(json!({"kind":"source-file-audit","seq":seq+1,"op":"buffer-from","id":id+2,"source":"base64-text","input":"AAH/AA==","content":1}));
        events.push(json!({"kind":"source-file-audit","seq":seq+2,"op":"buffer-tostring","id":id+2,"encoding":"base64","output":"AAH/AA==","content":1}));
        events
    }

    #[test]
    fn honest_events_keep_the_read_and_publish_both_comparisons() {
        let out = contract("dash-xlsx-style-overlay")
            .validate(&result(honest()))
            .unwrap();
        assert_eq!(out["checks"], 7);
        assert_eq!(out["fileAudits"].as_array().unwrap().len(), 1);
        assert_eq!(out["fileAudits"][0]["seq"], 1);
        assert_eq!(out["fileAudits"][0]["op"], "read");
    }

    #[test]
    fn a_comparison_rust_disagrees_with_fails_the_run() {
        let overlay = || contract("dash-xlsx-style-overlay");
        // Equal bytes reported unequal.
        let mut events = honest();
        events[6]["equal"] = json!(false);
        assert!(overlay().validate(&result(events)).is_err());
        // Different lengths reported equal.
        let mut events = honest();
        events[9]["equal"] = json!(true);
        assert!(overlay().validate(&result(events)).is_err());
        // A comparison against a buffer the capability never created.
        let mut events = honest();
        events[6]["other"] = json!(9);
        assert!(overlay().validate(&result(events)).is_err());
        // A side that no longer holds the byte string audited at its creation.
        let mut events = honest();
        events[6]["left"] = json!(2);
        assert!(overlay().validate(&result(events)).is_err());
        // A side reporting a byte string no content event carried.
        let mut events = honest();
        events[6]["right"] = json!(9);
        assert!(overlay().validate(&result(events)).is_err());
        // A byte string no content event carried.
        let mut events = honest();
        events[4]["content"] = json!(7);
        assert!(overlay().validate(&result(events)).is_err());
        // A dropped content event.
        let mut events = honest();
        events.remove(2);
        renumber(&mut events);
        assert!(overlay().validate(&result(events)).is_err());
        // A content number or a buffer number used twice.
        let mut events = honest();
        events.push(content(11, 1, "00ff10"));
        assert!(overlay().validate(&result(events)).is_err());
        let mut events = honest();
        events.push(from(11, 1, 1));
        assert!(overlay().validate(&result(events)).is_err());
        // A length that disagrees with the audited bytes.
        let mut events = honest();
        events[1]["bytes"] = json!(4);
        assert!(overlay().validate(&result(events)).is_err());
        // An extra field on the event.
        let mut events = honest();
        events[6]["note"] = json!("x");
        assert!(overlay().validate(&result(events)).is_err());
    }

    #[test]
    fn every_reviewed_call_shape_must_have_run() {
        // The overlay entry compares twice; one comparison is not enough.
        let mut events = honest();
        events.truncate(8);
        assert!(contract("dash-xlsx-style-overlay")
            .validate(&result(events))
            .is_err());
        // Drawings admits no comparison at all: one is unreviewed.
        assert!(contract("dash-xlsx-drawings")
            .validate(&result(honest()))
            .is_err());
        // Edits compares; a run without one comparison is not enough.
        let mut events = honest();
        events.truncate(4);
        assert!(contract("dash-xlsx-edits")
            .validate(&result(events))
            .is_err());
        // Roundtrip needs all thirteen copies and six comparisons.
        let mut events = roundtrip();
        events.pop();
        events.pop();
        events.pop();
        assert!(contract("dash-xlsx-roundtrip")
            .validate(&result(events))
            .is_err());
    }

    #[test]
    fn base64_events_are_recomputed_not_trusted() {
        let validate =
            |events: Vec<Value>| contract("dash-xlsx-roundtrip").validate(&result(events));
        assert!(validate(roundtrip()).is_ok());
        // An input that does not decode to the audited byte string.
        let mut events = roundtrip();
        events[21]["input"] = json!("AAH/AQ==");
        assert!(validate(events).is_err());
        // An input outside the canonical padded alphabet.
        let mut events = roundtrip();
        events[21]["input"] = json!("AAH_AA==");
        assert!(validate(events).is_err());
        // An output Rust encodes differently.
        let mut events = roundtrip();
        events[22]["output"] = json!("AAH/AQ==");
        assert!(validate(events).is_err());
        // A UTF-8 toString is outside this profile.
        let mut events = roundtrip();
        events[22]["encoding"] = json!("utf8");
        assert!(validate(events).is_err());
        // A buffer that no longer holds the byte string audited at its creation.
        let mut events = roundtrip();
        events[22]["content"] = json!(2);
        assert!(validate(events).is_err());
    }

    #[test]
    fn the_source_audit_admits_exactly_the_reviewed_shapes() {
        let overlay = Profile::for_name("dash-xlsx-style-overlay").unwrap();
        let entry = "scripts/test-dash-xlsx-style-overlay.ts";
        let honest =
            "Buffer.from(a).equals(Buffer.from(b));\nBuffer.from(c).equals(Buffer.from(d));\n";
        let shapes = audit_source(honest, entry, &overlay).unwrap();
        assert_eq!((shapes.from_single, shapes.equals), (4, 2));
        // Any other Buffer method, or a bare reference.
        for other in [
            "Buffer.from(a).equals(Buffer.from(b));\nBuffer.from(c).equals(Buffer.from(d));\nBuffer.isBuffer(a);\n",
            "Buffer.from(a).equals(Buffer.from(b));\nBuffer.from(c).equals(Buffer.from(d));\nconst B = Buffer;\n",
            "Buffer.from(a).equals(Buffer.from(b));\nBuffer.from(c).equals(Buffer.from(d));\nBuffer.from(e, 'hex');\n",
            // A comparison against something the capability did not create.
            "Buffer.from(a).equals(Buffer.from(b));\nBuffer.from(c).equals(other);\n",
            // Any other method on a created buffer, a plain toString included.
            "Buffer.from(a).equals(Buffer.from(b));\nBuffer.from(c).equals(Buffer.from(d));\nBuffer.from(e).subarray(1);\n",
            "Buffer.from(a).equals(Buffer.from(b));\nBuffer.from(c).equals(Buffer.from(d));\n(Buffer.from(e)).toString();\n",
            // A computed member call cannot be read as a reviewed shape.
            "Buffer.from(a).equals(Buffer.from(b));\nBuffer.from(c).equals(Buffer.from(d));\nBuffer.from(e)['equals'](Buffer.from(f));\n",
            // A spread or type-argument call is not a reviewed shape.
            "Buffer.from(a).equals(Buffer.from(b));\nBuffer.from(c).equals(Buffer.from(...d));\n",
            // The reviewed count itself.
            "Buffer.from(a).equals(Buffer.from(b));\n",
        ] {
            assert!(audit_source(other, entry, &overlay).is_err(), "{other}");
        }
        // No module of the closure may mention Buffer at all. A stylesheet is
        // not parsed, but the identifier is still refused in one.
        assert!(audit_source(honest, "dash/src/zip.ts", &overlay).is_err());
        assert!(audit_source("a{color:red}", "dash/src/cellprops.css", &overlay).is_ok());
        assert!(audit_source("/* Buffer */", "dash/src/cellprops.css", &overlay).is_err());
        // A rig whose profile admits no comparison, audited at its own entry.
        let drawings = Profile::for_name("dash-xlsx-drawings").unwrap();
        let drawings_entry = "scripts/test-dash-xlsx-drawings.ts";
        assert!(audit_source(
            "Buffer.from(a).toString('base64');\n",
            drawings_entry,
            &drawings
        )
        .is_ok());
        assert!(audit_source(
            "Buffer.from(a).toString('base64');\nBuffer.from(a).equals(Buffer.from(b));\n",
            drawings_entry,
            &drawings
        )
        .is_err());
        assert!(audit_source(
            "Buffer.from(a).toString('utf8');\n",
            drawings_entry,
            &drawings
        )
        .is_err());
        // Parentheses and a TypeScript non-null assertion do not hide a shape.
        assert!(audit_source(
            "(Buffer.from(a))!.toString('base64');\n",
            drawings_entry,
            &drawings
        )
        .is_ok());
        assert!(
            audit_source("(Buffer.from(a))!.toString();\n", drawings_entry, &drawings).is_err()
        );
        // Another rig's entry is only a module of this profile: a Buffer
        // reference in it is outside the reviewed entry.
        assert!(audit_source("Buffer.from(a).toString('base64');\n", entry, &drawings).is_err());
    }

    #[test]
    fn the_bridge_declares_equals_only_for_profiles_that_compare() {
        assert!(contract("dash-xlsx-style-overlay")
            .bootstrap
            .contains("admitsEquals=true"));
        assert!(contract("dash-xlsx-drawings")
            .bootstrap
            .contains("admitsEquals=false"));
        assert!(!contract("dash-xlsx-drawings")
            .bootstrap
            .contains("admitsEquals=true"));
        assert!(Contract::new(
            Profile::for_name("dash-xlsx-style-overlay").unwrap(),
            "short"
        )
        .is_err());
        for (name, profile) in [
            ("dash-xlsx-style-overlay", 4),
            ("dash-xlsx-edits", 2),
            ("dash-xlsx-package", 16),
        ] {
            let shapes = audit_source(
                &std::fs::read_to_string(
                    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                        .join("../../scripts")
                        .join(format!("test-{name}.ts")),
                )
                .unwrap(),
                &format!("scripts/test-{name}.ts"),
                &Profile::for_name(name).unwrap(),
            )
            .unwrap();
            assert_eq!(shapes.from_single, profile);
        }
    }

    #[test]
    fn the_package_rig_audits_sixteen_copies_into_eight_comparisons() {
        let profile = Profile::for_name("dash-xlsx-package").unwrap();
        assert_eq!(
            (
                profile.from_single,
                profile.from_base64,
                profile.to_base64,
                profile.equals
            ),
            (16, 0, 0, 8)
        );
        assert_eq!(entry_of(&profile), "scripts/test-dash-xlsx-package.ts");
        let source = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../scripts/test-dash-xlsx-package.ts"),
        )
        .unwrap();
        let shapes = audit_source(&source, &entry_of(&profile), &profile).unwrap();
        assert_eq!((shapes.from_single, shapes.equals), (16, 8));
        assert!(contract("dash-xlsx-package")
            .bootstrap
            .contains("admitsEquals=true"));
        // The rig's own `ok(value, label)` helper, which calls the default
        // assertion import, wraps every comparison; the wrapper hides nothing.
        const WRAPPED: &str = "ok(Buffer.from(a).equals(Buffer.from(b)), 'label');\n";
        let entry = entry_of(&profile);
        let seven = WRAPPED.repeat(7);
        assert!(audit_source(&WRAPPED.repeat(8), &entry, &profile).is_ok());
        // One comparison fewer, or more, is outside the reviewed count.
        assert!(audit_source(&seven, &entry, &profile).is_err());
        assert!(audit_source(&WRAPPED.repeat(9), &entry, &profile).is_err());
        // A comparison against a byte string the capability did not create.
        assert!(audit_source(
            &format!("{seven}ok(Buffer.from(a).equals(other), 'label');\n"),
            &entry,
            &profile
        )
        .is_err());
        // Any other Buffer method beside the sixteen copies.
        assert!(audit_source(
            &format!("{}ok(Buffer.isBuffer(a), 'label');\n", WRAPPED.repeat(8)),
            &entry,
            &profile
        )
        .is_err());
        // Another rig's entry is only a module of this profile.
        assert!(audit_source(
            &WRAPPED.repeat(8),
            "scripts/test-dash-xlsx-style-overlay.ts",
            &profile
        )
        .is_err());
    }
}
