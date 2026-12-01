// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors

//! Mail conversation grouping from reference metadata, never message sources.
//! Groups retain their initial encounter order; a separate order permutation
//! gives newest-first display without changing duplicate-id Map semantics.

use serde_json::{json, Value};
use std::collections::BTreeMap;

type Result<T> = std::result::Result<T, &'static str>;

#[derive(Default)]
struct UnionFind {
    keys: BTreeMap<String, usize>,
    parent: Vec<usize>,
}

impl UnionFind {
    fn node(&mut self, key: String) -> usize {
        if let Some(&index) = self.keys.get(&key) {
            return index;
        }
        let index = self.parent.len();
        self.parent.push(index);
        self.keys.insert(key, index);
        index
    }

    fn find(&mut self, mut index: usize) -> usize {
        while self.parent[index] != index {
            self.parent[index] = self.parent[self.parent[index]];
            index = self.parent[index];
        }
        index
    }

    fn union(&mut self, a: usize, b: usize) {
        let a = self.find(a);
        let b = self.find(b);
        if a != b {
            self.parent[b] = a;
        }
    }
}

fn threads(request: &Value) -> Result<Value> {
    let folders = request["folders"]
        .as_array()
        .ok_or("folders must be an array")?;
    let mut tree = UnionFind::default();
    let mut nodes = Vec::new();
    let mut times = Vec::new();
    for folder in folders {
        let folder_id = folder["id"].as_str().ok_or("folder id must be a string")?;
        let space = if matches!(
            folder.get("role").and_then(Value::as_str),
            Some("trash" | "spam")
        ) {
            format!("{folder_id}\0")
        } else {
            String::new()
        };
        let messages = folder["messages"]
            .as_array()
            .ok_or("folder messages must be an array")?;
        for message in messages {
            let id = message["id"]
                .as_str()
                .ok_or("message id must be a string")?;
            let message_id = message["msgid"]
                .as_str()
                .ok_or("Message-ID must be a string")?;
            let references = message["refs"]
                .as_array()
                .ok_or("references must be an array")?;
            let time = message["when"]
                .as_f64()
                .filter(|n| n.is_finite())
                .ok_or("message time must be finite")?;
            let key = if message_id.is_empty() {
                format!("{space}s:{id}")
            } else {
                format!("{space}i:{message_id}")
            };
            let node = tree.node(key);
            for reference in references {
                let reference = reference.as_str().ok_or("reference must be a string")?;
                if !reference.is_empty() {
                    let parent = tree.node(format!("{space}i:{reference}"));
                    tree.union(node, parent);
                }
            }
            nodes.push(node);
            times.push(time);
        }
    }

    let mut groups: Vec<Vec<usize>> = Vec::new();
    let mut group_positions = BTreeMap::new();
    for (index, node) in nodes.into_iter().enumerate() {
        let root = tree.find(node);
        let position = *group_positions.entry(root).or_insert_with(|| {
            groups.push(Vec::new());
            groups.len() - 1
        });
        groups[position].push(index);
    }
    for group in &mut groups {
        group.sort_by(|&a, &b| times[a].partial_cmp(&times[b]).expect("finite timestamps"));
    }
    let mut order: Vec<usize> = (0..groups.len()).collect();
    order.sort_by(|&a, &b| {
        let a = *groups[a].last().expect("nonempty group");
        let b = *groups[b].last().expect("nonempty group");
        times[b].partial_cmp(&times[a]).expect("finite timestamps")
    });
    Ok(json!({"ok":true,"groups":groups,"order":order}))
}

pub fn dispatch(request: &Value) -> Option<Value> {
    if request.get("op").and_then(Value::as_str) != Some("mail.threads") {
        return None;
    }
    Some(match threads(request) {
        Ok(reply) => reply,
        Err(message) => {
            json!({"ok":false,"error":{"code":"invalid_mail_projection","message":message}})
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn references_join_across_folders_and_through_a_missing_middle() {
        let result = threads(&json!({"folders":[
            {"id":"in","messages":[{"id":"a","msgid":"a@x","refs":[],"when":1},{"id":"c","msgid":"c@x","refs":["missing","a@x"],"when":3}]},
            {"id":"sent","messages":[{"id":"b","msgid":"b@x","refs":["missing"],"when":2},{"id":"new","msgid":"new@x","refs":[],"when":4}]}
        ]})).unwrap();
        assert_eq!(
            result,
            json!({"ok":true,"groups":[[0,2,1],[3]],"order":[1,0]})
        );
    }

    #[test]
    fn spam_and_each_trash_folder_have_separate_reference_namespaces() {
        let message = json!({"id":"same","msgid":"quoted@x","refs":[],"when":1});
        let result = threads(&json!({"folders":[
            {"id":"in","messages":[message]}, {"id":"trash1","role":"trash","messages":[message]},
            {"id":"trash2","role":"trash","messages":[message]}, {"id":"spam","role":"spam","messages":[message]}
        ]})).unwrap();
        assert_eq!(result["groups"], json!([[0], [1], [2], [3]]));
        assert_eq!(result["order"], json!([0, 1, 2, 3]));
    }

    #[test]
    fn missing_ids_stay_separate_and_all_ties_keep_original_order() {
        let result = threads(&json!({"folders":[{"id":"中文","messages":[
            {"id":"a","msgid":"","refs":[],"when":0},{"id":"b","msgid":"","refs":[],"when":0},
            {"id":"c","msgid":"c","refs":["b"],"when":0},{"id":"d","msgid":"d","refs":["c"],"when":0}
        ]}]})).unwrap();
        assert_eq!(result["groups"], json!([[0], [1], [2, 3]]));
        assert_eq!(result["order"], json!([0, 1, 2]));
    }

    #[test]
    fn cycles_duplicates_and_empty_reference_are_safe() {
        let result = threads(&json!({"folders":[{"id":"in","messages":[
            {"id":"a","msgid":"a","refs":["b", ""],"when":-2},{"id":"b","msgid":"b","refs":["a"],"when":-1},
            {"id":"duplicate","msgid":"a","refs":[],"when":-3}
        ]}]})).unwrap();
        assert_eq!(result["groups"], json!([[2, 0, 1]]));
        assert_eq!(
            threads(&json!({"folders":[]})).unwrap()["groups"],
            json!([])
        );
        assert_eq!(
            dispatch(&json!({"op":"mail.threads", "folders":[{}]})).unwrap()["ok"],
            false
        );
        assert!(dispatch(&json!({"op":"talk.thread"})).is_none());
    }
}
