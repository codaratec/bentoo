// SPDX-License-Identifier: MIT
use super::*;
use evidence::ReadSet;
#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct HomeResult {
    pub problems: Vec<String>,
    pub paths: Vec<String>,
}
#[derive(Clone, Debug, Serialize)]
pub(super) struct HeaderRule {
    pub pattern: String,
    pub headers: Vec<(String, String)>,
}
pub(super) fn parse_headers(text: &str) -> io::Result<Vec<HeaderRule>> {
    if text.len() > 128 * 1024 {
        return Err(invalid("hosting _headers exceeds128KiB"));
    }
    let mut rules: Vec<HeaderRule> = vec![];
    // This is the original PURE parser. Do not reuse the HTTP server's later
    // reserved-header hardening: constructor/__proto__ have no special meaning
    // when this checker only iterates header pairs and never builds an object.
    let field=regex::Regex::new(r"^[\t\v\f\r \u{00a0}\u{1680}\u{2000}-\u{200a}\u{2028}\u{2029}\u{202f}\u{205f}\u{3000}\u{feff}]+([^:]+):[\t\v\f\r \u{00a0}\u{1680}\u{2000}-\u{200a}\u{2028}\u{2029}\u{202f}\u{205f}\u{3000}\u{feff}]*([^\r\n\u{2028}\u{2029}]*)$").map_err(invalid)?;
    for line in text.split('\n') {
        let t = trim(line);
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        if !line
            .chars()
            .next()
            .is_some_and(crate::release_pins::js_space)
        {
            rules.push(HeaderRule {
                pattern: t.into(),
                headers: vec![],
            });
        } else if let (Some(c), Some(rule)) = (field.captures(line), rules.last_mut()) {
            rule.headers.push((trim(&c[1]).into(), trim(&c[2]).into()));
        }
        if rules.len() > 1024 || rules.iter().map(|r| r.headers.len()).sum::<usize>() > 4096 {
            return Err(invalid("hosting header rule budget exceeded"));
        }
    }
    Ok(rules)
}
fn html_files(
    reads: &mut ReadSet,
    dir: &Path,
    base: &str,
    depth: usize,
    out: &mut Vec<String>,
) -> io::Result<()> {
    if depth > 64 {
        return Err(invalid("hosting HTML directory depth exceeded"));
    }
    for (name, directory) in reads.directory(dir)? {
        let relative = if base.is_empty() {
            name.clone()
        } else {
            format!("{base}/{name}")
        };
        if directory {
            html_files(reads, &dir.join(&name), &relative, depth + 1, out)?;
        } else if name.to_ascii_lowercase().ends_with(".html") {
            out.push(relative);
            if out.len() > 4096 {
                return Err(invalid("hosting HTML count exceeds4096"));
            }
        }
    }
    Ok(())
}
pub(super) fn inspect(reads: &mut ReadSet, dir: &Path) -> io::Result<Option<HomeResult>> {
    let library = dir.join("library");
    let headers = library.join("_headers");
    if !reads.exists(&headers)? || !reads.exists(&library.join("index.html"))? {
        return Ok(None);
    }
    let rules = parse_headers(&reads.text(&headers, 128 * 1024)?)?;
    let mut problems = vec![];
    let is_html = |pattern: &str| pattern.ends_with('/') || pattern.ends_with(".html");
    let html = rules
        .iter()
        .filter(|r| is_html(&r.pattern))
        .collect::<Vec<_>>();
    if !html.iter().any(|r| r.pattern == "/") {
        problems.push("home-framing: _headers has no rule for /".into());
    }
    let mut files = vec![];
    html_files(reads, &library, "", 0, &mut files)?;
    for relative in files {
        let mut served = vec![format!("/{relative}")];
        if relative.rsplit('/').next() == Some("index.html") {
            served.push(format!("/{}", relative.strip_suffix("index.html").unwrap()));
        }
        for path in served {
            if !html.iter().any(|r| r.pattern == path) {
                problems.push(format!("home-framing: {path} ({relative}) is served with no _headers rule, so with no frame-ancestors"));
            }
        }
    }
    for rule in &rules {
        let csp = rule
            .headers
            .iter()
            .filter(|(k, _)| k.to_lowercase() == "content-security-policy")
            .map(|(_, v)| v.as_str())
            .collect::<Vec<_>>();
        let coop = rule
            .headers
            .iter()
            .filter(|(k, _)| k.to_lowercase() == "cross-origin-opener-policy")
            .map(|(_, v)| v.as_str())
            .collect::<Vec<_>>();
        if is_html(&rule.pattern) {
            if csp.len() != 1 {
                problems.push(format!(
                    "home-one-csp: {} has {} Content-Security-Policy headers (exactly one)",
                    rule.pattern,
                    csp.len()
                ));
            }
            if let Some(p) = framing_problem(Some(&csp.join(", ")), None, false) {
                problems.push(format!("home-framing: {}: {p}", rule.pattern));
            }
        }
        for value in &coop {
            if let Some(p) = coop_problem("home", Some(value))? {
                problems.push(format!("home-coop: {} {p}", rule.pattern));
            }
        }
        if coop.len() > 1 {
            problems.push(format!(
                "home-coop: {} has {} COOP headers",
                rule.pattern,
                coop.len()
            ));
        }
        if rule.pattern.contains("well-known/webauthn") {
            problems.push(format!("home-no-webauthn: _headers names {}", rule.pattern));
        }
    }
    if reads.exists(&library.join(".well-known/webauthn"))? {
        problems.push("home-no-webauthn: the library serves /.well-known/webauthn".into());
    }
    Ok(Some(HomeResult {
        problems,
        paths: rules.into_iter().map(|r| r.pattern).collect(),
    }))
}
pub fn home_web_hosting_problems(root: &Path, dir: &Path) -> io::Result<Option<HomeResult>> {
    let mut reads = ReadSet::new(root)?;
    let result = inspect(&mut reads, dir)?;
    reads.verify()?;
    Ok(result)
}
