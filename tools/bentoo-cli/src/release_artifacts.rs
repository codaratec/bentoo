// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Local release artifacts, compatible with the frozen browser update channel.
//! No implicit key location, subprocess, network, output write or publication.
//! Callers supply a key path and clock explicitly; signing never changes files.
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::{self, Read},
    path::Path,
};
#[path = "release_artifacts/history.rs"]
mod history;
#[path = "release_artifacts/packs.rs"]
mod packs;
#[path = "release_artifacts/signing.rs"]
mod signing;
pub use history::{next_history, sign_history, validate_history, SignHistoryOptions};
pub use packs::{gate_pack_index, list_packs, sign_packs, SignPacksOptions};
pub use signing::{release_public_key, sign_payload, sign_payload_key_json, verify_envelope};

const JSON_LIMIT: u64 = 16 * 1024 * 1024;
const SHELL_LIMIT: u64 = 128 * 1024 * 1024;
fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}
fn read(path: &Path, limit: u64) -> io::Result<Vec<u8>> {
    let file = File::open(path)?;
    let info = file.metadata()?;
    if !info.is_file() || info.len() > limit {
        return Err(invalid("release input is not a bounded regular file"));
    }
    let mut bytes = Vec::new();
    file.take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(invalid("release input grew past its size budget"));
    }
    Ok(bytes)
}
fn parse(bytes: &[u8]) -> io::Result<Value> {
    if bytes.len() as u64 > JSON_LIMIT {
        return Err(invalid("release JSON exceeds its size budget"));
    }
    serde_json::from_slice(bytes).map_err(|_| invalid("release input is not supported JSON"))
}
fn read_json(path: &Path) -> io::Result<Value> {
    parse(&read(path, JSON_LIMIT)?)
}
fn sha(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn nonempty(value: &str, field: &str) -> io::Result<()> {
    if value.is_empty() || value.len() > 16_384 || value.contains('\0') {
        return Err(invalid(format!("release {field} is missing or invalid")));
    }
    Ok(())
}
fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(v) => *v,
        Value::Number(v) => v.as_f64().is_some_and(|v| v != 0.0),
        Value::String(v) => !v.is_empty(),
        _ => true,
    }
}
fn index(key: &str) -> Option<u32> {
    let n: u32 = key.parse().ok()?;
    (n < u32::MAX && n.to_string() == key).then_some(n)
}
fn quoted_size(value: &str) -> io::Result<usize> {
    let mut size = 2usize;
    for byte in value.bytes() {
        size = size.saturating_add(match byte {
            b'"' | b'\\' | b'\n' | b'\r' | b'\t' | 8 | 12 => 2,
            0..=31 => 6,
            _ => 1,
        });
        if size as u64 > JSON_LIMIT {
            return Err(invalid("release text exceeds its escaped byte budget"));
        }
    }
    Ok(size)
}
/// JSON.stringify's finite-number spelling and integer-property enumeration.
/// This is serialization of new payloads, never canonicalization before verify.
pub fn payload_json(value: &Value) -> io::Result<String> {
    fn quoted(value: &str, out: &mut String) -> io::Result<()> {
        if out.len().saturating_add(quoted_size(value)?) as u64 > JSON_LIMIT {
            return Err(invalid("release text exceeds its escaped byte budget"));
        }
        out.push_str(
            &serde_json::to_string(value).map_err(|_| invalid("cannot serialize release text"))?,
        );
        Ok(())
    }
    fn write(value: &Value, out: &mut String, depth: usize, nodes: &mut usize) -> io::Result<()> {
        *nodes += 1;
        if depth > 96 || *nodes > 1_000_000 || out.len() as u64 > JSON_LIMIT {
            return Err(invalid("release payload structure budget exceeded"));
        }
        match value {
            Value::Null => out.push_str("null"),
            Value::Bool(v) => out.push_str(if *v { "true" } else { "false" }),
            Value::Number(v) => {
                let number = v
                    .as_f64()
                    .ok_or_else(|| invalid("release number is not finite"))?;
                if number == 0.0 {
                    out.push('0');
                } else {
                    out.push_str(ryu_js::Buffer::new().format(number));
                }
            }
            Value::String(v) => quoted(v, out)?,
            Value::Array(values) => {
                if values.len() > 1_000_000 - *nodes {
                    return Err(invalid("release payload node budget exceeded"));
                }
                out.push('[');
                for (i, value) in values.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    write(value, out, depth + 1, nodes)?;
                }
                out.push(']');
            }
            Value::Object(values) => {
                if values.len() > 1_000_000 - *nodes {
                    return Err(invalid("release payload node budget exceeded"));
                }
                let mut indexed: Vec<_> = values
                    .iter()
                    .filter_map(|(key, value)| index(key).map(|n| (n, key, value)))
                    .collect();
                indexed.sort_by_key(|entry| entry.0);
                out.push('{');
                let mut first = true;
                for (key, value) in indexed
                    .iter()
                    .map(|(_, k, v)| (*k, *v))
                    .chain(values.iter().filter(|(k, _)| index(k).is_none()))
                {
                    if !first {
                        out.push(',');
                    }
                    first = false;
                    quoted(key, out)?;
                    out.push(':');
                    write(value, out, depth + 1, nodes)?;
                }
                out.push('}');
            }
        }
        if out.len() as u64 > JSON_LIMIT {
            return Err(invalid("release payload exceeds its byte budget"));
        }
        Ok(())
    }
    let mut out = String::new();
    write(value, &mut out, 0, &mut 0)?;
    Ok(out)
}

pub struct SignReleaseOptions<'a> {
    pub app: &'a str,
    pub version: &'a str,
    pub url: &'a str,
    pub shell: &'a Path,
    pub key: &'a Path,
    pub pins: Option<&'a Path>,
    pub notes: Option<&'a str>,
    pub notes_from: Option<&'a str>,
    pub at: &'a str,
}
pub fn sign_release(options: &SignReleaseOptions<'_>) -> io::Result<String> {
    for (field, value) in [
        ("app", options.app),
        ("version", options.version),
        ("url", options.url),
        ("at", options.at),
    ] {
        nonempty(value, field)?;
    }
    let mut payload = json!({"app":options.app,"version":options.version,"sha256":sha(&read(options.shell,SHELL_LIMIT)?),"url":options.url});
    if let Some(notes) = options.notes.filter(|s| !s.is_empty()) {
        payload["notes"] = json!(notes);
    }
    if let Some(notes) = options.notes_from.filter(|s| !s.is_empty()) {
        let notes = parse(notes.as_bytes())?;
        if truthy(&notes) {
            payload["notesFrom"] = notes;
        }
    }
    if let Some(path) = options.pins {
        let pins = read_json(path)?;
        if pins["v"].as_f64() != Some(1.0)
            || !truthy(&pins["blocks"]["loader"])
            || !pins["scriptSrc"].is_array()
        {
            return Err(invalid("release pins are not a v1 pins object"));
        }
        payload["pins"] = pins;
    }
    payload["at"] = json!(options.at);
    sign_payload(&payload_json(&payload)?, options.key)
}

#[cfg(test)]
#[path = "release_artifacts/tests.rs"]
mod tests;
