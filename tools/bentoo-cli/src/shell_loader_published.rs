// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native counterpart of the published-app loader cascade rig.
//! Packs synthetic shells with the native packer's cascade loader and verifies
//! in real Chrome that mounted / locked / refused apps run once on the first
//! working path, while apps that publish nothing reach the loader failure card
//! with plain-text error messages.
use crate::{browser::Browser, pack, shell_gate, type_i18n::pin};
use serde_json::json;
use std::{fs, io, path::Path};

const SOURCE: &str = "scripts/test-shell-loader-published-browser.mjs";
const PIN: &str = "39690ac622620c0f49aac274ea388c414825a7f9d01b1baf0d57bfc5f948dbb6";
const LOADER: &str = "tools/bentoo-cli/src/pack/assets/loader.js";
const LOADER_PIN: &str = "8e73cb3ddf60197d966218c22e6648a9a59d0e7462b9d76a2c7d2922060c9abf";
const POSTBUILD: &str = "scripts/postbuild-compress.mjs";
const POSTBUILD_PIN: &str = "f3815234aab76c1a26270d18693c60f2119379ca1d5492a21b258e2e463718f2";
const ORIGIN: &str = "http://127.0.0.1:9/";

const COUNT: &str = "window.__runs = (window.__runs || 0) + 1; var c = document.createElement('div'); c.className = 'app-card'; document.body.appendChild(c);";
const KINDS: [(&str, &str); 5] = [
    (
        "running",
        "window.bento = { doc: { format: 'x' } }",
    ),
    (
        "locked",
        "window.bento = { format: 'x', locked: true }",
    ),
    (
        "refused",
        "c.textContent = 'This file could not be opened'; window.bento = { format: 'x', refused: true }; throw new Error('app: unreadable file')",
    ),
    (
        "nothing",
        "throw new Error('app: crashed before publishing')",
    ),
    (
        "markup",
        "throw new Error('app: <img data-rig-injected src=\"data:,\"><b data-rig-injected>bold</b>')",
    ),
];
const VARIANTS: [(&str, bool, bool); 3] = [
    ("allowed", false, false),
    ("blob-only", true, false),
    ("meta", false, true),
];
const BLOB_ONLY: &str = r#"(() => {
  const append = Element.prototype.appendChild;
  Element.prototype.appendChild = function (n) {
    if (n && n.id === 'bento-rt-script') throw new Error('rig: inline script refused');
    return append.call(this, n);
  };
  window.Function = new Proxy(window.Function, { construct() { throw new Error('rig: Function refused') } });
})()"#;
const READ: &str = r#"({
  runs: window.__runs || 0,
  cards: document.querySelectorAll('.app-card').length,
  card: /every loader path/.test(document.body.innerText),
  path: window.bento?.loader?.path ?? null,
  injected: document.querySelectorAll('[data-rig-injected]').length,
  literal: /<img data-rig-injected/.test(document.body.innerText)
})"#;

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}

fn synthetic(body: &str) -> String {
    format!(
        "<!DOCTYPE html><html><head><meta charset=\"UTF-8\"><title>t</title>\n\
         <meta name=\"generator\" content=\"bento-slides\">\n\
         <script type=\"module\" crossorigin>var __bentoTransient = '[data-bento-transient]'; {body}</script>\n\
         <style rel=\"stylesheet\" crossorigin>#app{{color:red}}</style>\n\
         <script type=\"application/bento+json\" id=\"bento-doc\">{{\"format\":\"bento/slides\"}}</script></head>\n\
         <body><style>#bento-splash{{opacity:.5}}</style><div id=\"bento-splash\"><div>splash</div></div><div id=\"app\"></div></body></html>"
    )
}

fn check(results: &mut Vec<(bool, String)>, ok: bool, message: impl Into<String>) {
    let message = message.into();
    println!("  {}    {}", if ok { "ok" } else { "FAIL" }, message);
    results.push((ok, message));
}

pub fn handles(command: &str) -> bool {
    command == "test-shell-loader-published-browser"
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
        (LOADER, LOADER_PIN),
        (POSTBUILD, POSTBUILD_PIN),
    ] {
        let src = fs::read_to_string(root.join(file))?;
        if pin(&src) != want {
            return Err(invalid(format!(
                "{file} changed; review its body before updating the pin"
            )));
        }
    }
    // The native packer's loader and conformance gate must stay pinned too.
    shell_gate::check_authorities(root).map_err(invalid)?;

    let browser = Browser::launch()?;
    let mut results = vec![];
    for (variant, blob_only, meta) in VARIANTS {
        let mut routes = vec![];
        for (kind, body) in KINDS {
            let body = if meta {
                format!("const here = import.meta.url; {COUNT} {body}")
            } else {
                format!("{COUNT} {body}")
            };
            let shell = pack::pack_html(root, "slides", &synthetic(&body)).map_err(invalid)?;
            routes.push((
                format!("{ORIGIN}{variant}-{kind}.html"),
                200,
                "text/html; charset=utf-8".into(),
                shell.into_bytes(),
            ));
        }
        routes.push((
            ORIGIN.into(),
            200,
            "text/html; charset=utf-8".into(),
            b"<!doctype html><title>loader lab</title>".to_vec(),
        ));
        let mut page = browser.page()?;
        page.command("Page.enable", json!({}))?;
        page.command("Runtime.enable", json!({}))?;
        page.command("Page.bringToFront", json!({}))?;
        if blob_only {
            page.command(
                "Page.addScriptToEvaluateOnNewDocument",
                json!({"source": BLOB_ONLY}),
            )?;
        }
        page.set_mock_routes(routes)?;
        for (kind, _) in KINDS {
            let url = format!("{ORIGIN}{variant}-{kind}.html");
            page.command("Page.navigate", json!({"url": url}))?;
            page.wait("!!(window.bento && window.bento.loader) || /every loader path/.test(document.body.innerText)")?;
            page.evaluate("new Promise((r) => setTimeout(r, 200))")?;
            let r = page.evaluate(READ)?;
            let want_path = if blob_only || meta { "blob" } else { "inline" };
            let label = format!("{variant} / {kind}");
            if kind == "markup" {
                check(
                    &mut results,
                    r["card"].as_bool() == Some(true)
                        && r["injected"].as_i64() == Some(0)
                        && r["literal"].as_bool() == Some(true),
                    format!(
                        "{label}: the failure message is plain text — no element made from it, the markup shown as characters ({} element(s), literal {})",
                        r["injected"], r["literal"]
                    ),
                );
            } else if kind == "nothing" {
                check(
                    &mut results,
                    r["card"].as_bool() == Some(true) && r["path"].is_null(),
                    format!(
                        "{label}: the loader's failure card, and no path claimed ({} run(s))",
                        r["runs"]
                    ),
                );
            } else {
                let runs = match kind {
                    "running" | "locked" | "refused" => 1,
                    _ => 0,
                };
                let condition = r["runs"].as_i64() == Some(runs)
                    && r["cards"].as_i64() == Some(1)
                    && r["card"].as_bool() == Some(false)
                    && r["path"].as_str() == Some(want_path);
                check(
                    &mut results,
                    condition,
                    format!(
                        "{label}: ran once, one card of its own, no loader card, stopped at {want_path} (runs {}, cards {}, loader card {}, path {})",
                        r["runs"], r["cards"], r["card"], r["path"]
                    ),
                );
            }
        }
    }
    println!();
    let passed = results.iter().filter(|(ok, _)| *ok).count();
    println!("{passed}/{} checks passed", results.len());
    if machine {
        println!(
            "{}",
            json!({"command":"test-shell-loader-published-browser","passed":passed,"checks":results.len(),"failures":results.len()-passed})
        );
    }
    if passed != results.len() {
        return Err(invalid("shell loader published checks failed"));
    }
    Ok(())
}
