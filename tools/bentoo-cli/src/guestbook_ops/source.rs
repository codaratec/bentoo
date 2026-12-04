// SPDX-License-Identifier: MIT
use super::*;
use std::path::{Path, PathBuf};

const PINS: &[(&str, &str)] = &[
    (
        "scripts/guestbook-archive-pull.mjs",
        "ea6cf141d9dec923840302c7e7ee16b84f403973532cba848053a093c9c6f1f7",
    ),
    (
        "server/guestbook-daemon/src/worker.js",
        "ac6863e4fb2adcec26022c3165c3663783d7e28ba762893918f83fde1fef9aa5",
    ),
];
#[derive(Clone, Serialize)]
pub(super) struct Receipt {
    path: String,
    sha256: String,
    normalized_approval_sha256: String,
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
                .ok_or_else(|| invalid("guestbook operation authority missing"))?;
            let text = std::str::from_utf8(&value)
                .map_err(|_| invalid("guestbook operation authority is not UTF8"))?;
            if hash(text.replace("\r\n", "\n")) != *expected {
                return Err(invalid(format!(
                    "guestbook operation authority changed: {path}"
                )));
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
                return Err(invalid("guestbook operation authority changed during pull"));
            }
        }
        Ok(())
    }
    pub fn receipts(&self) -> Vec<Receipt> {
        PINS.iter()
            .zip(&self.bytes)
            .map(|((path, pin), bytes)| Receipt {
                path: path.to_string(),
                sha256: hash(bytes),
                normalized_approval_sha256: pin.to_string(),
            })
            .collect()
    }
}
pub(super) struct AdminKey {
    pub path: PathBuf,
    pub identity: crate::native_file_ops::FileIdentity,
    held: crate::native_file_ops::HeldFile,
    value: String,
}
fn js_space(c: char) -> bool {
    matches!(c, '\u{0009}'..='\u{000d}' | '\u{0020}' | '\u{00a0}' | '\u{1680}' | '\u{2000}'..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}')
}
impl AdminKey {
    pub fn read(path: &Path) -> io::Result<Self> {
        let (held, identity) = crate::native_file_ops::file_identity(path)?;
        let bytes = crate::home_web_serve::read_verified_file(path, 8192)?
            .ok_or_else(|| invalid("explicit admin-key file missing"))?;
        held.check()?;
        let value = std::str::from_utf8(&bytes)
            .map_err(|_| invalid("admin-key file must be UTF8"))?
            .trim_matches(js_space)
            .to_owned();
        if value.is_empty()
            || value.len() > 4096
            || !value.bytes().all(|b| (0x20..=0x7e).contains(&b))
        {
            return Err(invalid(
                "admin key must be nonempty bounded ASCII without header controls",
            ));
        }
        Ok(Self {
            path: path.to_owned(),
            identity,
            held,
            value,
        })
    }
    pub fn check(&self) -> io::Result<()> {
        self.held.check()
    }
    pub fn token(&self) -> &str {
        &self.value
    }
    pub fn header(&self) -> io::Result<reqwest::header::HeaderValue> {
        let mut header = reqwest::header::HeaderValue::from_str(&format!("Bearer {}", self.value))
            .map_err(|_| invalid("invalid admin authorization header"))?;
        header.set_sensitive(true);
        Ok(header)
    }
    pub fn redact(&self, text: &str) -> String {
        text.replace(&self.value, "[redacted-admin-key]")
    }
    pub fn redact_value(&self, mut value: Value) -> Value {
        fn walk(value: &mut Value, key: &AdminKey) {
            match value {
                Value::String(text) => *text = key.redact(text),
                Value::Array(values) => values.iter_mut().for_each(|v| walk(v, key)),
                Value::Object(object) => object.values_mut().for_each(|v| walk(v, key)),
                _ => {}
            }
        }
        walk(&mut value, self);
        value
    }
}
