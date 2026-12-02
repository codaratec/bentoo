// SPDX-License-Identifier: MIT
//! Offline artifact commands. No release, network, publication or implicit key.
use crate::release_artifacts as a;
use serde_json::Value;
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
fn error(s: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, s.into())
}
pub fn handles(s: &str) -> bool {
    matches!(
        s,
        "sign-payload"
            | "verify-signature"
            | "sign-release"
            | "sign-history"
            | "sign-packs"
            | "pack-list"
            | "pack-index-check"
            | "history-next"
            | "history-validate"
    )
}
fn read(p: &Path) -> io::Result<String> {
    let file = fs::File::open(p)?;
    if !file.metadata()?.is_file() {
        return Err(error("artifact input must be a file"));
    }
    let mut out = String::new();
    file.take(16 * 1024 * 1024 + 1).read_to_string(&mut out)?;
    if out.len() > 16 * 1024 * 1024 {
        return Err(error("artifact JSON exceeds budget"));
    }
    Ok(out)
}
fn json(p: &Path) -> io::Result<Value> {
    serde_json::from_str(&read(p)?).map_err(|e| error(e.to_string()))
}
fn now() -> io::Result<String> {
    let ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| error("clock is before epoch; supply --at"))?
        .as_millis();
    let days = (ms / 86_400_000) as i64;
    let z = days + 719468;
    let era = z / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let mut y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    y += i64::from(m <= 2);
    if y > 9999 {
        return Err(error("clock year outside ISO range; supply --at"));
    }
    let sec = (ms / 1000) % 86400;
    Ok(format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.{:03}Z",
        sec / 3600,
        sec / 60 % 60,
        sec % 60,
        ms % 1000
    ))
}
pub fn run(args: &[String]) -> io::Result<()> {
    let command = args
        .first()
        .ok_or_else(|| error("artifact command required"))?
        .as_str();
    let allowed: &[&str] = match command {
        "sign-payload" => &["input", "key"],
        "verify-signature" => &["input", "public-key"],
        "sign-release" => &[
            "app",
            "version",
            "url",
            "shell",
            "key",
            "pins",
            "notes",
            "notes-from",
            "at",
        ],
        "sign-history" => &[
            "app",
            "version",
            "shell",
            "pins",
            "key",
            "held",
            "seed",
            "public-key",
            "at",
        ],
        "sign-packs" => &["dir", "key", "version", "url-base", "at"],
        "pack-list" => &["dir", "url-base"],
        "pack-index-check" => &["input", "dir", "public-key"],
        "history-next" => &["app", "input", "held"],
        "history-validate" => &["input"],
        _ => return Err(error("unknown artifact command")),
    };
    if args.len() == 2 && matches!(args[1].as_str(), "--help" | "-h") {
        println!(
            "bentoo {command} {} [--root PATH] [--out FILE]",
            allowed
                .iter()
                .map(|s| format!("--{s} VALUE"))
                .collect::<Vec<_>>()
                .join(" ")
        );
        println!("Offline artifact generation/verification only. Every signing command requires an explicit --key; no private key is searched automatically.");
        return Ok(());
    }
    let mut options = BTreeMap::new();
    let mut at = 1;
    while at < args.len() {
        let key = args[at]
            .strip_prefix("--")
            .ok_or_else(|| error("artifact options use --name VALUE"))?;
        if !allowed.contains(&key) && !matches!(key, "root" | "out") {
            return Err(error(format!("unknown {command} option --{key}")));
        }
        let value = args
            .get(at + 1)
            .filter(|s| !s.starts_with("--"))
            .ok_or_else(|| error(format!("--{key} needs a value")))?;
        if options.insert(key, value.as_str()).is_some() {
            return Err(error(format!("duplicate option --{key}")));
        }
        at += 2;
    }
    let root = crate::canonical_root(
        options
            .get("root")
            .map_or(crate::default_root()?, PathBuf::from),
    )?;
    let required = |k: &str| {
        options.get(k).copied().ok_or_else(|| {
            error(format!(
                "{command} needs --{k}; no default signing key is searched"
            ))
        })
    };
    let path = |k: &str| -> io::Result<PathBuf> { Ok(root.join(required(k)?)) };
    let optional = |k: &str| options.get(k).map(|p| root.join(p));
    let public = || -> io::Result<Value> {
        options
            .get("public-key")
            .map_or_else(|| a::release_public_key(&root), |p| json(&root.join(p)))
    };
    if command.starts_with("sign-") {
        required("key")?;
    }
    let clock = if allowed.contains(&"at") {
        options
            .get("at")
            .map_or_else(now, |v| Ok((*v).to_owned()))?
    } else {
        String::new()
    };
    let result = match command {
        "sign-payload" => a::sign_payload(&read(&path("input")?)?, &path("key")?)?,
        "verify-signature" => {
            a::payload_json(&a::verify_envelope(&read(&path("input")?)?, &public()?)?)?
        }
        "sign-release" => a::sign_release(&a::SignReleaseOptions {
            app: required("app")?,
            version: required("version")?,
            url: required("url")?,
            shell: &path("shell")?,
            key: &path("key")?,
            pins: optional("pins").as_deref(),
            notes: options.get("notes").copied(),
            notes_from: options.get("notes-from").copied(),
            at: &clock,
        })?,
        "sign-history" => a::sign_history(&a::SignHistoryOptions {
            app: required("app")?,
            version: required("version")?,
            shell: &path("shell")?,
            pins: &path("pins")?,
            key: &path("key")?,
            held: optional("held").as_deref(),
            seed: optional("seed").as_deref(),
            trusted_public_key: &public()?,
            at: &clock,
        })?,
        "sign-packs" => match a::sign_packs(&a::SignPacksOptions {
            packs_dir: &path("dir")?,
            key: &path("key")?,
            version: options.get("version").copied(),
            url_base: required("url-base")?,
            at: &clock,
        })? {
            Some(s) => s,
            None => {
                println!("no language packs; no signing key read and no artifact written");
                return Ok(());
            }
        },
        "pack-list" => a::payload_json(&Value::Array(a::list_packs(
            &path("dir")?,
            required("url-base")?,
        )?))?,
        "pack-index-check" => a::payload_json(&a::gate_pack_index(
            &path("input")?,
            &path("dir")?,
            &public()?,
        )?)?,
        "history-next" => {
            let held = optional("held").map(|p| json(&p)).transpose()?;
            a::payload_json(&a::next_history(
                required("app")?,
                held.as_ref(),
                &json(&path("input")?)?,
            )?)?
        }
        "history-validate" => {
            let value = json(&path("input")?)?;
            a::validate_history(&value)?;
            a::payload_json(&value)?
        }
        _ => unreachable!(),
    };
    if let Some(out) = options.get("out") {
        let target = root.join(out);
        let staged = target.with_extension(format!("artifact-{}.tmp", std::process::id()));
        fs::write(&staged, format!("{result}\n"))?;
        fs::rename(staged, &target)?;
        println!("local artifact written: {}", target.display());
    } else {
        println!("{result}");
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn command_surface_has_no_publish_or_default_key() {
        assert!(!handles("release") && !handles("publish"));
        assert!(run(&["sign-payload".into(), "--input".into(), "a".into()])
            .unwrap_err()
            .to_string()
            .contains("key"));
        assert!(run(&["sign-payload".into(), "--unknown".into(), "x".into()]).is_err());
        assert!(now().unwrap().ends_with('Z'));
    }
}
