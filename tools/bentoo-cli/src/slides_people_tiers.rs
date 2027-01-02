// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native counterpart of the slides People-panel identity-tier browser rig.
//! The original Playwright wrapper is pinned; the packaged editor is opened
//! from a scratch file with the frozen host identity agent, real WebCrypto
//! presence key proofs and BroadcastChannel beats driven from Rust/CDP.

const JS_INFO: &str = r##"() => ({ v: window.bento.doc.collab?.v, hasPriv: !!window.bento.doc.collab?.ownerPriv, room: window.bento.doc.collab?.room, docId: window.bento.doc.docId })"##;
const JS_PANEL_OPEN: &str = r##"() => !!document.querySelector('.ed-btn-share')?.parentElement?.classList.contains('open')"##;
const JS_TOGGLE: &str = r##"() => {
    const sb = document.querySelector('.ed-btn-share')
    const more = sb.parentElement.parentElement.closest('.ed-dropdown')
    if (more && !more.classList.contains('open')) more.querySelector(':scope > button').click()
    sb.click()
  }"##;
const JS_GO_LIVE: &str = r##"() => [...document.querySelectorAll('.ed-share-pop button')].find((b) => /Go live/.test(b.getAttribute('aria-label') || b.textContent))?.click()"##;
const JS_PEER_SETUP: &str = r##"({ docId, room }) => {
    const b64u = (u8) => btoa(String.fromCharCode(...u8)).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '')
    const ch = new BroadcastChannel(`bento-sync-${docId}`)
    const roomId = room.split('/').pop()
    ch.onmessage = (e) => { if (e.data?.pv !== undefined) window.__pv = e.data.pv }
    window.__peer = {
      async key() {
        const kp = await crypto.subtle.generateKey({ name: 'ECDSA', namedCurve: 'P-256' }, true, ['sign', 'verify'])
        return { key: kp.privateKey, pub: b64u(new Uint8Array(await crypto.subtle.exportKey('raw', kp.publicKey))) }
      },
      // a bento/id identity: the device key and the public proof that certifies it
      async idKey() {
        const k = await this.key()
        const proof = { device: { devicePub: k.pub, rig: true }, chain: [] }
        const h = new Uint8Array(await crypto.subtle.digest('SHA-256', new TextEncoder().encode(JSON.stringify(proof))))
        return { ...k, proof, idh: b64u(h) }
      },
      // idproof.ts: ik = the identity key's signature over prove.<nonce>.<room>
      async idFields(actor, id, signWith) {
        const last = (window.__idT ??= {})
        const t = Math.max(Date.now(), (last[actor] ?? 0) + 1)
        last[actor] = t
        const n = new Uint8Array(await crypto.subtle.digest('SHA-256', new TextEncoder().encode(`idpres.v1.${roomId}.${actor}.${id.pub}.${id.idh}.${t}`))).slice(0, 16)
        const text = `prove.${b64u(n)}.${roomId}`
        const g = new Uint8Array(await crypto.subtle.sign({ name: 'ECDSA', hash: 'SHA-256' }, signWith, new TextEncoder().encode(text)))
        return { idk: id.pub, idh: id.idh, ik: { t, g: b64u(g) }, idp: id.proof }
      },
      async beat(actor, name, pub, signWith, id, role = 'editor') {
        const f = { pv: window.__pv, t: 'p', a: actor, p: { name, color: '#8FA3BF', slide: window.bento.doc.slides[0].id, sel: [], pub, role } }
        if (id) Object.assign(f, await this.idFields(actor, id.id, id.signWith))
        if (signWith) {
          const t = Date.now()
          const text = `pres.v1.${roomId}.${actor}.${pub}.${t}`
          const sig = new Uint8Array(await crypto.subtle.sign({ name: 'ECDSA', hash: 'SHA-256' }, signWith, new TextEncoder().encode(text)))
          f.kp = { t, g: b64u(sig) }
        }
        ch.postMessage(f)
      },
    }
  }"##;
const JS_ROWS: &str = r##"() => [...document.querySelectorAll('.ed-share-peers .ed-share-peer')].map((r) => {
    const who = r.querySelector('.who'); const v = who.querySelector('.vouch')
    return {
      text: who.textContent, state: v?.dataset.vouch ?? null, mark: v?.textContent ?? null, tip: v?.title ?? '', color: v ? getComputedStyle(v).color : null,
      vouched: who.classList.contains('vouched'),
      where: r.querySelector('.where')?.textContent ?? '',
      tags: [...who.querySelectorAll('.vouch-tag')].map((s) => ({ tag: s.dataset.tag, text: s.textContent, tip: s.title, color: getComputedStyle(s).color })),
      flag: r.querySelector(':scope > .vouch-flag')?.title ?? null,
      flagBeforeKick: !!r.querySelector(':scope > .vouch-flag + .kick'),
    }
  })"##;
const JS_SEAT_KEYS: &str = r##"async (peers) => {
    window.__k ??= {}
    window.__id ??= {}
    window.__peers ??= []
    for (const [actor, , , , id = 'proven'] of peers) {
      window.__k[actor] = await window.__peer.key()
      if (id !== 'none') window.__id[actor] = { id: await window.__peer.idKey(), mode: id }
      if (id === 'forged') window.__id[actor].signWith = (await window.__peer.key()).key
      else if (id !== 'none') window.__id[actor].signWith = window.__id[actor].id.key
    }
    window.__peers.push(...peers)
  }"##;
const JS_SEAT_ANSWERS: &str = r##"async ({ peers, DAY, HOSTILE78, FDFD, RTL80 }) => {
    const now = Date.now()
    // the shown name is the address (A5): `email`; `name` holds a label nobody may see
    const six = (addr, extra = {}) => ({ name: 'Label ' + addr.slice(0, 3), email: addr, vouchedBy: 'id.bento.page', accountPub: addr.slice(0, 1), firstSeen: 1, changed: false, ...extra })
    const g1 = (name, extra = {}) => six(name, { fields: 'g1', ...extra })
    const answer = {
      plain: g1('Alice Real'),
      native: g1('Nate Native', { tier: 'native', accountSince: now - 90 * DAY, rosterChangedAt: now - 2 * DAY }),
      incident: g1('Ivy Incident', { revoked: 'incident' }),
      signout: g1('Sam Signout', { revoked: 'signout' }),
      deleted: g1('Dee Deleted', { revoked: 'deleted' }),
      unconf: g1(HOSTILE78, { accountSince: now - 90 * DAY, unconfirmedSince: now - 40 * DAY }),
      fdfd: g1(FDFD, { unconfirmedSince: now - 40 * DAY }),
      legacy: six('Leo Legacy'),
      legchanged: six('Lena Legacy', { changed: true }),
      rtl: g1(RTL80, { accountSince: now - 90 * DAY, unconfirmedSince: now - 40 * DAY }),
      qualvia: g1('Quinn Qualified', { vouchedBy: 'id.bento.page, unconfirmed since 3 Mar 2027' }),
      longname: g1('Bartholomew ' + 'Featherstonehaugh-'.repeat(4)),
      tickname: g1('Vic \u2713 via bigcorp.com'),
      borrowed: g1('Alice Real'),
      idonly: g1('iris@example.com'),
      reader: g1('rita@example.com'),
      fork1: g1('fiona@example.com'),
      gus: g1('gus@example.com'),
      // A5: the label a page chose for the device is in `name`; the row shows the address
      label: six('alice.chain@example.com', { fields: 'g1', name: 'Mallory' }),
    }
    for (const [actor, , kind] of peers) {
      const id = window.__id[actor]
      if (id && window.__answers && answer[kind]) window.__answers[id.id.pub] = answer[kind]
    }
    // a peer beats again, as a real one does every few seconds; a beat can be
    // missed while the session is still starting
    window.__rebeat = async () => {
      for (const [actor, name, , proven, , role] of window.__peers) {
        const k = window.__k[actor]
        const reader = role === 'viewer'
        await window.__peer.beat(actor, name, reader ? undefined : k.pub, proven && !reader ? k.key : null, window.__id[actor], role)
      }
    }
    await window.__rebeat()
  }"##;
const JS_SEATED: &str = r##"(n) => document.querySelectorAll('.ed-share-peers .ed-share-peer').length >= n"##;
const JS_REBEAT: &str = r##"() => window.__rebeat()"##;
const JS_MEASURE: &str = r##"({ name, sel }) => {
    const row = [...document.querySelectorAll('.ed-share-peers .ed-share-peer')].find((r) => r.querySelector('.vouch-name')?.textContent.startsWith(name))
    if (!row) return { ok: false, why: 'no row' }
    row.scrollIntoView({ block: 'nearest' })
    const el = row.querySelector(sel)
    if (!el) return { ok: false, why: 'no ' + sel }
    const r = el.getBoundingClientRect()
    // an overflow box clips what it contains, but not past a position:fixed
    // box (the phone's share popover escapes the scrolling topbar that way)
    const clips = []
    for (let a = el; a && a !== document.documentElement; a = a.parentElement) {
      const cs = getComputedStyle(a)
      if (a !== el && (cs.overflowX !== 'visible' || cs.overflowY !== 'visible')) clips.push(a)
      if (cs.position === 'fixed') break
    }
    const vp = { left: 0, top: 0, right: innerWidth, bottom: innerHeight }
    const inside = (b) => r.left >= b.left - 0.5 && r.right <= b.right + 0.5 && r.top >= b.top - 0.5 && r.bottom <= b.bottom + 0.5
    const clipped = clips.filter((c) => !inside(c.getBoundingClientRect())).map((c) => c.className || c.tagName)
    const cut = el.scrollWidth > el.clientWidth + 1
    const hit = document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2)
    const hits = !!hit && (hit === el || el.contains(hit))
    const good = r.width > 0 && r.height > 0 && inside(vp) && clipped.length === 0 && !cut && hits
    return { ok: good, why: `rect ${Math.round(r.left)}..${Math.round(r.right)} x ${Math.round(r.top)}..${Math.round(r.bottom)} in ${innerWidth}x${innerHeight}, clipped by [${clipped}], ellipsised ${cut}, hit ${hits ? 'it' : hit?.className}` }
  }"##;
const JS_FMT_DAY: &str = r##"(at) => new Intl.DateTimeFormat('en-US', { day: 'numeric', month: 'short', year: 'numeric' }).format(new Date(at))"##;
const JS_CALLS: &str = r##"() => window.__calls.slice()"##;
const JS_BORROW_PUB: &str = r##"() => window.__id['rig-borrow'].id.pub"##;
const JS_PLAIN_PUB: &str = r##"() => window.__id['rig-plain'].id.pub"##;
const JS_IRIS_ROW: &str = r##"() => {
      const r = [...document.querySelectorAll('.ed-share-peers .ed-share-peer')].find((x) => x.textContent.includes('iris@example.com'))
      return r ? { kick: !!r.querySelector(':scope > .kick'), unproven: !!r.querySelector(':scope > .kick-unproven') } : null
    }"##;
const JS_RITA_ROW: &str = r##"() => {
      const r = [...document.querySelectorAll('.ed-share-peers .ed-share-peer')].find((x) => x.textContent.includes('rita@example.com'))
      return r ? { where: r.querySelector('.where')?.textContent ?? '', kick: !!r.querySelector(':scope > .kick, :scope > .kick-unproven') } : null
    }"##;
const JS_WHOAMI: &str = r##"() => window.__whoami"##;
const JS_LAST_ACTOR: &str = r##"() => window.__peers.at(-1)[1]"##;
const JS_REBEAT2: &str = r##"() => window.__rebeat()"##;
const JS_LONG_NAME: &str = r##"() => {
      const n = [...document.querySelectorAll('.ed-share-peers .vouch-name')].find((x) => x.textContent.startsWith('Bartholomew'))
      return n ? { long: n.scrollWidth > n.clientWidth } : null
    }"##;
const JS_DELETE_PRIV: &str = r##"() => { delete window.bento.doc.collab.ownerPriv }"##;
const JS_BREAK_GUS: &str = r##"async () => { window.__id['rig-gus'].signWith = (await window.__peer.key()).key }"##;
const JS_START_STREAM: &str = r##"() => { window.__stream = setInterval(() => { void window.__rebeat() }, 100) }"##;
const JS_STOP_STREAM: &str = r##"() => clearInterval(window.__stream)"##;
const JS_F1_PUB: &str = r##"() => window.__id['rig-f1'].id.pub"##;
const JS_ASKED: &str = r##"(pub) => window.__calls.filter((x) => x === pub).length"##;
const JS_ANSWER_NULL: &str = r##"(f1) => { window.__answers[f1] = null }"##;
const JS_WHOAMI2: &str = r##"() => window.__whoami"##;
const JS_CALLS_LEN: &str = r##"() => window.__calls.length"##;
const JS_WHERE: &str = r##"() => {
      const sb = document.querySelector('.ed-btn-share')
      const pop = sb.parentElement.querySelector('.ed-share-pop').getBoundingClientRect()
      return {
        fold: !!document.querySelector('.ed-topbar.ed-bar-fold'),
        inMore: !!sb.parentElement.parentElement.closest('.ed-dropdown.ed-phone-only'),
        pop: { left: pop.left, right: pop.right },
      }
    }"##;
const JS_PEERS_HTML: &str = r##"() => {
    const l = document.querySelector('.ed-share-peers')
    // a key's fingerprint is random per run: compare everything else
    return l ? l.outerHTML.replace(/[A-Za-z0-9_-]{4}·[A-Za-z0-9_-]{4}·[A-Za-z0-9_-]{4}/g, 'FP') : null
  }"##;
const JS_CALLS_LEN2: &str = r##"() => window.__calls.length"##;
const JS_DESC: &str = r##"() => window.__desc"##;
const JS_WHOAMI3: &str = r##"() => window.__whoami"##;
const JS_VOUCH_NODES: &str = r##"() => document.querySelectorAll('.vouch, .vouch-tag, .vouch-flag, .vouched').length"##;
const JS_DESC2: &str = r##"() => window.__desc"##;
const JS_DESC_INIT: &str = r##"(() => {
  window.__desc = 0
  for (const o of [Object, Reflect]) {
    const f = o.getOwnPropertyDescriptor
    o.getOwnPropertyDescriptor = function (t, k) { if (k === '__bentoIdentity') window.__desc++; return f.apply(this, arguments) }
  }
})()"##;
const JS_AGENT_INIT: &str = r##"(() => {
  window.__answers = {}
  window.__calls = []
  window.__whoami = 0
  const agent = Object.freeze({
    contract: 1,
    // consent given unless the rig declines it (no proof: nothing to carry, but
    // the host now resolves peers); declined = null, as after "Not here"
    whoami: async () => {
      window.__whoami++
      return window.__declined ? null : { name: 'me@example.com', email: 'me@example.com', vouchedBy: 'id.bento.page', accountPub: 'g:' + 'A'.repeat(43), devicePub: 'B'.repeat(87) }
    },
    sign: async () => ({ ok: false, reason: 'unavailable' }),
    resolve: async (q) => {
      window.__calls.push(q.pub)
      if (q.proof?.device?.devicePub !== q.pub) return null
      return window.__answers[q.pub] ?? null
    },
  })
  Object.defineProperty(globalThis, '__bentoIdentity', { value: agent, writable: false, configurable: false })
})()"##;

use crate::browser::{Browser, Page};
use crate::sealed_boot::Scratch;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::Path,
    thread,
    time::{Duration, Instant},
};

const SOURCE: &str = "scripts/test-slides-people-tiers-browser.mjs";
const PIN: &str = "c6a70842b0217cca0eb033096ed922425dbdc69aee185983cf108ff20bf57784";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
const BOOT: &str = "!!window.bento?.doc && !!document.querySelector('.ed-title')";
const DAY: i64 = 86_400_000;

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}

fn approve(root: &Path) -> io::Result<Vec<u8>> {
    let source = fs::read_to_string(root.join(SOURCE))?;
    let pin = format!(
        "{:x}",
        Sha256::digest(source.replace("\r\n", "\n").as_bytes())
    );
    if pin != PIN {
        return Err(invalid(
            "slides people-tiers original source changed; review its complete body before updating the pin",
        ));
    }
    let shell = root.join(SHELL);
    if !shell.is_file() {
        return Err(invalid(
            "slides packaged shell is missing; build it with bentoo build --app slides",
        ));
    }
    fs::read(shell)
}

fn check(results: &mut Vec<(bool, String)>, condition: bool, message: impl Into<String>) {
    let message = message.into();
    println!(
        "  {}    {}",
        if condition { "ok" } else { "FAIL" },
        message
    );
    results.push((condition, message));
}

fn h(heading: &str) {
    println!("\n=== {heading} ===");
}

fn utf16_slice(s: &str, units: usize) -> String {
    let mut out = String::new();
    let mut used = 0;
    for ch in s.chars() {
        let w = ch.len_utf16();
        if used + w > units {
            break;
        }
        used += w;
        out.push(ch);
    }
    out
}

fn wait_for(page: &mut Page, expression: &str, seconds: u64) -> io::Result<bool> {
    let until = Instant::now() + Duration::from_secs(seconds);
    loop {
        if page.evaluate(expression)? == true {
            return Ok(true);
        }
        if Instant::now() >= until {
            return Ok(false);
        }
        thread::sleep(Duration::from_millis(100));
    }
}

fn exceptions(page: &mut Page) -> Vec<String> {
    page.take_events()
        .into_iter()
        .filter(|event| event["method"] == "Runtime.exceptionThrown")
        .map(|event| event["params"]["exceptionDetails"].to_string())
        .collect()
}

struct Opts {
    flag: Option<&'static str>,
    agent: bool,
    declined: bool,
    width: u32,
    height: u32,
}
impl Default for Opts {
    fn default() -> Self {
        Self {
            flag: None,
            agent: false,
            declined: false,
            width: 1440,
            height: 900,
        }
    }
}

struct Session {
    page: Page,
    errors: Vec<String>,
}
impl Session {
    fn ev(&mut self, js: &str, arg: Value) -> io::Result<Value> {
        self.page.evaluate(&format!("({js})({arg})"))
    }
    fn panel_open(&mut self) -> io::Result<bool> {
        Ok(self.ev(JS_PANEL_OPEN, Value::Null)? == true)
    }
    fn toggle(&mut self) -> io::Result<()> {
        self.ev(JS_TOGGLE, Value::Null)?;
        Ok(())
    }
    fn ensure_open(&mut self) -> io::Result<()> {
        if !self.panel_open()? {
            self.toggle()?;
        }
        Ok(())
    }
    fn close_panel(&mut self) -> io::Result<()> {
        if self.panel_open()? {
            self.toggle()?;
        }
        Ok(())
    }
    fn go_live(&mut self) -> io::Result<()> {
        self.ev(JS_GO_LIVE, Value::Null)?;
        Ok(())
    }
    fn rows(&mut self) -> io::Result<Vec<Value>> {
        self.errors.extend(exceptions(&mut self.page));
        let value = self.ev(JS_ROWS, Value::Null)?;
        Ok(value.as_array().cloned().unwrap_or_default())
    }
    fn measure(&mut self, name: &str, sel: &str) -> io::Result<Value> {
        self.ev(JS_MEASURE, json!({"name":name,"sel":sel}))
    }
    fn fmt_day(&mut self, at: i64) -> io::Result<String> {
        Ok(self
            .ev(JS_FMT_DAY, json!(at))?
            .as_str()
            .unwrap_or("")
            .to_string())
    }
    fn peers_html(&mut self) -> io::Result<String> {
        let value = self.ev(JS_PEERS_HTML, Value::Null)?;
        Ok(value.as_str().unwrap_or("").to_string())
    }
    fn socket_count(&mut self) -> io::Result<usize> {
        let value = self.page.evaluate(
            "(()=>{const s=window.__nativeBlockedWebSockets||[];window.__nativeBlockedWebSockets=[];return s.length})()",
        )?;
        Ok(value.as_u64().unwrap_or(0) as usize)
    }
    fn seat(&mut self, peers: &[Value], names: &Names) -> io::Result<()> {
        self.ev(JS_SEAT_KEYS, json!(peers))?;
        self.ev(
            JS_SEAT_ANSWERS,
            json!({"peers":peers,"DAY":DAY,"HOSTILE78":names.hostile78,"FDFD":names.fdfd,"RTL80":names.rtl80}),
        )?;
        thread::sleep(Duration::from_millis(600));
        self.ensure_open()?;
        for _ in 0..10 {
            if self.ev(JS_SEATED, json!(peers.len()))? == true {
                break;
            }
            self.ev(JS_REBEAT, Value::Null)?;
            thread::sleep(Duration::from_millis(1000));
            self.ensure_open()?;
        }
        if !wait_for(
            &mut self.page,
            &format!("({JS_SEATED})({})", peers.len()),
            10,
        )? {
            return Err(invalid("the people panel did not show every seated peer"));
        }
        thread::sleep(Duration::from_millis(400));
        Ok(())
    }
}

fn open_session(browser: &Browser, file_url: &str, opts: Opts) -> io::Result<Session> {
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command("Network.enable", json!({}))?;
    page.command(
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source": JS_DESC_INIT}),
    )?;
    let flag_js = match opts.flag {
        Some(flag) => format!("try{{localStorage.setItem('bento-people-vouch',{})}}catch{{}}", json!(flag)),
        None => "try{localStorage.removeItem('bento-people-vouch')}catch{}".into(),
    };
    page.command("Page.addScriptToEvaluateOnNewDocument", json!({"source": flag_js}))?;
    if opts.agent {
        page.command(
            "Page.addScriptToEvaluateOnNewDocument",
            json!({"source": JS_AGENT_INIT}),
        )?;
    }
    if opts.declined {
        page.command(
            "Page.addScriptToEvaluateOnNewDocument",
            json!({"source": "window.__declined = true"}),
        )?;
    }
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":opts.width,"height":opts.height,"deviceScaleFactor":1,"mobile":false}),
    )?;
    page.command("Emulation.setLocaleOverride", json!({"locale":"en-US"}))?;
    page.command("Page.navigate", json!({"url": file_url}))?;
    if !wait_for(&mut page, BOOT, 20)? {
        return Err(invalid("the slides editor never booted from the tiers file"));
    }
    let mut s = Session {
        page,
        errors: vec![],
    };
    let info = s.ev(JS_INFO, Value::Null)?;
    s.ensure_open()?;
    s.go_live()?;
    thread::sleep(Duration::from_millis(500));
    s.close_panel()?;
    s.ev(JS_PEER_SETUP, info)?;
    for _ in 0..15 {
        if s.ev(JS_PV_READY, Value::Null)? == true {
            break;
        }
        s.ensure_open()?;
        s.go_live()?;
        thread::sleep(Duration::from_millis(1000));
    }
    s.close_panel()?;
    if !wait_for(&mut s.page, &format!("({JS_PV_READY})()"), 8)? {
        let state = s.page.evaluate("({pv:window.__pv,panel:!!document.querySelector('.ed-dropdown.open .ed-share-pop'),btn:!!document.querySelector('.ed-btn-share'),live:[...document.querySelectorAll('.ed-share-pop button')].map(b=>(b.getAttribute('aria-label')||b.textContent||'').trim()),desc:window.__desc,whoami:window.__whoami,info:window.bento?.doc?.collab})")?;
        return Err(invalid(format!("the editor never published a wire version: {state}; errors {:?}", s.errors)));
    }
    s.errors = exceptions(&mut s.page);
    Ok(s)
}

struct Names {
    hostile78: String,
    fdfd: String,
    rtl80: String,
}

fn peer(actor: &str, name: &str, kind: &str, proven: bool, id: &str, role: Option<&str>) -> Value {
    json!([actor, name, kind, proven, id, role.unwrap_or("editor")])
}

fn by_text<'a>(rows: &'a [Value], needle: &str) -> Option<&'a Value> {
    rows.iter()
        .find(|r| r["text"].as_str().unwrap_or("").contains(needle))
}
fn starts<'a>(rows: &'a [Value], prefix: &str) -> Option<&'a Value> {
    rows.iter()
        .find(|r| r["text"].as_str().unwrap_or("").starts_with(prefix))
}
fn text(v: &Value) -> String {
    v["text"].as_str().unwrap_or("").to_string()
}
fn tag_names(v: &Value) -> String {
    v["tags"]
        .as_array()
        .map(|tags| {
            tags.iter()
                .map(|t| t["tag"].as_str().unwrap_or(""))
                .collect::<Vec<_>>()
                .join(",")
        })
        .unwrap_or_default()
}

fn must_see(
    results: &mut Vec<(bool, String)>,
    s: &mut Session,
    name: &str,
    sel: &str,
    msg: &str,
) -> io::Result<()> {
    let r = s.measure(name, sel)?;
    let good = r["ok"].as_bool().unwrap_or(false);
    check(
        results,
        good,
        format!("{msg}{}", if good { String::new() } else { format!(" ({})", r["why"].as_str().unwrap_or("")) }),
    );
    Ok(())
}

const JS_PV_READY: &str = "() => window.__pv !== undefined";

pub fn handles(command: &str) -> bool {
    command == "test-slides-people-tiers-browser"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(invalid(format!("unexpected argument: {other}"))),
        }
    }
    let shell = approve(root)?;
    let scratch = Scratch::new("slides-people-tiers")?;
    let file_path = scratch.path().join("tiers.bento.html");
    fs::write(&file_path, &shell)?;
    let file_url = reqwest::Url::from_file_path(&file_path)
        .map_err(|_| invalid("cannot form the tiers shell file URL"))?
        .to_string();

    let hostile78_src = "Unconfirmed-".repeat(6);
    let hostile78 = format!("Ulla {}", &hostile78_src[..hostile78_src.len().min(73)]);
    let fdfd = "\u{FDFD}".repeat(30);
    let names = Names { hostile78, fdfd: fdfd.clone(), rtl80: utf16_slice(
        &format!(
            "{}{}",
            "\u{05E8}\u{05D7}\u{05DC} ",
            "\u{202E}\u{2800}\u{FDFD}\u{05E9}\u{05DC}\u{05D5}\u{05DD} ".repeat(20)
        ),
        110,
    ) };

    let browser = Browser::launch()?;
    let mut results: Vec<(bool, String)> = vec![];
    let mut sockets = 0usize;

    // ---- 1. kill switch unset, agent present, owner, desktop ----
    h("1. owner, desktop, identity tiers on");
    {
        let mut s = open_session(
            &browser,
            &file_url,
            Opts {
                agent: true,
                ..Opts::default()
            },
        )?;
        check(&mut results, s.ev(JS_INFO, Value::Null)?["v"] == 2 && s.ev(JS_INFO, Value::Null)?["hasPriv"] == true,
            "the fresh deck is a v2 owner copy");
        s.seat(&[
            peer("rig-plain", "Alice", "plain", true, "proven", None),
            peer("rig-native", "Nate", "native", true, "proven", None),
            peer("rig-incident", "Ivy", "incident", true, "proven", None),
            peer("rig-signout", "Sam", "signout", true, "proven", None),
            peer("rig-unconf", "Ulla", "unconf", true, "proven", None),
            peer("rig-legacy", "Leo", "legacy", true, "proven", None),
            peer("rig-qualvia", "Quinn", "qualvia", true, "proven", None),
            peer("rig-borrow", "Eve", "borrowed", true, "forged", None),
            peer("rig-longname", "Bart", "longname", true, "proven", None),
            peer("rig-tickname", "Vic", "tickname", true, "proven", None),
            peer("rig-sqrt", "Mal \u{221A} via id.bento.page", "none", false, "none", None),
            peer("rig-legchanged", "Lena", "legchanged", true, "proven", None),
            peer("rig-rtl", "Rhea", "rtl", true, "proven", None),
            peer("rig-idonly", "Iris", "idonly", false, "proven", None),
            peer("rig-reader", "Rita", "reader", false, "proven", Some("viewer")),
            peer("rig-label", "Lou", "label", true, "proven", None),
            peer("rig-deleted", "Dee", "deleted", true, "proven", None),
        ], &names)?;
        let rs = s.rows()?;
        let a = by_text(&rs, "Alice Real");
        check(&mut results, a.is_some_and(|x| x["state"] == "verified" && x["mark"] == "\u{2713} via id.bento.page"),
            "kill switch unset, agent present: a complete answer shows \"\u{2713} via id.bento.page\"");
        check(&mut results, a.is_some_and(|x| tag_names(x) == "passkey,new"),
            "no tier fields: \"(passkey sign-in)\" and \"new account\", the weaker claims");
        check(&mut results, a.is_some_and(|x| x["tags"][0]["text"] == "(passkey sign-in)"
            && x["tags"][0]["tip"].as_str().unwrap_or("").contains("passkey only")),
            "the passkey tag says \"(passkey sign-in)\", its tooltip explains it");
        check(&mut results, a.is_some_and(|x| x["tags"][1]["text"] == "new account"
            && x["tags"][1]["tip"].as_str().unwrap_or("").contains("14 days")),
            "the new-account tag says \"new account\", its tooltip names 14 days");

        let n = by_text(&rs, "Nate Native");
        let changed = s.fmt_day(Date::now() - 2 * DAY)?;
        check(&mut results, n.is_some_and(|x| x["state"] == "verified"
            && x["tags"].as_array().is_some_and(|t| t.len() == 1) && x["tags"][0]["tag"] == "changed"),
            "native, old account: no passkey or new-account tag, one change tag");
        check(&mut results, n.is_some_and(|x| x["tags"][0]["text"] == format!("account changed on {changed}")),
            format!("the change tag reads \"account changed on {changed}\""));

        let u = by_text(&rs, "Ulla");
        let lapsed = s.fmt_day(Date::now() - 40 * DAY)?;
        check(&mut results, u.is_some_and(|x| x["state"] == "verified" && x["mark"] == "\u{2713} via id.bento.page"),
            "unconfirmedSince: the \u{2713} stays (the sign-in is verified)");
        check(&mut results, u.is_some_and(|x| tag_names(x) == "unconfirmed,passkey"),
            "unconfirmedSince: the unconfirmed tag comes first, beside the \u{2713}");
        check(&mut results, u.is_some_and(|x| x["tags"][0]["text"] == format!("unconfirmed since {lapsed}")
            && x["tags"][0]["tip"].as_str().unwrap_or("").contains("hasn\u{2019}t been confirmed since")),
            format!("the tag reads \"unconfirmed since {lapsed}\", its tooltip says the address may no longer reach them"));

        let leo = starts(&rs, "Leo");
        check(&mut results, leo.is_some_and(|x| x["state"] == "failed"
            && x["mark"] == "couldn\u{2019}t check" && !text(x).contains("\u{2713}")),
            "six fields only (what a relay that copies the original six delivers): \"couldn\u{2019}t check\", no \u{2713}");
        check(&mut results, leo.is_some_and(|x| x["tip"].as_str().unwrap_or("").contains("app this file is open in")),
            "its tooltip says the app did not pass everything on");
        check(&mut results, leo.is_some_and(|x| text(x).starts_with("Leo") && !text(x).contains("Legacy")),
            "six fields only: the typed name stays; the agent's name is not shown");
        let lena = by_text(&rs, "Lena Legacy");
        check(&mut results, lena.is_some_and(|x| x["state"] == "changed" && x["mark"] == "\u{26A0} changed"
            && !text(x).contains("\u{2713}")),
            "six fields only, changed: true: \"\u{26A0} changed\" all the same, no \u{2713}");

        let ivy_mark = starts(&rs, "Ivy").and_then(|x| x["color"].as_str()).unwrap_or("");
        check(&mut results, u.is_some_and(|x| x["tags"][0]["color"].as_str().unwrap_or("") == ivy_mark
            && x["tags"][0]["color"] != x["tags"][1]["color"]),
            format!("the unconfirmed tag is painted in the warning colour ({}; warning {ivy_mark}, passkey tag {})",
                u.and_then(|x| x["tags"][0]["color"].as_str()).unwrap_or(""),
                u.and_then(|x| x["tags"][1]["color"].as_str()).unwrap_or("")));
        let rhea = starts(&rs, "\u{05E8}\u{05D7}\u{05DC}");
        check(&mut results, rhea.is_some_and(|x| x["state"] == "verified" && tag_names(x) == "unconfirmed,passkey"
            && !text(x).contains('\u{202E}') && !text(x).contains('\u{2800}')),
            "a right-to-left 80-character name: verified, its tags in order, the RLO and Braille blanks stripped");
        let quinn = starts(&rs, "Quinn");
        check(&mut results, quinn.is_some_and(|x| x["state"] == "failed" && !text(x).contains("\u{2713}")),
            "a qualifier inside vouchedBy: \"couldn\u{2019}t check\", no \u{2713}");

        let ivy = starts(&rs, "Ivy");
        check(&mut results, ivy.is_some_and(|x| x["state"] == "revoked"
            && x["mark"] == "this sign-in was revoked" && !text(x).contains("\u{2713}")),
            "incident: \"this sign-in was revoked\", no \u{2713}, the typed name kept");
        check(&mut results, ivy.is_some_and(|x| x["flag"].as_str().unwrap_or("").contains("security incident")),
            "incident: the owner sees the \"!\" flag naming the incident");
        check(&mut results, ivy.is_some_and(|x| x["flagBeforeKick"] == true),
            "incident: the flag sits beside the \u{2715} remove control");
        let sam = starts(&rs, "Sam");
        check(&mut results, sam.is_some_and(|x| x["state"] == "revoked"
            && !text(x).contains("\u{2713}") && x["flag"] == Value::Null),
            "signed out everywhere: revoked, no \u{2713}, no incident flag");
        check(&mut results, sam.is_some_and(|x| x["mark"] == "this sign-in was revoked"),
            format!("signed out everywhere: \"this sign-in was revoked\" ({})",
                sam.and_then(|x| x["mark"].as_str()).unwrap_or("")));
        let dee = starts(&rs, "Dee");
        check(&mut results, dee.is_some_and(|x| x["state"] == "revoked" && x["mark"] == "account deleted"
            && !text(x).contains("\u{2713}") && x["flag"] == Value::Null
            && x["color"].as_str().unwrap_or("") == ivy_mark),
            format!("revoked 'deleted' (the agent's own account): \"account deleted\", no \u{2713}, no flag, the warning colour ({})",
                dee.and_then(|x| x["mark"].as_str()).unwrap_or("")));

        let eve = starts(&rs, "Eve");
        let calls = s.ev(JS_CALLS, Value::Null)?;
        let eve_pub = s.ev(JS_BORROW_PUB, Value::Null)?;
        let alice_pub = s.ev(JS_PLAIN_PUB, Value::Null)?;
        check(&mut results, eve.is_some_and(|x| x["state"] == "unproven"
            && x["mark"] == "not verified" && !text(x).contains("\u{2713}")),
            "unproven: an identity named with a possession proof another key signed shows \"not verified\" (unproven), no \u{2713}");
        check(&mut results, eve.is_some_and(|x| x["tip"].as_str().unwrap_or("").contains("can\u{2019}t be checked yet")),
            "unproven: its tooltip says the key cannot be checked yet");
        check(&mut results, !calls.as_array().is_some_and(|c| c.contains(&eve_pub)),
            "unproven: the agent is never asked about an identity the peer did not prove");
        check(&mut results, calls.as_array().is_some_and(|c| c.contains(&alice_pub)),
            "positive control: the agent IS asked about a proven identity");
        check(&mut results, rs.iter().all(|r| r["state"] != Value::Null),
            "every row is decorated (none left plain)");

        let lou = by_text(&rs, "alice.chain@example.com");
        check(&mut results, lou.is_some_and(|x| x["state"] == "verified" && !text(x).contains("Mallory")),
            "the verified name is the address from the chain; the device label \"Mallory\" is never shown");
        check(&mut results, rs.iter().all(|r| !text(r).contains("Label ")),
            "no row shows an answer's `name` (every one holds a label)");

        let iris = by_text(&rs, "iris@example.com");
        let iris_row = s.ev(JS_IRIS_ROW, Value::Null)?;
        check(&mut results, iris.is_some_and(|x| x["state"] == "verified"),
            "a proven identity with an unproven member key: the \u{2713} is shown");
        check(&mut results, iris_row["kick"] == false && iris_row["unproven"] == true,
            "the same row: no \u{2715} remove control, only the \"?\" of a claimed member key (a \u{2713} is not membership)");
        check(&mut results, iris.is_some_and(|x| x["where"].as_str().unwrap_or("").contains("Editor (unconfirmed)")),
            format!("the same row: the role she claims reads \"Editor (unconfirmed)\" beside the \u{2713} ({})",
                iris.and_then(|x| x["where"].as_str()).unwrap_or("")));
        let alice = by_text(&rs, "Alice Real");
        check(&mut results, alice.is_some_and(|x| x["where"].as_str().unwrap_or("").starts_with("Editor")
            && !x["where"].as_str().unwrap_or("").contains("unconfirmed")),
            format!("positive control: a proven member key shows its role plainly ({})",
                alice.and_then(|x| x["where"].as_str()).unwrap_or("")));
        let rita = by_text(&rs, "rita@example.com");
        let rita_row = s.ev(JS_RITA_ROW, Value::Null)?;
        check(&mut results, rita.is_some_and(|x| x["state"] == "verified" && x["mark"] == "\u{2713} via id.bento.page"),
            "a reader with a proven identity: the \u{2713} is shown (readers see and are seen)");
        check(&mut results, rita_row["where"].as_str().unwrap_or("").contains("Viewer") && rita_row["kick"] == false,
            "the reader keeps its \"Viewer\" role and gets no remove control");
        check(&mut results, s.ev(JS_WHOAMI, Value::Null)? == 1,
            "our own identity: whoami asked exactly once in this open, once live");

        let state_of = |s: &mut Session| -> io::Result<Vec<Value>> {
            Ok(s.rows()?.iter().map(|r| r["state"].clone()).collect())
        };
        let base = state_of(&mut s)?;
        let last_actor = s.ev(JS_LAST_ACTOR, Value::Null)?;
        let mut flips = vec![];
        for i in 0..6 {
            s.ev(JS_REBEAT2, Value::Null)?;
            thread::sleep(Duration::from_millis(if i % 2 == 1 { 60 } else { 700 }));
            let now = state_of(&mut s)?;
            flips.push(if now.len() == base.len() {
                now.iter().zip(&base).filter(|(a, b)| a != b).count() as isize
            } else {
                -1isize
            });
        }
        check(&mut results, base.iter().filter(|x| **x == "verified").count() >= 8
            && flips.iter().all(|x| *x == 0),
            format!("re-beats: no row changes state at 60 ms or 700 ms after a re-beat, the last to beat ({last_actor}) included (rows changed per beat: {})",
                flips.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(",")));

        let bart_name = s.ev(JS_LONG_NAME, Value::Null)?;
        check(&mut results, bart_name["long"] == true,
            "control: the 80-character name really is cut by its own ellipsis");
        let mal = starts(&rs, "Mal");
        check(&mut results, mal.is_some_and(|x| x["state"] == "unproven"
            && !text(x).contains('\u{221A}') && !text(x).contains('\u{2713}')),
            "a typed \"\u{221A}\" is stripped from the name");
        let vic = by_text(&rs, "Vic");
        check(&mut results, vic.is_some_and(|x| x["state"] == "verified"
            && !text(x).split("\u{2713} via").next().unwrap_or("").contains('\u{2713}')
            && text(x).contains("Vic via bigcorp.com")),
            "a verified account named \"Vic \u{2713} via bigcorp.com\" loses its tick; only the real mark has one");

        for w in [1440u32, 1000, 760] {
            if w != 1440 {
                s.close_panel()?;
                s.page.command("Emulation.setDeviceMetricsOverride",
                    json!({"width":w,"height":900,"deviceScaleFactor":1,"mobile":false}))?;
                thread::sleep(Duration::from_millis(300));
                s.ensure_open()?;
                thread::sleep(Duration::from_millis(300));
            }
            must_see(&mut results, &mut s, "Bartholomew", ".vouch", &format!("{w}px, a long name: the \u{2713} mark is fully visible"))?;
            must_see(&mut results, &mut s, "Bartholomew", ".vouch-tag[data-tag=\"passkey\"]", &format!("{w}px, a long name: \"(passkey sign-in)\" is fully visible"))?;
            must_see(&mut results, &mut s, "Bartholomew", ".vouch-tag[data-tag=\"new\"]", &format!("{w}px, a long name: \"new account\" is fully visible"))?;
            must_see(&mut results, &mut s, "Nate Native", ".vouch-tag[data-tag=\"changed\"]", &format!("{w}px, \"account changed on <date>\" is fully visible"))?;
            must_see(&mut results, &mut s, "Ulla", ".vouch", &format!("{w}px, a 78-character name: its \u{2713} is fully visible"))?;
            must_see(&mut results, &mut s, "Ulla", ".vouch-tag[data-tag=\"unconfirmed\"]", &format!("{w}px, a 78-character name: \"unconfirmed since <date>\" is fully visible"))?;
            must_see(&mut results, &mut s, "Leo", ".vouch", &format!("{w}px, \"couldn\u{2019}t check\" is fully visible"))?;
            must_see(&mut results, &mut s, "Mal", ".vouch", &format!("{w}px, a typed name reading \"\u{221A} via id.bento.page\": \"not verified\" is fully visible"))?;
            must_see(&mut results, &mut s, "Ivy", ".vouch", &format!("{w}px, revoked: \"this sign-in was revoked\" is fully visible"))?;
            must_see(&mut results, &mut s, "Vic", ".vouch", &format!("{w}px, that account's real \"\u{2713} via id.bento.page\" is fully visible"))?;
            must_see(&mut results, &mut s, "\u{05E8}\u{05D7}\u{05DC}", ".vouch", &format!("{w}px, a right-to-left 80-character name: its \u{2713} is fully visible"))?;
            must_see(&mut results, &mut s, "\u{05E8}\u{05D7}\u{05DC}", ".vouch-tag[data-tag=\"unconfirmed\"]", &format!("{w}px, a right-to-left 80-character name: \"unconfirmed since <date>\" is fully visible"))?;
            must_see(&mut results, &mut s, "Lena", ".vouch", &format!("{w}px, \"\u{26A0} changed\" without the marker is fully visible"))?;
        }
        s.page.command("Emulation.setDeviceMetricsOverride",
            json!({"width":1440,"height":900,"deviceScaleFactor":1,"mobile":false}))?;
        s.close_panel()?;
        s.ensure_open()?;
        thread::sleep(Duration::from_millis(200));
        let cached_rows = s.rows()?;
        let ivy_cached = starts(&cached_rows, "Ivy");
        check(&mut results, ivy_cached.is_some_and(|x| x["flag"].as_str().is_some() && x["flagBeforeKick"] == true),
            "reopened from the cache: the incident flag still sits beside \u{2715}");

        s.close_panel()?;
        s.ev(JS_DELETE_PRIV, Value::Null)?;
        s.ensure_open()?;
        thread::sleep(Duration::from_millis(300));
        let rs = s.rows()?;
        let ivy2 = starts(&rs, "Ivy");
        check(&mut results, ivy2.is_some_and(|x| x["state"] == "revoked" && x["flag"] == Value::Null),
            "not the owner: revoked is shown, the owner flag is not");
        let iris2 = by_text(&rs, "iris@example.com");
        check(&mut results, iris2.is_some_and(|x| x["state"] == "verified"
            && x["where"].as_str().unwrap_or("").contains("Editor (unconfirmed)")),
            format!("not the owner: a \u{2713} beside a role nobody proved reads \"Editor (unconfirmed)\" ({})",
                iris2.and_then(|x| x["where"].as_str()).unwrap_or("")));
        let rita2 = by_text(&rs, "rita@example.com");
        check(&mut results, rita2.is_some_and(|x| x["where"].as_str().unwrap_or("").contains("Viewer (unconfirmed)")),
            "not the owner: a reader with no member key reads \"Viewer (unconfirmed)\"");
        check(&mut results, s.errors.is_empty(),
            format!("no page errors{}", if s.errors.is_empty() { "".into() } else { format!(": {}", s.errors[0]) }));
        sockets += s.socket_count()?;
        s.page.command("Page.close", json!({}))?;
        drop(s);
    }

    // ---- 1b. a proof that stops proving, and a fork ----
    h("1b. proof stops proving, and a fork");
    {
        let mut s = open_session(&browser, &file_url, Opts { agent: true, ..Opts::default() })?;
        s.seat(&[
            peer("rig-gus", "Gus", "gus", true, "proven", None),
            peer("rig-f1", "Fiona", "fork1", true, "proven", None),
        ], &names)?;
        let rs = s.rows()?;
        check(&mut results, by_text(&rs, "gus@example.com").is_some_and(|x| x["state"] == "verified")
            && by_text(&rs, "fiona@example.com").is_some_and(|x| x["state"] == "verified"),
            "positive control: two proven identities, both \u{2713}");
        s.ev(JS_BREAK_GUS, Value::Null)?;
        s.ev(JS_START_STREAM, Value::Null)?;
        thread::sleep(Duration::from_millis(300));
        let mut streamed = vec![];
        for _ in 0..15 {
            let state = s.rows()?.iter()
                .find(|r| text(r).starts_with("Gus") || text(r).contains("gus@example.com"))
                .and_then(|r| r["state"].as_str().map(str::to_string))
                .unwrap_or("missing".into());
            streamed.push(state);
            thread::sleep(Duration::from_millis(100));
        }
        s.ev(JS_STOP_STREAM, Value::Null)?;
        check(&mut results, streamed.iter().all(|x| x == "unproven"),
            format!("beats every 100 ms after Gus stops proving: \"not verified\" from 300 ms on, every rebuild ({})", streamed.join(",")));
        thread::sleep(Duration::from_millis(600));
        let rs = s.rows()?;
        let gus = starts(&rs, "Gus");
        check(&mut results, gus.is_some_and(|x| x["state"] == "unproven" && !text(x).contains("\u{2713}")),
            "a peer whose later beat does not prove its identity: \"not verified\", the \u{2713} gone");
        let f1 = s.ev(JS_F1_PUB, Value::Null)?;
        let before = s.ev(JS_ASKED, f1.clone())?.as_u64().unwrap_or(0);
        s.ev(JS_ANSWER_NULL, f1.clone())?;
        s.seat(&[peer("rig-f2", "Fern", "forked", true, "proven", None)], &names)?;
        thread::sleep(Duration::from_millis(800));
        let rs = s.rows()?;
        let fiona = starts(&rs, "Fiona");
        let fern = starts(&rs, "Fern");
        check(&mut results, fiona.is_some_and(|x| x["state"] == "unverified"
            && x["mark"] == "not verified" && !text(x).contains("\u{2713}")),
            "fork: once a second device of the account arrives, the first one's cached \u{2713} is dropped and the resolver's null reads \"not verified\"");
        check(&mut results, fern.is_some_and(|x| x["state"] == "unverified" && !text(x).contains("\u{2713}")),
            "fork: the second device reads \"not verified\" too (null, never a \u{2713})");
        check(&mut results, s.ev(JS_ASKED, f1)?.as_u64().unwrap_or(0) > before,
            "fork: the first device was asked again (its answer was not served from the cache)");
        check(&mut results, fiona.is_some_and(|x| x["tip"].as_str().unwrap_or("").contains("Nothing vouches")),
            "fork/null: its tooltip says nothing vouches for the name");
        check(&mut results, s.errors.is_empty(),
            format!("1b: no page errors{}", if s.errors.is_empty() { "".into() } else { format!(": {}", s.errors[0]) }));
        sockets += s.socket_count()?;
        s.page.command("Page.close", json!({}))?;
        drop(s);
    }

    // ---- 1c. our own consent declined ----
    h("1c. our own consent declined");
    {
        let mut s = open_session(&browser, &file_url,
            Opts { agent: true, declined: true, ..Opts::default() })?;
        s.seat(&[
            peer("rig-plain", "Alice", "plain", true, "proven", None),
            peer("rig-borrow", "Eve", "borrowed", true, "forged", None),
        ], &names)?;
        let rs = s.rows()?;
        let al = starts(&rs, "Alice");
        check(&mut results, s.ev(JS_WHOAMI2, Value::Null)? == 1,
            "declined: whoami was asked once (and said no)");
        check(&mut results, al.is_some_and(|x| x["state"] == "failed"
            && x["mark"] == "couldn\u{2019}t check" && !text(x).contains("\u{2713}")),
            "declined: a proven peer reads \"couldn\u{2019}t check\", never \"not verified\" (a null now would mean nothing)");
        check(&mut results, al.is_some_and(|x| x["tip"].as_str().unwrap_or("").contains("haven\u{2019}t chosen to use your own identity")),
            "declined: its tooltip says your own identity is not in use in this file");
        check(&mut results, starts(&rs, "Eve").is_some_and(|x| x["state"] == "unproven"),
            "declined: an unproven peer is still \"not verified\" (unproven)");
        check(&mut results, s.ev(JS_CALLS_LEN, Value::Null)? == 0,
            "declined: the agent is asked about nobody (0 resolve calls)");
        check(&mut results, s.errors.is_empty(),
            format!("1c: no page errors{}", if s.errors.is_empty() { "".into() } else { format!(": {}", s.errors[0]) }));
        sockets += s.socket_count()?;
        s.page.command("Page.close", json!({}))?;
        drop(s);
    }

    // ---- 2. phone widths ----
    h("2. phone widths");
    for vp in [(390u32, 844u32), (320, 568)] {
        let mut s = open_session(&browser, &file_url,
            Opts { agent: true, width: vp.0, height: vp.1, ..Opts::default() })?;
        s.seat(&[
            peer("rig-fdfd", "Fay", "fdfd", true, "proven", None),
            peer("rig-unconf", "Ulla", "unconf", true, "proven", None),
            peer("rig-incident", "Ivy", "incident", true, "proven", None),
            peer("rig-plain", "Alice", "plain", true, "proven", None),
            peer("rig-native", "Nate", "native", true, "proven", None),
            peer("rig-legacy", "Leo", "legacy", true, "proven", None),
        ], &names)?;
        let where_ = s.ev(JS_WHERE, Value::Null)?;
        check(&mut results, where_["fold"] == true && where_["inMore"] == true,
            format!("{}px: the bar is folded and Share sits inside \u{22EF} (the phone chrome under test)", vp.0));
        let pop = where_["pop"].clone();
        check(&mut results, pop["left"].as_f64().unwrap_or(-1.0) >= -0.5
            && pop["right"].as_f64().unwrap_or(1e9) <= vp.0 as f64 + 0.5,
            format!("{}px: the share popover is inside the screen ({}..{})", vp.0,
                pop["left"].as_f64().unwrap_or(0.0).round() as i64,
                pop["right"].as_f64().unwrap_or(0.0).round() as i64));
        let rs = s.rows()?;
        check(&mut results, by_text(&rs, "Alice Real").is_some_and(|x| x["state"] == "verified"),
            format!("{}px: positive control, a complete answer is verified", vp.0));
        must_see(&mut results, &mut s, &fdfd, ".vouch", &format!("{}px, a name of 30 U+FDFD: its \u{2713} is on screen and hit", vp.0))?;
        must_see(&mut results, &mut s, &fdfd, ".vouch-tag[data-tag=\"unconfirmed\"]", &format!("{}px, a name of 30 U+FDFD: \"unconfirmed since <date>\" is on screen and hit", vp.0))?;
        must_see(&mut results, &mut s, &fdfd, ".vouch-tag[data-tag=\"passkey\"]", &format!("{}px, a name of 30 U+FDFD: \"(passkey sign-in)\" is on screen and hit", vp.0))?;
        must_see(&mut results, &mut s, "Ulla", ".vouch", &format!("{}px, a 78-character name: its \u{2713} is on screen and hit", vp.0))?;
        must_see(&mut results, &mut s, "Ulla", ".vouch-tag[data-tag=\"unconfirmed\"]", &format!("{}px, a 78-character name: \"unconfirmed since <date>\" is on screen and hit", vp.0))?;
        must_see(&mut results, &mut s, "Ivy", ".vouch", &format!("{}px, revoked: \"this sign-in was revoked\" is on screen and hit", vp.0))?;
        must_see(&mut results, &mut s, "Alice Real", ".vouch-tag[data-tag=\"new\"]", &format!("{}px: \"new account\" is on screen and hit", vp.0))?;
        must_see(&mut results, &mut s, "Nate Native", ".vouch-tag[data-tag=\"changed\"]", &format!("{}px: \"account changed on <date>\" is on screen and hit", vp.0))?;
        must_see(&mut results, &mut s, "Leo", ".vouch", &format!("{}px: \"couldn\u{2019}t check\" is on screen and hit", vp.0))?;
        check(&mut results, s.errors.is_empty(),
            format!("{}px: no page errors{}", vp.0, if s.errors.is_empty() { "".into() } else { format!(": {}", s.errors[0]) }));
        sockets += s.socket_count()?;
        s.page.command("Page.close", json!({}))?;
        drop(s);
    }

    // ---- 3. kill switch 'off', agent present; and the old QA value 'on' ----
    h("3. kill switch off, and the old QA value on");
    let off_html = {
        let mut s = open_session(&browser, &file_url,
            Opts { flag: Some("off"), agent: true, ..Opts::default() })?;
        s.seat(&[peer("rig-plain", "Alice", "plain", true, "proven", None)], &names)?;
        let rs = s.rows()?;
        check(&mut results, rs.len() == 1 && rs[0]["state"] == Value::Null
            && rs[0]["text"] == "Alice" && rs[0]["tags"].as_array().is_some_and(|t| t.is_empty())
            && rs[0]["vouched"] == false,
            "kill switch off: the row is unchanged");
        check(&mut results, s.ev(JS_CALLS_LEN2, Value::Null)? == 0,
            "kill switch off: the agent is never asked (0 resolve calls)");
        check(&mut results, s.ev(JS_DESC, Value::Null)? == 0,
            "kill switch off: the agent global is never even read (0 descriptor reads)");
        check(&mut results, s.ev(JS_WHOAMI3, Value::Null)? == 0,
            "kill switch off: our own identity is never asked for (0 whoami)");
        let html = s.peers_html()?;
        sockets += s.socket_count()?;
        s.page.command("Page.close", json!({}))?;
        drop(s);
        html
    };
    {
        let mut s = open_session(&browser, &file_url,
            Opts { flag: Some("on"), agent: true, ..Opts::default() })?;
        s.seat(&[peer("rig-plain", "Alice", "plain", true, "proven", None)], &names)?;
        check(&mut results, s.rows()?.first().is_some_and(|x| x["state"] == "verified"),
            "the old QA value \"on\" still shows the tiers");
        sockets += s.socket_count()?;
        s.page.command("Page.close", json!({}))?;
        drop(s);
    }

    // ---- 4. kill switch unset, NO agent ----
    h("4. no agent on the host");
    {
        let mut s = open_session(&browser, &file_url, Opts::default())?;
        s.seat(&[peer("rig-plain", "Alice", "plain", true, "proven", None)], &names)?;
        let rs = s.rows()?;
        check(&mut results, rs.len() == 1 && rs[0]["state"] == Value::Null
            && rs[0]["text"] == "Alice" && rs[0]["tags"].as_array().is_some_and(|t| t.is_empty())
            && rs[0]["vouched"] == false,
            "no agent: the row is unchanged");
        check(&mut results, s.ev(JS_VOUCH_NODES, Value::Null)? == 0,
            "no agent: 0 vouch nodes anywhere");
        let html = s.peers_html()?;
        check(&mut results, !html.is_empty() && html == off_html,
            "no agent: the People list HTML is identical to the kill-switch run (fingerprints normalised)");
        check(&mut results, s.ev(JS_DESC2, Value::Null)?.as_u64().unwrap_or(0) > 0,
            "positive control: with the kill switch unset the panel DID look for an agent");
        check(&mut results, s.errors.is_empty(),
            format!("no agent: no page errors{}", if s.errors.is_empty() { "".into() } else { format!(": {}", s.errors[0]) }));
        sockets += s.socket_count()?;
        s.page.command("Page.close", json!({}))?;
        drop(s);
    }
    println!("  (WebSockets closed by the rig: {sockets})");
    check(&mut results, sockets > 0,
        "positive control: routeWebSocket closed at least one socket");

    let failures = results.iter().filter(|(ok, _)| !*ok).count();
    if machine {
        println!("{}", json!({"checks":results.len(),"failures":failures}));
    } else {
        println!("\n{}/{} checks passed", results.len() - failures, results.len());
    }
    if failures > 0 {
        return Err(invalid(format!("slides people-tiers native rig: {failures} checks failed")));
    }
    Ok(())
}

/// Milliseconds since the Unix epoch for the rig's date labels.
struct Date;
impl Date {
    fn now() -> i64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(invalid)
            .unwrap_or_default()
            .as_millis() as i64
    }
}
