// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Formula values use an explicit wire representation: JSON null is never a
//! nonfinite number, and shaped vectors retain their non-index properties.
use serde_json::{json, Value};
use std::collections::BTreeSet;

#[derive(Clone, Debug, PartialEq)]
pub struct FormulaError {
    pub code: String,
    pub why: Option<String>,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Cell {
    Null,
    Undefined,
    Number(f64),
    Text(String),
    Utf16(Vec<u16>),
    Bool(bool),
    Array(Vec<Cell>),
    Error(FormulaError),
}
#[derive(Clone, Debug, Default)]
pub struct VecData {
    pub values: Vec<Cell>,
    pub cols: Option<usize>,
    pub hidden: Option<Vec<bool>>,
}
#[derive(Clone, Debug)]
pub enum EvalValue {
    Scalar(Cell),
    Vector(VecData),
}

impl Cell {
    pub fn error(code: &str, why: Option<String>) -> Self {
        Self::Error(FormulaError {
            code: code.into(),
            why,
        })
    }
    pub fn is_error(&self) -> bool {
        matches!(self, Self::Error(_))
    }
    pub fn as_number(&self) -> Option<f64> {
        if let Self::Number(n) = self {
            Some(*n)
        } else {
            None
        }
    }
    pub fn is_nullish(&self) -> bool {
        matches!(self, Self::Null | Self::Undefined)
    }
    pub fn wire(&self) -> Value {
        match self {
            Self::Null => Value::Null,
            Self::Undefined => json!({"$formula":"undefined"}),
            Self::Number(n) if !n.is_finite() || (*n == 0.0 && n.is_sign_negative()) => {
                json!({"$formula":"number","value":if n.is_nan(){"NaN"}else if *n==f64::INFINITY{"Infinity"}else if *n==f64::NEG_INFINITY{"-Infinity"}else{"-0"}})
            }
            Self::Number(n) => json!(n),
            Self::Text(s) => json!(s),
            Self::Bool(b) => json!(b),
            Self::Utf16(units) => json!({"$formula":"utf16","units":units}),
            Self::Array(values) => {
                json!({"$formula":"array","values":values.iter().map(Self::wire).collect::<Vec<_>>()})
            }
            Self::Error(error) => json!({"$formula":"error","code":error.code,"why":error.why}),
        }
    }
    pub fn from_wire(v: &Value) -> Option<Self> {
        match v {
            Value::Null => Some(Self::Null),
            Value::Bool(b) => Some(Self::Bool(*b)),
            Value::Number(n) => n.as_f64().map(Self::Number),
            Value::String(s) => Some(Self::Text(s.clone())),
            Value::Object(o) => match o.get("$formula")?.as_str()? {
                "undefined" => Some(Self::Undefined),
                "number" => Some(Self::Number(match o.get("value")?.as_str()? {
                    "NaN" => f64::NAN,
                    "Infinity" => f64::INFINITY,
                    "-Infinity" => f64::NEG_INFINITY,
                    "-0" => -0.0,
                    _ => return None,
                })),
                "utf16" => Some(from_utf16(
                    o.get("units")?
                        .as_array()?
                        .iter()
                        .map(|x| u16::try_from(x.as_u64()?).ok())
                        .collect::<Option<Vec<_>>>()?,
                )),
                "error" => Some(Self::error(
                    o.get("code")?.as_str()?,
                    o.get("why")
                        .filter(|x| !x.is_null())
                        .map(|x| x.as_str().map(String::from))
                        .transpose_option()?,
                )),
                "array" => Some(Self::Array(
                    o.get("values")?
                        .as_array()?
                        .iter()
                        .map(Self::from_wire)
                        .collect::<Option<Vec<_>>>()?,
                )),
                _ => None,
            },
            _ => None,
        }
    }
}
trait TransposeOption<T> {
    fn transpose_option(self) -> Option<Option<T>>;
}
impl<T> TransposeOption<T> for Option<Option<T>> {
    fn transpose_option(self) -> Option<Option<T>> {
        match self {
            None => Some(None),
            Some(Some(v)) => Some(Some(v)),
            Some(None) => None,
        }
    }
}
impl VecData {
    pub fn plain(values: Vec<Cell>) -> Self {
        Self {
            values,
            ..Self::default()
        }
    }
    pub fn wire(&self) -> Value {
        json!({"values":self.values.iter().map(Cell::wire).collect::<Vec<_>>(),"cols":self.cols,"hidden":self.hidden})
    }
    pub fn from_wire(v: &Value) -> Option<Self> {
        Some(Self {
            values: v["values"]
                .as_array()?
                .iter()
                .map(Cell::from_wire)
                .collect::<Option<Vec<_>>>()?,
            cols: if v["cols"].is_null() {
                None
            } else {
                Some(usize::try_from(v["cols"].as_u64()?).ok()?)
            },
            hidden: if v["hidden"].is_null() {
                None
            } else {
                Some(
                    v["hidden"]
                        .as_array()?
                        .iter()
                        .map(Value::as_bool)
                        .collect::<Option<Vec<_>>>()?,
                )
            },
        })
    }
}
pub fn error(code: &str, why: impl Into<String>) -> Cell {
    Cell::error(code, Some(why.into()))
}
pub fn value_error(why: impl Into<String>) -> Cell {
    error("#VALUE!", why)
}
pub fn simple_error(code: &str) -> Cell {
    Cell::error(code, None)
}
pub fn arg(values: &[Cell], index: usize) -> Cell {
    values.get(index).cloned().unwrap_or(Cell::Undefined)
}
pub fn raw_arg(values: &[EvalValue], index: usize) -> Cell {
    match values.get(index) {
        Some(EvalValue::Scalar(c)) => c.clone(),
        Some(EvalValue::Vector(v)) => Cell::Array(v.values.clone()),
        None => Cell::Undefined,
    }
}
pub fn as_vec(value: &EvalValue) -> VecData {
    match value {
        EvalValue::Scalar(c) => VecData::plain(vec![c.clone()]),
        EvalValue::Vector(v) => v.clone(),
    }
}
pub fn at(value: &EvalValue, index: usize) -> Cell {
    match value {
        EvalValue::Scalar(c) => c.clone(),
        EvalValue::Vector(v) => v.values.get(index).cloned().unwrap_or(Cell::Null),
    }
}
pub fn utf16(value: &Cell) -> Vec<u16> {
    match value {
        Cell::Utf16(s) => s.clone(),
        Cell::Text(s) => s.encode_utf16().collect(),
        _ => str(value).encode_utf16().collect(),
    }
}
pub fn from_utf16(units: Vec<u16>) -> Cell {
    match String::from_utf16(&units) {
        Ok(s) => Cell::Text(s),
        Err(_) => Cell::Utf16(units),
    }
}
pub fn str(value: &Cell) -> String {
    match value {
        Cell::Null | Cell::Undefined => String::new(),
        Cell::Bool(b) => b.to_string(),
        Cell::Text(s) => s.clone(),
        Cell::Utf16(u) => String::from_utf16_lossy(u),
        Cell::Number(n) => js_number(*n),
        Cell::Error(e) => e.code.clone(),
        Cell::Array(values) => values.iter().map(str).collect::<Vec<_>>().join(","),
    }
}
pub fn js_number(n: f64) -> String {
    if n.is_nan() {
        return "NaN".into();
    }
    if n == f64::INFINITY {
        return "Infinity".into();
    }
    if n == f64::NEG_INFINITY {
        return "-Infinity".into();
    }
    if n == 0.0 {
        return "0".into();
    }
    // Replaced by the workspace-pinned ECMAScript shortest formatter once the
    // dependency owner lands it; no browser formatting is used for arithmetic.
    let s = n.to_string();
    let negative = s.starts_with('-');
    let body = s.trim_start_matches('-');
    if (1e-6..1e21).contains(&n.abs()) {
        return s;
    }
    let digits = body.replace('.', "");
    let first = digits.bytes().position(|b| b != b'0').unwrap_or(0);
    let dot = body.find('.').unwrap_or(body.len());
    let exp = dot as i32 - first as i32 - 1;
    let significant = digits[first..].trim_end_matches('0');
    let mantissa = if significant.len() > 1 {
        format!("{}.{}", &significant[..1], &significant[1..])
    } else {
        significant.to_string()
    };
    format!(
        "{}{mantissa}e{}{exp}",
        if negative { "-" } else { "" },
        if exp >= 0 { "+" } else { "" }
    )
}
pub fn boolean(value: &Cell) -> bool {
    match value {
        Cell::Error(_) => false,
        Cell::Bool(b) => *b,
        Cell::Number(n) => *n != 0.0,
        _ => str(value).to_lowercase() == "true",
    }
}

/// Only input lexing, import inference, Intl presentation and local-clock
/// projection cross back to the browser. Evaluation resumes in Rust.
pub struct Host {
    pub results: Value,
    pub requests: Vec<Value>,
    seen: BTreeSet<String>,
}
impl Host {
    pub fn new(results: Value) -> Self {
        Self {
            results,
            requests: Vec::new(),
            seen: BTreeSet::new(),
        }
    }
    pub fn get(&mut self, kind: &str, args: Value) -> Option<Value> {
        let id = serde_json::to_string(&json!({"kind":kind,"args":args})).unwrap();
        if let Some(value) = self.results.get(&id) {
            return Some(value.clone());
        }
        if self.seen.insert(id.clone()) {
            self.requests.push(json!({"id":id,"kind":kind,"args":args}));
        }
        None
    }
    pub fn input(&mut self, value: &Cell) -> Option<Value> {
        self.get("input", json!({"value":value.wire()}))
    }
    pub fn infer(&mut self, text: &str) -> Option<Value> {
        self.get("infer", json!({"text":text}))
    }
    pub fn pattern(&mut self, pattern: &str) -> Option<Value> {
        self.get("pattern", json!({"pattern":pattern}))
    }
    pub fn format_number(&mut self, n: f64, pattern: &str) -> Option<String> {
        self.get(
            "formatNumber",
            json!({"value":Cell::Number(n).wire(),"pattern":pattern}),
        )?
        .as_str()
        .map(String::from)
    }
    pub fn format_temporal(&mut self, value: &Cell, pattern: &str) -> Option<Value> {
        self.get(
            "formatTemporal",
            json!({"value":value.wire(),"pattern":pattern}),
        )
    }
}
pub fn num(value: &Cell, host: &mut Host) -> Result<f64, Cell> {
    match value {
        Cell::Error(_) => return Err(value.clone()),
        Cell::Null | Cell::Undefined => return Ok(0.0),
        Cell::Text(s) if s.is_empty() => return Ok(0.0),
        Cell::Number(n) => return Ok(*n),
        Cell::Bool(b) => return Ok(if *b { 1.0 } else { 0.0 }),
        _ => {}
    }
    let Some(input) = host.input(value) else {
        return Err(simple_error("#HOST!"));
    };
    if let Some(n) = input
        .get("number")
        .and_then(Cell::from_wire)
        .and_then(|v| v.as_number())
    {
        return Ok(n);
    }
    if input["temporal"]["kind"] == "time" {
        if let Some(days) = input["temporal"]["days"].as_f64() {
            return Ok(days);
        }
    }
    let text = str(value);
    if !input["temporal"].is_null() {
        return Err(value_error(format!("\"{text}\" is a date, not a number. Add or subtract days (A1 + 7), subtract two dates for the days between them, or take it apart with YEAR, MONTH and DAY.")));
    }
    Err(value_error(format!("\"{text}\" is not a number")))
}
pub fn numbers_in(values: &[Cell]) -> Vec<f64> {
    values.iter().filter_map(Cell::as_number).collect()
}
pub fn shape(v: &VecData) -> (usize, usize) {
    let cols = v.cols.filter(|c| *c > 0).unwrap_or(1);
    (v.values.len().div_ceil(cols), cols)
}
