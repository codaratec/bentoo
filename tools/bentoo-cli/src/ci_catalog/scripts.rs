// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Literal shell references and the import-only provider closure used by tiers.
//! This is not a shell interpreter: raw commands are retained, and execution is
//! always blocked/not-run until a separate runner proves support.
use super::{invalid, normalize, read_bounded, ScriptReference};
use regex::Regex;
use std::{
    collections::{BTreeMap, BTreeSet},
    io,
    path::Path,
    sync::{Mutex, OnceLock},
};

pub(super) fn rx(s: &str) -> Regex {
    static CACHE: OnceLock<Mutex<BTreeMap<String, Regex>>> = OnceLock::new();
    let mut cache = CACHE
        .get_or_init(Default::default)
        .lock()
        .expect("catalog regex cache");
    if let Some(r) = cache.get(s) {
        return r.clone();
    }
    let r = Regex::new(s).expect("fixed catalog regex");
    if cache.len() < 256 {
        cache.insert(s.into(), r.clone());
    }
    r
}
fn stable_push(out: &mut Vec<ScriptReference>, wd: &str, path: &str, kind: &str) -> io::Result<()> {
    if path.contains("RUNNER_TEMP") {
        return Ok(());
    }
    let path = normalize(wd, path)?;
    if path.split('/').any(|part| part == "node_modules") {
        return Ok(());
    }
    if !out.iter().any(|r| r.path == path && r.kind == kind) {
        out.push(ScriptReference {
            path,
            kind: kind.into(),
        });
    }
    Ok(())
}
fn active_lines(run: &str) -> String {
    // Shell comments cannot register a rig. Keep quote state across lines so
    // inline JavaScript and quoted '#' are not mistaken for shell comments.
    let mut out = String::new();
    let (mut quote, mut escaped, mut comment, mut boundary) = (None, false, false, true);
    for c in run.chars() {
        if comment {
            if c == '\n' {
                comment = false;
                boundary = true;
                out.push(c);
            }
            continue;
        }
        if escaped {
            escaped = false;
            out.push(c);
            boundary = false;
            continue;
        }
        if c == '\\' && quote != Some('\'') {
            escaped = true;
            out.push(c);
            continue;
        }
        if let Some(q) = quote {
            if c == q {
                quote = None;
            }
            out.push(c);
            continue;
        }
        if c == '\'' || c == '"' || c == '`' {
            quote = Some(c);
            out.push(c);
            boundary = false;
            continue;
        }
        if c == '#' && boundary {
            comment = true;
            continue;
        }
        out.push(c);
        boundary = c.is_whitespace() || ";|&()".contains(c);
    }
    out
}
pub(super) fn references(run: &str, wd: &str) -> io::Result<(Vec<ScriptReference>, Vec<String>)> {
    let active = active_lines(run);
    let mut out = vec![];
    let mut blocked = vec![];
    let node = rx(
        r#"\bnode\s+(?:--[\w-]+(?:=[^\s]+)?\s+)*["']?((?:\.\./)*[\w./-]+\.(?:ts|mts|mjs|js|cjs))\b"#,
    );
    for m in node.captures_iter(&active) {
        stable_push(&mut out, wd, &m[1], "node-entry")?;
    }
    for m in rx(r"(?:^|\s)((?:\.\./)*scripts/ci/[\w-]+)").captures_iter(&active) {
        stable_push(&mut out, wd, &m[1], "shell-helper")?;
    }
    for m in rx(r"(?:^|\s|\()\./([\w./-]+\.sh)\b").captures_iter(&active) {
        stable_push(&mut out, wd, &m[1], "shell-entry")?;
    }
    // Code paths are dependencies even when bundled first instead of invoked
    // by node. Check boundaries separately so adjacent paths are not skipped.
    for m in rx(r"(?:\.\./)*(?:[\w-]+/)+[\w.-]+\.(?:ts|mts|mjs|js|cjs)").find_iter(&active) {
        let before = active[..m.start()].chars().next_back();
        let after = active[m.end()..].chars().next();
        if before.is_some_and(|c| !c.is_whitespace() && !"=\"'( ".contains(c))
            || after.is_some_and(|c| !c.is_whitespace() && !"\"';)".contains(c))
        {
            continue;
        }
        stable_push(&mut out, wd, m.as_str(), "code-reference")?;
    }
    // Resolve the existing literal bash array/for/node idiom. The array and
    // loop variable must agree; comments or a filename alone never suffice.
    let arrays = rx(r"(?m)^\s*([A-Za-z_][A-Za-z0-9_]*)=\(\s*([\s\S]*?)\)");
    for (index, a) in arrays.captures_iter(&active).enumerate() {
        if index >= 256 || a[1].len() > 128 {
            return Err(invalid("literal shell array budget"));
        }
        let name = &a[1];
        let values: Vec<_> = a[2]
            .split_whitespace()
            .map(|s| s.trim_matches(['\'', '"']))
            .collect();
        if values.is_empty()
            || values
                .iter()
                .any(|s| !rx(r"^[A-Za-z0-9_.-]+\.(?:ts|mjs)$").is_match(s))
        {
            continue;
        }
        let loop_re = rx(&format!(
            r#"for\s+([A-Za-z_][A-Za-z0-9_]*)\s+in\s+["']?\$\{{{}\[@\]\}}["']?\s*;\s*do([\s\S]*?)\bdone\b"#,
            regex::escape(name)
        ));
        for l in loop_re.captures_iter(&active) {
            if l[1].len() > 128 {
                return Err(invalid("literal shell loop variable budget"));
            }
            let var = regex::escape(&l[1]);
            let invoke = rx(&format!(
                r#"\bnode\s+["']?scripts/\$(?:{}\b|\{{{}\}})"#,
                var, var
            ));
            if invoke.is_match(&l[2]) {
                for value in &values {
                    stable_push(
                        &mut out,
                        wd,
                        &format!("scripts/{value}"),
                        "literal-loop-entry",
                    )?;
                }
            }
        }
    }
    if rx(r#"\bnode\s+["']?(?:scripts/)?\$"#).is_match(&active)
        && !out.iter().any(|r| r.kind == "literal-loop-entry")
    {
        blocked.push("unresolved dynamic node entrypoint".into());
    }
    Ok((out, blocked))
}

pub(super) fn setup(run: &str, wd: &str) -> Option<Vec<String>> {
    let patterns = [
        r"^npm ci(?: --prefix (\S+))?(?: --no-audit| --no-fund)*$",
        r"^npm run build:single(?: --prefix (\S+))?$",
        r"^npm run build:sealtest(?: --prefix (\S+))?$",
        r#"^npm install --prefix "\$RUNNER_TEMP/bento-browser" .*playwright@[\d.]+$"#,
        r#"^"\$RUNNER_TEMP/bento-browser/node_modules/\.bin/playwright" install\b.*$"#,
        r#"^echo "PLAYWRIGHT_MODULE=.*>> "\$GITHUB_ENV"$"#,
        r#"^npm install --prefix "\$GITHUB_WORKSPACE" .*jsdom@[\d.]+$"#,
        r#"^echo "\$GITHUB_WORKSPACE/scripts/ci" >> "\$GITHUB_PATH"$"#,
        r"^sudo dmesg\b.*$",
        r"^scripts/ci/zone-gate '.*'$",
    ];
    let mut out = vec![];
    for line in run
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.starts_with('#'))
    {
        let mut found = false;
        for (i, p) in patterns.iter().enumerate() {
            if let Some(m) = rx(p).captures(line) {
                found = true;
                let p = match i {
                    0 => Some(format!("install:{}", m.get(1).map_or(wd, |v| v.as_str()))),
                    1 => Some(format!("build:{}", m.get(1).map_or(wd, |v| v.as_str()))),
                    2 => Some(format!("sealtest:{}", m.get(1).map_or(wd, |v| v.as_str()))),
                    3..=5 => Some("browser".into()),
                    6 => Some("jsdom".into()),
                    _ => None,
                };
                if let Some(p) = p {
                    out.push(p);
                }
                break;
            }
        }
        if !found {
            return None;
        }
    }
    Some(out)
}

#[derive(Default)]
pub(super) struct Imports {
    cache: BTreeMap<String, Node>,
    bytes: usize,
}
#[derive(Clone)]
struct Node {
    text: String,
    edges: Vec<String>,
    bare: Vec<String>,
}
impl Imports {
    fn node(&mut self, root: &Path, path: &str) -> io::Result<Node> {
        if let Some(v) = self.cache.get(path) {
            return Ok(v.clone());
        }
        let text = read_bounded(root, path, 8 << 20)?;
        self.bytes += text.len();
        if self.bytes > 128 << 20 || self.cache.len() > 16384 {
            return Err(invalid("catalog import-closure budget exceeded"));
        }
        let mut edges = vec![];
        let mut bare = vec![];
        for pattern in [
            r#"(?:^|[^\w$.])(?:import|export)\s[^'"`;]*?\sfrom\s*['"]([^'"\n]+)['"]"#,
            r#"(?:^|[^\w$.])import\s*['"]([^'"\n]+)['"]"#,
            r#"\bimport\(\s*['"`]([^'"`$\n]+)['"`]\s*[,)]"#,
            r#"\brequire\(\s*['"]([^'"\n]+)['"]\s*\)"#,
        ] {
            for m in rx(pattern).captures_iter(&text) {
                let s = &m[1];
                if s.starts_with("node:")
                    || s.starts_with("http:")
                    || s.starts_with("https:")
                    || s.starts_with("data:")
                {
                    continue;
                }
                if s.starts_with('.') || s.starts_with('/') {
                    let dir = path.rsplit_once('/').map_or(".", |x| x.0);
                    let Ok(p) = normalize(
                        if s.starts_with('/') { "." } else { dir },
                        s.trim_start_matches('/'),
                    ) else {
                        continue;
                    };
                    // The legacy planner resolves against git's non-ignored
                    // file inventory. Installed dependency trees are not that
                    // inventory and may legitimately be junctions. Exclude
                    // them before even probing the filesystem; keep ordinary
                    // source/script/action links subject to read_bounded's
                    // strict ancestor checks.
                    if p.split('/').any(|part| part == "node_modules") {
                        continue;
                    }
                    let mut candidates = vec![p.clone()];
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
                        candidates.push(format!("{p}{suffix}"));
                    }
                    if let Some(p) = p.strip_suffix(".js") {
                        candidates.push(format!("{p}.ts"));
                    }
                    if let Some(p) = p.strip_suffix(".mjs") {
                        candidates.push(format!("{p}.mts"));
                    }
                    if let Some(p) = candidates.into_iter().find(|p| root.join(p).is_file()) {
                        edges.push(p);
                    }
                } else {
                    let count = if s.starts_with('@') { 2 } else { 1 };
                    bare.push(s.split('/').take(count).collect::<Vec<_>>().join("/"));
                }
            }
        }
        let n = Node { text, edges, bare };
        self.cache.insert(path.into(), n.clone());
        Ok(n)
    }
    pub(super) fn needs(
        &mut self,
        root: &Path,
        scripts: &[String],
        run: &str,
        wd: &str,
    ) -> io::Result<Vec<String>> {
        let mut seen = BTreeSet::new();
        let mut todo: Vec<_> = scripts
            .iter()
            .filter(|s| root.join(s).is_file())
            .map(|s| (s.clone(), true))
            .collect();
        let mut text = run.to_string();
        let mut bares = BTreeSet::new();
        while let Some((p, inside)) = todo.pop() {
            if !seen.insert((p.clone(), inside)) {
                continue;
            }
            let n = self.node(root, &p)?;
            bares.extend(n.bare);
            if inside {
                text.push('\n');
                text.push_str(&n.text);
            }
            for e in n.edges {
                todo.push((e.clone(), inside && e.starts_with("scripts/")));
            }
        }
        let mut needs = BTreeSet::from(["install:slides".to_string()]);
        for a in [
            "slides", "spaces", "dash", "type", "draw", "form", "talk", "mail",
        ] {
            if text.contains(&format!("{a}/dist-single/"))
                || rx(&format!(r#"['"]{a}['"],\s*['"]dist-single['"]"#)).is_match(&text)
            {
                needs.insert(format!("build:{a}"));
                needs.insert(format!("install:{a}"));
            }
            if text.contains(&format!("{a}/dist-sealtest")) {
                needs.insert(format!("sealtest:{a}"));
                needs.insert(format!("install:{a}"));
            }
            if text.contains(&format!("{a}/node_modules"))
                || wd == a
                || wd.starts_with(&format!("{a}/"))
            {
                needs.insert(format!("install:{a}"));
            }
        }
        if rx(r"PLAYWRIGHT_MODULE|\bplaywright\b|CHROME_PATH").is_match(&text)
            || bares.contains("playwright")
        {
            needs.insert("browser".into());
        }
        if bares.contains("jsdom") || rx(r"\bjsdom\b").is_match(&text) {
            needs.insert("jsdom".into());
        }
        if scripts
            .iter()
            .any(|s| s == "scripts/test-ci-registered.ts" || s == "scripts/test-check.mjs")
        {
            needs.remove("browser");
            needs.remove("jsdom");
        }
        Ok(needs.into_iter().collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn comments_and_literals() {
        let(r,b)=references("# node scripts/test-fake.ts\nnode --flag 'scripts/test-real.ts'\nesbuild scripts/test-bundled.ts --outfile=x.js",".").unwrap();
        assert!(b.is_empty());
        assert!(!r.iter().any(|r| r.path.contains("fake")));
        assert!(r
            .iter()
            .any(|r| r.path == "scripts/test-real.ts" && r.kind == "node-entry"));
        assert!(r.iter().any(|r| r.path == "scripts/test-bundled.ts"));
        assert!(references("node ../../outside.ts", ".").is_err());
    }
    #[test]
    fn real_literal_loop() {
        let(r,b)=references("rigs=(\n test-one.ts\n test-two.mjs\n)\nfor rig in \"${rigs[@]}\"; do\n node \"scripts/$rig\" | tee out\ndone",".").unwrap();
        assert!(b.is_empty());
        assert_eq!(
            r.iter().filter(|r| r.kind == "literal-loop-entry").count(),
            2
        );
        assert!(!references("node scripts/$unknown", ".")
            .unwrap()
            .1
            .is_empty());
    }
    #[test]
    fn setup_exact() {
        assert_eq!(
            setup(
                "#x\nnpm ci --prefix dash --no-fund\nnpm run build:single --prefix dash",
                "."
            ),
            Some(vec!["install:dash".into(), "build:dash".into()])
        );
        assert_eq!(setup("npm ci\nnode scripts/test-one.ts", "."), None);
        assert_eq!(setup("# empty", "."), Some(vec![]));
    }
}
