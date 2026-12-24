// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native counterpart of the Theme panel code-palette rig.
//! Runs the erased `slides/src/code.ts` and `slides/src/palette.ts` modules in
//! real Chrome and checks the pinned source contracts over loopback routes.
use crate::{browser::Browser, webext_id::strip::erase};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path};

const SOURCE: &str = "scripts/test-code-palette.ts";
const PIN: &str = "8023592297bba2278df4db4874b9d159fbc788bc2e3c5dc70f159276102de461";
const ORIGIN: &str = "http://127.0.0.1:9/";
const ORACLES: [(&str, &str); 10] = [
    (
        "slides/src/code.ts",
        "e3b416aabb519d8d422b6474bd14a4d7e36131d285a61b15ff716ab2ccc91bfb",
    ),
    (
        "slides/src/diff.ts",
        "f5997eacc292e15c276fa50b29a0667ec527fc1418744dc36ba94bd450f724b2",
    ),
    (
        "slides/src/palette.ts",
        "8ffb3f1d58a6efe100c261696e39ab3b3b379daa2cd52be88059d58d76976dbb",
    ),
    (
        "kernel/src/tokenize.ts",
        "c9492366e8378aff98f29948c3982b435d7fe94909a35e488f3f2e0b4b9b9ab2",
    ),
    (
        "slides/src/model.ts",
        "00986ecabeb3e6b7b4308e5dc60518a4ff615125df16ee07e046a65a384588a9",
    ),
    (
        "slides/src/starterdeck.ts",
        "9d5de75534024c66874365c2fd98b8ca7d1725b75c5564d74b39c524e7fa552b",
    ),
    (
        "slides/src/editor/inspector/color.ts",
        "cf286136d08a200b8dc64bdedc9703e74931eb38b86207dc25ef34d09d1387f1",
    ),
    (
        "slides/src/editor/inspector/slide.ts",
        "c6d10e60efa73fc173d04a9c1f5882a428971c353c6161ad1db6649cfb149a9f",
    ),
    (
        "slides/src/editor/tokenspane.ts",
        "032a9955823b893c9e9cef8c7abb50354aac4ebec1c8d4f03907bb093285c9f3",
    ),
    (
        "slides/src/editor/inspector/tokenpicker.ts",
        "f9cf9e2f7072e196ab4f8d38b5e6b180c5810360acfafd43cae662656dcc97da",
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

const HARNESS: &str = r#"(async () => {
  const { CODE_SCOPES, DEFAULT_CODE_COLORS } = await import('/code.mjs');
  const { slotIsSet, paletteOf, OPTIONAL_ACCENTS } = await import('/palette.mjs');
  const out = [];
  const ok = (cond, msg) => out.push({ ok: !!cond, msg });
  const read = (f) => fetch('/sources/' + f).then((r) => r.text());
  const keys = CODE_SCOPES.map((s) => s.key);
  ok(keys.length === 8 && new Set(keys).size === 8, 'eight scopes, no duplicates');
  ok(keys.every((k) => /^#[0-9a-f]{6}$/i.test(DEFAULT_CODE_COLORS[k])), 'every scope has a built-in colour');
  ok(Object.keys(DEFAULT_CODE_COLORS).filter((k) => k !== 'x').sort().join() === [...keys].sort().join(),
    'the built-in scheme colours exactly the scopes (plus x, the plain-text passthrough)');
  const model = await read('slides/src/model.ts');
  const block = model.slice(model.indexOf('codePalette?: {'), model.indexOf('}', model.indexOf('codePalette?: {')));
  const modelKeys = [...block.matchAll(/^\s*([a-z])\?: string/gm)].map((m) => m[1]);
  ok(modelKeys.sort().join() === [...keys].sort().join(), `the model's codePalette keys are the same eight (${modelKeys.join(',')})`);
  ok(CODE_SCOPES.every((s) => s.label.length > 0 && /^[A-Z]/.test(s.label)), 'every scope has a panel label');

  const starter = await read('slides/src/starterdeck.ts');
  const sblock = starter.slice(starter.indexOf('doc.theme.codePalette = {'), starter.indexOf('}', starter.indexOf('doc.theme.codePalette = {')));
  const sKeys = [...sblock.matchAll(/^\s*([a-z]):/gm)].map((m) => m[1]);
  ok(sKeys.length > 0 && sKeys.every((k) => keys.includes(k)), `the starter deck's palette uses only known scopes (${sKeys.join(',')})`);

  const slide = await read('slides/src/editor/inspector/slide.ts');
  const theme = slide.slice(slide.indexOf('export function buildThemeProps('));
  ok(/for \(const scope of CODE_SCOPES\)/.test(theme), 'the Code colors section builds one row per CODE_SCOPES entry');
  ok(/codePalette\?\.\[scope\.key\] \?\? DEFAULT_CODE_COLORS\[scope\.key\]/.test(theme), 'a row shows the deck\'s colour, else the built-in one');
  ok(/\(t2\.codePalette \?\?= \{\}\)\[scope\.key\] = v/.test(theme), 'the field is created only when a colour is written');
  ok(!/codePalette \?\?= \{\}/.test(theme.slice(0, theme.indexOf('for (const scope of CODE_SCOPES)'))), 'nothing writes codePalette before a row is edited');
  ok(/delete p\.store\.doc\.theme\.codePalette/.test(theme) && /if \(p\.store\.doc\.theme\.codePalette\)/.test(theme), 'a deck with a palette gets a reset back to the built-in scheme');
  const codeRows = theme.slice(theme.indexOf('for (const scope of CODE_SCOPES)'));
  ok(!/ref:|setRef\(|paletteSwatches\(/.test(codeRows), 'code colours are plain literals — no palette reference wiring');
  ok(/codePalette\?\.\[token\.scopes\[0\]\] \?\? DEFAULT_CODE_COLORS\[token\.scopes\[0\] \?\? 'x'\]/.test(await read('slides/src/code.ts')),
    "code.ts colours a token from the deck's palette, else the built-in scheme");

  const fresh = { theme: { background: '#fff', color: '#111', accent: '#f7a600', fontFamily: 'x' } };
  const authored = { theme: { background: '#fff', color: '#111', accent: '#f7a600', fontFamily: 'x', palette: { accent2: '#2266cc' } } };
  ok(OPTIONAL_ACCENTS.every((k) => !slotIsSet(fresh, k)), 'a fresh deck sets none of accent 2–6');
  ok(OPTIONAL_ACCENTS.every((k) => paletteOf(fresh)[k] === '#f7a600'), '…though paletteOf still resolves each of them to accent 1');
  ok(slotIsSet(authored, 'accent2') && !slotIsSet(authored, 'accent3'), 'a deck carrying accent2 sets that slot and not the next');
  ok(slotIsSet(fresh, 'accent1') && slotIsSet(fresh, 'bg1') && slotIsSet(fresh, 'tx1'), 'the three canonical slots are always set');
  ok(/PALETTE_SLOTS\.filter\(\(s\) => palette\[s\] && slotIsSet\(doc, s\)\)/.test(await read('slides/src/editor/tokenspane.ts')), 'the Tokens view lists an Accent N only for a set slot');
  ok(/if \(!palette\[slot\] \|\| !slotIsSet\(doc, slot\)\) continue/.test(await read('slides/src/editor/inspector/tokenpicker.ts')), 'the colour picker skips unset accents');
  return out;
})()"#;

pub fn handles(command: &str) -> bool {
    command == "test-code-palette"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(invalid(format!("unexpected argument: {other}"))),
        }
    }
    for (file, want) in std::iter::once((SOURCE, PIN)).chain(ORACLES) {
        let source = fs::read_to_string(root.join(file))?;
        if pin(&source) != want {
            return Err(invalid(format!(
                "{file} changed; review its body before updating the pin"
            )));
        }
    }
    let mut routes = vec![
        (
            format!("{ORIGIN}code.mjs"),
            200,
            "text/javascript; charset=utf-8".into(),
            {
                let src = fs::read_to_string(root.join("slides/src/code.ts"))?;
                erase(&src, "slides/src/code.ts")?
                    .replace("'./diff.ts'", "'/diff.mjs'")
                    .replace("\"diff.ts\"", "\"/diff.mjs\"")
                    .into_bytes()
            },
        ),
        (
            format!("{ORIGIN}diff.mjs"),
            200,
            "text/javascript; charset=utf-8".into(),
            erase(
                &fs::read_to_string(root.join("slides/src/diff.ts"))?,
                "slides/src/diff.ts",
            )?
            .replace("\"../../kernel/src/tokenize.ts\"", "\"/tokenize.mjs\"")
            .replace("'../../kernel/src/tokenize.ts'", "'/tokenize.mjs'")
            .into_bytes(),
        ),
        (
            format!("{ORIGIN}tokenize.mjs"),
            200,
            "text/javascript; charset=utf-8".into(),
            erase(
                &fs::read_to_string(root.join("kernel/src/tokenize.ts"))?,
                "kernel/src/tokenize.ts",
            )?
            .into_bytes(),
        ),
        (
            format!("{ORIGIN}palette.mjs"),
            200,
            "text/javascript; charset=utf-8".into(),
            erase(
                &fs::read_to_string(root.join("slides/src/palette.ts"))?,
                "slides/src/palette.ts",
            )?
            .into_bytes(),
        ),
    ];
    for (file, _) in ORACLES {
        routes.push((
            format!("{ORIGIN}sources/{file}"),
            200,
            "text/plain; charset=utf-8".into(),
            fs::read(root.join(file))?,
        ));
    }
    let html = "<!doctype html><html><head><meta charset=\"utf-8\"><title>code palette</title></head><body></body></html>";
    routes.push((
        ORIGIN.into(),
        200,
        "text/html; charset=utf-8".into(),
        html.as_bytes().to_vec(),
    ));
    let browser = Browser::launch()?;
    let mut page = browser.page()?;
    page.set_mock_routes(routes)?;
    page.command("Page.navigate", json!({"url":ORIGIN}))?;
    page.wait("document.readyState === 'complete'")?;
    let report = page.evaluate(HARNESS)?;
    let items = report
        .as_array()
        .ok_or_else(|| invalid("code palette harness did not return the check array"))?;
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
            json!({"command":"test-code-palette","passed":passed,"checks":results.len(),"failures":results.len()-passed})
        );
    }
    if passed != results.len() {
        return Err(invalid("code palette checks failed"));
    }
    Ok(())
}
