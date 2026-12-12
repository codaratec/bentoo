// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Structural movement of word-processor blocks. The browser keeps the actual
//! blocks; Rust returns ranges and permutations, preserving all object identity.
use serde_json::{json, Value};

fn kind(b: &Value) -> &str {
    b["kind"].as_str().unwrap_or("")
}
fn is_list(b: &Value) -> bool {
    matches!(kind(b), "ul" | "ol")
}
fn id(b: &Value) -> &str {
    b["id"].as_str().unwrap_or("")
}

#[derive(Clone, Copy)]
struct Unit {
    start: usize,
    end: usize,
}

fn unit_at(body: &[Value], mut i: usize) -> Unit {
    // A caption resolves to an earlier owner. Iterate rather than recurse so
    // arbitrarily long valid legacy caption chains cannot overflow the stack.
    loop {
        let b = &body[i];
        if kind(b) == "caption" {
            if let Some(of) = b["caption"]["of"].as_str().filter(|of| !of.is_empty()) {
                if let Some(owner) = body
                    .iter()
                    .position(|b| id(b) == of)
                    .filter(|owner| *owner < i)
                {
                    i = owner;
                    continue;
                }
            }
        }
        break;
    }
    let b = &body[i];
    let mut u = Unit {
        start: i,
        end: i + 1,
    };
    if kind(b) == "cell" && b["cell"].is_object() {
        let table = &b["cell"]["table"];
        while u.start > 0
            && kind(&body[u.start - 1]) == "cell"
            && &body[u.start - 1]["cell"]["table"] == table
        {
            u.start -= 1;
        }
        while u.end < body.len()
            && kind(&body[u.end]) == "cell"
            && &body[u.end]["cell"]["table"] == table
        {
            u.end += 1;
        }
    } else if is_list(b) {
        while u.start > 0 && is_list(&body[u.start - 1]) {
            u.start -= 1;
        }
        while u.end < body.len() && is_list(&body[u.end]) {
            u.end += 1;
        }
    }
    let ids: Vec<_> = body[u.start..u.end].iter().map(id).collect();
    while u.end < body.len() && kind(&body[u.end]) == "caption" {
        let of = body[u.end]["caption"]["of"].as_str().unwrap_or("");
        if of.is_empty() || !ids.contains(&of) {
            break;
        }
        // The JS Set is captured before absorbing captions: a caption pointing
        // at a preceding caption must not extend the same run.
        u.end += 1;
    }
    u
}

fn units(body: &[Value]) -> Vec<Unit> {
    let mut out = vec![];
    let mut i = 0;
    while i < body.len() {
        let u = unit_at(body, i);
        i = u.end.max(i + 1);
        out.push(u);
    }
    out
}
fn value(u: Unit, body: &[Value]) -> Value {
    json!({"start": u.start, "end": u.end, "id": id(&body[u.start])})
}

pub fn dispatch(req: &Value) -> Option<Value> {
    let op = req["op"].as_str()?;
    if !matches!(
        op,
        "type.unitAt" | "type.units" | "type.boundaries" | "type.moveUnit" | "type.moveUnitTo"
    ) {
        return None;
    }
    let Some(body) = req["body"].as_array() else {
        return Some(
            json!({"ok":false,"error":{"code":"invalid_body","message":"expected block projection"}}),
        );
    };
    if op == "type.unitAt" {
        let Some(i) = req["index"].as_i64() else {
            return Some(
                json!({"ok":false,"error":{"code":"invalid_index","message":"expected integer index"}}),
            );
        };
        if i == i64::MAX {
            return Some(
                json!({"ok":false,"error":{"code":"invalid_index","message":"index is outside the JavaScript integer range"}}),
            );
        }
        return Some(if i < 0 || i as u64 >= body.len() as u64 {
            json!({"ok":true,"unit":{"start":i,"end":i+1,"id":""}})
        } else {
            json!({"ok":true,"unit":value(unit_at(body, i as usize), body)})
        });
    }
    let list = units(body);
    if op == "type.units" {
        return Some(
            json!({"ok":true,"units":list.iter().map(|u| value(*u, body)).collect::<Vec<_>>()}),
        );
    }
    let edges: Vec<usize> = list
        .iter()
        .map(|u| u.start)
        .chain(std::iter::once(body.len()))
        .collect();
    if op == "type.boundaries" {
        return Some(json!({"ok":true,"boundaries":edges}));
    }
    let wanted = req["id"].as_str().unwrap_or("");
    let Some(i) = body.iter().position(|b| id(b) == wanted) else {
        return Some(json!({"ok":true,"order":null}));
    };
    let u = unit_at(body, i);
    let mut order: Vec<usize> = (0..body.len()).collect();
    if op == "type.moveUnit" {
        let Some(at) = list.iter().position(|item| item.start == u.start) else {
            return Some(json!({"ok":true,"order":null}));
        };
        let offset = req["dir"].as_i64().unwrap_or(0);
        let other = at as i64 + offset;
        if other < 0 || other as usize >= list.len() {
            return Some(json!({"ok":true,"order":null}));
        }
        let other = list[other as usize];
        let (start, sequence) = if offset == 1 {
            (
                u.start,
                (other.start..other.end)
                    .chain(u.start..u.end)
                    .collect::<Vec<_>>(),
            )
        } else {
            (
                other.start,
                (u.start..u.end)
                    .chain(other.start..other.end)
                    .collect::<Vec<_>>(),
            )
        };
        // Array.splice clamps deleteCount, including legacy documents whose
        // non-adjacent captions make unit ranges overlap.
        order.splice(start..(start + sequence.len()).min(order.len()), sequence);
    } else {
        let Some(target) = req["target"].as_f64() else {
            return Some(
                json!({"ok":false,"error":{"code":"invalid_target","message":"expected finite target"}}),
            );
        };
        let mut snapped = edges[0];
        for &edge in &edges {
            if (edge as f64 - target).abs() < (snapped as f64 - target).abs() {
                snapped = edge;
            }
        }
        if snapped == u.start || snapped == u.end {
            return Some(json!({"ok":true,"order":null}));
        }
        let block: Vec<_> = order.drain(u.start..u.end).collect();
        let at = if snapped > u.start {
            snapped as i64 - block.len() as i64
        } else {
            snapped as i64
        };
        let at = if at < 0 {
            (order.len() as i64 + at).max(0) as usize
        } else {
            (at as usize).min(order.len())
        };
        order.splice(at..at, block);
    }
    Some(json!({"ok":true,"order":order}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn captions_and_lists_move_without_tearing() {
        let body = json!([{"id":"p","kind":"para"},{"id":"a","kind":"ul"},{"id":"b","kind":"ol"},{"id":"c","kind":"caption","caption":{"of":"a"}},{"id":"z","kind":"para"}]);
        let out = dispatch(&json!({"op":"type.moveUnit","body":body,"id":"b","dir":1})).unwrap();
        assert_eq!(out["order"], json!([0, 4, 1, 2, 3]));
    }
    #[test]
    fn negative_index_and_drop_ties_match_original() {
        assert_eq!(
            dispatch(&json!({"op":"type.unitAt","body":[],"index":-1})).unwrap()["unit"],
            json!({"start":-1,"end":0,"id":""})
        );
        let body =
            json!([{"id":"a","kind":"para"},{"id":"b","kind":"para"},{"id":"c","kind":"para"}]);
        assert_eq!(
            dispatch(&json!({"op":"type.moveUnitTo","body":body,"id":"c","target":0.5})).unwrap()
                ["order"],
            json!([2, 0, 1])
        );
    }
}
