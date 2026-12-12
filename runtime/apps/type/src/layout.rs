// SPDX-License-Identifier: MIT
//! Paragraph/page geometry and measured-line atoms. No DOM or font estimates.
use serde_json::{json, Map, Value};
use std::collections::HashMap;

pub(super) fn error(message: &str) -> Value {
    json!({"ok":false,"error":{"code":"invalid_layout","message":message}})
}
pub(super) fn number(v: &Value) -> Result<f64, &'static str> {
    v.as_f64()
        .filter(|n| n.is_finite())
        .ok_or("finite number required")
}
pub(super) fn round(n: f64) -> f64 {
    let floor = n.floor();
    let rounded = if n - floor < 0.5 { floor } else { floor + 1.0 };
    if rounded == 0.0 && n.is_sign_negative() {
        -0.0
    } else {
        rounded
    }
}
pub(super) fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|n| n != 0.0),
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}

#[derive(Clone, Debug)]
pub(super) struct Line {
    pub top: f64,
    pub bottom: f64,
    pub id: Option<String>,
}
#[derive(Clone, Debug)]
pub(super) struct Atom {
    pub top: f64,
    pub bottom: f64,
    pub lines: Vec<usize>,
    pub forced: bool,
}
pub(super) fn lines(value: &Value) -> Result<Vec<Line>, &'static str> {
    let a = value.as_array().ok_or("boxes must be an array")?;
    if a.len() > 100_000 {
        return Err("too many line boxes");
    }
    a.iter()
        .map(|v| {
            let id = match v.get("id") {
                None => None,
                Some(Value::String(s)) => Some(s.clone()),
                _ => return Err("line id must be a string or absent"),
            };
            Ok(Line {
                top: number(&v["top"])?,
                bottom: number(&v["bottom"])?,
                id,
            })
        })
        .collect()
}
pub(super) fn atomize(body: &Value, boxes: &[Line]) -> Result<Vec<Atom>, &'static str> {
    let body = body.as_array().ok_or("body hints must be an array")?;
    if body.len() > 100_000 {
        return Err("too many body hints");
    }
    let mut props = HashMap::new();
    for b in body {
        let id = b["id"].as_str().ok_or("block id must be a string")?;
        props.insert(
            id,
            (
                truthy(&b["keepNext"]),
                truthy(&b["keepTogether"]),
                truthy(&b["breakBefore"]),
            ),
        );
    }
    let hints = |id: Option<&str>| {
        id.filter(|s| !s.is_empty())
            .and_then(|s| props.get(s))
            .copied()
            .unwrap_or_default()
    };
    let mut runs: Vec<Vec<usize>> = vec![];
    for (i, b) in boxes.iter().enumerate() {
        let same = runs.last().is_some_and(|r| {
            b.id.as_deref()
                .is_some_and(|id| !id.is_empty() && boxes[r[0]].id.as_deref() == Some(id))
        });
        if same {
            runs.last_mut().unwrap().push(i);
        } else {
            runs.push(vec![i]);
        }
    }
    let mut out = vec![];
    let mut i = 0;
    while i < runs.len() {
        let first = i;
        let mut forced = hints(boxes[runs[i][0]].id.as_deref()).2;
        let mut ids = runs[i].clone();
        while i + 1 < runs.len() {
            let here = hints(boxes[runs[i][0]].id.as_deref());
            let next = hints(boxes[runs[i + 1][0]].id.as_deref());
            if !here.0 || next.2 {
                break;
            }
            i += 1;
            ids.extend_from_slice(&runs[i]);
        }
        if i > first || hints(boxes[runs[first][0]].id.as_deref()).1 {
            out.push(Atom {
                top: ids
                    .iter()
                    .map(|i| boxes[*i].top)
                    .fold(f64::INFINITY, f64::min),
                bottom: ids
                    .iter()
                    .map(|i| boxes[*i].bottom)
                    .fold(f64::NEG_INFINITY, f64::max),
                lines: ids,
                forced,
            });
        } else {
            for idx in ids {
                out.push(Atom {
                    top: boxes[idx].top,
                    bottom: boxes[idx].bottom,
                    lines: vec![idx],
                    forced,
                });
                forced = false;
            }
        }
        i += 1;
    }
    Ok(out)
}
pub(super) fn break_y(atoms: &[Atom], boxes: &[Line], start: f64, avail: f64) -> f64 {
    for a in atoms {
        if a.top < start - 0.5 {
            continue;
        }
        if a.forced && a.top > start + 0.5 {
            return a.top;
        }
        if a.bottom - start > avail {
            if a.top > start + 0.5 {
                return a.top;
            }
            for idx in &a.lines {
                let l = &boxes[*idx];
                if l.bottom - start > avail && l.top > start + 0.5 {
                    return l.top;
                }
            }
            return f64::INFINITY;
        }
    }
    f64::INFINITY
}

const KEYS: [&str; 5] = ["align", "sb", "sa", "lh", "ind"];
const FLAGS: [&str; 3] = ["keepNext", "keepTogether", "breakBefore"];
fn defaults() -> Value {
    json!({"align":"justify","sb":0,"sa":10,"lh":1.62,"ind":23.8})
}
fn effective(d: &Value, p: Option<&Value>) -> Value {
    let mut out = defaults();
    for k in KEYS {
        let v = p
            .and_then(|p| p.get(k))
            .filter(|v| !v.is_null())
            .or_else(|| d.get(k));
        if let Some(v) = v {
            out[k] = v.clone();
        }
    }
    out
}
fn same(a: &Value, b: &Value) -> bool {
    if a.is_number() && b.is_number() {
        a.as_f64() == b.as_f64()
    } else {
        a == b
    }
}
fn css_value(v: &Value, lo: f64, hi: f64) -> Option<Value> {
    v.as_f64()
        .filter(|v| v.is_finite() && *v >= lo && *v <= hi)
        .map(|_| v.clone())
}
fn align(v: &Value) -> Option<Value> {
    v.as_str()
        .filter(|s| matches!(*s, "left" | "center" | "right" | "justify"))
        .map(|_| v.clone())
}
fn paragraph(req: &Value) -> Result<Value, &'static str> {
    let d = &req["doc"];
    let p = &req["props"];
    Ok(
        match req["action"].as_str().ok_or("paragraph action required")? {
            "effective" => effective(d, Some(p)),
            "docEffective" => effective(d, None),
            "writeProps" => {
                let def = effective(d, None);
                let patch = &req["patch"];
                let keys = req["keys"].as_array().ok_or("patch keys required")?;
                let mut set = Map::new();
                let mut remove = vec![];
                for k in KEYS {
                    if !keys.iter().any(|v| v.as_str() == Some(k)) {
                        continue;
                    }
                    match patch.get(k) {
                        None => remove.push(k),
                        Some(v) if same(v, &def[k]) => remove.push(k),
                        Some(v) => {
                            set.insert(k.into(), v.clone());
                        }
                    }
                }
                for k in FLAGS {
                    if !keys.iter().any(|v| v.as_str() == Some(k)) {
                        continue;
                    }
                    if truthy(&patch[k]) {
                        set.insert(k.into(), Value::Bool(true));
                    } else {
                        remove.push(k);
                    }
                }
                json!({"set":set,"remove":remove})
            }
            // The host performs JavaScript's number->CSS spelling, not decisions.
            "docVars" => {
                let mut out = Map::new();
                if truthy(&d["align"]) {
                    out.insert("--lay-align".into(), d["align"].clone());
                }
                for (key, css) in [
                    ("lh", "--lay-lh"),
                    ("sb", "--lay-sb"),
                    ("sa", "--lay-sa"),
                    ("ind", "--lay-ind"),
                ] {
                    if let Some(v) = d.get(key) {
                        out.insert(css.into(), v.clone());
                    }
                }
                Value::Object(out)
            }
            "blockStyle" => {
                let mut out = vec![];
                if let Some(v) = align(&p["align"]) {
                    out.push(json!(["text-align", v, ""]));
                }
                for (key, css, lo, hi, suffix) in [
                    ("lh", "line-height", 0.5, 4.0, ""),
                    ("sb", "margin-top", 0.0, 2000.0, "px"),
                    ("sa", "margin-bottom", 0.0, 2000.0, "px"),
                    ("ind", "text-indent", -2000.0, 2000.0, "px"),
                ] {
                    if let Some(v) = css_value(&p[key], lo, hi) {
                        out.push(json!([css, v, suffix]));
                        if key == "sb" {
                            out.push(json!(["padding-top", 0, ""]));
                        }
                    }
                }
                Value::Array(out)
            }
            _ => return Err("unknown paragraph action"),
        },
    )
}
fn geometry(req: &Value) -> Result<Value, &'static str> {
    let action = req["action"].as_str().ok_or("geometry action required")?;
    let unit = || match req["unit"].as_str() {
        Some("in") => Ok(96.0),
        Some("mm") => Ok(96.0 / 25.4),
        _ => Err("unknown unit"),
    };
    if matches!(action, "toUnit" | "fromUnit" | "formatLen") {
        let n = number(&req["value"])?;
        let per = unit()?;
        let v = match action {
            "fromUnit" => n * per,
            "formatLen" => {
                let v = n / per;
                if per == 96.0 {
                    round(v * 100.0) / 100.0
                } else {
                    round(v)
                }
            }
            _ => n / per,
        };
        return if v.is_finite() {
            Ok(json!(v))
        } else {
            Err("geometry overflow")
        };
    }
    if action == "unitFor" {
        let loc = req["locale"].as_str().ok_or("locale required")?;
        if !loc.is_ascii() {
            return Err("non ASCII locale uses compatibility path");
        }
        return Ok(json!(if loc
            .split('-')
            .any(|s| matches!(s.to_ascii_lowercase().as_str(), "us" | "ca" | "ph"))
        {
            "in"
        } else {
            "mm"
        }));
    }
    let p = &req["page"];
    let w = number(&p["width"])?;
    let h = number(&p["height"])?;
    let orientation = if w > h { "landscape" } else { "portrait" };
    if action == "orientationOf" {
        return Ok(json!(orientation));
    }
    if action == "matchSize" {
        return Ok([
            ("a4", 794.0, 1123.0),
            ("letter", 816.0, 1056.0),
            ("legal", 816.0, 1344.0),
        ]
        .iter()
        .find(|(_, a, b)| {
            ((w - a).abs() <= 1.0 && (h - b).abs() <= 1.0)
                || ((w - b).abs() <= 1.0 && (h - a).abs() <= 1.0)
        })
        .map(|(id, _, _)| json!(id))
        .unwrap_or(Value::Null));
    }
    if matches!(action, "withOrientation" | "withSize") {
        let o = req["orientation"].as_str().unwrap_or(orientation);
        if !matches!(o, "portrait" | "landscape") {
            return Err("unknown orientation");
        }
        let (a, b) = if action == "withSize" {
            match req["size"].as_str() {
                Some("a4") => (794.0, 1123.0),
                Some("letter") => (816.0, 1056.0),
                Some("legal") => (816.0, 1344.0),
                _ => return Err("unknown paper size"),
            }
        } else {
            (w, h)
        };
        let same = (if a > b { "landscape" } else { "portrait" }) == o;
        return Ok(if same {
            json!({"width":a,"height":b})
        } else {
            json!({"width":b,"height":a})
        });
    }
    if action == "withMargins" {
        let m = &req["margins"];
        let top = number(&m["top"])?;
        let bottom = number(&m["bottom"])?;
        let left = number(&m["left"])?;
        let right = number(&m["right"])?;
        return Ok(if (left - right).abs() <= 1.0 {
            json!({"set":{"marginTop":top,"marginBottom":bottom,"marginX":round(left)},"remove":["marginLeft","marginRight"]})
        } else {
            json!({"set":{"marginTop":top,"marginBottom":bottom,"marginX":round(left.min(right)),"marginLeft":round(left),"marginRight":round(right)},"remove":[]})
        });
    }
    let x = number(&p["marginX"])?;
    let top = number(&p["marginTop"])?;
    let bottom = number(&p["marginBottom"])?;
    let l = p
        .get("marginLeft")
        .filter(|v| !v.is_null())
        .map(number)
        .transpose()?
        .unwrap_or(x);
    let r = p
        .get("marginRight")
        .filter(|v| !v.is_null())
        .map(number)
        .transpose()?
        .unwrap_or(x);
    Ok(match action {
        "margins" => json!({"top":top,"bottom":bottom,"left":l,"right":r}),
        "contentBox" => json!({"width":w-l-r,"height":h-top-bottom}),
        "pageVars" => {
            json!({"--page-w":w,"--page-h":h,"--mar-x":x,"--mar-l":l,"--mar-r":r,"--mar-t":top,"--mar-b":bottom})
        }
        "validatePage" => {
            let fault = if w < 192.0 || h < 192.0 {
                Some("sheet-small")
            } else if w > 4608.0 || h > 4608.0 {
                Some("sheet-large")
            } else if w - l - r < 96.0 {
                Some("no-width")
            } else if h - top - bottom < 96.0 {
                Some("no-height")
            } else {
                None
            };
            match fault {
                Some(f) => json!({"ok":false,"fault":f}),
                None => json!({"ok":true}),
            }
        }
        _ => return Err("unknown geometry action"),
    })
}
pub(super) fn dispatch(req: &Value) -> Option<Value> {
    let result = match req["op"].as_str()? {
        "type.layout.geometry" => geometry(req),
        "type.layout.paragraph" => paragraph(req),
        "type.layout.atomize" => (|| {
            let b = lines(&req["boxes"])?;
            let atoms = atomize(&req["body"], &b)?;
            Ok(Value::Array(atoms.iter().map(|a|json!({"top":a.top,"bottom":a.bottom,"lines":a.lines,"forced":a.forced})).collect()))
        })(),
        "type.layout.breakY" => (|| {
            let mut boxes = vec![];
            let mut atoms = vec![];
            let input = req["atoms"].as_array().ok_or("atoms must be an array")?;
            if input.len() > 100_000 {
                return Err("too many atoms");
            }
            for a in input {
                let ls = lines(&a["lines"])?;
                let begin = boxes.len();
                boxes.extend(ls);
                if boxes.len() > 100_000 {
                    return Err("too many atom lines");
                }
                atoms.push(Atom {
                    top: number(&a["top"])?,
                    bottom: number(&a["bottom"])?,
                    forced: truthy(&a["forced"]),
                    lines: (begin..boxes.len()).collect(),
                });
            }
            Ok(json!(break_y(
                &atoms,
                &boxes,
                number(&req["start"])?,
                number(&req["avail"])?
            )))
        })(),
        _ => return None,
    };
    Some(match result {
        Ok(value) => json!({"ok":true,"value":value}),
        Err(e) => error(e),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rounds_like_javascript() {
        assert_eq!(round(0.49999999999999994), 0.0);
        assert_eq!(round(-1.5), -1.0);
    }
    #[test]
    fn break_and_chain() {
        let b=lines(&json!([{"top":0,"bottom":20,"id":"a"},{"top":20,"bottom":40,"id":"b"},{"top":40,"bottom":60,"id":"b"}])).unwrap();
        let a = atomize(&json!([{"id":"a","keepNext":true},{"id":"b"}]), &b).unwrap();
        assert_eq!(a.len(), 1);
        assert_eq!(break_y(&a, &b, 0.0, 30.0), 20.0);
        assert_eq!(break_y(&a, &b, 0.0, 1.0), 20.0);
    }
    #[test]
    fn write_deletes_defaults() {
        let v=paragraph(&json!({"action":"writeProps","doc":{},"keys":["sb","keepNext"],"patch":{"sb":0,"keepNext":false}})).unwrap();
        assert_eq!(v["remove"], json!(["sb", "keepNext"]));
    }
}
