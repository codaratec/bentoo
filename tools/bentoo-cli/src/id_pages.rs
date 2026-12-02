// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native text-only identity pages. Facts are supplied by the maintainer;
//! placeholders can only be written to an explicit local preview directory.
use crate::{check_runner::current_recipe, release_pins::js_space, site_host};
use regex::Regex;
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{self, Read},
    path::{Component, Path, PathBuf},
};

pub const FACT_KEYS: [&str; 11] = [
    "CONTROLLER",
    "CONTACT_EMAIL",
    "EFFECTIVE_DATE",
    "LEGAL_BASIS",
    "RIGHTS_JURISDICTION",
    "CHILDREN",
    "PROCESSORS",
    "DELETION_RETENTION",
    "DELETE_URL",
    "SETUP_TIMES_RETENTION",
    "DELETION_RECORD_RETENTION",
];
pub const PAGES: [(&str, &str, &str); 2] = [
    (
        "privacy",
        "site-src/id-privacy.html",
        "id/privacy/index.html",
    ),
    ("delete", "site-src/id-delete.html", "id/delete/index.html"),
];
const AUTHORITY: &str = "50e7bb081751daeaf8560abcbe9efcd849063788b24d1a87915c53ac7368345e";
// JS regular expressions without /u have ASCII word boundaries and case folding,
// but \s still uses the complete ECMA-262 WhiteSpace/LineTerminator set.
const WS_CHARS: &str =
    r"\x09-\x0d\x20\u{a0}\u{1680}\u{2000}-\u{200a}\u{2028}\u{2029}\u{202f}\u{205f}\u{3000}\u{feff}";
fn whitespace() -> String {
    format!("[{WS_CHARS}]")
}
fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}
fn regex(pattern: &str) -> Regex {
    Regex::new(pattern).expect("constant identity page regex")
}
fn placeholder(text: &str) -> Option<String> {
    regex(r"__[A-Z0-9_]+__")
        .find(text)
        .map(|m| m.as_str().to_owned())
}
pub fn check_page(name: &str, html: &str) -> io::Result<()> {
    let ws = whitespace();
    if regex(&format!(r"(?i-u:\bsrc){ws}*=")).is_match(html) {
        return Err(invalid(format!(
            "{name}: no external resources on this page"
        )));
    }
    if let Some(m) =
        regex(r"<(?i-u:(script|form|input|textarea|select|button|iframe|object|embed)\b)")
            .captures(html)
    {
        return Err(invalid(format!(
            "{name}: these pages are text, refusing <{}>",
            m[1].to_ascii_lowercase()
        )));
    }
    if regex(&format!(r"{ws}(?i-u:on[a-z]+){ws}*=")).is_match(html) {
        return Err(invalid(format!("{name}: no event-handler attributes")));
    }
    let planned = regex(r"(?i-u:<([a-z0-9]+)\b)[^>]*(?i-u:\bdata-planned\b)[^>]*>");
    let label = regex(&format!(r#"\A{ws}*<span class="planned">Planned</span>"#));
    let mut offset = 0;
    while let Some(m) = planned.captures(&html[offset..]) {
        let end = offset + m.get(0).unwrap().end();
        let body = &html[end..];
        // The original global expression consumes at most 60 UTF-16 units of
        // following text, including when a second planned tag falls inside it.
        let mut units = 0;
        let mut consumed = 0;
        for (index, ch) in body.char_indices() {
            if units >= 60 {
                break;
            }
            units += ch.len_utf16();
            consumed = index + ch.len_utf8();
        }
        let good = label
            .find(body)
            .is_some_and(|label| body[..label.end()].encode_utf16().count() <= 60);
        if !good {
            return Err(invalid(format!(
                "{name}: a data-planned <{}> must open with its \"Planned\" label",
                &m[1]
            )));
        }
        offset = end + consumed;
    }
    Ok(())
}
fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
pub fn build(
    sources: &BTreeMap<String, String>,
    facts: &Map<String, Value>,
    preview: bool,
) -> io::Result<BTreeMap<String, String>> {
    for key in FACT_KEYS {
        if let Some(value) = facts.get(key) {
            if !value.as_str().is_some_and(|text| {
                !text.trim_matches(js_space).is_empty() && placeholder(text).is_none()
            }) {
                return Err(invalid(format!("fact {key} must be non-empty text")));
            }
        }
    }
    for key in facts.keys() {
        if !FACT_KEYS.contains(&key.as_str()) {
            return Err(invalid(format!("unknown fact {key}")));
        }
    }
    if let Some(url) = facts.get("DELETE_URL").and_then(Value::as_str) {
        if !regex(&format!(
            r#"\Ahttps://[a-z0-9.-]+\.bento\.page/[^\x22<>{WS_CHARS}]*\z"#
        ))
        .is_match(url)
        {
            return Err(invalid(
                "fact DELETE_URL must be an https:// address on bento.page",
            ));
        }
    }
    let mut output = BTreeMap::new();
    for (name, _, _) in PAGES {
        let mut html = sources
            .get(name)
            .ok_or_else(|| invalid(format!("missing {name} page source")))?
            .clone();
        check_page(name, &html)?;
        for key in FACT_KEYS {
            if let Some(value) = facts.get(key).and_then(Value::as_str) {
                html = html.replace(&format!("__{key}__"), &escape(value));
            }
        }
        if !preview {
            if let Some(left) = placeholder(&html) {
                return Err(invalid(format!(
                    "{name} page still contains {left} — refusing to build it for publishing"
                )));
            }
        }
        output.insert(name.to_owned(), html);
    }
    Ok(output)
}
fn read_text(path: &Path) -> io::Result<String> {
    let file = fs::File::open(site_host::plain_path(path, false)?)?;
    if file.metadata()?.len() > 4 * 1024 * 1024 {
        return Err(invalid("identity page input exceeds 4 MiB"));
    }
    let mut text = String::new();
    file.take(4 * 1024 * 1024 + 1).read_to_string(&mut text)?;
    if text.len() > 4 * 1024 * 1024 {
        return Err(invalid("identity page input grew beyond 4 MiB"));
    }
    Ok(text)
}
fn sources(root: &Path) -> io::Result<BTreeMap<String, String>> {
    let authority = read_text(&root.join("scripts/build-id-pages.mjs"))?.replace("\r\n", "\n");
    if format!("{:x}", Sha256::digest(authority.as_bytes())) != AUTHORITY {
        return Err(invalid(
            "identity page builder changed; review and port its complete rules before rebuilding",
        ));
    }
    PAGES
        .iter()
        .map(|(name, path, _)| Ok((name.to_string(), read_text(&root.join(path))?)))
        .collect()
}
// Validate all existing ancestors before creating any output directories. Unlike
// the old CLI's slash-only check, Windows junctions and normalized site paths
// cannot turn an explicitly marked preview into a publishable page.
fn output_directory(path: &Path, preview: bool) -> io::Result<PathBuf> {
    let absolute = std::path::absolute(path)?;
    let mut normalized = PathBuf::new();
    for part in absolute.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                normalized.pop();
            }
            _ => normalized.push(part.as_os_str()),
        }
    }
    if preview
        && normalized.components().any(
            |part| matches!(part, Component::Normal(name) if name.eq_ignore_ascii_case("site")),
        )
    {
        return Err(invalid("--preview never writes into site/"));
    }
    let mut ancestor = normalized.as_path();
    while !ancestor.try_exists()? {
        ancestor = ancestor
            .parent()
            .ok_or_else(|| invalid("output has no existing ancestor"))?;
    }
    let canonical = site_host::plain_path(ancestor, true)?;
    Ok(canonical.join(normalized.strip_prefix(ancestor).map_err(invalid)?))
}
pub fn run(args: &[String], default_root: &Path) -> io::Result<()> {
    if args.len() == 2 && matches!(args[1].as_str(), "--help" | "-h") {
        println!("bentoo id-pages --facts FILE --out DIRECTORY [--root PATH]\nbentoo id-pages --preview DIRECTORY [--facts FILE] [--root PATH]\nBuilds two local text-only pages. Preview placeholders stay visible; no publication.");
        return Ok(());
    }
    let mut root = default_root.to_path_buf();
    let (mut facts_file, mut output, mut preview_dir) = (None, None, None);
    let mut seen = BTreeSet::new();
    let mut at = 1;
    while at < args.len() {
        let flag = args[at].as_str();
        if !seen.insert(flag) {
            return Err(invalid(format!("duplicate {flag}")));
        }
        if !matches!(flag, "--root" | "--facts" | "--out" | "--preview") {
            return Err(invalid(format!("unknown id-pages option {flag}")));
        }
        let value = args
            .get(at + 1)
            .filter(|s| !s.is_empty() && !s.starts_with('-'))
            .ok_or_else(|| invalid(format!("{flag} needs a path")))?;
        match flag {
            "--root" => root = value.into(),
            "--facts" => facts_file = Some(PathBuf::from(value)),
            "--out" => output = Some(PathBuf::from(value)),
            "--preview" => preview_dir = Some(PathBuf::from(value)),
            _ => unreachable!(),
        }
        at += 2;
    }
    if output.is_some() && preview_dir.is_some() {
        return Err(invalid("--out conflicts with --preview"));
    }
    let preview = preview_dir.is_some();
    let directory = preview_dir
        .or(output)
        .ok_or_else(|| invalid("id-pages requires an explicit --out or --preview directory"))?;
    let root = root.canonicalize()?;
    current_recipe(&root)?;
    let source = sources(&root)?;
    let facts = match facts_file {
        Some(path) => serde_json::from_str::<Value>(&read_text(&root.join(path))?)
            .map_err(invalid)?
            .as_object()
            .cloned()
            .ok_or_else(|| invalid("facts must be a JSON object"))?,
        None => Map::new(),
    };
    let pages = build(&source, &facts, preview)?;
    let directory = output_directory(&root.join(directory), preview)?;
    if directory.starts_with(root.join("site-src")) {
        return Err(invalid("id-pages cannot overwrite authored site sources"));
    }
    // Finish every semantic check before any output mutation, then replace each
    // managed file atomically. Unrelated content is retained.
    for (_, _, route) in PAGES {
        let target = directory.join(route);
        output_directory(target.parent().unwrap(), false)?;
        if fs::symlink_metadata(&target).is_ok() {
            site_host::plain_path(&target, false)?;
        }
    }
    for (name, _, route) in PAGES {
        let target = directory.join(route);
        fs::create_dir_all(target.parent().unwrap())?;
        site_host::plain_path(target.parent().unwrap(), true)?;
        site_host::atomic_write(&target, pages[name].as_bytes())?;
        println!(
            "bentoo/id {name} page → {}{}",
            target.display(),
            if preview {
                " (PREVIEW: placeholders visible)"
            } else {
                ""
            }
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .canonicalize()
            .unwrap()
    }
    fn facts() -> Map<String, Value> {
        let mut facts: Map<String, Value> = FACT_KEYS
            .iter()
            .map(|key| {
                (
                    key.to_string(),
                    Value::String(format!("fact-{}", key.to_ascii_lowercase())),
                )
            })
            .collect();
        facts.insert("CONTACT_EMAIL".into(), json!("privacy@bento.page"));
        facts.insert(
            "DELETE_URL".into(),
            json!("https://signin.id.bento.page/delete"),
        );
        facts
    }
    fn outcome(
        source: &BTreeMap<String, String>,
        facts: &Map<String, Value>,
        preview: bool,
    ) -> Value {
        match build(source, facts, preview) {
            Ok(pages) => json!({"ok":true,"pages":pages}),
            Err(error) => json!({"ok":false,"error":error.to_string()}),
        }
    }
    fn cases() -> Vec<Value> {
        let source = sources(&root()).unwrap();
        let full = facts();
        let mut rows = vec![
            json!({"sources":source,"facts":full,"preview":false}),
            json!({"sources":source,"facts":{},"preview":true}),
            json!({"sources":source,"facts":{},"preview":false}),
        ];
        for key in FACT_KEYS {
            let mut missing = full.clone();
            missing.remove(key);
            rows.push(json!({"sources":source,"facts":missing}));
            for bad in [
                json!(""),
                json!(" \u{feff}\u{a0}"),
                json!("__NEEDS_REVIEW__"),
                json!(false),
                Value::Null,
                json!(12),
                json!([]),
                json!({}),
            ] {
                let mut changed = full.clone();
                changed.insert(key.into(), bad);
                rows.push(json!({"sources":source,"facts":changed}));
            }
        }
        for value in [
            "javascript:alert(1)",
            "http://signin.id.bento.page/delete",
            "https://evil.example/delete",
            "https://bento.page.evil.example/x",
            "https://bento.page/delete",
            "https://a.bento.page/x\n",
            "https://a.bento.page/x\r\n",
            "https://a.bento.page/x\u{2028}",
            "https://a.bento.page/x\u{85}",
            "https://a.bento.page/x\u{feff}",
            "https://a.bento.page/x\u{a0}",
            "https://A.bento.page/x",
            "https://a.bento.page/",
            "https://a.bento.page/x?one=1&two=2",
        ] {
            let mut changed = full.clone();
            changed.insert("DELETE_URL".into(), json!(value));
            rows.push(json!({"sources":source,"facts":changed}));
        }
        let mut unknown = full.clone();
        unknown.insert("TOMBSTONE_RETENTION".into(), json!("x"));
        rows.push(json!({"sources":source,"facts":unknown}));
        let mut escaped = full.clone();
        escaped.insert("CONTROLLER".into(), json!("A & B <script>\"' 😀"));
        rows.push(json!({"sources":source,"facts":escaped}));
        for snippet in [
            "<script>1</script>",
            "<SCRIPT>1</SCRIPT>",
            "<ſcript>x</ſcript>",
            "<form></form>",
            "<input>",
            "<textarea></textarea>",
            "<select></select>",
            "<button>x</button>",
            "<iframe></iframe>",
            "<object></object>",
            "<embed>",
            "<img src='x'>",
            "<p data-src='x'>x</p>",
            "<p 一src='x'>x</p>",
            "<p asrc='x'>x</p>",
            "<p onclick='x'>x</p>",
            "<p onſubmit='x'>x</p>",
            "<p onClick\u{feff}='x'>x</p>",
            "<p onClick\u{85}='x'>x</p>",
            "<p>Write <b>on</b> paper = fine</p>",
            "<p data-planned>Later</p>",
            "<p data-planned><span class=\"planned\">Soon</span></p>",
            "<p data-planned><span class=\"planned\">Planned</span></p>",
            "<P DATA-PLANNED><span class=\"planned\">Planned</span></P>",
            "<p data-planned>\u{feff}<span class=\"planned\">Planned</span></p>",
            "<p data-planned>\u{85}<span class=\"planned\">Planned</span></p>",
            "<p data-planned>😀<span class=\"planned\">Planned</span></p>",
            "<p data-planned><span class=\"planned\">Planned</span><p data-planned>nested</p>",
        ] {
            let changed = BTreeMap::from([
                ("privacy".to_string(), snippet.to_string()),
                ("delete".to_string(), "<p>delete</p>".to_string()),
            ]);
            rows.push(json!({"sources":changed,"facts":full}));
        }
        for n in [24, 25, 26, 27, 28, 29, 30, 60, 61] {
            let changed = BTreeMap::from([
                (
                    "privacy".to_string(),
                    format!(
                        "<p data-planned>{}<span class=\"planned\">Planned</span></p>",
                        " ".repeat(n)
                    ),
                ),
                ("delete".to_string(), "<p>delete</p>".to_string()),
            ]);
            rows.push(json!({"sources":changed,"facts":full}));
        }
        rows
    }
    #[test]
    fn id_pages_preserve_facts_and_text_only_rules() {
        let source = sources(&root()).unwrap();
        let built = build(&source, &facts(), false).unwrap();
        assert_eq!(built.len(), 2);
        assert!(built.values().all(|text| placeholder(text).is_none()));
        assert!(build(&source, &Map::new(), false).is_err());
        assert_eq!(build(&source, &Map::new(), true).unwrap(), source);
        for key in FACT_KEYS {
            let mut changed = facts();
            changed.remove(key);
            assert!(
                build(&source, &changed, false)
                    .unwrap_err()
                    .to_string()
                    .contains(&format!("__{key}__")),
                "{key}"
            );
        }
        let mut escaped = facts();
        escaped.insert("CONTROLLER".into(), json!("A & B <script>\"'"));
        assert!(build(&source, &escaped, false).unwrap()["privacy"]
            .contains("A &amp; B &lt;script&gt;&quot;'"));
    }
    #[test]
    fn id_pages_output_paths_refuse_normalized_site_previews_and_authored_links() {
        let stage = crate::frontend::Stage::new().unwrap();
        for name in [
            "site",
            "site/preview",
            "nested/../site",
            "nested/site/.",
            "SITE",
            "SITE/subdir",
        ] {
            assert!(
                output_directory(&stage.path.join(name), true).is_err(),
                "{name}"
            );
        }
        assert!(!stage.path.join("site").exists());
        let good = output_directory(&stage.path.join("preview"), true).unwrap();
        assert!(!good.exists());
        #[cfg(windows)]
        let linked = std::os::windows::fs::symlink_dir(&stage.path, stage.path.join("link"));
        #[cfg(unix)]
        let linked = std::os::unix::fs::symlink(&stage.path, stage.path.join("link"));
        if linked.is_ok() {
            assert!(output_directory(&stage.path.join("link/output"), false).is_err());
        }
    }
    #[test]
    fn id_pages_authority_pin_is_reviewed_and_crlf_stable() {
        let source = fs::read_to_string(root().join("scripts/build-id-pages.mjs"))
            .unwrap()
            .replace("\r\n", "\n");
        let digest = |text: &str| {
            format!(
                "{:x}",
                Sha256::digest(text.replace("\r\n", "\n").as_bytes())
            )
        };
        assert_eq!(digest(&source), AUTHORITY);
        assert_eq!(digest(&source.replace('\n', "\r\n")), AUTHORITY);
        assert_ne!(
            digest(&format!("{source}\nthrow new Error('unported rule');")),
            AUTHORITY
        );
    }
    #[test]
    fn id_pages_actual_cli_validates_both_pages_before_writing_and_keeps_other_files() {
        let stage = crate::frontend::Stage::new().unwrap();
        let out = stage.path.join("output");
        let path = |path: &Path| path.to_string_lossy().to_string();
        let args = vec!["id-pages".to_string(), "--out".to_string(), path(&out)];
        assert!(run(&args, &root())
            .unwrap_err()
            .to_string()
            .contains("refusing"));
        assert!(!out.exists());
        let facts_file = stage.path.join("facts.json");
        fs::write(&facts_file, serde_json::to_vec(&facts()).unwrap()).unwrap();
        fs::create_dir(&out).unwrap();
        fs::write(out.join("keep.txt"), "retained").unwrap();
        let args = vec![
            "id-pages".to_string(),
            "--out".to_string(),
            path(&out),
            "--facts".to_string(),
            path(&facts_file),
        ];
        run(&args, &root()).unwrap();
        let expected = build(&sources(&root()).unwrap(), &facts(), false).unwrap();
        for (name, _, route) in PAGES {
            assert_eq!(fs::read_to_string(out.join(route)).unwrap(), expected[name]);
        }
        assert_eq!(
            fs::read_to_string(out.join("keep.txt")).unwrap(),
            "retained"
        );
        let preview = stage.path.join("preview");
        run(
            &["id-pages".into(), "--preview".into(), path(&preview)],
            &root(),
        )
        .unwrap();
        assert_eq!(
            fs::read_to_string(preview.join(PAGES[0].2)).unwrap(),
            sources(&root()).unwrap()["privacy"]
        );
        let forbidden = stage.path.join("site/preview");
        assert!(run(
            &["id-pages".into(), "--preview".into(), path(&forbidden)],
            &root()
        )
        .is_err());
        assert!(!stage.path.join("site").exists());
        for tail in [
            vec!["--out", "x", "--preview", "y"],
            vec!["--out", "x", "--out", "y"],
            vec!["--facts"],
            vec!["--unknown", "x"],
            vec![],
        ] {
            let mut args = vec!["id-pages".to_string()];
            args.extend(tail.into_iter().map(String::from));
            assert!(run(&args, &root()).is_err());
        }
    }
    #[test]
    #[ignore = "requires real Chrome; compares the complete original builder rules without Node"]
    fn id_pages_original_builder_browser_parity() {
        let source = fs::read_to_string(root().join("scripts/build-id-pages.mjs"))
            .unwrap()
            .replace("\r\n", "\n");
        assert_eq!(
            format!("{:x}", Sha256::digest(source.as_bytes())),
            AUTHORITY
        );
        let original = source
            .split_once("export const FACT_KEYS")
            .unwrap()
            .1
            .split_once("\nfunction main(")
            .unwrap()
            .0;
        let original = format!("const FACT_KEYS{}", original)
            .replace("export const ", "const ")
            .replace("export function ", "function ");
        let rows = cases();
        let browser = crate::browser::Browser::launch().unwrap();
        let mut page = browser.page().unwrap();
        let expression = format!("(()=>{{{original}\nconst rows={}; return rows.map(row=>{{try{{return {{ok:true,pages:build(row)}}}}catch(error){{return {{ok:false,error:String(error.message)}}}}}})}})()",serde_json::to_string(&rows).unwrap());
        let expected = page.evaluate(&expression).unwrap();
        for (index, (row, expected)) in rows.iter().zip(expected.as_array().unwrap()).enumerate() {
            let source: BTreeMap<String, String> =
                serde_json::from_value(row["sources"].clone()).unwrap();
            let actual = outcome(
                &source,
                row["facts"].as_object().unwrap(),
                row["preview"].as_bool().unwrap_or(false),
            );
            assert_eq!(
                &actual, expected,
                "original builder parity case {index}: {row}"
            );
        }
        use base64::{engine::general_purpose::STANDARD, Engine};
        for (name, html) in build(&sources(&root()).unwrap(), &facts(), false).unwrap() {
            page.command("Page.navigate", json!({"url":format!("data:text/html;base64,{}", STANDARD.encode(html.as_bytes()))})).unwrap();
            let rendered = page.evaluate("(async()=>{for(let i=0;i<100&&!document.querySelector('main h1');i++)await new Promise(r=>setTimeout(r,10));return {heading:document.querySelector('main h1')?.textContent,lang:document.documentElement.lang,active:document.querySelectorAll('script,form,input,textarea,select,button,iframe,object,embed,[src]').length,unresolved:/__[A-Z0-9_]+__/.test(document.body.innerText),planned:[...document.querySelectorAll('[data-planned]')].every(e=>e.firstElementChild?.className==='planned'&&e.firstElementChild.textContent==='Planned'),height:document.querySelector('main')?.getBoundingClientRect().height}})()").unwrap();
            assert_eq!(rendered["lang"], "en", "{name}");
            assert_eq!(rendered["active"], 0, "{name}");
            assert_eq!(rendered["unresolved"], false, "{name}");
            assert_eq!(rendered["planned"], true, "{name}");
            assert!(
                rendered["heading"].as_str().is_some_and(|h| !h.is_empty()),
                "{name}"
            );
            assert!(
                rendered["height"].as_f64().is_some_and(|h| h > 500.),
                "{name}"
            );
        }
        println!(
            "identity pages: {} complete-original-builder parity cases",
            rows.len()
        );
    }
}
