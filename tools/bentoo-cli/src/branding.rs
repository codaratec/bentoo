// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native counterpart of the product presentation / legacy compatibility gate.
//! Uses SWC AST parsing for parsed string literals in catalogs and UI sources,
//! matching the pinned JavaScript rig's regexes and exemptions exactly.
use crate::i18n_catalog::{invalid, parse};
use regex::Regex;
use sha2::{Digest, Sha256};
use std::{collections::BTreeSet, fs, io, path::Path};
use swc_ecma_ast::{Callee, Expr, Lit, Prop, PropName};
use swc_ecma_visit::{Visit, VisitWith};

const SOURCE: &str = "scripts/test-branding.mjs";
const PIN: &str = "6c7f088ab127c5149b40125f1b43016ab427cd2509e1efa96b64c6053a112672";
const APPS: [&str; 8] = [
    "slides", "spaces", "dash", "type", "draw", "form", "talk", "mail",
];
const LEGACY: [(&str, &str, &str); 5] = [
    (
        "form/src/seal.ts",
        "const INFO = 'bento/form/seal/v1'",
        "answer-encryption HKDF domain",
    ),
    (
        "home/desktop/host/src/main.rs",
        ".register_uri_scheme_protocol(\"bento\",",
        "installed desktop URI scheme",
    ),
    (
        "home/desktop/host/tauri.conf.json",
        "\"identifier\": \"page.bento.home\"",
        "installed desktop bundle identity",
    ),
    (
        "site-src/landing.html",
        "bento-slides@bento",
        "published plugin installation identifier",
    ),
    (
        "site-src/landing.html",
        "\"bento/slides\"",
        "JSON format example",
    ),
];

fn pin(source: &str) -> String {
    format!(
        "{:x}",
        Sha256::digest(source.replace("\r\n", "\n").as_bytes())
    )
}
fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}
fn presentation(text: &str, url: &Regex, api: &Regex, fmt: &Regex) -> String {
    let s = text.replace("The Bento authors", "");
    let s = url.replace_all(&s, "");
    let s = api.replace_all(&s, "");
    let s = fmt.replace_all(&s, "");
    s.replace("bento-slides@bento", "")
}
/// Exact equivalent of the pinned `oldBrand` regex (no lookbehind/lookahead).
fn old_brand(text: &str) -> bool {
    let bytes = text.as_bytes();
    for i in 0..bytes.len().saturating_sub(4) {
        if !bytes[i..i + 5].eq_ignore_ascii_case(b"bento") {
            continue;
        }
        if text[..i]
            .chars()
            .next_back()
            .is_some_and(|c| is_word(c) || matches!(c, '.' | ':' | '/' | '@' | '-'))
        {
            continue;
        }
        let rest = &text[i + 5..];
        if let Some(after) = rest.strip_prefix('/') {
            for app in [
                "slides", "spaces", "dash", "type", "draw", "form", "talk", "mail", "home",
                "vault", "id",
            ] {
                if let Some(tail) = after.strip_prefix(app) {
                    let next = tail.chars().next();
                    if next.is_none_or(|c| !is_word(c)) {
                        return true;
                    }
                }
            }
            if after.starts_with('.') {
                return true;
            }
        }
        match rest.chars().next() {
            None => return true,
            Some(c) if !is_word(c) && !matches!(c, '.' | ':' | '/' | '-') => return true,
            _ => {}
        }
    }
    false
}

/// Equivalent of `/<(script|style|pre|code)\b[^>]*>[\s\S]*?<\/\1>/gi` removal,
/// without backreferences.
fn strip_blocks(src: &str, open: &Regex) -> String {
    let lower = src.to_ascii_lowercase();
    let mut out = String::new();
    let mut pos = 0;
    for m in open.find_iter(&lower) {
        if m.start() < pos {
            continue;
        }
        out.push_str(&src[pos..m.start()]);
        let tag = lower[m.start() + 1..m.end()]
            .split(|c: char| c.is_whitespace() || c == '>')
            .next()
            .unwrap_or("");
        let close_needle = format!("</{tag}");
        if let Some(rel) = lower[m.end()..].find(&close_needle) {
            pos = m.end() + rel + close_needle.len();
        } else {
            pos = m.end();
            out.push_str(&src[m.start()..m.end()]);
        }
    }
    out.push_str(&src[pos..]);
    out
}

fn literal_text(expr: &Expr) -> Option<String> {
    match expr {
        Expr::Lit(Lit::Str(s)) => Some(s.value.to_string_lossy().into_owned()),
        Expr::Tpl(t) if t.exprs.is_empty() => t.quasis.first().map(|q| {
            q.cooked
                .as_ref()
                .map(|c| c.to_string_lossy().into_owned())
                .unwrap_or_else(|| q.raw.to_string())
        }),
        _ => None,
    }
}

struct Catalog {
    keys: BTreeSet<String>,
    values: Vec<(String, String)>,
}
impl Visit for Catalog {
    fn visit_prop(&mut self, n: &Prop) {
        if let Prop::KeyValue(kv) = n {
            let key = match &kv.key {
                PropName::Str(s) => Some(s.value.to_string_lossy().into_owned()),
                PropName::Ident(i) => Some(i.sym.to_string()),
                PropName::Num(num) => Some(num.value.to_string()),
                _ => None,
            };
            if let (Some(key), Some(value)) = (key, literal_text(&kv.value)) {
                self.keys.insert(key.clone());
                self.values.push((key, value));
            }
        }
        n.visit_children_with(self);
    }
}

struct UiLiterals<'a> {
    file: &'a str,
    translation_keys: &'a BTreeSet<String>,
    technical: &'a BTreeSet<String>,
    url_re: &'a Regex,
    api_re: &'a Regex,
    fmt_re: &'a Regex,
    format_re: &'a Regex,
    format_colon_re: &'a Regex,
    results: &'a mut Vec<(bool, String)>,
    in_t_first: bool,
}
impl Visit for UiLiterals<'_> {
    fn visit_expr(&mut self, n: &Expr) {
        let saved = self.in_t_first;
        if let Some(text) = literal_text(n) {
            let is_format = self.format_re.is_match(&text) || self.format_colon_re.is_match(&text);
            if !is_format
                && !self.in_t_first
                && !self.translation_keys.contains(&text)
                && !self.technical.contains(&text)
            {
                self.results.push((
                    !old_brand(&presentation(&text, self.url_re, self.api_re, self.fmt_re)),
                    format!(
                        "{}: old brand in UI literal {}",
                        self.file,
                        serde_json::to_string(&text.chars().take(100).collect::<String>())
                            .unwrap_or_default()
                    ),
                ));
            }
        }
        n.visit_children_with(self);
        self.in_t_first = saved;
    }
    fn visit_call_expr(&mut self, n: &swc_ecma_ast::CallExpr) {
        let saved = self.in_t_first;
        let is_t = matches!(&n.callee, Callee::Expr(e) if matches!(&**e, Expr::Ident(i) if i.sym.as_ref() == "t"));
        self.in_t_first = false;
        n.callee.visit_with(self);
        for (i, arg) in n.args.iter().enumerate() {
            self.in_t_first = is_t && i == 0;
            arg.visit_with(self);
        }
        self.in_t_first = saved;
    }
}

struct UiScan<'a> {
    root: &'a Path,
    translation_keys: &'a BTreeSet<String>,
    technical: &'a [(&'a str, BTreeSet<String>)],
    url: &'a Regex,
    api: &'a Regex,
    fmt: &'a Regex,
    format: &'a Regex,
    format_colon: &'a Regex,
}
impl UiScan<'_> {
    fn walk(&self, dir: &Path, results: &mut Vec<(bool, String)>) -> io::Result<()> {
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if path.is_dir() {
                if !["i18n", "sync"].contains(&name.as_str()) {
                    self.walk(&path, results)?;
                }
                continue;
            }
            if !name.ends_with(".ts") || name == "model.ts" || name == "store.ts" {
                continue;
            }
            let file = path
                .strip_prefix(self.root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            let technical_for_file = self
                .technical
                .iter()
                .find(|(f, _)| *f == file)
                .map(|(_, set)| set);
            let empty = BTreeSet::new();
            let src = fs::read_to_string(&path)?;
            let module = parse(&src, &file)?;
            module.visit_with(&mut UiLiterals {
                file: &file,
                translation_keys: self.translation_keys,
                technical: technical_for_file.unwrap_or(&empty),
                url_re: self.url,
                api_re: self.api,
                fmt_re: self.fmt,
                format_re: self.format,
                format_colon_re: self.format_colon,
                results,
                in_t_first: false,
            });
        }
        Ok(())
    }
}

pub fn handles(command: &str) -> bool {
    command == "test-branding"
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
        return Err(invalid(
            "test-branding.mjs changed; review its body before updating the pin",
        ));
    }
    let url = Regex::new(r##"https?://[^\s<>"']+"##).map_err(invalid)?;
    let api =
        Regex::new(r"(?:window\.)?bento\.(?:doc|loadDoc|serialize|validate|schema|compact)\b")
            .map_err(invalid)?;
    let fmt = Regex::new(r#"["']bento/(?:slides|spaces|dash|type|draw|form|talk|mail|enc)["']"#)
        .map_err(invalid)?;
    let format = Regex::new(r"^bento/[a-z]+$").map_err(invalid)?;
    let format_colon = Regex::new(r#"["']format["']\s*:"#).map_err(invalid)?;
    let html_comment = Regex::new(r"(?s)<!--.*?-->").map_err(invalid)?;
    let html_block = Regex::new(r"(?is)<(script|style|pre|code)\b[^>]*>").map_err(invalid)?;
    let html_tag = Regex::new(r"<[^>]*>").map_err(invalid)?;
    let format_decl = Regex::new(r##"FORMAT\s*=\s*['"]bento/"##).map_err(invalid)?;
    let read = |file: &str| -> io::Result<String> { fs::read_to_string(root.join(file)) };
    let mut results: Vec<(bool, String)> = Vec::new();
    let mut catalog_count = 0usize;
    let mut translation_count = 0usize;
    let mut translation_keys = BTreeSet::new();

    for (file, value, reason) in LEGACY {
        results.push((
            read(file)?.contains(value),
            format!("{file}: retain {reason}"),
        ));
    }

    let technical: Vec<(&str, BTreeSet<String>)> = vec![
        (
            "slides/src/schema.ts",
            BTreeSet::from([
                "bento/slides document".to_string(),
                "The #bento-doc JSON of a Bento Slides file, generated from the app's validation tables. Guide: https://bento.page/agents.md".to_string(),
            ]),
        ),
        (
            "dash/src/validate.ts",
            BTreeSet::from([
                "There is no sheets array — a bento/dash document is a list of sheets, and without it there is nothing to open.".to_string(),
            ]),
        ),
        (
            "form/src/collectorfile.ts",
            BTreeSet::from(["ipt type=\"application/bento+json\" id=\"bento".to_string()]),
        ),
        ("form/src/seal.ts", BTreeSet::from(["bento/form/seal/v1".to_string()])),
    ];

    #[allow(clippy::too_many_arguments)]
    fn catalog(
        file: &str,
        read: &impl Fn(&str) -> io::Result<String>,
        url: &Regex,
        api: &Regex,
        fmt: &Regex,
        translation_keys: &mut BTreeSet<String>,
        translation_count: &mut usize,
        catalog_count: &mut usize,
        results: &mut Vec<(bool, String)>,
    ) -> io::Result<()> {
        let src = read(file)?;
        let module = parse(&src, file)?;
        let mut visitor = Catalog {
            keys: BTreeSet::new(),
            values: Vec::new(),
        };
        module.visit_with(&mut visitor);
        for (key, value) in &visitor.values {
            translation_keys.insert(key.clone());
            *translation_count += 1;
            results.push((
                !old_brand(&presentation(value, url, api, fmt)),
                format!("{file}: old display brand in {key}"),
            ));
        }
        *catalog_count += 1;
        Ok(())
    }

    for app in APPS {
        let html = read(&format!("{app}/index.html"))?;
        results.push((
            html.contains(&format!("<title>bentoo/{app}</title>")),
            format!("{app}: new page title"),
        ));
        results.push((
            html.contains("type=\"application/bento+json\" id=\"bento-doc\""),
            format!("{app}: unchanged document splice block"),
        ));
        let main = read(&format!("{app}/src/main.ts"))?;
        results.push((
            main.contains(&format!("appId: 'bento-{app}'")),
            format!("{app}: compatible release/signature identity"),
        ));
        results.push((
            main.contains(&format!("https://bento.page/releases/{app}/manifest.json")),
            format!("{app}: existing update endpoint"),
        ));
        let app_name_ok = if app == "mail" {
            read("mail/src/chrome.ts")?.contains("APP_NAME = 'bentoo/mail'")
        } else {
            main.contains(&format!("appName: 'bentoo/{app}'"))
        };
        results.push((app_name_ok, format!("{app}: new configured display name")));
        let model = read(&format!("{app}/src/model.ts"))?;
        results.push((
            format_decl.is_match(&model) && model.contains(&format!("bento/{app}")),
            format!("{app}: compatible document format"),
        ));
        let package_text = read(&format!("{app}/package.json"))?;
        let upper = format!(
            "Bento_{}.bento.html",
            app[..1].to_ascii_uppercase() + &app[1..]
        );
        results.push((
            package_text.contains(&upper) || package_text.contains("../scripts/build-app.mjs"),
            format!("{app}: build output remains wired to the shared builder or existing filename"),
        ));
        if app != "mail" {
            let mut names: Vec<String> = fs::read_dir(root.join(format!("{app}/src/i18n")))?
                .filter_map(|e| e.ok())
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|n| n.ends_with(".ts") && n != "packed.ts")
                .collect();
            names.sort();
            for name in names {
                catalog(
                    &format!("{app}/src/i18n/{name}"),
                    &read,
                    &url,
                    &api,
                    &fmt,
                    &mut translation_keys,
                    &mut translation_count,
                    &mut catalog_count,
                    &mut results,
                )?;
            }
        }
    }
    let mut packs: Vec<String> = fs::read_dir(root.join("slides/src/i18n/packs"))?
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".ts"))
        .collect();
    packs.sort();
    for name in packs {
        catalog(
            &format!("slides/src/i18n/packs/{name}"),
            &read,
            &url,
            &api,
            &fmt,
            &mut translation_keys,
            &mut translation_count,
            &mut catalog_count,
            &mut results,
        )?;
    }

    let scan = UiScan {
        root,
        translation_keys: &translation_keys,
        technical: &technical,
        url: &url,
        api: &api,
        fmt: &fmt,
        format: &format,
        format_colon: &format_colon,
    };
    for app in APPS {
        scan.walk(&root.join(format!("{app}/src")), &mut results)?;
    }

    for locale in fs::read_dir(root.join("home/webext/_locales"))? {
        let locale = locale?;
        let file = format!(
            "home/webext/_locales/{}/messages.json",
            locale.file_name().to_string_lossy()
        );
        let cat: serde_json::Value = serde_json::from_str(&read(&file)?).map_err(invalid)?;
        if let Some(obj) = cat.as_object() {
            for (key, value) in obj {
                let msg = value["message"].as_str().unwrap_or_default();
                results.push((
                    !old_brand(&presentation(msg, &url, &api, &fmt)),
                    format!("{file}: old display brand in {key}"),
                ));
            }
            if let Some(app_name) = obj.get("appName") {
                results.push((
                    app_name["message"] == "bentoo/home",
                    format!("{file}: extension display name"),
                ));
            }
        }
    }
    for entry in fs::read_dir(root.join("site-src"))? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.ends_with(".html") {
            continue;
        }
        let src = read(&format!("site-src/{name}"))?;
        let commented = html_comment.replace_all(&src, "");
        let stripped = strip_blocks(&commented, &html_block);
        let mut visible = String::new();
        let mut rest = stripped.as_ref();
        while let Some(m) = html_tag.find(rest) {
            visible.push_str(&rest[..m.start()]);
            visible.push(' ');
            rest = &rest[m.end()..];
        }
        visible.push_str(rest);
        results.push((
            !old_brand(&presentation(&visible, &url, &api, &fmt)),
            format!("site-src/{name}: old visible brand outside compatibility examples"),
        ));
    }
    for (file, needle) in [
        ("home/ios/Brand.swift", "string: \"bentoo\""),
        (
            "home/android/app/src/main/res/values/strings.xml",
            "<string name=\"app_name\">bentoo/home</string>",
        ),
    ] {
        results.push((
            read(file)?.contains(needle),
            format!("{file}: display identity"),
        ));
    }
    let desktop: serde_json::Value =
        serde_json::from_str(&read("home/desktop/host/tauri.conf.json")?).map_err(invalid)?;
    results.push((
        desktop["productName"] == "bentoo",
        "desktop display name".to_string(),
    ));
    let web: serde_json::Value =
        serde_json::from_str(&read("home/web/manifest.webmanifest")?).map_err(invalid)?;
    results.push((
        web["name"] == "bentoo/home",
        "web app display name".to_string(),
    ));

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let failed = results.len() - passed;
    for (ok, message) in &results {
        if !ok {
            println!("  FAIL  {message}");
        }
    }
    println!(
        "branding: {passed}/{} checks passed; {catalog_count} catalogs, {translation_count} translations; legacy format, endpoint, crypto and host identities preserved",
        results.len()
    );
    if machine {
        println!(
            "{}",
            serde_json::json!({"command":"test-branding","passed":passed,"checks":results.len(),"failures":failed})
        );
    }
    if failed > 0 {
        return Err(invalid("branding checks failed"));
    }
    Ok(())
}
