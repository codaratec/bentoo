// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Static, non-evaluating reader for the authoritative test-tiers.mjs data.
use super::{invalid, read_bounded, Step};
use regex::Regex;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, io, path::Path};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Tier {
    Fast,
    Full,
    Deep,
}
impl Tier {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Fast => "fast",
            Self::Full => "full",
            Self::Deep => "deep",
        }
    }
    pub fn contains(self, tier: Self) -> bool {
        tier <= self
    }
    fn parse(s: &str) -> io::Result<Self> {
        match s {
            "fast" => Ok(Self::Fast),
            "full" => Ok(Self::Full),
            "deep" => Ok(Self::Deep),
            _ => Err(invalid(format!("unknown tier {s:?}"))),
        }
    }
}
#[derive(Debug, Clone, Serialize)]
pub struct TierEntry {
    pub rig: Option<String>,
    pub args: Option<JsRegex>,
    pub job: Option<JsRegex>,
    pub tier: Tier,
    pub why: String,
    pub pin: bool,
    pub alone: bool,
    pub sweep_env: BTreeMap<String, String>,
}
#[derive(Debug, Clone, Serialize)]
pub struct TierRule {
    pub needs: String,
    pub tier: Tier,
    pub why: String,
}
#[derive(Debug, Clone, Serialize)]
pub struct SequentialJob {
    pub job: JsRegex,
    pub why: String,
}
#[derive(Debug, Clone, Serialize)]
pub struct TierPolicy {
    pub entries: Vec<TierEntry>,
    pub rules: Vec<TierRule>,
    pub sequential_jobs: Vec<SequentialJob>,
}
#[derive(Debug, Clone, Serialize)]
pub struct TierDecision {
    pub tier: Tier,
    pub why: String,
    pub pin: bool,
    pub alone: bool,
    pub sweep_env: BTreeMap<String, String>,
    pub entries: Vec<usize>,
    pub rule: bool,
}
impl Default for TierDecision {
    fn default() -> Self {
        Self {
            tier: Tier::Fast,
            why: String::new(),
            pin: false,
            alone: false,
            sweep_env: BTreeMap::new(),
            entries: vec![],
            rule: false,
        }
    }
}
#[derive(Debug, Clone, Serialize)]
pub struct JsRegex {
    pub source: String,
    pub flags: String,
    #[serde(skip)]
    compiled: Regex,
}
impl JsRegex {
    /// The catalog's stateless RegExp subset. Unsupported JS syntax is an error,
    /// never a non-match that would silently move a deep test into fast.
    pub fn new(source: &str, flags: &str) -> io::Result<Self> {
        // Current authority uses no flags. JS non-u case folding and stateful
        // g/y need their own exact implementation; do not approximate either.
        if !flags.is_empty() {
            return Err(invalid(format!("unsupported tier RegExp flag {flags:?}")));
        }
        if !source.is_ascii() {
            return Err(invalid(
                "non-ASCII RegExp literals require an exact UTF-16 matcher",
            ));
        }
        let mut converted = String::new();
        let mut chars = source.chars();
        while let Some(c) = chars.next() {
            if c == '\\' {
                let n = chars
                    .next()
                    .ok_or_else(|| invalid("unfinished RegExp escape"))?;
                match n {
                    's'=>converted.push_str("[\\t-\\r \\u{00a0}\\u{1680}\\u{2000}-\\u{200a}\\u{2028}\\u{2029}\\u{202f}\\u{205f}\\u{3000}\\u{feff}]"),
                    'S'=>{
                        if !matches!(chars.clone().next(),Some('*'|'+')){return Err(invalid("fixed-width non-whitespace RegExp atom requires UTF-16 matching"));}
                        converted.push_str("[^\\t-\\r \\u{00a0}\\u{1680}\\u{2000}-\\u{200a}\\u{2028}\\u{2029}\\u{202f}\\u{205f}\\u{3000}\\u{feff}]");
                    },
                    'w'=>converted.push_str("[A-Za-z0-9_]"),
                    'd'=>converted.push_str("[0-9]"),
                    'b'=>converted.push_str("(?-u:\\b)"), 'B'=>converted.push_str("(?-u:\\B)"),
                    '/' => converted.push('/'),
                    'n'|'r'|'t'|'f'|'v'|'x'|'\\'|'('|')'|'['|']'|'{'|'}'|'*'|'+'|'?'|'.'|'^'|'$'|'|'|'-' => { converted.push('\\'); converted.push(n); },
                    _ => return Err(invalid("unsupported tier RegExp escape")),
                }
            } else {
                if matches!(c, '.' | '[' | ']' | '{' | '}') {
                    return Err(invalid(
                        "unsupported tier RegExp atom; update native UTF-16 semantics first",
                    ));
                }
                if c == '('
                    && chars.clone().next() == Some('?')
                    && !chars.as_str().starts_with("?:")
                {
                    return Err(invalid("unsupported tier RegExp group"));
                }
                converted.push(c);
            }
        }
        let compiled = regex::RegexBuilder::new(&converted)
            .size_limit(1 << 20)
            .build()
            .map_err(|e| invalid(format!("unsupported tier RegExp /{source}/{flags}: {e}")))?;
        Ok(Self {
            source: source.into(),
            flags: flags.into(),
            compiled,
        })
    }
    pub fn is_match(&self, text: &str) -> bool {
        self.compiled.is_match(text)
    }
}
impl TierEntry {
    pub fn matches(&self, step: &Step) -> bool {
        if let Some(g) = &self.rig {
            if !step
                .scripts
                .iter()
                .any(|s| glob(g, s.rsplit('/').next().unwrap_or(s)))
            {
                return false;
            }
        }
        if self.args.as_ref().is_some_and(|r| !r.is_match(&step.run)) {
            return false;
        }
        if self.job.as_ref().is_some_and(|r| !r.is_match(&step.job)) {
            return false;
        }
        self.rig.is_some() || self.args.is_some() || self.job.is_some()
    }
    pub fn description(&self) -> &str {
        self.rig
            .as_deref()
            .or_else(|| self.args.as_ref().map(|r| r.source.as_str()))
            .or_else(|| self.job.as_ref().map(|r| r.source.as_str()))
            .unwrap_or("(empty)")
    }
}
impl TierPolicy {
    pub fn load(root: &Path) -> io::Result<Self> {
        let text = read_bounded(root, "scripts/lib/test-tiers.mjs", 2 << 20)?;
        let mut p = Parser::new(&text);
        p.exports()?;
        // Data entries can change freely. Changes to the actual helper
        // algorithm must update this native implementation, not go unnoticed.
        let suffix = p.rest().replace("\r\n", "\n");
        let hash = format!("{:x}", Sha256::digest(suffix.trim().as_bytes()));
        if hash != "4e7e60851df70a3b7c4547d20d30823669db997f406b18dcedc1daaa7b341155" {
            return Err(invalid("test-tiers.mjs helper algorithm changed; update native tier matcher and its source contract"));
        }
        Self::parse(&text)
    }
    pub fn parse(text: &str) -> io::Result<Self> {
        let data = Parser::new(text).exports()?;
        let tiers = array(data.get("TIERS").ok_or_else(|| invalid("missing TIERS"))?)?;
        if tiers.iter().map(string).collect::<io::Result<Vec<_>>>()? != ["fast", "full", "deep"] {
            return Err(invalid("TIERS must preserve fast/full/deep order"));
        }
        let mut entries = Vec::new();
        for item in export_array(&data, "ENTRIES")? {
            let m = object(item)?;
            keys(
                m,
                &[
                    "rig", "args", "job", "tier", "why", "pin", "alone", "sweepEnv",
                ],
            )?;
            let rig = optional_string(m, "rig")?;
            if let Some(g) = &rig {
                validate_glob(g)?;
            }
            let args = optional_regex(m, "args")?;
            let job = optional_regex(m, "job")?;
            if rig.is_none() && args.is_none() && job.is_none() {
                return Err(invalid("tier entry must name rig, args or job"));
            }
            let mut sweep_env = BTreeMap::new();
            if let Some(v) = m.get("sweepEnv") {
                for (k, v) in object(v)? {
                    sweep_env.insert(k.clone(), string(v)?.into());
                }
            }
            entries.push(TierEntry {
                rig,
                args,
                job,
                tier: Tier::parse(required_string(m, "tier")?)?,
                why: required_string(m, "why")?.into(),
                pin: boolean(m, "pin")?,
                alone: boolean(m, "alone")?,
                sweep_env,
            });
        }
        let mut rules = vec![];
        for item in export_array(&data, "RULES")? {
            let m = object(item)?;
            keys(m, &["needs", "tier", "why"])?;
            rules.push(TierRule {
                needs: required_string(m, "needs")?.into(),
                tier: Tier::parse(required_string(m, "tier")?)?,
                why: required_string(m, "why")?.into(),
            });
        }
        let mut sequential_jobs = vec![];
        for item in export_array(&data, "SEQUENTIAL_JOBS")? {
            let m = object(item)?;
            keys(m, &["job", "why"])?;
            sequential_jobs.push(SequentialJob {
                job: optional_regex(m, "job")?
                    .ok_or_else(|| invalid("sequential job needs RegExp"))?,
                why: required_string(m, "why")?.into(),
            });
        }
        if entries.is_empty() || rules.is_empty() {
            return Err(invalid("empty tier policy"));
        }
        Ok(Self {
            entries,
            rules,
            sequential_jobs,
        })
    }
    pub fn match_step(&self, step: &Step) -> TierDecision {
        let hits: Vec<_> = self
            .entries
            .iter()
            .enumerate()
            .filter(|(_, e)| e.matches(step))
            .collect();
        if !hits.is_empty() {
            let mut top = hits[0].1;
            for (_, e) in &hits {
                if e.tier > top.tier {
                    top = e;
                }
            }
            let mut sweep_env = BTreeMap::new();
            for (_, e) in &hits {
                sweep_env.extend(e.sweep_env.clone());
            }
            return TierDecision {
                tier: top.tier,
                why: top.why.clone(),
                pin: top.tier == Tier::Fast && hits.iter().any(|(_, e)| e.pin),
                alone: hits.iter().any(|(_, e)| e.alone),
                sweep_env,
                entries: hits.iter().map(|(i, _)| *i).collect(),
                rule: false,
            };
        }
        if let Some(r) = self.rules.iter().find(|r| step.needs.contains(&r.needs)) {
            return TierDecision {
                tier: r.tier,
                why: r.why.clone(),
                rule: true,
                ..TierDecision::default()
            };
        }
        TierDecision::default()
    }
    pub fn sequential_reason(&self, job: &str) -> Option<&str> {
        self.sequential_jobs
            .iter()
            .find(|r| r.job.is_match(job))
            .map(|r| r.why.as_str())
    }
}

// Glob ? operates on UTF-16 code units, as the original non-u JavaScript regex.
fn validate_glob(g: &str) -> io::Result<()> {
    if g.len() > 512
        || g.matches('{').count() != g.matches('}').count()
        || g.matches('{').count() > 1
        || g.contains("{}")
    {
        Err(invalid("unsupported tier glob"))
    } else {
        Ok(())
    }
}
fn glob(pattern: &str, text: &str) -> bool {
    if let Some(a) = pattern.find('{') {
        if let Some(b) = pattern[a..].find('}').map(|b| a + b) {
            return pattern[a + 1..b]
                .split(',')
                .any(|v| glob(&format!("{}{v}{}", &pattern[..a], &pattern[b + 1..]), text));
        }
    }
    let p: Vec<u16> = pattern.encode_utf16().collect();
    let t: Vec<u16> = text.encode_utf16().collect();
    let (mut i, mut j, mut star, mut start) = (0, 0, None, 0);
    while j < t.len() {
        if i < p.len()
            && ((p[i] == b'?' as u16 && !matches!(t[j], 10 | 13 | 0x2028 | 0x2029)) || p[i] == t[j])
        {
            i += 1;
            j += 1;
        } else if i < p.len() && p[i] == b'*' as u16 {
            star = Some(i);
            i += 1;
            start = j;
        } else if let Some(s) = star {
            if matches!(t[start], 10 | 13 | 0x2028 | 0x2029) {
                return false;
            }
            start += 1;
            j = start;
            i = s + 1;
        } else {
            return false;
        }
    }
    while i < p.len() && p[i] == b'*' as u16 {
        i += 1;
    }
    i == p.len()
}

#[derive(Debug, Clone)]
enum Data {
    String(String),
    Bool(bool),
    Array(Vec<Data>),
    Object(BTreeMap<String, Data>),
    Regex(String, String),
}
fn string(v: &Data) -> io::Result<&str> {
    if let Data::String(s) = v {
        Ok(s)
    } else {
        Err(invalid("expected static string"))
    }
}
fn array(v: &Data) -> io::Result<&[Data]> {
    if let Data::Array(s) = v {
        Ok(s)
    } else {
        Err(invalid("expected static array"))
    }
}
fn object(v: &Data) -> io::Result<&BTreeMap<String, Data>> {
    if let Data::Object(s) = v {
        Ok(s)
    } else {
        Err(invalid("expected static object"))
    }
}
fn export_array<'a>(d: &'a BTreeMap<String, Data>, name: &str) -> io::Result<&'a [Data]> {
    array(
        d.get(name)
            .ok_or_else(|| invalid(format!("missing {name}")))?,
    )
}
fn required_string<'a>(m: &'a BTreeMap<String, Data>, k: &str) -> io::Result<&'a str> {
    string(m.get(k).ok_or_else(|| invalid(format!("missing {k}")))?)
}
fn optional_string(m: &BTreeMap<String, Data>, k: &str) -> io::Result<Option<String>> {
    m.get(k)
        .map(string)
        .transpose()
        .map(|s| s.map(String::from))
}
fn boolean(m: &BTreeMap<String, Data>, k: &str) -> io::Result<bool> {
    match m.get(k) {
        None => Ok(false),
        Some(Data::Bool(v)) => Ok(*v),
        _ => Err(invalid("expected bool")),
    }
}
fn optional_regex(m: &BTreeMap<String, Data>, k: &str) -> io::Result<Option<JsRegex>> {
    match m.get(k) {
        None => Ok(None),
        Some(Data::Regex(s, f)) => JsRegex::new(s, f).map(Some),
        _ => Err(invalid("expected static RegExp")),
    }
}
fn keys(m: &BTreeMap<String, Data>, allowed: &[&str]) -> io::Result<()> {
    for k in m.keys() {
        if !allowed.contains(&k.as_str()) {
            return Err(invalid(format!("unsupported tier property {k}")));
        }
    }
    Ok(())
}

struct Parser<'a> {
    s: &'a str,
    pos: usize,
    items: usize,
}
impl<'a> Parser<'a> {
    fn new(s: &'a str) -> Self {
        Self {
            s,
            pos: 0,
            items: 0,
        }
    }
    fn skip(&mut self) -> io::Result<()> {
        loop {
            while self.peek().is_some_and(char::is_whitespace) {
                self.next();
            }
            if self.rest().starts_with("//") {
                while self.next().is_some_and(|c| c != '\n') {}
            } else if self.rest().starts_with("/*") {
                let n = self.rest()[2..]
                    .find("*/")
                    .ok_or_else(|| invalid("unterminated tier comment"))?;
                self.pos += n + 4;
            } else {
                break;
            }
        }
        Ok(())
    }
    fn rest(&self) -> &str {
        &self.s[self.pos..]
    }
    fn peek(&self) -> Option<char> {
        self.rest().chars().next()
    }
    fn next(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.pos += c.len_utf8();
        Some(c)
    }
    fn symbol(&mut self, c: char) -> io::Result<()> {
        self.skip()?;
        if self.next() != Some(c) {
            return Err(invalid(format!(
                "expected {c:?} in static tiers near byte {}",
                self.pos
            )));
        }
        Ok(())
    }
    fn ident(&mut self) -> io::Result<String> {
        self.skip()?;
        let start = self.pos;
        while self
            .peek()
            .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$')
        {
            self.next();
        }
        if self.pos == start {
            return Err(invalid("expected static identifier"));
        }
        Ok(self.s[start..self.pos].into())
    }
    fn quoted(&mut self) -> io::Result<String> {
        let q = self.next().ok_or_else(|| invalid("missing string quote"))?;
        let mut units = vec![];
        loop {
            let c = self
                .next()
                .ok_or_else(|| invalid("unterminated tier string"))?;
            if c == q {
                break;
            }
            if c == '\n' || c == '\r' {
                return Err(invalid("unescaped newline in tier string"));
            }
            if c != '\\' {
                let mut buf = [0; 2];
                units.extend_from_slice(c.encode_utf16(&mut buf));
                continue;
            }
            let e = self
                .next()
                .ok_or_else(|| invalid("unfinished string escape"))?;
            match e {
                'n' => units.push(10),
                'r' => units.push(13),
                't' => units.push(9),
                'b' => units.push(8),
                'f' => units.push(12),
                'v' => units.push(11),
                '0' => {
                    if self.peek().is_some_and(|c| c.is_ascii_digit()) {
                        return Err(invalid("octal string escape unsupported"));
                    }
                    units.push(0)
                }
                '\n' => {}
                '\r' => {
                    if self.peek() == Some('\n') {
                        self.next();
                    }
                }
                'x' | 'u' => {
                    let n = if e == 'x' { 2 } else { 4 };
                    let mut v = 0;
                    for _ in 0..n {
                        v = (v << 4)
                            | self
                                .next()
                                .and_then(|c| c.to_digit(16))
                                .ok_or_else(|| invalid("invalid tier string escape"))?;
                    }
                    units.push(v as u16)
                }
                _ => {
                    let mut b = [0; 2];
                    units.extend_from_slice(e.encode_utf16(&mut b));
                }
            }
        }
        String::from_utf16(&units).map_err(|_| invalid("isolated surrogate in tier data"))
    }
    fn value(&mut self, depth: usize) -> io::Result<Data> {
        self.skip()?;
        self.items += 1;
        if depth > 32 || self.items > 100000 {
            return Err(invalid("tier static-data budget"));
        }
        match self.peek() {
            Some('\'' | '"') => self.quoted().map(Data::String),
            Some('[') => {
                self.next();
                let mut a = vec![];
                loop {
                    self.skip()?;
                    if self.peek() == Some(']') {
                        self.next();
                        break;
                    }
                    a.push(self.value(depth + 1)?);
                    self.skip()?;
                    if self.peek() == Some(',') {
                        self.next();
                    } else {
                        self.symbol(']')?;
                        break;
                    }
                }
                Ok(Data::Array(a))
            }
            Some('{') => {
                self.next();
                let mut m = BTreeMap::new();
                loop {
                    self.skip()?;
                    if self.peek() == Some('}') {
                        self.next();
                        break;
                    }
                    let k = if matches!(self.peek(), Some('\'' | '"')) {
                        self.quoted()?
                    } else {
                        self.ident()?
                    };
                    self.symbol(':')?;
                    let v = self.value(depth + 1)?;
                    if m.insert(k, v).is_some() {
                        return Err(invalid("duplicate tier property"));
                    }
                    self.skip()?;
                    if self.peek() == Some(',') {
                        self.next();
                    } else {
                        self.symbol('}')?;
                        break;
                    }
                }
                Ok(Data::Object(m))
            }
            Some('/') => {
                self.next();
                let mut s = String::new();
                let (mut escaped, mut class) = (false, false);
                loop {
                    let c = self
                        .next()
                        .ok_or_else(|| invalid("unterminated RegExp literal"))?;
                    if c == '\n' || c == '\r' {
                        return Err(invalid("newline in tier RegExp"));
                    }
                    if c == '/' && !escaped && !class {
                        break;
                    }
                    if !escaped {
                        if c == '[' {
                            class = true;
                        }
                        if c == ']' {
                            class = false;
                        }
                    }
                    s.push(c);
                    if c == '\\' {
                        escaped = !escaped;
                    } else {
                        escaped = false;
                    }
                }
                let mut flags = String::new();
                while self.peek().is_some_and(|c| c.is_ascii_alphabetic()) {
                    flags.push(self.next().unwrap());
                }
                Ok(Data::Regex(s, flags))
            }
            _ => match self.ident()?.as_str() {
                "true" => Ok(Data::Bool(true)),
                "false" => Ok(Data::Bool(false)),
                s => Err(invalid(format!("non-static tier expression {s}"))),
            },
        }
    }
    fn exports(&mut self) -> io::Result<BTreeMap<String, Data>> {
        let mut out = BTreeMap::new();
        for expected in ["TIERS", "ENTRIES", "SEQUENTIAL_JOBS", "RULES"] {
            if self.ident()? != "export" || self.ident()? != "const" {
                return Err(invalid("expected static exported tier constants"));
            }
            let name = self.ident()?;
            if name != expected {
                return Err(invalid(format!("expected {expected}, got {name}")));
            }
            self.symbol('=')?;
            let value = self.value(0)?;
            out.insert(name, value);
            self.skip()?;
            if self.peek() == Some(';') {
                self.next();
            }
        }
        self.skip()?;
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn js_regex_ascii_and_whitespace() {
        let r = JsRegex::new(r"\btsc\s+-b\b", "").unwrap();
        assert!(r.is_match("étsc\u{feff}-b"));
        assert!(!r.is_match("tsc\u{85}-b"));
        assert!(JsRegex::new("(?=x)", "").is_err());
        assert!(JsRegex::new("x", "g").is_err());
    }
    #[test]
    fn utf16_glob() {
        assert!(glob("x??.ts", "x😀.ts"));
        assert!(!glob("x?.ts", "x😀.ts"));
        assert!(glob("*-mutants.{ts,mjs}", "foo-mutants.mjs"));
    }
    #[test]
    fn parser_does_not_execute() {
        let src="export const TIERS=['fast','full','deep']; export const ENTRIES=[{rig:'x',tier:'fast',why:'safe \\'quoted\\' reason'}]; export const SEQUENTIAL_JOBS=[]; export const RULES=[{needs:'browser',tier:'full',why:'browser reason'}]; throw Error('never evaluated')";
        let p = TierPolicy::parse(src).unwrap();
        assert!(p.entries[0].why.contains("'quoted'"));
        assert!(TierPolicy::parse(&src.replace("rig:'x'", "rig:process.env.X")).is_err());
        assert!(TierPolicy::parse(&src.replace("rig:'x'", "args:/(?=x)/")).is_err());
    }
}
