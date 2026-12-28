// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native counterpart of the Android legacy-origin inspector rig.
//! Extracts the shipped `INSPECTOR_HTML` script from `DocumentOrigin.kt` and
//! runs it in a real Chrome realm against the same cursor-only fake IndexedDB
//! and localStorage origin, proving attribution and fail-closed refusals.
use crate::{browser::Browser, type_i18n::pin};
use serde_json::json;
use std::{fs, io, path::Path};

const SOURCE: &str = "scripts/test-home-inspector.mjs";
const PIN: &str = "a21f02eecee8f070bc8215a396c6af438215badebd5fde1a6f5427617c56252c";
const ORACLE: &str = "home/android/app/src/main/java/page/bento/home/DocumentOrigin.kt";
const ORACLE_PIN: &str = "30cf0ddd1f2a535de76ea6d04286010b80e327088e355e818968053c3fe664d2";
const ORIGIN: &str = "http://127.0.0.1:9/";

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}

fn inspector_script(kt: &str) -> io::Result<String> {
    let marker = "val INSPECTOR_HTML = \"\"\"";
    let start = kt
        .find(marker)
        .ok_or_else(|| invalid("INSPECTOR_HTML marker is missing"))?
        + marker.len();
    let html = &kt[start..];
    let open = html
        .find("<script>")
        .ok_or_else(|| invalid("INSPECTOR_HTML script open is missing"))?
        + "<script>".len();
    let close = html
        .find(concat!("</scr", "ipt>"))
        .ok_or_else(|| invalid("INSPECTOR_HTML script close is missing"))?;
    if open > close {
        return Err(invalid("INSPECTOR_HTML script boundaries are inverted"));
    }
    Ok(html[open..close].replace("${'$'}", "$"))
}

fn init_script(script: &str) -> io::Result<String> {
    let source = serde_json::to_string(script).map_err(invalid)?;
    Ok(format!(
        r#"window.__homeInspector = (() => {{
  const SRC = {source};
  function origin({{ dbs = {{}}, local = {{}}, noList = false }} = {{}}) {{
    const opened = []
    const later = (fn) => setTimeout(fn, 0)
    const request = (result) => {{ const r = {{}}; later(() => {{ r.result = typeof result === 'function' ? result() : result; r.onsuccess && r.onsuccess() }}); return r }}
    const cursorOver = (keys) => {{
      const r = {{}}; let i = 0
      const step = () => later(() => {{
        r.result = i < keys.length ? {{ primaryKey: keys[i][0], key: keys[i][1], continue: () => {{ i++; step() }} }} : null
        r.onsuccess && r.onsuccess()
      }})
      step(); return r
    }}
    const indexedDB = {{
      open(name) {{
        opened.push(name)
        if (!dbs[name]) throw new Error(`opened a database that was not listed: ${{name}}`)
        const stores = dbs[name]
        return request({{
          objectStoreNames: Object.keys(stores),
          transaction: (st) => ({{ objectStore: () => {{
            const s = stores[st]; const recs = s.records || []
            return {{
              indexNames: {{ contains: (n) => !!(s.indexes || {{}})[n] }},
              openKeyCursor: () => cursorOver(recs.map(([k]) => [k, k])),
              count: () => request(recs.length),
              index: (n) => ({{ openKeyCursor: () => cursorOver(recs.map(([k, v]) => [k, v[s.indexes[n]]]).sort((a, b) => String(a[1]).localeCompare(String(b[1])))) }})
            }}
          }} }}),
          close() {{}}
        }})
      }}
    }}
    if (!noList) indexedDB.databases = async () => Object.keys(dbs).map((name) => ({{ name, version: 1 }}))
    const keys = Object.keys(local)
    const localStorage = {{ get length() {{ return keys.length }}, key: (i) => keys[i] }}
    return {{ indexedDB, localStorage, opened }}
  }}
  async function inspect(spec) {{
    const env = origin(spec)
    let report = null
    const __bentoInspect = {{ postMessage: (s) => {{ report = JSON.parse(s) }} }}
    new Function('indexedDB', 'localStorage', '__bentoInspect', SRC)(env.indexedDB, env.localStorage, __bentoInspect)
    for (let i = 0; i < 200 && !report; i++) await new Promise((r) => setTimeout(r, 1))
    return {{ ...report, docIds: (report?.docIds || []).sort(), opened: env.opened }}
  }}
  return {{ SRC, inspect }};
}})();"#
    ))
}

const CASES: &str = r#"(async () => {
  const { inspect } = window.__homeInspector;
  const out = [];
  const ok = (c, m) => out.push({ ok: !!c, msg: m });
  let r = await inspect({});
  ok(r.docIds.length === 0 && r.unattributed === false, 'an empty origin: nothing owned, nothing unattributable (adoptable)');
  for (const [app, id] of [['slides', A], ['spaces', S], ['dash', D], ['type', A]]) {
    r = await inspect({ dbs: { ['bento-' + app + '-autosave']: autosave(id) } });
    ok(JSON.stringify(r.docIds) === JSON.stringify([id]) && r.unattributed === false,
       'bento-' + app + '-autosave: its records are attributed to ' + id.slice(0, 12));
  }
  r = await inspect({ dbs: { 'bento-autosave': autosave(A) } });
  ok(JSON.stringify(r.docIds) === JSON.stringify([A]), 'the legacy shared bento-autosave is attributed too');
  r = await inspect({ dbs: { 'bento-slides-autosave': { recovery: { records: [] }, versions: { records: [[1, { docId: B }]], indexes: { docId: 'docId' } } } } });
  ok(r.docIds.includes(B), 'a version record alone (no recovery copy) still names its owner, through the docId index');
  r = await inspect({ dbs: { 'bento-handles': { handles: { records: [[A, {}]] } } } });
  ok(JSON.stringify(r.docIds) === JSON.stringify([A]) && r.unattributed === false, 'bento-handles is attributed by its docId keys');
  r = await inspect({ local: { ['bento-member-' + S]: '{}', 'bento-lang': 'en' } });
  ok(JSON.stringify(r.docIds) === JSON.stringify([S]), 'a member key names its document; a viewer preference is not data');
  r = await inspect({ dbs: { 'bento-blobcache': { blobs: { records: [['h1', new Uint8Array(1)]] } } } });
  ok(r.unattributed === true, 'bento-blobcache with records refuses (it caches live-session media in plaintext)');
  r = await inspect({ dbs: { 'bento-blobcache': { blobs: { records: [] } } } });
  ok(r.unattributed === false, 'an EMPTY bento-blobcache does not refuse');
  r = await inspect({ dbs: { 'someone-else': { kv: { records: [['k', 1]] } } } });
  ok(r.unattributed === true, 'an unknown database with records refuses');
  r = await inspect({ dbs: { 'bento-slides-autosave': { extra: { records: [['x', 1]] }, ...autosave(A) } } });
  ok(r.unattributed === true, 'an unexpected store with records inside an autosave database refuses');
  r = await inspect({ dbs: { 'bento-handles': { handles: { records: [[42, {}]] } } } });
  ok(r.unattributed === true, 'a non-string key cannot be attributed, so it refuses');
  r = await inspect({ noList: true, dbs: { 'bento-slides-autosave': autosave(A) } });
  ok(r.unattributed === true && r.opened.length === 0, 'no indexedDB.databases(): unattributable, and nothing is opened');
  r = await inspect({ dbs: { 'bento-slides-autosave': autosave(A, B) } });
  ok(r.docIds.includes(A) && r.docIds.includes(B), 'two documents in one origin are both reported (the host then refuses adoption)');
  r = await inspect({ dbs: { 'bento-slides-autosave': autosave(A) } });
  ok(JSON.stringify(r.opened) === JSON.stringify(['bento-slides-autosave']), 'only listed databases are opened, so looking creates none');
  return out;
})()"#;

pub fn handles(command: &str) -> bool {
    command == "test-home-inspector"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(invalid(format!("unexpected argument: {other}"))),
        }
    }
    for (file, want) in [(SOURCE, PIN), (ORACLE, ORACLE_PIN)] {
        let src = fs::read_to_string(root.join(file))?;
        if pin(&src) != want {
            return Err(invalid(format!(
                "{file} changed; review its body before updating the pin"
            )));
        }
    }
    let script = inspector_script(&fs::read_to_string(root.join(ORACLE))?)?;
    let cursor_only = script.contains("openKeyCursor") && !script.contains("getAll");
    let init = init_script(&script)?;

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
        b"<!doctype html><title>home inspector lab</title>".to_vec(),
    )])?;
    page.command("Page.navigate", json!({"url": ORIGIN}))?;
    page.wait("document.readyState === 'complete' && !!window.__homeInspector")?;

    let mut results: Vec<(bool, String)> = vec![];
    let cursor_msg = "the shipped script reads keys with cursors, never record bodies";
    println!(
        "  {}    {}",
        if cursor_only { "ok  " } else { "FAIL" },
        cursor_msg
    );
    results.push((cursor_only, cursor_msg.into()));

    let cases = format!(
        "(() => {{ const A = '0176ab3a-fd86-4cd6-9d1a-5339e0a3bab4', S = 'doc-k3x9q2ab', D = 'd-4fz8w1qplmz9k2', B = 'doc-zzzzzzzz';\n\
         const autosave = (...owners) => ({{ recovery: {{ records: owners.map((o) => [o, {{ docId: o }}]) }}, versions: {{ records: owners.map((o, i) => [i + 1, {{ docId: o }}]), indexes: {{ docId: 'docId' }} }} }});\n\
         return {CASES}; }})()"
    );
    let report = page.evaluate(&cases)?;
    let items = report
        .as_array()
        .ok_or_else(|| invalid("home inspector harness did not return the check array"))?;
    for item in items {
        let ok = item["ok"].as_bool() == Some(true);
        let message = item["msg"].as_str().unwrap_or("unnamed check");
        println!("  {}    {}", if ok { "ok  " } else { "FAIL" }, message);
        results.push((ok, message.to_string()));
    }
    let passed = results.iter().filter(|(ok, _)| *ok).count();
    println!("\n{passed}/{} checks passed", results.len());
    if machine {
        println!(
            "{}",
            serde_json::json!({
                "command": "test-home-inspector",
                "passed": passed,
                "checks": results.len(),
                "failures": results.len() - passed
            })
        );
    }
    if passed != results.len() {
        return Err(invalid("home inspector checks failed"));
    }
    Ok(())
}
