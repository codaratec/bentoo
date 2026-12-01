// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors

//! Conversation-derived state. The browser retains the actual message objects,
//! DOM, reader storage and synchronization. Only small projections cross this
//! boundary; no asset bytes or credentials are needed.

use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

const REACTIONS: [&str; 6] = ["👍", "❤️", "😂", "🎉", "👀", "✅"];
type Result<T> = std::result::Result<T, &'static str>;

fn messages(request: &Value) -> Result<&Vec<Value>> {
    let values = request["messages"]
        .as_array()
        .ok_or("messages must be an array")?;
    if values
        .iter()
        .any(|m| m.get("id").and_then(Value::as_str).is_none())
    {
        return Err("each message needs a string id");
    }
    Ok(values)
}

fn string<'a>(request: &'a Value, field: &str) -> Result<&'a str> {
    request
        .get(field)
        .and_then(Value::as_str)
        .ok_or("missing string parameter")
}

/// Match threadRoots: duplicate ids use the last parent position, insertion
/// order follows the walk, and cycles root at their first channel member.
fn roots(messages: &[Value]) -> Vec<(String, String)> {
    let positions: BTreeMap<&str, usize> = messages
        .iter()
        .enumerate()
        .map(|(i, m)| (m["id"].as_str().expect("validated id"), i))
        .collect();
    let mut output: Vec<(String, String)> = Vec::new();
    let mut known: BTreeMap<&str, String> = BTreeMap::new();
    for message in messages {
        let id = message["id"].as_str().expect("validated id");
        if known.contains_key(id) {
            continue;
        }
        let mut path: Vec<&str> = Vec::new();
        let mut seen = BTreeSet::new();
        let mut current = message;
        let root = loop {
            let id = current["id"].as_str().expect("validated id");
            path.push(id);
            seen.insert(id);
            let parent = current
                .get("re")
                .and_then(Value::as_str)
                .and_then(|id| positions.get(id))
                .map(|i| &messages[*i]);
            let Some(parent) = parent else {
                break id.to_owned();
            };
            let parent_id = parent["id"].as_str().expect("validated id");
            if let Some(root) = known.get(parent_id) {
                break root.clone();
            }
            if seen.contains(parent_id) {
                let start = path
                    .iter()
                    .position(|id| *id == parent_id)
                    .expect("seen path member");
                let first = path[start..]
                    .iter()
                    .copied()
                    .reduce(|a, b| if positions[a] <= positions[b] { a } else { b })
                    .expect("nonempty cycle");
                break first.to_owned();
            }
            current = parent;
        };
        for id in path {
            // A known parent terminates the walk before it enters path, and
            // cycles terminate before revisiting a member. Every path id is new.
            output.push((id.to_owned(), root.clone()));
            known.insert(id, root.clone());
        }
    }
    output
}

fn thread_roots(request: &Value) -> Result<Value> {
    Ok(json!({"ok":true,"roots":roots(messages(request)?)}))
}

fn thread(request: &Value) -> Result<Value> {
    let messages = messages(request)?;
    let id = string(request, "id")?;
    if !messages.iter().any(|m| m["id"].as_str() == Some(id)) {
        return Ok(json!({"ok":true,"root":null,"indices":[]}));
    }
    let roots = roots(messages);
    let roots: BTreeMap<&str, &str> = roots
        .iter()
        .map(|(id, root)| (id.as_str(), root.as_str()))
        .collect();
    let root = roots.get(id).copied().expect("every message has a root");
    let mut indices = Vec::new();
    if let Some(top) = messages.iter().position(|m| m["id"].as_str() == Some(root)) {
        indices.push(top);
    }
    for (i, message) in messages.iter().enumerate() {
        let id = message["id"].as_str().expect("validated id");
        if id != root && roots.get(id).copied() == Some(root) {
            indices.push(i);
        }
    }
    Ok(json!({"ok":true,"root":root,"indices":indices}))
}

fn thread_summary(request: &Value) -> Result<Value> {
    let messages = messages(request)?;
    let roots = roots(messages);
    let roots: BTreeMap<&str, &str> = roots
        .iter()
        .map(|(id, root)| (id.as_str(), root.as_str()))
        .collect();
    let mut output: Vec<(&str, Value)> = Vec::new();
    let mut positions: BTreeMap<&str, usize> = BTreeMap::new();
    for (message_index, message) in messages.iter().enumerate() {
        let id = message["id"].as_str().expect("validated id");
        let root = roots[id];
        if root == id {
            continue;
        }
        let at = message
            .get("at")
            .and_then(Value::as_f64)
            .filter(|at| at.is_finite())
            .ok_or("thread summary needs finite message timestamps")?;
        if let Some(&position) = positions.get(root) {
            let summary: &mut Value = &mut output[position].1;
            let count = summary["n"].as_u64().expect("summary count");
            *summary = json!({"n":count + 1,"last":at,"lastIndex":message_index});
        } else {
            positions.insert(root, output.len());
            output.push((root, json!({"n":1,"last":at,"lastIndex":message_index})));
        }
    }
    Ok(json!({"ok":true,"summaries":output}))
}

fn reactions(request: &Value) -> Result<Value> {
    let id = string(request, "messageId")?;
    let keys = request["keys"]
        .as_array()
        .ok_or("reaction keys must be an array")?;
    let prefix = format!("{id} ");
    let mut groups: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for key in keys {
        let key = key.as_str().ok_or("reaction keys must be strings")?;
        let Some(rest) = key.strip_prefix(&prefix) else {
            continue;
        };
        let Some(at) = rest.find(' ') else {
            continue;
        };
        if at == 0 {
            continue;
        }
        groups.entry(&rest[..at]).or_default().push(&rest[at + 1..]);
    }
    let output: Vec<Value> = REACTIONS
        .iter()
        .filter_map(|emoji| groups.get(emoji).map(|by| json!({"emoji":emoji,"by":by})))
        .collect();
    Ok(json!({"ok":true,"reactions":output}))
}

fn pins(request: &Value) -> Result<Value> {
    let messages = messages(request)?;
    let Some(pins) = request.get("pins").and_then(Value::as_object) else {
        return Ok(json!({"ok":true,"pins":[]}));
    };
    let mut output: Vec<(usize, &str, f64)> = Vec::new();
    for (index, message) in messages.iter().enumerate() {
        let id = message["id"].as_str().expect("validated id");
        let Some(pin) = pins.get(id).and_then(Value::as_object) else {
            continue;
        };
        let by = pin.get("by").and_then(Value::as_str).unwrap_or("");
        let at = pin
            .get("at")
            .and_then(Value::as_f64)
            .filter(|at| at.is_finite())
            .unwrap_or(0.0);
        output.push((index, by, at));
    }
    // JS strings compare UTF-16 units. Equal times and ids retain channel order.
    output.sort_by(|a, b| {
        b.2.partial_cmp(&a.2).expect("finite time").then_with(|| {
            messages[a.0]["id"]
                .as_str()
                .expect("id")
                .encode_utf16()
                .cmp(messages[b.0]["id"].as_str().expect("id").encode_utf16())
        })
    });
    Ok(
        json!({"ok":true,"pins":output.into_iter().map(|(index, by, at)| json!({"index":index,"by":by,"at":at})).collect::<Vec<_>>()}),
    )
}

fn unread(request: &Value) -> Result<Value> {
    let messages = messages(request)?;
    let self_id = string(request, "self")?;
    let start = match request.get("mark") {
        None => 0,
        Some(Value::String(mark)) => {
            match messages.iter().position(|m| m["id"].as_str() == Some(mark)) {
                Some(index) => index + 1,
                None => return Ok(json!({"ok":true,"unread":0,"mentions":0})),
            }
        }
        _ => return Err("read mark must be a string or absent"),
    };
    let mut unread = 0;
    let mut mentions = 0;
    for message in &messages[start..] {
        let by = message
            .get("by")
            .and_then(Value::as_str)
            .ok_or("message author must be a string")?;
        if by == self_id {
            continue;
        }
        unread += 1;
        if message
            .get("mentions")
            .and_then(Value::as_array)
            .is_some_and(|ids| {
                ids.iter().any(|id| {
                    id.as_str()
                        .is_some_and(|id| !id.is_empty() && id == self_id)
                })
            })
        {
            mentions += 1;
        }
    }
    Ok(json!({"ok":true,"unread":unread,"mentions":mentions}))
}

/// Unknown operations fall through to the shared document runtime. All these
/// operations are read-only and return errors for malformed input projections.
pub fn dispatch(request: &Value) -> Option<Value> {
    let operation: fn(&Value) -> Result<Value> = match request.get("op").and_then(Value::as_str)? {
        "talk.threadRoots" => thread_roots,
        "talk.thread" => thread,
        "talk.threadSummary" => thread_summary,
        "talk.reactions" => reactions,
        "talk.pins" => pins,
        "talk.unread" => unread,
        _ => return None,
    };
    Some(match operation(request) {
        Ok(reply) => reply,
        Err(message) => {
            json!({"ok":false,"error":{"code":"invalid_talk_projection","message":message}})
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cycle_missing_parent_and_map_insertion_match_channel_order() {
        let messages = json!([{"id":"child","re":"b"},{"id":"a","re":"b"},{"id":"b","re":"a"},{"id":"broken","re":"deleted"},{"id":"last","re":"child"}]);
        assert_eq!(
            thread_roots(&json!({"messages":messages})).unwrap()["roots"],
            json!([
                ["child", "a"],
                ["b", "a"],
                ["a", "a"],
                ["broken", "broken"],
                ["last", "a"]
            ])
        );
        assert_eq!(
            thread(&json!({"messages":messages,"id":"last"})).unwrap()["indices"],
            json!([1, 0, 2, 4])
        );
    }
    #[test]
    fn duplicate_id_parent_uses_last_position_but_thread_top_uses_first() {
        let messages = json!([{"id":"root"},{"id":"same","re":"root"},{"id":"same","re":"other"},{"id":"other"}]);
        assert_eq!(
            thread(&json!({"messages":messages,"id":"same"})).unwrap()["indices"],
            json!([0, 1, 2])
        );
        assert_eq!(
            thread(&json!({"messages":messages,"id":"missing"})).unwrap()["indices"],
            json!([])
        );
    }
    #[test]
    fn summary_last_is_last_in_channel_not_largest_timestamp() {
        let messages =
            json!([{"id":"r","at":0},{"id":"a","re":"r","at":99},{"id":"b","re":"r","at":-5}]);
        assert_eq!(
            thread_summary(&json!({"messages":messages})).unwrap()["summaries"],
            json!([["r",{"n":2,"last":-5.0,"lastIndex":2}]])
        );
    }
    #[test]
    fn reactions_keep_duplicates_empty_author_and_fixed_emoji_order() {
        let result = reactions(&json!({"messageId":"m","keys":["m ✅ last","m 👍 one","m 👍 ","m 👍 one","m unknown x","m  x","other 👍 x"]})).unwrap();
        assert_eq!(
            result["reactions"],
            json!([{"emoji":"👍","by":["one","","one"]},{"emoji":"✅","by":["last"]}])
        );
    }
    #[test]
    fn pin_sort_uses_utf16_and_ignores_nonobjects_and_gone_messages() {
        let result = pins(&json!({"messages":[{"id":"\u{e000}"},{"id":"😀"},{"id":"bad"},{"id":"new"}],"pins":{"\u{e000}":{"by":"a","at":1},"😀":{"by":"b","at":1},"bad":[],"gone":{},"new":{"at":2}}})).unwrap();
        assert_eq!(
            result["pins"],
            json!([{"index":3,"by":"","at":2.0},{"index":1,"by":"b","at":1.0},{"index":0,"by":"a","at":1.0}])
        );
    }
    #[test]
    fn unread_uses_first_read_mark_position_and_excludes_self() {
        let messages = json!([{"id":"read","by":"other"},{"id":"new","by":"self","mentions":["self"]},{"id":"read","by":"other","mentions":["self",7]},{"id":"last","by":"other","mentions":"self"}]);
        assert_eq!(
            unread(&json!({"messages":messages,"self":"self","mark":"read"})).unwrap(),
            json!({"ok":true,"unread":2,"mentions":1})
        );
        assert_eq!(
            unread(&json!({"messages":messages,"self":"self","mark":"deleted"})).unwrap()["unread"],
            0
        );
        assert_eq!(
            unread(&json!({"messages":messages,"self":"self"})).unwrap()["unread"],
            3
        );
    }
    #[test]
    fn invalid_projection_errors_and_other_app_ops_fall_through() {
        assert!(dispatch(&json!({"op":"spaces.read"})).is_none());
        for op in [
            "talk.threadRoots",
            "talk.thread",
            "talk.threadSummary",
            "talk.pins",
            "talk.unread",
            "talk.reactions",
        ] {
            assert_eq!(dispatch(&json!({"op":op})).unwrap()["ok"], false);
        }
        assert_eq!(
            thread_roots(&json!({"messages":[]})).unwrap()["roots"],
            json!([])
        );
    }
}
