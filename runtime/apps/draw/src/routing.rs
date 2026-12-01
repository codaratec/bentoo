// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Frozen rule 1 and rule 2 geometry. Projection contains no document content.
//! Near is a replayable query tape: the host supplies precisely its existing
//! callback's answers, rather than serializing a whole scene for each gesture.
use serde_json::{json, Value};
#[path = "routing_search.rs"]
mod search;
use search::{Near, Work};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Pt {
    pub x: f64,
    pub y: f64,
}
#[derive(Clone, Copy, Debug)]
pub(super) struct Box2 {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}
pub(super) const NORMAL: [Pt; 4] = [
    Pt { x: 0., y: -1. },
    Pt { x: 1., y: 0. },
    Pt { x: 0., y: 1. },
    Pt { x: -1., y: 0. },
];
fn side(s: &Value) -> Option<usize> {
    match s.as_str()? {
        "top" => Some(0),
        "right" => Some(1),
        "bottom" => Some(2),
        "left" => Some(3),
        _ => None,
    }
}
fn num(v: &Value) -> f64 {
    v.as_f64().filter(|n| n.is_finite()).unwrap_or(0.)
}
fn fin(v: &Value) -> f64 {
    num(v).clamp(-1e9, 1e9)
}
pub(super) fn round(v: f64) -> f64 {
    let n = v.floor();
    if v - n < 0.5 {
        n
    } else {
        n + 1.
    }
}
fn rounded(v: f64, scale: f64) -> f64 {
    let n = round(v * scale) / scale;
    if n == 0. {
        0.
    } else {
        n
    }
}
pub(super) fn r2(v: f64) -> f64 {
    rounded(v, 100.)
}
fn r6(v: f64) -> f64 {
    rounded(v, 1e6)
}
pub(super) fn p(x: f64, y: f64) -> Pt {
    Pt { x: r2(x), y: r2(y) }
}
fn pv(v: &Value) -> Pt {
    Pt {
        x: num(&v["x"]),
        y: num(&v["y"]),
    }
}
fn pj(p: Pt) -> Value {
    json!({"x":p.x,"y":p.y})
}
pub(super) fn bj(b: Box2) -> Value {
    json!({"x":b.x,"y":b.y,"w":b.w,"h":b.h})
}
fn box_of(s: &Value) -> Box2 {
    Box2 {
        x: fin(&s["x"]),
        y: fin(&s["y"]),
        w: fin(&s["w"]).max(0.),
        h: fin(&s["h"]).max(0.),
    }
}
fn center(b: Box2) -> Pt {
    Pt {
        x: b.x + b.w / 2.,
        y: b.y + b.h / 2.,
    }
}
fn fmt(p: Pt) -> String {
    format!("{} {}", r2(p.x), r2(p.y))
}
fn lines(pts: &[Pt]) -> String {
    pts.iter()
        .enumerate()
        .map(|(i, p)| format!("{} {}", if i == 0 { "M" } else { "L" }, fmt(*p)))
        .collect::<Vec<_>>()
        .join(" ")
}
fn unit(a: Pt, b: Pt) -> Option<Pt> {
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    let len = (dx * dx + dy * dy).sqrt();
    (len > 1e-9).then(|| Pt {
        x: r6(dx / len),
        y: r6(dy / len),
    })
}
fn axis(a: Pt, b: Pt) -> Pt {
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    if dx.abs() >= dy.abs() {
        NORMAL[if dx < 0. { 3 } else { 1 }]
    } else {
        NORMAL[if dy < 0. { 0 } else { 2 }]
    }
}
fn mode(e: &Value, s: Option<&Value>) -> u8 {
    if e["el"].as_str().is_none_or(str::is_empty) || s.is_none() {
        0
    } else if e["at"].as_array().is_some_and(|a| a.len() >= 2) {
        1
    } else if side(&e["side"]).is_some() {
        2
    } else {
        3
    }
}
fn max_index(v: [f64; 4]) -> usize {
    let mut best = 0;
    for i in 1..4 {
        if v[i] > v[best] {
            best = i
        }
    }
    best
}
fn anchor(e: &Value, s: Option<&Value>, toward: Pt) -> (Pt, Option<usize>) {
    let m = mode(e, s);
    let Some(s) = s.filter(|_| m != 0) else {
        return (p(fin(&e["x"]), fin(&e["y"])), None);
    };
    let b = box_of(s);
    let c = center(b);
    if m == 1 {
        let u = fin(&e["at"][0]).clamp(0., 1.);
        let v = fin(&e["at"][1]).clamp(0., 1.);
        let d = [v * b.h, (1. - u) * b.w, (1. - v) * b.h, u * b.w];
        let mut best = 0;
        for i in 1..4 {
            if d[i] < d[best] {
                best = i
            }
        }
        return (p(b.x + u * b.w, b.y + v * b.h), Some(best));
    }
    let hull = s["hull"].as_array().filter(|_| b.w > 0. && b.h > 0.);
    let leaves = |dx: f64, dy: f64| -> Option<Pt> {
        let hull = hull?;
        let mut far = -1.;
        for i in 0..hull.len() {
            let a = pv(&hull[i]);
            let q = pv(&hull[(i + 1) % hull.len()]);
            let ex = q.x - a.x;
            let ey = q.y - a.y;
            let den = dx * ey - dy * ex;
            if den == 0. {
                continue;
            }
            let t = ((a.x - c.x) * ey - (a.y - c.y) * ex) / den;
            let u = ((a.x - c.x) * dy - (a.y - c.y) * dx) / den;
            if (0. ..=1.).contains(&u) && t >= 0. && t > far {
                far = t
            }
        }
        (far >= 0. && far.is_finite()).then_some(Pt {
            x: c.x + dx * far,
            y: c.y + dy * far,
        })
    };
    if m == 2 {
        let side = side(&e["side"]).unwrap();
        let n = NORMAL[side];
        let q = leaves(n.x, n.y).unwrap_or(match side {
            0 => Pt { x: c.x, y: b.y },
            1 => Pt {
                x: b.x + b.w,
                y: c.y,
            },
            2 => Pt {
                x: c.x,
                y: b.y + b.h,
            },
            _ => Pt { x: b.x, y: c.y },
        });
        return (p(q.x, q.y), Some(side));
    }
    let mut dx = toward.x.clamp(-1e9, 1e9) - c.x;
    let mut dy = toward.y.clamp(-1e9, 1e9) - c.y;
    let mag = dx.abs().max(dy.abs());
    if mag <= 0. {
        dx = 1.;
        dy = 0.
    } else {
        dx /= mag;
        dy /= mag
    }
    let q = leaves(dx, dy).unwrap_or_else(|| {
        let rx = b.w / 2.;
        let ry = b.h / 2.;
        if rx > 0. && ry > 0. {
            let t = match s["outline"].as_str() {
                Some("ellipse") => {
                    Some(1. / ((dx / rx) * (dx / rx) + (dy / ry) * (dy / ry)).sqrt())
                }
                Some("diamond") => Some(1. / (dx.abs() / rx + dy.abs() / ry)),
                _ => None,
            };
            if let Some(t) = t {
                return Pt {
                    x: c.x + dx * t,
                    y: c.y + dy * t,
                };
            }
        }
        let k = b.w + b.h + 1.;
        let tx = c.x + dx * k;
        let ty = c.y + dy * k;
        let dx = tx - c.x;
        let dy = ty - c.y;
        if dx == 0. && dy == 0. {
            return c;
        }
        let sx = if dx != 0. {
            b.w / 2. / dx.abs()
        } else {
            f64::INFINITY
        };
        let sy = if dy != 0. {
            b.h / 2. / dy.abs()
        } else {
            f64::INFINITY
        };
        let t = sx.min(sy);
        Pt {
            x: c.x + dx * t,
            y: c.y + dy * t,
        }
    });
    let (w, h) = if b.w > 0. && b.h > 0. {
        (b.w, b.h)
    } else {
        (1., 1.)
    };
    (
        p(q.x, q.y),
        Some(max_index([-dy * w, dx * h, dy * w, -dx * h])),
    )
}
pub(super) fn sin_cos(deg: f64) -> (f64, f64) {
    let mut d = deg % 360.;
    if d < 0. {
        d += 360.
    }
    if d >= 360. || d.is_nan() {
        d = 0.
    }
    let quarter = (d / 90.).floor() as i32;
    let mut r = d - f64::from(quarter) * 90.;
    let flip = r > 45.;
    if flip {
        r = 90. - r
    }
    let x = r * 0.017_453_292_519_943_295;
    let q = x * x;
    let sin = x
        * (1.
            + q * (-1. / 6.
                + q * (1. / 120.
                    + q * (-1. / 5040. + q * (1. / 362880. + q * (-1. / 39916800.))))));
    let cos = 1.
        + q * (-1. / 2.
            + q * (1. / 24.
                + q * (-1. / 720.
                    + q * (1. / 40320. + q * (-1. / 3628800. + q * (1. / 479001600.))))));
    let (s, c) = if flip { (cos, sin) } else { (sin, cos) };
    match quarter {
        1 => (c, -s),
        2 => (-s, -c),
        3 => (-c, s),
        _ => (s, c),
    }
}
fn rotation(s: &Value) -> f64 {
    num(&s["rot"])
}
fn bounds(s: &Value) -> Box2 {
    let b = box_of(s);
    let rot = rotation(s);
    if rot % 360. == 0. {
        return b;
    }
    let (s, c) = sin_cos(rot);
    let w = r2(b.w * c.abs() + b.h * s.abs());
    let h = r2(b.w * s.abs() + b.h * c.abs());
    let m = center(b);
    Box2 {
        x: r2(m.x - w / 2.),
        y: r2(m.y - h / 2.),
        w,
        h,
    }
}
#[derive(Clone, Copy)]
pub(super) struct Res {
    pub pt: Pt,
    pub side: Option<usize>,
    pub box2: Option<Box2>,
    pub out: Option<Pt>,
    pub own: Option<usize>,
}
fn resolve(e: &Value, s: Option<&Value>, toward: Pt, rule2: bool) -> Res {
    let rot = s.map_or(0., rotation);
    if !rule2 || rot % 360. == 0. || mode(e, s) == 0 {
        let (pt, side) = anchor(e, s, toward);
        return Res {
            pt,
            side,
            box2: side.and(s.map(box_of)),
            out: side.map(|i| NORMAL[i]),
            own: side,
        };
    }
    let shape = s.unwrap();
    let (sn, cs) = sin_cos(rot);
    let m = center(box_of(shape));
    let x = toward.x - m.x;
    let y = toward.y - m.y;
    let (pt, own) = anchor(
        e,
        s,
        Pt {
            x: m.x + x * cs + y * sn,
            y: m.y - x * sn + y * cs,
        },
    );
    let own = own.unwrap_or(1);
    let u = NORMAL[own];
    let out = Pt {
        x: r6(u.x * cs - u.y * sn),
        y: r6(u.x * sn + u.y * cs),
    };
    let side = max_index(NORMAL.map(|n| n.x * out.x + n.y * out.y));
    let px = pt.x - m.x;
    let py = pt.y - m.y;
    Res {
        pt: p(m.x + px * cs - py * sn, m.y + px * sn + py * cs),
        side: Some(side),
        box2: Some(bounds(shape)),
        out: Some(out),
        own: Some(own),
    }
}
fn waypoints(v: &Value) -> Vec<Pt> {
    v.as_array()
        .map(|a| {
            a.as_chunks::<2>()
                .0
                .iter()
                .filter_map(|v| {
                    Some(p(
                        v[0].as_f64()?.clamp(-1e9, 1e9),
                        v[1].as_f64()?.clamp(-1e9, 1e9),
                    ))
                })
                .collect()
        })
        .unwrap_or_default()
}
pub(super) fn tidy(pts: &[Pt], collinear: bool) -> Vec<Pt> {
    let mut out: Vec<Pt> = vec![];
    for q in pts {
        if out.last() == Some(q) {
            continue;
        }
        while collinear && out.len() >= 2 {
            let a = out[out.len() - 2];
            let b = out[out.len() - 1];
            if (a.x == b.x && b.x == q.x && (b.y - a.y) * (q.y - b.y) > 0.)
                || (a.y == b.y && b.y == q.y && (b.x - a.x) * (q.x - b.x) > 0.)
            {
                out.pop();
            } else {
                break;
            }
        }
        out.push(*q)
    }
    if out.len() < 2 {
        out.push(out.first().copied().unwrap_or(Pt { x: 0., y: 0. }))
    }
    out
}
fn length(pts: &[Pt]) -> f64 {
    let mut n = 0.;
    for s in pts.windows(2) {
        let dx = s[1].x - s[0].x;
        let dy = s[1].y - s[0].y;
        n += (dx * dx + dy * dy).sqrt()
    }
    n
}
pub(super) fn first_dir(pts: &[Pt]) -> Pt {
    pts.iter()
        .skip(1)
        .find_map(|q| unit(pts[0], *q))
        .unwrap_or(Pt { x: 1., y: 0. })
}
pub(super) fn last_dir(pts: &[Pt]) -> Pt {
    pts.iter()
        .rev()
        .skip(1)
        .find_map(|q| unit(*q, *pts.last().unwrap()))
        .unwrap_or(Pt { x: 1., y: 0. })
}
fn point_along(pts: &[Pt], t: f64) -> Pt {
    if pts.is_empty() {
        return Pt { x: 0., y: 0. };
    }
    let total = length(pts);
    let want = t.clamp(0., 1.) * total;
    if total <= 0. {
        return p(pts[0].x, pts[0].y);
    }
    let mut run = 0.;
    for pair in pts.windows(2) {
        let a = pair[0];
        let b = pair[1];
        let dx = b.x - a.x;
        let dy = b.y - a.y;
        let len = (dx * dx + dy * dy).sqrt();
        if len > 0. && run + len >= want {
            let k = ((want - run) / len).clamp(0., 1.);
            return p(a.x + dx * k, a.y + dy * k);
        }
        run += len
    }
    let q = *pts.last().unwrap();
    p(q.x, q.y)
}
fn distance(pts: &[Pt], q: Pt) -> f64 {
    let mut best = f64::INFINITY;
    for i in 0..pts.len() {
        let a = pts[i.saturating_sub(1)];
        let b = pts[i];
        let dx = b.x - a.x;
        let dy = b.y - a.y;
        let len2 = dx * dx + dy * dy;
        let k = if len2 > 0. {
            ((q.x - a.x) * dx + (q.y - a.y) * dy) / len2
        } else {
            0.
        }
        .clamp(0., 1.);
        let ex = q.x - (a.x + dx * k);
        let ey = q.y - (a.y + dy * k);
        best = best.min((ex * ex + ey * ey).sqrt())
    }
    best
}
pub(super) fn stub_base(e: Res) -> Pt {
    let (Some(side), Some(b)) = (e.side, e.box2) else {
        return e.pt;
    };
    match side {
        0 => Pt { x: e.pt.x, y: b.y },
        1 => Pt {
            x: b.x + b.w,
            y: e.pt.y,
        },
        2 => Pt {
            x: e.pt.x,
            y: b.y + b.h,
        },
        _ => Pt { x: b.x, y: e.pt.y },
    }
}
fn cuts(a: Pt, b: Pt, r: Box2) -> bool {
    a.x.max(b.x) > r.x + 0.02
        && a.x.min(b.x) < r.x + r.w - 0.02
        && a.y.max(b.y) > r.y + 0.02
        && a.y.min(b.y) < r.y + r.h - 0.02
}
pub(super) fn elbow_raw(a: Res, b: Res) -> Vec<Pt> {
    let na = a.side.map_or_else(|| axis(a.pt, b.pt), |i| NORMAL[i]);
    let nb = b.side.map_or_else(|| axis(b.pt, a.pt), |i| NORMAL[i]);
    let ba = stub_base(a);
    let bb = stub_base(b);
    let mut la = if a.box2.is_some() { 20. } else { 0. };
    let mut lb = if b.box2.is_some() { 20. } else { 0. };
    if a.box2.is_some() && b.box2.is_some() {
        if na.x == -nb.x && na.y == -nb.y {
            let g = (bb.x - ba.x) * na.x + (bb.y - ba.y) * na.y;
            if g > 0. {
                la = 20_f64.min(g / 2.);
                lb = la
            }
        }
    } else if a.box2.is_some() {
        let g = (b.pt.x - ba.x) * na.x + (b.pt.y - ba.y) * na.y;
        if g > 0. && g < 20. {
            la = g
        }
    } else if b.box2.is_some() {
        let g = (a.pt.x - bb.x) * nb.x + (a.pt.y - bb.y) * nb.y;
        if g > 0. && g < 20. {
            lb = g
        }
    }
    let aa = p(ba.x + na.x * la, ba.y + na.y * la);
    let zz = p(bb.x + nb.x * lb, bb.y + nb.y * lb);
    let (mut x0, mut x1, mut y0, mut y1) = (
        aa.x.min(zz.x),
        aa.x.max(zz.x),
        aa.y.min(zz.y),
        aa.y.max(zz.y),
    );
    for bx in [a.box2, b.box2].into_iter().flatten() {
        x0 = x0.min(bx.x);
        x1 = x1.max(bx.x + bx.w);
        y0 = y0.min(bx.y);
        y1 = y1.max(bx.y + bx.h)
    }
    let xs = [r2((aa.x + zz.x) / 2.), r2(x0 - 20.), r2(x1 + 20.)];
    let ys = [r2((aa.y + zz.y) / 2.), r2(y0 - 20.), r2(y1 + 20.)];
    let mut mids: Vec<Vec<Pt>> = vec![];
    if aa.x == zz.x || aa.y == zz.y {
        mids.push(vec![])
    }
    mids.push(vec![Pt { x: xs[0], y: aa.y }, Pt { x: xs[0], y: zz.y }]);
    mids.push(vec![Pt { x: aa.x, y: ys[0] }, Pt { x: zz.x, y: ys[0] }]);
    mids.push(vec![Pt { x: zz.x, y: aa.y }]);
    mids.push(vec![Pt { x: aa.x, y: zz.y }]);
    for x in &xs[1..] {
        mids.push(vec![Pt { x: *x, y: aa.y }, Pt { x: *x, y: zz.y }])
    }
    for y in &ys[1..] {
        mids.push(vec![Pt { x: aa.x, y: *y }, Pt { x: zz.x, y: *y }])
    }
    let mut best = None;
    let mut best_cost = [0.; 4];
    for mid in mids {
        let mut raw = vec![a.pt, aa];
        raw.extend(mid);
        raw.extend([zz, b.pt]);
        let path = tidy(&raw, true);
        let mut faults = 0;
        let last = raw.len() - 2;
        for i in 0..=last {
            if a.box2
                .is_some_and(|bx| i != 0 && cuts(raw[i], raw[i + 1], bx))
            {
                faults += 1
            }
            if b.box2
                .is_some_and(|bx| i != last && cuts(raw[i], raw[i + 1], bx))
            {
                faults += 1
            }
        }
        for v in path.windows(3) {
            if (v[0].x == v[1].x && v[1].x == v[2].x) || (v[0].y == v[1].y && v[1].y == v[2].y) {
                faults += 1
            }
        }
        let mut against = 0;
        if a.box2.is_none() && first_dir(&path) != na {
            against += 2
        }
        if b.box2.is_none() && last_dir(&path) != (Pt { x: -nb.x, y: -nb.y }) {
            against += 1
        }
        let cost = [
            f64::from(faults),
            (path.len() - 2) as f64,
            f64::from(against),
            r2(length(&path)),
        ];
        if best.is_none() || cost < best_cost {
            best = Some(raw);
            best_cost = cost
        }
    }
    best.unwrap_or_else(|| vec![a.pt, b.pt])
}
fn finish(d: String, flat: Vec<Pt>, da: Pt, db: Pt, label: &Value) -> Value {
    let mut x0 = flat[0].x;
    let mut y0 = flat[0].y;
    let mut x1 = x0;
    let mut y1 = y0;
    for q in &flat {
        x0 = x0.min(q.x);
        x1 = x1.max(q.x);
        y0 = y0.min(q.y);
        y1 = y1.max(q.y)
    }
    let t = label.as_f64().unwrap_or(0.5).clamp(0., 1.);
    json!({"a":pj(flat[0]),"b":pj(*flat.last().unwrap()),"d":d,"flat":flat.iter().copied().map(pj).collect::<Vec<_>>(),"da":pj(da),"db":pj(db),"label":pj(point_along(&flat,t)),"box":bj(Box2{x:x0,y:y0,w:r2(x1-x0),h:r2(y1-y0)})})
}
fn point_route(q: Pt, kind: &str, label: &Value) -> Value {
    let f = fmt(q);
    let d = if kind == "curve" {
        format!("M {f} C {f} {f} {f}")
    } else {
        format!("M {f} L {f}")
    };
    finish(
        d,
        vec![q, q],
        Pt { x: 1., y: 0. },
        Pt { x: 1., y: 0. },
        label,
    )
}
fn curve(a: Pt, b: Pt, way: &[Pt], out_a: Option<Pt>, out_b: Option<Pt>, label: &Value) -> Value {
    let mut chain = vec![a];
    let mut d = format!("M {}", fmt(a));
    if way.is_empty() {
        let dx = b.x - a.x;
        let dy = b.y - a.y;
        let len = ((dx * dx + dy * dy).sqrt() / 2.).clamp(30., 200.);
        let oa = out_a.or_else(|| unit(a, b)).unwrap_or(Pt { x: 1., y: 0. });
        let ob = out_b.or_else(|| unit(b, a)).unwrap_or(Pt { x: -1., y: 0. });
        let c1 = p(a.x + oa.x * len, a.y + oa.y * len);
        let c2 = p(b.x + ob.x * len, b.y + ob.y * len);
        chain.extend([c1, c2, b]);
        d += &format!(" C {} {} {}", fmt(c1), fmt(c2), fmt(b));
    } else {
        let mut pts = vec![a];
        pts.extend(way);
        pts.push(b);
        for i in 0..pts.len() - 1 {
            let before = pts[i.saturating_sub(1)];
            let after = pts[(i + 2).min(pts.len() - 1)];
            let c1 = p(
                pts[i].x + (pts[i + 1].x - before.x) / 6.,
                pts[i].y + (pts[i + 1].y - before.y) / 6.,
            );
            let c2 = p(
                pts[i + 1].x - (after.x - pts[i].x) / 6.,
                pts[i + 1].y - (after.y - pts[i].y) / 6.,
            );
            d += &format!(" C {} {} {}", fmt(c1), fmt(c2), fmt(pts[i + 1]));
            chain.extend([
                p(c1.x.clamp(-1e9, 1e9), c1.y.clamp(-1e9, 1e9)),
                p(c2.x.clamp(-1e9, 1e9), c2.y.clamp(-1e9, 1e9)),
                p(pts[i + 1].x.clamp(-1e9, 1e9), pts[i + 1].y.clamp(-1e9, 1e9)),
            ]);
        }
        *chain.last_mut().unwrap() = b;
    }
    let mut flat = vec![chain[0]];
    for i in (0..chain.len() - 3).step_by(3) {
        let [a, c1, c2, b] = [chain[i], chain[i + 1], chain[i + 2], chain[i + 3]];
        for s in 1..16 {
            let t = f64::from(s) / 16.;
            let u = 1. - t;
            let aa = u * u * u;
            let bb = 3. * u * u * t;
            let cc = 3. * u * t * t;
            let dd = t * t * t;
            flat.push(p(
                aa * a.x + bb * c1.x + cc * c2.x + dd * b.x,
                aa * a.y + bb * c1.y + cc * c2.y + dd * b.y,
            ))
        }
        flat.push(b)
    }
    finish(d, flat, first_dir(&chain), last_dir(&chain), label)
}
fn route(req: &Value, near: &mut Near, work: &mut Work) -> Result<Value, Box2> {
    let edge = &req["edge"];
    let rule2 = req["router"].as_f64().unwrap_or(1.) >= 2.;
    let kind = match edge["route"].as_str() {
        Some("straight") => "straight",
        Some("curve") => "curve",
        _ => "elbow",
    };
    let from = &edge["from"];
    let to = &edge["to"];
    let way = waypoints(&edge["pts"]);
    let sa = req.get("a").filter(|v| v.is_object());
    let sb = req.get("b").filter(|v| v.is_object());
    let ma = mode(from, sa);
    let mb = mode(to, sb);
    let zero = Pt { x: 0., y: 0. };
    let self_edge = sa.is_some() && sb.is_some() && from["el"] == to["el"] && way.is_empty();
    let (a, b);
    if self_edge {
        let to_side = if mb == 3 {
            None
        } else {
            let r = resolve(to, sb, zero, rule2);
            if rule2 {
                r.own
            } else {
                r.side
            }
        };
        let ae = json!({"el":from["el"],"side":if to_side==Some(1){"bottom"}else{"right"}});
        a = resolve(if ma == 3 { &ae } else { from }, sa, zero, rule2);
        let bs = if rule2 { a.own } else { a.side };
        let be = json!({"el":to["el"],"side":if bs==Some(2){"right"}else{"bottom"}});
        b = resolve(if mb == 3 { &be } else { to }, sb, zero, rule2);
    } else {
        let face = |other: &Value, s: Option<&Value>, m: u8, wp: Option<&Pt>| {
            wp.copied().unwrap_or_else(|| {
                if let Some(s) = s.filter(|_| m == 3) {
                    center(box_of(s))
                } else {
                    resolve(other, s, zero, rule2).pt
                }
            })
        };
        a = resolve(
            from,
            sa,
            if ma == 3 {
                face(to, sb, mb, way.first())
            } else {
                zero
            },
            rule2,
        );
        b = resolve(
            to,
            sb,
            if mb == 3 {
                face(from, sa, ma, way.last())
            } else {
                zero
            },
            rule2,
        );
    }
    if way.is_empty() && a.pt == b.pt {
        return Ok(point_route(a.pt, kind, &edge["labelAt"]));
    }
    if kind == "curve" {
        return Ok(curve(a.pt, b.pt, &way, a.out, b.out, &edge["labelAt"]));
    }
    let mut stops = vec![a.pt];
    stops.extend(&way);
    stops.push(b.pt);
    let flat = if kind == "straight" && !self_edge {
        tidy(&stops, false)
    } else if rule2 {
        if way.is_empty() {
            search::elbow(a, b, near, work)?
        } else {
            search::elbow_stops(&stops, near, work)?
        }
    } else if way.is_empty() {
        tidy(&elbow_raw(a, b), true)
    } else {
        let mut out = vec![];
        for pair in stops.windows(2) {
            out.extend([
                pair[0],
                Pt {
                    x: pair[1].x,
                    y: pair[0].y,
                },
            ]);
        }
        out.push(b.pt);
        tidy(&out, true)
    };
    let mut out = finish(
        lines(&flat),
        flat.clone(),
        first_dir(&flat),
        last_dir(&flat),
        &edge["labelAt"],
    );
    if rule2 && (kind != "straight" || self_edge) {
        out["reach"] = bj(work.reach.box2())
    }
    Ok(out)
}
fn bounded(v: &Value) -> bool {
    match v {
        Value::Array(a) => a.len() <= 4096 && a.iter().all(bounded),
        Value::Object(m) => m.len() <= 32 && m.values().all(bounded),
        Value::String(s) => s.len() <= 8192,
        _ => true,
    }
}
pub fn dispatch(req: &Value) -> Option<Value> {
    let op = req["op"].as_str()?;
    if !op.starts_with("draw.routing.") {
        return None;
    }
    if !bounded(req) {
        return Some(
            json!({"ok":false,"error":{"code":"routing_budget","message":"Routing projection exceeds its budget"}}),
        );
    }
    let reply = match op {
        "draw.routing.route" => {
            if !req["edge"].is_object()
                || req["near"].as_array().is_some_and(|a| a.len() > 256)
                || req["edge"]["pts"].as_array().is_some_and(|a| a.len() > 512)
            {
                return Some(
                    json!({"ok":false,"error":{"code":"routing_input","message":"Invalid routing projection"}}),
                );
            }
            let mut near = Near::new(&req["near"]);
            let mut work = Work::new(&req["work"]);
            match route(req, &mut near, &mut work) {
                Ok(r) => json!({"ok":true,"route":r,"work":work.json()}),
                Err(b) => json!({"ok":true,"need":bj(b),"query":near.index}),
            }
        }
        "draw.routing.bounds" => json!({"ok":true,"box":bj(bounds(&req["shape"]))}),
        "draw.routing.anchor" => {
            let r = resolve(
                &req["end"],
                req.get("shape").filter(|v| v.is_object()),
                pv(&req["toward"]),
                num(&req["router"]) >= 2.,
            );
            json!({"ok":true,"pt":pj(r.pt),"side":r.side.map(|i|["top","right","bottom","left"][i])})
        }
        "draw.routing.along" => {
            let pts = req["flat"].as_array()?.iter().map(pv).collect::<Vec<_>>();
            json!({"ok":true,"pt":pj(point_along(&pts,num(&req["t"])))})
        }
        "draw.routing.distance" => {
            let pts = req["flat"].as_array()?.iter().map(pv).collect::<Vec<_>>();
            let d = distance(&pts, pv(&req["point"]));
            json!({"ok":true,"distance":if d.is_finite(){Some(d)}else{None}})
        }
        _ => return None,
    };
    Some(reply)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn frozen_rounding_and_halfway_ties() {
        assert_eq!(r2(-1.005), -1.);
        assert_eq!(round(-2.5), -2.);
        assert_eq!(round(0.499_999_999_999_999_94), 0.);
        assert_eq!(r2(-0.005).to_bits(), 0_f64.to_bits());
        assert_eq!(sin_cos(90.), (1., -0.));
    }
    #[test]
    fn missing_query_is_explicit_and_replay_is_independent() {
        let mut request = json!({"op":"draw.routing.route","router":2,"edge":{"from":{"x":0,"y":0},"to":{"x":100,"y":50}},"near":[]});
        let first = dispatch(&request).unwrap();
        assert_eq!(first["query"], 0);
        assert_eq!(first["need"], json!({"x":0.,"y":0.,"w":100.,"h":50.}));
        assert_eq!(dispatch(&request).unwrap(), first);
        request["near"] = json!([[]]);
        let complete = dispatch(&request).unwrap();
        assert_eq!(complete["route"]["d"], "M 0 0 L 100 0 L 100 50");
        assert_eq!(complete["work"]["left"], 4000.);
    }
    #[test]
    fn search_exhaustion_and_projection_budgets_are_counted() {
        let a = json!({"id":"o","kind":"rect","bounds":{"x":40,"y":-10,"w":20,"h":40}});
        let mut request = json!({"op":"draw.routing.route","router":2,"edge":{"from":{"x":0,"y":0},"to":{"x":100,"y":0}},"near":[],"work":{"left":0}});
        for _ in 0..20 {
            let answer = dispatch(&request).unwrap();
            if answer.get("route").is_some() {
                assert_eq!(answer["work"]["left"], 0.);
                assert_eq!(answer["route"]["d"], "M 0 0 L 100 0");
                break;
            }
            assert!(answer.get("need").is_some());
            request["near"].as_array_mut().unwrap().push(json!([a]));
        }
        request["edge"]["pts"] = Value::Array(vec![json!(0); 514]);
        assert_eq!(dispatch(&request).unwrap()["ok"], false);
        assert!(dispatch(&json!({"op":"draw.routing.unknown"})).is_none());
    }
}
