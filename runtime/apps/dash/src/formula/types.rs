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
        EvalValue::Vector(v) => v
            .values
            .get(index)
            .cloned()
            .filter(|c| !matches!(c, Cell::Undefined))
            .unwrap_or(Cell::Null),
    }
}
pub fn utf16(value: &Cell) -> Vec<u16> {
    match value {
        Cell::Utf16(s) => s.clone(),
        Cell::Text(s) => s.encode_utf16().collect(),
        Cell::Array(values) => {
            let mut units = Vec::new();
            for (i, value) in values.iter().enumerate() {
                if i > 0 {
                    units.push(44)
                }
                units.extend(utf16(value));
            }
            units
        }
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
    ryu_js::Buffer::new().format(n).to_owned()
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
    pub fault: Option<String>,
    pub exhausted: bool,
    cells: usize,
    text_units: usize,
    work_units: usize,
    seen: BTreeSet<String>,
}
impl Host {
    pub fn new(results: Value) -> Self {
        Self {
            results,
            requests: Vec::new(),
            fault: None,
            exhausted: false,
            cells: 0,
            text_units: 0,
            work_units: 0,
            seen: BTreeSet::new(),
        }
    }
    pub fn get(&mut self, kind: &str, args: Value) -> Option<Value> {
        if kind == "compatibility" {
            self.exhausted = true;
        }
        let id = serde_json::to_string(&json!({"kind":kind,"args":args})).unwrap();
        if let Some(value) = self.results.get(&id) {
            if let Some(message) = value.get("$hostError").and_then(Value::as_str) {
                self.fault = Some(message.into());
                return None;
            }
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
    pub fn charge(&mut self, cells: usize, units: usize) -> bool {
        if self.exhausted {
            return false;
        }
        self.cells = self.cells.saturating_add(cells);
        self.text_units = self.text_units.saturating_add(units);
        if self.cells > 500_000 || self.text_units > 4_000_000 {
            self.get(
                "compatibility",
                json!({"reason":"formula cumulative intermediate budget"}),
            );
            return false;
        }
        true
    }
    pub fn charge_vector(&mut self, value: &VecData) -> bool {
        if !self.charge(value.values.len(), 0) {
            return false;
        }
        for cell in &value.values {
            if !self.charge(0, text_cost(cell)) {
                return false;
            }
        }
        true
    }
    pub fn work(&mut self, units: usize) -> bool {
        self.work_units = self.work_units.saturating_add(units);
        if self.work_units > 4_000_000 {
            self.get(
                "compatibility",
                json!({"reason":"formula lookup work budget"}),
            );
            return false;
        }
        !self.exhausted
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
pub fn text_cost(value: &Cell) -> usize {
    match value {
        Cell::Text(s) => s.encode_utf16().count(),
        Cell::Utf16(u) => u.len(),
        Cell::Error(e) => e.code.len() + e.why.as_ref().map_or(0, |s| s.encode_utf16().count()),
        Cell::Array(a) => a.iter().fold(0usize, |n, c| n.saturating_add(text_cost(c))),
        _ => 0,
    }
}
pub fn num(value: &Cell, host: &mut Host) -> Result<f64, Cell> {
    if has_unpaired(value) {
        host.get(
            "compatibility",
            json!({"reason":"UTF16 numeric diagnostic compatibility"}),
        );
        return Err(simple_error("#HOST!"));
    }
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
pub fn has_unpaired(value: &Cell) -> bool {
    match value {
        Cell::Utf16(_) => true,
        Cell::Array(v) => v.iter().any(has_unpaired),
        _ => false,
    }
}
pub fn numbers_in(values: &[Cell]) -> Vec<f64> {
    values.iter().filter_map(Cell::as_number).collect()
}
pub fn shape(v: &VecData) -> (usize, usize) {
    let cols = v.cols.filter(|c| *c > 0).unwrap_or(1);
    (v.values.len().div_ceil(cols), cols)
}
