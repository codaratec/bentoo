// SPDX-License-Identifier: MIT
use super::*;

#[derive(Clone)]
struct Tok {
    kind: &'static str,
    value: Js,
}
impl Tok {
    fn new(kind: &'static str, value: Js) -> Self {
        Self { kind, value }
    }
    fn value(&self) -> Value {
        if matches!(self.kind, "ch" | "cmd") {
            json!({"t":self.kind,"v":self.value})
        } else {
            json!({"t":self.kind})
        }
    }
    fn is(&self, kind: &str, value: &str) -> bool {
        self.kind == kind && self.value == u(value)
    }
}
fn whitespace(c: u16) -> bool {
    matches!(c,9..=13|32|160|5760|8192..=8202|8232|8233|8239|8287|12288|65279)
}
fn tokens(source: &[u16]) -> Vec<Tok> {
    let s = &source[..source.len().min(MAX_SOURCE)];
    let mut out = vec![];
    let mut i = 0;
    while i < s.len() {
        let c = s[i];
        if c == 92 {
            if i + 1 == s.len() {
                out.push(Tok::new("ch", vec![92]));
                i += 1;
                continue;
            }
            let mut end = i + 1;
            while end < s.len() && s[end] <= 127 && (s[end] as u8).is_ascii_alphabetic() {
                end += 1;
            }
            if end > i + 1 {
                out.push(Tok::new("cmd", s[i + 1..end].to_vec()));
                i = end;
                continue;
            }
            out.push(if s[i + 1] == 92 {
                Tok::new("nl", vec![])
            } else {
                Tok::new("cmd", vec![s[i + 1]])
            });
            i += 2;
            continue;
        }
        let kind = match c {
            123 => "open",
            125 => "close",
            94 => "sup",
            95 => "sub",
            38 => "amp",
            _ if whitespace(c) => "ws",
            _ => "ch",
        };
        out.push(Tok::new(kind, if kind == "ch" { vec![c] } else { vec![] }));
        i += 1;
    }
    out.push(Tok::new("eof", vec![]));
    out
}
pub(super) fn lex(source: &[u16]) -> Vec<Value> {
    tokens(source).iter().map(Tok::value).collect()
}
enum Fault {
    Legacy,
    Compatibility(&'static str),
}
type PResult<T> = std::result::Result<T, Fault>;
struct Parser {
    toks: Vec<Tok>,
    i: usize,
    depth: usize,
    made: usize,
    calls: usize,
    errors: Vec<Js>,
}
impl Parser {
    fn peek(&mut self) -> PResult<Tok> {
        while self.toks.get(self.i).is_some_and(|t| t.kind == "ws") {
            self.i += 1;
        }
        self.toks.get(self.i).cloned().ok_or(Fault::Legacy)
    }
    fn next(&mut self) -> PResult<Tok> {
        let t = self.peek()?;
        self.i += 1;
        Ok(t)
    }
    fn error(&mut self, s: Js) {
        self.errors.push(s);
    }
    fn fail(&mut self, s: Js, msg: &str) -> Value {
        if self.errors.len() < 20 {
            self.error(concat(&[&u(msg), &u(": "), &s]));
        }
        json!({"k":"err","s":s,"msg":u(msg)})
    }
    fn budget(&mut self) -> bool {
        self.made += 1;
        self.made <= MAX_NODES
    }
    fn parse(&mut self) -> PResult<Value> {
        let mut body = self.list(|t| t.kind == "eof")?;
        if self.peek()?.kind != "eof" {
            while self.peek()?.kind != "eof" {
                let t = self.next()?;
                if t.kind == "close" {
                    body.push(self.fail(u("}"), "unmatched brace"));
                }
            }
        }
        Ok(row(body))
    }
    fn list(&mut self, stop: impl Fn(&Tok) -> bool) -> PResult<Vec<Value>> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            self.depth -= 1;
            return Ok(vec![self.fail(u("…"), "nested too deeply")]);
        }
        let mut out = vec![];
        loop {
            let t = self.peek()?;
            if t.kind == "eof" || stop(&t) {
                break;
            }
            if !self.budget() {
                out.push(self.fail(u("…"), "formula too large"));
                break;
            }
            if let Some(n) = self.atom()? {
                out.push(self.scripts(n)?);
            }
        }
        self.depth -= 1;
        Ok(out)
    }
    fn scripts(&mut self, base: Value) -> PResult<Value> {
        let (mut sup, mut sub) = (None, None);
        let mut any = false;
        loop {
            let t = self.peek()?;
            if t.is("ch", "'") {
                self.next()?;
                let mut ch = u("′");
                while self.peek()?.is("ch", "'") {
                    self.next()?;
                    ch.extend(u("′"));
                }
                let prime = json!({"k":"atom","ch":ch,"cls":"ord"});
                sup = Some(if let Some(sup) = sup {
                    ast_depth_within(&sup, 94).map_err(Fault::Compatibility)?;
                    row(vec![sup, prime])
                } else {
                    prime
                });
                any = true;
                continue;
            }
            if t.kind != "sup" && t.kind != "sub" {
                break;
            }
            self.next()?;
            let arg = self.arg()?;
            if t.kind == "sup" {
                if sup.is_some() {
                    self.error(u("two superscripts on one base"));
                }
                sup = Some(arg);
            } else {
                if sub.is_some() {
                    self.error(u("two subscripts on one base"));
                }
                sub = Some(arg);
            }
            any = true;
        }
        if any {
            ast_depth_within(&base, 95).map_err(Fault::Compatibility)?;
            if let Some(sup) = &sup {
                ast_depth_within(sup, 95).map_err(Fault::Compatibility)?;
            }
            if let Some(sub) = &sub {
                ast_depth_within(sub, 95).map_err(Fault::Compatibility)?;
            }
        }
        Ok(if any {
            json!({"k":"script","base":base,"sup":sup.unwrap_or_else(undef),"sub":sub.unwrap_or_else(undef)})
        } else {
            base
        })
    }
    fn arg(&mut self) -> PResult<Value> {
        let t = self.peek()?;
        if t.kind == "open" {
            self.next()?;
            let body = self.list(|t| t.kind == "close")?;
            if self.peek()?.kind == "close" {
                self.next()?;
            } else {
                self.error(u("missing }"));
            }
            return Ok(row(body));
        }
        if matches!(t.kind, "eof" | "close") {
            return Ok(self.fail(vec![], "missing argument"));
        }
        Ok(self
            .atom()?
            .unwrap_or_else(|| self.fail(vec![], "missing argument")))
    }
    fn opt_arg(&mut self) -> PResult<Option<Value>> {
        if !self.peek()?.is("ch", "[") {
            return Ok(None);
        }
        self.next()?;
        let body = self.list(|t| t.is("ch", "]"))?;
        if self.peek()?.kind == "ch" {
            self.next()?;
        }
        Ok(Some(row(body)))
    }
    fn raw_group(&mut self) -> PResult<Js> {
        if self.peek()?.kind != "open" {
            let t = self.next()?;
            return Ok(if matches!(t.kind, "ch" | "cmd") {
                t.value
            } else {
                vec![]
            });
        }
        self.next()?;
        let mut out = vec![];
        let mut depth = 1;
        loop {
            let t = self
                .toks
                .get(self.i)
                .cloned()
                .unwrap_or(Tok::new("eof", vec![]));
            self.i += 1;
            match t.kind {
                "eof" => {
                    self.error(u("missing }"));
                    break;
                }
                "open" => {
                    depth += 1;
                    out.push(123);
                }
                "close" => {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                    out.push(125);
                }
                "cmd" => {
                    out.push(92);
                    out.extend(t.value);
                }
                "ch" => out.extend(t.value),
                "ws" | "nl" => out.push(32),
                "sup" => out.push(94),
                "sub" => out.push(95),
                "amp" => out.push(38),
                _ => {}
            }
        }
        Ok(out)
    }
    fn atom(&mut self) -> PResult<Option<Value>> {
        self.calls += 1;
        if self.calls > 48 {
            return Err(Fault::Compatibility("math recursion budget exceeded"));
        }
        let t = self.next()?;
        let out = match t.kind {
            "open" => {
                let body = self.list(|t| t.kind == "close")?;
                if self.peek()?.kind == "close" {
                    self.next()?;
                } else {
                    self.error(u("missing }"));
                }
                Some(row(body))
            }
            "close" => Some(self.fail(u("}"), "unmatched brace")),
            "ws" | "nl" | "amp" => None,
            "sup" | "sub" => {
                self.i -= 1;
                Some(self.scripts(row(vec![]))?)
            }
            "ch" => Some(self.char_atom(t.value)),
            "cmd" => Some(self.command(t.value)?),
            _ => None,
        };
        self.calls -= 1;
        Ok(out)
    }
    fn char_atom(&self, c: Js) -> Value {
        if let Some(s) = ascii(&c).and_then(|s| table("CHAR_CLASS", &s)) {
            return json!({"k":"atom","ch":u(s["ch"].as_str().unwrap()),"cls":s["cls"]});
        }
        let mut node = json!({"k":"atom","ch":c,"cls":"ord"});
        if c.len() == 1 && matches!(c[0], 48..=57) {
            node["variant"] = json!("up");
        } else if c.len() == 1 && c[0] <= 127 && (c[0] as u8).is_ascii_alphabetic() {
            node["variant"] = json!("italic");
        }
        node
    }
    fn delim(&mut self) -> PResult<Js> {
        let t = self.next()?;
        if matches!(t.kind, "ch" | "cmd") {
            let key = if t.kind == "cmd" {
                concat(&[&u("\\"), &t.value])
            } else {
                t.value.clone()
            };
            if let Ok(s) = String::from_utf16(&key) {
                if prototype(&s) {
                    return Err(Fault::Compatibility("legacy prototype delimiter"));
                }
                if let Some(s) = table_text("DELIMS", &s) {
                    return Ok(s);
                }
            }
            self.error(concat(&[&u("not a delimiter: "), &key]));
            return Ok(vec![]);
        }
        if t.kind == "open" {
            return Ok(u("{"));
        }
        if t.kind == "close" {
            return Ok(u("}"));
        }
        self.error(u("missing delimiter"));
        Ok(vec![])
    }
    fn command(&mut self, name: Js) -> PResult<Value> {
        let n = ascii(&name).unwrap_or_default();
        if prototype(&n) {
            return Err(Fault::Compatibility("legacy prototype command"));
        }
        if matches!(n.as_str(), "frac" | "dfrac" | "tfrac" | "cfrac") {
            let a = self.arg()?;
            let b = self.arg()?;
            let mut v = json!({"k":"frac","num":a,"den":b,"bar":true});
            if n == "dfrac" || n == "cfrac" {
                v["style"] = json!("D");
            } else if n == "tfrac" {
                v["style"] = json!("T");
            }
            return Ok(v);
        }
        if n == "binom" || n == "choose" {
            let a = self.arg()?;
            let b = self.arg()?;
            return Ok(
                json!({"k":"frac","num":a,"den":b,"bar":false,"left":u("("),"right":u(")")}),
            );
        }
        if n == "sqrt" {
            let index = self.opt_arg()?;
            let mut v = json!({"k":"sqrt","body":self.arg()?});
            if let Some(ix) = index {
                v["index"] = ix;
            }
            return Ok(v);
        }
        if n == "overline" || n == "underline" {
            return Ok(json!({"k":"bar","body":self.arg()?,"under":n=="underline"}));
        }
        if n == "left" {
            let left = self.delim()?;
            let body =
                row(self
                    .list(|t| t.kind == "cmd" && (t.value == u("right") || t.value == u("end")))?);
            let right = if self.peek()?.is("cmd", "right") {
                self.next()?;
                self.delim()?
            } else {
                self.error(u("\\left with no \\right"));
                vec![]
            };
            return Ok(json!({"k":"fence","left":left,"right":right,"body":body}));
        }
        if n == "right" {
            return Ok(self.fail(u("\\right"), "no \\left for this"));
        }
        if matches!(
            n.as_str(),
            "big" | "Big" | "bigg" | "Bigg" | "bigl" | "bigr" | "Bigl" | "Bigr"
        ) {
            return Ok(
                json!({"k":"atom","ch":self.delim()?,"cls":if n.ends_with('r'){"close"}else{"open"}}),
            );
        }
        if n == "begin" {
            return self.env();
        }
        if n == "end" {
            self.raw_group()?;
            return Ok(self.fail(u("\\end"), "no \\begin for this"));
        }
        if matches!(n.as_str(), "text" | "textrm" | "mbox" | "textnormal") {
            return Ok(json!({"k":"text","s":self.raw_group()?}));
        }
        if table("ALPHABETS", &n).is_some() {
            return Ok(json!({"k":"font","alphabet":n,"body":self.arg()?}));
        }
        let font = match n.as_str() {
            "mathrm" | "operatorname" => Some("up"),
            "mathbf" => Some("bold"),
            "boldsymbol" => Some("bolditalic"),
            "mathit" => Some("italic"),
            "mathsf" => Some("sans"),
            "mathtt" => Some("mono"),
            _ => None,
        };
        if let Some(font) = font {
            return Ok(json!({"k":"font","variant":font,"body":self.arg()?}));
        }
        let style = match n.as_str() {
            "displaystyle" => Some("D"),
            "textstyle" => Some("T"),
            "scriptstyle" => Some("S"),
            "scriptscriptstyle" => Some("SS"),
            _ => None,
        };
        if let Some(style) = style {
            return Ok(
                json!({"k":"style","style":style,"body":row(self.list(|t|t.kind=="close"||t.kind=="eof")?)}),
            );
        }
        if let Some(ch) = table_text("ACCENTS", &n) {
            return Ok(json!({"k":"accent","ch":ch,"body":self.arg()?}));
        }
        if let Some(em) = table("SPACES", &n) {
            return Ok(json!({"k":"space","em":em}));
        }
        if let Some(ch) = table_text("BIG_OPS", &n) {
            return Ok(json!({"k":"op","ch":ch,"cls":"op","limits":true,"big":true}));
        }
        if let Some(ch) = table_text("INT_OPS", &n) {
            return Ok(json!({"k":"op","ch":ch,"cls":"op","limits":false,"big":true}));
        }
        if let Some(limits) = table("NAMED_OPS", &n) {
            return Ok(
                json!({"k":"op","ch":name,"cls":"op","limits":limits,"big":false,"name":u(&n)}),
            );
        }
        if matches!(n.as_str(), "limits" | "nolimits" | "mathop") {
            return Ok(row(vec![]));
        }
        for (table_name, variant) in [("GREEK_LOWER", "italic"), ("GREEK_UPPER", "up")] {
            if let Some(ch) = table_text(table_name, &n) {
                return Ok(json!({"k":"atom","ch":ch,"cls":"ord","variant":variant}));
            }
        }
        if let Some(sym) = table("SYMBOLS", &n).or_else(|| table("ESCAPED", &n)) {
            return Ok(json!({"k":"atom","ch":u(sym["ch"].as_str().unwrap()),"cls":sym["cls"]}));
        }
        Ok(self.fail(concat(&[&u("\\"), &name]), "unknown command"))
    }
    fn env(&mut self) -> PResult<Value> {
        let raw = self.raw_group()?;
        let name = ascii(&raw).unwrap_or_default();
        if prototype(&name) {
            return Err(Fault::Compatibility("legacy prototype environment"));
        }
        let spec = match name.as_str() {
            "matrix" | "array" => ("", "", "c"),
            "pmatrix" => ("(", ")", "c"),
            "bmatrix" => ("[", "]", "c"),
            "Bmatrix" => ("{", "}", "c"),
            "vmatrix" => ("|", "|", "c"),
            "Vmatrix" => ("‖", "‖", "c"),
            "cases" => ("{", "", "l"),
            "aligned" => ("", "", "l"),
            _ => {
                loop {
                    let t = self.next()?;
                    if t.kind == "eof" {
                        break;
                    }
                    if t.is("cmd", "end") {
                        self.raw_group()?;
                        break;
                    }
                }
                return Ok(self.fail(
                    concat(&[&u("\\begin{"), &raw, &u("}")]),
                    "unsupported environment",
                ));
            }
        };
        if name == "array" && self.peek()?.kind == "open" {
            self.raw_group()?;
        }
        let (mut rows, mut cells, mut body) = (vec![], vec![], vec![]);
        loop {
            let t = self.peek()?;
            if t.kind == "eof" {
                self.error(concat(&[&u("missing \\end{"), &raw, &u("}")]));
                break;
            }
            if t.is("cmd", "end") {
                self.next()?;
                self.raw_group()?;
                break;
            }
            if t.kind == "amp" {
                self.next()?;
                cells.push(row(std::mem::take(&mut body)));
                continue;
            }
            if t.kind == "nl" {
                self.next()?;
                cells.push(row(std::mem::take(&mut body)));
                rows.push(std::mem::take(&mut cells));
                continue;
            }
            if !self.budget() {
                body.push(self.fail(u("…"), "formula too large"));
                break;
            }
            if let Some(n) = self.atom()? {
                body.push(self.scripts(n)?);
            }
        }
        if !body.is_empty() || !cells.is_empty() {
            cells.push(row(body));
            rows.push(cells);
        }
        Ok(json!({"k":"matrix","rows":rows,"left":u(spec.0),"right":u(spec.1),"align":spec.2}))
    }
}
pub(super) fn parse(source: &[u16], error_t: &[u16]) -> Result<Value> {
    let mut p = Parser {
        toks: tokens(source),
        i: 0,
        depth: 0,
        made: 0,
        calls: 0,
        errors: vec![],
    };
    let root = match p.parse() {
        Ok(root) => root,
        Err(Fault::Legacy) => {
            json!({"k":"err","s":source[..source.len().min(80)].to_vec(),"msg":error_t})
        }
        Err(Fault::Compatibility(e)) => return Err(e),
    };
    ast_depth_within(&root, 96)?;
    Ok(json!({"root":root,"errors":p.errors}))
}
