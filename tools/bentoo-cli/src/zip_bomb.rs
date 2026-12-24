// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native counterpart of the ZIP decompression-bomb cap rig.
//! Runs the real erased `kernel/src/convert/zip.ts` in Chrome's CompressionStream
//! against crafted small archives lying about their central-directory size.
use crate::{browser::Browser, webext_id::strip::erase};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path};

const SOURCE: &str = "scripts/test-zip-bomb.ts";
const PIN: &str = "11d669bd8dd81d9dae264f685643e0217926b0ddbc826c180f912c1af5b498f1";
const ZIP: &str = "kernel/src/convert/zip.ts";
const ZIP_PIN: &str = "bf4b8023c29752a7a72f54c620d94939ac5512c0eeedb4f4ede153774ad121b9";
const ORIGIN: &str = "http://127.0.0.1:9/";

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}
fn pin(source: &str) -> String {
    format!(
        "{:x}",
        Sha256::digest(source.replace("\r\n", "\n").as_bytes())
    )
}

const HARNESS: &str = r#"(async () => {
  const Z = await import('/zip.mjs');
  const { writeZip, readZip, ZipError, ZipBombError, MAX_ENTRY_BYTES, _internals } = Z;
  const out = [];
  const ok = (what, cond) => out.push({ what, ok: !!cond });
  const zeros = (n) => new Uint8Array(n);
  function lieAboutSize(zip, declared) {
    const v = new DataView(zip.buffer, zip.byteOffset, zip.byteLength);
    const eocd = _internals.findEocd(v, zip.length);
    const cdOffset = v.getUint32(eocd + 16, true);
    v.setUint32(cdOffset + 24, declared, true);
    return zip;
  }
  async function throwsBomb(what, fn) {
    try {
      await fn();
      out.push({ what, ok: false, detail: 'it did NOT throw' });
    } catch (e) {
      const msg = e instanceof Error ? e.message : String(e);
      const bomb = e instanceof ZipError && /decompression bomb/i.test(msg);
      out.push({ what, ok: bomb, detail: bomb ? '' : 'threw the wrong thing: ' + (e instanceof Error ? e.name : '') + ' ' + msg });
    }
  }
  // 1. under-declared usize: expands past what the directory promises
  {
    const honest = await writeZip([{ name: 'a.bin', data: zeros(256 * 1024) }]);
    const lying = lieAboutSize(honest.slice(), 10);
    await throwsBomb('an entry that expands past its declared usize is refused', () => readZip(lying));
  }
  // 2. past the HARD CEILING (declared size honest, ceiling injected tiny)
  {
    const honest = await writeZip([{ name: 'big.bin', data: zeros(200 * 1024) }]);
    await throwsBomb('an entry past the hard ceiling is refused', () => readZip(honest, { maxEntryBytes: 1000 }));
  }
  // 3. a legitimate entry at/under the ceiling opens, bytes intact
  {
    const payload = new TextEncoder().encode('the quick brown fox '.repeat(20));
    const honest = await writeZip([{ name: 'ok.txt', data: payload }]);
    const parts = await readZip(honest, { maxEntryBytes: 64 * 1024 });
    const got = parts.get('ok.txt');
    ok('a legitimate entry under the ceiling still opens', !!got);
    ok('…and its bytes are intact', !!got && got.length === payload.length && got.every((b, i) => b === payload[i]));
  }
  // 4. a STORED (uncompressed) entry that lies is refused, not crashed
  {
    const honest = await writeZip([{ name: 's.bin', data: new Uint8Array([1, 2, 3, 4]) }]);
    const lying = lieAboutSize(honest.slice(), 9999);
    try {
      await readZip(lying);
      out.push({ what: 'a stored entry that lies about its size is refused', ok: false, detail: 'it did NOT throw' });
    } catch (e) {
      out.push({ what: 'a stored entry that lies about its size is refused', ok: e instanceof ZipError,
                 detail: e instanceof ZipError ? '' : 'threw a non-ZipError: ' + String(e) });
    }
  }
  ok('MAX_ENTRY_BYTES is a positive byte ceiling', typeof MAX_ENTRY_BYTES === 'number' && MAX_ENTRY_BYTES > 0);
  ok('ZipBombError is a ZipError subclass', new ZipBombError('x') instanceof ZipError);
  return out;
})()"#;

pub fn handles(command: &str) -> bool {
    command == "test-zip-bomb"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(invalid(format!("unexpected argument: {other}"))),
        }
    }
    for (file, want) in [(SOURCE, PIN), (ZIP, ZIP_PIN)] {
        let source = fs::read_to_string(root.join(file))?;
        if pin(&source) != want {
            return Err(invalid(format!(
                "{file} changed; review its body before updating the pin"
            )));
        }
    }
    let html = "<!doctype html><html><head><meta charset=\"utf-8\"><title>zip bomb</title></head><body></body></html>";
    let browser = Browser::launch()?;
    let mut page = browser.page()?;
    page.set_mock_routes(vec![
        (
            format!("{ORIGIN}zip.mjs"),
            200,
            "text/javascript; charset=utf-8".into(),
            erase(&fs::read_to_string(root.join(ZIP))?, ZIP)?.into_bytes(),
        ),
        (
            ORIGIN.into(),
            200,
            "text/html; charset=utf-8".into(),
            html.as_bytes().to_vec(),
        ),
    ])?;
    page.command("Page.navigate", json!({"url":ORIGIN}))?;
    page.wait("document.readyState === 'complete'")?;
    let report = page.evaluate(HARNESS)?;
    let items = report
        .as_array()
        .ok_or_else(|| invalid("zip bomb harness did not return the check array"))?;
    let mut results = vec![];
    for item in items {
        let ok = item["ok"].as_bool() == Some(true);
        let mut message = item["what"].as_str().unwrap_or("unnamed check").to_string();
        if !ok {
            if let Some(detail) = item["detail"].as_str() {
                message.push_str(" — ");
                message.push_str(detail);
            }
        }
        println!("  {}    {}", if ok { "ok" } else { "FAIL" }, message);
        results.push((ok, message));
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
            json!({"command":"test-zip-bomb","passed":passed,"checks":results.len(),"failures":results.len()-passed})
        );
    }
    if passed != results.len() {
        return Err(invalid("zip bomb checks failed"));
    }
    Ok(())
}
