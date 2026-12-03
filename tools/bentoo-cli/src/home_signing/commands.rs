// SPDX-License-Identifier: MIT
//! Parse and construct artifacts only. The caller owns local output/retained
//! replacement; no command here publishes or silently truncates a destination.
use super::*;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Status,
    Served,
}
#[derive(Debug)]
pub struct EnvelopeSnapshot {
    pub path: PathBuf,
    pub sha256: String,
    pub bytes: Vec<u8>,
}
#[derive(Debug)]
pub struct CommandPlan {
    pub kind: Kind,
    pub artifacts: Artifacts,
    pub output: Option<PathBuf>,
    /// Always protected, even if an adversarial JSON file also claims to be a
    /// prior envelope. The writer must never exempt this path/file identity.
    pub key_path: PathBuf,
    /// Original served signer always uses dirname(out)/scripts; it has no
    /// separate --scripts option. Status signatures do not emit script files.
    pub scripts_dir: Option<PathBuf>,
}
pub fn handles(command: &str) -> bool {
    matches!(command, "sign-home-status" | "sign-home-web-served")
}
pub fn plan(args: &[String], default_root: &Path) -> Result<CommandPlan, ToolError> {
    let command = args
        .first()
        .map(String::as_str)
        .filter(|s| handles(s))
        .ok_or_else(|| refused("expected sign-home-status or sign-home-web-served"))?;
    let kind = if command == "sign-home-status" {
        Kind::Status
    } else {
        Kind::Served
    };
    let mut values: BTreeMap<&str, &str> = BTreeMap::new();
    let mut withdraw = vec![];
    let (mut first, mut dev) = (false, false);
    let mut i = 1;
    while i < args.len() {
        let flag = args[i].as_str();
        match flag {
            "--first" => first = true,
            "--dev" if kind == Kind::Served => dev = true,
            "--root" | "--key" | "--out" | "--at" | "--withdraw" | "--from" | "--served"
            | "--seq" | "--build" | "--held" => {
                if (kind == Kind::Status && matches!(flag, "--build" | "--held"))
                    || (kind == Kind::Served && matches!(flag, "--from" | "--served" | "--seq"))
                {
                    return Err(refused(format!("unknown {command} option: {flag}")));
                }
                let value = args
                    .get(i + 1)
                    .filter(|s| !s.is_empty() && !s.starts_with("--"))
                    .ok_or_else(|| refused(format!("{flag} is missing its value")))?;
                if flag == "--withdraw" {
                    withdraw.push(value.clone());
                } else {
                    values.insert(flag, value.as_str());
                }
                i += 1;
            }
            _ => return Err(refused(format!("unknown {command} option: {flag}"))),
        }
        i += 1;
    }
    let resolve = |s: &str| -> io::Result<PathBuf> {
        let p = PathBuf::from(s);
        if p.is_absolute() {
            Ok(p)
        } else {
            Ok(std::env::current_dir()?.join(p))
        }
    };
    let root = values
        .get("--root")
        .map_or_else(|| Ok(default_root.to_path_buf()), |s| resolve(s))?;
    let key = resolve(values.get("--key").ok_or_else(|| {
        refused("--key is required; no implicit private key location is searched")
    })?)?;
    let output = values.get("--out").map(|s| resolve(s)).transpose()?;
    if kind == Kind::Served && output.is_none() {
        return Err(refused("--out <file> is required"));
    }
    let at = values.get("--at").map_or_else(now, |s| Ok(s.to_string()))?;
    if !iso_milliseconds(&at) {
        return Err(refused(
            "--at must be a valid UTC ISO timestamp with milliseconds (YYYY-MM-DDTHH:MM:SS.sssZ)",
        ));
    }
    let artifacts = match kind {
        Kind::Status => {
            let from = values.get("--from").map(|s| resolve(s)).transpose()?;
            let served = values.get("--served").map(|s| resolve(s)).transpose()?;
            sign_status(
                &root,
                &StatusOptions {
                    key: &key,
                    from: from.as_deref(),
                    served: served.as_deref(),
                    first,
                    seq: values.get("--seq").copied(),
                    withdraw: &withdraw,
                    at: &at,
                },
            )?
        }
        Kind::Served => {
            let build = resolve(
                values
                    .get("--build")
                    .ok_or_else(|| refused("--build <home/web out dir> is required"))?,
            )?;
            let held = values.get("--held").map(|s| resolve(s)).transpose()?;
            sign_served(
                &root,
                &ServedOptions {
                    key: &key,
                    build: &build,
                    held: held.as_deref(),
                    first,
                    dev,
                    withdraw: &withdraw,
                    at: &at,
                },
            )?
        }
    };
    Ok(CommandPlan {
        kind,
        artifacts,
        key_path: key,
        scripts_dir: if kind == Kind::Served {
            output
                .as_ref()
                .and_then(|p| p.parent())
                .map(|p| p.join("scripts"))
        } else {
            None
        },
        output,
    })
}
pub(super) fn iso_milliseconds(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 24
        || [4, 7, 10, 13, 16, 19, 23]
            .into_iter()
            .zip(b"--T::.Z")
            .any(|(i, v)| b[i] != *v)
    {
        return false;
    }
    if b.iter()
        .enumerate()
        .any(|(i, c)| ![4, 7, 10, 13, 16, 19, 23].contains(&i) && !c.is_ascii_digit())
    {
        return false;
    }
    let n = |a: usize, z: usize| {
        b[a..z]
            .iter()
            .fold(0u32, |n, c| n * 10 + u32::from(c - b'0'))
    };
    let (y, m, d) = (n(0, 4), n(5, 7), n(8, 10));
    let leap = y.is_multiple_of(4) && (!y.is_multiple_of(100) || y.is_multiple_of(400));
    let days = match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if leap {
                29
            } else {
                28
            }
        }
        _ => 0,
    };
    d >= 1 && d <= days && n(11, 13) < 24 && n(14, 16) < 60 && n(17, 19) < 60
}
pub(super) fn now() -> io::Result<String> {
    use std::time::{SystemTime, UNIX_EPOCH};
    let ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| invalid("clock is before epoch; supply --at"))?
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
        return Err(invalid("clock year outside ISO range; supply --at"));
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn explicit_clock_cannot_sign_invalid_calendar_data() {
        for at in [
            "2026-12-03T00:00:00.000Z",
            "2000-02-29T23:59:59.999Z",
            "0000-02-29T00:00:00.000Z",
        ] {
            assert!(iso_milliseconds(at), "{at}");
        }
        for at in [
            "2026-02-29T00:00:00.000Z",
            "1900-02-29T00:00:00.000Z",
            "2026-12-03T24:00:00.000Z",
            "2026-12-03T00:00:60.000Z",
            "2026-12-03T00:00:00Z",
            "2026-12-03T00:00:00.000+00:00",
        ] {
            assert!(!iso_milliseconds(at), "{at}");
        }
    }
}
