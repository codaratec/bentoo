// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Rule 2's integer visibility grid, indexed decrease-key A*, and reach bounds.
use super::{elbow_raw, last_dir, num, round, stub_base, tidy, Box2, Pt, Res};
use serde_json::{json, Value};
use std::collections::HashSet;

#[derive(Clone, Copy, Debug)]
pub(super) struct Rect {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}
impl Rect {
    fn new(b: Box2) -> Self {
        Self {
            x0: whole(b.x),
            y0: whole(b.y),
            x1: whole(b.x + b.w),
            y1: whole(b.y + b.h),
        }
    }
    pub fn box2(self) -> Box2 {
        Box2 {
            x: self.x0 / 100.,
            y: self.y0 / 100.,
            w: (self.x1 - self.x0) / 100.,
            h: (self.y1 - self.y0) / 100.,
        }
    }
    fn grown(self, n: f64) -> Self {
        Self {
            x0: self.x0 - n,
            y0: self.y0 - n,
            x1: self.x1 + n,
            y1: self.y1 + n,
        }
    }
    fn join(self, b: Self) -> Self {
        Self {
            x0: self.x0.min(b.x0),
            y0: self.y0.min(b.y0),
            x1: self.x1.max(b.x1),
            y1: self.y1.max(b.y1),
        }
    }
    fn meet(self, b: Self) -> Self {
        Self {
            x0: self.x0.max(b.x0),
            y0: self.y0.max(b.y0),
            x1: self.x1.min(b.x1),
            y1: self.y1.min(b.y1),
        }
    }
    fn touches(self, b: Self) -> bool {
        self.x0 <= b.x1 && b.x0 <= self.x1 && self.y0 <= b.y1 && b.y0 <= self.y1
    }
    fn holds(self, x: f64, y: f64) -> bool {
        x > self.x0 && x < self.x1 && y > self.y0 && y < self.y1
    }
}
fn whole(n: f64) -> f64 {
    round(n * 100.)
}
fn span(pts: &[Pt]) -> Rect {
    let mut r = Rect {
        x0: f64::INFINITY,
        y0: f64::INFINITY,
        x1: f64::NEG_INFINITY,
        y1: f64::NEG_INFINITY,
    };
    for p in pts {
        r.x0 = r.x0.min(whole(p.x));
        r.x1 = r.x1.max(whole(p.x));
        r.y0 = r.y0.min(whole(p.y));
        r.y1 = r.y1.max(whole(p.y))
    }
    r
}
fn through(a: Pt, b: Pt, r: Rect) -> bool {
    a.x.max(b.x) > r.x0 && a.x.min(b.x) < r.x1 && a.y.max(b.y) > r.y0 && a.y.min(b.y) < r.y1
}
pub(super) struct Near<'a> {
    answers: &'a Value,
    pub index: usize,
}
impl<'a> Near<'a> {
    pub fn new(answers: &'a Value) -> Self {
        Self { answers, index: 0 }
    }
    fn blocks(&mut self, area: Rect) -> Result<Vec<Rect>, Box2> {
        let Some(answer) = self.answers.get(self.index).and_then(Value::as_array) else {
            return Err(area.box2());
        };
        self.index += 1;
        let mut seen = HashSet::new();
        let mut out = vec![];
        for s in answer {
            if s["kind"] == "frame"
                || s["kind"] == "text"
                || !seen.insert(s["id"].as_str().unwrap_or(""))
            {
                continue;
            }
            let b = &s["bounds"];
            let r = Rect::new(Box2 {
                x: num(&b["x"]),
                y: num(&b["y"]),
                w: num(&b["w"]),
                h: num(&b["h"]),
            });
            if r.x1 > r.x0 && r.y1 > r.y0 && r.touches(area) {
                out.push(r)
            }
        }
        Ok(out)
    }
}
pub(super) struct Work {
    pub left: f64,
    pub reach: Rect,
}
impl Work {
    pub fn new(v: &Value) -> Self {
        let r = &v["reach"];
        Self {
            left: v["left"].as_f64().unwrap_or(4000.),
            reach: Rect {
                x0: num(&r["x0"]),
                y0: num(&r["y0"]),
                x1: num(&r["x1"]),
                y1: num(&r["y1"]),
            },
        }
    }
    pub fn json(&self) -> Value {
        json!({"left":self.left,"reach":{"x0":self.reach.x0,"y0":self.reach.y0,"x1":self.reach.x1,"y1":self.reach.y1}})
    }
}
fn clear(pts: &[Pt], near: &mut Near) -> Result<bool, Box2> {
    let s = pts[0];
    let t = *pts.last().unwrap();
    for r in near.blocks(span(pts))? {
        if r.holds(whole(s.x), whole(s.y)) || r.holds(whole(t.x), whole(t.y)) {
            continue;
        }
        for pair in pts.windows(2) {
            if through(
                Pt {
                    x: whole(pair[0].x),
                    y: whole(pair[0].y),
                },
                Pt {
                    x: whole(pair[1].x),
                    y: whole(pair[1].y),
                },
                r,
            ) {
                return Ok(false);
            }
        }
    }
    Ok(true)
}
const DX: [isize; 4] = [1, 0, -1, 0];
const DY: [isize; 4] = [0, 1, 0, -1];
fn dir(p: Pt) -> i32 {
    if p.x > 0. {
        0
    } else if p.y > 0. {
        1
    } else if p.x < 0. {
        2
    } else if p.y < 0. {
        3
    } else {
        -1
    }
}

struct Search {
    xs: Vec<f64>,
    ys: Vec<f64>,
    nx: usize,
    ny: usize,
    gi: usize,
    gj: usize,
    td: i32,
    level: Vec<u8>,
    upright: Vec<u8>,
    cost: Vec<f64>,
    from: Vec<isize>,
    done: Vec<bool>,
    heap: Vec<usize>,
    rank: Vec<f64>,
    place: Vec<isize>,
}
impl Search {
    fn less(&self, a: usize, b: usize) -> bool {
        self.rank[a] < self.rank[b] || (self.rank[a] == self.rank[b] && a < b)
    }
    fn up(&mut self, mut i: usize) {
        let v = self.heap[i];
        while i > 0 {
            let p = (i - 1) >> 1;
            if !self.less(v, self.heap[p]) {
                break;
            }
            self.heap[i] = self.heap[p];
            self.place[self.heap[i]] = i as isize;
            i = p;
        }
        self.heap[i] = v;
        self.place[v] = i as isize;
    }
    fn pop(&mut self) -> usize {
        let top = self.heap[0];
        let v = self.heap.pop().unwrap();
        if !self.heap.is_empty() {
            let mut i = 0;
            loop {
                let mut k = i * 2 + 1;
                if k >= self.heap.len() {
                    break;
                }
                if k + 1 < self.heap.len() && self.less(self.heap[k + 1], self.heap[k]) {
                    k += 1
                }
                if !self.less(self.heap[k], v) {
                    break;
                }
                self.heap[i] = self.heap[k];
                self.place[self.heap[i]] = i as isize;
                i = k;
            }
            self.heap[i] = v;
            self.place[v] = i as isize;
        }
        top
    }
    fn step(&mut self, i: usize, j: usize, k: usize, was: isize, base: f64, dir: i32) {
        if dir >= 0 && k == (dir as usize + 2) % 4 {
            return;
        }
        let ni = i as isize + DX[k];
        let nj = j as isize + DY[k];
        if ni < 0 || nj < 0 || ni >= self.nx as isize || nj >= self.ny as isize {
            return;
        }
        let ni = ni as usize;
        let nj = nj as usize;
        let goal = ni == self.gi && nj == self.gj;
        if goal && self.td >= 0 && k == (self.td as usize + 2) % 4 {
            return;
        }
        let id = (nj * self.nx + ni) * 4 + k;
        if self.done[id] {
            return;
        }
        let piece = if k.is_multiple_of(2) {
            self.level[j * self.nx + i.min(ni)]
        } else {
            self.upright[j.min(nj) * self.nx + i]
        };
        if piece & 1 != 0 {
            return;
        }
        let len = (self.xs[ni] - self.xs[i]).abs() + (self.ys[nj] - self.ys[j]).abs();
        let c = base
            + if piece & 2 != 0 { len * 3. } else { len }
            + if dir >= 0 && k != dir as usize {
                4000.
            } else {
                0.
            }
            + if goal && self.td >= 0 && k != self.td as usize {
                4000.
            } else {
                0.
            };
        if c > self.cost[id] || (c == self.cost[id] && was >= self.from[id]) {
            return;
        }
        let better = c < self.cost[id];
        self.cost[id] = c;
        self.from[id] = was;
        if !better {
            return;
        }
        self.rank[id] =
            c + (self.xs[self.gi] - self.xs[ni]).abs() + (self.ys[self.gj] - self.ys[nj]).abs();
        if self.place[id] >= 0 {
            self.up(self.place[id] as usize)
        } else {
            self.heap.push(id);
            self.up(self.heap.len() - 1)
        }
    }
    fn mark(&mut self, b: Rect, flag: u8) {
        for j in 0..self.ny {
            if self.ys[j] >= b.y1 {
                break;
            }
            if j + 1 < self.ny && self.ys[j + 1] > b.y0 {
                for i in 0..self.nx {
                    if self.xs[i] >= b.x1 {
                        break;
                    }
                    if self.xs[i] > b.x0 {
                        self.upright[j * self.nx + i] |= flag
                    }
                }
            }
            if self.ys[j] > b.y0 {
                for i in 0..self.nx - 1 {
                    if self.xs[i] >= b.x1 {
                        break;
                    }
                    if self.xs[i + 1] > b.x0 {
                        self.level[j * self.nx + i] |= flag
                    }
                }
            }
        }
    }
}
fn find(
    s: Pt,
    sd: i32,
    t: Pt,
    td: i32,
    near: &mut Near,
    work: &mut Work,
) -> Result<Option<Vec<Pt>>, Box2> {
    let sx = whole(s.x);
    let sy = whole(s.y);
    let tx = whole(t.x);
    let ty = whole(t.y);
    let mut area = span(&[s, t]).grown(16000.);
    work.reach = work.reach.join(area);
    let first = near.blocks(area)?;
    if first.len() > 40 {
        return Ok(None);
    }
    for r in first {
        area = area.join(r.grown(1000.))
    }
    area = area.meet(span(&[s, t]).grown(60000.));
    work.reach = work.reach.join(area);
    let all = near.blocks(area)?;
    if all.len() > 40 {
        return Ok(None);
    }
    let mut blocks = vec![];
    let mut tight = vec![];
    let mut xs = vec![sx, tx, round((sx + tx) / 2.)];
    let mut ys = vec![sy, ty, round((sy + ty) / 2.)];
    for r in all {
        if r.holds(sx, sy) || r.holds(tx, ty) {
            continue;
        }
        let wide = r.grown(1000.);
        let close = wide.holds(sx, sy) || wide.holds(tx, ty);
        blocks.push(if close { r } else { wide });
        if close {
            tight.push(wide)
        }
        let add = if close { vec![r, wide] } else { vec![wide] };
        for b in add {
            for x in [b.x0, b.x1] {
                if x >= area.x0 && x <= area.x1 {
                    xs.push(x)
                }
            }
            for y in [b.y0, b.y1] {
                if y >= area.y0 && y <= area.y1 {
                    ys.push(y)
                }
            }
        }
    }
    xs.sort_by(f64::total_cmp);
    xs.dedup_by(|a, b| *a == *b);
    ys.sort_by(f64::total_cmp);
    ys.dedup_by(|a, b| *a == *b);
    let nx = xs.len();
    let ny = ys.len();
    let size = nx * ny * 4;
    let i0 = xs.iter().position(|x| *x == sx).unwrap();
    let j0 = ys.iter().position(|y| *y == sy).unwrap();
    let gi = xs.iter().position(|x| *x == tx).unwrap();
    let gj = ys.iter().position(|y| *y == ty).unwrap();
    let mut search = Search {
        xs,
        ys,
        nx,
        ny,
        gi,
        gj,
        td,
        level: vec![0; nx * ny],
        upright: vec![0; nx * ny],
        cost: vec![f64::INFINITY; size],
        from: vec![-1; size],
        done: vec![false; size],
        heap: vec![],
        rank: vec![0.; size],
        place: vec![-1; size],
    };
    for b in blocks {
        search.mark(b, 1)
    }
    for b in tight {
        search.mark(b, 2)
    }
    for k in 0..4 {
        search.step(i0, j0, k, -1, 0., sd)
    }
    while !search.heap.is_empty() {
        let before = work.left;
        work.left -= 1.;
        if before <= 0. {
            work.left = 0.;
            return Ok(None);
        }
        let id = search.pop();
        search.done[id] = true;
        let cell = id >> 2;
        let i = cell % nx;
        let j = (cell - i) / nx;
        if i == gi && j == gj {
            let mut out = vec![];
            let mut v = id as isize;
            while v >= 0 {
                let c = v as usize >> 2;
                out.push(Pt {
                    x: search.xs[c % nx] / 100.,
                    y: search.ys[c / nx] / 100.,
                });
                v = search.from[v as usize]
            }
            out.push(s);
            out.reverse();
            return Ok(Some(out));
        }
        for k in 0..4 {
            search.step(i, j, k, id as isize, search.cost[id], (id & 3) as i32)
        }
    }
    Ok(None)
}
fn run_to(base: Pt, tip: Pt, near: &mut Near) -> Result<Pt, Box2> {
    let x = whole(base.x);
    let y = whole(base.y);
    let k = dir(Pt {
        x: tip.x - base.x,
        y: tip.y - base.y,
    });
    if k < 0 {
        return Ok(tip);
    }
    let k = k as usize;
    let full = (whole(tip.x) - x).abs() + (whole(tip.y) - y).abs();
    let mut gap = full;
    let mut met = false;
    for r in near.blocks(span(&[base, tip]))? {
        if r.holds(x, y) {
            continue;
        }
        let across = if k.is_multiple_of(2) {
            y > r.y0 && y < r.y1
        } else {
            x > r.x0 && x < r.x1
        };
        let d = match k {
            0 => r.x0 - x,
            1 => r.y0 - y,
            2 => x - r.x1,
            _ => y - r.y1,
        };
        if across && d >= 0. && d <= gap {
            gap = d;
            met = true
        }
    }
    if !met {
        return Ok(tip);
    }
    let len = (gap / 2.).floor();
    Ok(Pt {
        x: (x + DX[k] as f64 * len) / 100.,
        y: (y + DY[k] as f64 * len) / 100.,
    })
}
pub(super) fn elbow(a: Res, b: Res, near: &mut Near, work: &mut Work) -> Result<Vec<Pt>, Box2> {
    let raw = elbow_raw(a, b);
    let tip_a = raw[1];
    let tip_b = raw[raw.len() - 2];
    let out_a = if a.box2.is_some() { stub_base(a) } else { a.pt };
    let out_b = if b.box2.is_some() { stub_base(b) } else { b.pt };
    let mut open = vec![out_a];
    open.extend(&raw[1..raw.len() - 1]);
    open.push(out_b);
    work.reach = span(&open);
    if clear(&open, near)? {
        return Ok(tidy(&raw, true));
    }
    let s = run_to(out_a, tip_a, near)?;
    let t = run_to(out_b, tip_b, near)?;
    let way = find(
        s,
        dir(Pt {
            x: tip_a.x - out_a.x,
            y: tip_a.y - out_a.y,
        }),
        t,
        dir(Pt {
            x: out_b.x - tip_b.x,
            y: out_b.y - tip_b.y,
        }),
        near,
        work,
    )?;
    let out = if let Some(way) = way {
        let mut pts = vec![a.pt, out_a];
        pts.extend(way);
        pts.extend([out_b, b.pt]);
        pts
    } else {
        raw
    };
    Ok(tidy(&out, true))
}
pub(super) fn elbow_stops(stops: &[Pt], near: &mut Near, work: &mut Work) -> Result<Vec<Pt>, Box2> {
    let mut out = vec![stops[0]];
    let mut d = -1;
    work.reach = span(stops);
    for pair in stops.windows(2) {
        let s = pair[0];
        let t = pair[1];
        if s == t {
            continue;
        }
        let mut leg = vec![s, Pt { x: t.x, y: s.y }, t];
        if !clear(&leg, near)? {
            leg = find(s, d, t, -1, near, work)?.unwrap_or(leg)
        }
        out.extend(&leg[1..]);
        d = dir(last_dir(&leg))
    }
    Ok(tidy(&out, true))
}
