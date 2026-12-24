// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native counterpart of the WebExtension i18n runtime gate.
//! Runs the real `home/webext/src/i18n.js` in Chrome with only preference
//! storage replaced, over loopback-served locale catalogs.
use crate::browser::Browser;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path};

const SOURCE: &str = "scripts/test-webext-i18n-runtime.mjs";
const PIN: &str = "a5444ec07f793e2e60980e65f5e046d720e75587cf9b675a0a5188d5b6d60024";
const I18N: &str = "home/webext/src/i18n.js";
const I18N_PIN: &str = "9c9feaa0b6177a5a4de0f029d91f17b6f450f929ccebb3496362e8a415bbdec3";
const EN_PIN: &str = "df3c10512d29ee1dbf001f207a6ae9b2c22bef42c046c24f120b69928c74032e";
const DE_PIN: &str = "5939ccf50d43a82b857e404dd2f02d057073d561d7c9a9459442af063716a339";
const JA_PIN: &str = "cb44c62c5c53c6a07126f76d923fc29f6ecb89af3a828a0d30c9cfe1204ff4aa";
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

fn truth(results: &mut Vec<(bool, String)>, ok: bool, message: &str) {
    println!("  {}    {}", if ok { "ok" } else { "FAIL" }, message);
    results.push((ok, message.to_string()));
}

const HARNESS: &str = r#"(async () => {
  const results = [];
  const ok = (cond, msg) => results.push({ ok: !!cond, msg });
  const eq = (a, b, msg) => ok(JSON.stringify(a) === JSON.stringify(b), msg + (JSON.stringify(a) === JSON.stringify(b) ? '' : ': got ' + JSON.stringify(a)));
  const source = await (await fetch('/i18n.raw.js')).text();
  const marker = "import { GRANT, get, put } from './db.js'";
  let saved = null;
  let brokenStore = false;
  let writes = [];
  let loads = [];
  globalThis.__bentooI18nTest = {
    GRANT: 'grant',
    get: async () => { if (brokenStore) throw new Error('unavailable'); return saved },
    put: async (_store, key, value) => { saved = value; writes.push([key, value]) },
  };
  globalThis.chrome = {
    runtime: { getURL: (path) => path },
    i18n: { getUILanguage: () => 'ar', getMessage: (key) => 'browser:' + key },
  };
  const catalogs = new Map();
  const realFetch = globalThis.fetch;
  globalThis.fetch = async (url) => {
    const code = /_locales\/([^/]+)\//.exec(url)[1];
    loads.push(code);
    if (!catalogs.has(code)) {
      const res = await realFetch('/_locales/' + code + '/messages.json');
      const json = await res.json();
      if (code === 'en') json.testGreeting = { message: 'Hello $1' };
      catalogs.set(code, json);
    }
    return { ok: true, json: async () => catalogs.get(code) };
  };
  let serial = 0;
  async function fresh(choice = null, unavailable = false) {
    saved = choice; brokenStore = unavailable; writes = []; loads = [];
    const testable = source.replace(marker, 'const { GRANT, get, put } = globalThis.__bentooI18nTest');
    ok(testable !== source, 'test uses the real runtime with only storage replaced');
    const url = URL.createObjectURL(new Blob([testable + '\n// instance ' + (serial++)], { type: 'text/javascript' }));
    const api = await import(url);
    URL.revokeObjectURL(url);
    await api.initI18n();
    return api;
  }
  let api = await fresh();
  const en = catalogs.get('en');
  eq(api.currentLocale(), 'en', 'Arabic browser does not choose the first-run language');
  eq(api.localeOverride(), 'en', 'the picker shows English initially');
  eq(api.t('setLangTitle'), en.setLangTitle.message, 'English catalog message resolves');
  eq(api.t('testGreeting', 'Bento $2'), 'Hello Bento $2', 'user substitutions stay literal');
  eq(loads, ['en'], 'first run loads only the English catalog');
  const document = { documentElement: {} };
  api.applyDirection(document);
  eq(document.documentElement, { lang: 'en', dir: 'ltr' }, 'English applies ltr');

  api = await fresh('de');
  eq(api.currentLocale(), 'de', 'saved choice takes precedence');
  eq(api.t('setLangTitle'), catalogs.get('de').setLangTitle.message, 'German catalog message resolves');
  eq(api.t('testGreeting', 'Ada'), 'Hello Ada', 'missing German text uses English, not the Arabic browser');
  await api.setLocale('ja');
  eq(saved, 'ja', 'setLocale saves the choice');
  api = await fresh(saved);
  eq(api.currentLocale(), 'ja', 'a selection survives restart');

  api = await fresh(null, true);
  eq(api.currentLocale(), 'en', 'unavailable preference storage keeps English');
  eq(api.t('setLangTitle'), en.setLangTitle.message, 'English catalog stays usable without storage');
  api = await fresh('unknown-language');
  eq(api.currentLocale(), 'en', 'an invalid saved language keeps English');

  await api.setLocale(null);
  eq(writes, [['lang', 'auto']], 'following the browser is an explicit stored choice');
  api = await fresh(saved);
  eq(api.currentLocale(), 'ar', 'automatic mode follows the browser language');
  eq(api.localeOverride(), null, 'automatic mode has no override');
  eq(api.t('setLangTitle'), 'browser:setLangTitle', 'automatic mode uses browser messages');
  api.applyDirection(document);
  eq(document.documentElement.dir, 'rtl', 'Arabic applies rtl');
  ok(api.LOCALES.includes('en') && api.LOCALES.includes('ar') && api.LOCALES.includes('ja'),
     'existing multilingual choices remain available');
  return results;
})()"#;

pub fn handles(command: &str) -> bool {
    command == "test-webext-i18n-runtime"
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
        (I18N, I18N_PIN),
        ("home/webext/_locales/en/messages.json", EN_PIN),
        ("home/webext/_locales/de/messages.json", DE_PIN),
        ("home/webext/_locales/ja/messages.json", JA_PIN),
    ] {
        let source = fs::read_to_string(root.join(file))?;
        if pin(&source) != want {
            return Err(invalid(format!(
                "{file} changed; review its body before updating the pin"
            )));
        }
    }

    let mut routes = vec![(
        format!("{ORIGIN}i18n.raw.js"),
        200,
        "text/plain; charset=utf-8".into(),
        fs::read(root.join(I18N))?,
    )];
    for code in ["en", "de", "ja"] {
        routes.push((
            format!("{ORIGIN}_locales/{code}/messages.json"),
            200,
            "application/json; charset=utf-8".into(),
            fs::read(root.join(format!("home/webext/_locales/{code}/messages.json")))?,
        ));
    }
    let html = "<!doctype html><html><head><meta charset=\"utf-8\"><title>webext i18n runtime</title></head><body></body></html>";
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
        .ok_or_else(|| invalid("webext i18n harness did not return the check array"))?;
    let mut results = vec![];
    for item in items {
        truth(
            &mut results,
            item["ok"].as_bool() == Some(true),
            item["msg"].as_str().unwrap_or("unnamed check"),
        );
    }
    let egress = page.take_mock_log();
    let unexpected: Vec<&String> = egress.iter().filter(|u| !u.starts_with(ORIGIN)).collect();
    truth(
        &mut results,
        unexpected.is_empty(),
        &format!(
            "no egress outside the lab origin ({} requests)",
            egress.len()
        ),
    );
    // The sentence-shaped guarantees from the original rig are represented by
    // the assertion messages above; print the summary line in the same spirit.
    let passed = results.iter().filter(|(ok, _)| *ok).count();
    if passed != results.len() {
        println!("extension i18n runtime: {} FAILED", results.len() - passed);
        return Err(invalid("webext i18n runtime checks failed"));
    }
    println!(
        "extension i18n runtime: English first run, saved languages, fallback, substitutions and explicit automatic mode passed"
    );
    println!("\n{passed}/{} checks passed", results.len());
    if machine {
        println!(
            "{}",
            json!({"command":"test-webext-i18n-runtime","passed":passed,"checks":results.len(),"failures":results.len()-passed})
        );
    }
    Ok(())
}
