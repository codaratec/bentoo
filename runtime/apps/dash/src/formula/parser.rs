// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
use super::types::*;
use serde_json::{json, Value};

#[derive(Clone, Debug)]
pub enum Node {
    Lit(Cell),
    Ref(String),
    Call(String, Vec<Node>),
    Bin(String, Box<Node>, Box<Node>),
    Neg(Box<Node>),
}
#[derive(Clone, Debug, PartialEq)]
enum Kind {
    Num,
    Str,
    Id,
    Op,
    Punc,
    Err,
}
#[derive(Clone, Debug)]
struct Token {
    kind: Kind,
    value: Cell,
}
impl Token {
    fn text(&self) -> String {
        str(&self.value)
    }
}
pub const ALIASES: &[(&str, &str)] = &[
    ("STDEV.S", "STDEV"),
    ("STDEV.P", "STDEVP"),
    ("VAR.S", "VAR"),
    ("VAR.P", "VARP"),
    ("PERCENTILE.INC", "PERCENTILE"),
    ("QUARTILE.INC", "QUARTILE"),
    ("RANK.EQ", "RANK"),
    ("MODE.SNGL", "MODE"),
];
pub fn canonical(name: &str) -> String {
    let mut name = name.to_uppercase();
    while let Some(rest) = name
        .strip_prefix("_XLFN.")
        .or_else(|| name.strip_prefix("_XLWS."))
    {
        name = rest.to_owned();
    }
    ALIASES
        .iter()
        .find(|(a, _)| *a == name)
        .map_or(name.clone(), |(_, b)| (*b).to_owned())
}
fn prec(op: &str) -> Option<u8> {
    Some(match op {
        "=" | "<>" | "<" | ">" | "<=" | ">=" => 1,
        "&" => 2,
        "+" | "-" => 3,
        "*" | "/" => 4,
        "^" => 5,
        _ => return None,
    })
}
fn space(c: u16) -> bool {
    matches!(c,0x9..=0xd|0x20|0xa0|0x1680|0x2000..=0x200a|0x2028|0x2029|0x202f|0x205f|0x3000|0xfeff)
}
fn digit(c: u16) -> bool {
    (b'0' as u16..=b'9' as u16).contains(&c)
}
fn alpha(c: u16) -> bool {
    (b'A' as u16..=b'Z' as u16).contains(&c) || (b'a' as u16..=b'z' as u16).contains(&c)
}
fn word(c: u16) -> bool {
    alpha(c) || digit(c) || c == b'_' as u16 || c == b'.' as u16
}
fn text(s: &[u16]) -> String {
    String::from_utf16_lossy(s)
}
const ERRORS: &[&str] = &[
    "#NULL!", "#DIV/0!", "#VALUE!", "#REF!", "#NAME?", "#NUM!", "#N/A", "#SPILL!", "#CALC!",
];
struct Lexed {
    tokens: Vec<Token>,
    odd: Option<Cell>,
    strict: Option<Value>,
}
fn lex(source: &str, formula: bool) -> Lexed {
    let s: Vec<_> = source.encode_utf16().collect();
    let mut i = 0;
    let mut out = Vec::new();
    let mut odd = None;
    while i < s.len() {
        let c = s[i];
        if space(c) {
            i += 1;
            continue;
        }
        let (kind, value, next) =
            if digit(c) || (c == 46 && s.get(i + 1).is_some_and(|c| digit(*c))) {
                let mut j = i;
                while j < s.len() && (digit(s[j]) || s[j] == 46) {
                    j += 1
                }
                let n = text(&s[i..j]).parse::<f64>().unwrap_or(f64::NAN);
                (Kind::Num, Cell::Number(n), j)
            } else if c == 34 {
                let mut j = i + 1;
                let mut v = Vec::new();
                let mut closed = false;
                while j < s.len() {
                    if s[j] == 34 {
                        if s.get(j + 1) == Some(&34) {
                            v.push(34);
                            j += 2;
                            continue;
                        }
                        closed = true;
                        break;
                    }
                    v.push(s[j]);
                    j += 1
                }
                if formula && !closed {
                    return Lexed {
                        tokens: out,
                        odd,
                        strict: Some(json!({"kind":"string"})),
                    };
                }
                (Kind::Str, from_utf16(v), j + 1)
            } else if c == 91 {
                let j = s[i + 1..].iter().position(|c| *c == 93).map(|p| i + 1 + p);
                if formula && j.is_none() {
                    return Lexed {
                        tokens: out,
                        odd,
                        strict: Some(json!({"kind":"bracket"})),
                    };
                }
                let j = j.unwrap_or(s.len());
                (
                    Kind::Id,
                    from_utf16(s[i + 1..j].to_vec()),
                    if j == s.len() { j } else { j + 1 },
                )
            } else if alpha(c) || c == 95 {
                let mut j = i;
                while j < s.len() && word(s[j]) {
                    j += 1
                }
                (Kind::Id, from_utf16(s[i..j].to_vec()), j)
            } else if !formula
                && c == 35
                && ERRORS
                    .iter()
                    .any(|e| text(&s[i..]).to_ascii_uppercase().starts_with(e))
            {
                let rest = text(&s[i..]).to_ascii_uppercase();
                let e = ERRORS.iter().find(|e| rest.starts_with(**e)).unwrap();
                (Kind::Err, Cell::Text((*e).into()), i + e.len())
            } else {
                let two = text(&s[i..(i + 2).min(s.len())]);
                if ["<=", ">=", "<>"].contains(&two.as_str()) {
                    (Kind::Op, Cell::Text(two), i + 2)
                } else if c < 128
                    && if formula { "+-*/^&=<>" } else { "+-*/^&=<>%" }.contains(c as u8 as char)
                {
                    (Kind::Op, Cell::Text(text(&[c])), i + 1)
                } else if c < 128 && "(),".contains(c as u8 as char) {
                    (Kind::Punc, Cell::Text(text(&[c])), i + 1)
                } else {
                    if formula {
                        return Lexed {
                            tokens: out,
                            odd,
                            strict: Some(json!({"kind":"char","ch":from_utf16(vec![c]).wire()})),
                        };
                    }
                    if odd.is_none() {
                        odd = Some(from_utf16(vec![c]));
                    }
                    i += 1;
                    continue;
                }
            };
        out.push(Token { kind, value });
        i = next;
    }
    Lexed {
        tokens: out,
        odd,
        strict: None,
    }
}
struct Parser {
    tokens: Vec<Token>,
    p: usize,
    depth: usize,
}
impl Parser {
    fn is(&self, kind: Kind, value: &str) -> bool {
        self.tokens
            .get(self.p)
            .is_some_and(|t| t.kind == kind && t.text() == value)
    }
    fn primary(&mut self) -> Result<Node, ()> {
        self.depth += 1;
        if self.depth > 256 {
            return Err(());
        }
        let result = self.primary_inner();
        self.depth -= 1;
        result
    }
    fn primary_inner(&mut self) -> Result<Node, ()> {
        let Some(t) = self.tokens.get(self.p).cloned() else {
            return Ok(Node::Lit(value_error("empty expression")));
        };
        self.p += 1;
        Ok(match t.kind {
            Kind::Num | Kind::Str => Node::Lit(t.value),
            Kind::Err => Node::Lit(simple_error(&t.text())),
            Kind::Op if t.text() == "-" => Node::Neg(Box::new(self.primary()?)),
            Kind::Op if t.text() == "+" => self.primary()?,
            Kind::Punc if t.text() == "(" => {
                let n = self.expr(0)?;
                if self.is(Kind::Punc, ")") {
                    self.p += 1
                }
                n
            }
            Kind::Id => {
                let name = t.text();
                if self.is(Kind::Punc, "(") {
                    self.p += 1;
                    let mut args = Vec::new();
                    if !self.is(Kind::Punc, ")") {
                        loop {
                            args.push(self.expr(0)?);
                            if self.is(Kind::Punc, ",") {
                                self.p += 1;
                                continue;
                            }
                            break;
                        }
                    }
                    if self.is(Kind::Punc, ")") {
                        self.p += 1
                    }
                    Node::Call(canonical(&name), args)
                } else if name.to_uppercase() == "TRUE" {
                    Node::Lit(Cell::Bool(true))
                } else if name.to_uppercase() == "FALSE" {
                    Node::Lit(Cell::Bool(false))
                } else {
                    Node::Ref(name)
                }
            }
            _ => Node::Lit(simple_error("#VALUE!")),
        })
    }
    fn postfix(&mut self) -> Result<Node, ()> {
        let mut n = self.primary()?;
        while self.is(Kind::Op, "%") {
            self.p += 1;
            n = Node::Bin(
                "/".into(),
                Box::new(n),
                Box::new(Node::Lit(Cell::Number(100.0))),
            )
        }
        Ok(n)
    }
    fn expr(&mut self, min: u8) -> Result<Node, ()> {
        self.depth += 1;
        if self.depth > 256 {
            return Err(());
        }
        let result = self.expr_inner(min);
        self.depth -= 1;
        result
    }
    fn expr_inner(&mut self, min: u8) -> Result<Node, ()> {
        let mut left = self.postfix()?;
        while let Some(t) = self.tokens.get(self.p) {
            if t.kind != Kind::Op {
                break;
            }
            let op = t.text();
            let Some(p) = prec(&op) else { break };
            if p < min {
                break;
            }
            self.p += 1;
            let right = self.expr(if op == "^" { p } else { p + 1 })?;
            left = Node::Bin(op, Box::new(left), Box::new(right));
        }
        Ok(left)
    }
}
pub fn parse(source: &str) -> Result<Node, ()> {
    let tokens = lex(source, false).tokens;
    if tokens.len() > 1024 {
        return Err(());
    }
    Parser {
        tokens,
        p: 0,
        depth: 0,
    }
    .expr(0)
}
pub fn dependencies(node: &Node) -> Vec<String> {
    fn walk(n: &Node, out: &mut Vec<String>) {
        match n {
            Node::Ref(s) if !out.contains(s) => out.push(s.clone()),
            Node::Bin(_, a, b) => {
                walk(a, out);
                walk(b, out)
            }
            Node::Neg(n) => walk(n, out),
            Node::Call(_, args) => {
                for n in args {
                    walk(n, out)
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    walk(node, &mut out);
    out
}

/// The A1 qualifier scan is deliberately separate from the column grammar.
/// Quoted literals, bracketed column names and error constants never qualify.
pub fn sheet_qualifier(source: &str) -> Option<String> {
    if !source.contains('!') {
        return None;
    }
    let s: Vec<_> = source.encode_utf16().collect();
    let mut i = 0;
    let skip = |mut j: usize| {
        while j < s.len() && matches!(s[j], 9 | 10 | 13 | 32) {
            j += 1
        }
        j
    };
    while i < s.len() {
        let c = s[i];
        if c == 34 {
            let mut j = i + 1;
            while j < s.len() {
                if s[j] == 34 {
                    if s.get(j + 1) == Some(&34) {
                        j += 2;
                        continue;
                    }
                    j += 1;
                    break;
                }
                j += 1
            }
            i = j;
            continue;
        }
        if c == 91 {
            i = s[i + 1..]
                .iter()
                .position(|c| *c == 93)
                .map_or(s.len(), |p| i + p + 2);
            continue;
        }
        if c == 35 {
            let rest = text(&s[i..]).to_ascii_uppercase();
            if let Some(error) = ERRORS.iter().find(|e| rest.starts_with(**e)) {
                i += error.len();
                continue;
            }
        }
        if c == 39 {
            let mut j = i + 1;
            let mut name = Vec::new();
            let mut closed = false;
            while j < s.len() {
                if s[j] == 39 {
                    if s.get(j + 1) == Some(&39) {
                        name.push(39);
                        j += 2;
                        continue;
                    }
                    closed = true;
                    j += 1;
                    break;
                }
                name.push(s[j]);
                j += 1
            }
            if closed && s.get(skip(j)) == Some(&33) {
                return Some(text(&name));
            }
            i += 1;
            continue;
        }
        if digit(c) {
            while i < s.len() && word(s[i]) {
                i += 1
            }
            continue;
        }
        if alpha(c) || c == 36 || c == 95 {
            let start = i;
            while i < s.len() && (word(s[i]) || s[i] == 36) {
                i += 1
            }
            let k = skip(i);
            if s.get(k) == Some(&33) {
                let after = skip(k + 1);
                if s.get(after).is_some_and(|c| word(*c) || *c == 36) {
                    return Some(text(&s[start..i]));
                }
            }
            continue;
        }
        i += 1;
    }
    None
}

struct Syntax {
    tokens: Vec<Token>,
    p: usize,
    depth: usize,
}
impl Syntax {
    fn is(&self, kind: Kind, s: &str) -> bool {
        self.tokens
            .get(self.p)
            .is_some_and(|t| t.kind == kind && t.text() == s)
    }
    fn show(token: Option<&Token>) -> String {
        token.map_or(String::new(), |t| {
            if t.kind == Kind::Str {
                format!("\"{}\"", t.text())
            } else {
                t.text()
            }
        })
    }
    fn fail(&self, code: &str) -> Value {
        json!({"code":code,"near":if code=="incomplete"{Self::show(self.p.checked_sub(1).and_then(|i|self.tokens.get(i)))}else if code=="unclosed"{"(".into()}else{Self::show(self.tokens.get(self.p))}})
    }
    fn operand(&mut self) -> Result<(), Value> {
        self.depth += 1;
        if self.depth > 256 {
            return Err(json!({"compat":true}));
        }
        let r = self.operand_inner();
        self.depth -= 1;
        r
    }
    fn operand_inner(&mut self) -> Result<(), Value> {
        while self.is(Kind::Op, "-") || self.is(Kind::Op, "+") {
            self.p += 1
        }
        let t = self
            .tokens
            .get(self.p)
            .ok_or_else(|| self.fail("incomplete"))?;
        if matches!(t.kind, Kind::Num | Kind::Str) {
            self.p += 1
        } else if t.kind == Kind::Id {
            self.p += 1;
            if self.is(Kind::Punc, "(") {
                self.p += 1;
                if self.is(Kind::Punc, ")") {
                    self.p += 1
                } else {
                    loop {
                        if self.is(Kind::Punc, ",") || self.is(Kind::Punc, ")") {
                            return Err(self.fail("unexpected"));
                        }
                        self.expression()?;
                        if self.is(Kind::Punc, ",") {
                            self.p += 1;
                            continue;
                        }
                        if self.is(Kind::Punc, ")") {
                            self.p += 1;
                            break;
                        }
                        return Err(self.fail(if self.p >= self.tokens.len() {
                            "unclosed"
                        } else {
                            "unexpected"
                        }));
                    }
                }
            }
        } else if t.kind == Kind::Punc && t.text() == "(" {
            self.p += 1;
            self.expression()?;
            if self.is(Kind::Punc, ")") {
                self.p += 1
            } else {
                return Err(self.fail(if self.p >= self.tokens.len() {
                    "unclosed"
                } else {
                    "unexpected"
                }));
            }
        } else {
            return Err(self.fail("unexpected"));
        }
        while self.is(Kind::Op, "%") {
            self.p += 1
        }
        Ok(())
    }
    fn expression(&mut self) -> Result<(), Value> {
        self.operand()?;
        while self
            .tokens
            .get(self.p)
            .is_some_and(|t| t.kind == Kind::Op && prec(&t.text()).is_some())
        {
            self.p += 1;
            self.operand()?
        }
        Ok(())
    }
}
pub fn syntax_problem(source: &str) -> Value {
    let lexed = lex(source, false);
    if lexed.tokens.len() > 1024 {
        return json!({"compat":true});
    }
    if let Some(ch) = lexed.odd {
        return json!({"code":"unexpected","near":ch.wire()});
    }
    if lexed.tokens.is_empty() {
        return json!({"code":"incomplete","near":"="});
    }
    let mut p = Syntax {
        tokens: lexed.tokens,
        p: 0,
        depth: 0,
    };
    match p.expression() {
        Ok(()) if p.p == p.tokens.len() => Value::Null,
        Ok(()) => p.fail("unexpected"),
        Err(e) => e,
    }
}
struct FormulaSyntax<'a> {
    p: Syntax,
    known: &'a [String],
}
impl FormulaSyntax<'_> {
    fn primary(&mut self, after: Option<&str>) -> Result<(), Value> {
        self.p.depth += 1;
        if self.p.depth > 256 {
            return Err(json!({"compat":true}));
        }
        let r = self.primary_inner(after);
        self.p.depth -= 1;
        r
    }
    fn primary_inner(&mut self, after: Option<&str>) -> Result<(), Value> {
        let Some(t) = self.p.tokens.get(self.p.p).cloned() else {
            return Err(after.map_or(
                json!({"kind":"open"}),
                |a| json!({"kind":"operand","after":a}),
            ));
        };
        if matches!(t.kind, Kind::Num | Kind::Str) {
            self.p.p += 1;
            return Ok(());
        }
        if t.kind == Kind::Op {
            let op = t.text();
            if op == "-" || op == "+" {
                self.p.p += 1;
                return self.primary(Some(&op));
            }
            return Err(if self.p.p == 0 && op == "=" {
                json!({"kind":"leading-equals"})
            } else if let Some(a) = after {
                json!({"kind":"operand","after":a})
            } else {
                json!({"kind":"operand-before","op":op})
            });
        }
        if t.kind == Kind::Punc && t.text() == "(" {
            self.p.p += 1;
            if self.p.is(Kind::Punc, ")") {
                return Err(json!({"kind":"empty-parens"}));
            }
            self.expr(0, None)?;
            if self.p.is(Kind::Punc, ")") {
                self.p.p += 1;
                return Ok(());
            }
            return Err(self.p.tokens.get(self.p.p).map_or(
                json!({"kind":"open"}),
                |t| json!({"kind":"unexpected","text":Syntax::show(Some(t))}),
            ));
        }
        if t.kind == Kind::Punc {
            return Err(if let Some(a) = after {
                json!({"kind":"operand","after":a})
            } else if t.text() == ")" {
                json!({"kind":"close"})
            } else {
                json!({"kind":"unexpected","text":t.text()})
            });
        }
        self.p.p += 1;
        if !self.p.is(Kind::Punc, "(") {
            return Ok(());
        }
        let name = canonical(&t.text());
        if !self.known.contains(&name) {
            return Err(json!({"kind":"function","name":t.text()}));
        }
        self.p.p += 1;
        if self.p.is(Kind::Punc, ")") {
            self.p.p += 1;
            return Ok(());
        }
        loop {
            if self.p.is(Kind::Punc, ",") || self.p.is(Kind::Punc, ")") {
                return Err(json!({"kind":"arg","fn":name}));
            }
            self.expr(0, None)?;
            if self.p.is(Kind::Punc, ",") {
                self.p.p += 1;
                continue;
            }
            if self.p.is(Kind::Punc, ")") {
                self.p.p += 1;
                return Ok(());
            }
            return Err(self.p.tokens.get(self.p.p).map_or(
                json!({"kind":"open"}),
                |t| json!({"kind":"unexpected","text":Syntax::show(Some(t))}),
            ));
        }
    }
    fn expr(&mut self, min: u8, after: Option<&str>) -> Result<(), Value> {
        self.p.depth += 1;
        if self.p.depth > 256 {
            return Err(json!({"compat":true}));
        }
        let result = self.expr_inner(min, after);
        self.p.depth -= 1;
        result
    }
    fn expr_inner(&mut self, min: u8, after: Option<&str>) -> Result<(), Value> {
        self.primary(after)?;
        loop {
            let Some(t) = self.p.tokens.get(self.p.p) else {
                return Ok(());
            };
            if t.kind != Kind::Op {
                return Ok(());
            }
            let op = t.text();
            let Some(pr) = prec(&op) else { return Ok(()) };
            if pr < min {
                return Ok(());
            }
            self.p.p += 1;
            self.expr(if op == "^" { pr } else { pr + 1 }, Some(&op))?
        }
    }
}
pub fn formula_syntax(source: &str, known: &[String]) -> Value {
    if source.trim().is_empty() {
        return Value::Null;
    }
    if let Some(sheet) = sheet_qualifier(source) {
        return json!({"kind":"sheet","sheet":sheet});
    }
    let l = lex(source, true);
    if l.tokens.len() > 1024 {
        return json!({"compat":true});
    }
    if let Some(e) = l.strict {
        return e;
    }
    if l.tokens.is_empty() {
        return Value::Null;
    }
    let mut p = FormulaSyntax {
        p: Syntax {
            tokens: l.tokens,
            p: 0,
            depth: 0,
        },
        known,
    };
    match p.expr(0, None) {
        Ok(()) if p.p.p == p.p.tokens.len() => Value::Null,
        Ok(()) => {
            let t = p.p.tokens.get(p.p.p).unwrap();
            if t.kind == Kind::Punc && t.text() == ")" {
                json!({"kind":"close"})
            } else {
                json!({"kind":"unexpected","text":Syntax::show(Some(t))})
            }
        }
        Err(e) => e,
    }
}
