// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors

//! Shared document state and undo history, statically linked into each app.
//! App operations live in the corresponding app crate, never in this core.

use serde_json::{json, Value};
use std::collections::{BTreeMap, VecDeque};

pub const MAX_HISTORY: usize = 100;
/// Mirrors kernel/src/docfields.ts FROM_LIVE. Keep the integration rig checking
/// these together when the platform adds an identity or capability field.
pub const IDENTITY_FIELDS: [&str; 4] = ["docId", "collab", "readonly", "template"];

#[derive(Debug)]
pub(crate) struct Fault {
    code: &'static str,
    message: &'static str,
}

pub(crate) type Result<T> = std::result::Result<T, Fault>;

fn fault(code: &'static str, message: &'static str) -> Fault {
    Fault { code, message }
}

fn error_response(fault: Fault) -> Value {
    json!({"ok": false, "error": {"code": fault.code, "message": fault.message}})
}

fn validate_doc(doc: &Value) -> Result<()> {
    if doc.is_object() {
        Ok(())
    } else {
        Err(fault("invalid_document", "doc must be a JSON object"))
    }
}

/// Import content, preserving the live identity, including absent fields. All
/// other keys are retained verbatim, including fields unknown to this runtime.
fn keep_live_identity(mut incoming: Value, live: &Value) -> Value {
    let map = incoming
        .as_object_mut()
        .expect("document already validated");
    for key in IDENTITY_FIELDS {
        match live.get(key) {
            Some(value) => {
                map.insert(key.to_owned(), value.clone());
            }
            None => {
                map.shift_remove(key);
            }
        }
    }
    incoming
}

fn serialize_snapshot(doc: &Value) -> Result<String> {
    serde_json::to_string(doc).map_err(|_| {
        fault(
            "snapshot_serialization",
            "document snapshot could not be serialized",
        )
    })
}

fn parse_snapshot(snapshot: &str) -> Result<Value> {
    let doc: Value = serde_json::from_str(snapshot)
        .map_err(|_| fault("invalid_snapshot", "document snapshot could not be read"))?;
    if !doc.is_object() {
        return Err(fault(
            "invalid_snapshot",
            "document snapshot must be an object",
        ));
    }
    Ok(doc)
}

fn push_history(stack: &mut VecDeque<String>, snapshot: String) {
    if stack.len() == MAX_HISTORY {
        stack.pop_front();
    }
    stack.push_back(snapshot);
}

#[derive(Debug)]
struct Document {
    doc: Value,
    undo: VecDeque<String>,
    redo: VecDeque<String>,
}

impl Document {
    fn new(doc: Value) -> Self {
        Self {
            doc,
            undo: VecDeque::new(),
            redo: VecDeque::new(),
        }
    }

    fn checkpoint(&mut self, live: Option<&Value>) -> Result<()> {
        // Retain compact JSON strings like the original browser history,
        // instead of retaining a full allocation-heavy Value tree per entry.
        // Serialization completes before changing the live doc or either stack.
        let snapshot = serialize_snapshot(live.unwrap_or(&self.doc))?;
        if let Some(doc) = live {
            self.doc = doc.clone();
        }
        push_history(&mut self.undo, snapshot);
        self.redo.clear();
        Ok(())
    }

    fn response(&self, handle: u32, doc: Value) -> Value {
        json!({
            "ok": true,
            "handle": handle,
            "doc": doc,
            "undoDepth": self.undo.len(),
            "redoDepth": self.redo.len(),
            "historyBytes": self.undo.iter().chain(self.redo.iter()).map(|snapshot| snapshot.len() as u64).sum::<u64>(),
        })
    }

    fn restore(&mut self, undo: bool) -> Result<Option<Value>> {
        let (from, to) = if undo {
            (&mut self.undo, &mut self.redo)
        } else {
            (&mut self.redo, &mut self.undo)
        };
        let Some(snapshot) = from.back() else {
            return Ok(None);
        };
        // Parse the trusted snapshot and serialize the state to redo BEFORE
        // popping history, so any failure leaves live state and both stacks intact.
        let restored = keep_live_identity(parse_snapshot(snapshot)?, &self.doc);
        let current = serialize_snapshot(&self.doc)?;
        from.pop_back();
        push_history(to, current);
        self.doc = restored;
        Ok(Some(self.doc.clone()))
    }
}

/// An app owns its operation dispatcher and reports only compiled capabilities.
/// Unknown app operations return `None`; recognized operations return the complete
/// JSON success or error reply. Dispatchers must validate before changing state.
pub type AppDispatch = fn(&Value) -> Option<Value>;

#[derive(Clone, Copy, Debug)]
pub struct AppConfig {
    pub app: &'static str,
    pub name: &'static str,
    pub features: &'static [&'static str],
    pub dispatch: Option<AppDispatch>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            app: "core",
            name: "bentoo/core/runtime",
            features: &["document-state", "history"],
            dispatch: None,
        }
    }
}

/// Each instance has independent handles and history. A wasm module instance
/// holds one Runtime; native callers can construct any number of them.
#[derive(Debug)]
pub struct Runtime {
    app: AppConfig,
    documents: BTreeMap<u32, Document>,
    last_handle: u32,
}

impl Default for Runtime {
    fn default() -> Self {
        Self::for_app(AppConfig::default())
    }
}

impl Runtime {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn for_app(app: AppConfig) -> Self {
        Self {
            app,
            documents: BTreeMap::new(),
            last_handle: 0,
        }
    }

    /// JSON bytes in, JSON value out. Malformed requests never modify state.
    pub fn dispatch_json(&mut self, input: &[u8]) -> Value {
        match serde_json::from_slice(input) {
            Ok(request) => self.dispatch(request),
            Err(_) => error_response(fault("invalid_json", "request must be valid UTF-8 JSON")),
        }
    }

    pub fn dispatch(&mut self, request: Value) -> Value {
        match self.execute(&request) {
            Ok(response) => response,
            Err(error) => error_response(error),
        }
    }

    fn execute(&mut self, request: &Value) -> Result<Value> {
        let object = request
            .as_object()
            .ok_or_else(|| fault("invalid_request", "request must be a JSON object"))?;
        let op = object
            .get("op")
            .and_then(Value::as_str)
            .ok_or_else(|| fault("invalid_op", "op must be a string"))?;

        if op == "capabilities" {
            return Ok(json!({
                "ok": true,
                "protocol": 1,
                "app": self.app.app,
                "name": self.app.name,
                "features": self.app.features,
                "language": "rust",
                "version": env!("CARGO_PKG_VERSION"),
                "maxHistory": MAX_HISTORY,
                "identityFields": IDENTITY_FIELDS,
            }));
        }

        // This guard remains effective even if a caller wires an overly broad
        // dispatcher. Non-slides apps must never accept the slides protocol.
        if matches!(op, "view" | "navigate") && self.app.app != "slides" {
            return Err(fault("unknown_op", "unknown runtime operation"));
        }
        if let Some(dispatch) = self.app.dispatch {
            if let Some(response) = dispatch(request) {
                return Ok(response);
            }
        }

        if op == "create" {
            let doc = object
                .get("doc")
                .ok_or_else(|| fault("invalid_document", "doc is required"))?;
            validate_doc(doc)?;
            let handle = self
                .last_handle
                .checked_add(1)
                .ok_or_else(|| fault("handle_limit", "document handle space exhausted"))?;
            let document = Document::new(doc.clone());
            let response = document.response(handle, doc.clone());
            self.documents.insert(handle, document);
            self.last_handle = handle;
            return Ok(response);
        }

        if !matches!(
            op,
            "get"
                | "dispose"
                | "replace"
                | "commit"
                | "reconcile"
                | "checkpoint"
                | "undo"
                | "redo"
                | "history"
        ) {
            return Err(fault("unknown_op", "unknown runtime operation"));
        }

        let handle = object
            .get("handle")
            .and_then(Value::as_u64)
            .filter(|n| *n > 0 && *n <= u32::MAX as u64)
            .ok_or_else(|| fault("invalid_handle", "handle must be a positive u32 integer"))?
            as u32;

        // Validate all operation inputs before any history or document mutation.
        let incoming = object.get("doc");
        if matches!(op, "replace" | "commit" | "reconcile") {
            validate_doc(incoming.ok_or_else(|| fault("invalid_document", "doc is required"))?)?;
        } else if op == "checkpoint" {
            if let Some(doc) = incoming {
                validate_doc(doc)?;
            }
        }
        let checkpoint = if matches!(op, "replace" | "commit") {
            match object.get("checkpoint") {
                Some(Value::Bool(value)) => *value,
                None => op == "replace",
                _ => return Err(fault("invalid_checkpoint", "checkpoint must be a boolean")),
            }
        } else {
            false
        };

        let document = self
            .documents
            .get_mut(&handle)
            .ok_or_else(|| fault("unknown_handle", "document handle does not exist"))?;
        match op {
            "history" => {
                let stack = match object.get("stack").and_then(Value::as_str) {
                    Some("undo") => &document.undo,
                    Some("redo") => &document.redo,
                    _ => return Err(fault("invalid_stack", "stack must be undo or redo")),
                };
                let index = object
                    .get("index")
                    .and_then(Value::as_u64)
                    .and_then(|index| usize::try_from(index).ok())
                    .ok_or_else(|| {
                        fault(
                            "invalid_history_index",
                            "index must be a nonnegative integer",
                        )
                    })?;
                let snapshot = stack.get(index).ok_or_else(|| {
                    fault("history_index_out_of_range", "history index does not exist")
                })?;
                return Ok(document.response(handle, parse_snapshot(snapshot)?));
            }
            "dispose" => {
                self.documents.remove(&handle);
                return Ok(json!({"ok": true, "handle": handle}));
            }
            "replace" | "commit" => {
                let incoming = incoming.expect("document already validated").clone();
                let next = if op == "replace" {
                    keep_live_identity(incoming, &document.doc)
                } else {
                    incoming
                };
                if checkpoint {
                    document.checkpoint(None)?;
                } else if next != document.doc {
                    document.redo.clear();
                }
                document.doc = next;
            }
            "reconcile" => {
                // Synchronize mutations made in the browser before undo/redo.
                // This includes legitimate live identity changes. It creates no
                // history and deliberately preserves both history stacks.
                document.doc = incoming.expect("document already validated").clone();
            }
            "checkpoint" => {
                document.checkpoint(incoming)?;
            }
            "undo" | "redo" => {
                let restored = document.restore(op == "undo")?;
                return Ok(document.response(handle, restored.unwrap_or(Value::Null)));
            }
            "get" => {}
            _ => unreachable!("operation checked above"),
        }
        Ok(document.response(handle, document.doc.clone()))
    }
}

// The ABI has one implementation, but each cdylib declares its own exports and
// initializes an app-specific Runtime. The core never declares wasm exports.
#[cfg(target_arch = "wasm32")]
#[doc(hidden)]
pub mod abi;

/// Export the four raw JSON ABI functions for this app's runtime constructor.
/// Invoke once in a cdylib: `export_runtime!(crate::runtime());`.
#[macro_export]
macro_rules! export_runtime {
    ($runtime:expr) => {
        #[cfg(target_arch = "wasm32")]
        mod bentoo_abi {
            std::thread_local! {
                static STATE: std::cell::RefCell<$crate::abi::Abi> =
                    std::cell::RefCell::new($crate::abi::Abi::new($runtime));
            }

            #[unsafe(no_mangle)]
            pub extern "C" fn bentoo_alloc(len: u32) -> u32 {
                STATE.with(|state| state.borrow_mut().allocate(len))
            }

            #[unsafe(no_mangle)]
            pub extern "C" fn bentoo_dispatch(pointer: u32, len: u32) -> u32 {
                STATE.with(|state| state.borrow_mut().dispatch(pointer, len))
            }

            #[unsafe(no_mangle)]
            pub extern "C" fn bentoo_result_len() -> u32 {
                STATE.with(|state| state.borrow().result_len())
            }

            #[unsafe(no_mangle)]
            pub extern "C" fn bentoo_free(pointer: u32, len: u32) {
                STATE.with(|state| state.borrow_mut().free(pointer, len));
            }
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    fn create(runtime: &mut Runtime, doc: Value) -> u32 {
        let response = runtime.dispatch(json!({"op": "create", "doc": doc}));
        assert_eq!(response["ok"], true, "{response}");
        response["handle"].as_u64().unwrap() as u32
    }

    fn send(runtime: &mut Runtime, op: &str, handle: u32) -> Value {
        runtime.dispatch(json!({"op": op, "handle": handle}))
    }

    #[test]
    fn preserves_full_document_unknown_fields_unicode_and_nulls() {
        let mut runtime = Runtime::new();
        let doc = json!({
            "docId": "fixed-id", "format": "future/document", "version": 999,
            "title": "中文文档 🦀👩‍💻", "future": {"nested": [null, false, {"x": 1.25}]},
            "slides": [{"unknown": {"shape": "future", "nil": null}}],
        });
        let handle = create(&mut runtime, doc.clone());
        assert_eq!(send(&mut runtime, "get", handle)["doc"], doc);
        let replacement = json!({"docId": "other", "future": {"hello": "你好🌏", "nil": null}});
        let response =
            runtime.dispatch(json!({"op": "replace", "handle": handle, "doc": replacement}));
        assert_eq!(
            response["doc"],
            json!({"docId": "fixed-id", "future": {"hello": "你好🌏", "nil": null}})
        );
        assert_eq!(send(&mut runtime, "undo", handle)["doc"], doc);
    }

    #[test]
    fn replacement_and_history_keep_all_live_identity_fields() {
        let mut runtime = Runtime::new();
        let original = json!({"docId":"original", "collab":{"key":"old"}, "readonly":"view", "template":true, "title":"before"});
        let handle = create(&mut runtime, original);
        let replaced = runtime.dispatch(json!({"op":"replace", "handle":handle, "doc":{"docId":"foreign", "collab":{"key":"foreign"}, "readonly":false, "template":false, "title":"after"}}));
        assert_eq!(replaced["doc"]["docId"], "original");
        assert_eq!(replaced["doc"]["collab"], json!({"key":"old"}));
        assert_eq!(replaced["doc"]["readonly"], "view");
        assert_eq!(replaced["doc"]["template"], true);
        // A legitimate duplicate/share/mode change comes from the live caller.
        runtime.dispatch(json!({"op":"reconcile", "handle":handle, "doc":{"docId":"duplicate", "readonly":null, "title":"after"}}));
        let undone = send(&mut runtime, "undo", handle);
        assert_eq!(
            undone["doc"],
            json!({"docId":"duplicate", "readonly":null, "title":"before"})
        );
        let redone = send(&mut runtime, "redo", handle);
        assert_eq!(
            redone["doc"],
            json!({"docId":"duplicate", "readonly":null, "title":"after"})
        );
        // Commit also synchronizes live identity instead of freezing it forever.
        let committed = runtime.dispatch(json!({"op":"commit", "handle":handle, "doc":{"docId":"third", "collab":{"key":"new"}, "template":false}}));
        assert_eq!(committed["doc"]["docId"], "third");
        assert_eq!(committed["doc"]["collab"], json!({"key":"new"}));
    }

    #[test]
    fn foreign_identity_cannot_fill_missing_live_fields() {
        let mut runtime = Runtime::new();
        let handle = create(&mut runtime, json!({"title":"plain"}));
        let response = runtime.dispatch(json!({"op":"replace", "handle":handle, "doc":{"docId":"foreign", "collab":null, "readonly":true, "template":true, "future":7}}));
        assert_eq!(response["doc"], json!({"future":7}));
        assert_eq!(
            send(&mut runtime, "undo", handle)["doc"],
            json!({"title":"plain"})
        );
    }

    #[test]
    fn checkpoint_and_commits_group_edits_and_invalidate_redo() {
        let mut runtime = Runtime::new();
        let handle = create(&mut runtime, json!({"n":0}));
        send(&mut runtime, "checkpoint", handle);
        for n in 1..=3 {
            let response = runtime.dispatch(json!({"op":"commit", "handle":handle, "doc":{"n":n}}));
            assert_eq!(response["undoDepth"], 1);
        }
        assert_eq!(send(&mut runtime, "undo", handle)["doc"], json!({"n":0}));
        assert_eq!(send(&mut runtime, "redo", handle)["doc"], json!({"n":3}));
        send(&mut runtime, "undo", handle);
        let unchanged = runtime.dispatch(json!({"op":"commit", "handle":handle, "doc":{"n":0}}));
        assert_eq!(unchanged["redoDepth"], 1);
        let changed = runtime.dispatch(json!({"op":"commit", "handle":handle, "doc":{"n":9}}));
        assert_eq!(changed["redoDepth"], 0);
        assert!(send(&mut runtime, "redo", handle)["doc"].is_null());
        assert_eq!(send(&mut runtime, "get", handle)["doc"], json!({"n":9}));
    }

    #[test]
    fn explicit_checkpoint_options_and_live_snapshot_are_honored() {
        let mut runtime = Runtime::new();
        let handle = create(&mut runtime, json!({"docId":"first", "n":0}));
        runtime
            .dispatch(json!({"op":"checkpoint", "handle":handle, "doc":{"docId":"second", "n":1}}));
        runtime.dispatch(json!({"op":"commit", "handle":handle, "doc":{"docId":"second", "n":2}}));
        assert_eq!(
            send(&mut runtime, "undo", handle)["doc"],
            json!({"docId":"second", "n":1})
        );
        runtime
            .dispatch(json!({"op":"replace", "handle":handle, "doc":{"n":3}, "checkpoint":false}));
        assert!(send(&mut runtime, "undo", handle)["doc"].is_null());
        runtime.dispatch(json!({"op":"commit", "handle":handle, "doc":{"docId":"second", "n":4}, "checkpoint":true}));
        assert_eq!(
            send(&mut runtime, "undo", handle)["doc"],
            json!({"docId":"second", "n":3})
        );
    }

    #[test]
    fn history_has_a_hard_limit_of_one_hundred() {
        let mut runtime = Runtime::new();
        let handle = create(&mut runtime, json!({"n":0}));
        for n in 1..=125 {
            let response =
                runtime.dispatch(json!({"op":"replace", "handle":handle, "doc":{"n":n}}));
            assert_eq!(response["undoDepth"].as_u64().unwrap(), n.min(100));
        }
        let oldest =
            runtime.dispatch(json!({"op":"history", "handle":handle, "stack":"undo", "index":0}));
        assert_eq!(oldest["doc"], json!({"n":25}));
        assert_eq!(oldest["undoDepth"], 100);
        for n in (25..125).rev() {
            assert_eq!(send(&mut runtime, "undo", handle)["doc"], json!({"n":n}));
        }
        assert!(send(&mut runtime, "undo", handle)["doc"].is_null());
        assert_eq!(send(&mut runtime, "get", handle)["doc"], json!({"n":25}));
        for n in 26..=125 {
            assert_eq!(send(&mut runtime, "redo", handle)["doc"], json!({"n":n}));
        }
        assert!(send(&mut runtime, "redo", handle)["doc"].is_null());
    }

    #[test]
    fn history_getter_exports_oldest_to_newest_without_modifying_live_or_stacks() {
        let mut runtime = Runtime::new();
        let handle = create(&mut runtime, json!({"docId":"first", "n":0, "future":null}));
        for n in 1..=3 {
            runtime.dispatch(json!({"op":"replace", "handle":handle, "doc":{"n":n}}));
        }
        runtime
            .dispatch(json!({"op":"reconcile", "handle":handle, "doc":{"docId":"current", "n":3}}));
        send(&mut runtime, "undo", handle);
        send(&mut runtime, "undo", handle);
        let live_before = send(&mut runtime, "get", handle);
        assert_eq!(live_before["doc"], json!({"docId":"current", "n":1}));
        let oldest =
            runtime.dispatch(json!({"op":"history", "handle":handle, "stack":"undo", "index":0}));
        // Snapshot identity is exported unchanged, not replaced by current live
        // identity. The compatibility backend owns identity-safe restoration.
        assert_eq!(
            oldest["doc"],
            json!({"docId":"first", "n":0, "future":null})
        );
        assert_eq!(oldest["undoDepth"], 1);
        assert_eq!(oldest["redoDepth"], 2);
        for (index, n) in [(0, 3), (1, 2)] {
            let snapshot = runtime
                .dispatch(json!({"op":"history", "handle":handle, "stack":"redo", "index":index}));
            assert_eq!(snapshot["doc"], json!({"docId":"current", "n":n}));
        }
        assert_eq!(send(&mut runtime, "get", handle), live_before);
        assert_eq!(send(&mut runtime, "redo", handle)["doc"]["n"], 2);
    }

    #[test]
    fn invalid_history_requests_preserve_document_and_both_history_stacks() {
        let mut runtime = Runtime::new();
        let handle = create(&mut runtime, json!({"n":0}));
        runtime.dispatch(json!({"op":"replace", "handle":handle, "doc":{"n":1}}));
        send(&mut runtime, "undo", handle);
        let before = send(&mut runtime, "get", handle);
        for stack in [Value::Null, json!("unknown"), json!(1)] {
            let result = runtime
                .dispatch(json!({"op":"history", "handle":handle, "stack":stack, "index":0}));
            assert_eq!(result["error"]["code"], "invalid_stack");
        }
        for index in [Value::Null, json!(-1), json!(0.5), json!("0")] {
            let result = runtime
                .dispatch(json!({"op":"history", "handle":handle, "stack":"redo", "index":index}));
            assert_eq!(result["error"]["code"], "invalid_history_index");
        }
        for (stack, index) in [("undo", 0), ("redo", 1), ("redo", u64::MAX)] {
            assert_eq!(
                runtime.dispatch(
                    json!({"op":"history", "handle":handle, "stack":stack, "index":index})
                )["ok"],
                false
            );
        }
        assert_eq!(send(&mut runtime, "get", handle), before);
        assert_eq!(send(&mut runtime, "redo", handle)["doc"], json!({"n":1}));
    }

    #[test]
    fn float_roundtrip_preserves_two_thousand_deterministic_f64_bit_patterns() {
        let mut values = vec![112461.66913770139_f64];
        let mut state = 0x9197_1391_2381_4527_u64;
        while values.len() < 2000 {
            state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            let value = f64::from_bits(state);
            if value.is_finite() {
                values.push(value);
            }
        }
        let mut runtime = Runtime::new();
        // Enter through the actual JSON parser, not only a Value constructed
        // natively: float_roundtrip corrects parsing of certain decimal strings.
        let request = serde_json::to_vec(&json!({"op":"create", "doc":{"values":values}})).unwrap();
        let created = runtime.dispatch_json(&request);
        let handle = created["handle"].as_u64().unwrap() as u32;
        let verify = |doc: &Value| {
            let encoded = serde_json::to_vec(doc).unwrap();
            let decoded: Value = serde_json::from_slice(&encoded).unwrap();
            for (index, original) in values.iter().enumerate() {
                let actual = decoded["values"][index].as_f64().unwrap();
                assert_eq!(actual.to_bits(), original.to_bits(), "f64 index {index}");
            }
        };
        verify(&created["doc"]);
        send(&mut runtime, "checkpoint", handle);
        runtime.dispatch(json!({"op":"commit", "handle":handle, "doc":{"values":[]}}));
        let history =
            runtime.dispatch(json!({"op":"history", "handle":handle, "stack":"undo", "index":0}));
        verify(&history["doc"]);
        verify(&send(&mut runtime, "undo", handle)["doc"]);
        send(&mut runtime, "redo", handle);
        verify(&send(&mut runtime, "undo", handle)["doc"]);
    }

    #[test]
    fn history_bytes_count_utf8_snapshot_strings_in_both_stacks() {
        let mut runtime = Runtime::new();
        let original = json!({"title":"中文👩‍💻"});
        let first_bytes = serde_json::to_string(&original).unwrap().len() as u64;
        let handle = create(&mut runtime, original);
        assert_eq!(send(&mut runtime, "get", handle)["historyBytes"], 0);
        runtime.dispatch(json!({"op":"replace", "handle":handle, "doc":{"title":"second"}}));
        let second_bytes = serde_json::to_string(&json!({"title":"second"}))
            .unwrap()
            .len() as u64;
        assert_eq!(
            send(&mut runtime, "get", handle)["historyBytes"],
            first_bytes
        );
        runtime.dispatch(json!({"op":"replace", "handle":handle, "doc":{"title":"third"}}));
        let third_bytes = serde_json::to_string(&json!({"title":"third"}))
            .unwrap()
            .len() as u64;
        assert_eq!(
            send(&mut runtime, "get", handle)["historyBytes"],
            first_bytes + second_bytes
        );
        let undone = send(&mut runtime, "undo", handle);
        assert_eq!(undone["historyBytes"], first_bytes + third_bytes);
        assert_eq!(
            runtime.dispatch(json!({"op":"history", "handle":handle, "stack":"redo", "index":0}))
                ["historyBytes"],
            first_bytes + third_bytes
        );
        runtime.dispatch(json!({"op":"commit", "handle":handle, "doc":{"title":"fourth"}}));
        assert_eq!(
            send(&mut runtime, "get", handle)["historyBytes"],
            first_bytes
        );
    }

    #[test]
    fn unreadable_snapshot_does_not_pop_history_or_modify_live_state() {
        let mut runtime = Runtime::new();
        let handle = create(&mut runtime, json!({"title":"live"}));
        // Fault injection stands for an unreadable/deeper-than-parser snapshot.
        runtime
            .documents
            .get_mut(&handle)
            .unwrap()
            .undo
            .push_back("{".to_owned());
        let before = send(&mut runtime, "get", handle);
        assert_eq!(
            send(&mut runtime, "undo", handle)["error"]["code"],
            "invalid_snapshot"
        );
        assert_eq!(
            runtime.dispatch(json!({"op":"history", "handle":handle, "stack":"undo", "index":0}))
                ["error"]["code"],
            "invalid_snapshot"
        );
        assert_eq!(send(&mut runtime, "get", handle), before);
    }

    #[test]
    fn handles_and_runtime_instances_are_isolated_and_disposal_is_final() {
        let mut runtime = Runtime::new();
        let first = create(&mut runtime, json!({"title":"first"}));
        let second = create(&mut runtime, json!({"title":"second"}));
        runtime.dispatch(json!({"op":"replace", "handle":first, "doc":{"title":"changed"}}));
        assert_eq!(send(&mut runtime, "get", second)["doc"]["title"], "second");
        assert!(send(&mut runtime, "undo", second)["doc"].is_null());
        assert_eq!(send(&mut runtime, "dispose", first)["ok"], true);
        assert_eq!(
            send(&mut runtime, "get", first)["error"]["code"],
            "unknown_handle"
        );
        assert_ne!(create(&mut runtime, json!({})), first);
        let mut separate = Runtime::new();
        assert_eq!(send(&mut separate, "get", second)["ok"], false);
    }

    #[test]
    fn invalid_requests_are_errors_without_partial_history_or_state_changes() {
        let mut runtime = Runtime::new();
        let handle = create(&mut runtime, json!({"title":"unchanged"}));
        for input in [
            b"{".as_slice(),
            b"null",
            b"[]",
            b"42",
            b"\xff",
            br#"{"op":null}"#,
        ] {
            assert_eq!(runtime.dispatch_json(input)["ok"], false);
        }
        for doc in [
            Value::Null,
            json!([]),
            json!(true),
            json!("not a doc"),
            json!(8),
        ] {
            assert_eq!(
                runtime.dispatch(json!({"op":"create", "doc":doc}))["ok"],
                false
            );
            assert_eq!(
                runtime.dispatch(json!({"op":"replace", "handle":handle, "doc":doc}))["ok"],
                false
            );
            assert_eq!(
                runtime.dispatch(json!({"op":"checkpoint", "handle":handle, "doc":doc}))["ok"],
                false
            );
        }
        for invalid_handle in [
            Value::Null,
            json!(0),
            json!(-1),
            json!(1.5),
            json!("1"),
            json!(u64::MAX),
        ] {
            assert_eq!(
                runtime.dispatch(json!({"op":"get", "handle":invalid_handle}))["ok"],
                false
            );
        }
        assert_eq!(
            runtime.dispatch(json!({"op":"commit", "handle":handle, "doc":{}, "checkpoint":"yes"}))
                ["ok"],
            false
        );
        assert_eq!(
            runtime.dispatch(json!({"op":"replace", "handle":handle}))["ok"],
            false
        );
        assert_eq!(
            runtime.dispatch(json!({"op":"execute-code", "handle":handle}))["error"]["code"],
            "unknown_op"
        );
        let unchanged = send(&mut runtime, "get", handle);
        assert_eq!(unchanged["doc"], json!({"title":"unchanged"}));
        assert_eq!(unchanged["undoDepth"], 0);
        assert_eq!(unchanged["redoDepth"], 0);
    }

    #[test]
    fn capabilities_describe_the_protocol_without_opening_a_document() {
        let response = Runtime::new().dispatch(json!({"op":"capabilities"}));
        assert_eq!(response["protocol"], 1);
        assert_eq!(response["name"], "bentoo/core/runtime");
        assert_eq!(response["app"], "core");
        assert_eq!(response["features"], json!(["document-state", "history"]));
        assert_eq!(response["language"], "rust");
        assert_eq!(response["identityFields"], json!(IDENTITY_FIELDS));
    }

    #[test]
    fn app_dispatchers_extend_operations_and_report_their_own_capabilities() {
        fn dispatch(request: &Value) -> Option<Value> {
            (request["op"] == "form.example").then(|| json!({"ok":true,"answer":42}))
        }
        let mut runtime = Runtime::for_app(AppConfig {
            app: "form",
            name: "bentoo/form/runtime",
            features: &["document-state", "history", "example"],
            dispatch: Some(dispatch),
        });
        let capabilities = runtime.dispatch(json!({"op":"capabilities"}));
        assert_eq!(capabilities["app"], "form");
        assert_eq!(capabilities["name"], "bentoo/form/runtime");
        assert_eq!(capabilities["features"][2], "example");
        assert_eq!(runtime.dispatch(json!({"op":"form.example"}))["answer"], 42);
        assert_eq!(create(&mut runtime, json!({"n":1})), 1);
        assert_eq!(send(&mut runtime, "get", 1)["doc"], json!({"n":1}));
    }

    #[test]
    fn non_slides_guard_precedes_even_an_overly_broad_app_dispatcher() {
        fn dispatch(_: &Value) -> Option<Value> {
            Some(json!({"ok":true}))
        }
        for app in ["spaces", "dash", "type", "draw", "form", "talk", "mail"] {
            let mut runtime = Runtime::for_app(AppConfig {
                app,
                name: "test/runtime",
                features: &[],
                dispatch: Some(dispatch),
            });
            for op in ["view", "navigate"] {
                assert_eq!(
                    runtime.dispatch(json!({"op":op}))["error"]["code"],
                    "unknown_op",
                    "{app} must not accept {op}"
                );
            }
        }
    }
}
