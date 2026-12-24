// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native counterpart of the encrypted-title / plaintext-preview veto rig.
//! Runs the erased kernel save modules in real Chrome, serializing plain and
//! encrypted files for every app and scanning the whole output for markers.
use crate::{browser::Browser, webext_id::strip::erase};
use regex::Regex;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path};

const SOURCE: &str = "scripts/test-enc-title.ts";
const PIN: &str = "b39ba396f0db505f0946263a8d699ddfd599ddb21358ffb0297998b2843e9b13";
const SAVE: &str = "kernel/src/save.ts";
const SAVE_PIN: &str = "e091df8c5df49ad7ecfd1029a7f39a33ae4f41079f9c8720b060f92feb2659ba";
const ORIGIN: &str = "http://127.0.0.1:9/";
const APPS: [&str; 4] = ["bento/slides", "bento/spaces", "bento/type", "bento/dash"];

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

fn module(root: &Path, path: &str, rewrites: &[(&str, &str)]) -> io::Result<Vec<u8>> {
    let src = fs::read_to_string(root.join(path))?;
    let mut js = erase(&src, path)?;
    for (from, to) in rewrites {
        js = js
            .replace(&format!("'{from}'"), &format!("'{to}'"))
            .replace(&format!("\"{from}\""), &format!("\"{to}\""));
    }
    Ok(js.into_bytes())
}

const HARNESS: &str = r#"(async () => {
  const K = window.K;
  const TITLE = 'ZZSECRETTITLEZZ';
  const BODY = 'ZZSECRETBODYZZ';
  const PREVIEW = 'ZZPREVIEWMARKERZZ';
  const doc = () => ({ docId: 'ENC-RIG', title: TITLE, body: BODY });
  K.registerPreview(() => {
    const el = document.createElement('div');
    el.textContent = PREVIEW;
    return el;
  });
  const out = [];
  for (const appName of ['bento/slides', 'bento/spaces', 'bento/type', 'bento/dash']) {
    K.configureApp({ appId: appName.replace('/', '-'), appName, manifestUrl: 'about:blank' });
    K.capturePristine();
    K.setEncryptionPassword(null);
    const plain = await K.serializeAuto(doc());
    out.push(plain.includes(TITLE));
    out.push(plain.includes(PREVIEW));
    out.push(K.suggestedFileName(doc()).includes(TITLE));
    K.setEncryptionPassword('correct horse battery staple');
    const enc = await K.serializeAuto(doc());
    out.push(!enc.includes(TITLE));
    out.push(!enc.includes(BODY));
    out.push(!enc.includes(PREVIEW));
    out.push(K.appConfig().appName !== TITLE && enc.includes('<title>' + K.appConfig().appName + '</title>'));
    out.push(/"format"\s*:\s*"bento\/enc"/.test(enc));
    out.push(!K.suggestedFileName(doc()).toLowerCase().includes('secrettitle'));
    K.setEncryptionPassword(null);
  }
  return out;
})()"#;

pub fn handles(command: &str) -> bool {
    command == "test-enc-title"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(invalid(format!("unexpected argument: {other}"))),
        }
    }
    for (file, want) in [
        (SOURCE, PIN),
        (SAVE, SAVE_PIN),
        (
            "kernel/src/app.ts",
            "6f6afb2172a963200d9eaa7bbf7f81e0d56245f3730f9ea9134d557a6ebdb75d",
        ),
        (
            "kernel/src/brand.ts",
            "d42745b86a08c07ef8848945f504d62884b3d8a1d6a166902e57528f2a8f0d86",
        ),
        (
            "kernel/src/net.ts",
            "7bd2d3121623730f4d2d2284757f365db637219df1d61a41b8fb53e09bb0b22a",
        ),
        (
            "kernel/src/storage.ts",
            "a9032f01240ee24ca2ba968d8373def1dfe30978cd76e5f57c1f0f7de50a0a77",
        ),
    ] {
        let source = fs::read_to_string(root.join(file))?;
        if pin(&source) != want {
            return Err(invalid(format!(
                "{file} changed; review its body before updating the pin"
            )));
        }
    }
    let mut results = vec![];
    let src = fs::read_to_string(root.join(SAVE))?;
    check(
        &mut results,
        Regex::new(r"titleEl\.textContent\s*=\s*previewAllowed\(body\)\s*\?[\s\S]{0,120}:\s*appConfig\(\)\.appName")
            .map_err(invalid)?
            .is_match(&src),
        "serializeBody neutralises <title> when the output is encrypted (previewAllowed veto)",
    );
    check(
        &mut results,
        Regex::new(r"isBodySealed\(\)\s*\?\s*appConfig\(\)\.appName\s*:\s*doc\.title")
            .map_err(invalid)?
            .is_match(&src),
        "suggestedFileName neutralises the download name when the body is sealed",
    );

    let html = "<!doctype html><html><head><meta charset=\"utf-8\"><title>boot</title></head>\
        <body><div id=\"bento-splash\"></div>\
        <script type=\"module\">import { serializeAuto, registerPreview, setEncryptionPassword, suggestedFileName, capturePristine } from '/save.mjs'; \
        import { configureApp, appConfig } from '/app.mjs'; \
        window.K = { serializeAuto, registerPreview, setEncryptionPassword, suggestedFileName, capturePristine, configureApp, appConfig };</script></body></html>";
    let browser = Browser::launch()?;
    let mut page = browser.page()?;
    page.set_mock_routes(vec![
        (
            format!("{ORIGIN}save.mjs"),
            200,
            "text/javascript; charset=utf-8".into(),
            module(
                root,
                SAVE,
                &[("./app.ts", "/app.mjs"), ("./net.ts", "/net.mjs")],
            )?,
        ),
        (
            format!("{ORIGIN}app.mjs"),
            200,
            "text/javascript; charset=utf-8".into(),
            module(root, "kernel/src/app.ts", &[("./brand.ts", "/brand.mjs")])?,
        ),
        (
            format!("{ORIGIN}brand.mjs"),
            200,
            "text/javascript; charset=utf-8".into(),
            module(root, "kernel/src/brand.ts", &[])?,
        ),
        (
            format!("{ORIGIN}net.mjs"),
            200,
            "text/javascript; charset=utf-8".into(),
            module(
                root,
                "kernel/src/net.ts",
                &[("./storage.ts", "/storage.mjs")],
            )?,
        ),
        (
            format!("{ORIGIN}storage.mjs"),
            200,
            "text/javascript; charset=utf-8".into(),
            module(root, "kernel/src/storage.ts", &[])?,
        ),
        (
            ORIGIN.into(),
            200,
            "text/html; charset=utf-8".into(),
            html.as_bytes().to_vec(),
        ),
    ])?;
    page.command("Page.navigate", json!({"url":ORIGIN}))?;
    page.wait("!!window.K && !!window.crypto?.subtle")?;
    let result = page.evaluate(HARNESS)?;
    let bits = result
        .as_array()
        .ok_or_else(|| invalid("enc-title harness did not return the check array"))?;
    if bits.len() != APPS.len() * 9 {
        return Err(invalid(
            "enc-title harness returned the wrong number of checks",
        ));
    }
    for (i, app) in APPS.iter().enumerate() {
        let row = &bits[i * 9..(i + 1) * 9];
        let labels = [
            "plaintext save keeps the real title in the file",
            "plaintext save carries the first-page preview (provider ran)",
            "plaintext filename derives from the title",
            "encrypted save: the title appears NOWHERE in the file",
            "encrypted save: the body appears NOWHERE outside the envelope",
            "encrypted save: no plaintext first-page preview",
            "encrypted save: <title> is the generic app name",
            "encrypted save: the body is a bento/enc envelope",
            "encrypted filename does not carry the title",
        ];
        for (j, label) in labels.iter().enumerate() {
            check(
                &mut results,
                row[j].as_bool() == Some(true),
                format!("[{app}] {label}"),
            );
        }
    }
    let egress = page.take_mock_log();
    let unexpected: Vec<&String> = egress.iter().filter(|u| !u.starts_with(ORIGIN)).collect();
    check(
        &mut results,
        unexpected.is_empty(),
        format!(
            "no egress outside the lab origin ({} requests)",
            egress.len()
        ),
    );
    let passed = results.iter().filter(|(ok, _)| *ok).count();
    println!("\n{passed}/{} checks passed", results.len());
    if machine {
        println!(
            "{}",
            serde_json::json!({"command":"test-enc-title","passed":passed,"checks":results.len(),"failures":results.len()-passed})
        );
    }
    if passed != results.len() {
        return Err(invalid("encrypted title checks failed"));
    }
    Ok(())
}
