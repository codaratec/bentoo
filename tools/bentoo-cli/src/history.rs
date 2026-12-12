// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Read-only iOS release-history floor check. No signing/private-key access.
use base64::{
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD},
    Engine,
};
use p256::ecdsa::{signature::Verifier, Signature, VerifyingKey};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::OsString,
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
};

const FILE_LIMIT: u64 = 16 * 1024 * 1024;

pub fn check(root: &Path, warn: bool) -> io::Result<()> {
    let config = Config::from_env(root, |name| std::env::var_os(name));
    let report = match config.and_then(|config| inspect(&config)) {
        Ok(report) => report,
        Err(error) => Report {
            errors: vec![error.to_string()],
            current: Vec::new(),
        },
    };
    for message in &report.errors {
        println!("{}: {message}", if warn { "warning" } else { "error" });
    }
    for message in report.current {
        println!("{message}");
    }
    if !warn && !report.errors.is_empty() {
        return Err(io::Error::other(format!(
            "bundled release history check failed ({} errors)",
            report.errors.len()
        )));
    }
    Ok(())
}

struct Config {
    root: PathBuf,
    site: PathBuf,
    bundled: PathBuf,
    test_key: Option<PathBuf>,
}
impl Config {
    fn from_env(root: &Path, env: impl Fn(&str) -> Option<OsString>) -> io::Result<Self> {
        let root = root.canonicalize()?;
        Ok(Self {
            site: match env("BENTO_SITE_DIR").filter(|value| !value.is_empty()) {
                Some(path) => absolute(PathBuf::from(path))?,
                None => site_dir(&root),
            },
            bundled: env("BENTO_BUNDLED_HISTORY_DIR")
                .filter(|value| !value.is_empty())
                .map(PathBuf::from)
                .unwrap_or_else(|| root.join("home/ios/release-history")),
            test_key: env("BENTO_HISTORY_CHECK_KEY")
                .filter(|value| !value.is_empty())
                .map(PathBuf::from),
            root,
        })
    }
}
#[derive(Default)]
struct Report {
    errors: Vec<String>,
    current: Vec<String>,
}
fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}
fn read(path: &Path) -> io::Result<String> {
    let file = fs::File::open(path)?;
    if file.metadata()?.len() > FILE_LIMIT {
        return Err(invalid(format!(
            "{} exceeds the release-history input budget",
            path.display()
        )));
    }
    let mut text = String::new();
    file.take(FILE_LIMIT + 1).read_to_string(&mut text)?;
    if text.len() as u64 > FILE_LIMIT {
        return Err(invalid("release-history input grew beyond its budget"));
    }
    Ok(text)
}
fn absolute(path: PathBuf) -> io::Result<PathBuf> {
    Ok(if path.is_absolute() {
        path
    } else {
        std::env::current_dir()?.join(path)
    })
}

fn site_dir(root: &Path) -> PathBuf {
    let near = root.parent().unwrap_or(root).join("bento-site");
    if near.exists() {
        return near;
    }
    // Git's worktree files contain all needed location metadata. No git
    // executable, JavaScript runtime, private keys or network is needed.
    let marker = root.join(".git");
    let git = if marker.is_dir() {
        Some(marker)
    } else {
        read(&marker).ok().and_then(|text| {
            text.trim().strip_prefix("gitdir:").map(|value| {
                let path = PathBuf::from(value.trim());
                if path.is_absolute() {
                    path
                } else {
                    root.join(path)
                }
            })
        })
    };
    if let Some(git) = git {
        let common = read(&git.join("commondir"))
            .ok()
            .map(|text| git.join(text.trim()))
            .unwrap_or(git);
        if let Ok(common) = common.canonicalize() {
            if let Some(parent) = common.parent().and_then(Path::parent) {
                return parent.join("bento-site");
            }
        }
    }
    near
}

fn inspect(config: &Config) -> io::Result<Report> {
    if !config.site.join("releases").is_dir() {
        return Err(invalid(format!("no site clone at {} to check the bundled release history against (clone bento-site beside the repo, or set BENTO_SITE_DIR)", config.site.display())));
    }
    let keys = keys(config)?;
    if keys.is_empty() {
        return Err(invalid(
            "no release key is pinned in home/ios/ReleaseKeys.swift",
        ));
    }
    let apps = registry(&read(&config.root.join("scripts/apps.mjs"))?)?;
    let mut report = Report::default();
    let mut published = 0;
    for (dir, id) in apps {
        if id != format!("bento-{dir}") {
            report.errors.push(format!("scripts/apps.mjs names {dir} {id:?}, but ReleaseHistory.historyApp expects bento-{dir}"));
            continue;
        }
        if !config
            .site
            .join("releases")
            .join(&dir)
            .join("manifest.json")
            .exists()
        {
            continue;
        }
        published += 1;
        let path = config.site.join("releases").join(&dir).join("history.json");
        if !path.is_file() {
            report.errors.push(format!(
                "no published release history for {dir}; publish a release first"
            ));
            continue;
        }
        let published = match open(&path, &id, &keys) {
            Ok(history) => history,
            Err(error) => {
                report.errors.push(error.to_string());
                continue;
            }
        };
        let bundled_path = config.bundled.join(format!("{dir}.json"));
        if !bundled_path.is_file() {
            report.errors.push(format!("no bundled release history for {dir}: copy {} to home/ios/release-history/{dir}.json", path.display()));
            continue;
        }
        let bundled = match open(&bundled_path, &id, &keys) {
            Ok(history) => history,
            Err(error) => {
                report.errors.push(error.to_string());
                continue;
            }
        };
        if let Err(error) = successor(&published, &bundled) {
            report.errors.push(format!(
                "the bundled release history for {dir} {error}: copy {} again",
                path.display()
            ));
            continue;
        }
        report.current.push(format!(
            "{dir}: the bundled release history is current ({})",
            bundled["releases"][0]["version"].as_str().unwrap()
        ));
    }
    if published == 0 {
        report
            .current
            .push("no published apps in the site clone".into());
    }
    Ok(report)
}

fn keys(config: &Config) -> io::Result<Vec<VerifyingKey>> {
    if let Some(path) = &config.test_key {
        let jwk: Value = serde_json::from_str(&read(path)?)
            .map_err(|_| invalid("BENTO_HISTORY_CHECK_KEY is not JSON"))?;
        if jwk["kty"] != "EC" || jwk["crv"] != "P-256" || jwk.get("d").is_some() {
            return Err(invalid(
                "BENTO_HISTORY_CHECK_KEY must contain a public P-256 JWK only",
            ));
        }
        return Ok(vec![point(
            jwk["x"].as_str().unwrap_or(""),
            jwk["y"].as_str().unwrap_or(""),
        )?]);
    }
    pinned(&read(&config.root.join("home/ios/ReleaseKeys.swift"))?)
}
fn point(x: &str, y: &str) -> io::Result<VerifyingKey> {
    if x.len() != 43 || y.len() != 43 {
        return Err(invalid(
            "pinned P-256 coordinates must encode exactly 32 bytes",
        ));
    }
    let x = URL_SAFE_NO_PAD
        .decode(x)
        .map_err(|_| invalid("invalid public JWK x coordinate"))?;
    let y = URL_SAFE_NO_PAD
        .decode(y)
        .map_err(|_| invalid("invalid public JWK y coordinate"))?;
    if x.len() != 32 || y.len() != 32 {
        return Err(invalid("invalid P-256 coordinate length"));
    }
    let mut bytes = vec![4];
    bytes.extend(x);
    bytes.extend(y);
    VerifyingKey::from_sec1_bytes(&bytes)
        .map_err(|_| invalid("pinned JWK is not a valid P-256 curve point"))
}
fn pinned(source: &str) -> io::Result<Vec<VerifyingKey>> {
    let tokens = tokens(source)?;
    let at = tokens
        .windows(4)
        .position(|window| {
            window
                .iter()
                .map(Token::text)
                .eq(["static", "let", "pinned", ":"])
        })
        .ok_or_else(|| invalid("no pinned release-key array in home/ios/ReleaseKeys.swift"))?;
    let assignment = tokens[at + 4..]
        .iter()
        .position(|token| token.text() == "=")
        .map(|n| n + at + 4)
        .ok_or_else(|| invalid("pinned public-key array has no assignment"))?;
    let mut at = assignment + 1;
    expect(&tokens, &mut at, "[")?;
    let mut keys = Vec::new();
    while tokens.get(at).is_some_and(|token| token.text() != "]") {
        expect(&tokens, &mut at, "(")?;
        let x = string(&tokens, &mut at)?;
        expect(&tokens, &mut at, ",")?;
        let y = string(&tokens, &mut at)?;
        expect(&tokens, &mut at, ")")?;
        keys.push(point(&x, &y)?);
        if tokens.get(at).is_some_and(|token| token.text() == ",") {
            at += 1;
        } else {
            break;
        }
    }
    expect(&tokens, &mut at, "]")?;
    Ok(keys)
}

fn open(path: &Path, app: &str, keys: &[VerifyingKey]) -> io::Result<Value> {
    let envelope: Value = serde_json::from_str(&read(path)?)
        .map_err(|_| invalid(format!("{} is not JSON", path.display())))?;
    let (Some(payload), Some(signature)) = (envelope["payload"].as_str(), envelope["sig"].as_str())
    else {
        return Err(invalid(format!(
            "{} is not a signed history",
            path.display()
        )));
    };
    let signature = STANDARD
        .decode(signature)
        .ok()
        .and_then(|bytes| Signature::from_slice(&bytes).ok());
    if !signature.is_some_and(|signature| {
        keys.iter()
            .any(|key| key.verify(payload.as_bytes(), &signature).is_ok())
    }) {
        return Err(invalid(format!(
            "{} does not verify with a pinned release key",
            path.display()
        )));
    }
    let history: Value = serde_json::from_str(payload)
        .map_err(|_| invalid(format!("{} has a payload that is not JSON", path.display())))?;
    validate(&history, app).map_err(|reason| {
        invalid(format!(
            "{} is not a v1 history for {app}: {reason}",
            path.display()
        ))
    })?;
    Ok(history)
}
fn version(version: &str) -> Option<Vec<&str>> {
    let parts: Vec<_> = version.split('.').collect();
    if parts.len() != 3
        || parts
            .iter()
            .any(|part| part.is_empty() || !part.bytes().all(|byte| byte.is_ascii_digit()))
    {
        return None;
    }
    Some(
        parts
            .iter()
            .map(|part| {
                let trimmed = part.trim_start_matches('0');
                if trimmed.is_empty() {
                    "0"
                } else {
                    trimmed
                }
            })
            .collect(),
    )
}
fn cmp(a: &str, b: &str) -> std::cmp::Ordering {
    for (a, b) in version(a).unwrap().iter().zip(version(b).unwrap()) {
        let order = a.len().cmp(&b.len()).then_with(|| a.cmp(&b));
        if !order.is_eq() {
            return order;
        }
    }
    std::cmp::Ordering::Equal
}
fn validate(history: &Value, app: &str) -> Result<(), String> {
    if history["v"].as_f64() != Some(1.0) || history["app"].as_str() != Some(app) {
        return Err("wrong version or application id".into());
    }
    let releases = history["releases"]
        .as_array()
        .filter(|releases| !releases.is_empty())
        .ok_or("no releases")?;
    if releases.len() > 100_000 {
        return Err("too many history entries".into());
    }
    let mut seen = BTreeSet::new();
    let mut previous: Option<&str> = None;
    for entry in releases {
        let name = entry["version"].as_str().ok_or("entry has no version")?;
        if version(name).is_none()
            || !entry["sha256"].as_str().is_some_and(|hash| {
                hash.len() == 64
                    && hash
                        .bytes()
                        .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
            })
            || !entry["at"].is_string()
            || entry["pins"]["v"].as_f64() != Some(1.0)
            || !entry["pins"]["blocks"].is_object()
        {
            return Err(format!("entry {name} is malformed"));
        }
        if !seen.insert(name) {
            return Err(format!("version {name} appears twice"));
        }
        if previous.is_some_and(|previous| !cmp(previous, name).is_gt()) {
            return Err(format!("entries are not newest-first at {name}"));
        }
        previous = Some(name);
    }
    Ok(())
}
fn successor(published: &Value, bundled: &Value) -> Result<(), String> {
    let old = published["releases"].as_array().unwrap();
    let new = bundled["releases"].as_array().unwrap();
    if cmp(
        new[0]["version"].as_str().unwrap(),
        old[0]["version"].as_str().unwrap(),
    )
    .is_lt()
    {
        return Err(format!(
            "({}) is older than the published one ({})",
            new[0]["version"], old[0]["version"]
        ));
    }
    let entries: BTreeMap<_, _> = new
        .iter()
        .map(|entry| (entry["version"].as_str().unwrap(), entry))
        .collect();
    for entry in old {
        let version = entry["version"].as_str().unwrap();
        if !entries.get(version).is_some_and(|other| {
            serde_json::to_string(other).unwrap() == serde_json::to_string(entry).unwrap()
        }) {
            return Err(format!("lacks or changes {version}, which is published"));
        }
    }
    Ok(())
}

// Only static data literals are accepted. Registry syntax changes fail closed;
// no executable JavaScript is evaluated to discover which apps need histories.
fn registry(source: &str) -> io::Result<BTreeMap<String, String>> {
    let tokens = tokens(source)?;
    let start = tokens
        .windows(4)
        .position(|window| {
            window
                .iter()
                .map(Token::text)
                .eq(["export", "const", "APPS", "="])
        })
        .ok_or_else(|| invalid("scripts/apps.mjs has no static APPS registry"))?;
    let mut at = start + 4;
    expect(&tokens, &mut at, "{")?;
    let mut result = BTreeMap::new();
    let mut app_ids = BTreeSet::new();
    let mut names = BTreeSet::new();
    while tokens.get(at).is_some_and(|token| token.text() != "}") {
        let name = property(&tokens, &mut at)?;
        if !names.insert(name) {
            return Err(invalid("duplicate APPS registry key"));
        }
        expect(&tokens, &mut at, ":")?;
        expect(&tokens, &mut at, "{")?;
        let mut dir = None;
        let mut id = None;
        let mut fields = BTreeSet::new();
        while tokens.get(at).is_some_and(|token| token.text() != "}") {
            let name = property(&tokens, &mut at)?;
            if !fields.insert(name.clone()) {
                return Err(invalid("duplicate field in APPS registry"));
            }
            expect(&tokens, &mut at, ":")?;
            if name == "dir" || name == "appId" {
                let value = string(&tokens, &mut at)?;
                if name == "dir" {
                    dir = Some(value);
                } else {
                    id = Some(value);
                }
            } else {
                skip_value(&tokens, &mut at)?;
            }
            if tokens.get(at).is_some_and(|token| token.text() == ",") {
                at += 1;
            } else {
                break;
            }
        }
        expect(&tokens, &mut at, "}")?;
        let dir = dir
            .filter(|name| {
                !name.is_empty()
                    && name.bytes().all(|byte| {
                        byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-'
                    })
            })
            .ok_or_else(|| invalid("APPS directory must be a literal safe directory name"))?;
        let id = id.ok_or_else(|| invalid("APPS entry has no literal appId"))?;
        if !app_ids.insert(id.clone()) || result.insert(dir, id).is_some() {
            return Err(invalid("duplicate directory or appId in APPS registry"));
        }
        if tokens.get(at).is_some_and(|token| token.text() == ",") {
            at += 1;
        } else {
            break;
        }
    }
    expect(&tokens, &mut at, "}")?;
    if tokens[at..]
        .iter()
        .any(|token| matches!(token, Token::Text(text) if text == "APPS"))
    {
        return Err(invalid("APPS registry must remain a static data literal"));
    }
    if result.is_empty() {
        return Err(invalid("APPS registry is empty"));
    }
    Ok(result)
}

#[derive(Debug)]
enum Token {
    Text(String),
    String(String),
}
impl Token {
    fn text(&self) -> &str {
        match self {
            Self::Text(text) | Self::String(text) => text,
        }
    }
}
fn expect(tokens: &[Token], at: &mut usize, expected: &str) -> io::Result<()> {
    if !tokens
        .get(*at)
        .is_some_and(|token| matches!(token, Token::Text(text) if text == expected))
    {
        return Err(invalid(format!(
            "unsupported static metadata syntax (expected {expected})"
        )));
    }
    *at += 1;
    Ok(())
}
fn string(tokens: &[Token], at: &mut usize) -> io::Result<String> {
    if let Some(Token::String(value)) = tokens.get(*at) {
        *at += 1;
        return Ok(value.clone());
    }
    Err(invalid("expected a static quoted metadata string"))
}
fn property(tokens: &[Token], at: &mut usize) -> io::Result<String> {
    let token = tokens
        .get(*at)
        .ok_or_else(|| invalid("unterminated metadata object"))?;
    if !matches!(token, Token::String(_))
        && !token
            .text()
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"_$".contains(&byte))
    {
        return Err(invalid("unsupported metadata property or registry spread"));
    }
    *at += 1;
    Ok(token.text().into())
}
fn skip_value(tokens: &[Token], at: &mut usize) -> io::Result<()> {
    match tokens.get(*at) {
        Some(Token::String(_)) => {
            *at += 1;
            Ok(())
        }
        Some(Token::Text(text))
            if matches!(text.as_str(), "true" | "false" | "null")
                || (!text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())) =>
        {
            *at += 1;
            Ok(())
        }
        _ => Err(invalid(
            "APPS fields must be static string, boolean or numeric literals",
        )),
    }
}
fn tokens(source: &str) -> io::Result<Vec<Token>> {
    if source.len() > FILE_LIMIT as usize {
        return Err(invalid("metadata source exceeds the input budget"));
    }
    let bytes = source.as_bytes();
    let mut at = 0;
    let mut result = Vec::new();
    while at < bytes.len() {
        if bytes[at].is_ascii_whitespace() {
            at += 1;
            continue;
        }
        if bytes.get(at..at + 2) == Some(b"//") {
            while at < bytes.len() && bytes[at] != b'\n' {
                at += 1;
            }
            continue;
        }
        if bytes.get(at..at + 2) == Some(b"/*") {
            let mut depth = 1;
            at += 2;
            while at < bytes.len() && depth > 0 {
                if bytes.get(at..at + 2) == Some(b"/*") {
                    depth += 1;
                    at += 2;
                } else if bytes.get(at..at + 2) == Some(b"*/") {
                    depth -= 1;
                    at += 2;
                } else {
                    at += 1;
                }
            }
            if depth > 0 {
                return Err(invalid("unterminated metadata comment"));
            }
            continue;
        }
        if matches!(bytes[at], b'\'' | b'"' | b'`') {
            let quote = bytes[at];
            at += 1;
            let begin = at;
            while at < bytes.len() && bytes[at] != quote {
                if bytes[at] == b'\\' {
                    at += 1;
                }
                at += 1;
            }
            if at >= bytes.len() {
                return Err(invalid("unterminated metadata string"));
            }
            let value = &source[begin..at];
            // Metadata identities and key coordinates need no escape sequences.
            // Opaque non-identity strings are still tokenized as a single value.
            result.push(if quote == b'`' {
                Token::Text(format!("`{value}`"))
            } else {
                Token::String(value.into())
            });
            at += 1;
        } else if bytes[at].is_ascii_alphanumeric() || b"_$".contains(&bytes[at]) {
            let begin = at;
            while at < bytes.len()
                && (bytes[at].is_ascii_alphanumeric() || b"_$".contains(&bytes[at]))
            {
                at += 1;
            }
            result.push(Token::Text(source[begin..at].into()));
        } else {
            let ch = source[at..].chars().next().unwrap();
            at += ch.len_utf8();
            result.push(Token::Text(ch.to_string()));
        }
        if result.len() > 1_000_000 {
            return Err(invalid("too many metadata tokens"));
        }
    }
    Ok(result)
}

#[cfg(test)]
#[path = "history/tests.rs"]
mod tests;
