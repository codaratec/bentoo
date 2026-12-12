// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Export an explicit static allowlist. Build SDKs and server code never enter
//! the output; all sources are checked before an existing export is moved.
use regex::Regex;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::{Component, Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

const APPS: [&str; 8] = [
    "slides", "spaces", "dash", "type", "draw", "form", "talk", "mail",
];
const LAUNCHER: [&str; 4] = ["index.html", "preview.mjs", "apps.mjs", "catalogs.mjs"];
const PAYLOADS: [&str; 3] = ["bento/deflate-b64", "bento/deflate-b86", "bento/lzma-b91"];
const MAX_FILE: u64 = 64 * 1024 * 1024;
fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.to_string())
}
fn regex(pattern: &str) -> Regex {
    Regex::new(pattern).expect("authored deployment expression")
}
fn no_links(path: &Path) -> io::Result<()> {
    for ancestor in path.ancestors() {
        match fs::symlink_metadata(ancestor) {
            Ok(meta) => {
                #[cfg(windows)]
                let reparse = {
                    use std::os::windows::fs::MetadataExt;
                    meta.file_attributes() & 0x400 != 0
                };
                #[cfg(not(windows))]
                let reparse = false;
                if meta.file_type().is_symlink() || reparse {
                    return Err(invalid(
                        "static export paths cannot traverse symlinks or junctions",
                    ));
                }
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    Ok(())
}
fn file(root: &Path, path: &Path) -> io::Result<Vec<u8>> {
    no_links(path)?;
    let meta = fs::symlink_metadata(path)?;
    if !meta.is_file()
        || meta.file_type().is_symlink()
        || meta.len() > MAX_FILE
        || !path.canonicalize()?.starts_with(root)
    {
        return Err(invalid(format!(
            "static export input is not a bounded regular repository file: {}",
            path.display()
        )));
    }
    let bytes = fs::read(path)?;
    if bytes.len() as u64 > MAX_FILE {
        return Err(invalid("static input grew beyond its export budget"));
    }
    Ok(bytes)
}
struct Tag<'a> {
    name: String,
    attrs: BTreeMap<String, String>,
    body: Option<&'a str>,
}
fn attrs(source: &str) -> io::Result<BTreeMap<String, String>> {
    let mut out = BTreeMap::new();
    let mut at = 0;
    let bytes = source.as_bytes();
    while at < bytes.len() {
        while at < bytes.len() && bytes[at].is_ascii_whitespace() {
            at += 1
        }
        if at == bytes.len() || bytes[at] == b'/' {
            break;
        }
        let start = at;
        while at < bytes.len() && !bytes[at].is_ascii_whitespace() && !b"=/>".contains(&bytes[at]) {
            at += 1
        }
        if start == at {
            return Err(invalid("invalid shell attribute"));
        }
        let name = source[start..at].to_ascii_lowercase();
        while at < bytes.len() && bytes[at].is_ascii_whitespace() {
            at += 1
        }
        let mut value = String::new();
        if bytes.get(at) == Some(&b'=') {
            at += 1;
            while at < bytes.len() && bytes[at].is_ascii_whitespace() {
                at += 1
            }
            if let Some(quote @ (b'\'' | b'"')) = bytes.get(at).copied() {
                at += 1;
                let start = at;
                while at < bytes.len() && bytes[at] != quote {
                    at += 1
                }
                if at == bytes.len() {
                    return Err(invalid("unclosed shell attribute"));
                }
                value = source[start..at].into();
                at += 1;
            } else {
                let start = at;
                while at < bytes.len() && !bytes[at].is_ascii_whitespace() {
                    at += 1
                }
                value = source[start..at].trim_end_matches('/').into();
            }
        }
        if out.insert(name, value).is_some() {
            return Err(invalid("duplicate shell attribute"));
        }
    }
    Ok(out)
}
fn tags(html: &str) -> io::Result<Vec<Tag<'_>>> {
    let lower = html.to_ascii_lowercase();
    let bytes = html.as_bytes();
    let mut at = 0;
    let mut out = Vec::new();
    while let Some(relative) = html[at..].find('<') {
        let start = at + relative;
        if html[start..].starts_with("<!--") {
            at = html[start + 4..]
                .find("-->")
                .map(|end| start + 4 + end + 3)
                .ok_or_else(|| invalid("unclosed shell comment"))?;
            continue;
        }
        let mut end = start + 1;
        let mut quote = 0;
        while end < bytes.len() {
            let c = bytes[end];
            if quote != 0 {
                if c == quote {
                    quote = 0
                }
            } else if matches!(c, b'\'' | b'"') {
                quote = c
            } else if c == b'>' {
                break;
            }
            end += 1;
        }
        if end == bytes.len() || end - start > 64 * 1024 {
            return Err(invalid("invalid or oversized shell tag"));
        }
        let token = &html[start + 1..end];
        at = end + 1;
        if token.starts_with('!') || token.starts_with('?') {
            continue;
        }
        if let Some(closing) = token.strip_prefix('/') {
            if closing.trim().eq_ignore_ascii_case("script") {
                return Err(invalid("orphan shell script closing tag"));
            }
            continue;
        }
        let stop = token
            .find(|c: char| c.is_ascii_whitespace() || c == '/')
            .unwrap_or(token.len());
        let name = token[..stop].to_ascii_lowercase();
        if name.is_empty() {
            continue;
        }
        let attributes = attrs(&token[stop..])?;
        let mut body = None;
        if name == "script" || name == "style" {
            let needle = format!("</{name}");
            let mut search = at;
            let close = loop {
                let offset = lower[search..]
                    .find(&needle)
                    .ok_or_else(|| invalid("unclosed shell rawtext element"))?;
                let found = search + offset;
                let after = found + needle.len();
                if bytes
                    .get(after)
                    .is_some_and(|c| c.is_ascii_whitespace() || *c == b'>' || *c == b'/')
                {
                    break found;
                }
                search = after;
            };
            body = Some(&html[at..close]);
            at = html[close..]
                .find('>')
                .map(|end| close + end + 1)
                .ok_or_else(|| invalid("unclosed rawtext closing tag"))?;
        }
        out.push(Tag {
            name,
            attrs: attributes,
            body,
        });
    }
    Ok(out)
}
fn self_contained(html: &str, app: &str) -> io::Result<()> {
    let all = tags(html)?;
    let attr = |tag: &Tag<'_>, key: &str| tag.attrs.get(key).cloned().unwrap_or_default();
    let generators: Vec<_> = all
        .iter()
        .filter(|t| t.name == "meta" && attr(t, "name").eq_ignore_ascii_case("generator"))
        .collect();
    if generators.len() != 1 || attr(generators[0], "content") != format!("bento-{app}") {
        return Err(invalid(format!(
            "{app}: built shell generator identity does not match"
        )));
    }
    let docs: Vec<_> = all
        .iter()
        .filter(|t| attr(t, "id") == "bento-doc")
        .collect();
    if docs.len() != 1
        || docs[0].name != "script"
        || attr(docs[0], "type") != "application/bento+json"
    {
        return Err(invalid(format!(
            "{app}: one plaintext document block is required"
        )));
    }
    let body = docs[0]
        .body
        .ok_or_else(|| invalid("document block has no text"))?;
    if body.contains('<') {
        return Err(invalid(
            "document block contains an unescaped opening bracket",
        ));
    }
    // A pristine built shell intentionally leaves this block empty; boot
    // creates its starter document. Saved documents must retain their identity.
    if !body.trim().is_empty() {
        let doc: Value = serde_json::from_str(body).map_err(invalid)?;
        if doc["format"] != format!("bento/{app}")
            || !doc["docId"].as_str().is_some_and(|s| !s.is_empty())
        {
            return Err(invalid(format!(
                "{app}: plaintext document format or identity is missing"
            )));
        }
    }
    for id in ["bento-rt", "bento-rt-css"] {
        let blocks: Vec<_> = all.iter().filter(|t| attr(t, "id") == id).collect();
        if blocks.len() != 1
            || blocks[0].name != "script"
            || !PAYLOADS.contains(&attr(blocks[0], "type").as_str())
        {
            return Err(invalid(format!(
                "{app}: missing or unsupported {id} carrier"
            )));
        }
        let payload = blocks[0].body.unwrap_or("").trim();
        let kind = attr(blocks[0], "type");
        if payload.is_empty() || !payload.is_ascii() {
            return Err(invalid("empty or non-ASCII runtime carrier"));
        }
        let valid = if kind.ends_with("b64") {
            payload
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"+/=\r\n".contains(&c))
        } else {
            payload.bytes().all(|c| {
                (0x21..=0x7e).contains(&c)
                    && if kind.ends_with("b91") {
                        !b"<>{".contains(&c)
                    } else {
                        !b"<>&\"'\\-{ ".contains(&c)
                    }
            })
        };
        if !valid {
            return Err(invalid(
                "runtime carrier alphabet does not match its frozen type",
            ));
        }
        if let Some(length) = blocks[0].attrs.get("data-len") {
            if length.parse::<usize>().ok() != Some(payload.len()) {
                return Err(invalid("runtime carrier length mismatch"));
            }
        }
    }
    let css = regex(r#"(?i)@import\b|url\(\s*['"]?\s*(?:https?:|//|/[^/])"#);
    for tag in &all {
        if tag.name == "script" && tag.attrs.contains_key("src") {
            return Err(invalid("built shell has an external script source"));
        }
        if tag.name == "link" {
            let rel = attr(tag, "rel").to_ascii_lowercase();
            let href = attr(tag, "href");
            if rel != "canonical" && !href.starts_with("data:") {
                return Err(invalid("built shell has an external link resource"));
            }
        }
        for key in ["src", "poster", "data", "srcset", "xlink:href"] {
            if tag.name != "script" {
                if let Some(value) = tag.attrs.get(key) {
                    if !value.is_empty() && !value.starts_with("data:") && !value.starts_with('#') {
                        return Err(invalid("built shell has an external embedded resource"));
                    }
                }
            }
        }
        if (tag.name == "style" && css.is_match(tag.body.unwrap_or("")))
            || tag
                .attrs
                .get("style")
                .is_some_and(|value| css.is_match(value))
        {
            return Err(invalid("built shell stylesheet has an external resource"));
        }
    }
    Ok(())
}
fn absolute(path: &Path) -> io::Result<PathBuf> {
    let source = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()?.join(path)
    };
    let mut clean = PathBuf::new();
    no_links(&source)?;
    for part in source.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                if !clean.pop() {
                    return Err(invalid("export output escapes its filesystem root"));
                }
            }
            other => clean.push(other.as_os_str()),
        }
    }
    no_links(&clean)?;
    let mut existing = clean.clone();
    let mut tail = Vec::new();
    while !existing.exists() {
        tail.push(
            existing
                .file_name()
                .ok_or_else(|| invalid("export output has no existing parent"))?
                .to_os_string(),
        );
        existing.pop();
    }
    let mut result = existing.canonicalize()?;
    for item in tail.into_iter().rev() {
        result.push(item)
    }
    Ok(result)
}
fn allowed() -> BTreeSet<String> {
    LAUNCHER
        .into_iter()
        .map(String::from)
        .chain(APPS.into_iter().map(|app| format!("{app}/index.html")))
        .chain(["manifest.json".into()])
        .collect()
}
fn managed_output(path: &Path) -> io::Result<()> {
    let meta = fs::symlink_metadata(path)?;
    if !meta.is_dir() || meta.file_type().is_symlink() {
        return Err(invalid("export output must be a real directory"));
    }
    let entries = fs::read_dir(path)?.collect::<Result<Vec<_>, _>>()?;
    if entries.is_empty() {
        return Ok(());
    }
    let manifest: Value = serde_json::from_slice(
        &file(path, &path.join("manifest.json"))
            .map_err(|_| invalid("existing non-empty output is not a managed static export"))?,
    )
    .map_err(invalid)?;
    if manifest["format"] != "bentoo/static-export" || manifest["version"] != 1 {
        return Err(invalid(
            "existing output is not a supported managed static export",
        ));
    }
    let listed = manifest["files"]
        .as_array()
        .ok_or_else(|| invalid("existing static export has no file inventory"))?;
    let expected = allowed()
        .into_iter()
        .filter(|name| name != "manifest.json")
        .collect::<BTreeSet<_>>();
    let mut names = BTreeSet::new();
    for item in listed {
        let name = item["path"]
            .as_str()
            .ok_or_else(|| invalid("invalid existing static export file path"))?;
        if !expected.contains(name) || !names.insert(name.to_owned()) {
            return Err(invalid(
                "existing static export inventory is not the explicit allowlist",
            ));
        }
        let bytes = file(path, &path.join(name))?;
        if item["bytes"].as_u64() != Some(bytes.len() as u64)
            || item["sha256"].as_str() != Some(format!("{:x}", Sha256::digest(&bytes)).as_str())
        {
            return Err(invalid(
                "existing exported file differs from its owned inventory",
            ));
        }
    }
    if names != expected {
        return Err(invalid("existing static export inventory is incomplete"));
    }
    fn inspect(root: &Path, dir: &Path, allowed: &BTreeSet<String>) -> io::Result<()> {
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let kind = entry.file_type()?;
            if kind.is_symlink() {
                return Err(invalid("existing export contains a symlink"));
            }
            let rel = entry
                .path()
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            if kind.is_dir() {
                if !APPS.contains(&rel.as_str()) {
                    return Err(invalid("existing export contains an unowned directory"));
                }
                inspect(root, &entry.path(), allowed)?;
            } else if !kind.is_file() || !allowed.contains(&rel) {
                return Err(invalid("existing export contains an unowned file"));
            }
        }
        Ok(())
    }
    inspect(path, path, &allowed())
}

pub fn export(root: &Path, output: &Path) -> io::Result<()> {
    no_links(root)?;
    let root = root.canonicalize()?;
    let output = absolute(output)?;
    if output == root || root.starts_with(&output) || output.parent().is_none() {
        return Err(invalid(
            "export output cannot replace the repository or a parent directory",
        ));
    }
    if let Ok(relative) = output.strip_prefix(&root) {
        let first = relative
            .components()
            .next()
            .unwrap()
            .as_os_str()
            .to_string_lossy();
        if APPS.contains(&first.as_ref())
            || [
                ".git", "kernel", "runtime", "convert", "home", "scripts", "site-src", "docs",
                "schema", "server", "tools",
            ]
            .contains(&first.as_ref())
            || (first == "deploy" && !relative.starts_with("deploy/static/public"))
        {
            return Err(invalid(
                "export output cannot replace an authored source directory",
            ));
        }
    }
    if output.exists() {
        managed_output(&output)?;
    }
    let mut files = BTreeMap::<String, Vec<u8>>::new();
    for name in LAUNCHER {
        files.insert(
            name.into(),
            file(&root, &root.join("home/local-preview").join(name))?,
        );
    }
    let preview = std::str::from_utf8(&files["preview.mjs"]).map_err(invalid)?;
    if regex(r"\b(fetch|XMLHttpRequest|WebSocket|EventSource)\b|/api/").is_match(preview) {
        return Err(invalid(
            "static launcher must not depend on an API or network transport",
        ));
    }
    let apps = std::str::from_utf8(&files["apps.mjs"]).map_err(invalid)?;
    let ids: Vec<_> = regex(r#"\bid:\s*['"]([^'"]+)['"]"#)
        .captures_iter(apps)
        .map(|c| c[1].to_string())
        .collect();
    if ids.len() != 8
        || ids.iter().cloned().collect::<BTreeSet<_>>()
            != APPS.into_iter().map(String::from).collect()
    {
        return Err(invalid("static launcher must name every app exactly once"));
    }
    let mut total = 0usize;
    for app in APPS {
        let bytes = file(
            &root,
            &root.join(format!("{app}/dist-single/bentoo_{app}.bento.html")),
        )?;
        total = total
            .checked_add(bytes.len())
            .ok_or_else(|| invalid("static export size overflow"))?;
        if total > 256 * 1024 * 1024 {
            return Err(invalid("static suite exceeds its export budget"));
        }
        self_contained(std::str::from_utf8(&bytes).map_err(invalid)?, app)?;
        files.insert(format!("{app}/index.html"), bytes);
    }
    let manifest = json!({"format":"bentoo/static-export","version":1,"files":files.iter().map(|(path,bytes)|json!({"path":path,"bytes":bytes.len(),"sha256":format!("{:x}",Sha256::digest(bytes))})).collect::<Vec<_>>()});
    files.insert(
        "manifest.json".into(),
        serde_json::to_vec_pretty(&manifest).map_err(invalid)?,
    );
    let parent = output.parent().unwrap();
    fs::create_dir_all(parent)?;
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(invalid)?
        .as_nanos();
    let base = output
        .file_name()
        .ok_or_else(|| invalid("export output has no directory name"))?
        .to_string_lossy();
    let stage = parent.join(format!(
        ".{base}.bentoo-stage-{}-{nonce}",
        std::process::id()
    ));
    let backup = parent.join(format!(
        ".{base}.bentoo-backup-{}-{nonce}",
        std::process::id()
    ));
    if stage.exists() || backup.exists() {
        return Err(invalid("export staging name collision"));
    }
    fs::create_dir(&stage)?;
    let written = (|| {
        for (path, bytes) in &files {
            let target = stage.join(path);
            fs::create_dir_all(target.parent().unwrap())?;
            fs::write(target, bytes)?;
        }
        Ok::<_, io::Error>(())
    })();
    if let Err(error) = written {
        let _ = fs::remove_dir_all(&stage);
        return Err(error);
    }
    let had_output = output.exists();
    if had_output {
        if let Err(error) = fs::rename(&output, &backup) {
            let _ = fs::remove_dir_all(&stage);
            return Err(error);
        }
    }
    if let Err(error) = fs::rename(&stage, &output) {
        if had_output {
            if let Err(rollback) = fs::rename(&backup, &output) {
                return Err(invalid(format!(
                    "export publish failed ({error}); old output retained at {} ({rollback})",
                    backup.display()
                )));
            }
        }
        let _ = fs::remove_dir_all(&stage);
        return Err(error);
    }
    if had_output {
        if let Err(error) = fs::remove_dir_all(&backup) {
            eprintln!(
                "static export succeeded; old output backup remains at {}: {error}",
                backup.display()
            );
        }
    }
    println!(
        "static suite: {} (eight HTML apps, launcher and SHA-256 manifest; no server runtime)",
        output.display()
    );
    Ok(())
}
