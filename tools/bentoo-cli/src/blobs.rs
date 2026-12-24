// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native counterpart of the encrypted asset blob substitution rig.
//! Runs the erased kernel blob module in real Chrome with WebCrypto and a
//! Rust-owned relay fetch stub, proving the content-address check refuses a
//! valid blob served under another blob's address.
use crate::{browser::Browser, webext_id::strip::erase};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path};

const SOURCE: &str = "scripts/test-blobs.ts";
const PIN: &str = "4e1eaa79c072c70a200441d64a83ff5f5611adf1cd8ffb029adbc9a7bbdb7b30";
const KERNEL: &str = "kernel/src/sync/blobs.ts";
const KERNEL_PIN: &str = "814f041dda20ac386f3f8b5973c8502dd835f2ec4c5e5535c7744317a8b7a41b";
const FACADE: &str = "slides/src/sync/blobs.ts";
const FACADE_PIN: &str = "5e8a06d192ca4d58832c2baf1185241302d719e210c0016df549f70d6a7eebb9";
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
fn check(results: &mut Vec<(bool, String)>, condition: bool, message: impl Into<String>) {
    let message = message.into();
    println!("  {}    {}", if condition { "ok" } else { "FAIL" }, message);
    results.push((condition, message));
}

const HARNESS: &str = r#"(async () => {
  Object.defineProperty(window, 'indexedDB', { value: undefined, configurable: true });
  const B = window.B;
  const endpoint = { base: 'https://relay.invalid', room: 'w-test', tok: 'tok' };
  const roomKey = crypto.getRandomValues(new Uint8Array(32));
  const otherRoomKey = crypto.getRandomValues(new Uint8Array(32));
  const assetA = new Uint8Array(4096).map((_, i) => i & 0xff);
  const assetB = new Uint8Array(4096).map((_, i) => (i * 7 + 3) & 0xff);
  const keyA = await B.blobKey(roomKey, assetA);
  const keyB = await B.blobKey(roomKey, assetB);
  const same = (a, b) => !!a && a.length === b.length && a.every((v, i) => v === b[i]);
  window.__rigFetch = async () => window.__served
    ? new Response(window.__served)
    : new Response('missing', { status: 404 });
  const out = [];
  out.push(keyA !== keyB);
  window.__served = await B.encodeBlob(roomKey, assetA);
  out.push(same(await B.getBlob(endpoint, roomKey, keyA), assetA));
  window.__served = await B.encodeBlob(roomKey, assetB);
  out.push((await B.getBlob(endpoint, roomKey, keyA)) === null);
  out.push(same(await B.getBlob(endpoint, roomKey, keyB), assetB));
  window.__served = await B.encodeBlob(otherRoomKey, assetA);
  out.push((await B.getBlob(endpoint, roomKey, keyA)) === null);
  window.__served = await B.encodeBlob(roomKey, assetA);
  window.__served[window.__served.length - 1] ^= 0xff;
  out.push((await B.getBlob(endpoint, roomKey, keyA)) === null);
  window.__served = null;
  out.push((await B.getBlob(endpoint, roomKey, keyA)) === null);
  return out;
})()"#;

pub fn handles(command: &str) -> bool {
    command == "test-blobs"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(invalid(format!("unexpected argument: {other}"))),
        }
    }
    for (file, want) in [(SOURCE, PIN), (KERNEL, KERNEL_PIN), (FACADE, FACADE_PIN)] {
        let source = fs::read_to_string(root.join(file))?;
        if pin(&source) != want {
            return Err(invalid(format!(
                "{file} changed; review its body before updating the pin"
            )));
        }
    }
    let kernel = fs::read_to_string(root.join(KERNEL))?;
    let erased = erase(&kernel, KERNEL)?;
    let blob_module = erased
        .replace("'../net.ts'", "'/net.mjs'")
        .replace("\"../net.ts\"", "\"/net.mjs\"");
    if blob_module.contains("../net.ts") {
        return Err(invalid("kernel blob netFetch import did not rewrite"));
    }
    let html = "<!doctype html><meta charset=\"utf-8\"><title>blobs rig</title>\
        <script type=\"module\">import { blobKey, encodeBlob, getBlob } from '/blobs.mjs'; \
        window.B = { blobKey, encodeBlob, getBlob };</script>";
    let browser = Browser::launch()?;
    let mut page = browser.page()?;
    page.set_mock_routes(vec![
        (
            format!("{ORIGIN}blobs.mjs"),
            200,
            "text/javascript; charset=utf-8".into(),
            blob_module.into_bytes(),
        ),
        (
            format!("{ORIGIN}net.mjs"),
            200,
            "text/javascript; charset=utf-8".into(),
            b"export async function netFetch(url, init) { return window.__rigFetch(url, init); }"
                .to_vec(),
        ),
        (
            ORIGIN.into(),
            200,
            "text/html; charset=utf-8".into(),
            html.as_bytes().to_vec(),
        ),
    ])?;
    page.command("Page.navigate", json!({"url":ORIGIN}))?;
    page.wait("!!window.B && !!window.crypto?.subtle")?;
    let result = page.evaluate(HARNESS)?;
    let bits = result
        .as_array()
        .ok_or_else(|| invalid("harness did not return the check array"))?;
    if bits.len() != 7 {
        return Err(invalid("harness returned the wrong number of checks"));
    }
    let expectations = [
        (0, "distinct assets get distinct addresses"),
        (1, "an honest answer round-trips byte for byte"),
        (
            2,
            "a valid blob served under another blob's address is REFUSED, not rendered",
        ),
        (
            3,
            "and the same bytes are still accepted under their own address",
        ),
        (
            4,
            "a blob sealed with a foreign key is refused (GCM, unchanged)",
        ),
        (5, "a flipped ciphertext bit is refused (GCM, unchanged)"),
        (6, "a 404 reads as unavailable rather than throwing"),
    ];
    let mut results = vec![];
    for (i, message) in expectations {
        check(&mut results, bits[i].as_bool() == Some(true), message);
    }
    let egress = page.take_mock_log();
    let unexpected: Vec<&String> = egress.iter().filter(|u| !u.starts_with(ORIGIN)).collect();
    check(
        &mut results,
        unexpected.is_empty(),
        format!(
            "no egress outside the lab origin ({} requests, {} unexpected)",
            egress.len(),
            unexpected.len()
        ),
    );
    let passed = results.iter().filter(|(ok, _)| *ok).count();
    println!("\n{passed}/{} checks passed", results.len());
    if machine {
        println!(
            "{}",
            serde_json::json!({"command":"test-blobs","passed":passed,"checks":results.len(),"failures":results.len()-passed})
        );
    }
    if passed != results.len() {
        return Err(invalid("blob substitution checks failed"));
    }
    Ok(())
}
