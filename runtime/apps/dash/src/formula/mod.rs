// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
mod date;
mod eval;
mod functions;
mod parser;
mod types;
use serde_json::{json, Value};
use types::{Host, VecData};
pub(crate) fn filter_compare_temporal(a: &str, b: &str) -> Option<f64> {
    date::compare_temporal(&types::Cell::Text(a.into()), &types::Cell::Text(b.into()))
}

pub fn dispatch(request: &Value) -> Option<Value> {
    let op = request["op"].as_str()?;
    if !op.starts_with("dash.formula.") {
        return None;
    }
    let mut host = Host::new(request.get("host").cloned().unwrap_or_else(|| json!({})));
    let source = request["source"].as_str().unwrap_or("");
    if source.len() > 65536 {
        return Some(compat());
    }
    let result = match op {
        "dash.formula.evaluate" => {
            let Some(n) = request["n"]
                .as_u64()
                .and_then(|n| usize::try_from(n).ok())
                .filter(|n| *n <= 1_000_000)
            else {
                return Some(invalid());
            };
            let Some(columns) = request["cols"].as_array() else {
                return Some(invalid());
            };
            let mut cols = Vec::new();
            for c in columns {
                let Some(key) = c[0].as_str() else {
                    return Some(invalid());
                };
                let Some(v) = VecData::from_wire(&c[1]) else {
                    return Some(invalid());
                };
                let (r, width) = types::shape(&v);
                if r.saturating_mul(width) > 1_000_000 {
                    return Some(compat());
                }
                cols.push((key.into(), v));
            }
            let wall = request.get("wall").and_then(|v| {
                Some(date::Temporal {
                    kind: v["kind"].as_str()?.into(),
                    days: v["days"].as_f64()?,
                })
            });
            match eval::evaluate(source, &eval::EvalCtx { cols, n, wall }, &mut host) {
                Ok(v) => json!({"result":v.wire()}),
                Err(()) => return Some(compat()),
            }
        }
        "dash.formula.recalc" => match eval::recalc(request, &mut host) {
            Ok(value) => json!({"result":value}),
            Err(e) if e == "compat" => return Some(compat()),
            Err(_) => return Some(invalid()),
        },
        "dash.formula.canonical" => json!({"result":parser::canonical(source)}),
        "dash.formula.functions" => json!({"result":eval::functions()}),
        "dash.formula.dependencies" => match parser::parse(source) {
            Ok(node) => json!({"result":parser::dependencies(&node)}),
            Err(()) => return Some(compat()),
        },
        "dash.formula.syntaxProblem" => {
            let result = parser::syntax_problem(source);
            if result["compat"] == true {
                return Some(compat());
            }
            json!({"result":result})
        }
        "dash.formula.formulaSyntax" => {
            let result = parser::formula_syntax(source, &eval::functions());
            if result["compat"] == true {
                return Some(compat());
            }
            json!({"result":result})
        }
        _ => return None,
    };
    if !host.requests.is_empty() {
        return Some(json!({"ok":true,"requests":host.requests}));
    }
    let mut result = result;
    result["ok"] = json!(true);
    Some(result)
}
fn compat() -> Value {
    json!({"ok":false,"error":{"code":"formula_compat","message":"formula exceeds the native parser compatibility budget"}})
}
fn invalid() -> Value {
    json!({"ok":false,"error":{"code":"invalid_formula","message":"invalid formula engine request"}})
}
