// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native counterpart of the rendered-DOM media autoplay rig.
//! Loads the erased transitive `slides/src/render.ts` + `model.ts` module
//! graph in real Chrome via loopback ESM routes and asks `hasAttribute`, the
//! exact DOM question Reveal asks, on audio and video with autoplay off/on.
use crate::{browser::Browser, type_i18n::pin, webext_id::strip::erase};
use regex::Regex;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    fs, io,
    path::Path,
};

const SOURCE: &str = "scripts/test-media-autoplay.ts";
const PIN: &str = "9668bf1eb210b9320479f08ff22d3dec290870e5f87f3ad0d7d3d8c66a3d80a7";
const GRAPH_PIN: &str = "5a9be7a446c5ac46803c8eb59cb394ee7912187aa272253a4558c160a999f07c";
const ORIGIN: &str = "http://127.0.0.1:9/";
const ROOTS: [&str; 2] = ["slides/src/render.ts", "slides/src/model.ts"];

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}

fn normalize(relative: &Path) -> String {
    let mut parts: Vec<&std::ffi::OsStr> = Vec::new();
    for part in relative.components() {
        use std::path::Component;
        match part {
            Component::Normal(s) => parts.push(s),
            Component::ParentDir => {
                parts.pop();
            }
            Component::CurDir | Component::RootDir | Component::Prefix(_) => {}
        }
    }
    parts
        .into_iter()
        .map(|s| s.to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}

fn resolve(root: &Path, from: &str, spec: &str) -> io::Result<String> {
    let base = Path::new(from)
        .parent()
        .ok_or_else(|| invalid(format!("no parent for {from}")))?
        .join(spec);
    let normalized = normalize(&base);
    for candidate in [
        normalized.clone(),
        format!("{normalized}.ts"),
        format!("{normalized}.js"),
        format!("{normalized}/index.ts"),
        format!("{normalized}/index.js"),
    ] {
        if root.join(&candidate).is_file() {
            return Ok(candidate);
        }
    }
    Err(invalid(format!(
        "{from}: unresolved relative import {spec:?}"
    )))
}

/// Collect the erased transitive module graph and rewrite relative imports
/// into absolute `/m/<path>.mjs` loopback routes.
fn graph(root: &Path) -> io::Result<(BTreeMap<String, String>, String)> {
    let import_re =
        Regex::new(r#"(?m)(\b(?:from|import)\s+)(?:'(\.[^']+)'|"(\.[^"]+)")"#).map_err(invalid)?;
    let mut queue: VecDeque<String> = ROOTS.iter().map(|s| (*s).to_string()).collect();
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut modules: BTreeMap<String, String> = BTreeMap::new();
    let mut lines: Vec<String> = vec![];
    while let Some(relative) = queue.pop_front() {
        if !seen.insert(relative.clone()) {
            continue;
        }
        let source = fs::read_to_string(root.join(&relative))?;
        lines.push(format!("{}  {relative}", pin(&source)));
        let erased = erase(&source, &relative)?;
        let mut body = String::new();
        let mut last = 0;
        for caps in import_re.captures_iter(&erased) {
            let whole = caps.get(0).unwrap();
            body.push_str(&erased[last..whole.start()]);
            let quote = if caps.get(2).is_some() { "'" } else { "\"" };
            let spec = caps.get(2).or_else(|| caps.get(3)).unwrap();
            let target = resolve(root, &relative, spec.as_str())?;
            if !seen.contains(&target) {
                queue.push_back(target.clone());
            }
            body.push_str(&format!(
                "{}{}/m/{}.mjs{}",
                &caps[1],
                quote,
                target.trim_end_matches(".js").trim_end_matches(".ts"),
                quote
            ));
            last = whole.end();
        }
        body.push_str(&erased[last..]);
        let route = relative.trim_end_matches(".ts").trim_end_matches(".js");
        modules.insert(format!("/m/{route}.mjs"), body);
    }
    lines.sort();
    let actual = format!("{:x}", Sha256::digest(lines.join("\n").as_bytes()));
    if actual != GRAPH_PIN {
        return Err(invalid(format!(
            "media autoplay module graph changed ({} files); review before updating the pin",
            lines.len()
        )));
    }
    Ok((modules, actual))
}

const HARNESS: &str = r#"(async () => {
  let renderElement, newDoc, defaultMedia;
  try {
    ({ renderElement } = await import('/m/slides/src/render.mjs'));
    ({ newDoc, defaultMedia } = await import('/m/slides/src/model.mjs'));
  } catch (e) {
    return 'IMPORT-ERROR ' + (e && e.stack ? e.stack : String(e));
  }
  const doc = newDoc();
  const attrOf = (kind, autoplay) => {
    const el = defaultMedia(kind, 'data:audio/mpeg;base64,AAAA', { autoplay });
    const node = renderElement(el, doc, { liveMedia: true });
    document.body.appendChild(node);
    const media = node.querySelector(kind);
    if (!media) return 'NO-ELEMENT';
    return media.hasAttribute('data-autoplay')
      ? 'present:' + JSON.stringify(media.getAttribute('data-autoplay'))
      : 'absent';
  };
  const out = [
    'audio-off=' + attrOf('audio', false),
    'audio-on=' + attrOf('audio', true),
    'video-off=' + attrOf('video', false),
    'video-on=' + attrOf('video', true),
  ];
  const marker = document.createElement('div');
  marker.id = 'bento-results';
  marker.textContent = out.join(' | ');
  document.body.appendChild(marker);
  return marker.textContent;
})()"#;

pub fn handles(command: &str) -> bool {
    command == "test-media-autoplay"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(invalid(format!("unexpected argument: {other}"))),
        }
    }
    let src = fs::read_to_string(root.join(SOURCE))?;
    if pin(&src) != PIN {
        return Err(invalid(format!(
            "{SOURCE} changed; review its body before updating the pin"
        )));
    }
    let (modules, _) = graph(root)?;
    // Prefix-matched routes: specific module routes FIRST, HTML fallback LAST.
    let mut routes = vec![];
    for (route, body) in &modules {
        routes.push((
            format!("{ORIGIN}{}", route.trim_start_matches('/')),
            200,
            "text/javascript; charset=utf-8".into(),
            body.as_bytes().to_vec(),
        ));
    }
    routes.push((
        ORIGIN.into(),
        200,
        "text/html; charset=utf-8".into(),
        b"<!doctype html><meta charset=\"utf-8\"><title>bento autoplay probe</title><body></body>"
            .to_vec(),
    ));
    let browser = Browser::launch()?;
    let mut page = browser.page()?;
    page.set_mock_routes(routes)?;
    page.command("Page.navigate", json!({"url": ORIGIN}))?;
    page.wait("document.readyState === 'complete'")?;
    let report = page.evaluate(HARNESS)?;
    let text = report
        .as_str()
        .ok_or_else(|| invalid("autoplay probe did not return text"))?;
    let results_map: BTreeMap<&str, &str> = text
        .split(" | ")
        .filter_map(|part| part.split_once('='))
        .collect();
    let mut results = vec![];
    let mut check = |ok: bool, message: &str| {
        println!("  {}    {}", if ok { "ok" } else { "FAIL" }, message);
        results.push((ok, message.to_string()));
    };
    check(
        results_map.len() == 4,
        &format!("the probe ran and reported ({text})"),
    );
    let off = |key: &str| results_map.get(key).copied().unwrap_or("MISSING");
    check(
        off("audio-off") == "absent",
        &format!(
            "audio with Autoplay OFF carries NO data-autoplay at all (got {})",
            off("audio-off")
        ),
    );
    check(
        off("video-off") == "absent",
        &format!(
            "video with Autoplay OFF carries NO data-autoplay at all (got {})",
            off("video-off")
        ),
    );
    check(
        off("audio-on") == "present:\"1\"",
        &format!(
            "audio with Autoplay ON still carries data-autoplay=\"1\" (got {})",
            off("audio-on")
        ),
    );
    check(
        off("video-on") == "present:\"1\"",
        &format!(
            "video with Autoplay ON still carries data-autoplay=\"1\" (got {})",
            off("video-on")
        ),
    );
    check(
        off("audio-off") != "present:\"\"" && off("video-off") != "present:\"\"",
        "and specifically not the empty attribute Reveal treats as \"yes\"",
    );
    let egress = page.take_mock_log();
    let unexpected: Vec<&String> = egress.iter().filter(|u| !u.starts_with(ORIGIN)).collect();
    check(
        unexpected.is_empty(),
        &format!(
            "no egress outside the lab origin ({} requests)",
            egress.len()
        ),
    );
    let passed = results.iter().filter(|(ok, _)| *ok).count();
    println!("\n{passed}/{} checks passed", results.len());
    if machine {
        println!(
            "{}",
            json!({"command":"test-media-autoplay","passed":passed,"checks":results.len(),"failures":results.len()-passed})
        );
    }
    if passed != results.len() {
        return Err(invalid("media autoplay checks failed"));
    }
    Ok(())
}
