// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native catalog packing. Authored TypeScript is read as static data, never
//! evaluated; locale order and output templates come from the app's generator.
use serde_json::{Map, Value};
use std::{
    collections::HashSet,
    fs, io,
    path::{Path, PathBuf},
};

const APPS: [&str; 8] = [
    "slides", "spaces", "dash", "type", "draw", "form", "talk", "mail",
];
#[derive(Debug, Clone)]
pub struct I18nReport {
    pub app: String,
    pub keys: usize,
    pub locales: usize,
    pub changed: bool,
}
fn error(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}
macro_rules! json {
    ($value:expr) => {
        serde_json::to_string($value).map_err(|e| error(e.to_string()))
    };
}
fn js_sort(values: &mut [String]) {
    values.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
}

#[derive(Clone, Debug)]
struct Token {
    kind: Kind,
    start: usize,
    end: usize,
}
#[derive(Clone, Debug)]
enum Kind {
    Word(String),
    String(String),
    Number(String),
    P(char),
    Template(Vec<Piece>),
}
#[derive(Clone, Debug)]
enum Piece {
    Text(String),
    Expr(Vec<Token>),
}
impl Token {
    fn word(&self, text: &str) -> bool {
        matches!(&self.kind, Kind::Word(value) if value == text)
    }
    fn p(&self, ch: char) -> bool {
        matches!(self.kind, Kind::P(value) if value == ch)
    }
}
fn ident(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_' || ch == '$'
}
fn next(src: &str, at: &mut usize) -> Option<char> {
    let ch = src.get(*at..)?.chars().next()?;
    *at += ch.len_utf8();
    Some(ch)
}
fn push_char(out: &mut Vec<u16>, ch: char) {
    let mut units = [0; 2];
    out.extend(ch.encode_utf16(&mut units).iter().copied());
}
fn escaped(src: &str, at: &mut usize, out: &mut Vec<u16>) -> io::Result<()> {
    let ch = next(src, at).ok_or_else(|| error("unterminated JavaScript escape"))?;
    match ch {
        '\n' => {}
        '\r' => {
            if src[*at..].starts_with('\n') {
                *at += 1;
            }
        }
        'n' => out.push(10),
        'r' => out.push(13),
        't' => out.push(9),
        'b' => out.push(8),
        'f' => out.push(12),
        'v' => out.push(11),
        '0' if !src[*at..].starts_with(|c: char| c.is_ascii_digit()) => out.push(0),
        'x' | 'u' => {
            let brace = ch == 'u' && src[*at..].starts_with('{');
            if brace {
                *at += 1;
            }
            let start = *at;
            if brace {
                while src[*at..].starts_with(|c: char| c.is_ascii_hexdigit()) {
                    *at += 1;
                }
            } else {
                for _ in 0..if ch == 'x' { 2 } else { 4 } {
                    if !src[*at..].starts_with(|c: char| c.is_ascii_hexdigit()) {
                        return Err(error("invalid hexadecimal JavaScript escape"));
                    }
                    *at += 1;
                }
            }
            let value = u32::from_str_radix(&src[start..*at], 16)
                .map_err(|_| error("invalid Unicode escape"))?;
            if brace {
                if !src[*at..].starts_with('}') {
                    return Err(error("unterminated Unicode escape"));
                }
                *at += 1;
                push_char(
                    out,
                    char::from_u32(value).ok_or_else(|| error("invalid Unicode code point"))?,
                );
            } else {
                out.push(value as u16);
            }
        }
        '1'..='9' => {
            return Err(error(
                "legacy octal escapes are not supported in catalog strings",
            ))
        }
        _ => push_char(out, ch),
    }
    Ok(())
}
fn decoded(units: &[u16]) -> io::Result<String> {
    String::from_utf16(units).map_err(|_| error("unpaired Unicode surrogate in authored string"))
}
fn string(src: &str, at: &mut usize, quote: char) -> io::Result<String> {
    let mut units = Vec::new();
    while let Some(ch) = next(src, at) {
        match ch {
            ch if ch == quote => return decoded(&units),
            '\\' => escaped(src, at, &mut units)?,
            '\n' | '\r' => return Err(error("unescaped newline in JavaScript string")),
            _ => push_char(&mut units, ch),
        }
    }
    Err(error("unterminated JavaScript string"))
}
fn template(src: &str, at: &mut usize) -> io::Result<Vec<Piece>> {
    let mut pieces = Vec::new();
    let mut units = Vec::new();
    while let Some(ch) = next(src, at) {
        match ch {
            '`' => {
                pieces.push(Piece::Text(decoded(&units)?));
                return Ok(pieces);
            }
            '\\' => escaped(src, at, &mut units)?,
            '$' if src[*at..].starts_with('{') => {
                *at += 1;
                pieces.push(Piece::Text(decoded(&units)?));
                units.clear();
                pieces.push(Piece::Expr(lex_segment(src, at, true)?));
            }
            '\r' => {
                if src[*at..].starts_with('\n') {
                    *at += 1;
                }
                units.push(10);
            }
            _ => push_char(&mut units, ch),
        }
    }
    Err(error("unterminated JavaScript template"))
}
fn lex_segment(src: &str, at: &mut usize, stop_brace: bool) -> io::Result<Vec<Token>> {
    let mut tokens: Vec<Token> = Vec::new();
    let mut depth = 0;
    while *at < src.len() {
        let start = *at;
        let ch = next(src, at).unwrap();
        if ch.is_whitespace() {
            continue;
        }
        if ch == '/' && src[*at..].starts_with('/') {
            while *at < src.len() && !src[*at..].starts_with('\n') {
                next(src, at);
            }
            continue;
        }
        if ch == '/' && src[*at..].starts_with('*') {
            *at += 1;
            let end = src[*at..]
                .find("*/")
                .ok_or_else(|| error("unterminated JavaScript comment"))?;
            *at += end + 2;
            continue;
        }
        if ch == '}' && stop_brace && depth == 0 {
            return Ok(tokens);
        }
        if ch == '{' {
            depth += 1;
        } else if ch == '}' && depth > 0 {
            depth -= 1;
        }
        let kind = if ch == '\'' || ch == '"' {
            Kind::String(string(src, at, ch)?)
        } else if ch == '`' {
            Kind::Template(template(src, at)?)
        } else if ch == '/'
            && tokens.last().is_none_or(|token| {
                matches!(
                    token.kind,
                    Kind::P('=' | '(' | ':' | '[' | '!' | ',' | '?' | '{' | ';' | '>' | '&' | '|')
                ) || token.word("return")
                    || token.word("case")
                    || token.word("throw")
            })
        {
            let mut class = false;
            let mut closed = false;
            while let Some(c) = next(src, at) {
                if c == '\\' {
                    next(src, at);
                    continue;
                }
                if c == '[' {
                    class = true;
                } else if c == ']' {
                    class = false;
                } else if c == '/' && !class {
                    closed = true;
                    break;
                } else if c == '\n' {
                    break;
                }
            }
            if !closed {
                return Err(error("unterminated JavaScript regular expression"));
            }
            while src[*at..].starts_with(|c: char| c.is_ascii_alphabetic()) {
                *at += 1;
            }
            Kind::P('/')
        } else if ch.is_ascii_digit() {
            while src[*at..]
                .starts_with(|c: char| c.is_ascii_alphanumeric() || c == '.' || c == '_')
            {
                *at += 1;
            }
            Kind::Number(src[start..*at].into())
        } else if ident(ch) {
            while src[*at..].starts_with(ident) {
                next(src, at);
            }
            Kind::Word(src[start..*at].into())
        } else {
            Kind::P(ch)
        };
        tokens.push(Token {
            kind,
            start,
            end: *at,
        });
    }
    if stop_brace {
        return Err(error("unterminated template expression"));
    }
    Ok(tokens)
}
fn lex(src: &str) -> io::Result<Vec<Token>> {
    lex_segment(src, &mut 0, false)
}

fn value(tokens: &[Token], at: &mut usize) -> io::Result<Value> {
    let token = tokens
        .get(*at)
        .ok_or_else(|| error("missing static literal"))?;
    *at += 1;
    let mut result = match &token.kind {
        Kind::String(text) => Value::String(text.clone()),
        Kind::Template(pieces) => {
            let mut text = String::new();
            for piece in pieces {
                if let Piece::Text(part) = piece {
                    text.push_str(part);
                } else {
                    return Err(error("dynamic template is not a static literal"));
                }
            }
            Value::String(text)
        }
        Kind::Word(word) if word == "true" || word == "false" => Value::Bool(word == "true"),
        Kind::Word(word) if word == "null" => Value::Null,
        Kind::Number(number) => {
            serde_json::from_str(number).map_err(|_| error("unsupported literal number"))?
        }
        Kind::P('(') => {
            let result = value(tokens, at)?;
            expect(tokens, at, ')')?;
            result
        }
        Kind::P('[') => {
            let mut values = Vec::new();
            while !tokens.get(*at).is_some_and(|token| token.p(']')) {
                values.push(value(tokens, at)?);
                if tokens.get(*at).is_some_and(|token| token.p(',')) {
                    *at += 1;
                } else {
                    break;
                }
            }
            expect(tokens, at, ']')?;
            Value::Array(values)
        }
        Kind::P('{') => {
            let mut values = Map::new();
            while !tokens.get(*at).is_some_and(|token| token.p('}')) {
                let key = match tokens.get(*at).map(|token| &token.kind) {
                    Some(Kind::String(text) | Kind::Word(text)) => text.clone(),
                    _ => return Err(error("catalog keys must be static property names")),
                };
                *at += 1;
                if key == "__proto__" {
                    return Err(error("prototype-shaped catalog key is not supported"));
                }
                expect(tokens, at, ':')?;
                if values.insert(key.clone(), value(tokens, at)?).is_some() {
                    return Err(error(format!("duplicate static property {key:?}")));
                }
                if tokens.get(*at).is_some_and(|token| token.p(',')) {
                    *at += 1;
                } else {
                    break;
                }
            }
            expect(tokens, at, '}')?;
            Value::Object(values)
        }
        _ => {
            return Err(error(format!(
                "unsupported static literal {:?} at byte {}",
                token.kind, token.start
            )))
        }
    };
    while tokens.get(*at).is_some_and(|token| token.p('+')) {
        *at += 1;
        let right = value(tokens, at)?;
        let (Some(left), Some(right)) = (result.as_str(), right.as_str()) else {
            return Err(error("only string literal concatenation is accepted"));
        };
        result = Value::String(format!("{left}{right}"));
    }
    Ok(result)
}
fn expect(tokens: &[Token], at: &mut usize, ch: char) -> io::Result<()> {
    if !tokens.get(*at).is_some_and(|token| token.p(ch)) {
        return Err(error(format!("expected {ch} in static literal")));
    }
    *at += 1;
    Ok(())
}
fn const_at(tokens: &[Token], name: &str) -> io::Result<usize> {
    let start = tokens
        .windows(2)
        .position(|pair| pair[0].word("const") && pair[1].word(name))
        .ok_or_else(|| error(format!("missing generator const {name}")))?;
    (start + 2..tokens.len())
        .find(|index| tokens[*index].p('='))
        .map(|index| index + 1)
        .ok_or_else(|| error(format!("missing initializer for {name}")))
}
fn constant(src: &str, name: &str) -> io::Result<Value> {
    let tokens = lex(src)?;
    let mut at = const_at(&tokens, name)?;
    if tokens.get(at).is_some_and(|token| token.word("new"))
        && tokens.get(at + 1).is_some_and(|token| token.word("Map"))
    {
        at = (at + 2..tokens.len())
            .find(|index| tokens[*index].p('('))
            .ok_or_else(|| error("missing static Map initializer"))?
            + 1;
    }
    value(&tokens, &mut at).map_err(|e| error(format!("const {name}: {e}")))
}
fn strings(value: &Value) -> io::Result<Vec<String>> {
    value
        .as_array()
        .ok_or_else(|| error("expected static string array"))?
        .iter()
        .map(|value| {
            value
                .as_str()
                .map(str::to_owned)
                .ok_or_else(|| error("expected string array member"))
        })
        .collect()
}
fn catalog(path: &Path) -> io::Result<Map<String, Value>> {
    let src = fs::read_to_string(path)?;
    let tokens = lex(&src)?;
    let from = tokens
        .windows(2)
        .position(|pair| pair[0].word("export") && pair[1].word("const"))
        .ok_or_else(|| error(format!("{} has no exported catalog", path.display())))?;
    let mut at = (from + 2..tokens.len())
        .find(|index| tokens[*index].p('='))
        .ok_or_else(|| error("missing exported catalog initializer"))?
        + 1;
    let Value::Object(catalog) =
        value(&tokens, &mut at).map_err(|e| error(format!("{}: {e}", path.display())))?
    else {
        return Err(error("exported catalog must be a static object"));
    };
    if catalog.values().any(|value| !value.is_string()) {
        return Err(error(format!(
            "{} has a non-string catalog value",
            path.display()
        )));
    }
    Ok(catalog)
}

/// Emit the downloadable language packs that `scripts/build-i18n.mjs --packs`
/// used to generate. Pack catalogs are static data, never evaluated; bundled
/// locales are refused so a language can never exist in both channels.
pub fn emit_packs(root: &Path, version: &str, out: &Path) -> io::Result<usize> {
    let script =
        fs::read_to_string(root.join("scripts").join(generator("slides")))?.replace("\r\n", "\n");
    let bundled = locales(root, "slides", &script)?;
    let source = root.join("slides/src/i18n/packs");
    if !source.try_exists()? {
        return Ok(0);
    }
    let mut entries = fs::read_dir(&source)?.collect::<Result<Vec<_>, _>>()?;
    entries.sort_by_key(|entry| entry.file_name());
    fs::create_dir_all(out)?;
    let mut emitted = 0;
    for entry in entries {
        let kind = entry.file_type()?;
        if kind.is_symlink() || !kind.is_file() {
            return Err(error("pack source must be a regular file, not a link"));
        }
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| error("pack filename is not UTF8"))?;
        let Some(lang) = name.strip_suffix(".ts") else {
            continue;
        };
        if bundled.iter().any(|locale| locale == lang) {
            return Err(error(format!(
                "{lang} is a BUNDLED language — remove it from packs/ or from LOCALES, not both"
            )));
        }
        let src = fs::read_to_string(entry.path())?;
        let label = constant(&src, "label")?;
        let label = label
            .as_str()
            .filter(|value| !value.is_empty())
            .ok_or_else(|| error(format!("{name} has no label string")))?;
        let strings = constant(&src, "strings")?;
        let strings = strings
            .as_object()
            .ok_or_else(|| error(format!("{name} has no static strings object")))?;
        if strings.values().any(|value| !value.is_string()) {
            return Err(error(format!("{name} has a non-string translation")));
        }
        let mut pack = Map::new();
        pack.insert("app".into(), Value::from("slides"));
        pack.insert("version".into(), Value::from(version));
        pack.insert("lang".into(), Value::from(lang));
        pack.insert("label".into(), Value::from(label));
        pack.insert("strings".into(), Value::Object(strings.clone()));
        let body = serde_json::to_vec(&Value::Object(pack)).map_err(|e| error(e.to_string()))?;
        let target = out.join(format!("bento-slides-{version}-{lang}.pack.json"));
        fs::write(target, body)?;
        emitted += 1;
    }
    Ok(emitted)
}

fn source_files(dir: &Path, recursive: bool, result: &mut Vec<PathBuf>) -> io::Result<()> {
    let mut entries = fs::read_dir(dir)?.collect::<Result<Vec<_>, _>>()?;
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let kind = entry.file_type()?;
        if kind.is_symlink() {
            return Err(error(format!(
                "i18n source must not be a symlink: {}",
                entry.path().display()
            )));
        }
        if kind.is_dir() {
            if recursive && entry.file_name() != "i18n" {
                source_files(&entry.path(), recursive, result)?;
            }
        } else if entry.path().extension().is_some_and(|ext| ext == "ts") {
            result.push(entry.path());
        }
    }
    Ok(())
}
fn first_arg(tokens: &[Token], start: usize) -> usize {
    let mut depth = 0;
    for (index, token) in tokens.iter().enumerate().skip(start) {
        if depth == 0 && (token.p(',') || token.p(')')) {
            return index;
        }
        if matches!(token.kind, Kind::P('(' | '[' | '{')) {
            depth += 1;
        }
        if matches!(token.kind, Kind::P(')' | ']' | '}')) {
            depth -= 1;
        }
    }
    tokens.len()
}
fn collect_strings(tokens: &[Token], keys: &mut HashSet<String>) {
    for token in tokens {
        match &token.kind {
            Kind::String(text) if !text.is_empty() => {
                keys.insert(text.clone());
            }
            Kind::Template(pieces) => {
                for piece in pieces {
                    match piece {
                        Piece::Text(text) if pieces.len() == 1 && !text.is_empty() => {
                            keys.insert(text.clone());
                        }
                        Piece::Expr(tokens) => collect_strings(tokens, keys),
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
}
#[derive(Debug)]
struct Indirect {
    file: String,
    arg: String,
}
// The older raw-source generators also sweep quoted examples in comments.
// Keep those committed keys without evaluating code; strict talk/dash retain
// their comment-aware source contract.
fn legacy_literal_keys(src: &str, app: &str, keys: &mut HashSet<String>) {
    for needle in if app == "draw" {
        vec!["t(", "msg("]
    } else {
        vec!["t("]
    } {
        for (start, _) in src.match_indices(needle) {
            if src[..start]
                .chars()
                .next_back()
                .is_some_and(|ch| ch.is_ascii_alphanumeric() || ch == '_')
            {
                continue;
            }
            let mut at = start + needle.len();
            let mut text = String::new();
            let mut valid = true;
            loop {
                while src[at..].starts_with(char::is_whitespace) {
                    next(src, &mut at);
                }
                let Some(quote) = next(src, &mut at) else {
                    valid = false;
                    break;
                };
                if quote != '\'' && quote != '"' {
                    valid = false;
                    break;
                }
                let Ok(part) = string(src, &mut at, quote) else {
                    valid = false;
                    break;
                };
                text.push_str(&part);
                while src[at..].starts_with(char::is_whitespace) {
                    next(src, &mut at);
                }
                if app != "spaces" && src[at..].starts_with('+') {
                    at += 1;
                    continue;
                }
                break;
            }
            if valid {
                keys.insert(text);
            }
        }
    }
}
fn scan_calls(
    src: &str,
    tokens: &[Token],
    app: &str,
    file: &str,
    keys: &mut HashSet<String>,
    indirect: &mut Vec<Indirect>,
) -> io::Result<()> {
    for (index, token) in tokens.iter().enumerate() {
        if let Kind::Template(pieces) = &token.kind {
            for piece in pieces {
                if let Piece::Expr(tokens) = piece {
                    scan_calls(src, tokens, app, file, keys, indirect)?;
                }
            }
        }
        if !(token.word("t") || app == "draw" && token.word("msg"))
            || !tokens.get(index + 1).is_some_and(|token| token.p('('))
            || index > 0 && (tokens[index - 1].p('.') || tokens[index - 1].word("function"))
        {
            continue;
        }
        let start = index + 2;
        let end = first_arg(tokens, start);
        let mut at = start;
        let literal = value(&tokens[..end], &mut at).ok().filter(|_| at == end);
        if let Some(Value::String(key)) = literal {
            // These older generators explicitly leave template keys unswept.
            let template_key = tokens[start..end]
                .iter()
                .any(|token| matches!(token.kind, Kind::Template(_)));
            if !template_key || !["type", "draw", "form"].contains(&app) {
                keys.insert(key);
            }
        } else if app == "mail" {
            collect_strings(&tokens[start..end], keys);
        } else if app == "talk" {
            return Err(error(format!(
                "{file}: t() requires a static string literal"
            )));
        } else if app == "dash" {
            let arg = if start < end {
                src[tokens[start].start..tokens[end - 1].end]
                    .split_whitespace()
                    .collect::<String>()
            } else {
                String::new()
            };
            indirect.push(Indirect {
                file: file.into(),
                arg,
            });
        }
    }
    Ok(())
}

fn generator(app: &str) -> String {
    match app {
        "slides" => "build-i18n.mjs".into(),
        "dash" => "test-dash-i18n.ts".into(),
        _ => format!("build-{app}-i18n.mjs"),
    }
}
fn locales(root: &Path, app: &str, script: &str) -> io::Result<Vec<String>> {
    let dir = root.join(app).join("src/i18n");
    let mut disk = fs::read_dir(&dir)?
        .filter_map(|entry| entry.ok())
        .filter_map(|entry| entry.file_name().to_str().map(str::to_owned))
        .filter(|name| name.ends_with(".ts") && name != "packed.ts")
        .map(|name| name[..name.len() - 3].into())
        .collect::<Vec<String>>();
    js_sort(&mut disk);
    let list = if app == "dash" {
        let path = dir.join("packed.ts");
        let mut prior = if path.exists() {
            strings(&constant(&fs::read_to_string(path)?, "PACKED_LOCALES")?)?
        } else {
            Vec::new()
        };
        if prior.iter().any(|locale| !disk.contains(locale)) {
            return Err(error(
                "a committed locale column has no catalog; refusing to change its order",
            ));
        }
        let appended = disk
            .iter()
            .filter(|locale| !prior.contains(locale))
            .cloned()
            .collect::<Vec<_>>();
        prior.extend(appended);
        prior
    } else {
        strings(&constant(script, "LOCALES")?)?
    };
    let unique = list.iter().collect::<HashSet<_>>();
    if list.is_empty()
        || list.len() != unique.len()
        || list.iter().any(|locale| !disk.contains(locale))
        || disk.iter().any(|locale| !list.contains(locale))
    {
        return Err(error(format!(
            "{app}: generator locales and authored catalog files disagree"
        )));
    }
    Ok(list)
}

fn sweep(root: &Path, app: &str, script: &str) -> io::Result<HashSet<String>> {
    let dir = root.join(app).join("src");
    let mut files = Vec::new();
    source_files(&dir, app != "mail", &mut files)?;
    let mut keys = HashSet::new();
    let mut indirect = Vec::new();
    for file in files {
        if app == "dash" && file.file_name().is_some_and(|name| name == "i18n.ts")
            || app == "mail" && file.to_string_lossy().contains(".generated.")
        {
            continue;
        }
        let src = fs::read_to_string(&file)?;
        let tokens = lex(&src).map_err(|e| error(format!("{}: {e}", file.display())))?;
        let relative = file
            .strip_prefix(root)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        scan_calls(&src, &tokens, app, &relative, &mut keys, &mut indirect)?;
        if ["spaces", "type", "draw", "form"].contains(&app) {
            legacy_literal_keys(&src, app, &mut keys);
        }
        if app == "mail" {
            let name = file.file_name().unwrap().to_string_lossy();
            if name == "invite.ts" {
                for name in ["FIELD", "SUBJECT"] {
                    for value in constant(&src, name)?
                        .as_object()
                        .ok_or_else(|| error("mail invite label table is not an object"))?
                        .values()
                    {
                        if let Some(text) = value.as_str() {
                            if !text.is_empty() {
                                keys.insert(text.into());
                            }
                        }
                    }
                }
            }
            if name == "invite-core.ts" {
                // refusalFor() returns display strings. The separate literal
                // refusal assignments are translated by their caller too.
                for (index, token) in tokens.iter().enumerate() {
                    if token.word("function")
                        && tokens
                            .get(index + 1)
                            .is_some_and(|token| token.word("refusalFor"))
                    {
                        let start = (index + 2..tokens.len())
                            .find(|index| tokens[*index].p('{'))
                            .ok_or_else(|| error("missing refusalFor body"))?;
                        let end = first_balanced(&tokens, start)?;
                        collect_strings(&tokens[start..=end], &mut keys);
                    }
                    if token.word("refusal")
                        && tokens.get(index + 1).is_some_and(|token| token.p('='))
                        && !tokens.get(index + 2).is_some_and(|token| token.p('='))
                    {
                        let mut at = index + 2;
                        if let Ok(Value::String(text)) = value(&tokens, &mut at) {
                            if !text.is_empty() {
                                keys.insert(text);
                            }
                        }
                    }
                }
            }
            if name == "sanitize.ts" {
                for index in 0..tokens.len().saturating_sub(5) {
                    if tokens[index].word("rep")
                        && tokens[index + 1].p('.')
                        && tokens[index + 2].word("warn")
                        && tokens[index + 3].p('.')
                        && tokens[index + 4].word("push")
                        && tokens[index + 5].p('(')
                    {
                        let end = first_balanced(&tokens, index + 5)?;
                        collect_strings(&tokens[index + 6..end], &mut keys);
                    }
                }
            }
        }
        if app == "spaces"
            && file
                .file_name()
                .is_some_and(|name| name == "blocks.ts" || name == "inserts.ts")
        {
            for pair in tokens.windows(3) {
                if matches!(&pair[0].kind, Kind::Word(name) if ["label","hint","tip"].contains(&name.as_str()))
                    && pair[1].p(':')
                {
                    if let Kind::String(text) = &pair[2].kind {
                        if text.chars().count() > 1
                            && !text.chars().all(|ch| {
                                ch.is_whitespace() || ch.is_ascii_digit() || "#`-[]>.".contains(ch)
                            })
                        {
                            keys.insert(text.clone());
                        }
                    }
                }
            }
        }
    }
    if app == "dash" {
        let specs = constant(script, "INDIRECT")?;
        let specs = specs
            .as_array()
            .ok_or_else(|| error("dash INDIRECT must be an array"))?;
        let not_i18n = constant(script, "NOT_I18N")?;
        for site in &indirect {
            if !specs.iter().any(|spec| {
                spec["arg"]
                    .as_str()
                    .is_some_and(|arg| arg.split_whitespace().collect::<String>() == site.arg)
            }) && !not_i18n.as_array().unwrap().iter().any(|spec| {
                spec["file"] == site.file
                    && spec["arg"]
                        .as_str()
                        .is_some_and(|arg| arg.split_whitespace().collect::<String>() == site.arg)
            }) {
                return Err(error(format!(
                    "{}: undeclared indirect t({})",
                    site.file, site.arg
                )));
            }
        }
        for spec in specs {
            let field = |key: &str| {
                spec[key]
                    .as_str()
                    .ok_or_else(|| error(format!("dash INDIRECT needs {key}")))
            };
            let arg = field("arg")?;
            if !indirect
                .iter()
                .any(|site| site.arg == arg.split_whitespace().collect::<String>())
            {
                return Err(error(format!(
                    "dash INDIRECT no longer has a call site for {arg}"
                )));
            }
            let values = constant(
                &fs::read_to_string(dir.join(field("file")?))?,
                field("name")?,
            )?;
            let entries: Vec<&Value> = match &values {
                Value::Object(map) => map.values().collect(),
                Value::Array(values) => values.iter().collect(),
                _ => return Err(error("dash indirect table must be an object or array")),
            };
            for value in entries {
                let value = if field("pick")? == "tuple1" {
                    &value[1]
                } else {
                    value
                };
                if let Some(text) = value.as_str() {
                    if !text.is_empty() {
                        keys.insert(text.into());
                    }
                }
            }
        }
    }
    Ok(keys)
}
fn first_balanced(tokens: &[Token], start: usize) -> io::Result<usize> {
    let open = match tokens[start].kind {
        Kind::P(ch) => ch,
        _ => return Err(error("missing expression delimiter")),
    };
    let close = match open {
        '(' => ')',
        '[' => ']',
        '{' => '}',
        _ => return Err(error("unknown expression delimiter")),
    };
    let mut depth = 0;
    for (index, token) in tokens.iter().enumerate().skip(start) {
        if token.p(open) {
            depth += 1;
        }
        if token.p(close) {
            depth -= 1;
            if depth == 0 {
                return Ok(index);
            }
        }
    }
    Err(error("unterminated source expression"))
}

fn placeholders(text: &str, wide: bool, unique: bool) -> Vec<String> {
    let mut result = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find('{') {
        rest = &rest[at + 1..];
        let Some(end) = rest.find('}') else { break };
        let body = &rest[..end];
        if body.contains('{') {
            continue;
        }
        if !body.is_empty()
            && !body.contains('{')
            && (wide
                || body
                    .chars()
                    .all(|ch| ch.is_ascii_alphanumeric() || ch == '_'))
        {
            result.push(body.into());
        }
        rest = &rest[end + 1..];
    }
    js_sort(&mut result);
    if unique {
        result.dedup();
    }
    result
}
fn validate(
    app: &str,
    script: &str,
    keys: &[String],
    locales: &[String],
    catalogs: &[Map<String, Value>],
) -> io::Result<()> {
    let kept = if app == "dash" {
        constant(script, "KEEP_ENGLISH")?
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|tuple| tuple[0].as_str().map(str::to_owned))
            .collect::<HashSet<_>>()
    } else {
        HashSet::new()
    };
    let echoed = if app == "dash" {
        constant(script, "SAME_AS_ENGLISH")?
    } else {
        Value::Null
    };
    for (locale, catalog) in locales.iter().zip(catalogs) {
        for key in keys {
            let translated = catalog
                .get(key)
                .and_then(Value::as_str)
                .filter(|text| !text.is_empty());
            if translated.is_none() && !kept.contains(key) {
                return Err(error(format!(
                    "{app}/{locale}: missing translation for {key:?}"
                )));
            }
            if let Some(translated) = translated {
                if placeholders(key, app == "mail", app != "talk" && app != "mail")
                    != placeholders(translated, app == "mail", app != "talk" && app != "mail")
                {
                    return Err(error(format!(
                        "{app}/{locale}: placeholders differ for {key:?}"
                    )));
                }
                if app == "dash"
                    && translated == key
                    && !kept.contains(key)
                    && !echoed[locale]
                        .as_array()
                        .is_some_and(|list| list.iter().any(|item| item == key))
                {
                    return Err(error(format!(
                        "dash/{locale}: undeclared untranslated echo for {key:?}"
                    )));
                }
            }
        }
        if ["talk", "dash"].contains(&app) {
            for key in catalog.keys() {
                if !keys.contains(key) {
                    return Err(error(format!("{app}/{locale}: stale catalog key {key:?}")));
                }
            }
        }
        if app == "dash" {
            for key in echoed[locale].as_array().into_iter().flatten() {
                if catalog.get(key.as_str().unwrap()) != Some(key) {
                    return Err(error(format!(
                        "dash/{locale}: stale SAME_AS_ENGLISH allowance"
                    )));
                }
            }
        }
    }
    Ok(())
}

fn render(
    script: &str,
    variable: &str,
    locales: &[String],
    rows: &str,
    groups: Option<(&str, &str, &str)>,
) -> io::Result<String> {
    let tokens = lex(script)?;
    let at = tokens
        .windows(2)
        .enumerate()
        .filter(|(_, pair)| pair[0].word("const") && pair[1].word(variable))
        .filter_map(|(start, _)| {
            (start + 2..tokens.len())
                .find(|index| tokens[*index].p('='))
                .map(|index| index + 1)
        })
        .find(|index| matches!(tokens[*index].kind, Kind::Template(_)))
        .ok_or_else(|| error("missing generator output template"))?;
    let Kind::Template(pieces) = &tokens[at].kind else {
        return Err(error("generator output must be a template literal"));
    };
    let mut result = String::new();
    for piece in pieces {
        match piece {
            Piece::Text(text) => result.push_str(text),
            Piece::Expr(expr) => {
                let raw = expr
                    .first()
                    .zip(expr.last())
                    .map(|(first, last)| script[first.start..last.end].trim())
                    .unwrap_or("");
                let compact = raw.split_whitespace().collect::<String>();
                if compact == "JSON.stringify(LOCALES)" {
                    result.push_str(&json!(&locales)?);
                } else if let Some((cell, row, group_src)) = groups {
                    match compact.as_str() {
                        "JSON.stringify(CELL)" => result.push_str(&json!(&cell)?),
                        "JSON.stringify(ROW)" => result.push_str(&json!(&row)?),
                        "groupSrc.join('\\n')" => result.push_str(group_src),
                        _ => {
                            return Err(error(format!(
                                "unsupported generator output expression {raw}"
                            )))
                        }
                    }
                } else if compact == "rows"
                    || (compact.starts_with("rows.map(") || compact.starts_with("keys.map("))
                        && compact.ends_with(".join('\\n')")
                {
                    result.push_str(rows);
                } else {
                    return Err(error(format!(
                        "unsupported generator output expression {raw}"
                    )));
                }
            }
        }
    }
    Ok(result)
}

/// Generate or verify all selected app catalogs. No Node, npm, JavaScript
/// evaluation, network access or implicit locale-order fallback occurs here.
pub fn generate(root: &Path, app: Option<&str>, check: bool) -> io::Result<Vec<I18nReport>> {
    let selected = match app {
        Some(app) if APPS.contains(&app) => vec![app],
        Some(_) => return Err(error("i18n app must name one of the eight applications")),
        None => APPS.to_vec(),
    };
    let mut reports = Vec::new();
    let mut outputs = Vec::new();
    for app in selected {
        let script =
            fs::read_to_string(root.join("scripts").join(generator(app)))?.replace("\r\n", "\n");
        let locales = locales(root, app, &script)?;
        let dir = root.join(app).join("src/i18n");
        let catalogs = locales
            .iter()
            .map(|locale| catalog(&dir.join(format!("{locale}.ts"))))
            .collect::<io::Result<Vec<_>>>()?;
        let mut keys = if app == "slides" {
            let mut keys = Vec::new();
            let mut seen = HashSet::new();
            for catalog in &catalogs {
                for key in catalog.keys() {
                    if seen.insert(key.clone()) {
                        keys.push(key.clone());
                    }
                }
            }
            keys
        } else {
            let mut keys = sweep(root, app, &script)?.into_iter().collect::<Vec<_>>();
            js_sort(&mut keys);
            keys
        };
        if app != "slides" {
            js_sort(&mut keys);
        }
        validate(app, &script, &keys, &locales, &catalogs)?;
        let output = if app == "slides" {
            let groups = constant(&script, "GROUPS")?;
            let everything = keys.join("")
                + catalogs
                    .iter()
                    .flat_map(|catalog| catalog.values())
                    .filter_map(Value::as_str)
                    .collect::<String>()
                    .as_str();
            let free = strings(&constant(&script, "free")?)?
                .into_iter()
                .filter(|separator| !everything.contains(separator))
                .collect::<Vec<_>>();
            if free.len() < 2 {
                return Err(error("no free i18n separator characters remain"));
            }
            let (cell, row) = (&free[0], &free[1]);
            let mut emitted = Vec::new();
            let mut listed = Vec::new();
            for group in groups
                .as_array()
                .ok_or_else(|| error("slides GROUPS must be an array"))?
            {
                let group = strings(group)?;
                listed.extend(group.clone());
                let columns = group
                    .iter()
                    .map(|locale| {
                        if locale == "en" {
                            Ok(0)
                        } else {
                            locales
                                .iter()
                                .position(|item| item == locale)
                                .map(|index| index + 1)
                                .ok_or_else(|| error("slides GROUPS has an unknown locale"))
                        }
                    })
                    .collect::<io::Result<Vec<_>>>()?;
                let text = keys
                    .iter()
                    .map(|key| {
                        group
                            .iter()
                            .map(|locale| {
                                if locale == "en" {
                                    key.as_str()
                                } else {
                                    catalogs
                                        [locales.iter().position(|item| item == locale).unwrap()]
                                    .get(key)
                                    .and_then(Value::as_str)
                                    .unwrap_or("")
                                }
                            })
                            .collect::<Vec<_>>()
                            .join(cell)
                    })
                    .collect::<Vec<_>>()
                    .join(row);
                emitted.push(format!("  [{}, {}],", json!(&columns)?, json!(&text)?));
            }
            let expected = [vec!["en".to_string()], locales.clone()].concat();
            if listed.len() != expected.len()
                || listed.iter().collect::<HashSet<_>>().len() != listed.len()
                || expected.iter().any(|locale| !listed.contains(locale))
            {
                return Err(error(
                    "slides GROUPS must list English and each locale exactly once",
                ));
            }
            render(
                &script,
                "out",
                &locales,
                "",
                Some((cell, row, &emitted.join("\n"))),
            )?
        } else {
            let mut rows = Vec::new();
            for key in &keys {
                let mut translations = catalogs
                    .iter()
                    .map(|catalog| {
                        catalog
                            .get(key)
                            .filter(|value| value.as_str().is_some_and(|text| !text.is_empty()))
                            .cloned()
                            .unwrap_or(Value::from(0))
                    })
                    .collect::<Vec<_>>();
                if app == "dash" {
                    while translations.last() == Some(&Value::from(0)) {
                        translations.pop();
                    }
                }
                rows.push(format!("  {}: {},", json!(key)?, json!(&translations)?));
            }
            render(
                &script,
                if app == "mail" { "output" } else { "body" },
                &locales,
                &rows.join("\n"),
                None,
            )?
        };
        let path = dir.join("packed.ts");
        let current = if path.exists() {
            Some(fs::read_to_string(&path)?.replace("\r\n", "\n"))
        } else {
            None
        };
        let changed = current.as_deref() != Some(&output);
        if check && changed {
            return Err(error(format!(
                "{app}: packed i18n table is stale; regenerate it with bentoo"
            )));
        }
        reports.push(I18nReport {
            app: app.into(),
            keys: keys.len(),
            locales: locales.len(),
            changed,
        });
        if changed {
            outputs.push((path, output));
        }
    }
    // Verify every app first: an error in the last locale cannot leave the
    // first seven apps partially regenerated.
    if !check {
        for (path, output) in outputs {
            fs::write(path, output)?;
        }
    }
    Ok(reports)
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Fixture {
        path: PathBuf,
    }
    impl Fixture {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "bentoo-i18n-test-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            fs::create_dir(&path).unwrap();
            Self { path }
        }
        fn write(&self, path: &str, content: &str) {
            let path = self.path.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, content).unwrap();
        }
        fn talk() -> Self {
            let fixture = Self::new();
            fixture.write(
                "scripts/build-talk-i18n.mjs",
                &fs::read_to_string(root().join("scripts/build-talk-i18n.mjs")).unwrap(),
            );
            fixture.write("talk/src/main.ts", "t('Count {n}')");
            let script = fs::read_to_string(root().join("scripts/build-talk-i18n.mjs")).unwrap();
            for locale in strings(&constant(&script, "LOCALES").unwrap()).unwrap() {
                fixture.write(
                    &format!("talk/src/i18n/{locale}.ts"),
                    &format!("export const cat = {{'Count {{n}}': '{locale} {{n}}'}}"),
                );
            }
            fixture
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let path = self.path.canonicalize().unwrap();
            let temp = std::env::temp_dir().canonicalize().unwrap();
            assert!(
                path.parent() == Some(temp.as_path())
                    && path
                        .file_name()
                        .unwrap()
                        .to_string_lossy()
                        .starts_with("bentoo-i18n-test-")
            );
            fs::remove_dir_all(path).unwrap();
        }
    }
    fn root() -> PathBuf {
        let module = Path::new(file!());
        let module = if module.is_absolute() {
            module.to_path_buf()
        } else {
            Path::new(env!("CARGO_MANIFEST_DIR")).join(module)
        };
        module
            .parent()
            .unwrap()
            .ancestors()
            .nth(3)
            .unwrap()
            .to_path_buf()
    }
    #[test]
    fn every_app_matches_its_committed_native_reference() {
        assert_eq!(generate(&root(), None, true).unwrap().len(), 8);
    }
    #[test]
    fn slides_packs_are_emitted_from_static_catalogs() {
        let root = root();
        let version = "1.2.3";
        let dir = std::env::temp_dir().join(format!(
            "bentoo-i18n-packs-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let count = emit_packs(&root, version, &dir).unwrap();
        assert_eq!(count, 22);
        let script = fs::read_to_string(root.join("scripts/build-i18n.mjs")).unwrap();
        let bundled = locales(&root, "slides", &script).unwrap();
        let mut seen = HashSet::new();
        for entry in fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            let value: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
            let lang = value["lang"].as_str().unwrap().to_owned();
            assert_eq!(value["app"], "slides");
            assert_eq!(value["version"], version);
            assert_eq!(name, format!("bento-slides-{version}-{lang}.pack.json"));
            assert!(seen.insert(lang.clone()));
            assert!(!bundled.iter().any(|locale| locale == &lang));
            assert!(value["label"]
                .as_str()
                .is_some_and(|label| !label.is_empty()));
            assert!(value["strings"]
                .as_object()
                .is_some_and(|strings| !strings.is_empty()));
        }
        assert_eq!(seen.len(), count);
        fs::remove_dir_all(&dir).unwrap();
    }
    #[test]
    fn slides_packs_match_the_original_generator_byte_for_byte() {
        let root = root();
        let package: Value =
            serde_json::from_slice(&fs::read(root.join("slides/package.json")).unwrap()).unwrap();
        let version = package["version"].as_str().unwrap().to_owned();
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let original = std::env::temp_dir().join(format!("bentoo-pack-oracle-{nonce}"));
        let native = std::env::temp_dir().join(format!("bentoo-pack-native-{nonce}"));
        let status = std::process::Command::new("node")
            .arg(root.join("scripts/build-i18n.mjs"))
            .args(["--packs"])
            .arg(&original)
            .status()
            .unwrap();
        assert!(status.success());
        assert_eq!(emit_packs(&root, &version, &native).unwrap(), 22);
        let mut expected = fs::read_dir(&original)
            .unwrap()
            .map(|entry| {
                let entry = entry.unwrap();
                (entry.file_name().into_string().unwrap(), entry.path())
            })
            .collect::<Vec<_>>();
        expected.sort_by(|a, b| a.0.cmp(&b.0));
        let mut actual = fs::read_dir(&native)
            .unwrap()
            .map(|entry| {
                let entry = entry.unwrap();
                (entry.file_name().into_string().unwrap(), entry.path())
            })
            .collect::<Vec<_>>();
        actual.sort_by(|a, b| a.0.cmp(&b.0));
        assert_eq!(expected.len(), actual.len());
        for ((expected_name, expected_path), (name, path)) in expected.into_iter().zip(actual) {
            assert_eq!(name, expected_name);
            assert_eq!(fs::read(path).unwrap(), fs::read(expected_path).unwrap());
        }
        fs::remove_dir_all(original).unwrap();
        fs::remove_dir_all(native).unwrap();
    }
    #[test]
    fn strings_and_comments_follow_static_javascript_semantics() {
        let src = r#"const DATA = { 'a': '中\u6587 \uD83D\uDE00', b: 'one' + 'two', /* no execution */ c: ['x', 'y',], };"#;
        let data = constant(src, "DATA").unwrap();
        assert_eq!(data["a"], "中文 😀");
        assert_eq!(data["b"], "onetwo");
        assert_eq!(data["c"][1], "y");
        assert!(constant("const X = {'a':'x', 'a':'y'}", "X").is_err());
        assert!(constant("const X = {'a': process.exit()}", "X").is_err());
        assert!(constant(r"const X = '\ud800'", "X").is_err());
    }
    #[test]
    fn comments_templates_and_nested_calls_do_not_create_false_keys() {
        let src = r#"// t('comment')
const html = `<p>t('markup') ${t(('中' + '文'))}</p>`; const re = /t\('regex'\)/; t('real');"#;
        let mut keys = HashSet::new();
        scan_calls(
            src,
            &lex(src).unwrap(),
            "talk",
            "fixture.ts",
            &mut keys,
            &mut Vec::new(),
        )
        .unwrap();
        assert_eq!(keys, HashSet::from(["中文".into(), "real".into()]));
        assert!(scan_calls(
            "t(dynamic)",
            &lex("t(dynamic)").unwrap(),
            "talk",
            "fixture",
            &mut keys,
            &mut Vec::new()
        )
        .is_err());
    }
    #[test]
    fn real_generation_refuses_missing_placeholders_stale_keys_and_code_without_partial_writes() {
        let fixture = Fixture::talk();
        let reports = generate(&fixture.path, Some("talk"), false).unwrap();
        assert!(reports[0].changed);
        let output = fixture.path.join("talk/src/i18n/packed.ts");
        let expected = fs::read(&output).unwrap();
        let modified = fs::metadata(&output).unwrap().modified().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(10));
        assert!(!generate(&fixture.path, Some("talk"), false).unwrap()[0].changed);
        assert_eq!(
            fs::metadata(&output).unwrap().modified().unwrap(),
            modified,
            "unchanged generated files must not be rewritten"
        );
        for (source, wanted) in [
            ("export const cat = {}", "missing translation"),
            (
                "export const cat = {'Count {n}':'translated {wrong}'}",
                "placeholders",
            ),
            (
                "export const cat = {'Count {n}':'translated {n}', 'Old':'translated'}",
                "stale catalog key",
            ),
            (
                "export const cat = (() => { throw new Error('never execute catalog code') })()",
                "static literal",
            ),
            (
                "export const cat = {'Count {n}':'a','Count {n}':'b'}",
                "duplicate",
            ),
        ] {
            fixture.write("talk/src/i18n/ja.ts", source);
            let message = generate(&fixture.path, Some("talk"), false)
                .unwrap_err()
                .to_string();
            assert!(message.contains(wanted), "{message}");
            assert_eq!(
                fs::read(&output).unwrap(),
                expected,
                "a refused generation must leave the last good file intact"
            );
        }
        fixture.write(
            "talk/src/i18n/ja.ts",
            "export const cat = {'Count {n}':'translated {n}'}",
        );
        fixture.write(
            "talk/src/i18n/xx.ts",
            "export const cat = {'Count {n}':'translated {n}'}",
        );
        assert!(generate(&fixture.path, Some("talk"), true)
            .unwrap_err()
            .to_string()
            .contains("locales"));
        fs::remove_file(fixture.path.join("talk/src/i18n/xx.ts")).unwrap();
        fixture.write("talk/src/main.ts", "t(dynamic)");
        assert!(generate(&fixture.path, Some("talk"), true)
            .unwrap_err()
            .to_string()
            .contains("static string"));
        fixture.write("talk/src/main.ts", "t('Count {n}')");
        fixture.write("talk/src/i18n/packed.ts", "tampered");
        assert!(generate(&fixture.path, Some("talk"), true)
            .unwrap_err()
            .to_string()
            .contains("stale"));
    }
    #[test]
    fn dash_locale_columns_preserve_prior_order_and_never_guess_on_damage() {
        let fixture = Fixture::new();
        fixture.write("dash/src/i18n/ja.ts", "export const cat = {}");
        fixture.write("dash/src/i18n/zh-Hans.ts", "export const cat = {}");
        fixture.write(
            "dash/src/i18n/packed.ts",
            "export const PACKED_LOCALES = ['zh-Hans','ja'] as const",
        );
        assert_eq!(
            locales(&fixture.path, "dash", "").unwrap(),
            ["zh-Hans", "ja"]
        );
        fixture.write("dash/src/i18n/pt.ts", "export const cat = {}");
        assert_eq!(
            locales(&fixture.path, "dash", "").unwrap(),
            ["zh-Hans", "ja", "pt"]
        );
        fixture.write(
            "dash/src/i18n/packed.ts",
            "export const PACKED_LOCALES = broken",
        );
        assert!(locales(&fixture.path, "dash", "").is_err());
        fixture.write(
            "dash/src/i18n/packed.ts",
            "export const PACKED_LOCALES = ['missing'] as const",
        );
        assert!(locales(&fixture.path, "dash", "").is_err());
    }
    #[test]
    fn dash_indirect_and_placeholder_guards_reject_new_unswept_content() {
        let source = "t(newLabel)";
        let mut keys = HashSet::new();
        let mut indirect = Vec::new();
        scan_calls(
            source,
            &lex(source).unwrap(),
            "dash",
            "dash/src/main.ts",
            &mut keys,
            &mut indirect,
        )
        .unwrap();
        assert_eq!(indirect[0].arg, "newLabel");
        let fixture = Fixture::new();
        fixture.write("dash/src/main.ts", source);
        let script = fs::read_to_string(root().join("scripts/test-dash-i18n.ts")).unwrap();
        assert!(sweep(&fixture.path, "dash", &script)
            .unwrap_err()
            .to_string()
            .contains("undeclared indirect"));
        assert_eq!(placeholders("{n} {n} {other}", false, true), ["n", "other"]);
        assert_eq!(
            placeholders("{n} {n} {other}", false, false),
            ["n", "n", "other"]
        );
        let mut ordering = vec!["\u{e000}".into(), "😀".into()];
        assert_eq!(placeholders("{{n}}", false, true), ["n"]);
        js_sort(&mut ordering);
        assert_eq!(ordering, ["😀", "\u{e000}"]);
        let mut old = HashSet::new();
        legacy_literal_keys("// t('…')", "type", &mut old);
        assert!(old.contains("…"));
    }
}
