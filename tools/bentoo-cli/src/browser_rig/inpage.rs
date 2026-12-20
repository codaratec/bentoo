// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Scripts the browser channel evaluates in the page under test. Every script
//! returns a JSON string (never a live value), so what crosses the DevTools
//! connection is exactly what the driver parses and the rig receives.
use serde_json::{json, Value};

/// Installed before any page script. One frozen namespace: JSON with the
/// numbers JSON has no spelling for (and `undefined`), the selector resolver
/// a locator program is written against, and the two element tests every
/// action shares.
pub(super) const NAMESPACE: &str = r#"(() => {
  const json = (value) => JSON.stringify(value === undefined ? {u: 1} : {v: value}, (key, x) => (typeof x === 'number' && !Number.isFinite(x)) || Object.is(x, -0) ? {'\u0000n': String(x)} : typeof x === 'bigint' ? {'\u0000b': String(x)} : typeof x === 'function' ? undefined : x);
  const revive = (value) => {
    if (Array.isArray(value)) return value.map(revive);
    if (value && typeof value === 'object') {
      const keys = Object.keys(value);
      if (keys.length === 1 && keys[0] === '\u0000n') return Number(value['\u0000n']);
      if (keys.length === 1 && keys[0] === '\u0000b') return BigInt(value['\u0000b']);
      const out = {};
      for (const key of keys) out[key] = revive(value[key]);
      return out;
    }
    return value;
  };
  const shown = (element) => { const r = element.getBoundingClientRect(); return r.width > 0 && r.height > 0 && getComputedStyle(element).visibility !== 'hidden'; };
  const pick = (elements, index, label) => {
    if (index !== null) {
      const element = elements[index < 0 ? elements.length + index : index];
      if (!element) throw new Error('Element is not attached to the DOM: ' + label);
      return element;
    }
    if (elements.length > 1) throw new Error('strict mode violation: ' + label + ' resolved to ' + elements.length + ' elements');
    return elements[0];
  };
  // A locator program, as the stand-in writes it: CSS, id, data-testid, a
  // title/placeholder/alt text, a label, text, a role, chained `>>` steps and
  // `filter()` steps. Playwright does not match hidden elements by role.
  const norm = (text) => (text || '').replace(/\s+/g, ' ').trim();
  const lower = (text) => norm(text).toLowerCase();
  const own = (element, name) => (element.getAttribute ? element.getAttribute(name) : null);
  const textMatch = (text, pattern, exact) => pattern.text !== undefined
    ? (exact ? norm(text) === pattern.text : lower(text).includes(lower(pattern.text)))
    : new RegExp(pattern.regex, pattern.flags || '').test(text);
  const roleOf = (element) => {
    const explicit = own(element, 'role');
    if (explicit) return explicit.trim().split(/\s+/)[0];
    const tag = element.tagName.toLowerCase();
    if (tag === 'input') {
      const type = (element.type || 'text').toLowerCase();
      if (type === 'button' || type === 'submit' || type === 'reset') return 'button';
      if (type === 'checkbox') return 'checkbox';
      if (type === 'radio') return 'radio';
      if (type === 'range') return 'slider';
      if (type === 'number') return 'spinbutton';
      if (type === 'hidden') return null;
      return own(element, 'list') !== null ? 'combobox' : 'textbox';
    }
    if (tag === 'button' || tag === 'summary') return 'button';
    if (tag === 'a' && own(element, 'href') !== null) return 'link';
    if (tag === 'select') return element.multiple || element.size > 1 ? 'listbox' : 'combobox';
    if (tag === 'textarea') return 'textbox';
    if (tag === 'img' && own(element, 'alt') !== null) return 'img';
    if (/^h[1-6]$/.test(tag)) return 'heading';
    const plain = { nav: 'navigation', main: 'main', form: 'form', dialog: 'dialog', ul: 'list', ol: 'list', table: 'table', aside: 'complementary' };
    if (plain[tag]) return plain[tag];
    if (tag === 'li') return 'listitem';
    if (tag === 'tr') return 'row';
    if (tag === 'td') return 'cell';
    if (tag === 'th') return 'columnheader';
    if (tag === 'option') return 'option';
    return null;
  };
  const nameOf = (element) => {
    const label = own(element, 'aria-label');
    if (label) return label;
    const labelled = own(element, 'aria-labelledby');
    if (labelled) return labelled.split(/\s+/).map((id) => norm((document.getElementById(id) || {}).textContent)).filter(Boolean).join(' ');
    if (element.labels && element.labels.length) return norm([...element.labels].map((one) => one.textContent).join(' '));
    if (own(element, 'alt') !== null) return own(element, 'alt');
    if (own(element, 'title') !== null) return own(element, 'title');
    return norm(element.innerText !== undefined ? element.innerText : element.textContent);
  };
  const matchName = (name, pattern, exact) => pattern === undefined ? true
    : pattern.text !== undefined ? (exact ? norm(name) === pattern.text : lower(name).includes(lower(pattern.text)))
      : new RegExp(pattern.regex, pattern.flags || '').test(name);
  const run = (steps, start) => {
    let current = start;
    for (const s of steps) {
      const next = [];
      const step = (root) => {
        if (s.css !== undefined) return [...root.querySelectorAll(s.css)];
        if (s.id !== undefined) return [...root.querySelectorAll('[id=' + JSON.stringify(s.id) + ']')];
        if (s.testId !== undefined) return [...root.querySelectorAll('[data-testid=' + JSON.stringify(s.testId) + ']')];
        for (const key of ['title', 'placeholder', 'alt']) {
          if (s[key] !== undefined) return [...root.querySelectorAll('[' + key + ']')].filter((element) => textMatch(own(element, key) || '', s[key], s.exact === true));
        }
        if (s.label !== undefined) return [...root.querySelectorAll('input,select,textarea,button,meter,output,progress')].filter((element) =>
          [...(element.labels || [])].some((one) => textMatch(one.textContent, s.label, s.exact === true)) || textMatch(own(element, 'aria-label') || '', s.label, s.exact === true));
        if (s.text !== undefined) {
          const all = [...root.querySelectorAll('*')].filter((element) => textMatch(element.textContent, s.text, s.exact === true));
          return all.filter((element) => ![...element.children].some((child) => all.includes(child)));
        }
        if (s.role !== undefined) return [...root.querySelectorAll('*')].filter((element) => shown(element) && roleOf(element) === s.role && matchName(nameOf(element), s.name, s.exact === true));
        if (s.filterVisible !== undefined) return shown(root) ? [root] : [];
        if (s.filterHidden !== undefined) return shown(root) ? [] : [root];
        if (s.filterOwn !== undefined) return textMatch(root.textContent, s.filterOwn, s.exact === true) && ![...root.children].some((child) => textMatch(child.textContent, s.filterOwn, s.exact === true)) ? [root] : [];
        if (s.filterText !== undefined) return textMatch(root.textContent, s.filterText, s.exact === true) ? [root] : [];
        if (s.filterNotText !== undefined) return textMatch(root.textContent, s.filterNotText, s.exact === true) ? [] : [root];
        if (s.filterHas !== undefined) return run(s.filterHas, [root]).length ? [root] : [];
        if (s.filterNotHas !== undefined) return run(s.filterNotHas, [root]).length ? [] : [root];
        return [];
      };
      if (s.union !== undefined) {
        current = [...new Set(s.union.flatMap((program) => run(program, [document])))]
        current.sort((a, b) => (a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING ? -1 : 1))
        if (!current.length) break
        continue
      }
      if (s.intersect !== undefined) {
        const other = new Set(run(s.intersect, [document]))
        current = current.filter((element) => other.has(element))
        if (!current.length) break
        continue
      }
      if (s.nth !== undefined) {
        const only = current[s.nth < 0 ? current.length + s.nth : s.nth]
        current = only ? [only] : []
        if (!current.length) break
        continue
      }
      for (const root of current) for (const element of step(root)) if (!next.includes(element)) next.push(element);
      current = next;
      if (!current.length) break;
    }
    return current;
  };
  const resolve = (program) => run(program, [document]);
  Object.defineProperty(globalThis, '__bentooPW', {value: Object.freeze({json, revive, shown, pick, resolve})});
})()"#;

/// Replaces `WebSocket` in a page under the channel. No socket leaves the
/// page: each one is reported to the driver, which opens it as a mock when a
/// `routeWebSocket` handler claims it and refuses it otherwise.
pub(super) const SOCKET: &str = r#"(() => {
  const sockets = new Map();
  let next = 1;
  const report = (socket, kind) => { try { globalThis.__bentooWebSocket(JSON.stringify({socket: socket.__id, kind, url: socket.url, data: socket.__reporting})); } catch {} };
  class BentooSocket extends EventTarget {
    constructor(url) {
      super();
      if (!arguments.length) throw new TypeError("Failed to construct 'WebSocket': 1 argument required, but only 0 present.");
      const parsed = new URL(String(url), location.href);
      if (parsed.protocol !== 'ws:' && parsed.protocol !== 'wss:' && parsed.protocol !== 'http:' && parsed.protocol !== 'https:')
        throw new DOMException("Failed to construct 'WebSocket': The URL's scheme is unsupported. '" + parsed.protocol + "' must be either 'ws' or 'wss'.", 'SyntaxError');
      this.url = parsed.href.replace(/^http/, 'ws');
      this.readyState = 0; this.protocol = ''; this.extensions = ''; this.binaryType = 'blob'; this.bufferedAmount = 0;
      this.__id = next++; this.__sent = []; this.__reporting = null;
      for (const type of ['open', 'message', 'close', 'error']) this['__on' + type] = null;
      sockets.set(this.__id, this);
      report(this, 'new');
    }
    get onopen() { return this.__onopen; } set onopen(handler) { this.__listen('open', handler); }
    get onmessage() { return this.__onmessage; } set onmessage(handler) { this.__listen('message', handler); }
    get onclose() { return this.__onclose; } set onclose(handler) { this.__listen('close', handler); }
    get onerror() { return this.__onerror; } set onerror(handler) { this.__listen('error', handler); }
    __listen(type, handler) {
      if (this['__on' + type]) this.removeEventListener(type, this['__on' + type]);
      this['__on' + type] = handler;
      if (handler) this.addEventListener(type, handler);
    }
    send(data) {
      if (this.readyState > 1) throw new DOMException("Failed to execute 'send' on 'WebSocket': Still in CONNECTING state.", 'InvalidStateError');
      if (this.readyState === 0) { this.__sent.push(data); this.bufferedAmount += String(data).length; return; }
      this.__reporting = typeof data === 'string' ? data : '[binary]'; report(this, 'message');
    }
    close(code, reason) {
      if (this.readyState >= 2) return;
      this.readyState = 2;
      setTimeout(() => this.__finish(Number(code) || 1005, String(reason || ''), true), 0);
    }
    __open() {
      if (this.readyState !== 0) return;
      this.readyState = 1; this.bufferedAmount = 0;
      this.dispatchEvent(new Event('open'));
      for (const data of this.__sent) { this.__reporting = typeof data === 'string' ? data : '[binary]'; report(this, 'message'); }
      this.__sent = [];
    }
    __message(data) { if (this.readyState === 1) this.dispatchEvent(new MessageEvent('message', {data})); }
    __refuse() {
      if (this.readyState !== 0) return;
      this.readyState = 3;
      this.dispatchEvent(new Event('error'));
      this.dispatchEvent(new CloseEvent('close', {code: 1006, reason: '', wasClean: false}));
    }
    __finish(code, reason, clean) {
      if (this.readyState === 3) return;
      this.readyState = 3;
      this.dispatchEvent(new CloseEvent('close', {code: code || 1005, reason, wasClean: !!clean}));
    }
  }
  for (const [name, value] of [['CONNECTING', 0], ['OPEN', 1], ['CLOSING', 2], ['CLOSED', 3]]) Object.defineProperty(BentooSocket, name, {value});
  Object.defineProperty(window, 'WebSocket', {value: BentooSocket, writable: true, configurable: true});
  window.__bentooSocketCommand = (id, command, value) => {
    const socket = sockets.get(id);
    if (!socket) return false;
    if (command === 'open') socket.__open();
    else if (command === 'message') socket.__message(value);
    else if (command === 'refuse') socket.__refuse();
    else if (command === 'close') socket.__finish(Number(value), '', true);
    return true;
  };
})()"#;

const USE: &str = "const P = globalThis.__bentooPW;";

/// What an action needs of its element before it may act.
#[derive(Clone, Copy)]
pub(super) struct Needs {
    pub enabled: bool,
    pub editable: bool,
    pub hit: bool,
}

/// One measurement of an element an action is waiting for. `index` is `None`
/// for a strict locator, or the `nth()` the rig chose. The script reports
/// `strict`, `absent`, `hidden`, `disabled`, `readonly`, `covered` or `ready`
/// and the point to act on, and leaves the element it measured where
/// `pinned` looks again.
pub(super) fn status(
    program: &Value,
    index: Option<i64>,
    needs: Needs,
    force: bool,
    position: Option<(f64, f64)>,
) -> String {
    let index = index.map_or_else(|| "null".to_string(), |index| index.to_string());
    format!(
        "(() => {{\
{USE} const elements = P.resolve({program}); const index = {index};\
if (index === null && elements.length > 1) return JSON.stringify({{state:'strict', count:elements.length}});\
const element = index === null ? elements[0] : elements[index < 0 ? elements.length + index : index];\
if (!element) return JSON.stringify({{state:'absent'}});\
globalThis.__bentooPin = element;{look}\
}})()",
        look = look(needs, force, position),
    )
}

/// The element the last measurement left, looked at again where that
/// measurement found it: the look a click takes once the pointer is on it.
/// Playwright keeps the element its selector found, a handle, and checks that
/// one; the pointer's arrival may have changed the element so that the
/// selector no longer finds it (a title the page's hints borrow on hover), so
/// this one is kept by identity too. The script reports `absent` when the
/// element is gone, `covered` when something else is at the point.
pub(super) fn pinned(needs: Needs, force: bool, point: (f64, f64), size: (f64, f64)) -> String {
    format!(
        "(() => {{\
{USE} const element = globalThis.__bentooPin;\
if (!element || !element.isConnected) return JSON.stringify({{state:'absent'}});\
const x = {x}; const y = {y};\
let covered = false;\
if ({hit} && {force} === false) {{ const at = document.elementFromPoint(x, y); covered = !at || (at !== element && !element.contains(at)); }}\
{COVER}return JSON.stringify(covered ? {{state:'covered', by: cover(), x, y}} : {{state:'ready', x, y, width:{width}, height:{height}}});\
}})()",
        x = point.0,
        y = point.1,
        width = size.0,
        height = size.1,
        hit = needs.hit,
        force = force,
    )
}

/// Names what is at a point, for the call log: `<div#over.veil>`.
const COVER: &str = "const cover = () => { const n = document.elementFromPoint(x, y); return n ? '<' + n.tagName.toLowerCase() + (n.id ? '#' + n.id : '') + (typeof n.className === 'string' && n.className.trim() ? '.' + n.className.trim().split(/ +/).join('.') : '') + '>' : 'nothing' };";

/// What both test of the element: the scroll that brings it into view, what
/// the action needs of it, and the point to act on.
fn look(needs: Needs, force: bool, position: Option<(f64, f64)>) -> String {
    format!(
        "const before = element.getBoundingClientRect();\
if (before.top < 0 || before.left < 0 || before.bottom > innerHeight || before.right > innerWidth) element.scrollIntoView({{block:'center', inline:'center', behavior:'instant'}});\
const rect = element.getBoundingClientRect();\
if (!P.shown(element)) return JSON.stringify({{state:'hidden'}});\
const enabled = element.disabled !== true && element.getAttribute('aria-disabled') !== 'true';\
if ({enabled} && !enabled) return JSON.stringify({{state:'disabled'}});\
if ({editable} && element.readOnly === true) return JSON.stringify({{state:'readonly'}});\
const x = rect.left + {x}; const y = rect.top + {y};\
let covered = false;\
if ({hit} && {force} === false) {{ const at = document.elementFromPoint(x, y); covered = !at || (at !== element && !element.contains(at)); }}\
{COVER}return JSON.stringify(covered ? {{state:'covered', by: cover(), x, y}} : {{state:'ready', x, y, width:rect.width, height:rect.height}});",
        enabled = needs.enabled,
        editable = needs.editable,
        hit = needs.hit,
        x = position.map_or_else(|| "rect.width / 2".to_string(), |(x, _)| x.to_string()),
        y = position.map_or_else(|| "rect.height / 2".to_string(), |(_, y)| y.to_string()),
    )
}

/// An immediate read that never waits. The boolean reads answer for the first
/// match, as a loose read does; only an indexed locator picks another.
pub(super) fn read(program: &Value, index: Option<i64>, read: &str) -> String {
    let index = index.map_or_else(|| "null".to_string(), |index| index.to_string());
    let one = "const element = index === null ? elements[0] : P.pick(elements, index, 'locator');";
    let body = match read {
        "count" => "return JSON.stringify({v:elements.length});".to_string(),
        "allTextContents" => {
            "return JSON.stringify({v:elements.map((element) => element.textContent || '')});"
                .to_string()
        }
        "allInnerTexts" => {
            "return JSON.stringify({v:elements.map((element) => element.innerText || '')});"
                .to_string()
        }
        "isVisible" => format!("{one} return P.json(!!element && P.shown(element));"),
        "isHidden" => format!("{one} return P.json(!element || !P.shown(element));"),
        "isEnabled" => format!("{one} return P.json(!!element && element.disabled !== true && element.getAttribute('aria-disabled') !== 'true');"),
        "isDisabled" => format!("{one} return P.json(!element || element.disabled === true || element.getAttribute('aria-disabled') === 'true');"),
        "checked" | "isChecked" => format!("{one} return P.json(!!element && (element.checked === undefined ? element.getAttribute('aria-checked') === 'true' : element.checked));"),
        _ => return "(() => { throw new Error('unsupported read'); })()".to_string(),
    };
    format!(
        "(() => {{{USE} const elements = P.resolve({program}); const index = {index};{body}}})()"
    )
}

/// A read that waits for its element, as Playwright's strict getters do. The
/// script reports `{__bentooAbsent:1}` while there is nothing to read.
pub(super) fn waiting_read(
    program: &Value,
    index: Option<i64>,
    label: &str,
    read: &str,
    name: Option<&str>,
) -> String {
    let body = match (read, name) {
        ("textContent", _) => "P.json(element ? element.textContent : null)".to_string(),
        ("innerText", _) => "P.json(element ? element.innerText : null)".to_string(),
        ("getAttribute", Some(name)) => format!(
            "P.json(element ? element.getAttribute({}) : null)",
            json!(name)
        ),
        ("inputValue", _) => "(() => { if (!['INPUT', 'TEXTAREA', 'SELECT'].includes(element.tagName)) throw new Error('Node is not an <input>, <textarea> or <select> element'); return P.json(element.value) })()".to_string(),
        ("boundingBox", _) => "(() => { if (!P.shown(element)) return P.json(null); const rect = element.getBoundingClientRect(); return P.json({x:rect.left, y:rect.top, width:rect.width, height:rect.height}) })()".to_string(),
        _ => return "(() => { throw new Error('unsupported waiting read'); })()".to_string(),
    };
    let index = index.map_or_else(|| "null".to_string(), |index| index.to_string());
    format!(
        "(() => {{{USE} const label = {}; const index = {index}; const elements = P.resolve({program}); const chosen = index === null ? elements[0] : elements[index < 0 ? elements.length + index : index]; if (!chosen) return P.json({{__bentooAbsent:1}}); const element = P.pick(elements, index, label); return {body};}})()",
        json!(label)
    )
}

/// Calls a page function with the rig's argument, as `evaluate` does.
pub(super) fn call_function(source: &str, arg: Option<&Value>) -> String {
    let argument = arg.map_or_else(|| "undefined".to_string(), |arg| format!("P.revive({arg})"));
    format!("(async () => {{{USE} const fn = {source}; return P.json(await fn({argument}));}})()")
}

/// `Locator.evaluate` and `evaluateAll`: the function receives the one
/// element the locator resolves to, or every element it resolves to.
pub(super) fn call_on_locator(
    program: &Value,
    index: Option<i64>,
    label: &str,
    all: bool,
    source: &str,
    arg: Option<&Value>,
) -> String {
    let argument = arg.map_or_else(|| "undefined".to_string(), |arg| format!("P.revive({arg})"));
    let index = index.map_or_else(|| "null".to_string(), |index| index.to_string());
    let list = if all {
        "elements".to_string()
    } else {
        format!("P.pick(elements, {index}, label)")
    };
    format!(
        "(async () => {{{USE} const label = {}; const elements = P.resolve({program}); const fn = {source}; return P.json(await fn({list}, {argument}));}})()",
        json!(label)
    )
}

/// A read that waits for its element, as Playwright's do: a locator narrowed
/// by `nth()` reads that one element; any other must resolve to exactly one.
/// A `waitForFunction` predicate: the same call, reporting truthiness beside
/// the value and an exception as an error instead of a rejection.
pub(super) fn predicate(source: &str, arg: Option<&Value>) -> String {
    let argument = arg.map_or_else(|| "undefined".to_string(), |arg| format!("P.revive({arg})"));
    format!(
        "(async () => {{{USE} let value; try {{ value = await ({source})({argument}); }} catch (error) {{ return JSON.stringify({{error: String((error && error.stack) || error)}}); }} return P.json({{truthy: !!value, value}}); }})()"
    )
}

/// `$eval` and `$$eval`: the function receives the element or the elements.
pub(super) fn call_on_elements(
    program: &Value,
    all: bool,
    source: &str,
    arg: Option<&Value>,
) -> String {
    let argument = arg.map_or_else(|| "undefined".to_string(), |arg| format!("P.revive({arg})"));
    let list = if all {
        "elements".to_string()
    } else {
        "(() => { if (!elements.length) throw new Error('failed to find element matching the selector'); return elements[0] })()".to_string()
    };
    format!(
        "(async () => {{{USE} const elements = P.resolve({program}); const fn = {source}; return P.json(await fn({list}, {argument}));}})()"
    )
}

/// Brings an element to the point where the driver sends it input, or reads
/// the one state an action decides on (`checked`). A `fill` reports whether
/// it set the value itself, as Playwright sets a slider's, a colour's or a
/// date's — dispatching `input` and `change` — or left the typing to the
/// driver; `extra` is then the value.
pub(super) fn prepare(
    program: &Value,
    index: Option<i64>,
    label: &str,
    action: &str,
    extra: &Value,
) -> String {
    let index = index.map_or_else(|| "null".to_string(), |index| index.to_string());
    let body = match action {
        "focus" => "element.scrollIntoView({block:'center', inline:'center', behavior:'instant'}); element.focus(); return P.json(undefined);",
        "fill" => "const SET = ['color', 'date', 'time', 'datetime-local', 'month', 'range', 'week']; const TYPED = ['', 'email', 'number', 'password', 'search', 'tel', 'text', 'url'];\
const type = element.tagName === 'INPUT' ? (element.type || '').toLowerCase() : '';\
if (SET.includes(type)) { element.focus(); const value = VALUE.trim(); element.value = value; if (element.value !== value) throw new Error('Malformed value'); element.dispatchEvent(new Event('input', {bubbles:true, composed:true})); element.dispatchEvent(new Event('change', {bubbles:true})); return P.json(true); }\
if (element.tagName !== 'INPUT' && element.tagName !== 'TEXTAREA' && !element.isContentEditable) throw new Error('Element is not an <input>, <textarea> or [contenteditable] element');\
if (element.tagName === 'INPUT' && !TYPED.includes(type)) throw new Error('Input of type \"' + type + '\" cannot be filled');\
element.focus(); if (element.isContentEditable) { const range = document.createRange(); range.selectNodeContents(element); const selection = getSelection(); selection.removeAllRanges(); selection.addRange(range); } else if (typeof element.select === 'function') { element.select(); } else if (typeof element.setSelectionRange === 'function') { element.setSelectionRange(0, (element.value || '').length); } return P.json(false);",
        "checked" => "return P.json(element.checked === undefined ? element.getAttribute('aria-checked') === 'true' : element.checked);",
        "dispatchEvent" => "element.dispatchEvent(new Event(EVENT, {bubbles:true, cancelable:true})); return P.json(undefined);",
        "scrollIntoViewIfNeeded" => "element.scrollIntoView({block:'center', inline:'center', behavior:'instant'}); return P.json(undefined);",
        "selectOption" => "if (element.tagName !== 'SELECT') throw new Error('Element is not a <select> element'); for (const option of element.options) option.selected = VALUES.includes(option.value) || VALUES.includes(option.label); element.dispatchEvent(new Event('input', {bubbles:true})); element.dispatchEvent(new Event('change', {bubbles:true})); return P.json([...element.selectedOptions].map((option) => option.value));",
        _ => "throw new Error('unsupported preparation');",
    };
    format!(
        "(() => {{{USE} const element = P.pick(P.resolve({program}), {index}, {label}); const EVENT = {}; const VALUES = {}; const VALUE = {};{body}}})()",
        json!(extra["type"]),
        extra["values"],
        json!(extra.as_str().unwrap_or("")),
        label = json!(label),
    )
}
