// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors

//! App-local counterpart of draw/src/spatial.ts. A grid is an index, never
//! document state: no document identity, history or schema is changed here.

use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

const OVERSIZE: f64 = 4096.0;
const MAX_GRIDS: usize = 4096;
const MAX_ENTRIES: usize = 100_000;
const MAX_INDEX_BYTES: usize = 32 * 1024 * 1024;
type CellRange = [i64; 4];
type Result<T> = std::result::Result<T, (&'static str, &'static str)>;

#[derive(Clone, Copy, Debug)]
struct Bounds {
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
}

impl Bounds {
    fn parse(value: Option<&Value>) -> Result<Self> {
        let value = value.ok_or(("invalid_box", "box is required"))?;
        let number = |key| {
            value
                .get(key)
                .and_then(Value::as_f64)
                .filter(|n| n.is_finite())
                .ok_or(("invalid_box", "box coordinates must be finite numbers"))
        };
        let (x, y, w, h) = (number("x")?, number("y")?, number("w")?, number("h")?);
        let min = |a: f64, b: f64| {
            if a == 0.0 && b == 0.0 && (a.is_sign_negative() || b.is_sign_negative()) {
                -0.0
            } else {
                a.min(b)
            }
        };
        let max = |a: f64, b: f64| {
            if a == 0.0 && b == 0.0 && (a.is_sign_positive() || b.is_sign_positive()) {
                0.0
            } else {
                a.max(b)
            }
        };
        Ok(Self {
            x0: min(x, x + w),
            y0: min(y, y + h),
            x1: max(x, x + w),
            y1: max(y, y + h),
        })
    }

    fn touches(self, other: Self) -> bool {
        self.x0 <= other.x1 && other.x0 <= self.x1 && self.y0 <= other.y1 && other.y0 <= self.y1
    }

    fn json(self) -> Value {
        json!({"x":self.x0,"y":self.y0,"w":self.x1-self.x0,"h":self.y1-self.y0})
    }
}

struct Entry {
    bounds: Bounds,
    cells: Option<CellRange>,
}

struct Grid {
    cell: f64,
    items: BTreeMap<String, Entry>,
    cells: BTreeMap<(i64, i64), BTreeSet<String>>,
    oversize: BTreeSet<String>,
    estimated_bytes: usize,
}

impl Grid {
    fn new(cell: f64) -> Self {
        Self {
            cell: if cell.is_finite() && cell > 0.0 {
                cell
            } else {
                256.0
            },
            items: BTreeMap::new(),
            cells: BTreeMap::new(),
            oversize: BTreeSet::new(),
            estimated_bytes: 0,
        }
    }

    fn range(&self, b: Bounds) -> Option<CellRange> {
        let r = [
            (b.x0 / self.cell).floor(),
            (b.y0 / self.cell).floor(),
            (b.x1 / self.cell).floor(),
            (b.y1 / self.cell).floor(),
        ];
        let n = (r[2] - r[0] + 1.0) * (r[3] - r[1] + 1.0);
        // Beyond exact JS integers a cell increment can stop progressing. Use
        // the existing oversize/scan path instead; never truncate a coordinate.
        if !(1.0..=OVERSIZE).contains(&n)
            || r.iter()
                .any(|n| !n.is_finite() || n.abs() >= 9_007_199_254_740_991.0)
        {
            return None;
        }
        Some(r.map(|n| n as i64))
    }

    fn file(&mut self, id: &str, range: Option<CellRange>) {
        let Some([x0, y0, x1, y1]) = range else {
            self.oversize.insert(id.to_owned());
            return;
        };
        for x in x0..=x1 {
            for y in y0..=y1 {
                self.cells.entry((x, y)).or_default().insert(id.to_owned());
            }
        }
    }

    fn unfile(&mut self, id: &str, range: Option<CellRange>) {
        let Some([x0, y0, x1, y1]) = range else {
            self.oversize.remove(id);
            return;
        };
        for x in x0..=x1 {
            for y in y0..=y1 {
                let key = (x, y);
                if let Some(cell) = self.cells.get_mut(&key) {
                    cell.remove(id);
                    if cell.is_empty() {
                        self.cells.remove(&key);
                    }
                }
            }
        }
    }

    fn set(&mut self, id: String, bounds: Bounds) {
        let cells = self.range(bounds);
        if let Some(old) = self.items.get_mut(&id) {
            if old.cells == cells {
                old.bounds = bounds;
                return;
            }
            let previous = old.cells;
            self.unfile(&id, previous);
        }
        self.file(&id, cells);
        self.items.insert(id, Entry { bounds, cells });
    }

    fn entry_cost(&self, id: &str, bounds: Bounds) -> usize {
        let memberships = self
            .range(bounds)
            .map_or(1, |r| ((r[2] - r[0] + 1) * (r[3] - r[1] + 1)) as usize);
        // Budget copied ids plus map/set and cell overhead conservatively.
        // A wide entry may cost 4096 memberships even though it is one item.
        128_usize
            .saturating_add(id.len())
            .saturating_add(memberships.saturating_mul(128_usize.saturating_add(id.len())))
    }

    fn delete(&mut self, id: &str) {
        if let Some(old) = self.items.remove(id) {
            self.unfile(id, old.cells);
        }
    }

    fn query(&self, bounds: Bounds) -> Vec<&str> {
        let range = self.range(bounds);
        let mut candidates = BTreeSet::new();
        if let Some([x0, y0, x1, y1]) =
            range.filter(|r| ((r[2] - r[0] + 1) * (r[3] - r[1] + 1)) as usize <= self.items.len())
        {
            for x in x0..=x1 {
                for y in y0..=y1 {
                    if let Some(cell) = self.cells.get(&(x, y)) {
                        candidates.extend(cell.iter().map(String::as_str));
                    }
                }
            }
            candidates.extend(self.oversize.iter().map(String::as_str));
        } else {
            candidates.extend(self.items.keys().map(String::as_str));
        }
        let mut ids: Vec<_> = candidates
            .into_iter()
            .filter(|id| self.items[*id].bounds.touches(bounds))
            .collect();
        // JavaScript default sort compares UTF-16 units, not Unicode scalars.
        ids.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
        ids
    }

    fn clear(&mut self) {
        self.items.clear();
        self.cells.clear();
        self.oversize.clear();
    }
}

#[derive(Default)]
struct Grids {
    items: BTreeMap<u32, Grid>,
    last_handle: u32,
    entry_count: usize,
    estimated_bytes: usize,
}

impl Grids {
    fn execute(&mut self, op: &str, request: &Value) -> Result<Value> {
        if op == "draw.grid.create" {
            if self.items.len() >= MAX_GRIDS {
                return Err(("grid_limit", "too many live spatial indexes"));
            }
            let handle = self
                .last_handle
                .checked_add(1)
                .ok_or(("grid_limit", "spatial index handle space exhausted"))?;
            let cell = request.get("cell").and_then(Value::as_f64).unwrap_or(256.0);
            self.items.insert(handle, Grid::new(cell));
            self.last_handle = handle;
            return Ok(json!({"ok":true,"grid":handle,"size":0}));
        }
        let handle = request
            .get("grid")
            .and_then(Value::as_u64)
            .and_then(|n| u32::try_from(n).ok())
            .filter(|n| *n > 0)
            .ok_or(("invalid_grid", "grid must be a positive u32 handle"))?;
        let grid = self
            .items
            .get_mut(&handle)
            .ok_or(("unknown_grid", "spatial index does not exist"))?;
        let id = || {
            request
                .get("id")
                .and_then(Value::as_str)
                .ok_or(("invalid_id", "id must be a string"))
        };
        let mut response = json!({"ok":true,"grid":handle});
        match op {
            "draw.grid.set" => {
                let bounds = Bounds::parse(request.get("box"))?;
                let id = id()?;
                let old_cost = grid
                    .items
                    .get(id)
                    .map_or(0, |e| grid.entry_cost(id, e.bounds));
                let next_cost = grid.entry_cost(id, bounds);
                let next_total = (self.estimated_bytes - old_cost).saturating_add(next_cost);
                if next_total > MAX_INDEX_BYTES
                    || (old_cost == 0 && self.entry_count >= MAX_ENTRIES)
                {
                    return Err(("grid_budget", "spatial index compatibility budget reached"));
                }
                grid.set(id.to_owned(), bounds);
                grid.estimated_bytes = grid.estimated_bytes - old_cost + next_cost;
                self.estimated_bytes = next_total;
                if old_cost == 0 {
                    self.entry_count += 1;
                }
            }
            "draw.grid.delete" => {
                let id = id()?;
                if let Some(entry) = grid.items.get(id) {
                    let cost = grid.entry_cost(id, entry.bounds);
                    grid.estimated_bytes -= cost;
                    self.estimated_bytes -= cost;
                    self.entry_count -= 1;
                }
                grid.delete(id);
            }
            "draw.grid.get" => {
                response["box"] = grid
                    .items
                    .get(id()?)
                    .map_or(Value::Null, |e| e.bounds.json())
            }
            "draw.grid.query" => {
                response["ids"] = json!(grid.query(Bounds::parse(request.get("box"))?))
            }
            "draw.grid.clear" => {
                self.estimated_bytes -= grid.estimated_bytes;
                self.entry_count -= grid.items.len();
                grid.estimated_bytes = 0;
                grid.clear();
            }
            "draw.grid.dispose" => {
                self.estimated_bytes -= grid.estimated_bytes;
                self.entry_count -= grid.items.len();
                self.items.remove(&handle);
                return Ok(response);
            }
            _ => unreachable!("app dispatcher already checked operation"),
        }
        response["size"] = json!(grid.items.len());
        Ok(response)
    }
}

// Each wasm instance has its own app-local resource registry. No other app
// includes this module. Handles are monotonically allocated and never reused.
thread_local! { static GRIDS: RefCell<Grids> = RefCell::new(Grids::default()); }

pub(crate) fn dispatch(request: &Value) -> Option<Value> {
    let op = request.get("op")?.as_str()?;
    if !matches!(
        op,
        "draw.grid.create"
            | "draw.grid.set"
            | "draw.grid.delete"
            | "draw.grid.get"
            | "draw.grid.query"
            | "draw.grid.clear"
            | "draw.grid.dispose"
    ) {
        return None;
    }
    Some(
        GRIDS.with(|state| match state.borrow_mut().execute(op, request) {
            Ok(reply) => reply,
            Err((code, message)) => json!({"ok":false,"error":{"code":code,"message":message}}),
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    fn b(x: f64, y: f64, w: f64, h: f64) -> Bounds {
        Bounds::parse(Some(&json!({"x":x,"y":y,"w":w,"h":h}))).unwrap()
    }

    #[test]
    fn inclusive_edges_negative_sizes_and_utf16_order() {
        let mut grid = Grid::new(10.0);
        for id in ["z", "é", "😀", "\u{e000}"] {
            grid.set(id.into(), b(10.0, 10.0, -10.0, -10.0));
        }
        assert_eq!(
            grid.query(b(0.0, 0.0, 0.0, 0.0)),
            vec!["z", "é", "😀", "\u{e000}"]
        );
        assert_eq!(
            grid.items["z"].bounds.json(),
            json!({"x":0.0,"y":0.0,"w":10.0,"h":10.0})
        );
        assert!(grid.query(b(-1.0, -1.0, 0.0, 0.0)).is_empty());
        assert!(b(-0.0, 0.0, 0.0, 0.0).x0.is_sign_negative());
    }

    #[test]
    fn oversize_moves_same_cell_updates_delete_and_clear() {
        let mut grid = Grid::new(10.0);
        grid.set("a".into(), b(-1e6, -1e6, 2e6, 2e6));
        assert!(grid.oversize.contains("a"));
        grid.set("a".into(), b(0.0, 0.0, 2.0, 2.0));
        assert!(grid.oversize.is_empty());
        grid.set("a".into(), b(3.0, 3.0, 2.0, 2.0));
        assert!(grid.query(b(0.0, 0.0, 0.0, 0.0)).is_empty());
        assert_eq!(grid.query(b(5.0, 5.0, 0.0, 0.0)), vec!["a"]);
        grid.delete("a");
        grid.delete("missing");
        assert!(grid.cells.is_empty());
        grid.set("x".into(), b(0.0, 0.0, 1.0, 1.0));
        grid.clear();
        assert!(grid.items.is_empty() && grid.cells.is_empty() && grid.oversize.is_empty());
    }

    #[test]
    fn invalid_request_does_not_move_existing_entry_or_reuse_handle() {
        let mut registry = Grids::default();
        let handle = registry.execute("draw.grid.create", &json!({})).unwrap()["grid"]
            .as_u64()
            .unwrap();
        registry
            .execute(
                "draw.grid.set",
                &json!({"grid":handle,"id":"a","box":{"x":0,"y":0,"w":1,"h":1}}),
            )
            .unwrap();
        assert!(registry
            .execute(
                "draw.grid.set",
                &json!({"grid":handle,"id":"a","box":{"x":99}})
            )
            .is_err());
        assert_eq!(
            registry
                .execute(
                    "draw.grid.query",
                    &json!({"grid":handle,"box":{"x":0,"y":0,"w":0,"h":0}})
                )
                .unwrap()["ids"],
            json!(["a"])
        );
        registry
            .execute("draw.grid.dispose", &json!({"grid":handle}))
            .unwrap();
        assert!(registry
            .execute("draw.grid.clear", &json!({"grid":handle}))
            .is_err());
        assert_eq!(
            registry.execute("draw.grid.create", &json!({})).unwrap()["grid"],
            handle + 1
        );
    }

    #[test]
    fn extreme_coordinates_take_scan_path_without_integer_truncation() {
        let mut grid = Grid::new(f64::MIN_POSITIVE);
        grid.set("far".into(), b(1e300, 1e300, 0.0, 0.0));
        assert_eq!(grid.query(b(1e300, 1e300, 0.0, 0.0)), vec!["far"]);
        assert!(grid.query(b(0.0, 0.0, 0.0, 0.0)).is_empty());
    }

    #[test]
    fn membership_budget_rejects_before_mutation_and_dispose_releases_it() {
        let mut registry = Grids::default();
        let handle = registry
            .execute("draw.grid.create", &json!({"cell":10}))
            .unwrap()["grid"]
            .as_u64()
            .unwrap();
        let long_id = "x".repeat(8192);
        let rejected = registry.execute(
            "draw.grid.set",
            &json!({"grid":handle,"id":long_id,"box":{"x":0,"y":0,"w":639,"h":639}}),
        );
        assert_eq!(rejected.unwrap_err().0, "grid_budget");
        assert_eq!(registry.entry_count, 0);
        assert_eq!(registry.estimated_bytes, 0);
        registry
            .execute(
                "draw.grid.set",
                &json!({"grid":handle,"id":"a","box":{"x":0,"y":0,"w":1,"h":1}}),
            )
            .unwrap();
        assert!(registry.estimated_bytes > 0);
        registry
            .execute("draw.grid.dispose", &json!({"grid":handle}))
            .unwrap();
        assert_eq!(registry.entry_count, 0);
        assert_eq!(registry.estimated_bytes, 0);
    }
}
