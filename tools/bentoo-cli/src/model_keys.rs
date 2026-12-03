// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native interface-property generator. The original pinned program supplies
//! the recipe and byte layout; Rust parses TypeScript without a JS runtime.
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    io::Write,
    path::{Path, PathBuf},
};
use swc_common::{sync::Lrc, FileName, Globals, SourceMap, Span, Spanned, GLOBALS};
use swc_ecma_ast::*;
use swc_ecma_parser::{lexer::Lexer, Parser, StringInput, Syntax, TsSyntax};

const AUTHORITY: &str = "scripts/build-modelkeys.mjs";
const PIN: &str = "a4bd3421410cfb18b15dcf69c445a05413eb1a4760ef08d3a47c3a0c7c22f828";
const MODEL: &str = "slides/src/model.ts";
const OUTPUT: &str = "slides/src/modelkeys.generated.ts";
const LIMIT: u64 = 4 * 1024 * 1024;
const MAX_DEPTH: usize = 128;
fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}
fn hash(bytes: impl AsRef<[u8]>) -> String {
    format!("{:x}", Sha256::digest(bytes.as_ref()))
}
fn read(path: &Path) -> io::Result<Option<Vec<u8>>> {
    crate::home_web_serve::read_verified_file(path, LIMIT)
}
fn text(bytes: &[u8]) -> io::Result<&str> {
    std::str::from_utf8(bytes).map_err(invalid)
}

struct Parsed {
    module: Module,
    start: u32,
}
fn parse(source: &str, typescript: bool) -> io::Result<Parsed> {
    if source.len() > LIMIT as usize {
        return Err(invalid("model-keys source exceeds byte budget"));
    }
    GLOBALS.set(&Globals::new(), || {
        let map: Lrc<SourceMap> = Default::default();
        let file = map.new_source_file(
            FileName::Custom("model-keys-input".into()).into(),
            source.to_owned(),
        );
        let syntax = if typescript {
            Syntax::Typescript(TsSyntax::default())
        } else {
            Syntax::Es(Default::default())
        };
        let mut parser = Parser::new_from(Lexer::new(
            syntax,
            EsVersion::latest(),
            StringInput::from(&*file),
            None,
        ));
        let module = parser
            .parse_module()
            .map_err(|e| invalid(format!("model-keys syntax refused: {e:?}")))?;
        if !parser.take_errors().is_empty() {
            return Err(invalid(
                "model-keys source contains recoverable syntax errors",
            ));
        }
        Ok(Parsed {
            module,
            start: file.start_pos.0,
        })
    })
}
fn raw(source: &str, start: u32, span: Span) -> io::Result<&str> {
    let lo = span
        .lo
        .0
        .checked_sub(start)
        .ok_or_else(|| invalid("model-keys invalid source span"))? as usize;
    let hi = span
        .hi
        .0
        .checked_sub(start)
        .ok_or_else(|| invalid("model-keys invalid source span"))? as usize;
    source
        .get(lo..hi)
        .ok_or_else(|| invalid("model-keys source span exceeds input"))
}
fn declaration(item: &ModuleItem) -> Option<&Decl> {
    match item {
        ModuleItem::Stmt(Stmt::Decl(d)) => Some(d),
        ModuleItem::ModuleDecl(ModuleDecl::ExportDecl(d)) => Some(&d.decl),
        _ => None,
    }
}
fn initializer<'a>(module: &'a Module, name: &str) -> io::Result<&'a Expr> {
    let mut found = None;
    for item in &module.body {
        if let Some(Decl::Var(v)) = declaration(item) {
            for d in &v.decls {
                if matches!(&d.name, Pat::Ident(i) if i.id.sym == name) {
                    if found.is_some() {
                        return Err(invalid("model-keys duplicate recipe variable"));
                    }
                    found = d.init.as_deref();
                }
            }
        }
    }
    found.ok_or_else(|| invalid(format!("model-keys recipe lacks {name}")))
}
fn literal(expr: &Expr) -> io::Result<String> {
    match expr {
        Expr::Lit(Lit::Str(s)) => s
            .value
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| invalid("model-keys recipe contains invalid Unicode")),
        _ => Err(invalid("model-keys recipe requires a string literal")),
    }
}
fn property_name(name: &PropName) -> io::Result<String> {
    match name {
        PropName::Ident(i) => Ok(i.sym.to_string()),
        PropName::Str(s) => s
            .value
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| invalid("invalid recipe key")),
        _ => Err(invalid("unsupported model-keys recipe key")),
    }
}
fn properties(expr: &Expr) -> io::Result<Vec<(String, &Expr)>> {
    let Expr::Object(object) = expr else {
        return Err(invalid("model-keys recipe requires an object"));
    };
    object
        .props
        .iter()
        .map(|p| match p {
            PropOrSpread::Prop(p) => match &**p {
                Prop::KeyValue(k) => Ok((property_name(&k.key)?, &*k.value)),
                _ => Err(invalid("model-keys recipe property is not a value")),
            },
            _ => Err(invalid("model-keys recipe spread is unsupported")),
        })
        .collect()
}
fn call<'a>(expr: &'a Expr, name: &str, count: usize) -> io::Result<Vec<&'a Expr>> {
    let Expr::Call(c) = expr else {
        return Err(invalid(format!("model-keys recipe requires {name}()")));
    };
    if !matches!(&c.callee, Callee::Expr(e) if matches!(&**e, Expr::Ident(i) if i.sym == name))
        || c.args.len() != count
        || c.args.iter().any(|a| a.spread.is_some())
    {
        return Err(invalid(format!(
            "model-keys recipe requires exact {name} arguments"
        )));
    }
    Ok(c.args.iter().map(|a| &*a.expr).collect())
}
#[derive(Debug)]
enum Query {
    Keys(String),
    Nested(String, Vec<String>),
    Elements,
}
struct Recipe {
    elements: Vec<(String, String)>,
    queries: Vec<(String, Query)>,
    prefix: String,
    suffix: String,
}
impl Recipe {
    fn parse(source: &str) -> io::Result<Self> {
        if hash(source.replace("\r\n", "\n")) != PIN {
            return Err(invalid("complete original model-keys generator changed; review its recipe before updating its fixed approval"));
        }
        let parsed = parse(source, false)?;
        let elements = properties(initializer(&parsed.module, "ELEMENTS")?)?
            .into_iter()
            .map(|(k, v)| Ok((k, literal(v)?)))
            .collect::<io::Result<Vec<_>>>()?;
        let mut queries = Vec::new();
        for (name, expr) in properties(initializer(&parsed.module, "tables")?)? {
            let query = if name == "element" {
                Query::Elements
            } else {
                let args = call(expr, "uniq", 1)?;
                if let Ok(args) = call(args[0], "keysOf", 1) {
                    Query::Keys(literal(args[0])?)
                } else {
                    let args = call(args[0], "nestedKeys", 2)?;
                    let Expr::Array(array) = args[1] else {
                        return Err(invalid("model-keys nested path requires an array"));
                    };
                    let path = array
                        .elems
                        .iter()
                        .map(|e| match e {
                            Some(e) if e.spread.is_none() => literal(&e.expr),
                            _ => Err(invalid("model-keys nested path hole/spread refused")),
                        })
                        .collect::<io::Result<Vec<_>>>()?;
                    Query::Nested(literal(args[0])?, path)
                }
            };
            queries.push((name, query));
        }
        let Expr::Tpl(template) = initializer(&parsed.module, "body")? else {
            return Err(invalid("model-keys output template missing"));
        };
        if template.exprs.len() != 1 || template.quasis.len() != 2 {
            return Err(invalid("model-keys output template shape changed"));
        }
        let args = call(&template.exprs[0], "lit", 1)?;
        if !matches!(args[0], Expr::Ident(i) if i.sym == "tables") {
            return Err(invalid("model-keys output template expression changed"));
        }
        let cooked = |i: usize| {
            template.quasis[i]
                .cooked
                .as_ref()
                .and_then(|s| s.as_str())
                .map(str::to_owned)
                .ok_or_else(|| invalid("invalid model-keys template text"))
        };
        Ok(Self {
            elements,
            queries,
            prefix: cooked(0)?,
            suffix: cooked(1)?,
        })
    }
}
struct Model<'a> {
    source: &'a str,
    start: u32,
    interfaces: BTreeMap<String, TsInterfaceDecl>,
}
impl<'a> Model<'a> {
    fn parse(source: &'a str) -> io::Result<Self> {
        // SourceMap removes an initial BOM. Keep raw-span extraction on the
        // same borrowed text, including repeated BOM whitespace used by some
        // Windows editors. Receipts still hash the original input bytes.
        let source = source.trim_start_matches('\u{feff}');
        let parsed = parse(source, true)?;
        let mut interfaces = BTreeMap::new();
        for item in &parsed.module.body {
            let interface = match declaration(item) {
                Some(Decl::TsInterface(i)) => Some(&**i),
                _ => match item {
                    ModuleItem::ModuleDecl(ModuleDecl::ExportDefaultDecl(d)) => match &d.decl {
                        DefaultDecl::TsInterfaceDecl(i) => Some(&**i),
                        _ => None,
                    },
                    _ => None,
                },
            };
            // The original Map deliberately keeps the last top-level declaration;
            // namespaces and declaration merging are not part of this generator.
            if let Some(i) = interface {
                interfaces.insert(i.id.sym.to_string(), i.clone());
            }
        }
        if interfaces.len() > 8192 {
            return Err(invalid("model-keys interface budget exceeded"));
        }
        Ok(Self {
            source,
            start: parsed.start,
            interfaces,
        })
    }
    fn raw(&self, span: Span) -> io::Result<&str> {
        raw(self.source, self.start, span)
    }
    fn name(&self, property: &TsPropertySignature) -> io::Result<String> {
        if !property.computed {
            return Ok(self.raw(property.key.span())?.to_string());
        }
        // getText(PropertyName) includes the computed brackets and interior
        // trivia. SWC stores the inner expression, so recover only those exact
        // adjacent tokens, never a bracket found in a comment/string.
        let whole = self.raw(property.span)?;
        let mut at = trivia(whole, 0)?;
        if property.readonly {
            if !whole[at..].starts_with("readonly") {
                return Err(invalid("computed property modifier span mismatch"));
            }
            at = trivia(whole, at + "readonly".len())?;
        }
        if whole.as_bytes().get(at) != Some(&b'[') {
            return Err(invalid("computed property opening bracket missing"));
        }
        let property_lo = property.span.lo.0 - self.start;
        let key_end = property
            .key
            .span()
            .hi
            .0
            .checked_sub(self.start + property_lo)
            .ok_or_else(|| invalid("computed property span mismatch"))?
            as usize;
        let end = trivia(whole, key_end)?;
        if whole.as_bytes().get(end) != Some(&b']') {
            return Err(invalid("computed property closing bracket missing"));
        }
        Ok(whole[at..=end].to_string())
    }
    fn props(&self, members: &[TsTypeElement]) -> io::Result<Vec<String>> {
        if members.len() > 16384 {
            return Err(invalid("model-keys property budget exceeded"));
        }
        members
            .iter()
            .filter_map(|m| match m {
                TsTypeElement::TsPropertySignature(p) => Some(self.name(p)),
                _ => None,
            })
            .collect()
    }
    fn keys(
        &self,
        name: &str,
        seen: &mut BTreeSet<String>,
        depth: usize,
    ) -> io::Result<Vec<String>> {
        if depth > MAX_DEPTH {
            return Err(invalid("model-keys inheritance depth exceeded"));
        }
        if !seen.insert(name.to_owned()) {
            return Ok(vec![]);
        }
        let Some(interface) = self.interfaces.get(name) else {
            return Ok(vec![]);
        };
        let mut result = self.props(&interface.body.body)?;
        for parent in &interface.extends {
            result.extend(self.keys(self.raw(parent.expr.span())?, seen, depth + 1)?);
        }
        Ok(result)
    }
    fn collect(&self, t: &TsType, depth: usize) -> io::Result<Vec<String>> {
        if depth > MAX_DEPTH {
            return Err(invalid("model-keys nested type depth exceeded"));
        }
        match t {
            TsType::TsTypeLit(t) => self.props(&t.members),
            TsType::TsUnionOrIntersectionType(TsUnionOrIntersectionType::TsUnionType(t)) => {
                let mut out = Vec::new();
                for t in &t.types {
                    out.extend(self.collect(t, depth + 1)?);
                }
                Ok(out)
            }
            TsType::TsParenthesizedType(t) => self.collect(&t.type_ann, depth + 1),
            TsType::TsArrayType(t) => self.collect(&t.elem_type, depth + 1),
            TsType::TsTypeRef(t) => {
                let name = self.raw(t.type_name.span())?;
                if matches!(name, "Array" | "Partial") {
                    if let Some(arguments) = &t.type_params {
                        let mut out = Vec::new();
                        for t in &arguments.params {
                            out.extend(self.collect(t, depth + 1)?);
                        }
                        return Ok(out);
                    }
                }
                self.keys(name, &mut BTreeSet::new(), depth + 1)
            }
            _ => Ok(vec![]),
        }
    }
    fn nested(&self, owner: &str, path: &[String]) -> io::Result<Vec<String>> {
        let Some(interface) = self.interfaces.get(owner) else {
            return Ok(vec![]);
        };
        let mut members = &interface.body.body;
        let mut node = None;
        for (at, step) in path.iter().enumerate() {
            let mut selected = None;
            for member in members {
                if let TsTypeElement::TsPropertySignature(p) = member {
                    if self.name(p)? == *step {
                        selected = p.type_ann.as_ref().map(|a| &*a.type_ann);
                        break;
                    }
                }
            }
            let Some(t) = selected else { return Ok(vec![]) };
            node = Some(t);
            if at + 1 < path.len() {
                let TsType::TsTypeLit(t) = t else {
                    return Ok(vec![]);
                };
                members = &t.members;
            }
        }
        node.map_or_else(|| Ok(vec![]), |t| self.collect(t, 0))
    }
}
fn trivia(source: &str, mut at: usize) -> io::Result<usize> {
    loop {
        while let Some(c) = source.get(at..).and_then(|s| s.chars().next()) {
            if !(c.is_whitespace() || c == '\u{feff}') {
                break;
            }
            at += c.len_utf8();
        }
        if source.get(at..).is_some_and(|s| s.starts_with("/*")) {
            let end = source[at + 2..]
                .find("*/")
                .ok_or_else(|| invalid("unterminated property comment"))?;
            at += end + 4;
        } else if source.get(at..).is_some_and(|s| s.starts_with("//")) {
            at = source[at..]
                .find(['\n', '\r', '\u{2028}', '\u{2029}'])
                .map_or(source.len(), |n| at + n);
        } else {
            return Ok(at);
        }
    }
}
fn uniq(mut values: Vec<String>) -> Vec<String> {
    values.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
    values.dedup();
    values
}
enum Table {
    List(Vec<String>),
    Object(Vec<(String, Table)>),
}
impl Table {
    fn lit(&self, indent: &str) -> io::Result<String> {
        Ok(match self {
            Self::List(values) => format!(
                "[{}]",
                values
                    .iter()
                    .map(serde_json::to_string)
                    .collect::<Result<Vec<_>, _>>()?
                    .join(", ")
            ),
            Self::Object(values) => format!(
                "{{\n{}\n{indent}}}",
                values
                    .iter()
                    .map(|(key, value)| Ok(format!(
                        "{indent}  {}: {},",
                        serde_json::to_string(key)?,
                        value.lit(&format!("{indent}  "))?
                    )))
                    .collect::<io::Result<Vec<_>>>()?
                    .join("\n")
            ),
        })
    }
}
struct Generated {
    body: String,
    element_types: usize,
    element_keys: usize,
}
fn generate(authority: &str, source: &str) -> io::Result<Generated> {
    let recipe = Recipe::parse(authority)?;
    let model = Model::parse(source)?;
    let mut tables = Vec::new();
    let mut element_keys = 0;
    for (name, query) in recipe.queries {
        let value = match query {
            Query::Keys(owner) => Table::List(uniq(model.keys(&owner, &mut BTreeSet::new(), 0)?)),
            Query::Nested(owner, path) => Table::List(uniq(model.nested(&owner, &path)?)),
            Query::Elements => {
                let mut elements = Vec::new();
                for (kind, owner) in &recipe.elements {
                    let keys = uniq(model.keys(owner, &mut BTreeSet::new(), 0)?);
                    element_keys += keys.len();
                    elements.push((kind.clone(), Table::List(keys)));
                }
                Table::Object(elements)
            }
        };
        tables.push((name, value));
    }
    Ok(Generated {
        body: format!(
            "{}{}{}",
            recipe.prefix,
            Table::Object(tables).lit("  ")?,
            recipe.suffix
        ),
        element_types: recipe.elements.len(),
        element_keys,
    })
}
#[derive(Serialize)]
pub(crate) struct Report {
    command: &'static str,
    check: bool,
    authority: &'static str,
    authority_sha256: String,
    model_sha256: String,
    output_sha256: String,
    current_sha256: Option<String>,
    pub stale: bool,
    element_types: usize,
    element_keys: usize,
    output: Option<PathBuf>,
    retained_previous: Option<crate::artifact_output::Report>,
}
struct Inputs {
    root: PathBuf,
    authority: Vec<u8>,
    model: Vec<u8>,
}
impl Inputs {
    fn capture(root: &Path) -> io::Result<Self> {
        let root = root.canonicalize()?;
        crate::deck_assets::direct(&root)?;
        let required = |p: &str| {
            read(&root.join(p))?.ok_or_else(|| invalid(format!("model-keys input missing: {p}")))
        };
        Ok(Self {
            authority: required(AUTHORITY)?,
            model: required(MODEL)?,
            root,
        })
    }
    fn verify(&self) -> io::Result<()> {
        for (path, bytes) in [(AUTHORITY, &self.authority), (MODEL, &self.model)] {
            if read(&self.root.join(path))?.as_ref() != Some(bytes) {
                return Err(invalid(format!("model-keys input changed: {path}")));
            }
        }
        Ok(())
    }
}
#[derive(Default)]
enum Mode {
    #[default]
    Check,
    Workspace(String),
    Write(PathBuf),
}
fn materialize(root: &Path, mode: &Mode) -> io::Result<Report> {
    let inputs = Inputs::capture(root)?;
    let generated = generate(text(&inputs.authority)?, text(&inputs.model)?)?;
    let target = match mode {
        Mode::Write(p) => {
            if p.is_absolute() {
                p.clone()
            } else {
                inputs.root.join(p)
            }
        }
        _ => inputs.root.join(OUTPUT),
    };
    // Refuse aliases before reading an explicit output path; protected inputs
    // include both authorities, with the writer also checking actual file IDs.
    if let Mode::Write(_) = mode {
        if target.exists() && crate::native_file_ops::file_link_count(&target)? != 1 {
            return Err(invalid("model-keys output must have exactly one hard link"));
        }
        let normalized = crate::native_file_ops::normalized_file_path(&target)?;
        for p in [AUTHORITY, MODEL] {
            if normalized == crate::native_file_ops::normalized_file_path(&inputs.root.join(p))? {
                return Err(invalid("model-keys output is a protected input"));
            }
        }
    }
    let current = read(&target)?;
    let mut report = Report {
        command: "model-keys",
        check: matches!(mode, Mode::Check),
        authority: AUTHORITY,
        authority_sha256: hash(&inputs.authority),
        model_sha256: hash(&inputs.model),
        output_sha256: hash(&generated.body),
        current_sha256: current.as_ref().map(hash),
        stale: current.as_deref() != Some(generated.body.as_bytes()),
        element_types: generated.element_types,
        element_keys: generated.element_keys,
        output: None,
        retained_previous: None,
    };
    inputs.verify()?;
    match mode {
        Mode::Check => {}
        Mode::Workspace(name) => {
            if name.is_empty()
                || name.len() > 100
                || !name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
            {
                return Err(invalid(
                    "model-keys workspace needs 1–100 ASCII letters, digits, '_' or '-'",
                ));
            }
            let parent = inputs.root.join("tools/bentoo-cli/.cache/model-keys");
            let held = crate::artifact_output::ensure_directory(&parent)?;
            let stage = crate::deck_assets::owned_stage(held.path())?;
            let path = stage.path.join("modelkeys.generated.ts");
            fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)?
                .write_all(generated.body.as_bytes())?;
            fs::write(
                stage.path.join("receipt.json"),
                serde_json::to_vec_pretty(&report)?,
            )?;
            inputs.verify()?;
            if read(&target)? != current {
                return Err(invalid(
                    "model-keys current output changed during generation",
                ));
            }
            held.check()?;
            let output = parent.join(name);
            stage.publish(&output)?;
            report.output = Some(output.join("modelkeys.generated.ts"));
        }
        Mode::Write(_) => {
            report.retained_previous = Some(crate::artifact_output::write_artifact_unaliased(
                &inputs.root,
                &target,
                generated.body.as_bytes(),
                current.as_deref(),
                &[inputs.root.join(AUTHORITY), inputs.root.join(MODEL)],
                None,
                &mut || inputs.verify(),
            )?);
            report.output = Some(target.clone());
        }
    }
    inputs.verify()?;
    if !matches!(mode, Mode::Write(_)) && read(&target)? != current {
        return Err(invalid(
            "model-keys current output changed during generation",
        ));
    }
    Ok(report)
}
pub(crate) fn check(root: &Path) -> io::Result<()> {
    let report = materialize(root, &Mode::Check)?;
    if report.stale {
        return Err(invalid("modelkeys.generated.ts is out of date; run bentoo model-keys --out slides/src/modelkeys.generated.ts"));
    }
    println!(
        "model keys up to date ({} element types, {} keys)",
        report.element_types, report.element_keys
    );
    Ok(())
}
pub fn handles(command: &str) -> bool {
    command == "model-keys"
}
pub fn run(args: &[String], default_root: &Path) -> io::Result<()> {
    if args.first().is_none_or(|s| !handles(s)) {
        return Err(invalid("expected model-keys command"));
    }
    let (mut root, mut mode, mut machine, mut selected) =
        (default_root.to_path_buf(), Mode::Check, false, false);
    let mut at = 1;
    while at < args.len() {
        match args[at].as_str() {
            "--json" => machine = true,
            "--check" => {
                if selected {
                    return Err(invalid("choose exactly one model-keys mode"));
                }
                selected = true;
                mode = Mode::Check;
            }
            "--root" | "--workspace" | "--out" => {
                let flag = &args[at];
                at += 1;
                let value = args
                    .get(at)
                    .filter(|v| !v.is_empty() && !v.starts_with("--"))
                    .ok_or_else(|| invalid("model-keys option needs a value"))?;
                if flag == "--root" {
                    root = PathBuf::from(value);
                } else {
                    if selected {
                        return Err(invalid("choose exactly one model-keys mode"));
                    }
                    selected = true;
                    mode = if flag == "--workspace" {
                        Mode::Workspace(value.clone())
                    } else {
                        Mode::Write(PathBuf::from(value))
                    };
                }
            }
            other => return Err(invalid(format!("unknown model-keys option: {other}"))),
        }
        at += 1;
    }
    let report = materialize(&root, &mode)?;
    if machine {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else if let Some(output) = &report.output {
        println!(
            "wrote {} ({} element types, {} keys)",
            output.display(),
            report.element_types,
            report.element_keys
        );
    } else {
        println!(
            "model keys {} ({} element types, {} keys)",
            if report.stale {
                "are stale"
            } else {
                "up to date"
            },
            report.element_types,
            report.element_keys
        );
    }
    if report.check && report.stale {
        return Err(invalid(
            "modelkeys.generated.ts is out of date with model.ts",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests;
