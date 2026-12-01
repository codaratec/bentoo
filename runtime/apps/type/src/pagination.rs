// SPDX-License-Identifier: MIT
//! Resumable exact pagination. The host only measures the requested note list.
use super::layout::{atomize, break_y, error, lines, number, round, Atom, Line};
use serde_json::{json, Value};
use std::{cell::RefCell, collections::BTreeMap};

const MAX_SESSIONS: usize = 64;
const MAX_ENTRIES: usize = 100_000;
const MAX_BYTES: usize = 32 * 1024 * 1024;
const MAX_PAGES: usize = 2000;
const MAX_ITERATIONS: usize = 16;

struct Mark {
    y: f64,
    id: String,
}
struct Pending {
    end: f64,
    ids: Vec<String>,
    deferred: bool,
}
struct Page {
    start: f64,
    end: f64,
    notes: Vec<String>,
    reserved: f64,
}
struct Session {
    boxes: Vec<Line>,
    atoms: Vec<Atom>,
    marks: Vec<Mark>,
    height: f64,
    start: f64,
    carried: Vec<String>,
    deferred: Vec<String>,
    reserved: f64,
    end: f64,
    notes: Vec<String>,
    seen: Vec<(usize, f64)>,
    iter: usize,
    pages: Vec<Page>,
    pending: Option<Pending>,
    entries: usize,
    bytes: usize,
}
impl Session {
    fn new(req: &Value) -> Result<Self, &'static str> {
        let body = &req["body"];
        let mut boxes = lines(&req["boxes"])?;
        // Stable sort matches Array.sort, including equal-top text/image boxes.
        boxes.sort_by(|a, b| a.top.partial_cmp(&b.top).unwrap());
        let atoms = atomize(body, &boxes)?;
        let m = req["marks"]
            .as_array()
            .ok_or("note marks must be an array")?;
        let entries = boxes
            .len()
            .checked_add(body.as_array().unwrap().len())
            .and_then(|n| n.checked_add(m.len()))
            .ok_or("pagination budget exceeded")?;
        if entries > MAX_ENTRIES {
            return Err("pagination entry budget exceeded");
        }
        let mut marks = Vec::with_capacity(m.len());
        for v in m {
            marks.push(Mark {
                y: number(&v["y"])?,
                id: v["id"].as_str().ok_or("note id must be a string")?.into(),
            });
        }
        // A carried note can coexist in marks, carried, notes and pending.
        // Six copies also leave room for constructing the serialized reply;
        // three would undercount long IDs after a cycle defers a note. Account
        // for line indices, atoms and page results across all sessions too.
        let bytes = req
            .to_string()
            .len()
            .checked_mul(6)
            .and_then(|n| n.checked_add(entries * 128 + MAX_PAGES * 96))
            .ok_or("pagination byte budget exceeded")?;
        if bytes > MAX_BYTES {
            return Err("pagination byte budget exceeded");
        }
        Ok(Self {
            boxes,
            atoms,
            marks,
            height: number(&req["height"])?,
            start: 0.0,
            carried: vec![],
            deferred: vec![],
            reserved: 0.0,
            end: f64::INFINITY,
            notes: vec![],
            seen: vec![],
            iter: 0,
            pages: vec![],
            pending: None,
            entries,
            bytes,
        })
    }
    fn finish_page(&mut self) -> bool {
        if self.end.is_finite() && self.end <= self.start + 0.5 {
            self.end = self
                .boxes
                .iter()
                .find(|b| b.top > self.start + 0.5)
                .map(|b| b.top)
                .unwrap_or(f64::INFINITY);
        }
        self.pages.push(Page {
            start: self.start,
            end: self.end,
            notes: std::mem::take(&mut self.notes),
            reserved: self.reserved,
        });
        if !self.end.is_finite() || self.pages.len() >= MAX_PAGES {
            return true;
        }
        self.start = self.end;
        self.carried = std::mem::take(&mut self.deferred);
        self.reserved = 0.0;
        self.end = f64::INFINITY;
        self.notes = self.carried.clone();
        self.seen.clear();
        self.iter = 0;
        false
    }
    fn consume(&mut self, need: f64) -> bool {
        let p = self.pending.take().expect("measurement must be pending");
        if p.deferred {
            self.reserved = need;
            self.end = p.end;
            return self.finish_page();
        }
        if (need - self.reserved).abs() < 0.5 {
            self.end = p.end;
            self.notes = p.ids;
            self.reserved = need;
            return self.finish_page();
        }
        let key = (p.ids.len(), round(need));
        if self.seen.contains(&key) {
            self.notes = p.ids;
            if self.notes.len() > self.carried.len() {
                self.deferred = self.notes.split_off(self.notes.len() - 1);
            }
            // Do not recompute the break after deferring. The original fixpoint
            // keeps this e and asks for an exact newly-numbered note height.
            self.pending = Some(Pending {
                end: p.end,
                ids: self.notes.clone(),
                deferred: true,
            });
            return false;
        }
        self.seen.push(key);
        self.reserved = need;
        self.end = p.end;
        self.notes = p.ids;
        self.iter += 1;
        self.iter >= MAX_ITERATIONS && self.finish_page()
    }
    fn next(&mut self, handle: u32, measurement: Option<f64>) -> Value {
        if let Some(n) = measurement {
            if self.consume(n) {
                return self.done(handle);
            }
        }
        loop {
            if self.pending.is_none() {
                let end = break_y(
                    &self.atoms,
                    &self.boxes,
                    self.start,
                    self.height - self.reserved,
                );
                let mut ids = self.carried.clone();
                ids.extend(
                    self.marks
                        .iter()
                        .filter(|m| m.y >= self.start - 0.5 && m.y < end - 0.5)
                        .map(|m| m.id.clone()),
                );
                self.pending = Some(Pending {
                    end,
                    ids,
                    deferred: false,
                });
            }
            let pending = self.pending.as_ref().unwrap();
            if !pending.ids.is_empty() {
                return json!({"ok":true,"status":"measure","handle":handle,"ids":pending.ids});
            }
            // measureNotes([]) is exactly 0 without consulting layout/the DOM.
            if self.consume(0.0) {
                return self.done(handle);
            }
        }
    }
    fn done(&self, handle: u32) -> Value {
        json!({"ok":true,"status":"done","handle":handle,"pages":self.pages.iter().enumerate().map(|(i,p)|json!({"n":i+1,"start":p.start,"end":p.end,"notes":p.notes,"reserved":p.reserved})).collect::<Vec<_>>()})
    }
}

thread_local! {static SESSIONS:RefCell<BTreeMap<u32,Session>>=const{RefCell::new(BTreeMap::new())};}
fn handle(req: &Value) -> Result<u32, &'static str> {
    req["handle"]
        .as_u64()
        .filter(|n| *n > 0 && *n <= u32::MAX as u64)
        .map(|n| n as u32)
        .ok_or("handle must be a nonzero u32")
}
pub(super) fn dispatch(req: &Value) -> Option<Value> {
    let op = req["op"].as_str()?;
    if !op.starts_with("type.paginate.") {
        return None;
    }
    let result = SESSIONS.with(|store| -> Result<Value, &'static str> {
        let mut store = store.borrow_mut();
        match op {
            "type.paginate.stats" => Ok(json!({
                "ok": true, "sessions": store.len(),
                "entries": store.values().map(|s| s.entries).sum::<usize>(),
                "bytes": store.values().map(|s| s.bytes).sum::<usize>(),
            })),
            "type.paginate.dispose" => {
                store.remove(&handle(req)?);
                Ok(json!({"ok": true}))
            }
            "type.paginate.start" => {
                let id = handle(req)?;
                if store.contains_key(&id) {
                    return Err("pagination handle is already active");
                }
                if store.len() >= MAX_SESSIONS {
                    return Err("too many pagination sessions");
                }
                let mut session = Session::new(req)?;
                if store.values().map(|s| s.entries).sum::<usize>() + session.entries > MAX_ENTRIES
                    || store.values().map(|s| s.bytes).sum::<usize>() + session.bytes > MAX_BYTES
                {
                    return Err("pagination retained budget exceeded");
                }
                let reply = session.next(id, None);
                if reply["status"] == "measure" {
                    store.insert(id, session);
                }
                Ok(reply)
            }
            "type.paginate.advance" => {
                let id = handle(req)?;
                let measured = number(&req["height"])?;
                let mut session = store.remove(&id).ok_or("unknown pagination handle")?;
                let reply = session.next(id, Some(measured));
                if reply["status"] == "measure" {
                    store.insert(id, session);
                }
                Ok(reply)
            }
            _ => Err("unknown pagination operation"),
        }
    });
    Some(result.unwrap_or_else(error))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn empty_is_one_page_and_does_not_retain() {
        let r=dispatch(&json!({"op":"type.paginate.start","handle":1,"body":[],"boxes":[],"marks":[],"height":800})).unwrap();
        assert_eq!(r["status"], "done");
        assert_eq!(r["pages"][0]["end"], Value::Null);
        assert_eq!(
            dispatch(&json!({"op":"type.paginate.stats"})).unwrap()["sessions"],
            0
        );
    }
    #[test]
    fn exact_deferred_measurement_and_cleanup() {
        let mut r=dispatch(&json!({"op":"type.paginate.start","handle":2,"height":100,"body":[],"boxes":[{"top":0,"bottom":20},{"top":80,"bottom":100},{"top":100,"bottom":120}],"marks":[{"id":"a","y":5},{"id":"b","y":85}]})).unwrap();
        let mut calls = vec![];
        while r["status"] == "measure" {
            calls.push(r["ids"].clone());
            let n = if r["ids"].as_array().unwrap().len() == 2 {
                40
            } else {
                10
            };
            r = dispatch(&json!({"op":"type.paginate.advance","handle":2,"height":n})).unwrap();
            assert!(calls.len() < 30);
        }
        assert!(calls.contains(&json!(["a"])));
        assert!(r["pages"].as_array().unwrap().len() >= 2);
        assert_eq!(
            dispatch(&json!({"op":"type.paginate.stats"})).unwrap()["sessions"],
            0
        );
    }
    #[test]
    fn invalid_inputs_do_not_allocate() {
        assert_eq!(dispatch(&json!({"op":"type.paginate.start","handle":3,"height":100,"body":[],"boxes":[],"marks":[{"id":3,"y":0}]})).unwrap()["ok"],false);
        assert_eq!(
            dispatch(&json!({"op":"type.paginate.stats"})).unwrap()["sessions"],
            0
        );
    }
    #[test]
    fn budget_covers_long_carried_note_copies() {
        // A deferred marker has left the page range but is retained in marks,
        // carried, notes and the pending request simultaneously. Small IDs hide
        // this under the fixed page allowance; a long opaque ID exposes it.
        let long_id = "long-note-".repeat(100_000);
        let request = json!({
            "height":110,"body":[],
            "boxes":[{"top":0,"bottom":20},{"top":80,"bottom":100},{"top":120,"bottom":140}],
            "marks":[{"id":"a","y":5},{"id":long_id,"y":85}],
        });
        let mut session = Session::new(&request).unwrap();
        assert_eq!(session.next(1, None)["ids"].as_array().unwrap().len(), 2);
        for height in [40.0, 10.0, 40.0, 10.0] {
            assert_eq!(session.next(1, Some(height))["status"], "measure");
        }
        assert_eq!(session.carried.len(), 1);
        let payload_bytes: usize = session.marks.iter().map(|m| m.id.capacity()).sum::<usize>()
            + session.carried.iter().map(String::capacity).sum::<usize>()
            + session.notes.iter().map(String::capacity).sum::<usize>()
            + session
                .pending
                .as_ref()
                .unwrap()
                .ids
                .iter()
                .map(String::capacity)
                .sum::<usize>();
        assert!(
            session.bytes >= payload_bytes,
            "budget {} undercounts {} retained string bytes",
            session.bytes,
            payload_bytes
        );
    }
}
