// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Space-specific derived indexes and positional block trees. The host sends
//! identities and lexical link targets, never document bodies or assets.
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
struct Ordered<T> {
    entries: Vec<(String, T)>,
    positions: BTreeMap<String, usize>,
}
impl<T> Ordered<T> {
    fn new() -> Self {
        Self {
            entries: Vec::new(),
            positions: BTreeMap::new(),
        }
    }
    fn get(&self, id: &str) -> Option<&T> {
        self.positions.get(id).map(|p| &self.entries[*p].1)
    }
    fn set(&mut self, id: &str, value: T) {
        if let Some(position) = self.positions.get(id) {
            self.entries[*position].1 = value;
        } else {
            self.positions.insert(id.to_owned(), self.entries.len());
            self.entries.push((id.to_owned(), value));
        }
    }
}
impl<T> Ordered<Vec<T>> {
    fn append(&mut self, id: &str, value: T) {
        if let Some(position) = self.positions.get(id) {
            self.entries[*position].1.push(value);
        } else {
            self.set(id, vec![value]);
        }
    }
}

fn id(value: &Value) -> Option<&str> {
    value["id"].as_str()
}
fn blocks(request: &Value) -> Option<&Vec<Value>> {
    request["blocks"]
        .as_array()
        .filter(|a| a.iter().all(|b| id(b).is_some()))
}
fn parents(blocks: &[Value]) -> Ordered<Option<String>> {
    let mut seen = BTreeSet::new();
    let mut out = Ordered::new();
    for block in blocks {
        let block_id = id(block).expect("validated block id");
        let parent = block["parent"]
            .as_str()
            .filter(|p| seen.contains(*p))
            .map(str::to_owned);
        out.set(block_id, parent);
        seen.insert(block_id);
    }
    out
}
fn descendants(blocks: &[Value], target: &str) -> Vec<String> {
    let effective = parents(blocks);
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for block in blocks {
        let block_id = id(block).expect("validated block id");
        if effective
            .get(block_id)
            .and_then(Option::as_deref)
            .is_some_and(|p| p == target || seen.contains(p))
            && seen.insert(block_id.to_owned())
        {
            out.push(block_id.to_owned());
        }
    }
    out
}
fn link_target<'a>(raw: &'a str, pages: &Ordered<usize>) -> &'a str {
    if pages.get(raw).is_some() {
        return raw;
    }
    match raw.rfind('/') {
        Some(at) if at > 0 => &raw[..at],
        _ => raw,
    }
}
fn index(pages: &[Value]) -> Option<Value> {
    let mut page_positions = Ordered::new();
    let mut child_positions: Ordered<Vec<usize>> = Ordered::new();
    let mut block_positions = Ordered::new();
    let mut backlinks: Ordered<Vec<[usize; 2]>> = Ordered::new();
    for (p, page) in pages.iter().enumerate() {
        page_positions.set(id(page)?, p);
    }
    for (p, page) in pages.iter().enumerate() {
        let parent = page["parent"]
            .as_str()
            .filter(|p| !p.is_empty() && page_positions.get(p).is_some())
            .unwrap_or("");
        child_positions.append(parent, p);
        for (b, block) in page["blocks"].as_array()?.iter().enumerate() {
            block_positions.set(id(block)?, [p, b]);
            for link in block["links"].as_array()? {
                backlinks.append(link_target(link.as_str()?, &page_positions), [p, b]);
            }
            if let Some(reference) = block["pageRef"].as_str() {
                backlinks.append(reference, [p, b]);
            }
        }
    }
    Some(json!({
        "pages": page_positions.entries,
        "children": child_positions.entries,
        "blocks": block_positions.entries.into_iter().map(|(id, [p,b])|json!([id,p,b])).collect::<Vec<_>>(),
        "backlinks": backlinks.entries,
    }))
}
fn refused() -> Value {
    json!({"ok":false,"error":{"code":"spaces_index_input","message":"space index needs identity-only page and block arrays"}})
}

pub fn dispatch(request: &Value) -> Option<Value> {
    let op = request["op"].as_str()?;
    let result = match op {
        "spaces.parents" => blocks(request).map(|blocks| json!(parents(blocks).entries)),
        "spaces.descendants" => blocks(request)
            .zip(request["id"].as_str())
            .map(|(blocks, id)| json!(descendants(blocks, id))),
        "spaces.index" => request["pages"].as_array().and_then(|pages| index(pages)),
        _ => return None,
    };
    Some(match result {
        Some(result) => json!({"ok":true,"result":result}),
        None => refused(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn positional_parents_never_follow_a_later_or_missing_block() {
        let request = json!({"op":"spaces.parents","blocks":[{"id":"early","parent":"later"},{"id":"later","parent":"early"},{"id":"last","parent":"missing"}]});
        assert_eq!(
            dispatch(&request).unwrap()["result"],
            json!([["early", null], ["later", "early"], ["last", null]])
        );
    }
    #[test]
    fn invalid_inputs_are_data_and_unknown_operations_fall_through() {
        assert!(dispatch(&json!({"op":"unknown"})).is_none());
        for request in [
            json!({"op":"spaces.index","pages":[{"id":"p"}]}),
            json!({"op":"spaces.parents","blocks":[null]}),
            json!({"op":"spaces.descendants","blocks":[]}),
        ] {
            assert_eq!(dispatch(&request).unwrap()["ok"], false);
        }
    }
}
