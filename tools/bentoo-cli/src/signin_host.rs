// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The Bentoo authors
//! Native counterpart of `scripts/test-signin-host-browser.mjs`: the bento/id
//! sign-in host in a real browser. Every origin is answered by a Rust-owned
//! dynamic CDP Fetch responder (the real `server/signin` worker headers and
//! assets, the opener pages, and the directory stub with the kernel's offline
//! WebAuthn assertion verifier), each popup carries a CDP virtual authenticator
//! with the person's passkey, and all nine source mutants are rebuilt from
//! copies of the real site. No Node, Playwright or JavaScript host process runs.
use crate::browser::{Browser, DynamicResponse, MockHit, Page};
use base64::{
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD},
    Engine,
};
use p256::{
    ecdsa::{signature::Verifier, Signature, VerifyingKey},
    elliptic_curve::sec1::ToEncodedPoint,
};
use regex::Regex;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{self, Read, Write},
    net::{Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tungstenite::{stream::MaybeTlsStream, Message, WebSocket};

const SOURCE: &str = "scripts/test-signin-host-browser.mjs";
const PIN: &str = "c693f35098dbf1fa39907ae78c61e6050440853ffa543203cc0c02d78810e520";
const HOME: &str = "https://home.bento.page";
const S: &str = "https://signin.id.bento.page";
const ATTACKER: &str = "https://attacker.example";
const DIR: &str = "https://id.bento.page";
const BENTO: &str = "https://bento.page";
const RP_ID: &str = "id.bento.page";
const ACCOUNT: &str = "alice@example.com";
// A fixed P-256 passkey for rp id.bento.page (the browser's virtual
// authenticator signs with the PKCS#8 key; the directory verifies with PK_PUB).
const PK_PUB: &str = "BFdgdw7pfs96MBKqxMmqwh4MIsq9YDrvRv6iaOWrgC6d6f4fi1czP8V2U9P6HSSuZj3cb0mqQYQdC4EOcZYqmVk";
const PK_PKCS8: &str = "MIGHAgEAMBMGByqGSM49AgEGCCqGSM49AwEHBG0wawIBAQQgjZbJVWFMswnA7Nyx/iFQbIDT/4Tcd15DDelDdxlV4UmhRANCAARXYHcO6X7PejASqsTJqsIeDCLKvWA670b+omjlq4Aunen+H4tXMz/FdlPT+h0krmY93G9JqkGEHQuBDnGWKplZ";
const CRED_ID: &str = "alice-passkey-01";
const USER: &[u8] = b"acct-alice-0001";
const N: [u8; 32] = [
    0xff, 0xff, 0xff, 0xff, 0x00, 0x00, 0x00, 0x00, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
    0xff, 0xbc, 0xe6, 0xfa, 0xad, 0xa7, 0x17, 0x9e, 0x84, 0xf3, 0xb9, 0xca, 0xc2, 0xfc, 0x63,
    0x25, 0x51,
];

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}

fn sleep(millis: u64) {
    thread::sleep(Duration::from_millis(millis));
}

fn normalized_hash(path: &Path) -> io::Result<String> {
    let source = fs::read_to_string(path)?;
    Ok(format!(
        "{:x}",
        Sha256::digest(source.replace("\r\n", "\n").as_bytes())
    ))
}

fn approve_source(root: &Path) -> io::Result<PathBuf> {
    if normalized_hash(&root.join(SOURCE))? != PIN {
        return Err(invalid(
            "sign-in host original source changed; review its complete body before updating the pin",
        ));
    }
    let site = root.join("server/signin");
    if !site.join("src/worker.js").is_file() || !site.join("public/signin.js").is_file() {
        return Err(invalid("server/signin source is missing"));
    }
    Ok(root.to_path_buf())
}

fn check(results: &mut Vec<(bool, String)>, condition: bool, message: impl Into<String>) {
    let message = message.into();
    println!("  {}    {}", if condition { "ok" } else { "FAIL" }, message);
    results.push((condition, message));
}

fn b64u(bytes: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(bytes)
}
fn b64u_dec(s: &str) -> Option<Vec<u8>> {
    if !s
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return None;
    }
    URL_SAFE_NO_PAD.decode(s).ok()
}
fn sha256(bytes: &[u8]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hasher.finalize().into()
}
fn unix_millis() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}
fn rand_bytes(len: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(len);
    let mut counter = 0u64;
    while out.len() < len {
        let seed = format!(
            "{}:{}:{}:{}",
            unix_millis(),
            std::process::id(),
            counter,
            len
        );
        counter += 1;
        out.extend_from_slice(&sha256(seed.as_bytes()));
    }
    out.truncate(len);
    out
}

// ---- the site, honest or with one rule broken ---------------------------------
type Edit = (&'static str, &'static str, &'static str);
const MUTANTS: &[(&str, &[Edit])] = &[
    (
        "foreign-opener",
        &[(
            "public/signin.js",
            "  if (e.origin !== HOME) return show('refused', 'wrong-origin')\n",
            "",
        )],
    ),
    (
        "reply-star",
        &[(
            "public/signin.js",
            "if (to) to.postMessage(msg, HOME)",
            "if (to) to.postMessage(msg, '*')",
        )],
    ),
    (
        "url-params",
        &[(
            "public/signin.js",
            "  if (!window.opener) return show('refused', 'no-opener')\n",
            concat!(
                "  const q = new URLSearchParams(location.search || location.hash.slice(1))\n",
                "  if (q.get('t') === 'enrol') { taken = true; request = { W: q.get('W'), kx: q.get('kx'), label: q.get('label'), rq: HOME }; $('label').textContent = request.label; show('consent'); return }\n",
                "  if (!window.opener) return show('refused', 'no-opener')\n",
            ),
        )],
    ),
    (
        "any-request",
        &[
            (
                "public/signin.js",
                "  if (Object.keys(m).sort().join(',') !== 'W,kx,label,t') return 'not-a-request'\n  if (m.t !== 'enrol') return 'not-a-request'\n",
                "  if (m.t !== 'enrol') return { ...m, W: '', kx: '', label: String(m.t) }\n",
            ),
            (
                "public/signin.js",
                "    const text = wdevText({ W: request.W, kx: request.kx, address: request.account, rosHash: ch.rosHash, label: request.label, at: ch.at, nonce: ch.nonce })",
                "    const text = request.t ? 'ros.' + request.t + '.' + b64u(new TextEncoder().encode(JSON.stringify(request))) + '.' + ch.nonce : wdevText({ W: request.W, kx: request.kx, address: request.account, rosHash: ch.rosHash, label: request.label, at: ch.at, nonce: ch.nonce })",
            ),
        ],
    ),
    (
        "signal",
        &[(
            "public/signin.js",
            "  if (Object.keys(m).sort().join(',') !== 'W,kx,label,t') return 'not-a-request'\n",
            concat!(
                "  if (m.t === 'signal') { await PublicKeyCredential.signalAllAcceptedCredentials({ rpId: RP_ID, userId: m.userId, allAcceptedCredentialIds: [] }); return 'signalled' }\n",
                "  if (Object.keys(m).sort().join(',') !== 'W,kx,label,t') return 'not-a-request'\n",
            ),
        )],
    ),
    (
        "framed",
        &[
            ("src/worker.js", "  \"frame-ancestors 'none'\",\n", ""),
            ("src/worker.js", "  'x-frame-options': 'DENY',\n", ""),
        ],
    ),
    (
        "noopener",
        &[(
            "public/signin.js",
            "  if (!window.opener) return show('refused', 'no-opener')\n",
            "",
        )],
    ),
    (
        "incident-generic",
        &[(
            "public/signin.js",
            "    if (err && err.code === 'incident') return show('paused', 'incident')\n",
            "",
        )],
    ),
    (
        "coop",
        &[(
            "src/worker.js",
            "  'x-frame-options': 'DENY',\n",
            "  'x-frame-options': 'DENY',\n  'cross-origin-opener-policy': 'same-origin',\n",
        )],
    ),
];

struct Site {
    dir: PathBuf,
    headers: Vec<(String, String)>,
    files: BTreeMap<String, (String, String)>,
}
impl Site {
    fn load(dir: PathBuf) -> io::Result<Self> {
        let worker = fs::read_to_string(dir.join("src/worker.js"))?;
        // CSP is the array between `export const CSP = [` and `].join('; ')`.
        let csp = worker
            .split_once("export const CSP = [")
            .and_then(|(_, rest)| rest.split_once("].join('; ')"))
            .map(|(body, _)| {
                body.lines()
                    .map(str::trim)
                    .filter(|line| !line.is_empty())
                    .map(|line| {
                        let line = line.trim_end_matches(',').trim();
                        let inner = line
                            .strip_prefix('"')
                            .and_then(|s| s.strip_suffix('"'))
                            .or_else(|| line.strip_prefix('`').and_then(|s| s.strip_suffix('`')))
                            .unwrap_or(line);
                        inner.replace("${DIRECTORY_ORIGIN}", DIR)
                    })
                    .collect::<Vec<_>>()
                    .join("; ")
            })
            .ok_or_else(|| invalid("sign-in worker CSP could not be parsed"))?;
        let block = |name: &str| -> io::Result<&str> {
            let marker = format!("export const {name} = Object.freeze({{");
            worker
                .split_once(&marker)
                .and_then(|(_, rest)| rest.split_once("})"))
                .map(|(body, _)| body)
                .ok_or_else(|| invalid(format!("sign-in worker {name} could not be parsed")))
        };
        let quoted = |s: &str| -> String {
            s.trim()
                .trim_end_matches(',')
                .trim()
                .trim_matches(|c| c == '\'' || c == '"')
                .to_string()
        };
        let mut headers = vec![("content-security-policy".to_string(), csp)];
        for line in block("HEADERS")?.lines() {
            let line = line.trim();
            if let Some((key, value)) = line.split_once(':') {
                headers.push((quoted(key), quoted(value)));
            }
        }
        let mut files = BTreeMap::new();
        for line in block("FILES")?.lines() {
            let line = line.trim();
            if let Some((path, rest)) = line.split_once(": [") {
                let rest = rest.trim().trim_end_matches("],").trim_end_matches(']');
                if let Some((file, content_type)) = rest.split_once(", ") {
                    files.insert(
                        quoted(path),
                        (quoted(file), quoted(content_type)),
                    );
                }
            }
        }
        if headers.len() < 3 || files.len() < 5 {
            return Err(invalid("sign-in worker headers or files parsed too small"));
        }
        Ok(Self {
            dir,
            headers,
            files,
        })
    }
    fn answer(&self, method: &str, url: &str) -> (u16, Vec<(String, String)>, Vec<u8>) {
        let text = |status, body: &[u8]| {
            (
                status,
                vec![("content-type".into(), "text/plain; charset=utf-8".into())],
                body.to_vec(),
            )
        };
        let head = method == "HEAD";
        if method != "GET" && !head {
            return text(405, b"Method not allowed\n");
        }
        let path = reqwest::Url::parse(url)
            .map(|u| u.path().to_string())
            .unwrap_or_default();
        let Some((file, content_type)) = self.files.get(&path) else {
            return text(404, b"Not found\n");
        };
        let path = self.dir.join("public").join(file.trim_start_matches('/'));
        let Ok(body) = fs::read(path) else {
            return text(404, b"Not found\n");
        };
        let mut headers = self.headers.clone();
        headers.push(("content-type".into(), content_type.clone()));
        (200, headers, if head { vec![] } else { body })
    }
}

fn copy_dir(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let name = entry.file_name();
        let dest = to.join(&name);
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &dest)?;
        } else {
            fs::copy(entry.path(), dest)?;
        }
    }
    Ok(())
}

fn site(root: &Path, tmp: &Path, mutant: Option<&str>) -> io::Result<Site> {
    let original = root.join("server/signin");
    let Some(mutant) = mutant else {
        return Site::load(original);
    };
    let edits = MUTANTS
        .iter()
        .find(|(name, _)| *name == mutant)
        .map(|(_, edits)| *edits)
        .ok_or_else(|| invalid(format!("unknown sign-in host mutant {mutant}")))?;
    let dir = tmp.join(mutant);
    if dir.exists() {
        fs::remove_dir_all(&dir)?;
    }
    copy_dir(&original, &dir)?;
    for (file, from, to) in edits {
        let path = dir.join(file);
        let text = fs::read_to_string(&path)?;
        let n = text.matches(from).count();
        if n != 1 {
            return Err(invalid(format!(
                "mutant {mutant}: its edit occurs {n} times in {file}, not once; update the mutant"
            )));
        }
        fs::write(&path, text.replacen(from, to, 1))?;
    }
    Site::load(dir)
}

// ---- kernel/src/webauthn.ts: strict JSON and DER, offline assertion check -----
#[derive(Clone, Debug)]
enum Json {
    Null,
    Bool(bool),
    Str(String),
    Obj(BTreeMap<String, Json>),
}
impl Json {
    fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Json::Obj(map) => map.get(key),
            _ => None,
        }
    }
    fn as_str(&self) -> Option<&str> {
        match self {
            Json::Str(s) => Some(s),
            _ => None,
        }
    }
    fn as_bool(&self) -> Option<bool> {
        match self {
            Json::Bool(b) => Some(*b),
            _ => None,
        }
    }
}
struct StrictJson<'a> {
    text: &'a [u8],
    i: usize,
}
impl<'a> StrictJson<'a> {
    fn ws(&mut self) {
        while self.i < self.text.len()
            && matches!(self.text[self.i], b' ' | b'\t' | b'\n' | b'\r')
        {
            self.i += 1;
        }
    }
    fn string(&mut self) -> Result<String, ()> {
        if self.text.get(self.i) != Some(&b'"') {
            return Err(());
        }
        self.i += 1;
        let mut out = Vec::new();
        loop {
            let c = *self.text.get(self.i).ok_or(())?;
            self.i += 1;
            if c == b'"' {
                return String::from_utf8(out).map_err(|_| ());
            }
            if c < 0x20 {
                return Err(());
            }
            if c != b'\\' {
                out.push(c);
                continue;
            }
            let e = *self.text.get(self.i).ok_or(())?;
            self.i += 1;
            match e {
                b'"' => out.push(b'"'),
                b'\\' => out.push(b'\\'),
                b'/' => out.push(b'/'),
                b'b' => out.push(0x08),
                b'f' => out.push(0x0c),
                b'n' => out.push(b'\n'),
                b'r' => out.push(b'\r'),
                b't' => out.push(b'\t'),
                b'u' => {
                    let hex = |at: usize| -> Result<u32, ()> {
                        let s = std::str::from_utf8(self.text.get(at..at + 4).ok_or(())?)
                            .map_err(|_| ())?;
                        u32::from_str_radix(s, 16).map_err(|_| ())
                    };
                    let u = hex(self.i)?;
                    self.i += 4;
                    if (0xd800..=0xdbff).contains(&u) {
                        if self.text.get(self.i..self.i + 2) != Some(b"\\u") {
                            return Err(());
                        }
                        let low = hex(self.i + 2)?;
                        if !(0xdc00..=0xdfff).contains(&low) {
                            return Err(());
                        }
                        self.i += 6;
                        let cp = 0x10000 + ((u - 0xd800) << 10) + (low - 0xdc00);
                        let ch = char::from_u32(cp).ok_or(())?;
                        let mut buf = [0u8; 4];
                        out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
                    } else if (0xdc00..=0xdfff).contains(&u) {
                        return Err(());
                    } else {
                        let ch = char::from_u32(u).ok_or(())?;
                        let mut buf = [0u8; 4];
                        out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
                    }
                }
                _ => return Err(()),
            }
        }
    }
    fn value(&mut self, depth: usize) -> Result<Json, ()> {
        if depth > 16 {
            return Err(());
        }
        self.ws();
        match self.text.get(self.i) {
            Some(b'{') => {
                self.i += 1;
                let mut map = BTreeMap::new();
                self.ws();
                if self.text.get(self.i) == Some(&b'}') {
                    self.i += 1;
                    return Ok(Json::Obj(map));
                }
                loop {
                    self.ws();
                    let key = self.string()?;
                    if map.contains_key(&key) {
                        return Err(()); // duplicate key, after unescaping
                    }
                    self.ws();
                    if self.text.get(self.i) != Some(&b':') {
                        return Err(());
                    }
                    self.i += 1;
                    let value = self.value(depth + 1)?;
                    map.insert(key, value);
                    self.ws();
                    match self.text.get(self.i) {
                        Some(b'}') => {
                            self.i += 1;
                            return Ok(Json::Obj(map));
                        }
                        Some(b',') => self.i += 1,
                        _ => return Err(()),
                    }
                }
            }
            Some(b'[') => {
                self.i += 1;
                let mut items = Vec::new();
                self.ws();
                if self.text.get(self.i) == Some(&b']') {
                    self.i += 1;
                    return Ok(Json::Null); // arrays never hold the fields we check
                }
                loop {
                    items.push(self.value(depth + 1)?);
                    self.ws();
                    match self.text.get(self.i) {
                        Some(b']') => {
                            self.i += 1;
                            return Ok(Json::Null);
                        }
                        Some(b',') => self.i += 1,
                        _ => return Err(()),
                    }
                }
            }
            Some(b'"') => Ok(Json::Str(self.string()?)),
            Some(b't') if self.text[self.i..].starts_with(b"true") => {
                self.i += 4;
                Ok(Json::Bool(true))
            }
            Some(b'f') if self.text[self.i..].starts_with(b"false") => {
                self.i += 5;
                Ok(Json::Bool(false))
            }
            Some(b'n') if self.text[self.i..].starts_with(b"null") => {
                self.i += 4;
                Ok(Json::Null)
            }
            Some(_) => {
                // A JSON number: leading zeros and invalid syntax rejected.
                let start = self.i;
                if self.text.get(self.i) == Some(&b'-') {
                    self.i += 1;
                }
                match self.text.get(self.i) {
                    Some(b'0') => self.i += 1,
                    Some(b'1'..=b'9') => {
                        while matches!(self.text.get(self.i), Some(b'0'..=b'9')) {
                            self.i += 1;
                        }
                    }
                    _ => return Err(()),
                }
                if self.text.get(self.i) == Some(&b'.') {
                    self.i += 1;
                    if !matches!(self.text.get(self.i), Some(b'0'..=b'9')) {
                        return Err(());
                    }
                    while matches!(self.text.get(self.i), Some(b'0'..=b'9')) {
                        self.i += 1;
                    }
                }
                if matches!(self.text.get(self.i), Some(b'e' | b'E')) {
                    self.i += 1;
                    if matches!(self.text.get(self.i), Some(b'+' | b'-')) {
                        self.i += 1;
                    }
                    if !matches!(self.text.get(self.i), Some(b'0'..=b'9')) {
                        return Err(());
                    }
                    while matches!(self.text.get(self.i), Some(b'0'..=b'9')) {
                        self.i += 1;
                    }
                }
                let _ = start;
                Ok(Json::Null)
            }
            None => Err(()),
        }
    }
}
fn parse_strict_json(bytes: &[u8]) -> Result<Json, ()> {
    let mut parser = StrictJson { text: bytes, i: 0 };
    let value = parser.value(0)?;
    parser.ws();
    if parser.i != bytes.len() {
        return Err(());
    }
    Ok(value)
}
fn big(bytes: &[u8]) -> [u8; 32] {
    let mut out = [0u8; 32];
    for &b in bytes {
        let mut carry = b as u16;
        for i in (0..32).rev() {
            let v = (out[i] as u16) * 256 + carry;
            out[i] = (v & 0xff) as u8;
            carry = v >> 8;
        }
    }
    out
}
fn cmp_be(a: &[u8], b: &[u8]) -> std::cmp::Ordering {
    for (x, y) in a.iter().zip(b.iter()) {
        match x.cmp(y) {
            std::cmp::Ordering::Equal => {}
            order => return order,
        }
    }
    a.len().cmp(&b.len())
}
fn der_to_raw(der: &[u8]) -> Option<[u8; 64]> {
    if der.len() < 8 || der.len() > 72 || der[0] != 0x30 || der[1] != (der.len() - 2) as u8 {
        return None;
    }
    let mut out = [0u8; 64];
    let mut i = 2;
    for p in 0..2 {
        if der.get(i) != Some(&0x02) {
            return None;
        }
        let len = *der.get(i + 1)? as usize;
        if !(1..=33).contains(&len) || i + 2 + len > der.len() {
            return None;
        }
        let v = &der[i + 2..i + 2 + len];
        if v[0] & 0x80 != 0 {
            return None;
        }
        if len > 1 && v[0] == 0 && v[1] & 0x80 == 0 {
            return None;
        }
        let x = big(v);
        if x == [0u8; 32] || cmp_be(&x, &N) != std::cmp::Ordering::Less {
            return None;
        }
        out[p * 32..p * 32 + 32].copy_from_slice(&x);
        i += 2 + len;
    }
    if i != der.len() {
        return None;
    }
    Some(out)
}
fn halve_n() -> [u8; 32] {
    let mut out = N;
    let mut carry = 0u16;
    for b in &mut out {
        let v = (*b as u16) >> 1 | (carry << 7);
        carry = *b as u16 & 1;
        *b = v as u8;
    }
    out
}
fn normalise_s(raw: [u8; 64]) -> [u8; 64] {
    if cmp_be(&raw[32..64], &halve_n()) != std::cmp::Ordering::Greater {
        return raw;
    }
    // n - s, 32-byte big-endian subtraction.
    let mut out = raw;
    let mut borrow = 0i32;
    for i in (0..32).rev() {
        let diff = N[i] as i32 - raw[32 + i] as i32 - borrow;
        if diff < 0 {
            out[32 + i] = (diff + 256) as u8;
            borrow = 1;
        } else {
            out[32 + i] = diff as u8;
            borrow = 0;
        }
    }
    out
}

/// `kernel/src/webauthn.ts: verifyAssertion` for the directory's single passkey.
fn verify_assertion(assertion: &Value, challenge: &[u8]) -> &'static str {
    let Some(a) = assertion.as_object() else {
        return "grammar";
    };
    let field = |name: &str| -> Option<Vec<u8>> {
        b64u_dec(a.get(name)?.as_str()?)
    };
    let (Some(ad), Some(cdj), Some(der)) = (field("authenticatorData"), field("clientDataJSON"), field("signature")) else {
        return "grammar";
    };
    if ad.len() < 37 || ad.len() > 1024 || cdj.len() > 4096 {
        return "grammar";
    }
    let flags = ad[32];
    if flags & 0x40 != 0 {
        return "grammar";
    }
    if flags & 0x80 == 0 && ad.len() != 37 {
        return "grammar";
    }
    if flags & 0x80 != 0 && ad.len() == 37 {
        return "grammar";
    }
    if flags & 0x10 != 0 && flags & 0x08 == 0 {
        return "grammar";
    }
    // Strict UTF-8 (a BOM is kept and fails the strict JSON parser).
    let Ok(cd) = parse_strict_json(&cdj) else {
        return "grammar";
    };
    if cd.get("type").and_then(Json::as_str) != Some("webauthn.get") {
        return "type";
    }
    let Some(ch) = cd.get("challenge").and_then(Json::as_str).and_then(b64u_dec) else {
        return "challenge";
    };
    if ch != challenge {
        return "challenge";
    }
    if cd.get("origin").and_then(Json::as_str) != Some(S) {
        return "origin";
    }
    if cd.get("crossOrigin").is_some_and(|v| v.as_bool() != Some(false)) || cd.get("topOrigin").is_some() {
        return "cross-origin";
    }
    if ad[..32] != sha256(RP_ID.as_bytes()) {
        return "rp";
    }
    if flags & 0x01 == 0 {
        return "up";
    }
    if flags & 0x04 == 0 {
        return "uv";
    }
    let Some(raw0) = der_to_raw(&der) else {
        return "signature";
    };
    let raw = normalise_s(raw0);
    let Some(pub_key) = b64u_dec(PK_PUB) else {
        return "key";
    };
    let Ok(key) = VerifyingKey::from_sec1_bytes(&pub_key) else {
        return "key";
    };
    let Ok(sig) = Signature::from_slice(&raw) else {
        return "signature";
    };
    let mut signed = Vec::with_capacity(ad.len() + 32);
    signed.extend_from_slice(&ad);
    signed.extend_from_slice(&sha256(&cdj));
    if key.verify(&signed, &sig).is_err() {
        return "signature";
    }
    "ok"
}

// ---- the browser's routed origins --------------------------------------------
const HOME_LIB_HEAD: &str = "<!doctype html><meta charset=utf-8><title>";
const HOME_LIB_MID: &str = "</title><script>\nwindow.HM = { msgs: [], w: null,\n  open(url, feat) { this.w = window.open(url || '";
const HOME_LIB_END: &str = "/', 'signin', feat || 'popup,width=520,height=640'); return !!this.w },\n  send(m) { this.w.postMessage(m, '";
const HOME_LIB_TAIL: &str = "' ) },\n}\naddEventListener('message', (e) => HM.msgs.push({ origin: e.origin, data: e.data, fromPopup: e.source === HM.w }))\n</script>";
fn home_lib(title: &str, extra: &str) -> Vec<u8> {
    format!(
        "{HOME_LIB_HEAD}{title}{HOME_LIB_MID}{S}{HOME_LIB_END}{S}{HOME_LIB_TAIL}{extra}"
    )
    .into_bytes()
}
fn probe_html() -> Vec<u8> {
    let user = b64u(USER);
    let cred = b64u(CRED_ID.as_bytes());
    format!(
        r#"<!doctype html><meta charset=utf-8><title>probe</title><script>
window.probe = async () => {{
  const out = {{}}, ch = crypto.getRandomValues(new Uint8Array(32))
  const name = (e) => (e && e.name) || String(e)
  try {{ await navigator.credentials.create({{ publicKey: {{ rp: {{ id: 'id.bento.page', name: 'x' }}, user: {{ id: new Uint8Array(8), name: 'x', displayName: 'x' }}, challenge: ch, pubKeyCredParams: [{{ type: 'public-key', alg: -7 }}] }} }}); out.create = 'OK' }} catch (e) {{ out.create = name(e) }}
  try {{ await navigator.credentials.get({{ publicKey: {{ rpId: 'id.bento.page', challenge: ch, allowCredentials: [] }} }}); out.get = 'OK' }} catch (e) {{ out.get = name(e) }}
  const P = window.PublicKeyCredential
  for (const [m, arg] of [['signalAllAcceptedCredentials', {{ rpId: 'id.bento.page', userId: '{user}', allAcceptedCredentialIds: [] }}],
    ['signalUnknownCredential', {{ rpId: 'id.bento.page', credentialId: '{cred}' }}],
    ['signalCurrentUserDetails', {{ rpId: 'id.bento.page', userId: '{user}', name: 'renamed', displayName: 'renamed' }}]]) {{
    if (typeof P[m] !== 'function') {{ out[m] = 'absent'; continue }}
    try {{ await P[m](arg); out[m] = 'OK' }} catch (e) {{ out[m] = name(e) }}
  }}
  return out
}}</script>"#
    )
    .into_bytes()
}

#[derive(Clone, Debug)]
struct DirRow {
    os: String,
    rq: String,
    verify: String,
    kind: String,
    w: Option<String>,
}
struct EnvState {
    site: Arc<Site>,
    home_headers: Vec<(String, String)>,
    probe_origins: BTreeSet<String>,
    dir_incident: Option<String>,
    dir_log: Vec<DirRow>,
    challenged: Vec<String>,
}
impl EnvState {
    fn new(site: Site) -> Self {
        Self {
            site: Arc::new(site),
            home_headers: vec![],
            probe_origins: BTreeSet::new(),
            dir_incident: None,
            dir_log: vec![],
            challenged: vec![],
        }
    }
}
fn cors() -> Vec<(String, String)> {
    vec![
        ("access-control-allow-origin".into(), S.into()),
        ("content-type".into(), "application/json".into()),
    ]
}
fn html_response(status: u16, headers: Vec<(String, String)>, body: Vec<u8>) -> DynamicResponse {
    let mut headers = headers;
    if !headers.iter().any(|(k, _)| k.eq_ignore_ascii_case("content-type")) {
        headers.push(("content-type".into(), "text/html".into()));
    }
    headers.push(("cache-control".into(), "no-store".into()));
    DynamicResponse {
        status,
        headers,
        body,
    }
}
fn respond(state: &Arc<Mutex<EnvState>>, hit: &MockHit) -> Option<DynamicResponse> {
    let u = reqwest::Url::parse(&hit.url).ok()?;
    if u.path() == "/favicon.ico" {
        return None;
    }
    let origin = format!("{}://{}", u.scheme(), u.host_str()?);
    let mut st = state.lock().unwrap_or_else(|e| e.into_inner());
    match origin.as_str() {
        S => {
            if st.probe_origins.contains(S) && u.path() == "/probe" {
                return Some(html_response(200, vec![], probe_html()));
            }
            let (status, headers, body) = st.site.answer(&hit.method, &hit.url);
            Some(DynamicResponse {
                status,
                headers,
                body,
            })
        }
        HOME | ATTACKER | BENTO => {
            if u.path() == "/probe" {
                return Some(html_response(200, vec![], probe_html()));
            }
            if u.path() == "/frame" {
                let extra = format!(
                    "<iframe id=f src=\"{S}/\" allow=\"publickey-credentials-get *; publickey-credentials-create *\" width=500 height=500></iframe>"
                );
                return Some(html_response(200, vec![], home_lib("frame", &extra)));
            }
            let headers = if origin == HOME {
                st.home_headers.clone()
            } else {
                vec![]
            };
            Some(html_response(200, headers, home_lib(&origin, "")))
        }
        DIR => {
            if hit.method != "POST" {
                return Some(DynamicResponse {
                    status: 404,
                    headers: cors(),
                    body: b"".to_vec(),
                });
            }
            if st.dir_incident.as_deref() == Some(u.path()) {
                return Some(DynamicResponse {
                    status: 503,
                    headers: cors(),
                    body: br#"{"error":"incident"}"#.to_vec(),
                });
            }
            if u.path() == "/v1/web/challenge" {
                let body: Value = serde_json::from_str(&hit.post_data).unwrap_or(Value::Null);
                st.challenged
                    .push(body["address"].as_str().unwrap_or("").to_string());
                let answer = json!({
                    "nonce": b64u(&rand_bytes(24)),
                    "at": unix_millis(),
                    "rosHash": b64u(&rand_bytes(32)),
                });
                return Some(DynamicResponse {
                    status: 200,
                    headers: cors(),
                    body: answer.to_string().into_bytes(),
                });
            }
            if u.path() == "/v1/web/enrol" {
                let body: Value = serde_json::from_str(&hit.post_data).unwrap_or(Value::Null);
                let text = body["text"].as_str().unwrap_or("");
                let parts: Vec<&str> = text.split('.').collect();
                let verify = verify_assertion(&body["assertion"], &sha256(text.as_bytes()));
                let os = hit.origin.clone().unwrap_or_default();
                st.dir_log.push(DirRow {
                    os: os.clone(),
                    rq: body["rq"].as_str().unwrap_or("").to_string(),
                    verify: verify.to_string(),
                    kind: parts.first().copied().unwrap_or("").to_string(),
                    w: if parts.first().copied() == Some("wdev") {
                        parts.get(1).copied().map(str::to_string)
                    } else {
                        None
                    },
                });
                if os != S || verify != "ok" {
                    return Some(DynamicResponse {
                        status: 403,
                        headers: cors(),
                        body: br#"{"ok":false}"#.to_vec(),
                    });
                }
                let answer = json!({
                    "ok": true,
                    "wdev": text,
                    "watt": format!("watt.{}.countersigned", parts.get(1).copied().unwrap_or("")),
                });
                return Some(DynamicResponse {
                    status: 200,
                    headers: cors(),
                    body: answer.to_string().into_bytes(),
                });
            }
            Some(DynamicResponse {
                status: 404,
                headers: cors(),
                body: b"{}".to_vec(),
            })
        }
        _ => None,
    }
}

// ---- the loopback off-box proxy ----------------------------------------------
struct Offbox {
    addr: SocketAddr,
    hits: Arc<Mutex<Vec<String>>>,
    stop: Arc<AtomicBool>,
    thread: Option<thread::JoinHandle<()>>,
}
impl Offbox {
    fn start() -> io::Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        listener.set_nonblocking(true)?;
        let addr = listener.local_addr()?;
        let stop = Arc::new(AtomicBool::new(false));
        let stopping = stop.clone();
        let hits = Arc::new(Mutex::new(Vec::new()));
        let log = hits.clone();
        let worker = thread::spawn(move || {
            while !stopping.load(Ordering::Acquire) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let _ = handle_proxy(&mut stream, &log);
                    }
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => sleep(10),
                    Err(_) => break,
                }
            }
        });
        Ok(Self {
            addr,
            hits,
            stop,
            thread: Some(worker),
        })
    }
    fn clear(&self) {
        if let Ok(mut log) = self.hits.lock() {
            log.clear();
        }
    }
    fn denied(&self) -> io::Result<Vec<String>> {
        self.hits
            .lock()
            .map(|log| log.clone())
            .map_err(|_| invalid("off-box proxy log is unavailable"))
    }
}
impl Drop for Offbox {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(worker) = self.thread.take() {
            let _ = worker.join();
        }
    }
}
fn handle_proxy(stream: &mut TcpStream, log: &Arc<Mutex<Vec<String>>>) -> io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_millis(300)))?;
    stream.set_write_timeout(Some(Duration::from_secs(2)))?;
    let mut request = Vec::new();
    let mut buffer = [0u8; 1024];
    let deadline = Instant::now() + Duration::from_secs(2);
    while !request.windows(4).any(|w| w == b"\r\n\r\n") {
        if Instant::now() >= deadline {
            return Ok(());
        }
        match stream.read(&mut buffer) {
            Ok(0) => return Ok(()),
            Ok(n) => request.extend_from_slice(&buffer[..n]),
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) =>
            {
                continue
            }
            Err(e) => return Err(e),
        }
        if request.len() > 16_384 {
            return Ok(());
        }
    }
    let text = std::str::from_utf8(&request).map_err(|_| invalid("non-UTF8 proxy request"))?;
    let first = text.lines().next().unwrap_or("");
    let mut parts = first.split_ascii_whitespace();
    let method = parts.next().unwrap_or("");
    let target = parts.next().unwrap_or("");
    let host = if method == "CONNECT" {
        target.to_string()
    } else if let Ok(url) = reqwest::Url::parse(target) {
        url.host_str()
            .map(|h| match url.port() {
                Some(port) => format!("{h}:{port}"),
                None => h.to_string(),
            })
            .unwrap_or_else(|| target.to_string())
    } else {
        text.lines()
            .find_map(|line| {
                let (name, value) = line.split_once(':')?;
                name.eq_ignore_ascii_case("host")
                    .then(|| value.trim().to_string())
            })
            .unwrap_or_default()
    };
    if let Ok(mut log) = log.lock() {
        if log.len() < 4096 {
            log.push(host);
        }
    }
    stream.write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")?;
    stream.flush()?;
    let _ = stream.shutdown(Shutdown::Both);
    Ok(())
}

fn netlog_lookups(path: &Path) -> Vec<String> {
    let Ok(text) = fs::read_to_string(path) else {
        return vec!["unreadable".into()];
    };
    let trimmed = text.trim_end();
    let cleaned = if trimmed.ends_with(',') {
        format!("{}{}", trimmed.trim_end_matches(','), "]}")
    } else {
        text.clone()
    };
    let Ok(log) = serde_json::from_str::<Value>(&cleaned) else {
        return vec!["unparseable".into()];
    };
    let types = log["constants"]["logEventTypes"].as_object();
    let mut ids = BTreeSet::new();
    for event in log["events"].as_array().into_iter().flatten() {
        let kind = event["type"].as_u64();
        let name = kind.and_then(|k| {
            types.and_then(|t| {
                t.iter()
                    .find(|(_, v)| v.as_u64() == Some(k))
                    .map(|(name, _)| name.as_str())
            })
        });
        if name.is_some_and(|n| {
            matches!(
                n,
                "HOST_RESOLVER_MANAGER_JOB_STARTED"
                    | "HOST_RESOLVER_SYSTEM_TASK"
                    | "HOST_RESOLVER_DNS_TASK"
            )
        }) {
            if let Some(id) = event["source"]["id"].as_u64() {
                ids.insert(id);
            }
        }
    }
    let mut hosts = BTreeSet::new();
    for event in log["events"].as_array().into_iter().flatten() {
        if event["source"]["id"].as_u64().is_some_and(|id| ids.contains(&id)) {
            if let Some(host) = event["params"]["host"].as_str() {
                hosts.insert(host.to_string());
            }
        }
    }
    if !ids.is_empty() && hosts.is_empty() {
        return vec![format!("{} unnamed", ids.len())];
    }
    hosts.into_iter().collect()
}

// ---- context-wide CDP routing (popups included, before their first request) --
struct RouteContext {
    offbox_targets: Arc<Mutex<BTreeSet<String>>>,
    sessions: Arc<Mutex<Vec<(String, String)>>>,
    refused: Arc<Mutex<Vec<String>>>,
    thread: Option<thread::JoinHandle<()>>,
}
impl RouteContext {
    fn start(browser: &Browser, state: Arc<Mutex<EnvState>>) -> io::Result<Self> {
        let url = browser
            .debugger_url()
            .map_err(|e| invalid(format!("browser debugger URL: {e}")))?;
        let (socket, _) = tungstenite::connect(&url)
            .map_err(|e| invalid(format!("route context connect {url}: {e}")))?;
        if let MaybeTlsStream::Plain(stream) = socket.get_ref() {
            stream.set_read_timeout(Some(Duration::from_millis(100)))?;
        }
        let offbox_targets = Arc::new(Mutex::new(BTreeSet::new()));
        let sessions = Arc::new(Mutex::new(Vec::new()));
        let refused = Arc::new(Mutex::new(Vec::new()));
        let thread = {
            let (offbox_targets, sessions, refused) = (
                offbox_targets.clone(),
                sessions.clone(),
                refused.clone(),
            );
            thread::spawn(move || {
                let _ = route_loop(socket, state, offbox_targets, sessions, refused);
            })
        };
        Ok(Self {
            offbox_targets,
            sessions,
            refused,
            thread: Some(thread),
        })
    }
    fn session_of(&self, target_id: &str) -> Option<String> {
        self.sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .find(|(target, _)| target == target_id)
            .map(|(_, session)| session.clone())
    }
    fn allow_offbox(&self, session: &str) {
        if let Ok(mut set) = self.offbox_targets.lock() {
            set.insert(session.to_string());
        }
    }
    fn take_refused(&self) -> Vec<String> {
        self.refused
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
}
impl Drop for RouteContext {
    fn drop(&mut self) {
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
fn cdp_send(
    socket: &mut WebSocket<MaybeTlsStream<TcpStream>>,
    session: Option<&str>,
    method: &str,
    params: Value,
    id: u64,
) -> io::Result<()> {
    let mut message = json!({"id":id,"method":method,"params":params});
    if let Some(session) = session {
        message["sessionId"] = json!(session);
    }
    socket
        .send(Message::Text(message.to_string().into()))
        .map_err(invalid)
}
fn route_loop(
    mut socket: WebSocket<MaybeTlsStream<TcpStream>>,
    state: Arc<Mutex<EnvState>>,
    offbox_targets: Arc<Mutex<BTreeSet<String>>>,
    sessions: Arc<Mutex<Vec<(String, String)>>>,
    refused: Arc<Mutex<Vec<String>>>,
) -> io::Result<()> {
    let mut next_id = 0u64;
    next_id += 1;
    cdp_send(
        &mut socket,
        None,
        "Target.setAutoAttach",
        json!({"autoAttach":true,"waitForDebuggerOnStart":true,"flatten":true}),
        next_id,
    )?;
    loop {
        let message = match socket.read() {
            Ok(Message::Text(text)) => text,
            Ok(_) => continue,
            Err(tungstenite::Error::Io(e))
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) =>
            {
                continue
            }
            Err(e) => return Err(invalid(format!("route context socket: {e}"))),
        };
        let value: Value = serde_json::from_str(&message).map_err(invalid)?;
        let event_session = value["sessionId"]
            .as_str()
            .or_else(|| value["params"]["sessionId"].as_str())
            .unwrap_or("");
        match value["method"].as_str() {
            Some("Target.attachedToTarget") => {
                let session = value["params"]["sessionId"].as_str().unwrap_or("").to_string();
                let target = value["params"]["targetInfo"]["targetId"]
                    .as_str()
                    .unwrap_or("")
                    .to_string();
                if let Ok(mut list) = sessions.lock() {
                    list.push((target, session.clone()));
                }
                let target_type = value["params"]["targetInfo"]["type"].as_str().unwrap_or("");
                if target_type == "page" || target_type == "iframe" {
                    for method in ["Page.enable", "Runtime.enable", "Network.enable"] {
                        next_id += 1;
                        cdp_send(&mut socket, Some(&session), method, json!({}), next_id)?;
                    }
                    next_id += 1;
                    cdp_send(
                        &mut socket,
                        Some(&session),
                        "Fetch.enable",
                        json!({"patterns":[{"urlPattern":"*","requestStage":"Request"}]}),
                        next_id,
                    )?;
                    next_id += 1;
                    cdp_send(
                        &mut socket,
                        Some(&session),
                        "Runtime.runIfWaitingForDebugger",
                        json!({}),
                        next_id,
                    )?;
                }
            }
            Some("Target.detachedFromTarget") => {
                let session = event_session;
                if let Ok(mut list) = sessions.lock() {
                    list.retain(|(_, s)| s != session);
                }
                if let Ok(mut set) = offbox_targets.lock() {
                    set.remove(session);
                }
            }
            Some("Fetch.requestPaused") => {
                let session = event_session;
                let request_id = value["params"]["requestId"].clone();
                let request = &value["params"]["request"];
                let url = request["url"].as_str().unwrap_or("");
                let offbox = offbox_targets
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .contains(session);
                let action = if offbox || url.starts_with("file:")
                    || url.starts_with("data:")
                    || url.starts_with("blob:")
                {
                    Some(("Fetch.continueRequest", json!({})))
                } else {
                    let hit = MockHit {
                        url: url.to_string(),
                        method: request["method"].as_str().unwrap_or("GET").to_string(),
                        origin: request["headers"].as_object().and_then(|headers| {
                            headers
                                .iter()
                                .find(|(name, _)| name.eq_ignore_ascii_case("origin"))
                                .and_then(|(_, value)| value.as_str())
                                .map(str::to_string)
                        }),
                        post_data: request["postData"].as_str().unwrap_or("").to_string(),
                    };
                    let response = respond(&state, &hit);
                    match response {
                        Some(response) => {
                            let headers: Vec<Value> = response
                                .headers
                                .iter()
                                .map(|(name, value)| json!({"name":name,"value":value}))
                                .collect();
                            Some((
                                "Fetch.fulfillRequest",
                                json!({
                                    "responseCode":response.status,
                                    "responseHeaders":headers,
                                    "body":STANDARD.encode(&response.body)
                                }),
                            ))
                        }
                        None => {
                            if let Ok(mut log) = refused.lock() {
                                log.push(url.to_string());
                            }
                            Some((
                                "Fetch.failRequest",
                                json!({"errorReason":"BlockedByClient"}),
                            ))
                        }
                    }
                };
                if let Some((method, mut params)) = action {
                    params["requestId"] = request_id;
                    next_id += 1;
                    cdp_send(&mut socket, Some(session), method, params, next_id)?;
                }
            }
            _ => {}
        }
    }
}

// ---- browser session ---------------------------------------------------------
struct Popup {
    id: String,
    page: Page,
    authenticator: Option<String>,
    live: bool,
}
struct Harness {
    browser: Browser,
    main: Page,
    main_id: String,
    popups: Vec<Popup>,
    known: BTreeSet<String>,
    closed_pages: Vec<Page>,
    state: Arc<Mutex<EnvState>>,
    routes: RouteContext,
    site_root: PathBuf,
    tmp: PathBuf,
}
impl Harness {
    fn attach_authenticator(page: &mut Page) -> io::Result<String> {
        page.command("WebAuthn.enable", json!({}))?;
        let result = page.command(
            "WebAuthn.addVirtualAuthenticator",
            json!({"options":{
                "protocol":"ctap2", "ctap2Version":"ctap2_1", "transport":"internal",
                "hasResidentKey":true, "hasUserVerification":true, "isUserVerified":true,
                "automaticPresenceSimulation":true
            }}),
        )?;
        let id = result["authenticatorId"]
            .as_str()
            .ok_or_else(|| invalid("WebAuthn.addVirtualAuthenticator returned no id"))?
            .to_string();
        page.command(
            "WebAuthn.addCredential",
            json!({"authenticatorId":id, "credential":{
                "credentialId": STANDARD.encode(CRED_ID),
                "isResidentCredential":true,
                "rpId":RP_ID,
                "privateKey":PK_PKCS8,
                "userHandle":STANDARD.encode(USER),
                "signCount":0
            }}),
        )?;
        // Records any Signal API call a page makes (CDP-injected, so CSP does not apply).
        let signals = r#"(()=>{window.__signals=[];const P=window.PublicKeyCredential
for(const m of ['signalAllAcceptedCredentials','signalUnknownCredential','signalCurrentUserDetails'])
if(P&&typeof P[m]==='function'){const f=P[m].bind(P);P[m]=(a)=>{window.__signals.push(m);return f(a)}}})()"#;
        page.command(
            "Page.addScriptToEvaluateOnNewDocument",
            json!({"source": signals}),
        )?;
        let _ = page.evaluate(signals);
        Ok(id)
    }
    fn discover_popups(&mut self) -> io::Result<()> {
        for (id, url) in self.browser.page_targets()? {
            if id == self.main_id || self.known.contains(&id) || !url.starts_with("https://") {
                continue;
            }
            self.known.insert(id.clone());
            let mut page = match self.browser.attach_page(&id) {
                Ok(page) => page,
                Err(_) => continue,
            };
            let authenticator = Self::attach_authenticator(&mut page).ok();
            self.popups.push(Popup {
                id,
                page,
                authenticator,
                live: true,
            });
        }
        Ok(())
    }
    fn alive(&self, popup: &Popup) -> io::Result<bool> {
        Ok(self
            .browser
            .page_targets()?
            .iter()
            .any(|(id, _)| id == &popup.id))
    }
    fn state(&mut self, index: usize) -> io::Result<Vec<String>> {
        self.discover_popups()?;
        if index >= self.popups.len() || !self.alive(&self.popups[index])? {
            return Ok(vec!["closed".into(), "".into()]);
        }
        match self.popups[index].page.evaluate(
            "[document.body?.dataset?.state||'', document.body?.dataset?.reason||'']",
        ) {
            Ok(v) => Ok(vec![
                v[0].as_str().unwrap_or("").to_string(),
                v[1].as_str().unwrap_or("").to_string(),
            ]),
            Err(_) => Ok(vec!["closed".into(), "".into()]),
        }
    }
    fn settled(&mut self, index: usize, not: &[&str], ms: u64) -> io::Result<Vec<String>> {
        let until = Instant::now() + Duration::from_millis(ms);
        loop {
            let s = self.state(index)?;
            if !not.contains(&s[0].as_str()) {
                return Ok(s);
            }
            if Instant::now() >= until {
                return Ok(s);
            }
            sleep(40);
        }
    }
    fn last_popup(&mut self) -> io::Result<usize> {
        let until = Instant::now() + Duration::from_secs(5);
        loop {
            self.discover_popups()?;
            let last = self.popups.iter_mut().rposition(|popup| popup.live);
            if let Some(index) = last {
                // Wait for the popup's initial load to settle.
                let _ = self.state(index);
                return Ok(index);
            }
            if Instant::now() >= until {
                return Err(invalid("timed out waiting for the sign-in popup"));
            }
            sleep(30);
        }
    }
    fn eval_gesture(&mut self, expression: &str) -> io::Result<Value> {
        let result = self.main.command(
            "Runtime.evaluate",
            json!({"expression":expression,"userGesture":true,"returnByValue":true,"awaitPromise":true}),
        )?;
        if result.get("exceptionDetails").is_some() {
            return Err(invalid(format!("browser evaluation: {}", result["exceptionDetails"])));
        }
        Ok(result["result"]["value"].clone())
    }
    fn msgs(&mut self) -> io::Result<Vec<Value>> {
        Ok(self.main.evaluate("HM.msgs")?.as_array().cloned().unwrap_or_default())
    }
    fn dir_log(&self) -> Vec<DirRow> {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).dir_log.clone()
    }
    fn challenged(&self) -> Vec<String> {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).challenged.clone()
    }
    fn reset(&mut self, mutant: Option<&str>, home_headers: Vec<(String, String)>) -> io::Result<()> {
        let site = site(&self.site_root, &self.tmp, mutant)?;
        {
            let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
            st.site = Arc::new(site);
            st.home_headers = home_headers;
            st.dir_log.clear();
            st.probe_origins.clear();
            st.dir_incident = None;
        }
        let live: Vec<(String, usize)> = self
            .popups
            .iter()
            .enumerate()
            .filter(|(_, popup)| popup.live)
            .map(|(i, popup)| (popup.id.clone(), i))
            .collect();
        let targets = self.browser.page_targets()?;
        for (id, i) in live {
            if targets.iter().any(|(target, _)| *target == id) {
                let _ = self.popups[i].page.command("Page.close", json!({}));
            }
        }
        self.closed_pages.extend(self.popups.drain(..).map(|p| p.page));
        self.known.clear();
        self.known.insert(self.main_id.clone());
        Ok(())
    }
    fn open_from(
        &mut self,
        origin: &str,
        url: Option<&str>,
        feat: Option<&str>,
    ) -> io::Result<usize> {
        let nonce = b64u(&rand_bytes(12));
        self.main
            .command("Page.navigate", json!({"url":format!("{origin}/?r={nonce}")}))?;
        self.main.wait("!!window.HM")?;
        let open = format!(
            "HM.open({}, {})",
            serde_json::to_string(url.unwrap_or("")).map_err(invalid)?,
            serde_json::to_string(feat.unwrap_or("")).map_err(invalid)?
        );
        if self.eval_gesture(&open)? != true {
            return Err(invalid(format!("HM.open did not open a popup ({open})")));
        }
        let index = self.last_popup()?;
        self.settled(index, &["loading"], 4000)?;
        Ok(index)
    }
    fn send(&mut self, index: usize, message: Value) -> io::Result<()> {
        let expr = format!("HM.send({})", message);
        self.main.evaluate(&expr)?;
        self.settled(index, &["loading", "waiting"], 4000)?;
        Ok(())
    }
    fn approve(&mut self, index: usize) -> io::Result<()> {
        self.discover_popups()?;
        self.popups[index].page.command(
            "Runtime.evaluate",
            json!({
                "expression":"document.getElementById('approve')?.click()",
                "userGesture":true, "returnByValue":true
            }),
        )?;
        self.settled(index, &["loading", "waiting", "consent", "working"], 6000)?;
        Ok(())
    }
    fn inner_text(&mut self, index: usize, selector: &str) -> io::Result<String> {
        let expr = format!(
            "document.querySelector({})?.innerText || ''",
            serde_json::to_string(selector).map_err(invalid)?
        );
        Ok(self.popups[index]
            .page
            .evaluate(&expr)?
            .as_str()
            .unwrap_or("")
            .to_string())
    }
    fn visible(&mut self, index: usize, selector: &str) -> io::Result<bool> {
        let expr = format!(
            "(()=>{{const e=document.querySelector({});if(!e)return false;const r=e.getBoundingClientRect();return !e.hidden&&r.width>0&&r.height>0&&e.checkVisibility?.()!==false}})()",
            serde_json::to_string(selector).map_err(invalid)?
        );
        Ok(self.popups[index].page.evaluate(&expr)? == true)
    }
    fn creds(&mut self, index: usize) -> io::Result<usize> {
        let id = self.popups[index]
            .authenticator
            .as_deref()
            .map(str::to_string)
            .ok_or_else(|| invalid("virtual authenticator was not attached"))?;
        let result = self.popups[index]
            .page
            .command("WebAuthn.getCredentials", json!({"authenticatorId":id}))?;
        Ok(result["credentials"].as_array().map(Vec::len).unwrap_or(0))
    }
    fn signals(&mut self, index: usize) -> io::Result<Vec<String>> {
        let v = self.popups[index]
            .page
            .evaluate("window.__signals||[]")?;
        Ok(v.as_array()
            .into_iter()
            .flatten()
            .filter_map(|x| x.as_str().map(str::to_string))
            .collect())
    }
    fn set_account(&mut self, account: Option<&str>) -> io::Result<()> {
        let mut page = self.browser.page()?;
        let id = page.target_id()?;
        self.known.insert(id.clone());
        page.command("Page.navigate", json!({"url":format!("{S}/")}))?;
        page.wait("!!document.body")?;
        let expr = match account {
            Some(a) => format!("localStorage.setItem('bento-id-account', {})", serde_json::to_string(a).map_err(invalid)?),
            None => "localStorage.removeItem('bento-id-account')".to_string(),
        };
        page.evaluate(&expr)?;
        page.command("Page.close", json!({}))?;
        self.known.remove(&id);
        self.closed_pages.push(page);
        Ok(())
    }
}
/// Generates the browser key pair W and key-agreement key pair kx that
/// bento/home sends to the sign-in host, with W's private JWK for the H1 row.
fn keys() -> io::Result<Value> {
    let point = || -> io::Result<(Vec<u8>, [u8; 32])> {
        loop {
            let bytes: [u8; 32] = rand_bytes(32)
                .try_into()
                .map_err(|_| invalid("short random scalar"))?;
            if let Ok(secret) = p256::SecretKey::from_slice(&bytes) {
                let pub_bytes = secret.public_key().to_encoded_point(false).as_bytes().to_vec();
                return Ok((pub_bytes, bytes));
            }
        }
    };
    let (w_pub, w_priv) = point()?;
    let (kx_pub, _) = point()?;
    Ok(json!({
        "Wpub": b64u(&w_pub),
        "kxPub": b64u(&kx_pub),
        "Wjwk": {
            "kty": "EC", "crv": "P-256",
            "x": b64u(&w_pub[1..33]), "y": b64u(&w_pub[33..65]), "d": b64u(&w_priv)
        }
    }))
}
fn enrol_msg(k: &Value, label: &str) -> Value {
    json!({"t":"enrol", "W":k["Wpub"], "kx":k["kxPub"], "label":label})
}

// ---- the rows -----------------------------------------------------------------
fn run_rows(h: &mut Harness, results: &mut Vec<(bool, String)>) -> io::Result<()> {
    // P1: the round trip
    h.reset(None, vec![])?;
    let k = keys()?;
    let pop = h.open_from(HOME, None, None)?;
    check(results, h.state(pop)?[0] == "waiting", "the sign-in host waits for bento/home");
    let ready: Vec<Value> = h.msgs()?
        .into_iter()
        .filter(|m| m["data"]["t"] == "ready")
        .collect();
    check(
        results,
        ready.len() == 1 && ready[0]["origin"] == S && ready[0]["fromPopup"] == true,
        format!("bento/home got one 'ready' from {S}"),
    );
    h.send(pop, enrol_msg(&k, "Chrome on MacBook"))?;
    check(results, h.state(pop)?[0] == "consent", "the consent screen is shown");
    let consent = h.inner_text(pop, "[data-for=consent]")?;
    check(results, consent.contains(HOME), "it names the opener by its real origin");
    check(
        results,
        consent.contains("Name chosen by bento/home") && consent.contains("Chrome on MacBook"),
        "it shows the label as chosen by bento/home",
    );
    check(
        results,
        Regex::new(r"Approve only if you just asked bento/home to sign in")
            .map_err(invalid)?
            .is_match(&consent),
        "it says approve only if you just asked bento/home to sign in",
    );
    check(
        results,
        consent.contains("This page cannot check which device holds the key bento/home sent."),
        "it says it cannot check which device holds the key (the claim rows are in the engines rig)",
    );
    h.approve(pop)?;
    check(results, h.state(pop)?[0] == "done", "the sign-in host finished");
    let got: Vec<Value> = h.msgs()?
        .into_iter()
        .filter(|m| m["data"]["t"] == "enrolled")
        .collect();
    check(
        results,
        got.len() == 1
            && got[0]["origin"] == S
            && got[0]["fromPopup"] == true
            && got[0]["data"]["wdev"].as_str().and_then(|s| s.split('.').nth(1)) == Some(k["Wpub"].as_str().unwrap_or("")),
        "bento/home received enrolled, from the sign-in host, for its own key",
    );
    let d = h.dir_log();
    check(
        results,
        d.len() == 1
            && d[0].os == S
            && d[0].rq == HOME
            && d[0].verify == "ok"
            && d[0].w.as_deref() == k["Wpub"].as_str(),
        format!("the directory saw Origin {S}, rq {HOME}, and the kernel verifier accepted the assertion ({d:?})"),
    );
    let ch = h.challenged();
    check(
        results,
        ch.len() == 1 && ch[0] == ACCOUNT && consent.contains(ACCOUNT),
        format!("the account comes from the sign-in host's own storage: shown, and the challenge is asked for it ({ch:?})"),
    );
    let until = Instant::now() + Duration::from_millis(3000);
    loop {
        h.discover_popups()?;
        if !h.alive(&h.popups[pop])? {
            break;
        }
        if Instant::now() >= until {
            break;
        }
        sleep(40);
    }
    check(results, !h.alive(&h.popups[pop])?, "the window closed itself");

    // P1: no account kept
    h.reset(None, vec![])?;
    h.state.lock().unwrap_or_else(|e| e.into_inner()).challenged.clear();
    h.set_account(None)?;
    let pop = h.open_from(HOME, None, None)?;
    let k = keys()?;
    h.send(pop, enrol_msg(&k, "Chrome on MacBook"))?;
    let s0 = h.state(pop)?;
    check(
        results,
        s0[0] == "no-account" && !h.visible(pop, "#approve")? && h.challenged().is_empty() && h.dir_log().is_empty(),
        format!("nothing is shown to approve and nothing is asked of the directory ({s0:?})"),
    );
    h.set_account(Some(ACCOUNT))?;

    // D1: 503 incident
    let paused = |h: &mut Harness, mutant: Option<&str>, path: &str| -> io::Result<(Vec<String>, String, usize)> {
        h.reset(mutant, vec![])?;
        h.state.lock().unwrap_or_else(|e| e.into_inner()).dir_incident = Some(path.to_string());
        let pop = h.open_from(HOME, None, None)?;
        let k = keys()?;
        h.send(pop, enrol_msg(&k, "Chrome on MacBook"))?;
        h.approve(pop)?;
        let s = h.state(pop)?;
        let text = if s[0] == "closed" {
            String::new()
        } else {
            h.inner_text(pop, &format!("[data-for={}]", s[0])).unwrap_or_default()
        };
        let got = h.msgs()?
            .into_iter()
            .filter(|m| m["data"]["t"] == "failed")
            .count();
        h.state.lock().unwrap_or_else(|e| e.into_inner()).dir_incident = None;
        Ok((s, text, got))
    };
    for path in ["/v1/web/challenge", "/v1/web/enrol"] {
        let (s, text, got) = paused(h, None, path)?;
        check(
            results,
            s[0] == "paused"
                && s[1] == "incident"
                && text.contains("Sign-in in browsers is paused while we deal with a security incident. Try again later.")
                && got >= 1,
            format!("{path} → 503 incident: the page says sign-in is paused for a security incident, and bento/home is told it failed ({s:?}, {:?})", &text[..text.len().min(60)]),
        );
    }
    let (s, text, _) = paused(h, Some("incident-generic"), "/v1/web/enrol")?;
    check(
        results,
        !(s[0] == "paused" && text.contains("security incident")),
        format!("MUTANT incident-generic: the incident refusal shows the generic failure, and the row goes red ({s:?})"),
    );

    // P2: foreign opener
    type ForeignResult = (usize, bool, Vec<String>, Vec<[String; 2]>);
    let foreign = |h: &mut Harness, mutant: Option<&str>| -> io::Result<ForeignResult> {
        h.reset(mutant, vec![])?;
        let k = keys()?;
        let pop = h.open_from(ATTACKER, None, None)?;
        let to_opener = h.msgs()?.len();
        h.send(pop, enrol_msg(&k, "Chrome on MacBook"))?;
        let shown = h.state(pop)?[0] == "consent";
        if shown {
            h.approve(pop)?;
        }
        let dir = h.dir_log()
            .iter()
            .map(|d| [d.rq.clone(), d.verify.clone()])
            .collect();
        Ok((to_opener, shown, h.state(pop)?, dir))
    };
    let (to_opener, shown, s, dir) = foreign(h, None)?;
    check(results, to_opener == 0, "no message reaches a foreign opener");
    check(
        results,
        !shown && s[1] == "wrong-origin" && dir.is_empty(),
        format!("its request is refused, nothing is shown, the directory is untouched ({s:?})"),
    );
    let (_, shown, _, dir) = foreign(h, Some("foreign-opener"))?;
    check(
        results,
        shown && dir.iter().any(|d| d[0] == ATTACKER && d[1] == "ok"),
        format!("MUTANT foreign-opener: consent shown and the directory enrols the attacker's key ({dir:?})"),
    );

    // P3: opener navigates away
    let away = |h: &mut Harness, mutant: Option<&str>| -> io::Result<(bool, usize, usize)> {
        h.reset(mutant, vec![])?;
        let k = keys()?;
        let pop = h.open_from(HOME, None, None)?;
        h.send(pop, enrol_msg(&k, "Chrome on MacBook"))?;
        h.main
            .evaluate(&format!("location.href = {}", serde_json::to_string(&format!("{ATTACKER}/")).map_err(invalid)?))?;
        h.main.wait(&format!("location.href === {}", serde_json::to_string(&format!("{ATTACKER}/")).map_err(invalid)?))?;
        let alive = h.popups[pop]
            .page
            .evaluate("!!window.opener && !window.opener.closed")
            .unwrap_or(Value::Null)
            == true;
        h.approve(pop)?;
        let got = h.msgs()?
            .into_iter()
            .filter(|m| m["data"]["t"] == "enrolled")
            .count();
        Ok((alive, got, h.dir_log().len()))
    };
    let (alive, got, n) = away(h, None)?;
    check(results, alive && n == 1, "the opener is still there and the enrolment completed (the reply is the only thing being tested)");
    check(results, got == 0, "the reply is not delivered to the new origin");
    let (_, got, _) = away(h, Some("reply-star"))?;
    check(results, got > 0, format!("MUTANT reply-star: attacker.example receives wdev. and watt. ({got})"));

    // P4: noopener
    let noopen = |h: &mut Harness, mutant: Option<&str>| -> io::Result<Vec<String>> {
        h.reset(mutant, vec![])?;
        let nonce = b64u(&rand_bytes(12));
        h.main.command("Page.navigate", json!({"url":format!("{HOME}/?r={nonce}")}))?;
        h.main.wait("!!window.HM")?;
        h.eval_gesture("HM.open(undefined, 'noopener')")?;
        let pop = h.last_popup()?;
        h.settled(pop, &["loading"], 4000)
    };
    let s = noopen(h, None)?;
    check(results, s[0] == "refused" && s[1] == "no-opener", format!("the sign-in host refuses and waits for nothing ({s:?})"));
    let s = noopen(h, Some("noopener"))?;
    check(results, !(s[0] == "refused" && s[1] == "no-opener"), format!("MUTANT noopener: the page carries on without an opener ({s:?})"));

    // P5: requests not of the one shape
    let k = keys()?;
    let tries: Vec<Value> = vec![
        json!({"t":"roster-add", "W":k["Wpub"], "kx":k["kxPub"], "label":"backup key", "cred":"ATTACKER-PASSKEY"}),
        json!({"t":"roster-remove", "member":"P1"}),
        json!({"t":"delete-account"}),
        json!({"t":"sign-out-everywhere"}),
        json!({"t":"enrol", "W":k["Wpub"], "kx":k["kxPub"], "label":"x", "account":"bob@example.com"}),
        json!({"t":"enrol", "W":k["Wpub"], "kx":k["kxPub"], "label":"x", "rq":HOME}),
        json!({"t":"enrol", "W":k["kxPub"].as_str().unwrap_or("").chars().take(80).collect::<String>(), "kx":k["kxPub"], "label":"x"}),
        json!("enrol"),
        json!(["enrol"]),
        Value::Null,
    ];
    for mutant in [None, Some("any-request")] {
        let mut out = Vec::new();
        for m in &tries {
            h.reset(mutant, vec![])?;
            let pop = h.open_from(HOME, None, None)?;
            h.send(pop, m.clone())?;
            let st = h.state(pop)?;
            if st[0] == "consent" {
                h.approve(pop)?;
            }
            out.push((m.to_string().chars().take(48).collect::<String>(), st, h.dir_log().iter().map(|d| d.kind.clone()).collect::<Vec<_>>()));
        }
        if mutant.is_none() {
            for (m, st, dir) in &out {
                check(results, st[0] == "refused" && dir.is_empty(), format!("{m}: refused ({:?}), nothing reaches the directory", st[1]));
            }
        } else {
            check(
                results,
                out.iter().any(|(_, _, dir)| dir.iter().any(|kind| kind == "ros")),
                format!("MUTANT any-request: an opener-requested roster change is signed and reaches the directory ({:?})", out.iter().filter(|(_, _, dir)| !dir.is_empty()).map(|(m, _, dir)| (m, dir)).collect::<Vec<_>>()),
            );
        }
    }
    // one request per window
    h.reset(None, vec![])?;
    let k = keys()?;
    let k2 = keys()?;
    let pop = h.open_from(HOME, None, None)?;
    h.send(pop, enrol_msg(&k, "one"))?;
    let expr = format!("HM.send({})", enrol_msg(&k2, "two"));
    h.main.evaluate(&expr)?;
    h.settled(pop, &["loading", "waiting", "consent"], 4000)?;
    let s = h.state(pop)?;
    check(results, s[0] == "refused" && s[1] == "one-request-per-window", format!("a second request voids the window ({s:?})"));
    check(results, !h.visible(pop, "#approve")? && h.dir_log().is_empty(), "and neither request can be approved");

    // P5: Signal API on the opener's say-so
    let signal = |h: &mut Harness, mutant: Option<&str>| -> io::Result<(usize, usize, Vec<String>, Vec<String>)> {
        h.reset(mutant, vec![])?;
        let pop = h.open_from(HOME, None, None)?;
        let before = h.creds(pop)?;
        h.main.evaluate(&format!("HM.send({})", json!({"t":"signal", "userId":b64u(USER)})))?;
        h.settled(pop, &["loading", "waiting"], 4000)?;
        sleep(200);
        Ok((before, h.creds(pop)?, h.signals(pop)?, h.state(pop)?))
    };
    let (before, after, calls, s) = signal(h, None)?;
    check(results, calls.is_empty() && before == 1 && after == 1 && s[0] == "refused", format!("refused: no Signal call, the passkey is still there (calls {}, passkeys {before} -> {after})", calls.len()));
    let (before, after, calls, _) = signal(h, Some("signal"))?;
    check(results, !calls.is_empty() || after < before, format!("MUTANT signal: the page calls the Signal API (calls {calls:?}, passkeys {before} -> {after})"));

    // P6: nothing from the URL
    let via_url = |h: &mut Harness, mutant: Option<&str>| -> io::Result<Vec<String>> {
        h.reset(mutant, vec![])?;
        let k = keys()?;
        let q = format!("t=enrol&W={}&kx={}&label=evil", k["Wpub"].as_str().unwrap_or(""), k["kxPub"].as_str().unwrap_or(""));
        let mut out = Vec::new();
        for u in [format!("{S}/?{q}"), format!("{S}/#{q}")] {
            let pop = h.open_from(HOME, Some(&u), None)?;
            out.push(h.state(pop)?[0].clone());
            let _ = h.popups[pop].page.command("Page.close", json!({}));
            h.popups[pop].live = false;
        }
        let pop = h.open_from(HOME, None, None)?;
        h.main.evaluate(&format!("HM.w.location = {}", serde_json::to_string(&format!("{S}/?{q}&roster=remove-all")).map_err(invalid)?))?;
        let until = Instant::now() + Duration::from_secs(3);
        loop {
            let url = h.popups[pop].page.evaluate("location.href")?.as_str().unwrap_or("").to_string();
            if url.contains("roster=") || Instant::now() >= until {
                break;
            }
            sleep(40);
        }
        h.settled(pop, &["loading"], 4000)?;
        out.push(h.state(pop)?[0].clone());
        Ok(out)
    };
    let u = via_url(h, None)?;
    check(results, u.iter().all(|x| x == "waiting"), format!("query, fragment, and the opener re-pointing the popup: no consent, no action ({u:?})"));
    let u = via_url(h, Some("url-params"))?;
    check(results, u.iter().any(|x| x == "consent"), format!("MUTANT url-params: a consent screen built from the URL ({u:?})"));

    // P7: COOP
    let coop = |h: &mut Harness, mutant: Option<&str>, hh: Vec<(String, String)>| -> io::Result<(Vec<String>, usize)> {
        h.reset(mutant, hh)?;
        let nonce = b64u(&rand_bytes(12));
        h.main.command("Page.navigate", json!({"url":format!("{HOME}/?coop={nonce}")}))?;
        h.main.wait("!!window.HM")?;
        h.eval_gesture("HM.open()")?;
        let pop = h.last_popup()?;
        h.settled(pop, &["loading"], 4000)?;
        let ready = h.msgs()?
            .into_iter()
            .filter(|m| m["data"]["t"] == "ready")
            .count();
        Ok((h.state(pop)?, ready))
    };
    let (s, ready) = coop(h, None, vec![("cross-origin-opener-policy".into(), "same-origin-allow-popups".into())])?;
    check(results, s[0] == "waiting" && ready == 1, format!("bento/home sending same-origin-allow-popups keeps the protocol working ({s:?}, ready {ready})"));
    let (s, ready) = coop(h, None, vec![("cross-origin-opener-policy".into(), "same-origin".into())])?;
    check(results, ready == 0, format!("bento/home sending same-origin severs it ({s:?}, ready {ready}): why home may send at most same-origin-allow-popups"));
    let (s, ready) = coop(h, Some("coop"), vec![])?;
    check(results, ready == 0 && s[1] == "no-opener", format!("MUTANT coop: the sign-in host sending same-origin severs it ({s:?}, ready {ready})"));

    // G9'.3: framing
    let framed = |h: &mut Harness, mutant: Option<&str>, from: &str| -> io::Result<(String, String)> {
        h.reset(mutant, vec![])?;
        h.main.command("Page.navigate", json!({"url":format!("{from}/frame")}))?;
        sleep(600);
        let tree = h.main.command("Page.getFrameTree", json!({}))?;
        let child = tree["frameTree"]["childFrames"][0]["frame"].clone();
        let Some(frame_id) = child["id"].as_str().map(str::to_string) else {
            return Ok(("no frame".into(), "not rendered".into()));
        };
        let url = child["url"].as_str().unwrap_or("").to_string();
        let world = h.main.command(
            "Page.createIsolatedWorld",
            json!({"frameId":frame_id,"worldName":"native-framed-check"}),
        )?;
        let Some(context_id) = world["executionContextId"].as_i64() else {
            return Ok((url, "not rendered".into()));
        };
        let st = h
            .main
            .command(
                "Runtime.evaluate",
                json!({"expression":"document.body?.dataset?.state || 'no-state'","contextId":context_id,"returnByValue":true}),
            )
            .map(|v| {
                v["result"]["value"]
                    .as_str()
                    .unwrap_or("not rendered")
                    .to_string()
            })
            .unwrap_or_else(|_| "not rendered".into());
        Ok((url, st))
    };
    for from in [HOME, ATTACKER] {
        let (url, st) = framed(h, None, from)?;
        check(results, st == "not rendered" || st == "no-state", format!("{from} frames the sign-in host: not rendered ({url}, {st})"));
    }
    let (url, st) = framed(h, Some("framed"), HOME)?;
    check(results, ["refused", "waiting", "consent", "loading"].contains(&st.as_str()), format!("MUTANT framed: the sign-in host renders inside bento/home ({url}, {st})"));

    // H1: hostile bento/home substitutes a key it also holds
    h.reset(None, vec![])?;
    let honest = keys()?;
    let pop = h.open_from(HOME, None, None)?;
    h.send(pop, enrol_msg(&honest, "Chrome on MacBook"))?;
    let honest_text = h.inner_text(pop, "[data-for=consent]")?;
    h.reset(None, vec![])?;
    let hostile = keys()?;
    let pop = h.open_from(HOME, None, None)?;
    h.send(pop, enrol_msg(&hostile, "Chrome on MacBook"))?;
    let hostile_text = h.inner_text(pop, "[data-for=consent]")?;
    h.approve(pop)?;
    let d = h.dir_log();
    check(results, d.len() == 1 && d[0].w.as_deref() == hostile["Wpub"].as_str() && d[0].rq == HOME, "the substituted key is enrolled after one approval (recorded: the bound in security's R1′, not a defect of this page)");
    let fp_re = Regex::new(r"Key fingerprint\s*\n?\s*[0-9a-f]{4} [0-9a-f]{4}").map_err(invalid)?;
    let fp = |t: &str| -> String {
        fp_re.replace_all(t, "Key fingerprint <fp>").into_owned()
    };
    check(results, fp(&honest_text) == fp(&hostile_text), "the honest and hostile screens differ only in the fingerprint (so the screen certifies the origin and nothing about the key)");
    let args = json!({"jwk":hostile["Wjwk"], "Wpub":hostile["Wpub"]});
    let signed_ok = h.main.evaluate(&format!(
        "(async(a)=>{{
const stmt=new TextEncoder().encode('inv.room42.attacker.'+Date.now())
const signer=await crypto.subtle.importKey('jwk',a.jwk,{{name:'ECDSA',namedCurve:'P-256'}},false,['sign'])
const raw=Uint8Array.from(atob(a.Wpub.replace(/-/g,'+').replace(/_/g,'/')+'='),c=>c.charCodeAt(0))
const verifier=await crypto.subtle.importKey('raw',raw,{{name:'ECDSA',namedCurve:'P-256'}},false,['verify'])
return await crypto.subtle.verify({{name:'ECDSA',hash:'SHA-256'}},verifier,await crypto.subtle.sign({{name:'ECDSA',hash:'SHA-256'}},signer,stmt),stmt)
}})({})",
        args
    ))? == true;
    check(results, signed_ok, "the off-page copy signs under the enrolled key (why the label is \"(passkey sign-in)\" and the 7-day bound holds)");

    // G9′: rp id.bento.page from each origin
    h.reset(None, vec![])?;
    h.state.lock().unwrap_or_else(|e| e.into_inner()).probe_origins.insert(S.into());
    for origin in [S, HOME, BENTO, ATTACKER] {
        let mut page = h.browser.page()?;
        let id = page.target_id()?;
        h.known.insert(id.clone());
        let auth = Harness::attach_authenticator(&mut page)?;
        page.command("Page.navigate", json!({"url":format!("{origin}/probe")}))?;
        page.wait("!!window.probe")?;
        let creds = |p: &mut Page| -> usize {
            p.command("WebAuthn.getCredentials", json!({"authenticatorId":auth}))
                .map(|r| r["credentials"].as_array().map(Vec::len).unwrap_or(0))
                .unwrap_or(0)
        };
        let before = creds(&mut page);
        let out = page.evaluate("window.probe()")?;
        let after = creds(&mut page);
        if origin == S {
            check(results, out["get"] == "OK", format!("{origin}: get works (the positive control for the refusals below) {out}"));
        } else {
            let sigs = ["signalAllAcceptedCredentials", "signalUnknownCredential", "signalCurrentUserDetails"];
            check(results, out["create"] == "SecurityError" && out["get"] == "SecurityError", format!("{origin}: create and get refused ({}, {})", out["create"], out["get"]));
            check(
                results,
                sigs.iter().all(|m| out[*m] == "SecurityError" || out[*m] == "absent") && after == before,
                format!("{origin}: every Signal API call refused, passkeys {before} -> {after} ({})", sigs.iter().map(|m| out[*m].as_str().unwrap_or("")).collect::<Vec<_>>().join(", ")),
            );
        }
        page.command("Page.close", json!({}))?;
        h.known.remove(&id);
        h.closed_pages.push(page);
    }
    h.state.lock().unwrap_or_else(|e| e.into_inner()).probe_origins.clear();

    // isolation
    let mut sockets = 0usize;
    let mut stray = Vec::new();
    for page in std::iter::once(&mut h.main)
        .chain(h.popups.iter_mut().filter(|p| p.live).map(|p| &mut p.page))
        .chain(h.closed_pages.iter_mut())
    {
        sockets += page
            .take_events()
            .into_iter()
            .filter(|e| e["method"] == "Network.webSocketCreated")
            .count();
        let blocked = page.evaluate("(window.__nativeBlockedWebSockets||[]).length").unwrap_or(Value::from(0));
        sockets += blocked.as_u64().unwrap_or(0) as usize;
    }
    stray.extend(
        h.routes
            .take_refused()
            .into_iter()
            .filter(|u| !u.ends_with("/favicon.ico")),
    );
    check(results, sockets == 0, format!("no WebSocket was opened ({sockets})"));
    check(results, stray.is_empty(), format!("nothing was fetched outside the routed origins ({:?})", &stray[..stray.len().min(3)]));
    Ok(())
}

pub fn handles(command: &str) -> bool {
    command == "test-signin-host-browser"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let json_out = args.iter().any(|a| a == "--json");
    let site_root = approve_source(root)?;
    println!("bento/id sign-in host: popup protocol, consent, mutants, rp and off-box isolation");
    let tmp = std::env::temp_dir().join(format!(
        "bentoo-native-signin-{}-{}",
        std::process::id(),
        unix_millis()
    ));
    fs::create_dir_all(&tmp)?;
    let mut results = Vec::new();
    let outcome = scenario(&site_root, &tmp, &mut results);
    let _ = fs::remove_dir_all(&tmp);
    outcome?;
    let failures = results.iter().filter(|(ok, _)| !ok).count();
    if json_out {
        println!("{}", json!({"checks":results.len(),"failures":failures,"results":results}));
    } else {
        println!("\n{}/{} checks passed", results.len() - failures, results.len());
    }
    if failures > 0 {
        return Err(invalid(format!(
            "sign-in host: {failures} of {} checks failed",
            results.len()
        )));
    }
    Ok(())
}

fn scenario(site_root: &Path, tmp: &Path, results: &mut Vec<(bool, String)>) -> io::Result<()> {
    let proxy = Offbox::start().map_err(|e| invalid(format!("offbox start: {e}")))?;
    let netlog = tmp.join("netlog.json");
    let initial = site(site_root, tmp, None)
        .map_err(|e| invalid(format!("site load {}: {e}", site_root.display())))?;
    let browser = Browser::launch_with_netlog(&proxy.addr, &netlog)
        .map_err(|e| invalid(format!("off-box browser launch failed at {}: {e}", netlog.display())))?;
    proxy.clear();
    let state = Arc::new(Mutex::new(EnvState::new(initial)));
    let routes = RouteContext::start(&browser, state.clone())?;
    let mut main = browser
        .page()
        .map_err(|e| invalid(format!("main page: {e}")))?;
    main.command("Page.enable", json!({}))?;
    main.command("Runtime.enable", json!({}))?;
    main.command("Network.enable", json!({}))?;
    let main_id = main.target_id()?;
    let mut h = Harness {
        browser,
        main,
        main_id: main_id.clone(),
        popups: vec![],
        known: BTreeSet::from([main_id]),
        closed_pages: vec![],
        state,
        routes,
        site_root: site_root.to_path_buf(),
        tmp: tmp.to_path_buf(),
    };
    h.set_account(Some(ACCOUNT))?;
    let outcome = run_rows(&mut h, results);
    // off-box: an unrouted navigation reaches only the rejecting loopback proxy.
    let mut guard_page = h.browser.page()?;
    let guard_id = guard_page.target_id()?;
    let session = loop {
        if let Some(session) = h.routes.session_of(&guard_id) {
            break session;
        }
        sleep(30);
    };
    h.routes.allow_offbox(&session);
    let mut reached = Vec::new();
    let mut failed = Vec::new();
    let before = proxy.denied()?.len();
    for origin in [S, DIR] {
        let host = reqwest::Url::parse(origin)
            .map_err(invalid)?
            .host_str()
            .unwrap_or("")
            .to_string();
        let nav = guard_page
            .command("Page.navigate", json!({"url":format!("{origin}/")}));
        let ok = match &nav {
            Err(_) => true,
            Ok(result) => result["errorText"].as_str().is_some_and(|s| !s.is_empty()),
        };
        failed.push(ok);
        reached.push(proxy.denied()?[before..].iter().any(|h| h == &format!("{host}:443") || h == &host));
    }
    let denied = proxy.denied()?;
    drop(h);
    check(
        results,
        failed.iter().all(|f| *f) && reached.iter().all(|r| *r),
        format!(
            "off-box: an unrouted request reaches only the loopback proxy, which refuses it ({})",
            [S, DIR]
                .iter()
                .zip(reached.iter())
                .zip(failed.iter())
                .map(|((o, r), f)| format!("{} {} {}", o.trim_start_matches("https://"), if *r { "proxy" } else { "NOT proxy" }, if *f { "refused" } else { "LOADED" }))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    );
    let lookups = netlog_lookups(&netlog);
    check(
        results,
        lookups.is_empty(),
        format!(
            "off-box: the net log shows no name looked up ({}); {} connection(s) outside routing reached the proxy and were refused ({})",
            if lookups.is_empty() { "[]".into() } else { format!("{lookups:?}") },
            denied.len(),
            denied.iter().map(|s| s.trim_end_matches(":443")).collect::<BTreeSet<_>>().into_iter().collect::<Vec<_>>().join(", ")
        ),
    );
    outcome
}
