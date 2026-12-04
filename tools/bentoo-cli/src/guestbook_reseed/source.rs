// SPDX-License-Identifier: MIT
use super::*;
use std::{fs, path::PathBuf};

const PINS: &[(&str, &str)] = &[
    (
        "scripts/reseed-guestbook.mjs",
        "58b5b1144a92394eae3b7d430de5677256211b03ff920d91e3b7ce0e2f9f839b",
    ),
    (
        "scripts/guestbook-deck.mjs",
        "76b43757a5065bccce2be3d6cff05cd1b41adc1f4b72ddc995b73097be852ae3",
    ),
    (
        "scripts/lib/apphash.mjs",
        "fb856dfb2b996a409b0ab87ca70f09dd753162b37f93754dddf65afd80b41e4e",
    ),
    (
        "scripts/lib/payload.mjs",
        "7976763ffbcee58272d1711d65b062dabbe8d6f1e85abbf1e59b6c972c1cb897",
    ),
    (
        "server/guestbook-daemon/src/worker.js",
        "ac6863e4fb2adcec26022c3165c3663783d7e28ba762893918f83fde1fef9aa5",
    ),
];
#[derive(Clone, Serialize)]
pub(super) struct Receipt {
    path: &'static str,
    sha256: String,
    normalized_approval_sha256: &'static str,
}
pub(super) struct Authorities {
    root: PathBuf,
    bytes: Vec<Vec<u8>>,
}
impl Authorities {
    pub fn capture(root: &Path) -> io::Result<Self> {
        let mut bytes = Vec::new();
        for (path, expected) in PINS {
            let value = crate::home_web_serve::read_verified_file(&root.join(path), 1 << 20)?
                .ok_or_else(|| invalid("guestbook reseed authority missing"))?;
            let text = std::str::from_utf8(&value)
                .map_err(|_| invalid("guestbook reseed authority is not UTF8"))?;
            if hash(text.replace("\r\n", "\n")) != *expected {
                return Err(invalid("guestbook reseed authority changed"));
            }
            bytes.push(value);
        }
        Ok(Self {
            root: root.to_owned(),
            bytes,
        })
    }
    pub fn verify(&self) -> io::Result<()> {
        for ((path, _), expected) in PINS.iter().zip(&self.bytes) {
            if crate::home_web_serve::read_verified_file(&self.root.join(path), 1 << 20)?.as_ref()
                != Some(expected)
            {
                return Err(invalid(
                    "guestbook reseed authority changed during operation",
                ));
            }
        }
        Ok(())
    }
    pub fn receipts(&self) -> Vec<Receipt> {
        PINS.iter()
            .zip(&self.bytes)
            .map(|((path, pin), bytes)| Receipt {
                path,
                sha256: hash(bytes),
                normalized_approval_sha256: pin,
            })
            .collect()
    }
}
pub(super) fn js_space(c: char) -> bool {
    matches!(c, '\u{0009}'..='\u{000d}' | '\u{0020}' | '\u{00a0}' | '\u{1680}' | '\u{2000}'..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}')
}
struct Input {
    path: PathBuf,
    held: crate::native_file_ops::HeldFile,
    identity: crate::native_file_ops::FileIdentity,
    bytes: Vec<u8>,
}
fn probe(path: &Path) -> io::Result<Option<Input>> {
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
        Ok(_) => {
            let (held, identity) = crate::native_file_ops::file_identity(path)?;
            Ok(Some(Input {
                path: path.to_owned(),
                held,
                identity,
                bytes: vec![],
            }))
        }
    }
}
impl Input {
    fn read(&mut self, limit: usize) -> io::Result<()> {
        self.held.check()?;
        self.bytes = crate::home_web_serve::read_verified_file(&self.path, limit as u64)?
            .ok_or_else(|| invalid("guestbook explicit input disappeared"))?;
        self.held.check()
    }
    fn verify(&self, limit: usize) -> io::Result<()> {
        self.held.check()?;
        if crate::home_web_serve::read_verified_file(&self.path, limit as u64)?.as_ref()
            != Some(&self.bytes)
        {
            return Err(invalid("guestbook explicit input bytes changed"));
        }
        self.held.check()
    }
}
/// Sensitive explicit inputs; deliberately neither Debug nor Serialize.
pub(super) struct Inputs {
    shell: Input,
    key: Input,
    text: String,
    token: String,
}
impl Inputs {
    pub fn capture(shell_path: &Path, key_path: &Path) -> io::Result<Option<Self>> {
        let shell = probe(shell_path)?;
        let key = probe(key_path)?;
        let (Some(mut shell), Some(mut key)) = (shell, key) else {
            return Ok(None);
        };
        if shell.identity == key.identity {
            return Err(invalid("shell aliases the explicit admin key"));
        }
        key.read(8192)?;
        shell.read(SHELL_LIMIT)?;
        let token = String::from_utf8_lossy(&key.bytes)
            .trim_matches(js_space)
            .to_owned();
        if token.len() > 4096 || !token.bytes().all(|b| (0x20..=0x7e).contains(&b)) {
            return Err(invalid(
                "admin key must be bounded ASCII without header controls",
            ));
        }
        let text = String::from_utf8_lossy(&shell.bytes).into_owned();
        let value = Self {
            shell,
            key,
            text,
            token,
        };
        value.verify()?;
        Ok(Some(value))
    }
    pub fn shell(&self) -> &str {
        &self.text
    }
    pub fn key_empty(&self) -> bool {
        self.token.is_empty()
    }
    pub fn header(&self) -> io::Result<reqwest::header::HeaderValue> {
        let mut value = reqwest::header::HeaderValue::from_str(&format!("Bearer {}", self.token))
            .map_err(|_| invalid("invalid explicit admin authorization header"))?;
        value.set_sensitive(true);
        Ok(value)
    }
    pub fn verify(&self) -> io::Result<()> {
        self.key.verify(8192)?;
        self.shell.verify(SHELL_LIMIT)
    }
}
