// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native counterpart of the bento/home launch-handle rig.
//! Runs the real `home/bridge.js` in a Chrome realm against a fake native host
//! that applies the hosts' first-begin rule, checking lazy launchQueue adoption
//! and every refusal / read-only / junk-consumer control.
use crate::{browser::Browser, type_i18n::pin};
use serde_json::json;
use std::{fs, io, path::Path};

const SOURCE: &str = "scripts/test-home-launch.mjs";
const PIN: &str = "6c40b6a5eec2d0706833753a2a3c40828ce5172871e3e931eadd98eb6e3412dd";
const BRIDGE: &str = "home/bridge.js";
const BRIDGE_PIN: &str = "a007bb96f2917804784049f18f6e6e5a8404a7881795ab290077eb262f05d789";
const ORIGIN: &str = "http://127.0.0.1:9/";

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}

fn init_script(bridge: &str) -> io::Result<String> {
    let source = serde_json::to_string(bridge).map_err(invalid)?;
    Ok(format!(
        r#"window.__homeLaunch = (() => {{
  const SRC = {source};
  const OPEN = 'Q3 board.bento.html';
  const tick = () => new Promise((r) => setTimeout(r, 0));
  function page({{ transport = true, refuseFirst = false, nativeLaunchQueue = false, readOnly = false }} = {{}}) {{
    const sent = [], begins = [], writes = [];
    let vended = false, refused = !refuseFirst, n = 0;
    const win = {{ File, Blob, TextDecoder, ArrayBuffer, Promise, setTimeout }};
    if (transport) {{
      win.webkit = {{ messageHandlers: {{ bentoFile: {{ postMessage(m) {{
        sent.push(m.op);
        if (m.op === 'begin') begins.push(m);
        setTimeout(() => {{
          if (m.op === 'begin') {{
            if (!refused) {{ refused = true; return win.__bentoNativeReply(m.id, false, 'no') }}
            if (!vended && !readOnly) {{ vended = true; return win.__bentoNativeReply(m.id, true, OPEN) }}
            if (m.launch) return win.__bentoNativeReply(m.id, false, 'already handed out')
            return win.__bentoNativeReply(m.id, true, `export-${{++n}}.bento.html`)
          }}
          if (m.op === 'write') {{ writes.push(m.name); return win.__bentoNativeReply(m.id, true, null) }}
          win.__bentoNativeReply(m.id, true, '')
        }}, 0)
      }} }} }} }}
    }}
    if (nativeLaunchQueue) Object.defineProperty(win, 'launchQueue',
      {{ configurable: true, get: () => ({{ setConsumer() {{}} }}), set() {{}} }});
    win.window = win;
    new Function('window', 'File', 'Blob', 'TextDecoder', 'ArrayBuffer', 'Promise', 'setTimeout', SRC)(
      win, File, Blob, TextDecoder, ArrayBuffer, Promise, setTimeout);
    return {{ win, sent, writes, begins }};
  }}
  const launch = (win) => new Promise((r) => win.launchQueue.setConsumer((p) => r(p)));
  return {{ tick, page, launch, OPEN }};
}})();"#
    ))
}

const CASES: &str = r#"(async () => {
  const { tick, page, launch, OPEN } = window.__homeLaunch;
  const out = [];
  const ok = (c, m) => out.push({ ok: !!c, msg: m });
  { // 1. an old runtime never asks — nothing changes for it
    const { win, sent } = page();
    await tick(); await tick();
    ok(sent.length === 0, 'a page that never calls setConsumer sends nothing at load');
    const h = await win.showSaveFilePicker({ suggestedName: 'Deck' });
    ok(h.name === OPEN, "an old runtime's first ⌘S still gets the open document, no prompt");
  }
  { // 2. a new runtime gets the open document at boot, and saves go there
    const { win, sent, writes } = page();
    const p = await launch(win);
    ok(p.files.length === 1 && p.files[0].kind === 'file' && p.files[0].name === OPEN,
       'setConsumer delivers one file handle: the open document');
    const w = await p.files[0].createWritable(); await w.write('<html>edited'); await w.close();
    ok(writes[0] === OPEN, 'writing through the launch handle writes the open document');
    const e = await win.showSaveFilePicker({ suggestedName: 'copy' });
    ok(e.name !== OPEN, 'a later picker call is an export, never the open document');
    ok(sent.filter((o) => o === 'begin').length === 2, 'one begin for the launch, one for the export');
  }
  { // 3. a ⌘S that came first is not asked for twice
    const { win, sent } = page();
    const h = await win.showSaveFilePicker({ suggestedName: 'Deck' });
    const p = await launch(win);
    ok(h.name === OPEN && p.files[0].name === OPEN, 'launch after a ⌘S delivers the same open document');
    ok(sent.filter((o) => o === 'begin').length === 1, 'and does not spend a second begin on it');
  }
  { // 4. a refused first begin does not poison the next
    const { win } = page({ refuseFirst: true });
    let got = null;
    win.launchQueue.setConsumer((p) => { got = p });
    await tick(); await tick();
    ok(got === null, 'a refused launch delivers nothing (the page keeps the ⌘S path)');
    const h = await win.showSaveFilePicker({ suggestedName: 'Deck' });
    ok(h.name === OPEN, 'the next begin may still claim the open document');
  }
  { // 5. outside a host the bridge stays out of the way
    const { win } = page({ transport: false });
    ok(win.launchQueue === undefined && win.showSaveFilePicker === undefined,
       'in a plain browser no launchQueue or picker is defined');
  }
  { // 6. a WebView's own launchQueue does not shadow the bridge's
    const { win } = page({ nativeLaunchQueue: true });
    const p = await Promise.race([launch(win), new Promise((r) => setTimeout(() => r(null), 50))]);
    ok(p && p.files[0].name === OPEN, "the bridge's launchQueue replaces a native one that would never deliver");
  }
  { // 7. a document the host cannot write in place (Android read-only grant)
    const { win, begins } = page({ readOnly: true });
    let got = null;
    win.launchQueue.setConsumer((p) => { got = p });
    await tick(); await tick();
    ok(begins[0] && begins[0].launch === true, 'the launch request is marked launch:true');
    ok(got === null, 'a read-only document gets no launch handle, so no export handle posing as its file');
    const h = await win.showSaveFilePicker({ suggestedName: 'Deck' });
    ok(h.name !== OPEN, 'its ⌘S still goes the export route, as before');
  }
  { // 8. junk consumers are ignored rather than thrown on
    const { win, sent } = page();
    let threw = false;
    try { win.launchQueue.setConsumer(null) } catch { threw = true }
    await tick();
    ok(!threw && sent.length === 0, 'setConsumer(non-function) is a no-op and asks nothing');
  }
  return out;
})()"#;

pub fn handles(command: &str) -> bool {
    command == "test-home-launch"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(invalid(format!("unexpected argument: {other}"))),
        }
    }
    for (file, want) in [(SOURCE, PIN), (BRIDGE, BRIDGE_PIN)] {
        let src = fs::read_to_string(root.join(file))?;
        if pin(&src) != want {
            return Err(invalid(format!(
                "{file} changed; review its body before updating the pin"
            )));
        }
    }
    let bridge = fs::read_to_string(root.join(BRIDGE))?;
    let init = init_script(&bridge)?;
    let browser = Browser::launch()?;
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command("Page.bringToFront", json!({}))?;
    page.command(
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source": init}),
    )?;
    page.set_mock_routes(vec![(
        ORIGIN.into(),
        200,
        "text/html; charset=utf-8".into(),
        b"<!doctype html><title>home launch lab</title>".to_vec(),
    )])?;
    page.command("Page.navigate", json!({"url": ORIGIN}))?;
    page.wait("document.readyState === 'complete' && !!window.__homeLaunch")?;
    let report = page.evaluate(CASES)?;
    let items = report
        .as_array()
        .ok_or_else(|| invalid("home launch harness did not return the check array"))?;
    let mut results = vec![];
    for item in items {
        let ok = item["ok"].as_bool() == Some(true);
        let message = item["msg"].as_str().unwrap_or("unnamed check");
        println!("  {}    {}", if ok { "ok" } else { "FAIL" }, message);
        results.push((ok, message.to_string()));
    }
    let passed = results.iter().filter(|(ok, _)| *ok).count();
    println!("\n{passed}/{} checks passed", results.len());
    if machine {
        println!(
            "{}",
            json!({"command":"test-home-launch","passed":passed,"checks":results.len(),"failures":results.len()-passed})
        );
    }
    if passed != results.len() {
        return Err(invalid("home launch checks failed"));
    }
    Ok(())
}
