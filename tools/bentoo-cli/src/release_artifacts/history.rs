// SPDX-License-Identifier: MIT
use super::*;
use std::{cmp::Ordering, collections::BTreeSet};
fn version(value: &str) -> Option<[f64; 3]> {
    let parts: Vec<_> = value.split('.').collect();
    if parts.len() != 3
        || parts
            .iter()
            .any(|p| p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit()))
    {
        return None;
    }
    Some([
        parts[0].parse().ok()?,
        parts[1].parse().ok()?,
        parts[2].parse().ok()?,
    ])
}
fn compare(a: &str, b: &str) -> Ordering {
    // Frozen gate1.ts uses JavaScript Number, including rounding above 2^53.
    for (a, b) in version(a).unwrap().into_iter().zip(version(b).unwrap()) {
        let d = a - b;
        if d < 0.0 {
            return Ordering::Less;
        }
        if d > 0.0 {
            return Ordering::Greater;
        }
    }
    Ordering::Equal
}
fn entry_ok(entry: &Value) -> bool {
    entry["version"]
        .as_str()
        .is_some_and(|v| version(v).is_some())
        && entry["sha256"].as_str().is_some_and(|s| {
            s.len() == 64
                && s.bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        })
        && entry["at"].is_string()
        && entry["pins"]["v"].as_f64() == Some(1.0)
        && entry["pins"]["blocks"].is_object()
}
pub fn validate_history(history: &Value) -> io::Result<()> {
    if history["v"].as_f64() != Some(1.0) || history["app"].as_str().is_none_or(|s| s.is_empty()) {
        return Err(invalid("release history has no app or is not v1"));
    }
    let releases = history["releases"]
        .as_array()
        .ok_or_else(|| invalid("release history has no releases"))?;
    if releases.len() > 100_000 {
        return Err(invalid("release history entry budget exceeded"));
    }
    let mut seen = BTreeSet::new();
    let mut previous: Option<&str> = None;
    for entry in releases {
        if !entry_ok(entry) {
            return Err(invalid("release history has a malformed entry"));
        }
        let name = entry["version"].as_str().unwrap();
        if !seen.insert(name) {
            return Err(invalid(format!(
                "release history version {name} appears twice"
            )));
        }
        if previous.is_some_and(|p| compare(p, name) != Ordering::Greater) {
            return Err(invalid("release history entries are not newest-first"));
        }
        previous = Some(name);
    }
    Ok(())
}
pub fn next_history(app: &str, held: Option<&Value>, entry: &Value) -> io::Result<Value> {
    nonempty(app, "app")?;
    if !entry_ok(entry) {
        return Err(invalid("release history new entry is malformed"));
    }
    let mut releases = vec![];
    if let Some(held) = held {
        validate_history(held)?;
        if held["app"] != app {
            return Err(invalid("release history is held for another app"));
        }
        releases = held["releases"].as_array().unwrap().clone();
    }
    if let Some(existing) = releases.iter().find(|e| e["version"] == entry["version"]) {
        if payload_json(existing)? != payload_json(entry)? {
            return Err(invalid(
                "release history version already has different bytes: an entry never changes",
            ));
        }
    } else {
        if releases.first().is_some_and(|p| {
            compare(
                entry["version"].as_str().unwrap(),
                p["version"].as_str().unwrap(),
            ) != Ordering::Greater
        }) {
            return Err(invalid(
                "release history only grows forward: version is not newer",
            ));
        }
        releases.insert(0, entry.clone());
    }
    let history = json!({"app":app,"v":1,"releases":releases});
    validate_history(&history)?;
    Ok(history)
}
pub struct SignHistoryOptions<'a> {
    pub app: &'a str,
    pub version: &'a str,
    pub shell: &'a Path,
    pub pins: &'a Path,
    pub key: &'a Path,
    pub held: Option<&'a Path>,
    pub seed: Option<&'a Path>,
    pub trusted_public_key: &'a Value,
    pub at: &'a str,
}
pub fn sign_history(options: &SignHistoryOptions<'_>) -> io::Result<String> {
    nonempty(options.at, "at")?;
    let held = match options.held {
        Some(path) if path.try_exists()? => Some(verify_envelope(
            std::str::from_utf8(&read(path, JSON_LIMIT)?)
                .map_err(|_| invalid("history envelope is not UTF8"))?,
            options.trusted_public_key,
        )?),
        _ => {
            if let Some(seed) = options.seed {
                let entries = read_json(seed)?;
                let mut entries = entries
                    .as_array()
                    .ok_or_else(|| invalid("release history seed is not an array"))?
                    .clone();
                if entries.iter().any(|e| !entry_ok(e)) {
                    return Err(invalid("release history seed has a malformed entry"));
                }
                entries.sort_by(|a, b| {
                    compare(
                        b["version"].as_str().unwrap(),
                        a["version"].as_str().unwrap(),
                    )
                });
                Some(json!({"app":options.app,"v":1,"releases":entries}))
            } else {
                None
            }
        }
    };
    let entry = json!({"version":options.version,"sha256":sha(&read(options.shell,SHELL_LIMIT)?),"at":options.at,"pins":read_json(options.pins)?});
    let history = next_history(options.app, held.as_ref(), &entry)?;
    let signed = sign_payload(&payload_json(&history)?, options.key)?;
    // An explicit trust root also guards the new artifact, so a wrong local
    // test key cannot produce the successor of a trusted held history.
    verify_envelope(&signed, options.trusted_public_key)?;
    Ok(signed)
}
