// SPDX-License-Identifier: MIT
//! Notes arithmetic, units, dates, definitions and reading-order context.
//! The host supplies only ECMAScript pow/Date/number spelling and ICU primitives.
use serde_json::{json, Value};

const MAX_CONTEXT: usize = 4096;
const MAX_LINES: usize = 512;
fn ws(c: char) -> bool {
    matches!(c, '\u{0009}'..='\u{000d}' | ' ' | '\u{00a0}' | '\u{1680}' | '\u{2000}'..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}')
}
fn trim(s: &str) -> &str {
    s.trim_matches(ws)
}
fn asks(s: &str) -> bool {
    s.trim_end_matches(ws).ends_with('=')
}
fn number(v: &Value) -> Option<f64> {
    v.as_f64().or_else(|| match v.as_str()? {
        "NaN" => Some(f64::NAN),
        "Infinity" => Some(f64::INFINITY),
        "-Infinity" => Some(f64::NEG_INFINITY),
        "-0" => Some(-0.0),
        _ => None,
    })
}
fn wire(n: f64) -> Value {
    if n.is_nan() {
        json!("NaN")
    } else if n == f64::INFINITY {
        json!("Infinity")
    } else if n == f64::NEG_INFINITY {
        json!("-Infinity")
    } else if n == 0.0 && n.is_sign_negative() {
        json!("-0")
    } else if n.fract() == 0.0 && n.abs() <= 9007199254740991.0 {
        json!(n as i64)
    } else {
        json!(n)
    }
}
#[derive(Clone, Debug)]
struct Val {
    n: f64,
    u: Option<String>,
    has_u: bool,
    date: Option<bool>,
    clock: Option<bool>,
}
impl Val {
    fn n(n: f64) -> Self {
        Self {
            n,
            u: None,
            has_u: false,
            date: None,
            clock: None,
        }
    }
    fn unit(n: f64, u: Option<&str>) -> Self {
        Self {
            u: u.map(str::to_owned),
            has_u: true,
            ..Self::n(n)
        }
    }
    fn date(n: f64) -> Self {
        Self {
            date: Some(true),
            ..Self::n(n)
        }
    }
    fn clock(n: f64) -> Self {
        Self {
            clock: Some(true),
            ..Self::unit(n, Some("s"))
        }
    }
    fn read(v: &Value) -> Option<Self> {
        Some(Self {
            n: number(&v["n"])?,
            u: v["u"].as_str().map(str::to_owned),
            has_u: v.get("u").is_some(),
            date: v["date"].as_bool(),
            clock: v["clock"].as_bool(),
        })
    }
    fn value(&self) -> Value {
        let mut out = json!({"n":wire(self.n)});
        if self.has_u {
            out["u"] = self.u.as_ref().map_or(Value::Null, |s| json!(s));
        }
        if let Some(b) = self.date {
            out["date"] = json!(b);
        }
        if let Some(b) = self.clock {
            out["clock"] = json!(b);
        }
        out
    }
    fn is_date(&self) -> bool {
        self.date == Some(true)
    }
    fn is_clock(&self) -> bool {
        self.clock == Some(true)
    }
}
#[derive(Clone)]
struct Ctx {
    vars: Vec<(String, Val)>,
    above: Vec<f64>,
    today: Option<String>,
}
impl Ctx {
    fn read(v: &Value) -> Option<Self> {
        let mut vars = Vec::new();
        if let Some(entries) = v["vars"].as_array() {
            if entries.len() > MAX_CONTEXT {
                return None;
            }
            for pair in entries {
                vars.push((pair[0].as_str()?.to_owned(), Val::read(&pair[1])?));
            }
        }
        let above = if let Some(a) = v["above"].as_array() {
            if a.len() > MAX_CONTEXT {
                return None;
            }
            a.iter().map(number).collect::<Option<Vec<_>>>()?
        } else {
            vec![]
        };
        Some(Self {
            vars,
            above,
            today: v["today"].as_str().map(str::to_owned),
        })
    }
    fn value(&self) -> Value {
        json!({"vars":self.vars.iter().map(|(s,v)|json!([s,v.value()])).collect::<Vec<_>>(),"above":self.above.iter().map(|n|wire(*n)).collect::<Vec<_>>(),"today":self.today})
    }
}
struct Host<'a> {
    tape: &'a [Value],
    i: usize,
    need: Option<Value>,
    invalid: bool,
}
fn same(a: &Value, b: &Value) -> bool {
    if a.is_number() && b.is_number() {
        return a.as_f64() == b.as_f64();
    }
    match (a, b) {
        (Value::Object(a), Value::Object(b)) => {
            a.len() == b.len() && a.iter().all(|(k, v)| b.get(k).is_some_and(|w| same(v, w)))
        }
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(v, w)| same(v, w))
        }
        _ => a == b,
    }
}
impl Host<'_> {
    fn get(&mut self, query: Value) -> Option<Value> {
        if self.need.is_some() || self.invalid {
            return None;
        }
        match self.tape.get(self.i) {
            Some(v) if same(&v["q"], &query) => {
                self.i += 1;
                Some(v["v"].clone())
            }
            Some(_) => {
                self.invalid = true;
                None
            }
            None => {
                self.need = Some(query);
                None
            }
        }
    }
    fn date(&mut self, s: &str) -> Option<f64> {
        let b = s.as_bytes();
        if b.len() != 10
            || b[4] != b'-'
            || b[7] != b'-'
            || !b
                .iter()
                .enumerate()
                .all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit())
        {
            return None;
        }
        self.get(json!({"kind":"date","s":s}))
            .and_then(|v| number(&v))
    }
}
#[derive(Clone, Copy)]
struct Unit {
    base: &'static str,
    k: f64,
    off: f64,
}
fn unit(k: &str) -> Option<Unit> {
    let (base, k, off) = match k {
        "mm" => ("m", 0.001, 0.0),
        "cm" => ("m", 0.01, 0.0),
        "m" => ("m", 1.0, 0.0),
        "km" => ("m", 1000.0, 0.0),
        "inch" => ("m", 0.0254, 0.0),
        "ft" => ("m", 0.3048, 0.0),
        "yd" => ("m", 0.9144, 0.0),
        "mi" => ("m", 1609.344, 0.0),
        "mg" => ("g", 0.001, 0.0),
        "g" => ("g", 1.0, 0.0),
        "kg" => ("g", 1000.0, 0.0),
        "t" => ("g", 1e6, 0.0),
        "oz" => ("g", 28.349523125, 0.0),
        "lb" => ("g", 453.59237, 0.0),
        "byte" => ("byte", 1.0, 0.0),
        "kb" => ("byte", 1024.0, 0.0),
        "mb" => ("byte", 1048576.0, 0.0),
        "gb" => ("byte", 1073741824.0, 0.0),
        "tb" => ("byte", 1099511627776.0, 0.0),
        "ms" => ("s", 0.001, 0.0),
        "s" => ("s", 1.0, 0.0),
        "min" => ("s", 60.0, 0.0),
        "h" => ("s", 3600.0, 0.0),
        "day" => ("s", 86400.0, 0.0),
        "week" => ("s", 604800.0, 0.0),
        "c" => ("c", 1.0, 0.0),
        "f" => ("c", 5.0 / 9.0, -32.0),
        "k" => ("c", 1.0, -273.15),
        _ => return None,
    };
    Some(Unit { base, k, off })
}
fn canon(s: &str) -> Option<&str> {
    let k = match s {
        "millimetre" | "millimeter" => "mm",
        "centimetre" | "centimeter" => "cm",
        "metre" | "meter" | "metres" | "meters" => "m",
        "kilometre" | "kilometer" | "kilometres" | "kilometers" => "km",
        "in" | "inches" => "inch",
        "foot" | "feet" => "ft",
        "yard" | "yards" => "yd",
        "mile" | "miles" => "mi",
        "gram" | "grams" => "g",
        "kilogram" | "kilograms" | "kilo" | "kilos" => "kg",
        "tonne" | "tonnes" => "t",
        "ounce" | "ounces" => "oz",
        "pound" | "pounds" | "lbs" => "lb",
        "b" | "bytes" => "byte",
        "kib" => "kb",
        "mib" => "mb",
        "gib" => "gb",
        "tib" => "tb",
        "sec" | "secs" | "second" | "seconds" => "s",
        "minute" | "minutes" | "mins" => "min",
        "hour" | "hours" | "hr" | "hrs" => "h",
        "d" | "days" => "day",
        "wk" | "weeks" | "w" => "week",
        "celsius" | "centigrade" => "c",
        "fahrenheit" => "f",
        "kelvin" => "k",
        _ => s,
    };
    unit(k).map(|_| k)
}
fn base(v: &Val) -> f64 {
    let u = unit(v.u.as_deref().unwrap_or("")).unwrap();
    (v.n + u.off) * u.k
}
fn from_base(n: f64, to: &str) -> f64 {
    let u = unit(to).unwrap();
    n / u.k - u.off
}
#[derive(Clone)]
enum Tok {
    N(f64),
    W(String),
    O(char),
    D(f64),
}
fn lex(s: &str, host: &mut Host<'_>) -> Option<Vec<Tok>> {
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    let mut out = vec![];
    while i < chars.len() {
        let c = chars[i];
        if matches!(c, ' ' | '\t' | '\u{a0}') {
            i += 1;
            continue;
        }
        if c.is_ascii_digit() && i + 10 <= chars.len() {
            let part: String = chars[i..i + 10].iter().collect();
            let b = part.as_bytes();
            if b.len() == 10
                && b[4] == b'-'
                && b[7] == b'-'
                && b.iter()
                    .enumerate()
                    .all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit())
            {
                out.push(Tok::D(host.date(&part)?));
                i += 10;
                continue;
            }
        }
        if c.is_ascii_digit() || c == '.' {
            let mut seen = String::new();
            while i < chars.len() && (chars[i].is_ascii_digit() || ".,_".contains(chars[i])) {
                if chars[i] == ',' && !chars.get(i + 1).is_some_and(char::is_ascii_digit) {
                    break;
                }
                if !matches!(chars[i], ',' | '_') {
                    seen.push(chars[i]);
                }
                i += 1;
            }
            let n = seen.parse::<f64>().ok()?;
            if !n.is_finite() {
                return None;
            }
            out.push(Tok::N(n));
            continue;
        }
        if c.is_ascii_alphabetic() || "_$£€".contains(c) {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_alphanumeric() || "_$£€".contains(chars[i]))
            {
                i += 1;
            }
            out.push(Tok::W(chars[start..i].iter().collect()));
            continue;
        }
        if "+-*/^()%:".contains(c) {
            out.push(Tok::O(c));
            i += 1;
            continue;
        }
        return None;
    }
    Some(out)
}
struct Parser<'a, 'b> {
    toks: Vec<Tok>,
    i: usize,
    ctx: &'a Ctx,
    host: &'a mut Host<'b>,
}
impl Parser<'_, '_> {
    fn op(&mut self, c: char) -> bool {
        if matches!(self.toks.get(self.i),Some(Tok::O(v)) if *v==c) {
            self.i += 1;
            true
        } else {
            false
        }
    }
    fn word(&self) -> Option<String> {
        match self.toks.get(self.i) {
            Some(Tok::W(s)) => Some(s.to_ascii_lowercase()),
            _ => None,
        }
    }
    fn kw(&mut self, words: &[&str]) -> bool {
        if self.word().is_some_and(|s| words.contains(&s.as_str())) {
            self.i += 1;
            true
        } else {
            false
        }
    }
    fn expr(&mut self) -> Option<Val> {
        let mut a = self.term()?;
        loop {
            let plus = self.op('+');
            let minus = !plus && self.op('-');
            if !plus && !minus {
                return Some(a);
            }
            let b = self.term()?;
            let sign = if plus { 1.0 } else { -1.0 };
            if b.u.as_deref() == Some("%") {
                a.n *= 1.0 + sign * b.n / 100.0;
            } else {
                a = self.add(a, b, sign)?;
            }
        }
    }
    fn add(&mut self, a: Val, b: Val, sign: f64) -> Option<Val> {
        if a.is_clock() && b.is_clock() {
            return if sign > 0.0 {
                None
            } else {
                Some(Val::unit((a.n - b.n) / 3600.0, Some("h")))
            };
        }
        if a.is_clock() {
            if unit(b.u.as_deref().unwrap_or(""))?.base != "s" {
                return None;
            }
            return Some(Val::clock(
                ((a.n + sign * base(&b)) % 86400.0 + 86400.0) % 86400.0,
            ));
        }
        if b.is_clock() {
            return None;
        }
        if a.is_date() && b.is_date() {
            return if sign > 0.0 {
                None
            } else {
                Some(Val::unit(a.n - b.n, Some("day")))
            };
        }
        if a.is_date() {
            if unit(b.u.as_deref().unwrap_or(""))?.base != "s" {
                return None;
            }
            return Some(Val::date(a.n + sign * base(&b) / 86400.0));
        }
        if b.is_date() {
            return None;
        }
        let ua = a.u.as_deref().filter(|s| !s.is_empty());
        let ub = b.u.as_deref().filter(|s| !s.is_empty());
        if let (Some(ua), Some(ub)) = (ua, ub) {
            if unit(ua).map(|u| u.base) != unit(ub).map(|u| u.base) {
                return None;
            }
            if unit(ua).is_none() {
                self.host.invalid = true;
                return None;
            }
            return Some(Val::unit(
                from_base(base(&a) + sign * base(&b), ua),
                Some(ua),
            ));
        }
        if ua.is_some() || ub.is_some() {
            return Some(Val::unit(
                a.n + sign * b.n,
                a.u.as_deref().or(b.u.as_deref()),
            ));
        }
        Some(Val::n(a.n + sign * b.n))
    }
    fn term(&mut self) -> Option<Val> {
        let mut a = self.pow()?;
        loop {
            let mul = self.op('*');
            let div = !mul && self.op('/');
            if !mul && !div {
                return Some(a);
            }
            let b = self.pow()?;
            if a.is_date() || b.is_date() {
                return None;
            }
            if b.u.as_deref() == Some("%") {
                a.n = if mul {
                    a.n * b.n / 100.0
                } else {
                    a.n / (b.n / 100.0)
                };
                continue;
            }
            if div && b.n == 0.0 {
                return None;
            }
            a = Val::unit(
                if mul { a.n * b.n } else { a.n / b.n },
                a.u.as_deref().or(if mul { b.u.as_deref() } else { None }),
            );
        }
    }
    fn pow(&mut self) -> Option<Val> {
        let a = self.unary()?;
        if self.op('^') {
            let b = self.unary()?;
            if a.is_date() || b.is_date() {
                return None;
            }
            let n = number(
                &self
                    .host
                    .get(json!({"kind":"pow","a":wire(a.n),"b":wire(b.n)}))?,
            )?;
            Some(Val::unit(n, a.u.as_deref()))
        } else {
            Some(a)
        }
    }
    fn unary(&mut self) -> Option<Val> {
        if self.op('-') {
            let mut v = self.unary()?;
            if v.is_date() {
                None
            } else {
                v.n = -v.n;
                Some(v)
            }
        } else if self.op('+') {
            self.unary()
        } else {
            self.atom()
        }
    }
    fn atom(&mut self) -> Option<Val> {
        let start = self.i;
        let a = self.primary()?;
        if a.u.as_deref() == Some("%") && self.kw(&["of"]) {
            let b = self.expr()?;
            return if b.is_date() {
                None
            } else {
                Some(Val::unit(b.n * a.n / 100.0, b.u.as_deref()))
            };
        }
        if self.kw(&["in", "to", "as"]) {
            let w = self.word();
            let to = w.as_deref().and_then(canon);
            if to.is_none() || a.u.as_deref().is_none_or(str::is_empty) || a.is_date() {
                self.i = start;
                return None;
            }
            let to = to?;
            let Some(from) = unit(a.u.as_deref()?) else {
                self.host.invalid = true;
                return None;
            };
            if unit(to)?.base != from.base {
                return None;
            }
            self.i += 1;
            return Some(Val::unit(from_base(base(&a), to), Some(to)));
        }
        Some(a)
    }
    fn primary(&mut self) -> Option<Val> {
        if self.op('(') {
            let v = self.expr()?;
            return if self.op(')') { Some(v) } else { None };
        }
        match self.toks.get(self.i)?.clone() {
            Tok::D(n) => {
                self.i += 1;
                Some(Val::date(n))
            }
            Tok::N(n) => {
                self.i += 1;
                if self.op(':') {
                    if let Some(Tok::N(m)) = self.toks.get(self.i) {
                        if *m > 59.0 {
                            return None;
                        }
                        let m = *m;
                        self.i += 1;
                        return Some(Val::clock(n * 3600.0 + m * 60.0));
                    }
                    return None;
                }
                if self.op('%') {
                    return Some(Val::unit(n, Some("%")));
                }
                if let Some(w) = self.word() {
                    if let Some(u) = canon(&w) {
                        self.i += 1;
                        return Some(Val::unit(n, Some(u)));
                    }
                }
                Some(Val::n(n))
            }
            Tok::W(s) => {
                let w = s.to_ascii_lowercase();
                let today = self.ctx.today.as_ref().and_then(|s| self.host.date(s));
                if let Some(n) = today {
                    let offset = match w.as_str() {
                        "today" => Some(0.0),
                        "tomorrow" => Some(1.0),
                        "yesterday" => Some(-1.0),
                        _ => None,
                    };
                    if let Some(off) = offset {
                        self.i += 1;
                        return Some(Val::date(n + off));
                    }
                }
                if matches!(w.as_str(), "sum" | "total") {
                    self.i += 1;
                    self.kw(&["above", "of"]);
                    return Some(Val::n(self.ctx.above.iter().fold(0.0, |a, b| a + b)));
                }
                let v = self.ctx.vars.iter().find(|(key, _)| key == &w)?.1.clone();
                self.i += 1;
                Some(v)
            }
            _ => None,
        }
    }
}
fn evaluate(src: &str, ctx: &Ctx, host: &mut Host<'_>) -> Option<Val> {
    let body = if asks(src) {
        src.trim_end_matches(ws).strip_suffix('=').unwrap()
    } else {
        src
    };
    let body = trim(body);
    if body.is_empty() || body.encode_utf16().count() > 200 {
        return None;
    }
    let toks = lex(body, host)?;
    if toks.is_empty() {
        return None;
    }
    let mut p = Parser {
        toks,
        i: 0,
        ctx,
        host,
    };
    let v = p.expr()?;
    if p.i != p.toks.len() || !v.n.is_finite() {
        None
    } else {
        Some(v)
    }
}
fn definition(text: &str, ctx: &Ctx, host: &mut Host<'_>) -> Option<(String, Val)> {
    if asks(text) {
        return None;
    }
    let text = text.trim_start_matches(ws);
    let (prefix, body) = text.split_once('=')?;
    let name = prefix.trim_end_matches(ws);
    let b = name.as_bytes();
    if b.is_empty()
        || b.len() > 31
        || !(b[0].is_ascii_alphabetic() || b[0] == b'_')
        || !b
            .iter()
            .skip(1)
            .all(|c| c.is_ascii_alphanumeric() || matches!(*c, b'_' | b' '))
    {
        return None;
    }
    let body = body.trim_start_matches(ws);
    if body.is_empty()
        || body
            .chars()
            .any(|c| matches!(c, '\r' | '\n' | '\u{2028}' | '\u{2029}'))
    {
        return None;
    }
    let name = name.to_ascii_lowercase();
    if canon(&name).is_some()
        || matches!(
            name.as_str(),
            "today" | "tomorrow" | "yesterday" | "sum" | "total"
        )
    {
        return None;
    }
    Some((name, evaluate(body, ctx, host)?))
}
fn feed(text: &str, ctx: &Ctx, host: &mut Host<'_>) -> Value {
    if let Some((name, val)) = definition(text, ctx, host) {
        return json!({"action":"definition","name":name,"val":val.value()});
    }
    if asks(text) {
        return json!({"action":"clear"});
    }
    if let Some(v) = evaluate(text, ctx, host) {
        if !v.is_date() && !v.is_clock() {
            return json!({"action":"append","n":wire(v.n)});
        }
    }
    json!({"action":if trim(text).is_empty(){"noop"}else{"clear"}})
}
fn js_round(n: f64) -> f64 {
    if n == 0.0 || !n.is_finite() {
        n
    } else {
        let floor = n.floor();
        if n - floor < 0.5 {
            floor
        } else {
            floor + 1.0
        }
    }
}
fn integer(n: f64) -> String {
    if n.is_nan() {
        "NaN".into()
    } else if n == 0.0 {
        "0".into()
    } else {
        format!("{n:.0}")
    }
}
fn pad(s: String) -> String {
    if s.len() < 2 {
        format!("0{s}")
    } else {
        s
    }
}
fn format(v: &Val, host: &mut Host<'_>) -> Option<String> {
    if v.is_date() {
        let p = host.get(json!({"kind":"dateParts","n":wire(js_round(v.n))}))?;
        return Some(format!(
            "{}-{}-{}",
            integer(number(&p[0])?),
            pad(integer(number(&p[1])?)),
            pad(integer(number(&p[2])?))
        ));
    }
    if v.is_clock() {
        let t = js_round(v.n / 60.0);
        let hours = host
            .get(json!({"kind":"numberString","n":wire((t/60.0).floor())}))?
            .as_str()?
            .to_owned();
        let minutes = host
            .get(json!({"kind":"numberString","n":wire(t%60.0)}))?
            .as_str()?
            .to_owned();
        return Some(format!("{}:{}", hours, pad(minutes)));
    }
    let n = if v.n.abs() < 1e-10 {
        0.0
    } else {
        number(&host.get(json!({"kind":"precision","n":wire(v.n)}))?)?
    };
    let digits = if n.abs() >= 100.0 {
        2
    } else if n.abs() >= 1.0 {
        4
    } else {
        6
    };
    let num = host
        .get(json!({"kind":"numberFormat","n":wire(n),"digits":digits}))?
        .as_str()?
        .to_owned();
    let Some(u) = v.u.as_deref() else {
        return Some(num);
    };
    if u.is_empty() {
        return Some(num);
    }
    if u == "%" {
        return Some(format!("{num}%"));
    }
    let label = match u {
        "inch" => "in",
        "byte" => "B",
        "kb" => "KB",
        "mb" => "MB",
        "gb" => "GB",
        "tb" => "TB",
        "day" => "days",
        "week" => "weeks",
        "c" => "°C",
        "f" => "°F",
        "k" => "K",
        _ => u,
    };
    if [
        "constructor",
        "__proto__",
        "__defineGetter__",
        "__defineSetter__",
        "hasOwnProperty",
        "__lookupGetter__",
        "__lookupSetter__",
        "isPrototypeOf",
        "propertyIsEnumerable",
        "toLocaleString",
        "toString",
        "valueOf",
    ]
    .contains(&u)
    {
        let s = host.get(json!({"kind":"prototypeString","key":u}))?;
        return Some(format!("{num} {}", s.as_str()?));
    }
    Some(format!("{num} {label}"))
}
fn process(r: &Value, host: &mut Host<'_>) -> Option<Value> {
    let mode = r["mode"].as_str()?;
    let ctx = Ctx::read(&r["ctx"])?;
    let source = r["source"].as_str().unwrap_or("");
    Some(match mode {
        "asks" => json!(asks(source)),
        "evaluate" => evaluate(source, &ctx, host).map_or(Value::Null, |v| v.value()),
        "definition" => definition(source, &ctx, host).map_or(
            Value::Null,
            |(name, val)| json!({"name":name,"val":val.value()}),
        ),
        "feed" => feed(source, &ctx, host),
        "format" => json!(format(&Val::read(&r["val"])?, host)?),
        "answer" => {
            if !asks(source) {
                Value::Null
            } else {
                evaluate(source, &ctx, host)
                    .and_then(|v| format(&v, host))
                    .map_or(Value::Null, |s| json!(s))
            }
        }
        "page" => {
            let lines = r["lines"].as_array()?;
            if lines.len() > MAX_LINES {
                return None;
            }
            let mut ctx = ctx;
            for line in lines {
                if line["id"] == r["upTo"] {
                    break;
                }
                let action = feed(line["text"].as_str()?, &ctx, host);
                match action["action"].as_str()? {
                    "definition" => {
                        let name = action["name"].as_str()?.to_owned();
                        let val = Val::read(&action["val"])?;
                        if let Some((_, v)) = ctx.vars.iter_mut().find(|(k, _)| k == &name) {
                            *v = val;
                        } else {
                            ctx.vars.push((name, val));
                        }
                        ctx.above.clear();
                    }
                    "append" => ctx.above.push(number(&action["n"])?),
                    "clear" => ctx.above.clear(),
                    _ => {}
                }
                if host.need.is_some() || host.invalid {
                    break;
                }
            }
            ctx.value()
        }
        _ => return None,
    })
}
pub fn dispatch(r: &Value) -> Option<Value> {
    if r["op"].as_str() != Some("spaces.calc") {
        return None;
    }
    let fail = || json!({"ok":false,"error":{"code":"calc_budget","message":"unsupported or oversized notes calculation"}});
    if r.to_string().len() > 512 * 1024 {
        return Some(fail());
    }
    let tape = r["host"].as_array().map_or(&[][..], Vec::as_slice);
    if tape.len() > 1024 {
        return Some(fail());
    }
    let mut host = Host {
        tape,
        i: 0,
        need: None,
        invalid: false,
    };
    let result = process(r, &mut host);
    if host.invalid {
        return Some(fail());
    }
    if let Some(q) = host.need {
        return Some(json!({"ok":true,"need":q}));
    }
    Some(result.map_or_else(fail, |result| json!({"ok":true,"result":result})))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn run(s: &str) -> Value {
        dispatch(&json!({"op":"spaces.calc","mode":"evaluate","source":s})).unwrap()["result"]
            .clone()
    }
    #[test]
    fn arithmetic() {
        assert_eq!(run("2 + 3 * 4"), json!({"n":14}));
        assert_eq!(run("340 + 15%"), json!({"n":340.0*(1.0+15.0/100.0)}));
        assert_eq!(run("5 / 0"), Value::Null);
        assert_eq!(run("meet at 3"), Value::Null);
    }
    #[test]
    fn units_and_clock() {
        assert_eq!(run("2 km in m"), json!({"n":2000,"u":"m"}));
        assert_eq!(
            run("9:30 + 45 min"),
            json!({"n":36900,"u":"s","clock":true})
        );
        assert_eq!(run("2 kg + 1 m"), Value::Null);
    }
    #[test]
    fn exact_host_pow() {
        let r = json!({"op":"spaces.calc","mode":"evaluate","source":"2 ^ 10"});
        assert_eq!(
            dispatch(&r).unwrap()["need"],
            json!({"kind":"pow","a":2,"b":10})
        );
        let mut r = r;
        r["host"] = json!([{"q":{"kind":"pow","a":2,"b":10},"v":1024}]);
        assert_eq!(dispatch(&r).unwrap()["result"], json!({"n":1024,"u":null}));
    }
    #[test]
    fn refusal_then_same_runtime() {
        let large = "1".repeat(201);
        assert_eq!(run(&large), Value::Null);
        let r = json!({"op":"spaces.calc","mode":"page","lines":vec![json!({"id":"x","text":"3"});513]});
        assert_eq!(dispatch(&r).unwrap()["ok"], false);
        assert_eq!(run("1+2"), json!({"n":3}));
    }
}
