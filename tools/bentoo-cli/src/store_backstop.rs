// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native counterpart of the plaintext autosave store backstop rig.
//! Runs the erased kernel autosave/save modules in real Chrome against real
//! IndexedDB (no fake-indexeddb shim) over a clean loopback origin.
use crate::{browser::Browser, webext_id::strip::erase};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path};

const SOURCE: &str = "scripts/test-store-backstop.ts";
const PIN: &str = "e6d1cf8ff04f8fa78cadd6e1dff575cf87393792968692c5775403ee6e46438a";
const ORIGIN: &str = "http://127.0.0.1:9/";
const MODULES: [(&str, &str); 8] = [
    (
        "app",
        "6f6afb2172a963200d9eaa7bbf7f81e0d56245f3730f9ea9134d557a6ebdb75d",
    ),
    (
        "autosave",
        "1d44be21c6a25e81e1d77d51c2a24c84348504a19eebb3c1b2ae884b443d34c7",
    ),
    (
        "brand",
        "d42745b86a08c07ef8848945f504d62884b3d8a1d6a166902e57528f2a8f0d86",
    ),
    (
        "docstore",
        "ec77d566ae551c8831164a5296446a74d33f6aa6870f3f3bf58e319d3e33137b",
    ),
    (
        "docstoreport",
        "087367eaed1fd37aee07bb22fbbf8e86197ee52fb48cdda2104d17a9262a6662",
    ),
    (
        "net",
        "7bd2d3121623730f4d2d2284757f365db637219df1d61a41b8fb53e09bb0b22a",
    ),
    (
        "save",
        "e091df8c5df49ad7ecfd1029a7f39a33ae4f41079f9c8720b060f92feb2659ba",
    ),
    (
        "storage",
        "a9032f01240ee24ca2ba968d8373def1dfe30978cd76e5f57c1f0f7de50a0a77",
    ),
];

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}
fn pin(source: &str) -> String {
    format!(
        "{:x}",
        Sha256::digest(source.replace("\r\n", "\n").as_bytes())
    )
}

fn module(root: &Path, name: &str) -> io::Result<Vec<u8>> {
    let file = format!("kernel/src/{name}.ts");
    let source = fs::read_to_string(root.join(&file))?;
    let mut js = erase(&source, &file)?;
    for (dep, _) in MODULES {
        js = js
            .replace(&format!("'./{dep}.ts'"), &format!("'/{dep}.mjs'"))
            .replace(&format!("\"./{dep}.ts\""), &format!("\"/{dep}.mjs\""));
    }
    Ok(js.into_bytes())
}

const HARNESS: &str = r#"(async () => {
  const { configureApp } = await import('/app.mjs');
  const A = await import('/autosave.mjs');
  const S = await import('/save.mjs');
  const out = [];
  const ok = (cond, msg) => out.push({ ok: !!cond, msg });
  configureApp({ appId: 'bento-slides', appName: 'Bento Slides', manifestUrl: 'https://invalid.example/m.json' });
  const kdoc = Uint8Array.from({ length: 32 }, (_, i) => i + 9);
  const docOf = (docId, title) => ({ format: 'bento/slides', docId, title, slides: [] });
  const a = docOf('doc-a', 'ZZ A ZZ'), b = docOf('doc-b', 'ZZ B ZZ');

  ok(!S.isBodySealed(), 'nothing is sealed');
  ok(await A.putRecovery(a), 'putRecovery stores');
  ok((await A.getRecovery('doc-a'))?.title === 'ZZ A ZZ', 'getRecovery offers it');
  await A.addVersion(a);
  ok((await A.listVersions('doc-a')).length === 1, 'addVersion keeps a version, and listVersions offers it');
  await A.putRecovery(b); await A.addVersion(b);

  for (const [label, seal, unseal] of [
    ['the identity seal', () => S.setIdentitySeal(kdoc), () => S.setIdentitySeal(null)],
    ['a password', () => S.setEncryptionPassword('correct horse'), () => S.setEncryptionPassword(null)],
  ]) {
    seal();
    ok(S.isBodySealed(), `${label}: sealed`);
    ok((await A.putRecovery(docOf('doc-a', 'ZZ NEW ZZ'))) === false, `${label}: putRecovery refuses`);
    ok((await A.getRecovery('doc-a')) === null, `${label}: getRecovery offers nothing`);
    await A.addVersion(docOf('doc-a', 'ZZ NEW ZZ'));
    ok((await A.listVersions('doc-a')).length === 0, `${label}: listVersions offers nothing`);
    unseal();
    ok((await A.getRecovery('doc-a'))?.title === 'ZZ A ZZ', `${label}: unsealed again, the refused write never landed`);
    ok((await A.listVersions('doc-a')).length === 1, `${label}: and no version was added while sealed`);
  }

  {
    const n0 = S.storeRefusalCount();
    await A.putRecovery(docOf('doc-c', 'c')); await A.addVersion(docOf('doc-c', 'c'));
    await A.getRecovery('doc-c'); await A.listVersions('doc-c');
    ok(S.storeRefusalCount() === n0, 'unsealed: four store calls, the counter unchanged');
    S.setIdentitySeal(kdoc);
    await A.putRecovery(docOf('doc-c', 'c')); await A.addVersion(docOf('doc-c', 'c'));
    ok(S.storeRefusalCount() === n0 + 2, 'sealed: putRecovery + addVersion raise it by exactly 2');
    await A.getRecovery('doc-c'); await A.listVersions('doc-c');
    ok(S.storeRefusalCount() === n0 + 4, 'sealed: READS count too: getRecovery + listVersions raise it by 2 more');
    await A.clearRecovery('doc-c'); await A.clearVersions('doc-c');
    ok(S.storeRefusalCount() === n0 + 4, 'sealed: the purge is not a refusal (unchanged)');
    S.setIdentitySeal(null);
  }

  S.setIdentitySeal(kdoc);
  await A.clearRecovery('doc-a');
  await A.clearVersions('doc-a');
  S.setIdentitySeal(null);
  ok((await A.getRecovery('doc-a')) === null, 'clearRecovery deleted the plaintext recovery copy while sealed');
  ok((await A.listVersions('doc-a')).length === 0, 'clearVersions deleted the plaintext versions while sealed');
  ok((await A.getRecovery('doc-b'))?.title === 'ZZ B ZZ', "another document's recovery copy survives");
  ok((await A.listVersions('doc-b')).length === 1, "another document's versions survive");

  {
    const LEGACY = 'bento-autosave';
    const names = async () => (await indexedDB.databases()).map((d) => d.name);
    await new Promise((res) => { const q = indexedDB.deleteDatabase(LEGACY); q.onsuccess = q.onerror = q.onblocked = () => res() });
    ok(!(await names()).includes(LEGACY), 'setup: no legacy database in this browser');
    S.setIdentitySeal(kdoc);
    await A.clearRecovery('doc-x'); await A.clearVersions('doc-x');
    S.setIdentitySeal(null);
    ok(!(await names()).includes(LEGACY), 'a sealed purge in a browser with no legacy database leaves none behind');
    const openLegacy = () => new Promise((res, rej) => {
      const q = indexedDB.open(LEGACY, 1);
      q.onupgradeneeded = () => {
        const d = q.result;
        if (!d.objectStoreNames.contains('recovery')) d.createObjectStore('recovery', { keyPath: 'docId' });
        if (!d.objectStoreNames.contains('versions')) d.createObjectStore('versions', { keyPath: 'id', autoIncrement: true }).createIndex('docId', 'docId', { unique: false });
      };
      q.onsuccess = () => res(q.result); q.onerror = () => rej(q.error);
    });
    const run = (db, store, mode, f) => new Promise((res, rej) => {
      const r = f(db.transaction(store, mode).objectStore(store));
      r.onsuccess = () => res(r.result); r.onerror = () => rej(r.error);
    });
    const countIn = async (docId) => {
      const db = await openLegacy();
      const rec = await run(db, 'recovery', 'readonly', (s) => s.get(docId));
      const ver = await run(db, 'versions', 'readonly', (s) => s.index('docId').count(IDBKeyRange.only(docId)));
      db.close();
      return { rec: !!rec, ver };
    };
    {
      const db = await openLegacy();
      for (const id of ['doc-l', 'doc-other']) {
        await run(db, 'recovery', 'readwrite', (s) => s.put({ docId: id, at: 1, title: 'ZZ OLD ZZ', json: '{}' }));
        await run(db, 'versions', 'readwrite', (s) => s.add({ docId: id, at: 1, title: 'ZZ OLD ZZ', json: '{}' }));
        await run(db, 'versions', 'readwrite', (s) => s.add({ docId: id, at: 2, title: 'ZZ OLD ZZ', json: '{}' }));
      }
      db.close();
    }
    ok((await countIn('doc-l')).rec && (await countIn('doc-l')).ver === 2, 'setup: an old shell left doc-l plaintext in the legacy database');
    await A.clearRecovery('doc-l'); await A.clearVersions('doc-l');
    ok((await countIn('doc-l')).rec && (await countIn('doc-l')).ver === 2, 'unsealed: clearRecovery/clearVersions leave the legacy database alone');
    S.setIdentitySeal(kdoc);
    await A.clearRecovery('doc-l'); await A.clearVersions('doc-l');
    S.setIdentitySeal(null);
    const l = await countIn('doc-l'), o = await countIn('doc-other');
    ok(!l.rec && l.ver === 0, "sealed: the purge deletes doc-l's recovery copy and versions from the legacy database");
    ok(o.rec && o.ver === 2, "another document's legacy rows survive");
  }
  return out;
})()"#;

pub fn handles(command: &str) -> bool {
    command == "test-store-backstop"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(invalid(format!("unexpected argument: {other}"))),
        }
    }
    let source = fs::read_to_string(root.join(SOURCE))?;
    if pin(&source) != PIN {
        return Err(invalid(format!(
            "{SOURCE} changed; review its body before updating the pin"
        )));
    }
    for (name, want) in MODULES {
        let file = format!("kernel/src/{name}.ts");
        let src = fs::read_to_string(root.join(&file))?;
        if pin(&src) != want {
            return Err(invalid(format!(
                "{file} changed; review its body before updating the pin"
            )));
        }
    }
    let mut routes = Vec::new();
    for (name, _) in MODULES {
        routes.push((
            format!("{ORIGIN}{name}.mjs"),
            200,
            "text/javascript; charset=utf-8".into(),
            module(root, name)?,
        ));
    }
    let html = "<!doctype html><html><head><meta charset=\"utf-8\"><title>store backstop</title></head><body></body></html>";
    routes.push((
        ORIGIN.into(),
        200,
        "text/html; charset=utf-8".into(),
        html.as_bytes().to_vec(),
    ));

    let browser = Browser::launch()?;
    let mut page = browser.page()?;
    page.command(
        "Storage.clearDataForOrigin",
        json!({"origin":ORIGIN.trim_end_matches('/'),"storageTypes":"all"}),
    )?;
    page.set_mock_routes(routes)?;
    page.command("Page.navigate", json!({"url":ORIGIN}))?;
    page.wait("document.readyState === 'complete'")?;
    let report = page.evaluate(HARNESS)?;
    let items = report
        .as_array()
        .ok_or_else(|| invalid("store backstop harness did not return the check array"))?;
    let mut results = vec![];
    for item in items {
        let ok = item["ok"].as_bool() == Some(true);
        let message = item["msg"].as_str().unwrap_or("unnamed check");
        println!("  {}    {}", if ok { "ok" } else { "FAIL" }, message);
        results.push((ok, message.to_string()));
    }
    let egress = page.take_mock_log();
    let unexpected: Vec<&String> = egress.iter().filter(|u| !u.starts_with(ORIGIN)).collect();
    let ok = unexpected.is_empty();
    let message = format!(
        "no egress outside the lab origin ({} requests)",
        egress.len()
    );
    println!("  {}    {message}", if ok { "ok" } else { "FAIL" });
    results.push((ok, message));
    let passed = results.iter().filter(|(ok, _)| *ok).count();
    println!("\n{passed}/{} checks passed", results.len());
    if machine {
        println!(
            "{}",
            json!({"command":"test-store-backstop","passed":passed,"checks":results.len(),"failures":results.len()-passed})
        );
    }
    if passed != results.len() {
        return Err(invalid("store backstop checks failed"));
    }
    Ok(())
}
