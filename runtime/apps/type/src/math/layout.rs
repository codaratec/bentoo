// SPDX-License-Identifier: MIT
//! Deterministic baseline geometry and lossless UTF16 HTML construction.
use super::*;
const ASCENT: f64 = 0.75;
const DESCENT: f64 = 0.22;
const AXIS: f64 = 0.25;
const RULE: f64 = 0.048;
const ZW: [u16; 1] = [0x200b];
pub(super) struct Box {
    pub html: Js,
    pub h: f64,
    pub d: f64,
    pub cls: String,
}
fn boxed(html: Js, h: f64, d: f64, cls: &str) -> Box {
    Box {
        html,
        h,
        d,
        cls: cls.into(),
    }
}
fn shown(b: &Box) -> &[u16] {
    if b.html.is_empty() {
        &ZW
    } else {
        &b.html
    }
}
fn size(style: &str) -> Result<f64> {
    match style {
        "D" | "T" => Ok(1.0),
        "S" => Ok(0.7),
        "SS" => Ok(0.5),
        _ => Err("unknown math style"),
    }
}
fn script_style(style: &str) -> &str {
    if matches!(style, "D" | "T") {
        "S"
    } else {
        "SS"
    }
}
fn frac_style(style: &str) -> &str {
    match style {
        "D" => "T",
        "T" => "S",
        _ => "SS",
    }
}
fn js_round(v: f64) -> f64 {
    if !v.is_finite() || v == 0.0 {
        return v;
    }
    let floor = v.floor();
    let r = if v - floor < 0.5 { floor } else { floor + 1.0 };
    if r == 0.0 && v.is_sign_negative() {
        -0.0
    } else {
        r
    }
}
pub(super) fn num(v: f64) -> String {
    let r = js_round(v * 1e4) / 1e4;
    if r == 0.0 {
        "0".into()
    } else if r.is_nan() {
        "NaN".into()
    } else if r == f64::INFINITY {
        "Infinity".into()
    } else if r == f64::NEG_INFINITY {
        "-Infinity".into()
    } else {
        ryu_js::Buffer::new().format(r).into()
    }
}
fn em(v: f64, size: f64) -> String {
    format!("{}em", num(v / size))
}
pub(super) fn escape(s: &[u16]) -> Result<Js> {
    let mut out = vec![];
    for ch in s {
        let entity = match *ch {
            38 => Some("&amp;"),
            60 => Some("&lt;"),
            62 => Some("&gt;"),
            34 => Some("&quot;"),
            _ => None,
        };
        if out.len() + entity.map(str::len).unwrap_or(1) > MAX_HTML {
            return Err("math HTML budget exceeded");
        }
        if let Some(entity) = entity {
            out.extend(entity.encode_utf16());
        } else {
            out.push(*ch);
        }
    }
    Ok(out)
}
trait Part {
    fn length(&self) -> usize;
    fn write(&self, out: &mut Js);
}
impl Part for str {
    fn length(&self) -> usize {
        self.encode_utf16().count()
    }
    fn write(&self, out: &mut Js) {
        out.extend(self.encode_utf16());
    }
}
impl Part for String {
    fn length(&self) -> usize {
        self.as_str().length()
    }
    fn write(&self, out: &mut Js) {
        self.as_str().write(out);
    }
}
impl Part for [u16] {
    fn length(&self) -> usize {
        self.len()
    }
    fn write(&self, out: &mut Js) {
        out.extend_from_slice(self);
    }
}
impl Part for Js {
    fn length(&self) -> usize {
        self.len()
    }
    fn write(&self, out: &mut Js) {
        out.extend_from_slice(self);
    }
}
impl<T: Part + ?Sized> Part for &T {
    fn length(&self) -> usize {
        (**self).length()
    }
    fn write(&self, out: &mut Js) {
        (**self).write(out);
    }
}
struct Limits {
    nodes: usize,
    work: usize,
}
impl Limits {
    fn append<P: Part + ?Sized>(&mut self, out: &mut Js, part: &P) -> Result<()> {
        let len = part.length();
        self.work = self
            .work
            .checked_add(len)
            .ok_or("math work budget exceeded")?;
        if self.work > 32_000_000 || out.len().saturating_add(len) > MAX_HTML {
            return Err("math HTML budget exceeded");
        }
        part.write(out);
        Ok(())
    }
}
macro_rules! html{($cx:expr,$($part:expr),+$(,)?)=>{{let mut out=vec![];$($cx.append(&mut out,&$part)?;)+out}};}
#[derive(Clone)]
struct St<'a> {
    style: &'a str,
    variant: Option<&'a str>,
    alphabet: Option<&'a str>,
}
fn class(v: &Value) -> Result<&str> {
    let s = v.as_str().ok_or("math atom class required")?;
    if matches!(
        s,
        "ord" | "op" | "bin" | "rel" | "open" | "close" | "punct" | "inner"
    ) {
        Ok(s)
    } else {
        Err("unknown math atom class")
    }
}
fn gap_before(s: &str) -> f64 {
    match s {
        "op" | "inner" => 0.167,
        "bin" => 0.222,
        "rel" => 0.278,
        _ => 0.0,
    }
}
fn gap_after(s: &str) -> f64 {
    match s {
        "op" | "punct" | "inner" => 0.167,
        "bin" => 0.222,
        "rel" => 0.278,
        _ => 0.0,
    }
}
fn is_node(v: &Value) -> bool {
    v.is_object() && v["$undefined"] != true
}

fn layout(node: &Value, st: &St, cx: &mut Limits, depth: usize) -> Result<Box> {
    cx.nodes += 1;
    if cx.nodes > 20_000 || depth > 96 {
        return Err("math layout recursion or node budget exceeded");
    }
    size(st.style)?;
    match t(node, "k") {
        "row" => layout_row(node, st, cx, depth),
        "atom" => layout_atom(node, st, cx, depth),
        "text" => layout_text(node, st, cx, depth),
        "err" => layout_err(node, st, cx, depth),
        "space" => layout_space(node, st, cx, depth),
        "style" => layout_style(node, st, cx, depth),
        "font" => layout_font(node, st, cx, depth),
        "op" => layout_op(node, st, cx, depth),
        "frac" => layout_frac(node, st, cx, depth),
        "sqrt" => layout_sqrt(node, st, cx, depth),
        "script" => layout_script(node, st, cx, depth),
        "fence" => layout_fence(node, st, cx, depth),
        "accent" => layout_accent(node, st, cx, depth),
        "bar" => layout_bar(node, st, cx, depth),
        "matrix" => layout_matrix(node, st, cx, depth),
        _ => Err("unknown math node"),
    }
}

fn layout_row(node: &Value, st: &St, cx: &mut Limits, depth: usize) -> Result<Box> {
    let z = size(st.style)?;
    let child = |n: &Value, s: &St, cx: &mut Limits| layout(n, s, cx, depth + 1);
    Ok({
        let body = node["body"].as_array().ok_or("math row body required")?;
        if body.len() > 20_000 {
            return Err("math row budget exceeded");
        }
        let (mut out, mut h, mut d, mut prev, mut first) = (vec![], 0.0f64, 0.0f64, None, None);
        for n in body {
            let b = child(n, st, cx)?;
            if b.html.is_empty() && b.h == 0.0 && b.d == 0.0 && b.cls == "ord" && t(n, "k") == "row"
            {
                continue;
            }
            let cls = if b.cls == "bin"
                && prev
                    .as_deref()
                    .is_none_or(|s| matches!(s, "bin" | "rel" | "open" | "punct" | "op"))
            {
                "ord".into()
            } else {
                b.cls.clone()
            };
            if let Some(p) = prev.as_deref() {
                if !matches!(st.style, "S" | "SS") {
                    let gap = gap_after(p).max(gap_before(&cls));
                    if gap > 0.0 {
                        let space = html!(
                            cx,
                            "<span class=\"t-msp\" style=\"width:",
                            num(gap),
                            "em\"></span>"
                        );
                        cx.append(&mut out, &space)?;
                    }
                }
            }
            cx.append(&mut out, &b.html)?;
            h = h.max(b.h);
            d = d.max(b.d);
            prev = Some(cls.clone());
            if first.is_none() {
                first = Some(cls);
            }
        }
        if out.is_empty() {
            boxed(out, 0.0, 0.0, "ord")
        } else {
            if h == 0.0 && d == 0.0 {
                h = ASCENT * z;
                d = DESCENT * z;
            }
            boxed(
                out,
                h,
                d,
                if body.len() == 1 {
                    first.as_deref().unwrap_or("ord")
                } else {
                    "ord"
                },
            )
        }
    })
}

fn layout_atom(node: &Value, st: &St, cx: &mut Limits, _depth: usize) -> Result<Box> {
    let z = size(st.style)?;
    Ok({
        let mut ch = text(node, "ch")?;
        if let Some(alphabet) = st.alphabet {
            if prototype(alphabet) {
                return Err("legacy prototype alphabet");
            }
            if let Ok(key) = String::from_utf16(&ch) {
                if prototype(&key) {
                    return Err("legacy prototype alphabet member");
                }
                if let Some(s) = TABLES["ALPHABETS"][alphabet]
                    .get(&key)
                    .and_then(Value::as_str)
                {
                    ch = u(s);
                }
            }
        }
        let variant = st
            .variant
            .or_else(|| node["variant"].as_str())
            .unwrap_or("up");
        let klass = match variant {
            "italic" => "t-mi",
            "bold" => "t-mb",
            "bolditalic" => "t-mbi",
            "sans" => "t-msf",
            "mono" => "t-mtt",
            _ => "",
        };
        let html = if klass.is_empty() {
            escape(&ch)?
        } else {
            html!(cx, "<span class=\"", klass, "\">", escape(&ch)?, "</span>")
        };
        boxed(html, ASCENT * z, DESCENT * z, class(&node["cls"])?)
    })
}

fn layout_text(node: &Value, st: &St, cx: &mut Limits, _depth: usize) -> Result<Box> {
    let z = size(st.style)?;
    Ok(boxed(
        html!(
            cx,
            "<span class=\"t-mtext\">",
            escape(&text(node, "s")?)?,
            "</span>"
        ),
        ASCENT * z,
        DESCENT * z,
        "ord",
    ))
}

fn layout_err(node: &Value, st: &St, cx: &mut Limits, _depth: usize) -> Result<Box> {
    let z = size(st.style)?;
    Ok({
        let s = text(node, "s")?;
        boxed(
            html!(
                cx,
                "<span class=\"t-merr\" title=\"",
                escape(&text(node, "msg")?)?,
                "\">",
                escape(if s.is_empty() { &[63] } else { &s })?,
                "</span>"
            ),
            ASCENT * z,
            DESCENT * z,
            "ord",
        )
    })
}

fn layout_space(node: &Value, st: &St, cx: &mut Limits, _depth: usize) -> Result<Box> {
    let z = size(st.style)?;
    Ok({
        let n = node["em"].as_f64().ok_or("math space required")?;
        boxed(
            html!(
                cx,
                "<span class=\"t-msp\" style=\"",
                if n >= 0.0 { "width:" } else { "margin-left:" },
                em(n * z, z),
                "\"></span>"
            ),
            0.0,
            0.0,
            "ord",
        )
    })
}

fn layout_style(node: &Value, st: &St, cx: &mut Limits, depth: usize) -> Result<Box> {
    let z = size(st.style)?;
    let child = |n: &Value, s: &St, cx: &mut Limits| layout(n, s, cx, depth + 1);
    Ok({
        let style = node["style"].as_str().ok_or("math style required")?;
        let inner = child(
            &node["body"],
            &St {
                style,
                ..st.clone()
            },
            cx,
        )?;
        let ratio = size(style)? / z;
        if ratio == 1.0 {
            inner
        } else {
            boxed(
                html!(
                    cx,
                    "<span style=\"font-size:",
                    num(ratio),
                    "em\">",
                    &inner.html,
                    "</span>"
                ),
                inner.h,
                inner.d,
                &inner.cls,
            )
        }
    })
}

fn layout_font(node: &Value, st: &St, cx: &mut Limits, depth: usize) -> Result<Box> {
    let child = |n: &Value, s: &St, cx: &mut Limits| layout(n, s, cx, depth + 1);
    child(
        &node["body"],
        &St {
            variant: node["variant"].as_str().or(st.variant),
            alphabet: node["alphabet"].as_str(),
            ..st.clone()
        },
        cx,
    )
}

fn layout_op(node: &Value, st: &St, cx: &mut Limits, _depth: usize) -> Result<Box> {
    let z = size(st.style)?;
    Ok({
        if node["big"] != true {
            let ch = if node.get("name").is_some() {
                text(node, "name")?
            } else {
                text(node, "ch")?
            };
            boxed(
                html!(cx, "<span class=\"t-mop\">", escape(&ch)?, "</span>"),
                ASCENT * z,
                DESCENT * z,
                "op",
            )
        } else {
            let f = if st.style == "D" { 1.42 } else { 1.0 };
            let mid = ((ASCENT - DESCENT) / 2.0) * z * f;
            let v = AXIS * z - mid;
            boxed(
                html!(
                    cx,
                    "<span class=\"t-mbig\" style=\"font-size:",
                    num(f),
                    "em;vertical-align:",
                    em(v, z * f),
                    "\">",
                    escape(&text(node, "ch")?)?,
                    "</span>"
                ),
                ASCENT * z * f + v,
                DESCENT * z * f - v,
                "op",
            )
        }
    })
}

fn layout_frac(node: &Value, st: &St, cx: &mut Limits, depth: usize) -> Result<Box> {
    let z = size(st.style)?;
    let child = |n: &Value, s: &St, cx: &mut Limits| layout(n, s, cx, depth + 1);
    Ok({
        let inner = node["style"].as_str().unwrap_or(frac_style(st.style));
        let cs = size(inner)?;
        let a = child(
            &node["num"],
            &St {
                style: inner,
                ..st.clone()
            },
            cx,
        )?;
        let b = child(
            &node["den"],
            &St {
                style: inner,
                ..st.clone()
            },
            cx,
        )?;
        let bar = node["bar"] == true;
        let rule = if bar { RULE * z } else { 0.0 };
        let gap = (if st.style == "D" { 0.14 } else { 0.10 }) * z;
        let bar_above = b.h + gap + rule / 2.0;
        let v = AXIS * z - bar_above;
        let h = AXIS * z + rule / 2.0 + gap + a.h + a.d;
        let d = b.d + bar_above - AXIS * z;
        let ns = html!(
            cx,
            "font-size:",
            num(cs / z),
            "em;padding-bottom:",
            em(gap, cs),
            if bar {
                format!(";border-bottom-width:{}", em(rule, cs))
            } else {
                String::new()
            }
        );
        let ds = html!(
            cx,
            "font-size:",
            num(cs / z),
            "em;padding-top:",
            em(gap, cs)
        );
        let html = html!(
            cx,
            "<span class=\"t-mfrac",
            if bar { "" } else { " t-nobar" },
            "\" style=\"vertical-align:",
            em(v, z),
            "\"><span class=\"t-mnum\" style=\"",
            ns,
            "\">",
            shown(&a),
            "</span><span class=\"t-mden\" style=\"",
            ds,
            "\">",
            shown(&b),
            "</span></span>"
        );
        let inner = boxed(html, h, d, "inner");
        let left = node.get("left").map(units).transpose()?.unwrap_or_default();
        let right = node
            .get("right")
            .map(units)
            .transpose()?
            .unwrap_or_default();
        if left.is_empty() && right.is_empty() {
            inner
        } else {
            fence(inner, &left, &right, st, cx)?
        }
    })
}

fn layout_sqrt(node: &Value, st: &St, cx: &mut Limits, depth: usize) -> Result<Box> {
    let z = size(st.style)?;
    let child = |n: &Value, s: &St, cx: &mut Limits| layout(n, s, cx, depth + 1);
    Ok({
        let b = child(&node["body"], st, cx)?;
        let rule = RULE * z;
        let gap = 0.09 * z;
        let total = b.h + gap + rule + b.d;
        let surd=html!(cx,"<svg class=\"t-msurd\" viewBox=\"0 0 12 100\" preserveAspectRatio=\"none\" aria-hidden=\"true\" style=\"height:",em(total,z),";vertical-align:",em(-b.d,z),"\"><path d=\"M0.7 60 L3.4 55 L6.2 95 L10.5 3 L12 3\" vector-effect=\"non-scaling-stroke\"/></svg>");
        let ix = if is_node(&node["index"]) {
            let ix = child(
                &node["index"],
                &St {
                    style: "SS",
                    ..st.clone()
                },
                cx,
            )?;
            let lift = total * 0.55;
            html!(
                cx,
                "<span class=\"t-mroot\" style=\"vertical-align:",
                em(lift, 0.5 * z),
                ";font-size:",
                num(0.5),
                "em\">",
                ix.html,
                "</span>"
            )
        } else {
            vec![]
        };
        let covered = html!(
            cx,
            "<span class=\"t-mrad\" style=\"border-top-width:",
            em(rule, z),
            ";padding-top:",
            em(gap, z),
            "\">",
            shown(&b),
            "</span>"
        );
        boxed(html!(cx, ix, surd, covered), b.h + gap + rule, b.d, "ord")
    })
}

fn layout_script(node: &Value, st: &St, cx: &mut Limits, depth: usize) -> Result<Box> {
    let z = size(st.style)?;
    let child = |n: &Value, s: &St, cx: &mut Limits| layout(n, s, cx, depth + 1);
    Ok({
        let base = child(&node["base"], st, cx)?;
        let ss_style = script_style(st.style);
        let ss = size(ss_style)?;
        let sup = if is_node(&node["sup"]) {
            Some(child(
                &node["sup"],
                &St {
                    style: ss_style,
                    ..st.clone()
                },
                cx,
            )?)
        } else {
            None
        };
        let sub = if is_node(&node["sub"]) {
            Some(child(
                &node["sub"],
                &St {
                    style: ss_style,
                    ..st.clone()
                },
                cx,
            )?)
        } else {
            None
        };
        if sup.is_none() && sub.is_none() {
            return Ok(base);
        }
        if t(&node["base"], "k") == "op" && node["base"]["limits"] == true && st.style == "D" {
            return limits(base, sup, sub, st, cx);
        }
        let sup_shift = sup
            .as_ref()
            .map(|b| {
                (base.h - 0.30 * ss * z)
                    .max((if st.style == "D" { 0.42 } else { 0.36 }) * z)
                    .max(b.d + 0.08 * z)
            })
            .unwrap_or(0.0);
        let mut sub_shift = sub
            .as_ref()
            .map(|b| (base.d + 0.20 * ss * z).max(0.22 * z).max(b.h - 0.36 * z))
            .unwrap_or(0.0);
        match (sup, sub) {
            (Some(a), Some(b)) => {
                let clearance = 0.16 * z;
                let between = (sup_shift - a.d) - (b.h - sub_shift);
                if between < clearance {
                    sub_shift += clearance - between;
                }
                let pad = (sup_shift + sub_shift) - a.d - b.h;
                let html = html!(
                    cx,
                    "<span class=\"t-mss\" style=\"vertical-align:",
                    em(-sub_shift, ss),
                    ";font-size:",
                    num(ss / z),
                    "em\"><span class=\"t-msup\">",
                    shown(&a),
                    "</span><span class=\"t-msub\" style=\"padding-top:",
                    em(pad.max(0.0), ss),
                    "\">",
                    shown(&b),
                    "</span></span>"
                );
                boxed(
                    html!(cx, &base.html, html),
                    base.h.max(sup_shift + a.h),
                    base.d.max(sub_shift + b.d),
                    &base.cls,
                )
            }
            (Some(a), None) => boxed(
                html!(
                    cx,
                    &base.html,
                    "<span class=\"t-msup t-mside\" style=\"font-size:",
                    num(ss / z),
                    "em;vertical-align:",
                    em(sup_shift, ss),
                    "\">",
                    shown(&a),
                    "</span>"
                ),
                base.h.max(sup_shift + a.h),
                base.d,
                &base.cls,
            ),
            (None, Some(b)) => boxed(
                html!(
                    cx,
                    &base.html,
                    "<span class=\"t-msub t-mside\" style=\"font-size:",
                    num(ss / z),
                    "em;vertical-align:",
                    em(-sub_shift, ss),
                    "\">",
                    shown(&b),
                    "</span>"
                ),
                base.h,
                base.d.max(sub_shift + b.d),
                &base.cls,
            ),
            _ => unreachable!(),
        }
    })
}

fn layout_fence(node: &Value, st: &St, cx: &mut Limits, depth: usize) -> Result<Box> {
    let child = |n: &Value, s: &St, cx: &mut Limits| layout(n, s, cx, depth + 1);
    Ok({
        let b = child(&node["body"], st, cx)?;
        fence(b, &text(node, "left")?, &text(node, "right")?, st, cx)?
    })
}

fn layout_accent(node: &Value, st: &St, cx: &mut Limits, depth: usize) -> Result<Box> {
    let z = size(st.style)?;
    let child = |n: &Value, s: &St, cx: &mut Limits| layout(n, s, cx, depth + 1);
    Ok({
        let b = child(&node["body"], st, cx)?;
        let gap = 0.04 * z;
        let ink = 0.77 * z;
        let bottom = b.h + b.d + gap - ink;
        boxed(
            html!(
                cx,
                "<span class=\"t-macc\">",
                shown(&b),
                "<span class=\"t-maccm\" style=\"bottom:",
                em(bottom, z),
                "\">",
                escape(&text(node, "ch")?)?,
                "</span></span>"
            ),
            b.h + gap + 0.16 * z,
            b.d,
            &b.cls,
        )
    })
}

fn layout_bar(node: &Value, st: &St, cx: &mut Limits, depth: usize) -> Result<Box> {
    let z = size(st.style)?;
    let child = |n: &Value, s: &St, cx: &mut Limits| layout(n, s, cx, depth + 1);
    Ok({
        let b = child(&node["body"], st, cx)?;
        let rule = RULE * z;
        let gap = 0.09 * z;
        if node["under"] == true {
            boxed(
                html!(
                    cx,
                    "<span class=\"t-mbar t-under\" style=\"border-bottom-width:",
                    em(rule, z),
                    ";padding-bottom:",
                    em(gap, z),
                    "\">",
                    shown(&b),
                    "</span>"
                ),
                b.h,
                b.d + gap + rule,
                &b.cls,
            )
        } else {
            boxed(
                html!(
                    cx,
                    "<span class=\"t-mbar t-over\" style=\"border-top-width:",
                    em(rule, z),
                    ";padding-top:",
                    em(gap, z),
                    "\">",
                    shown(&b),
                    "</span>"
                ),
                b.h + gap + rule,
                b.d,
                &b.cls,
            )
        }
    })
}

fn layout_matrix(node: &Value, st: &St, cx: &mut Limits, depth: usize) -> Result<Box> {
    let z = size(st.style)?;
    let child = |n: &Value, s: &St, cx: &mut Limits| layout(n, s, cx, depth + 1);
    Ok({
        let cell_style = if st.style == "D" { "T" } else { st.style };
        let pad = 0.16 * z;
        let mut rows_html = vec![];
        let mut heights = vec![];
        let rows = node["rows"].as_array().ok_or("math matrix rows required")?;
        if rows.len() > 20_000 {
            return Err("math matrix budget exceeded");
        }
        for row in rows {
            let (mut h, mut d) = (ASCENT * size(cell_style)?, DESCENT * size(cell_style)?);
            let mut cells = vec![];
            let row = row.as_array().ok_or("matrix row required")?;
            if row.len() > 20_000 {
                return Err("math matrix budget exceeded");
            }
            for node in row {
                let b = child(
                    node,
                    &St {
                        style: cell_style,
                        ..st.clone()
                    },
                    cx,
                )?;
                h = h.max(b.h);
                d = d.max(b.d);
                let c = html!(cx, "<span class=\"t-mcell\">", shown(&b), "</span>");
                cx.append(&mut cells, &c)?;
            }
            heights.push((h, d));
            let row = html!(cx, "<span class=\"t-mrow2\">", cells, "</span>");
            cx.append(&mut rows_html, &row)?;
        }
        if heights.is_empty() {
            return Ok(boxed(vec![], ASCENT * z, DESCENT * z, "inner"));
        }
        let total = heights.iter().fold(0.0, |a, (h, d)| a + h + d + 2.0 * pad);
        let first_baseline = pad + heights[0].0;
        let v = AXIS * z - (first_baseline - total / 2.0);
        let html = html!(
            cx,
            "<span class=\"t-mmatrix",
            if node["align"] == "l" { " t-mleft" } else { "" },
            "\" style=\"vertical-align:",
            em(v, z),
            ";--t-mpad:",
            em(pad, z),
            "\">",
            rows_html,
            "</span>"
        );
        let inner = boxed(
            html,
            v + first_baseline,
            total - first_baseline - v,
            "inner",
        );
        let left = text(node, "left")?;
        let right = text(node, "right")?;
        if left.is_empty() && right.is_empty() {
            inner
        } else {
            fence(inner, &left, &right, st, cx)?
        }
    })
}

fn fence(body: Box, left: &[u16], right: &[u16], st: &St, cx: &mut Limits) -> Result<Box> {
    let z = size(st.style)?;
    let above = body.h - AXIS * z;
    let below = body.d + AXIS * z;
    let k = 1.0f64
        .max(above / ((ASCENT - AXIS) * z) * 1.02)
        .max(below / ((DESCENT + AXIS) * z) * 1.02);
    let scaled = js_round(k * 1000.0) / 1000.0;
    let mut delim = |ch: &[u16]| -> Result<Js> {
        if ch.is_empty() {
            return Ok(vec![]);
        }
        Ok(if scaled <= 1.001 {
            html!(cx, "<span class=\"t-mdelim\">", escape(ch)?, "</span>")
        } else {
            html!(
                cx,
                "<span class=\"t-mdelim\" style=\"transform:scaleY(",
                num(scaled),
                ")\">",
                escape(ch)?,
                "</span>"
            )
        })
    };
    let left = delim(left)?;
    let right = delim(right)?;
    let h = body.h.max(AXIS * z + scaled * (ASCENT - AXIS) * z);
    let d = body.d.max(scaled * (DESCENT + AXIS) * z - AXIS * z);
    Ok(boxed(html!(cx, left, body.html, right), h, d, "inner"))
}
fn limits(base: Box, sup: Option<Box>, sub: Option<Box>, st: &St, cx: &mut Limits) -> Result<Box> {
    let z = size(st.style)?;
    let ss = size(script_style(st.style))?;
    let gap = 0.16 * z;
    let mut rows = vec![];
    if let Some(a) = &sup {
        let html = html!(
            cx,
            "<span class=\"t-mover\" style=\"font-size:",
            num(ss / z),
            "em;padding-bottom:",
            em(gap, ss),
            "\">",
            shown(a),
            "</span>"
        );
        cx.append(&mut rows, &html)?;
    }
    let mid = html!(cx, "<span class=\"t-mlimb\">", &base.html, "</span>");
    cx.append(&mut rows, &mid)?;
    if let Some(b) = &sub {
        let html = html!(
            cx,
            "<span class=\"t-munder\" style=\"font-size:",
            num(ss / z),
            "em;padding-top:",
            em(gap, ss),
            "\">",
            shown(b),
            "</span>"
        );
        cx.append(&mut rows, &html)?;
    }
    let v = sub.as_ref().map(|b| -(base.d + gap + b.h)).unwrap_or(0.0);
    let h = base.h + sup.as_ref().map(|a| gap + a.h + a.d).unwrap_or(0.0);
    let d = base.d + sub.as_ref().map(|b| gap + b.h + b.d).unwrap_or(0.0);
    Ok(boxed(
        html!(
            cx,
            "<span class=\"t-mlim\" style=\"vertical-align:",
            em(v, z),
            "\">",
            rows,
            "</span>"
        ),
        h,
        d,
        "op",
    ))
}
pub(super) fn render(
    node: &Value,
    style: &str,
    variant: Option<&str>,
    alphabet: Option<&str>,
) -> Result<Box> {
    layout(
        node,
        &St {
            style,
            variant,
            alphabet,
        },
        &mut Limits { nodes: 0, work: 0 },
        0,
    )
}
