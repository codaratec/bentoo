// SPDX-License-Identifier: MIT
//! TeX subset and typesetting, linked only into the type application.
use serde_json::{json, Value};
use std::sync::LazyLock;
mod layout;
mod parser;
mod symbols;

type Js = Vec<u16>;
type Result<T> = std::result::Result<T, &'static str>;
const MAX_SOURCE: usize = 8000;
const MAX_NODES: usize = 6000;
const MAX_DEPTH: usize = 32;
const MAX_HTML: usize = 1_000_000;
static TABLES: LazyLock<Value> =
    LazyLock::new(|| serde_json::from_str(symbols::JSON).expect("checked-in math symbols"));
fn u(s: &str) -> Js {
    s.encode_utf16().collect()
}
fn units(v: &Value) -> Result<Js> {
    let a = v.as_array().ok_or("UTF16 units required")?;
    if a.len() > MAX_HTML {
        return Err("math string budget exceeded");
    }
    a.iter()
        .map(|v| {
            v.as_u64()
                .filter(|n| *n <= 65535)
                .map(|n| n as u16)
                .ok_or("invalid UTF16 code unit")
        })
        .collect()
}
fn ascii(v: &Js) -> Option<String> {
    if v.iter().all(|n| *n < 128) {
        Some(v.iter().map(|n| *n as u8 as char).collect())
    } else {
        None
    }
}
fn text(v: &Value, key: &str) -> Result<Js> {
    units(&v[key])
}
fn t<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().unwrap_or("")
}
fn table(name: &str, key: &str) -> Option<&'static Value> {
    TABLES[name].get(key)
}
fn table_text(name: &str, key: &str) -> Option<Js> {
    table(name, key)?.as_str().map(u)
}
fn concat(parts: &[&[u16]]) -> Js {
    parts.iter().flat_map(|p| p.iter().copied()).collect()
}
fn undef() -> Value {
    json!({"$undefined":true})
}
fn row(body: Vec<Value>) -> Value {
    if body.len() == 1 {
        body.into_iter().next().unwrap()
    } else {
        // Move the existing nodes. json! would serialize every previous prime
        // subtree again when scripts repeatedly build row([oldSup, prime]).
        let mut map = serde_json::Map::new();
        map.insert("k".into(), json!("row"));
        map.insert("body".into(), Value::Array(body));
        Value::Object(map)
    }
}
fn ast_depth_within<'a>(root: &'a Value, limit: usize) -> Result<()> {
    let mut stack = vec![(root, 1usize)];
    let mut nodes = 0;
    while let Some((node, depth)) = stack.pop() {
        nodes += 1;
        if depth > limit || nodes > 20_000 {
            return Err("math AST depth or node budget exceeded");
        }
        let mut child = |v: &'a Value| {
            if v.is_object() && v["$undefined"] != true {
                stack.push((v, depth + 1));
            }
        };
        match t(node, "k") {
            "row" => {
                if let Some(body) = node["body"].as_array() {
                    for v in body {
                        child(v);
                    }
                }
            }
            "matrix" => {
                if let Some(rows) = node["rows"].as_array() {
                    for row in rows {
                        if let Some(row) = row.as_array() {
                            for v in row {
                                child(v);
                            }
                        }
                    }
                }
            }
            "frac" => {
                child(&node["num"]);
                child(&node["den"]);
            }
            "script" => {
                child(&node["base"]);
                child(&node["sup"]);
                child(&node["sub"]);
            }
            "sqrt" => {
                child(&node["body"]);
                child(&node["index"]);
            }
            "fence" | "accent" | "bar" | "style" | "font" => child(&node["body"]),
            _ => {}
        }
    }
    Ok(())
}
fn prototype(s: &str) -> bool {
    matches!(
        s,
        "constructor"
            | "toString"
            | "valueOf"
            | "hasOwnProperty"
            | "isPrototypeOf"
            | "propertyIsEnumerable"
            | "toLocaleString"
    )
}

pub(super) fn dispatch(req: &Value) -> Option<Value> {
    let op = req["op"].as_str()?;
    if !op.starts_with("type.math.") {
        return None;
    }
    let result = (|| -> Result<Value> {
        match op {
            "type.math.tables" => Ok(TABLES.clone()),
            "type.math.lex" => Ok(json!(parser::lex(&units(&req["src"])?))),
            "type.math.parse" => parser::parse(&units(&req["src"])?, &units(&req["errorT"])?),
            "type.math.render" => {
                let parsed = parser::parse(&units(&req["src"])?, &units(&req["errorT"])?)?;
                let b = layout::render(
                    &parsed["root"],
                    if req["display"] == true { "D" } else { "T" },
                    None,
                    None,
                )?;
                Ok(
                    json!({"html":if b.html.is_empty(){u("\u{200b}")}else{b.html},"h":b.h,"d":b.d,"errors":parsed["errors"]}),
                )
            }
            "type.math.layout" => {
                let style = req["style"].as_str().ok_or("math style required")?;
                let b = layout::render(
                    &req["node"],
                    style,
                    req["variant"].as_str(),
                    req["alphabet"].as_str(),
                )?;
                Ok(json!({"html":b.html,"h":b.h,"d":b.d,"cls":b.cls}))
            }
            "type.math.escape" => Ok(json!(layout::escape(&units(&req["text"])?)?)),
            "type.math.num" => {
                let n = req["value"]
                    .as_f64()
                    .or_else(|| match req["special"].as_str() {
                        Some("NaN") => Some(f64::NAN),
                        Some("Infinity") => Some(f64::INFINITY),
                        Some("-Infinity") => Some(f64::NEG_INFINITY),
                        _ => None,
                    })
                    .ok_or("number required")?;
                Ok(json!(layout::num(n)))
            }
            _ => Err("unknown math operation"),
        }
    })();
    Some(match result {
        Ok(value) => json!({"ok":true,"value":value}),
        Err(message) => json!({"ok":false,"error":{"code":"math_compatibility","message":message}}),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unicode_units_and_optional_property_presence_are_lossless() {
        let tokens = parser::lex(&[0xd83d, 0xde00, 0xd800]);
        assert_eq!(tokens[0], json!({"t":"ch","v":[0xd83d]}));
        assert_eq!(tokens[1], json!({"t":"ch","v":[0xde00]}));
        assert_eq!(tokens[2], json!({"t":"ch","v":[0xd800]}));
        let parsed = parser::parse(&u("x^2"), &u("engine property error")).unwrap();
        assert_eq!(parsed["root"]["sub"], undef());
        assert_eq!(parsed["root"]["sup"]["ch"], json!([50]));
    }
    #[test]
    fn malformed_raw_group_keeps_host_engine_error_text() {
        let parsed = parser::parse(&u("\\text{unfinished"), &u("platform property error")).unwrap();
        assert_eq!(parsed["root"]["k"], "err");
        assert_eq!(parsed["root"]["msg"], json!(u("platform property error")));
        assert_eq!(parsed["errors"], json!([u("missing }")]));
    }
    #[test]
    fn fraction_has_the_frozen_html_and_baseline_metrics() {
        let parsed = parser::parse(&u("\\frac12"), &u("engine error")).unwrap();
        let b = layout::render(&parsed["root"], "T", None, None).unwrap();
        assert_eq!(b.html,u("<span class=\"t-mfrac\" style=\"vertical-align:-0.399em\"><span class=\"t-mnum\" style=\"font-size:0.7em;padding-bottom:0.1429em;border-bottom-width:0.0686em\">1</span><span class=\"t-mden\" style=\"font-size:0.7em;padding-top:0.1429em\">2</span></span>"));
        assert!((b.h - 1.053).abs() < 1e-12);
        assert!((b.d - 0.553).abs() < 1e-12);
    }
    #[test]
    fn rounding_and_escaping_preserve_js_rules() {
        assert_eq!(layout::num(-0.00005), "0");
        assert_eq!(layout::num(0.00004999999999999999), "0");
        assert_eq!(layout::num(0.00005), "0.0001");
        assert_eq!(layout::num(1e21), "1.0000000000000001e+21");
        assert_eq!(
            layout::escape(&[38, 60, 34, 0xd800]).unwrap(),
            concat(&[&u("&amp;&lt;&quot;"), &[0xd800]])
        );
    }
    #[test]
    fn resource_refusal_precedes_stack_or_html_exhaustion() {
        assert!(parser::parse(&u(&("\\sqrt ".repeat(180) + "x")), &u("engine error")).is_err());
        assert!(parser::parse(
            &u(&("x".to_owned() + &"'_a".repeat(2000))),
            &u("engine error")
        )
        .is_err());
        assert!(parser::parse(
            &u(&("x".to_owned() + &"'_a".repeat(10))),
            &u("engine error")
        )
        .is_ok());
        assert!(layout::escape(&vec![38; 250_001]).is_err());
        let bad =
            json!({"k":"matrix","rows":vec![json!([]);20_001],"left":[],"right":[],"align":"c"});
        assert!(layout::render(&bad, "T", None, None).is_err());
        let mut deep = json!({"k":"text","s":u("x")});
        for _ in 0..120 {
            let mut map = serde_json::Map::new();
            map.insert("k".into(), json!("sqrt"));
            map.insert("body".into(), deep);
            deep = Value::Object(map);
        }
        assert!(layout::render(&deep, "T", None, None).is_err());
        assert_eq!(
            dispatch(&json!({"op":"type.math.num","value":2})).unwrap()["value"],
            "2"
        );
    }
}
