// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged bento/type randomized editing browser
//! rig. The original wrapper is pinned; every seed boots its own Chrome profile
//! with a spliced seed document, drives real keystrokes over CDP, and compares
//! the screen's picture with a forced render of the model after every step.
use crate::browser::{Browser, Page};
use regex::Regex;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, io, path::{Path, PathBuf}, thread, time::{Duration, Instant}};

const SOURCE: &str = "scripts/test-type-fuzz-browser.mjs";
const PIN: &str = "e0b169c97ce1efc7940633a1fdaa5f6f9b7478a0f3b9c8d4bec44fb6f3451768";
const SHELL: &str = "type/dist-single/Bento_Type.bento.html";
const BOOT: &str = "!!window.bento?.editor && !!window.bento?.doc";
const EMPTY_BLOCK: &str = "<script type=\"application/bento+json\" id=\"bento-doc\"></script>";
const CLOSE: &str = concat!("</scr", "ipt>");
const CTRL: u32 = 2;
const SHIFT: u32 = 8;
const HOLDS: &[&str] = &[
    "type", "enter", "backspace", "delete", "deljoin", "overtype", "xdelete",
    "xtype", "xedge", "selall", "bold", "paste1", "undo", "redo", "undoredo",
];
const BROKEN: &[(&str, &str)] = &[
    ("spaces", "whitespace: a space at the edge of a block, or two in a row, is collapsed on screen and lost on the next edit"),
    ("xbold", "A2 marks over ranges: bold over a selection that crosses blocks"),
    ("pastesp", "A3 paste: a one-line paste right before a space drops that space (inside a mark that ends in it, it also adds a paragraph)"),
    ("pasteN", "A3 paste: multi-paragraph plain-text paste"),
    ("table", "A6 caret after Insert: Insert ▸ Table, then type into its first cell"),
];
const WORDS: &[&str] = &["and", "the", "notice", "x", "clause", "fee", "a b", "term", "zq"];

/// Installed once per booted page: screen/model picture, selection helpers and
/// the model-shape oracle, ported from the original `install()`.
const INSTALL: &str = r##"(()=>{
  const paper = document.getElementById('paper')
  const norm = (s) => s.replace(/\u00a0/g, ' ')
  const atom = (n) => n.nodeType === 1 && n.getAttribute('contenteditable') === 'false'
  const textOf = (el) => {
    let s = '', runs = '', last = '', marks = ''
    const look = (t) => {
      let u = '', e = t.parentElement
      const cs = getComputedStyle(e)
      if (+cs.fontWeight >= 600) u += 'B'
      if (cs.fontStyle === 'italic') u += 'I'
      for (; e && e !== el.parentElement; e = e.parentElement) {
        const d = getComputedStyle(e).textDecorationLine
        if (d.includes('underline') && !u.includes('U')) u += 'U'
        if (d.includes('line-through') && !u.includes('S')) u += 'S'
      }
      return u
    }
    const walk = (n) => {
      if (n.nodeType === 3) {
        if (!n.nodeValue) return
        const u = look(n)
        if (u !== last) { runs += `${s.length}${u || '-'} `; last = u }
        s += n.nodeValue; return
      }
      if (atom(n)) { if (n.dataset.note) marks += ` ^${n.dataset.note}@${s.length}`; return }
      for (const c of n.childNodes) walk(c)
    }
    walk(el)
    return norm(s) + (runs.trim() && runs.trim() !== '0-' ? `  ⟨${runs.trim()}⟩` : '') + (marks ? `  [${marks.trim()}]` : '')
  }
  const picture = () => {
    const els = [...paper.querySelectorAll('[data-id]')]
    const seen = new Set(), dups = []
    for (const e of els) { if (seen.has(e.dataset.id)) dups.push(e.dataset.id); seen.add(e.dataset.id) }
    const blocks = els.map((e) => [e.dataset.id, e.dataset.atomic ? '<atomic>' : textOf(e)])
    let orphan = ''
    const walk = (n) => {
      if (n.nodeType === 1 && n.dataset?.id) return
      if (n.nodeType === 3) { if (n.nodeValue.trim()) orphan += norm(n.nodeValue) + '|'; return }
      if (atom(n)) return
      for (const c of n.childNodes) walk(c)
    }
    walk(paper)
    return { blocks, orphan, dups }
  }
  const textKinds = new Set(['para', 'h1', 'h2', 'h3', 'quote', 'ul', 'ol', 'cell', 'caption'])
  const blocks = () => window.bento.doc.body.filter((b) => textKinds.has(b.kind)).map((b) => [b.id, b.text.length, norm(b.text)])
  const point = (id, at) => {
    const el = paper.querySelector(`[data-id="${CSS.escape(id)}"]`)
    if (!el) return null
    let count = 0, last = null
    const walk = (n) => {
      if (n.nodeType === 3) {
        const len = n.nodeValue.length
        if (count + len >= at) return { node: n, offset: at - count }
        count += len; last = { node: n, offset: len }; return null
      }
      if (atom(n)) return null
      for (const c of n.childNodes) { const p = walk(c); if (p) return p }
      return null
    }
    for (const c of el.childNodes) { const p = walk(c); if (p) return p }
    return last ?? { node: el, offset: 0 }
  }
  const select = (a, b, edge) => {
    const p = point(a[0], a[1])
    const q = edge ? { node: paper.querySelector(`[data-id="${CSS.escape(b[0])}"]`), offset: 0 } : b ? point(b[0], b[1]) : p
    if (!p || !q) return false
    paper.focus()
    const range = document.createRange()
    range.setStart(p.node, p.offset)
    range.setEnd(q.node, q.offset)
    const s = getSelection()
    s.removeAllRanges(); s.addRange(range)
    return true
  }
  const body = () => window.bento.doc.body
  const text = (id) => { const b = body().find((x) => x.id === id); return b ? norm(b.text) : null }
  const cells = () => body().filter((b) => b.kind === 'cell').map((b) => [b.id, norm(b.text)])
  const boldOver = (a, b) => {
    const bs = body(), i = bs.findIndex((x) => x.id === a[0]), j = bs.findIndex((x) => x.id === b[0])
    let chars = 0, bold = 0
    for (let k = i; k <= j && k >= 0; k++) {
      const blk = bs[k]
      if (!textKinds.has(blk.kind)) continue
      const from = k === i ? a[1] : 0, to = k === j ? b[1] : blk.text.length
      for (let c = from; c < to; c++) {
        chars++
        if ((blk.marks ?? []).some((m) => m.t === 'b' && m.from <= c && c < m.to)) bold++
      }
    }
    return { chars, bold }
  }
  const shapes = () => body().filter((b) => textKinds.has(b.kind)).map((b) => ({
    id: b.id,
    chars: Array.from(b.text, (_, c) => (b.marks ?? []).filter((m) => m.from <= c && c < m.to).map((m) => m.t).sort().join('') || '-'),
    notes: (b.notes ?? []).map((n) => [n.id, n.at]).sort((x, y) => x[1] - y[1]),
  }))
  let last = JSON.stringify(body())
  const changed = () => { const now = JSON.stringify(body()); const c = now !== last; last = now; return c }
  window.__fz = { picture, blocks, shapes, select, text, cells, boldOver, changed, rerender: () => window.bento.editor.render() }
})()"##;

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}

fn normalized_hash(path: &Path) -> io::Result<String> {
    let source = fs::read_to_string(path)?;
    Ok(format!(
        "{:x}",
        Sha256::digest(source.replace("\r\n", "\n").as_bytes())
    ))
}

fn approve(root: &Path) -> io::Result<(PathBuf, String)> {
    if normalized_hash(&root.join(SOURCE))? != PIN {
        return Err(invalid(
            "type fuzz original source changed; review its complete body before updating the pin",
        ));
    }
    let shell = root.join(SHELL).canonicalize().map_err(|_| {
        invalid("type packaged shell is missing; build it with bentoo build --app type")
    })?;
    let url = reqwest::Url::from_file_path(&shell)
        .map_err(|_| invalid("invalid type shell path"))?
        .to_string();
    Ok((shell, url))
}

fn check(results: &mut Vec<(bool, String)>, condition: bool, message: impl Into<String>) {
    let message = message.into();
    println!("  {}    {}", if condition { "ok" } else { "FAIL" }, message);
    results.push((condition, message));
}

fn sleep(millis: u64) {
    thread::sleep(Duration::from_millis(millis));
}

fn rng(seed: u32) -> impl FnMut() -> f64 {
    let mut a = seed;
    move || {
        a = a.wrapping_add(0x6D2B79F5);
        let mut t = a;
        t = (t ^ (t >> 15)).wrapping_mul(t | 1);
        t ^= t.wrapping_add((t ^ (t >> 7)).wrapping_mul(t | 61));
        f64::from(t ^ (t >> 14)) / 4294967296.0
    }
}

#[derive(Clone)]
struct Op {
    op: String,
    r: [f64; 4],
}

fn gen_ops(seed: u32, steps: usize, classes: &[&str]) -> Vec<Op> {
    let mut r = rng(seed);
    (0..steps)
        .map(|_| {
            let op = classes[(r() * classes.len() as f64) as usize];
            Op {
                op: op.to_string(),
                r: std::array::from_fn(|_| (r() * 1e4).round() / 1e4),
            }
        })
        .collect()
}

fn pick(x: f64, n: usize) -> usize {
    ((x * n as f64).floor() as usize).min(n.saturating_sub(1))
}

fn seed_doc() -> Value {
    json!({
        "title": "Fuzz",
        "body": [
            {"id":"h","kind":"h1","text":"Terms of the agreement"},
            {"id":"p1","kind":"para","text":"The supplier will deliver the work by the end of the month.",
             "marks":[{"t":"i","from":4,"to":12},{"t":"u","from":39,"to":52}],"notes":[{"id":"n1","at":25}]},
            {"id":"p2","kind":"para","text":"Payment is due within thirty days.","marks":[{"t":"b","from":0,"to":7}],
             "notes":[{"id":"n2","at":14}]},
            {"id":"l1","kind":"ul","text":"First point"},
            {"id":"l2","kind":"ul","text":"Second point, longer"},
            {"id":"h2","kind":"h2","text":"Notices"},
            {"id":"q","kind":"quote","text":"Notices are given in writing."},
            {"id":"p3","kind":"para","text":"Signed on behalf of both parties."}
        ],
        "footnotes": {"n1":"Delivery is to the address on file.","n2":"Thirty calendar days."}
    })
}

struct Session {
    _browser: Browser,
    page: Page,
}

impl Session {
    fn exceptions(&mut self) -> Vec<String> {
        self.page
            .take_events()
            .into_iter()
            .filter(|event| event["method"] == "Runtime.exceptionThrown")
            .map(|event| {
                event["params"]["exceptionDetails"]["exception"]["description"]
                    .as_str()
                    .or_else(|| event["params"]["exceptionDetails"]["text"].as_str())
                    .unwrap_or("page error")
                    .split('\n')
                    .next()
                    .unwrap_or("page error")
                    .to_string()
            })
            .collect()
    }
}

fn new_page(shell_url: &str) -> io::Result<Session> {
    let browser = Browser::launch()?;
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command("Page.bringToFront", json!({}))?;
    let _ = page.command(
        "Browser.grantPermissions",
        json!({"permissions":["clipboardReadWrite","clipboardSanitizedWrite"]}),
    );
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1440,"height":900,"deviceScaleFactor":1,"mobile":false,"screenWidth":1440,"screenHeight":900}),
    )?;
    page.set_accept_beforeunload(true);
    page.set_mock_routes(vec![])?;
    let nav = page.command("Page.navigate", json!({"url":shell_url}))?;
    if !nav["errorText"].is_null() {
        return Err(invalid(format!("navigation failed: {}", nav["errorText"])));
    }
    page.wait(BOOT)?;
    Ok(Session { _browser: browser, page })
}

struct TempFiles(Vec<PathBuf>);

impl Drop for TempFiles {
    fn drop(&mut self) {
        for path in &self.0 {
            let _ = fs::remove_file(path);
        }
    }
}

fn seed_file(
    shell_path: &Path,
    shell_url: &str,
    doc: Value,
    name: &str,
    files: &mut TempFiles,
) -> io::Result<String> {
    let mut s = new_page(shell_url)?;
    let mut merged = s
        .page
        .evaluate("(()=>{const d=JSON.parse(JSON.stringify(window.bento.doc));delete d.collab;return JSON.stringify(d)})()")?
        .as_str()
        .unwrap_or("{}")
        .to_string();
    let override_json = doc.to_string();
    let patch = format!(
        "(()=>{{const d=JSON.parse({});const o=JSON.parse({});Object.assign(d,o);return JSON.stringify(d)}})()",
        json!(merged),
        json!(override_json)
    );
    merged = s.page.evaluate(&patch)?.as_str().unwrap_or("{}").to_string();
    drop(s);
    let html = fs::read_to_string(shell_path)?;
    if !html.contains(EMPTY_BLOCK) {
        return Err(invalid("the type shell has no empty #bento-doc block to seed"));
    }
    let json = merged.replace('<', "\\u003c");
    let replacement = format!(
        "<script type=\"application/bento+json\" id=\"bento-doc\">{json}{CLOSE}"
    );
    let path = std::env::temp_dir().join(format!(
        "bentoo-native-type-fuzz-{}-{name}.bento.html",
        std::process::id()
    ));
    fs::write(&path, html.replacen(EMPTY_BLOCK, replacement.as_str(), 1))?;
    files.0.push(path.clone());
    Ok(reqwest::Url::from_file_path(&path)
        .map_err(|_| invalid("invalid seeded file path"))?
        .to_string())
}

fn boot(url: &str, check_seed_looks: bool) -> io::Result<Session> {
    let mut s = new_page(url)?;
    let title = s
        .page
        .evaluate("window.bento.doc.title")?
        .as_str()
        .unwrap_or("")
        .to_string();
    if title != "Fuzz" {
        return Err(invalid(format!(
            "the seed document did not load (title {title:?})"
        )));
    }
    s.page.evaluate(INSTALL)?;
    if !check_seed_looks {
        return Ok(s);
    }
    let looks = s
        .page
        .evaluate("window.__fz.picture().blocks.filter(([id])=>id==='p1'||id==='p2').map((b)=>b[1])")?
        .as_array()
        .cloned()
        .unwrap_or_default();
    let re_i_u = Regex::new(r"⟨.*I.*U.*⟩").map_err(invalid)?;
    let re_0b = Regex::new(r"⟨0B ").map_err(invalid)?;
    let first = looks.first().and_then(Value::as_str).unwrap_or("");
    let second = looks.get(1).and_then(Value::as_str).unwrap_or("");
    if !re_i_u.is_match(first) || !re_0b.is_match(second) {
        return Err(invalid(format!(
            "the seed document's formatting did not render: {looks:?}"
        )));
    }
    Ok(s)
}

fn raw_key(page: &mut Page, key: &str, code: &str, vk: u32, modifiers: u32) -> io::Result<()> {
    for kind in ["rawKeyDown", "keyUp"] {
        page.command(
            "Input.dispatchKeyEvent",
            json!({
                "type":kind,"key":key,"code":code,
                "windowsVirtualKeyCode":vk,"nativeVirtualKeyCode":vk,
                "modifiers":if kind == "rawKeyDown" { modifiers } else { 0 }
            }),
        )?;
    }
    Ok(())
}

fn char_key(page: &mut Page, key: &str, code: &str, vk: u32, modifiers: u32, text: &str) -> io::Result<()> {
    for kind in ["keyDown", "keyUp"] {
        let mut params = json!({
            "type":kind,"key":key,"code":code,
            "windowsVirtualKeyCode":vk,"nativeVirtualKeyCode":vk,
            "modifiers":if kind == "keyDown" { modifiers } else { 0 }
        });
        if kind == "keyDown" {
            params["text"] = json!(text);
            params["unmodifiedText"] = json!(text);
        }
        page.command("Input.dispatchKeyEvent", params)?;
    }
    Ok(())
}

fn enter(page: &mut Page) -> io::Result<()> {
    char_key(page, "Enter", "Enter", 13, 0, "\r")
}

fn type_word(page: &mut Page, word: &str) -> io::Result<()> {
    for ch in word.chars() {
        page.command("Input.insertText", json!({"text":ch.to_string()}))?;
    }
    Ok(())
}

fn paste(page: &mut Page, text: &str) -> io::Result<()> {
    let result = page.evaluate(&format!(
        "navigator.clipboard.writeText({}).then(()=>true,(e)=>String(e))",
        json!(text)
    ))?;
    if result != true {
        return Err(invalid(format!("clipboard write failed: {result}")));
    }
    raw_key(page, "v", "KeyV", 86, CTRL)
}

fn frame(page: &mut Page) -> io::Result<()> {
    page.evaluate("new Promise((r)=>requestAnimationFrame(()=>r()))")?;
    Ok(())
}

fn select(page: &mut Page, a: (String, usize), b: Option<(String, usize)>, edge: bool) -> io::Result<()> {
    let js = format!(
        "window.__fz.select({}, {}, {})",
        json!([a.0, a.1]),
        match b {
            Some((id, at)) => json!([id, at]).to_string(),
            None => "null".to_string(),
        },
        edge
    );
    page.evaluate(&js)?;
    Ok(())
}

fn blocks(page: &mut Page) -> io::Result<Vec<(String, usize, String)>> {
    let v = page.evaluate("window.__fz.blocks()")?;
    Ok(v.as_array()
        .map(|a| {
            a.iter()
                .filter_map(|b| {
                    Some((
                        b[0].as_str()?.to_string(),
                        b[1].as_u64().unwrap_or(0) as usize,
                        b[2].as_str()?.to_string(),
                    ))
                })
                .collect()
        })
        .unwrap_or_default())
}

fn shapes(page: &mut Page) -> io::Result<Vec<Value>> {
    Ok(page.evaluate("window.__fz.shapes()")?.as_array().cloned().unwrap_or_default())
}

fn texts_of(blocks: &[(String, usize, String)]) -> Vec<String> {
    blocks.iter().map(|b| b.2.clone()).collect()
}

fn edit(texts: &[String], k: usize, n: usize, repl: &[String]) -> Vec<String> {
    let mut w = texts.to_vec();
    w.splice(k..(k + n).min(texts.len()), repl.iter().cloned());
    w
}

fn bad_spaces(t: &str) -> bool {
    t.starts_with(' ') || t.ends_with(' ') || t.contains("  ")
}

fn space_left(t: &str, k: usize) -> bool {
    let s: String = t.chars().enumerate().filter(|(i, _)| *i != k).map(|(_, c)| c).collect();
    bad_spaces(&s)
}

fn chars_of(t: &str, from: usize, to: usize) -> String {
    t.chars().skip(from).take(to.saturating_sub(from)).collect()
}

fn doc_is(page: &mut Page, want: &[String]) -> io::Result<Option<String>> {
    let got = texts_of(&blocks(page)?);
    if got.len() == want.len() && got.iter().zip(want).all(|(a, b)| a == b) {
        return Ok(None);
    }
    let mut k = 0;
    while k < want.len() && k < got.len() && got[k] == want[k] {
        k += 1;
    }
    Ok(Some(format!(
        "the document should have {} blocks, block {} {}; it has {}, block {} {}",
        want.len(),
        k,
        json!(want.get(k)),
        got.len(),
        k,
        json!(got.get(k))
    )))
}

fn carried(
    page: &mut Page,
    before_shapes: &[Value],
    i: usize,
    a: usize,
    j: usize,
    b: usize,
    mid: usize,
) -> io::Result<Option<String>> {
    let ac = before_shapes[i]["chars"].as_array().cloned().unwrap_or_default();
    let bc = before_shapes[j]["chars"].as_array().cloned().unwrap_or_default();
    let an = before_shapes[i]["notes"].as_array().cloned().unwrap_or_default();
    let bn = before_shapes[j]["notes"].as_array().cloned().unwrap_or_default();
    let mut chars: Vec<Value> = ac.iter().take(a).cloned().collect();
    for _ in 0..mid {
        chars.push(json!("*"));
    }
    chars.extend(bc.iter().skip(b).cloned());
    let mut notes: Vec<Value> = an
        .iter()
        .filter(|n| n[1].as_u64().unwrap_or(0) as usize <= a)
        .cloned()
        .collect();
    for n in bn.iter().filter(|n| n[1].as_u64().unwrap_or(0) as usize >= b) {
        let at = n[1].as_u64().unwrap_or(0) as usize - b + a + mid;
        notes.push(json!([n[0], at]));
    }
    let mut one = before_shapes[i].clone();
    one["chars"] = json!(chars);
    one["notes"] = json!(notes);
    let mut want = before_shapes.to_vec();
    want.splice(i..=(j.min(want.len().saturating_sub(1))), [one]);
    let got = shapes(page)?;
    for k in 0..got.len().max(want.len()) {
        let (g, w) = (got.get(k), want.get(k));
        let (Some(g), Some(w)) = (g, w) else {
            return Ok(Some(format!(
                "block {k}: shape {}, expected {}",
                json!(g),
                json!(w)
            )));
        };
        if g["id"] != w["id"] {
            return Ok(Some(format!("block {k}: id {}, expected {}", g["id"], w["id"])));
        }
        let gc = g["chars"].as_array().cloned().unwrap_or_default();
        let wc = w["chars"].as_array().cloned().unwrap_or_default();
        let chars_ok = gc.len() == wc.len()
            && wc
                .iter()
                .zip(gc.iter())
                .all(|(expect, actual)| expect == "*" || expect == actual);
        if !chars_ok {
            return Ok(Some(format!(
                "block {k}: formatting {}, expected {}",
                gc.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(" "),
                wc.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(" ")
            )));
        }
        if g["notes"] != w["notes"] {
            return Ok(Some(format!(
                "block {k}: footnotes {}, expected {}",
                g["notes"], w["notes"]
            )));
        }
    }
    Ok(None)
}

fn bold_over(page: &mut Page, a: (String, usize), b: (String, usize)) -> io::Result<(usize, usize)> {
    let v = page.evaluate(&format!(
        "window.__fz.boldOver({}, {})",
        json!([a.0, a.1]),
        json!([b.0, b.1])
    ))?;
    Ok((
        v["chars"].as_u64().unwrap_or(0) as usize,
        v["bold"].as_u64().unwrap_or(0) as usize,
    ))
}

fn compare(page: &mut Page) -> io::Result<Vec<String>> {
    let screen = page.evaluate("window.__fz.picture()")?;
    page.evaluate("window.__fz.rerender()")?;
    let model = page.evaluate("window.__fz.picture()")?;
    let mut diffs = Vec::new();
    if let Some(dups) = screen["dups"].as_array() {
        if !dups.is_empty() {
            diffs.push(format!(
                "duplicate block ids on screen: {}",
                dups.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(", ")
            ));
        }
    }
    if let Some(orphan) = screen["orphan"].as_str() {
        if !orphan.is_empty() {
            diffs.push(format!("text outside any block on screen: {orphan:?}"));
        }
    }
    let sb = screen["blocks"].as_array().cloned().unwrap_or_default();
    let mb = model["blocks"].as_array().cloned().unwrap_or_default();
    for i in 0..sb.len().max(mb.len()) {
        let (s, m) = (sb.get(i), mb.get(i));
        if !s.is_some_and(|s| m.is_some_and(|m| s == m)) {
            diffs.push(format!(
                "block {i}: screen {} ≠ model {}",
                json!(s),
                json!(m)
            ));
            if diffs.len() > 4 {
                break;
            }
        }
    }
    Ok(diffs)
}

fn apply(page: &mut Page, op: &Op) -> io::Result<(String, Option<String>)> {
    let blocks = blocks(page)?;
    if blocks.is_empty() {
        return Ok((format!("{}: no text block", op.op), None));
    }
    let r = op.r;
    let (id, len, txt) = blocks[pick(r[0], blocks.len())].clone();
    let at = (r[1] * len as f64).round() as usize;
    let word = WORDS[pick(r[2], WORDS.len())];
    let texts = texts_of(&blocks);
    let idx = blocks.iter().position(|b| b.0 == id).unwrap_or(0);
    let shapes = shapes(page)?;
    let caret = |p: &mut Page, where_: (String, usize)| select(p, where_, None, false);
    let range = |p: &mut Page, a: (String, usize), b: (String, usize)| select(p, a, Some(b), false);
    let doc_and = |p: &mut Page, want: Vec<String>, extra: Option<(usize, usize, usize, usize, usize)>| -> io::Result<Option<String>> {
        let first = doc_is(p, &want)?;
        if first.is_some() || extra.is_none() {
            return Ok(first);
        }
        let (i, a, j, b, mid) = extra.unwrap();
        carried(p, &shapes, i, a, j, b, mid)
    };

    match op.op.as_str() {
        "type" => {
            caret(page, (id.clone(), at))?;
            type_word(page, word)?;
            let want = edit(&texts, idx, 1, &[format!("{}{word}{}", chars_of(&txt, 0, at), chars_of(&txt, at, len))]);
            Ok((format!("type {word:?} at {id}:{at}"), doc_is(page, &want)?))
        }
        "enter" => {
            let prev_space = at > 0 && txt.chars().nth(at - 1) == Some(' ');
            let next_space = txt.chars().nth(at) == Some(' ');
            if prev_space || next_space {
                return Ok((format!("enter: would leave an edge space at {id}:{at}: no-op"), None));
            }
            let kind = page.evaluate(&format!("window.bento.store.block({})?.kind??''", json!(id)))?
                .as_str().unwrap_or("").to_string();
            let list_exit = len == 0 && (kind == "ul" || kind == "ol");
            caret(page, (id.clone(), at))?;
            enter(page)?;
            let want = if list_exit {
                texts.clone()
            } else {
                edit(&texts, idx, 1, &[chars_of(&txt, 0, at), chars_of(&txt, at, len)])
            };
            Ok((format!("Enter at {id}:{at}"), doc_is(page, &want)?))
        }
        "backspace" => {
            let k = if r[3] < 0.3 { 0 } else { at };
            if k > 0 && space_left(&txt, k - 1) {
                return Ok((format!("backspace: would leave an edge or double space at {id}:{k}: no-op"), None));
            }
            let want = if k > 0 {
                edit(&texts, idx, 1, &[format!("{}{}", chars_of(&txt, 0, k - 1), chars_of(&txt, k, len))])
            } else if idx > 0 {
                edit(&texts, idx - 1, 2, &[format!("{}{}", texts[idx - 1], txt)])
            } else {
                texts.clone()
            };
            caret(page, (id.clone(), k))?;
            raw_key(page, "Backspace", "Backspace", 8, 0)?;
            let extra = (k == 0 && idx > 0).then(|| (idx - 1, blocks[idx - 1].1, idx, 0, 0));
            Ok((format!("Backspace at {id}:{k}"), doc_and(page, want, extra)?))
        }
        "delete" => {
            if len == 0 {
                return Ok(("delete: empty block: no-op".into(), None));
            }
            let k = at.min(len - 1);
            let notes = shapes[idx]["notes"].as_array().cloned().unwrap_or_default();
            if notes.iter().any(|n| n[1].as_u64().unwrap_or(0) as usize == k) {
                caret(page, (id.clone(), k))?;
                raw_key(page, "Delete", "Delete", 46, 0)?;
                return Ok((format!("Delete at {id}:{k}, before a footnote marker"), doc_is(page, &texts)?));
            }
            if space_left(&txt, k) {
                return Ok((format!("delete: would leave an edge or double space at {id}:{k}: no-op"), None));
            }
            caret(page, (id.clone(), k))?;
            raw_key(page, "Delete", "Delete", 46, 0)?;
            let want = edit(&texts, idx, 1, &[format!("{}{}", chars_of(&txt, 0, k), chars_of(&txt, k + 1, len))]);
            Ok((format!("Delete at {id}:{k}"), doc_is(page, &want)?))
        }
        "spaces" => {
            let k = txt.chars().skip(at).position(|c| c == ' ')
                .map(|x| at + x + 1)
                .unwrap_or_else(|| txt.char_indices().rev().find(|(_, c)| *c == ' ').map(|(x, _)| x + 1).unwrap_or(0));
            if k == 0 {
                return Ok(("spaces: no space in the block: no-op".into(), None));
            }
            let head = chars_of(&txt, 0, k);
            caret(page, (id.clone(), k))?;
            enter(page)?;
            caret(page, (id.clone(), k))?;
            type_word(page, word)?;
            let got = page.evaluate(&format!("window.__fz.text({})", json!(id)))?
                .as_str().unwrap_or("").to_string();
            let err = if got == format!("{head}{word}") {
                None
            } else {
                Some(format!("{id} should read {:?}: {got:?}", format!("{head}{word}")))
            };
            Ok((format!("Enter after the space at {id}:{k}, type {word:?} at the end"), err))
        }
        "deljoin" => {
            caret(page, (id.clone(), len))?;
            raw_key(page, "Delete", "Delete", 46, 0)?;
            let extra = (idx + 1 < texts.len()).then(|| (idx, len, idx + 1, 0, 0));
            let want = if idx + 1 < texts.len() {
                edit(&texts, idx, 2, &[format!("{}{}", txt, texts[idx + 1])])
            } else {
                texts.clone()
            };
            Ok((format!("Delete at the end of {id} ({len})"), doc_and(page, want, extra)?))
        }
        "overtype" | "bold" => {
            let a = (r[1] * len as f64).round() as usize;
            let b = (r[3] * len as f64).round() as usize;
            let (from, to) = if a <= b { (a, b) } else { (b, a) };
            if from == to {
                return Ok((format!("{}: empty range: no-op", op.op), None));
            }
            let before = if op.op == "bold" {
                Some(bold_over(page, (id.clone(), from), (id.clone(), to))?)
            } else {
                None
            };
            range(page, (id.clone(), from), (id.clone(), to))?;
            if op.op == "bold" {
                raw_key(page, "b", "KeyB", 66, CTRL)?;
                let (chars, bold) = bold_over(page, (id.clone(), from), (id.clone(), to))?;
                let (bchars, bbold) = before.unwrap();
                let want = if bbold == bchars { 0 } else { chars };
                let err = if bold == want { None } else {
                    Some(format!("{bold} of {chars} selected characters bold, expected {want}"))
                };
                return Ok((format!("bold {id}:{from}-{to}"), err));
            }
            type_word(page, word)?;
            let want = edit(&texts, idx, 1, &[format!("{}{word}{}", chars_of(&txt, 0, from), chars_of(&txt, to, len))]);
            Ok((format!("overtype {id}:{from}-{to} with {word:?}"), doc_is(page, &want)?))
        }
        "xedge" => {
            let k = pick(r[0], blocks.len());
            if k + 1 >= blocks.len() {
                return Ok(("xedge: last block: no-op".into(), None));
            }
            let a = (r[1] * blocks[k].1 as f64).round() as usize;
            let want = edit(&texts, k, 2, &[format!("{}{}", chars_of(&texts[k], 0, a), texts[k + 1])]);
            if bad_spaces(&want[k]) {
                return Ok(("xedge: would leave an edge or double space: no-op".into(), None));
            }
            select(page, (blocks[k].0.clone(), a), Some((blocks[k + 1].0.clone(), 0)), true)?;
            raw_key(page, "Backspace", "Backspace", 8, 0)?;
            let err = doc_is(page, &want)?;
            let err = if err.is_some() { err } else { carried(page, &shapes, k, a, k + 1, 0, 0)? };
            Ok((format!("Backspace over {}:{a}…<{}>:0", blocks[k].0, blocks[k + 1].0), err))
        }
        "xdelete" | "xtype" | "xbold" => {
            if blocks.len() < 2 {
                return Ok((format!("{}: one block: no-op", op.op), None));
            }
            let mut i = pick(r[0], blocks.len());
            let mut j = pick(r[3], blocks.len());
            if i == j {
                j = if i + 1 < blocks.len() { i + 1 } else { i - 1 };
            }
            if i > j {
                std::mem::swap(&mut i, &mut j);
            }
            let a = (blocks[i].0.clone(), (r[1] * blocks[i].1 as f64).round() as usize);
            let b = (blocks[j].0.clone(), (r[2] * blocks[j].1 as f64).round() as usize);
            let joined = |mid: &str| -> Vec<String> {
                edit(&texts, i, j - i + 1, &[format!(
                    "{}{mid}{}",
                    chars_of(&texts[i], 0, a.1),
                    chars_of(&texts[j], b.1, blocks[j].1)
                )])
            };
            if op.op != "xbold" && bad_spaces(&joined(if op.op == "xtype" { word } else { "" })[i]) {
                return Ok((format!("{}: would leave an edge or double space at {}:{}…{}:{}: no-op", op.op, a.0, a.1, b.0, b.1), None));
            }
            let before = if op.op == "xbold" { Some(bold_over(page, a.clone(), b.clone())?) } else { None };
            range(page, a.clone(), b.clone())?;
            let span = format!("{}:{}…{}:{}", a.0, a.1, b.0, b.1);
            if op.op == "xdelete" {
                raw_key(page, "Backspace", "Backspace", 8, 0)?;
                let err = doc_is(page, &joined(""))?;
                let err = if err.is_some() { err } else { carried(page, &shapes, i, a.1, j, b.1, 0)? };
                return Ok((format!("Backspace over {span}"), err));
            }
            if op.op == "xtype" {
                type_word(page, word)?;
                let err = doc_is(page, &joined(word))?;
                let err = if err.is_some() { err } else { carried(page, &shapes, i, a.1, j, b.1, word.len())? };
                return Ok((format!("type {word:?} over {span}"), err));
            }
            raw_key(page, "b", "KeyB", 66, CTRL)?;
            let (chars, bold) = bold_over(page, a, b)?;
            let (bchars, bbold) = before.unwrap();
            let want = if bbold == bchars { 0 } else { chars };
            let err = if bold == want { None } else {
                Some(format!("{bold} of {chars} selected characters bold, expected {want}"))
            };
            Ok((format!("bold over {span}"), err))
        }
        "selall" => {
            caret(page, (id.clone(), at))?;
            raw_key(page, "a", "KeyA", 65, CTRL)?;
            type_word(page, word)?;
            let err = doc_is(page, &[word.to_string()])?;
            let err = if err.is_some() {
                err
            } else {
                carried(page, &shapes, 0, 0, blocks.len() - 1, blocks[blocks.len() - 1].1, word.len())?
            };
            Ok((format!("Select All, type {word:?}"), err))
        }
        "paste1" | "pastesp" | "pasteN" => {
            let text = if op.op == "pasteN" {
                format!("one {word}\ntwo\nthree")
            } else {
                format!("pasted {word}")
            };
            let mut k = at;
            if op.op == "paste1" && txt.chars().nth(at) == Some(' ') {
                return Ok((format!("paste1: right before a space at {id}:{at} (that is 'pastesp'): no-op"), None));
            }
            if op.op == "pastesp" {
                let found = txt.chars().skip(at).position(|c| c == ' ')
                    .map(|x| at + x)
                    .or_else(|| txt.chars().position(|c| c == ' '));
                let Some(found) = found else {
                    return Ok(("pastesp: no space in the block: no-op".into(), None));
                };
                k = found;
            }
            caret(page, (id.clone(), k))?;
            paste(page, &text)?;
            let intent = if op.op == "pasteN" {
                None
            } else {
                doc_is(page, &edit(&texts, idx, 1, &[format!("{}{text}{}", chars_of(&txt, 0, k), chars_of(&txt, k, len))]))?
            };
            Ok((format!("paste {text:?} at {id}:{k}"), intent))
        }
        "undo" => {
            caret(page, (id, at))?;
            raw_key(page, "z", "KeyZ", 90, CTRL)?;
            Ok(("undo".into(), None))
        }
        "redo" => {
            caret(page, (id, at))?;
            raw_key(page, "z", "KeyZ", 90, CTRL | SHIFT)?;
            Ok(("redo".into(), None))
        }
        "undoredo" => {
            if page.evaluate("window.bento.store.canUndo")? != true {
                return Ok(("undoredo: nothing to undo: no-op".into(), None));
            }
            let before = page.evaluate("JSON.stringify(window.bento.doc.body)")?;
            caret(page, (id, at))?;
            raw_key(page, "z", "KeyZ", 90, CTRL)?;
            raw_key(page, "z", "KeyZ", 90, CTRL | SHIFT)?;
            let after = page.evaluate("JSON.stringify(window.bento.doc.body)")?;
            Ok(("undo, redo".into(), if after == before { None } else {
                Some("undo then redo changed the document".to_string())
            }))
        }
        "table" => {
            let cells_before: Vec<String> = page.evaluate("window.__fz.cells()")?
                .as_array()
                .map(|a| a.iter().filter_map(|c| c.get(0).and_then(Value::as_str)).map(str::to_string).collect())
                .unwrap_or_default();
            caret(page, (id.clone(), at))?;
            click_selector(page, "#insertMenuBtn")?;
            click_text(page, "#gInsert .t-menu button", "Table")?;
            type_word(page, word)?;
            let fresh = page.evaluate("window.__fz.cells()")?
                .as_array().cloned().unwrap_or_default().into_iter()
                .find(|c| !cells_before.contains(&c.get(0).and_then(Value::as_str).unwrap_or("").to_string()));
            let got = fresh.as_ref().and_then(|c| c.get(1).and_then(Value::as_str)).unwrap_or("no new cell");
            let err = if got == word { None } else {
                Some(format!("the new table's first cell should hold {word:?}: {got:?}"))
            };
            Ok((format!("Insert ▸ Table at {id}:{at}, type {word:?}"), err))
        }
        other => Err(invalid(format!("unknown op {other}"))),
    }
}

fn click_selector(page: &mut Page, selector: &str) -> io::Result<bool> {
    let value = page.evaluate(&format!(
        "(()=>{{const e=document.querySelector({});if(!e)return null;const r=e.getBoundingClientRect();return [r.x+r.width/2,r.y+r.height/2]}})()",
        json!(selector)
    ))?;
    let Some(pt) = value.as_array() else {
        return Ok(false);
    };
    let (x, y) = (pt[0].as_f64().unwrap_or(0.0), pt[1].as_f64().unwrap_or(0.0));
    for kind in ["mouseMoved", "mousePressed", "mouseReleased"] {
        page.command(
            "Input.dispatchMouseEvent",
            json!({
                "type":kind,"x":x,"y":y,"modifiers":0,
                "button":if kind == "mousePressed" || kind == "mouseReleased" { "left" } else { "none" },
                "buttons":if kind == "mousePressed" { 1 } else { 0 },
                "clickCount":1,"pointerType":"mouse"
            }),
        )?;
    }
    Ok(true)
}

fn click_text(page: &mut Page, selector: &str, needle: &str) -> io::Result<bool> {
    let value = page.evaluate(&format!(
        "(()=>{{const e=[...document.querySelectorAll({})].find((x)=>x.textContent.includes({}));if(!e)return null;const r=e.getBoundingClientRect();return [r.x+r.width/2,r.y+r.height/2]}})()",
        json!(selector),
        json!(needle)
    ))?;
    let Some(pt) = value.as_array() else {
        return Ok(false);
    };
    let (x, y) = (pt[0].as_f64().unwrap_or(0.0), pt[1].as_f64().unwrap_or(0.0));
    for kind in ["mouseMoved", "mousePressed", "mouseReleased"] {
        page.command(
            "Input.dispatchMouseEvent",
            json!({
                "type":kind,"x":x,"y":y,"modifiers":0,
                "button":if kind == "mousePressed" || kind == "mouseReleased" { "left" } else { "none" },
                "buttons":if kind == "mousePressed" { 1 } else { 0 },
                "clickCount":1,"pointerType":"mouse"
            }),
        )?;
    }
    Ok(true)
}

#[derive(Clone)]
struct Failure {
    step: i32,
    what: String,
    diffs: Vec<String>,
}

struct Tally {
    steps: usize,
    edits: usize,
    boots: usize,
    banners: usize,
    sockets: Vec<String>,
}

impl Tally {
    fn new() -> Self {
        Self { steps: 0, edits: 0, boots: 0, banners: 0, sockets: Vec::new() }
    }
}

fn collect_sockets(page: &mut Page, tally: &mut Tally) {
    if let Some(arr) = page.evaluate("window.__nativeBlockedWebSockets??[]").ok().and_then(|v| v.as_array().cloned()) {
        for s in arr.iter().filter_map(Value::as_str) {
            if !tally.sockets.iter().any(|x| x == s) {
                tally.sockets.push(s.to_string());
            }
        }
    }
}

fn banner(page: &mut Page) -> bool {
    page.evaluate("!!document.querySelector('.t-recover:not(.t-recover-off)')")
        .ok()
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
}

fn fuzz_run(ops: &[Op], seeded: &str, tally: &mut Tally) -> io::Result<Option<Failure>> {
    let mut s = boot(seeded, true)?;
    tally.boots += 1;
    let first = compare(&mut s.page)?;
    let fail = if !first.is_empty() {
        Some(Failure { step: -1, what: "seed document".into(), diffs: first })
    } else {
        let mut found = None;
        for (i, op) in ops.iter().enumerate() {
            let (what, intent) = apply(&mut s.page, op)?;
            frame(&mut s.page)?;
            let errors = s.exceptions();
            let diffs = compare(&mut s.page)?;
            if !errors.is_empty() {
                found = Some(Failure { step: i as i32, what, diffs: vec![format!("page error: {}", errors.join(" | "))] });
                break;
            }
            if !diffs.is_empty() {
                found = Some(Failure { step: i as i32, what, diffs });
                break;
            }
            if let Some(wrong) = intent {
                found = Some(Failure { step: i as i32, what, diffs: vec![format!("intent: {wrong}")] });
                break;
            }
            tally.steps += 1;
            if s.page.evaluate("window.__fz.changed()")? == true {
                tally.edits += 1;
            }
        }
        found
    };
    if banner(&mut s.page) {
        tally.banners += 1;
    }
    collect_sockets(&mut s.page, tally);
    Ok(fail)
}

fn shrink(ops: &[Op], seeded: &str, tally: &mut Tally, budget: usize) -> io::Result<Vec<Op>> {
    let mut cur = ops.to_vec();
    let mut left = budget;
    if cur.len() > 1 {
        for i in (0..cur.len() - 1).rev() {
            if left == 0 {
                break;
            }
            left -= 1;
            let mut trial = cur.clone();
            trial.remove(i);
            if fuzz_run(&trial, seeded, tally)?.is_some() {
                cur = trial;
            }
        }
    }
    Ok(cur)
}

fn ops_json(ops: &[Op]) -> String {
    json!(ops.iter().map(|o| json!({"op":o.op,"r":o.r})).collect::<Vec<_>>()).to_string()
}

fn report(ops: &[Op], fail: &Failure, seeded: &str, tally: &mut Tally, shrunk: &mut bool, always: bool) -> io::Result<()> {
    println!("        {}: step {} ({})", if *shrunk && !always { "failure" } else { "shrinking" }, fail.step, fail.what);
    for d in &fail.diffs {
        println!("          {d}");
    }
    if *shrunk && !always {
        println!("        replay: FUZZ_REPLAY='{}'", ops_json(&ops[..=(fail.step.max(0) as usize).min(ops.len() - 1)]));
        return Ok(());
    }
    *shrunk = true;
    let prefix = &ops[..=(fail.step.max(0) as usize).min(ops.len() - 1)];
    let min = shrink(prefix, seeded, tally, 30)?;
    println!("        minimal ({} op{}): FUZZ_REPLAY='{}'", min.len(), if min.len() == 1 { "" } else { "s" }, ops_json(&min));
    if let Some(again) = fuzz_run(&min, seeded, tally)? {
        for d in again.diffs.iter().take(2) {
            println!("          {d}");
        }
    }
    Ok(())
}

pub fn handles(command: &str) -> bool {
    command == "test-type-fuzz-browser"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let json_out = args.iter().any(|a| a == "--json");
    let (shell_path, shell_url) = approve(root)?;
    println!("bento/type fuzz: screen == model over randomized real keystrokes");
    let mut results = Vec::new();
    let mut files = TempFiles(Vec::new());
    let mut tally = Tally::new();
    let mut shrunk = false;

    let seeded = seed_file(&shell_path, &shell_url, seed_doc(), "seed", &mut files)?;

    // The clipboard path is part of what is tested; say so if it is not there.
    {
        let mut s = boot(&seeded, true)?;
        tally.boots += 1;
        let clip = s.page.evaluate(
            "navigator.clipboard.writeText('probe').then(()=>true,(e)=>String(e))"
        )?;
        check(&mut results, clip == true, format!("the system clipboard is writable for real paste ({clip})"));
        collect_sockets(&mut s.page, &mut tally);
    }

    // Isolation: same profile offers the recovery snapshot (positive control);
    // a fresh profile never sees it.
    {
        let mut s = boot(&seeded, true)?;
        tally.boots += 1;
        select(&mut s.page, ("p1".into(), 0), None, false)?;
        type_word(&mut s.page, "zq")?;
        frame(&mut s.page)?;
        sleep(3500);
        s.page
            .command("Page.navigate", json!({"url":seeded}))
            .map_err(|e| invalid(format!("isolation reload: {e}")))?;
        s.page.wait(BOOT).map_err(|e| invalid(format!("isolation boot: {e}")))?;
        let until = Instant::now() + Duration::from_secs(5);
        let mut same = false;
        while Instant::now() < until {
            if banner(&mut s.page) {
                same = true;
                break;
            }
            sleep(100);
        }
        check(&mut results, same, format!("positive control: in the same context, a boot after an edit offers the recovery snapshot ({})", if same { "banner shown" } else { "no banner" }));
        let mut q = boot(&seeded, true)?;
        tally.boots += 1;
        sleep(500);
        let leaked = banner(&mut q.page);
        check(&mut results, !leaked, format!("no recovery banner at boot: a run's snapshot never reaches the next run ({})", if leaked { "a banner showed" } else { "none, 500 ms after boot" }));
        collect_sockets(&mut s.page, &mut tally);
        collect_sockets(&mut q.page, &mut tally);
    }

    // Positive control for the socket row at the end.
    {
        let mut s = boot(&seeded, true)?;
        tally.boots += 1;
        s.page.evaluate("(()=>{try{new WebSocket('ws://127.0.0.1:9/bento-fuzz-probe')}catch(e){}})()")?;
        let until = Instant::now() + Duration::from_secs(5);
        while Instant::now() < until {
            collect_sockets(&mut s.page, &mut tally);
            if tally.sockets.iter().any(|u| u == "ws://127.0.0.1:9/bento-fuzz-probe") {
                break;
            }
            sleep(100);
        }
        check(&mut results, tally.sockets.iter().any(|u| u == "ws://127.0.0.1:9/bento-fuzz-probe"), "positive control: a socket a page opens is recorded and refused");
    }

    // 1. HOLDS: everything the editor already handles, mixed, must be clean.
    println!("HOLDS fuzz ({}): 16 seeds × 60 steps from seed 1", HOLDS.join(", "));
    for seed in 1..=16u32 {
        let ops = gen_ops(seed, 60, HOLDS);
        let fail = fuzz_run(&ops, &seeded, &mut tally)?;
        if let Some(ref f) = fail {
            report(&ops, f, &seeded, &mut tally, &mut shrunk, false)?;
        }
        check(&mut results, fail.is_none(), format!("seed {seed}: screen == model, every intent met, over 60 steps"));
    }
    check(&mut results, tally.steps > 0 && tally.edits >= tally.steps / 2,
        format!("the HOLDS steps ran and edited the document ({} of {} steps changed it)", tally.edits, tally.steps));

    // Select All with a table at the start or end.
    let cell = |id: &str, head: bool| {
        let mut cell = json!({"table":"t1","cols":2});
        if head { cell["head"] = json!(true); }
        json!({"id": id, "kind": "cell", "text": format!("cell {id}"), "cell": cell})
    };
    for (name, body, want) in [
        ("table last", json!([
            {"id":"a","kind":"para","text":"Before the table"},
            cell("c1", true), cell("c2", true), cell("c3", false), cell("c4", false)
        ]), vec!["zq", "", "", "", ""]),
        ("table first", json!([
            cell("c1", true), cell("c2", true), {"id":"a","kind":"para","text":"After the table"}
        ]), vec!["zq", "", ""]),
    ] {
        let url = seed_file(&shell_path, &shell_url, json!({"title":"Fuzz","body":body}), &name.replace(' ', "-"), &mut files)?;
        let mut s = boot(&url, false)?;
        tally.boots += 1;
        let first_id = s.page.evaluate("window.bento.doc.body[0].id")?.as_str().unwrap_or("").to_string();
        select(&mut s.page, (first_id, 0), None, false)?;
        raw_key(&mut s.page, "a", "KeyA", 65, CTRL)?;
        let on_paper = s.page.evaluate("(()=>{const r=getSelection().getRangeAt(0);return r.startContainer.id==='paper'||r.endContainer.id==='paper'})()")? == true;
        type_word(&mut s.page, "zq")?;
        frame(&mut s.page)?;
        let diffs = compare(&mut s.page)?;
        let errors = s.exceptions();
        let got = texts_of(&blocks(&mut s.page)?);
        let detail = if !diffs.is_empty() {
            diffs.join("; ")
        } else if !errors.is_empty() {
            errors.join(" | ")
        } else {
            format!("document {got:?}{}", if got != want { format!(", expected {want:?}") } else { String::new() })
        };
        check(&mut results, on_paper && diffs.is_empty() && errors.is_empty() && got == want,
            format!("Select All with the {name}, type: {}; {detail}", if on_paper { "an end on the paper" } else { "NO end on the paper (the row no longer tests that)" }));
        collect_sockets(&mut s.page, &mut tally);
    }

    // Comment threads through a range delete, and one undo putting them back.
    {
        let th = |id: &str, block: &str, from: usize, to: usize| json!({
            "id": id, "block": block, "from": from, "to": to, "quote": "",
            "messages": [{"id":format!("{id}m"),"author":"A","at":"2026-11-08T00:00:00Z","text":id}]
        });
        let url = seed_file(&shell_path, &shell_url, json!({
            "title":"Fuzz",
            "body":[
                {"id":"a","kind":"para","text":"Alpha beta gamma"},
                {"id":"m","kind":"para","text":"Middle text"},
                {"id":"c","kind":"para","text":"Delta epsilon zeta"}
            ],
            "comments": {
                "head": th("head", "a", 0, 5), "mid": th("mid", "m", 0, 6),
                "tail": th("tail", "c", 14, 18), "cut": th("cut", "c", 0, 5)
            }
        }), "comments", &mut files)?;
        let mut s = boot(&url, false)?;
        tally.boots += 1;
        let state = |p: &mut Page| -> io::Result<String> {
            Ok(p.evaluate("JSON.stringify({body:window.bento.doc.body.map((b)=>[b.id,b.text]),threads:Object.values(window.bento.doc.comments??{}).map((t)=>[t.id,t.block,t.from,t.to,!!t.orphan]).sort()})")?
                .as_str().unwrap_or("").to_string())
        };
        let before = state(&mut s.page)?;
        select(&mut s.page, ("a".into(), 6), Some(("c".into(), 6)), false)?;
        raw_key(&mut s.page, "Backspace", "Backspace", 8, 0)?;
        frame(&mut s.page)?;
        let after = state(&mut s.page)?;
        let errors = s.exceptions();
        let want = json!({
            "body": [["a", "Alpha epsilon zeta"]],
            "threads": [["cut","c",0,5,true],["head","a",0,5,false],["mid","m",0,6,true],["tail","a",14,18,false]]
        }).to_string();
        check(&mut results, after == want && errors.is_empty(),
            format!("comment threads through a range delete: {after}{}", if after == want { String::new() } else { format!(", expected {want}") }));
        raw_key(&mut s.page, "z", "KeyZ", 90, CTRL)?;
        frame(&mut s.page)?;
        let undone = state(&mut s.page)?;
        check(&mut results, undone == before, format!("one ⌘Z restores the blocks and every thread{}", if undone == before { String::new() } else { format!(": {undone}, expected {before}") }));
        collect_sockets(&mut s.page, &mut tally);
    }

    // 2. BROKEN: each known divergence must still be caught.
    println!("BROKEN (positive control: each must still be caught, minimal case shown)");
    for (cls, why) in BROKEN {
        let mut found = None;
        for s in 1..=6u32 {
            let ops = gen_ops(1000 + s, 8, &[cls, cls, "type"]);
            let fail = fuzz_run(&ops, &seeded, &mut tally)?;
            if let Some(f) = fail {
                report(&ops, &f, &seeded, &mut tally, &mut shrunk, true)?;
                found = Some(f);
                break;
            }
        }
        check(&mut results, found.is_some(), match found {
            Some(_) => format!("{cls} still diverges — {why}"),
            None => format!("{cls} no longer diverges — {why}. Fixed? Move '{cls}' from BROKEN to HOLDS in this rig, in the same PR"),
        });
    }

    check(&mut results, tally.banners == 0, format!("no run ended with a recovery banner on screen ({} of {} boots)", tally.banners, tally.boots));
    let stray: Vec<&String> = tally.sockets.iter().filter(|u| !u.contains("bento-fuzz-probe")).collect();
    check(&mut results, stray.is_empty(), format!("no page opened a socket ({}{})", stray.len(), if stray.is_empty() { String::new() } else { format!(": {}", stray.iter().take(3).map(|s| s.as_str()).collect::<Vec<_>>().join(", ")) }));

    let failures = results.iter().filter(|(ok, _)| !ok).count();
    if json_out {
        println!("{}", json!({"checks":results.len(),"failures":failures,"results":results}));
    } else {
        println!("\n{}/{} checks passed", results.len() - failures, results.len());
    }
    drop(files);
    if failures > 0 {
        return Err(invalid(format!("type fuzz: {failures} of {} checks failed", results.len())));
    }
    Ok(())
}
