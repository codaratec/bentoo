// SPDX-License-Identifier: MIT
use super::*;
pub struct Description {
    pub release: Value,
    pub inline_scripts: BTreeMap<String, String>,
    pub inputs: Vec<io_guard::Receipt>,
}
pub fn describe_build(out: &Path, at: &str) -> io::Result<Description> {
    let mut inputs = io_guard::Inputs::new();
    let mut description = capture(out, at, &mut inputs)?;
    inputs.verify()?;
    description.inputs = inputs.receipts();
    Ok(description)
}
pub(super) fn capture(
    out: &Path,
    at: &str,
    inputs: &mut io_guard::Inputs,
) -> io::Result<Description> {
    let info = inputs.json(&out.join("build.json"), JSON_LIMIT)?;
    let mut origins = serde_json::Map::new();
    let mut all_scripts = BTreeMap::new();
    for (role, field) in [("library", "libraryOrigin"), ("frame", "frameOrigin")] {
        let origin = info[field]
            .as_str()
            .ok_or_else(|| invalid("home build has no origin"))?;
        let base = reqwest::Url::parse(origin).map_err(invalid)?;
        if base.origin().ascii_serialization() != origin {
            return Err(invalid("home build origin is not canonical"));
        }
        let dir = out.join(role);
        let mut paths = vec![];
        served_paths(&dir, "", inputs, &mut paths, 0)?;
        let hf = dir.join("_headers");
        let rules = match crate::home_web_serve::read_verified_file(&hf, 128 * 1024)? {
            Some(_) => header_rules(&inputs.text(&hf, 128 * 1024)?)?,
            None => vec![],
        };
        let mut files = serde_json::Map::new();
        for (relative, full) in paths {
            let bytes = inputs.read(&full, 64 * 1024 * 1024)?;
            let text = String::from_utf8_lossy(&bytes);
            let doc = relative.ends_with(".htm") || relative.ends_with(".html");
            let aliases = if role == "library" && relative == "/index.html" {
                vec![relative.as_str(), "/"]
            } else if role == "frame" && relative == "/frame.html" {
                vec![relative.as_str(), "/frame"]
            } else {
                vec![relative.as_str()]
            };
            for p in aliases {
                let mut entry = json!({"sha256":hash(&bytes),"bytes":bytes.len(),"kind":if doc{"document"}else{"asset"}});
                if doc {
                    entry["scripts"] = json!(document_scripts(&text, &format!("{origin}{p}"))?);
                    entry["elements"] = json!(document_elements(&text)?);
                }
                if let Some(csp) = header_for(&rules, p, "content-security-policy") {
                    entry["csp"] = json!(csp);
                }
                if doc {
                    if let Some(cc) = header_for(&rules, p, "cache-control") {
                        entry["cacheControl"] = json!(cc);
                    }
                }
                files.insert(p.into(), entry);
            }
            if doc {
                all_scripts.extend(inline_script_texts(&text));
            }
        }
        origins.insert(origin.into(), json!({"role":role,"files":files}));
    }
    let workers = info["serviceWorkers"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let library = info["libraryOrigin"].as_str().unwrap();
    for w in &workers {
        if w.as_str().is_none_or(|p| {
            origins
                .get(library)
                .and_then(|s| s["files"].get(p))
                .is_none()
        }) {
            return Err(invalid(format!(
                "build.json names a service worker the library does not serve: {w}"
            )));
        }
    }
    Ok(Description {
        release: json!({"at":at,"workers":workers,"origins":origins}),
        inline_scripts: all_scripts,
        inputs: vec![],
    })
}
fn served_paths(
    dir: &Path,
    base: &str,
    inputs: &mut io_guard::Inputs,
    out: &mut Vec<(String, PathBuf)>,
    depth: usize,
) -> io::Result<()> {
    if depth > 64 {
        return Err(invalid("served directory depth exceeded"));
    }
    for (name, directory) in inputs.directory(dir)? {
        let relative = format!("{base}/{name}");
        let path = dir.join(&name);
        if directory {
            served_paths(&path, &relative, inputs, out, depth + 1)?;
        } else if !name.starts_with(['_', '.']) {
            out.push((relative, path));
        }
    }
    Ok(())
}
fn as_parsed(s: &str) -> String {
    s.replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace('\0', "�")
}
pub fn inline_script_texts(html: &str) -> BTreeMap<String, String> {
    crate::release_pins::scan_blocks(html)
        .into_iter()
        .filter(|b| b.tag == "script" && b.src.is_none())
        .map(|b| {
            let text = as_parsed(b.text);
            (hash(text.as_bytes()), text)
        })
        .collect()
}
pub fn document_scripts(html: &str, url: &str) -> io::Result<Vec<Value>> {
    let base = reqwest::Url::parse(url).map_err(invalid)?;
    crate::release_pins::scan_blocks(html).into_iter().filter(|b|b.tag=="script").map(|b|match b.src{Some(src)=>{let u=base.join(&src).map_err(invalid)?;Ok(json!({"src":if u.origin()==base.origin(){u.path().to_string()}else{u.as_str().to_string()}}))},None=>Ok(json!({"sha256":hash(as_parsed(b.text).as_bytes())}))}).collect()
}
fn find(h: &[u16], needle: &str, from: usize) -> Option<usize> {
    let n = needle.encode_utf16().collect::<Vec<_>>();
    h.get(from..)?
        .windows(n.len())
        .position(|s| s == n)
        .map(|p| from + p)
}
pub fn document_elements(html: &str) -> io::Result<Vec<String>> {
    let h = html.encode_utf16().collect::<Vec<_>>();
    let lower = html.to_lowercase().encode_utf16().collect::<Vec<_>>();
    let (mut i, mut template) = (0usize, 0usize);
    let mut out = vec![];
    while i < h.len() {
        let Some(lt) = find(&h, "<", i) else { break };
        if find(&h, "<!--", lt) == Some(lt) {
            i = find(&h, "-->", lt + 4).map_or(h.len(), |e| e + 3);
            continue;
        }
        if matches!(h.get(lt + 1), Some(33 | 63)) {
            i = find(&h, ">", lt).map_or(h.len(), |e| e + 1);
            continue;
        }
        let end = h.get(lt + 1) == Some(&47);
        let start = lt + if end { 2 } else { 1 };
        let stop = (lt + 64).min(h.len());
        if start >= stop || !matches!(h[start],65..=90|97..=122) {
            i = lt + 1;
            continue;
        }
        let mut n = start + 1;
        while n < stop
            && h[n] != 47
            && h[n] != 62
            && !char::from_u32(h[n] as u32).is_some_and(crate::release_pins::js_space)
        {
            n += 1;
        }
        let name = String::from_utf16(&h[start..n])
            .map_err(|_| invalid("unsupported ill-formed UTF16 tag-name window in served HTML"))?
            .to_lowercase();
        let (mut j, mut quote) = (n, None);
        while j < h.len() {
            let c = h[j];
            if let Some(q) = quote {
                if c == q {
                    quote = None;
                }
            } else if c == 34 || c == 39 {
                quote = Some(c);
            } else if c == 62 {
                break;
            }
            j += 1;
        }
        i = j + 1;
        if end {
            if name == "template" && template > 0 {
                template -= 1;
            }
            continue;
        }
        if template == 0 && !matches!(name.as_str(), "html" | "head" | "body") {
            out.push(name.clone());
            if out.len() > 200_000 {
                return Err(invalid("served element count exceeded"));
            }
        }
        if name == "template" {
            template += 1;
        }
        if matches!(
            name.as_str(),
            "script"
                | "style"
                | "textarea"
                | "title"
                | "xmp"
                | "iframe"
                | "noembed"
                | "noframes"
                | "noscript"
                | "plaintext"
        ) {
            i = find(&lower, &format!("</{name}"), i).unwrap_or(h.len());
        }
    }
    Ok(out)
}
type Rule = (String, Vec<(String, String)>);
fn header_rules(text: &str) -> io::Result<Vec<Rule>> {
    let mut rules: Vec<Rule> = vec![];
    let ws = crate::release_pins::js_space;
    let field=regex::Regex::new(r"^[\t\v\f\r \u{00a0}\u{1680}\u{2000}-\u{200a}\u{2028}\u{2029}\u{202f}\u{205f}\u{3000}\u{feff}]+([^:]+):[\t\v\f\r \u{00a0}\u{1680}\u{2000}-\u{200a}\u{2028}\u{2029}\u{202f}\u{205f}\u{3000}\u{feff}]*([^\r\n\u{2028}\u{2029}]*)$").map_err(invalid)?;
    for line in text.split('\n') {
        let trimmed = line.trim_matches(ws);
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if !line.chars().next().is_some_and(ws) {
            rules.push((trimmed.into(), vec![]));
        } else if let (Some(c), Some(rule)) = (field.captures(line), rules.last_mut()) {
            rule.1.push((
                c[1].trim_matches(ws).to_lowercase(),
                c[2].trim_matches(ws).into(),
            ));
        }
    }
    Ok(rules)
}
fn header_for(rules: &[Rule], path: &str, name: &str) -> Option<String> {
    let mut out: Option<String> = None;
    for (pattern, headers) in rules {
        if pattern
            .strip_suffix('*')
            .map_or(pattern == path, |p| path.starts_with(p))
        {
            for (k, v) in headers {
                if k == name {
                    match &mut out {
                        Some(out) => {
                            out.push_str(", ");
                            out.push_str(v)
                        }
                        None => out = Some(v.clone()),
                    }
                }
            }
        }
    }
    out
}
