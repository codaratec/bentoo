// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Reference import/text-read graph, plus explicit native builder/WASM inputs.
use super::{invalid, normalize, tree::TreeView, ReadMap, APPS};
use regex::Regex;
use serde::Serialize;
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet, VecDeque},
    io,
    sync::{Mutex, OnceLock},
};
pub fn code_file(name: &str) -> bool {
    [".ts", ".mts", ".cts", ".mjs", ".js", ".cjs", ".tsx"]
        .iter()
        .any(|ext| name.ends_with(ext))
}
pub fn ci_file(name: &str) -> bool {
    let parts: Vec<_> = name.split('/').collect();
    (parts.len() == 3
        && parts[0] == ".github"
        && matches!(parts[1], "workflows" | "checks")
        && matches!(parts[2].rsplit('.').next(), Some("yml" | "yaml")))
        || (parts.len() == 4
            && parts[0] == ".github"
            && parts[1] == "actions"
            && matches!(parts[3], "action.yml" | "action.yaml"))
}
pub fn js_space(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\u{b}' | '\u{c}' | '\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200a}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{202f}'
                | '\u{205f}'
                | '\u{3000}'
                | '\u{feff}'
    )
}
const WS: &str =
    r"[\t-\r \x{a0}\x{1680}\x{2000}-\x{200a}\x{2028}\x{2029}\x{202f}\x{205f}\x{3000}\x{feff}]";
pub fn rx(pattern: &str) -> Regex {
    static CACHE: OnceLock<Mutex<BTreeMap<String, Regex>>> = OnceLock::new();
    let mut cache = CACHE
        .get_or_init(Default::default)
        .lock()
        .expect("affected regex cache");
    if let Some(value) = cache.get(pattern) {
        return value.clone();
    }
    let converted = pattern.replace(r"\s", WS).replace(
        r"\S",
        r"[^\t-\r \x{a0}\x{1680}\x{2000}-\x{200a}\x{2028}\x{2029}\x{202f}\x{205f}\x{3000}\x{feff}]",
    );
    let value = Regex::new(&converted).expect("fixed affected-plan pattern");
    if cache.len() < 256 {
        cache.insert(pattern.into(), value.clone());
    }
    value
}
fn import_patterns() -> Vec<Regex> {
    vec![
        rx(&format!(
            r#"(?:^|[^A-Za-z0-9_$.])(?:import|export){WS}[^'"`;]*?{WS}from{WS}*['"]([^'"\n]+)['"]"#
        )),
        rx(&format!(
            r#"(?:^|[^A-Za-z0-9_$.])import{WS}*['"]([^'"\n]+)['"]"#
        )),
        rx(&format!(
            r#"(?-u:\b)import\({WS}*['"`]([^'"`$\n]+)['"`]{WS}*[,)]"#
        )),
        rx(&format!(
            r#"(?-u:\b)require\({WS}*['"]([^'"\n]+)['"]{WS}*\)"#
        )),
    ]
}
#[derive(Debug, Clone, Serialize)]
pub struct Graph {
    pub files: Vec<String>,
    pub edges: BTreeMap<String, BTreeSet<String>>,
    pub imports: BTreeMap<String, BTreeSet<String>>,
    pub bare: BTreeMap<String, BTreeSet<String>>,
    #[serde(skip)]
    sources: BTreeMap<String, String>,
    #[serde(skip)]
    file_set: BTreeSet<String>,
    #[serde(skip)]
    memo: RefCell<BTreeMap<String, ReadMap>>,
}
impl Graph {
    pub fn build(view: &TreeView) -> io::Result<Self> {
        let file_set: BTreeSet<_> = view.files.iter().cloned().collect();
        let mut dirs = BTreeSet::new();
        for file in &view.files {
            let mut p = file.as_str();
            while let Some((dir, _)) = p.rsplit_once('/') {
                dirs.insert(dir.to_string());
                p = dir;
            }
        }
        let resolve = |p: &str| -> Option<String> { resolve_file(&file_set, p) };
        let imports_rx = import_patterns();
        let joins = rx(r"(?-u:\b)(?:join|resolve)\(([^()\n]{0,400})\)");
        let literal_arg = rx(&format!(r#"^{WS}*['"]([^'"]+)['"]{WS}*$"#));
        let tooling_name =
            rx(r"(?:^|/)(?:vite|vitest)\.config\.|(?:^|/)build[A-Za-z0-9_-]*\.(?:m?js|ts)$");
        let excluded_dir = rx(r"(?:^|/)(?:node_modules|dist[A-Za-z0-9_-]*)$");
        let mut edges = BTreeMap::new();
        let mut imports = BTreeMap::new();
        let mut bare = BTreeMap::new();
        let mut sources: BTreeMap<_, _> = view
            .contents
            .iter()
            .map(|(path, bytes)| (path.clone(), String::from_utf8_lossy(bytes).into_owned()))
            .collect();
        for file in &view.files {
            if !code_file(file) {
                continue;
            }
            let Some(text) = view.read(file) else {
                continue;
            };
            let here = file.rsplit_once('/').map_or(".", |x| x.0);
            let mut out = BTreeSet::new();
            let mut imp = BTreeSet::new();
            let mut pk = BTreeSet::new();
            for re in &imports_rx {
                for hit in re.captures_iter(&text) {
                    let spec = &hit[1];
                    if ["node:", "http:", "https:", "data:"]
                        .iter()
                        .any(|prefix| spec.starts_with(prefix))
                    {
                        continue;
                    }
                    if spec.starts_with('.') || spec.starts_with('/') {
                        let p = normalize(&if let Some(s) = spec.strip_prefix('/') {
                            s.to_string()
                        } else {
                            format!("{here}/{spec}")
                        });
                        if let Some(resolved) = p.and_then(|p| resolve(&p)) {
                            out.insert(resolved.clone());
                            imp.insert(resolved);
                        }
                    } else {
                        let n = if spec.starts_with('@') { 2 } else { 1 };
                        pk.insert(spec.split('/').take(n).collect::<Vec<_>>().join("/"));
                    }
                }
            }
            let tooling = file.starts_with("scripts/")
                || file.ends_with(".mjs")
                || file.ends_with(".cjs")
                || tooling_name.is_match(file);
            if tooling {
                let code = text
                    .split('\n')
                    .filter(|line| {
                        let trim = line.trim_start_matches(js_space);
                        !trim.starts_with("//") && !trim.starts_with('*') && !trim.starts_with("/*")
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                let mut add_path = |s: &str, dirs_too: bool| {
                    if s.encode_utf16().count() < 3
                        || s.chars().any(js_space)
                        || s.contains(['*', '?', '<', '>', '|', '{', '}'])
                    {
                        return;
                    }
                    for p in [
                        normalize(&format!("{here}/{s}")),
                        normalize(s.trim_start_matches('/')),
                    ]
                    .into_iter()
                    .flatten()
                    {
                        if let Some(r) = resolve(&p) {
                            if r != *file {
                                out.insert(r);
                                return;
                            }
                        }
                        if dirs_too && dirs.contains(&p) && !excluded_dir.is_match(&p) {
                            out.insert(format!("{p}/"));
                            return;
                        }
                    }
                };
                for value in literal_matches(&code) {
                    if value.contains('/') || rx(r"\.[A-Za-z0-9_]{1,5}$").is_match(value) {
                        add_path(value, value.contains('/'));
                    }
                }
                for hit in joins.captures_iter(&code) {
                    if hit[1].encode_utf16().count() > 400 {
                        continue;
                    }
                    let mut parts = vec![];
                    for arg in hit[1].split(',') {
                        if let Some(m) = literal_arg.captures(arg) {
                            parts.push(m[1].to_string());
                        } else if !parts.is_empty() {
                            if parts.len() > 1 {
                                add_path(&parts.join("/"), true);
                            }
                            parts.clear();
                        }
                    }
                    if parts.len() > 1 {
                        add_path(&parts.join("/"), true);
                    }
                }
            }
            edges.insert(file.clone(), out);
            imports.insert(file.clone(), imp);
            bare.insert(file.clone(), pk);
            sources.insert(file.clone(), text);
        }
        Ok(Self {
            files: view.files.clone(),
            file_set,
            edges,
            imports,
            bare,
            sources,
            memo: RefCell::new(BTreeMap::new()),
        })
    }
    pub fn has(&self, path: &str) -> bool {
        self.file_set.contains(path)
    }
    pub fn read(&self, path: &str) -> Option<&str> {
        self.sources.get(path).map(String::as_str)
    }
    pub fn dir_files(&self, prefix: &str) -> Vec<String> {
        self.files
            .iter()
            .filter(|f| f.starts_with(prefix))
            .cloned()
            .collect()
    }
    pub fn reach(&self, roots: &[String], base: usize, into: &mut ReadMap) {
        let mut queue = VecDeque::new();
        for root in roots {
            if self.has(root) && into.get(root).is_none_or(|d| *d > base) {
                into.insert(root.clone(), base);
                queue.push_back(root.clone());
            }
        }
        while let Some(file) = queue.pop_front() {
            let distance = into[&file];
            for target in self.edges.get(&file).into_iter().flatten() {
                let targets = if target.ends_with('/') {
                    self.dir_files(target)
                } else {
                    vec![target.clone()]
                };
                for next in targets {
                    if into.get(&next).is_none_or(|d| *d > distance + 1) {
                        into.insert(next.clone(), distance + 1);
                        queue.push_back(next);
                    }
                }
            }
        }
    }
    pub fn reach_each(&self, roots: &[String], base: usize, into: &mut ReadMap) {
        for root in roots {
            if !self.memo.borrow().contains_key(root) {
                let mut d = BTreeMap::new();
                self.reach(std::slice::from_ref(root), 0, &mut d);
                self.memo.borrow_mut().insert(root.clone(), d);
            }
            for (file, distance) in self.memo.borrow().get(root).unwrap() {
                let d = distance + base;
                if into.get(file).is_none_or(|old| *old > d) {
                    into.insert(file.clone(), d);
                }
            }
        }
    }
    pub fn import_closure(&self, roots: &[String], prefix: &str) -> BTreeSet<String> {
        let mut seen = BTreeSet::new();
        let mut queue: Vec<_> = roots.iter().filter(|f| self.has(f)).cloned().collect();
        while let Some(file) = queue.pop() {
            if !seen.insert(file.clone()) {
                continue;
            }
            for edge in self.imports.get(&file).into_iter().flatten() {
                if edge.starts_with(prefix) {
                    queue.push(edge.clone());
                }
            }
        }
        seen
    }
}
/// The reference's global quoted-literal RegExp uses UTF-16 bounds. A failed
/// one-character literal must leave its closing quote eligible as the next
/// opening quote; parsing strings first and filtering their lengths changes
/// the reference's subsequent matches.
fn literal_matches(text: &str) -> Vec<&str> {
    let bytes = text.as_bytes();
    let mut result = vec![];
    let mut at = 0;
    while at < bytes.len() {
        let quote = bytes[at];
        if !matches!(quote, b'\'' | b'"' | b'`') {
            at += 1;
            continue;
        }
        let start = at + 1;
        let mut end = start;
        let mut units = 0;
        while end < bytes.len() {
            let c = text[end..].chars().next().unwrap();
            if c as u32 == quote as u32 || c == '\n' || c == '\\' || quote == b'`' && c == '$' {
                break;
            }
            units += c.len_utf16();
            if units > 240 {
                break;
            }
            end += c.len_utf8();
        }
        if (2..=240).contains(&units) && bytes.get(end) == Some(&quote) {
            result.push(&text[start..end]);
            at = end + 1;
        } else {
            at += 1;
        }
    }
    result
}
fn resolve_file(files: &BTreeSet<String>, path: &str) -> Option<String> {
    if files.contains(path) {
        return Some(path.into());
    }
    for suffix in [
        ".ts",
        ".mts",
        ".mjs",
        ".js",
        ".tsx",
        ".json",
        "/index.ts",
        "/index.mjs",
        "/index.js",
    ] {
        let p = format!("{path}{suffix}");
        if files.contains(&p) {
            return Some(p);
        }
    }
    for (from, to) in [(".mjs", ".mts"), (".js", ".ts")] {
        if let Some(base) = path.strip_suffix(from) {
            let p = format!("{base}{to}");
            if files.contains(&p) {
                return Some(p);
            }
        }
    }
    None
}
pub fn build_inputs(graph: &Graph, app: &str, native: bool) -> ReadMap {
    let own = graph.dir_files(&format!("{app}/"));
    let roots = own
        .iter()
        .filter(|f| code_file(f))
        .cloned()
        .collect::<Vec<_>>();
    let mut out = ReadMap::new();
    graph.reach_each(&roots, 0, &mut out);
    for file in own {
        out.insert(file, 0);
    }
    graph.reach_each(&["scripts/postbuild-compress.mjs".into()], 0, &mut out);
    if native {
        for file in &graph.files {
            let runtime = file.starts_with(&format!("runtime/apps/{app}/"))
                || file.starts_with("runtime/core/")
                || matches!(
                    file.as_str(),
                    "runtime/Cargo.toml" | "runtime/Cargo.lock" | "rust-toolchain.toml"
                );
            let builder = file.starts_with("tools/bentoo-cli/src/")
                || [
                    "Cargo.toml",
                    "Cargo.lock",
                    "build.rs",
                    "recipe_hash.rs",
                    "native-tools.lock.json",
                    "worker-tools.lock.json",
                    "browser-assets.d.ts",
                ]
                .iter()
                .any(|name| file == &format!("tools/bentoo-cli/{name}"));
            if runtime || builder {
                out.entry(file.clone()).or_insert(1);
            }
        }
    }
    out
}
pub fn target_paths(graph: &Graph) -> io::Result<Vec<String>> {
    let text = graph
        .read("scripts/lib/mutant-anchors.mjs")
        .ok_or_else(|| invalid("mutant TARGETS authority missing"))?;
    let body = rx(r"(?s)export const TARGETS\s*=\s*\[(.*?)\]")
        .captures(text)
        .ok_or_else(|| invalid("unsupported mutant TARGETS declaration"))?[1]
        .to_string();
    let strings = rx(r#"['"]([^'"]+)['"]"#);
    let mut paths = vec![];
    let mut at = 0;
    for hit in strings.captures_iter(&body) {
        let full = hit.get(0).unwrap();
        if !body[at..full.start()]
            .chars()
            .all(|c| js_space(c) || c == ',')
        {
            return Err(invalid("mutant TARGETS must remain a literal path array"));
        }
        let path = hit[1].to_string();
        if normalize(path.trim_end_matches('/')).as_deref() != Some(path.trim_end_matches('/')) {
            return Err(invalid("unsafe mutant TARGETS path"));
        }
        paths.push(path);
        at = full.end();
    }
    if !body[at..].chars().all(|c| js_space(c) || c == ',') || paths.is_empty() {
        return Err(invalid("unsupported or empty mutant TARGETS list"));
    }
    Ok(paths)
}
pub fn native_rust_path(path: &str) -> bool {
    path.starts_with("runtime/")
        || path.starts_with("tools/bentoo-cli/")
        || path == "rust-toolchain.toml"
}
pub fn apps() -> Vec<String> {
    APPS.iter().map(|a| a.to_string()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn worker_tool_lock_is_a_native_builder_input_for_every_app() {
        let lock = "tools/bentoo-cli/worker-tools.lock.json";
        let view = TreeView::new(BTreeMap::from([(lock.into(), b"{}".to_vec())]), None).unwrap();
        let graph = Graph::build(&view).unwrap();
        for app in APPS {
            assert_eq!(build_inputs(&graph, app, true).get(lock), Some(&1));
            assert!(!build_inputs(&graph, app, false).contains_key(lock));
        }
    }
    #[test]
    fn global_literal_failure_resumes_like_js_and_counts_utf16_units() {
        assert_eq!(literal_matches("'x', 'home/ios'"), vec![", "]);
        assert_eq!(literal_matches("'😀'"), vec!["😀"]);
        let exact = format!("'{}'", "😀".repeat(120));
        assert_eq!(literal_matches(&exact).len(), 1);
        let too_long = format!("'{}'", "😀".repeat(121));
        assert!(literal_matches(&too_long).is_empty());
    }
    #[test]
    fn whitespace_and_nonword_match_js_non_unicode_semantics() {
        for c in [
            ' ', '\t', '\u{a0}', '\u{feff}', '\u{2028}', '\u{85}', 'a', '😀',
        ] {
            assert_eq!(rx(r"^\s$").is_match(&c.to_string()), js_space(c));
            assert_eq!(rx(r"^\S+$").is_match(&c.to_string()), !js_space(c));
        }
        assert!(rx(r"(?-u:\b)join").is_match("éjoin"));
        assert!(!rx(r"(?-u:\b)join").is_match("xjoin"));
    }
}
