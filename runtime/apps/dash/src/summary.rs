// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Aggregates over visible cells, in their original order. Numeric lexing stays
//! at the input boundary until the spreadsheet's complete coercion engine ports.
use serde_json::{json, Value};

fn number(value: f64) -> Value {
    if value.is_nan() {
        json!("NaN")
    } else if value == f64::INFINITY {
        json!("Infinity")
    } else if value == f64::NEG_INFINITY {
        json!("-Infinity")
    } else {
        json!(value)
    }
}

pub fn dispatch(req: &Value) -> Option<Value> {
    if req["op"] != "dash.summarize" {
        return None;
    }
    let invalid = || json!({"ok":false,"error":{"code":"invalid_cells","message":"expected normalized visible cells"}});
    let Some(cells) = req["cells"].as_array() else {
        return Some(invalid());
    };
    let mut count = 0;
    let mut blanks = 0;
    let mut numeric = 0;
    let mut sum = 0.0;
    let mut min: Option<f64> = None;
    let mut max: Option<f64> = None;
    for cell in cells {
        let Some(blank) = cell[0].as_bool() else {
            return Some(invalid());
        };
        if blank {
            blanks += 1;
            continue;
        }
        count += 1;
        let n = if cell[1] == "-0" {
            Some(-0.0)
        } else {
            cell[1].as_f64()
        };
        let Some(n) = n else {
            if !cell[1].is_null() {
                return Some(invalid());
            }
            continue;
        };
        numeric += 1;
        sum += n;
        if min.is_none_or(|v| n < v) {
            min = Some(n);
        }
        if max.is_none_or(|v| n > v) {
            max = Some(n);
        }
    }
    Some(json!({"ok":true,"summary":{
        "count":count,"numeric":numeric,"blanks":blanks,
        "sum":if numeric > 0 { number(sum) } else { Value::Null },
        "avg":if numeric > 0 { number(sum / numeric as f64) } else { Value::Null },
        "min":min.map(number),"max":max.map(number),
    }}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn empty_text_blank_and_negative_zero_stay_distinct() {
        let out = dispatch(
            &json!({"op":"dash.summarize","cells":[[true,null],[false,null],[false,"-0"]]}),
        )
        .unwrap();
        assert_eq!(out["summary"]["count"], 2);
        assert_eq!(out["summary"]["numeric"], 1);
        assert_eq!(out["summary"]["blanks"], 1);
        assert!(out["summary"]["min"].as_f64().unwrap().is_sign_negative());
        assert_eq!(
            dispatch(&json!({"op":"dash.summarize","cells":[]})).unwrap()["summary"]["sum"],
            Value::Null
        );
    }
    #[test]
    fn overflow_is_a_javascript_number_not_a_blank() {
        let out =
            dispatch(&json!({"op":"dash.summarize","cells":[[false,f64::MAX],[false,f64::MAX]]}))
                .unwrap();
        assert_eq!(out["summary"]["sum"], "Infinity");
        assert_eq!(out["summary"]["avg"], "Infinity");
    }
}
