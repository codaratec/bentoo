// SPDX-License-Identifier: MIT
use super::*;
use std::collections::BTreeSet;
pub struct StatusPolicy<'a> {
    pub from: Option<&'a Value>,
    pub served: Option<&'a Value>,
    pub seq: Option<&'a str>,
    pub withdraw: &'a [String],
    pub at: &'a str,
}
#[derive(Debug)]
pub struct StatusDraft {
    pub payload: Value,
    pub warnings: Vec<String>,
}

pub fn status_payload(o: &StatusPolicy<'_>) -> Result<StatusDraft, ToolError> {
    let mut withdrawn = BTreeSet::new();
    let mut seq = 0u64;
    if let Some(prev) = o.from {
        if prev["app"] != "bento-home-status"
            || safe_integer(&prev["seq"]).is_none()
            || !prev["withdrawn"].is_array()
        {
            return Err(refused("--from is not a bento/home status"));
        }
        for value in prev["withdrawn"].as_array().unwrap() {
            if !hex(value) {
                return Err(refused(
                    "the earlier status carries an invalid withdrawn build id",
                ));
            }
            withdrawn.insert(value.as_str().unwrap().to_string());
        }
        let old = safe_integer(&prev["seq"]).unwrap();
        if old >= SAFE as i64 {
            return Err(refused(
                "the earlier status sequence cannot be incremented safely",
            ));
        }
        seq = if old >= 0 { old as u64 + 1 } else { 0 };
    }
    for b in o.withdraw {
        if !hex(&json!(b)) {
            return Err(refused(format!(
                "--withdraw takes a build id (64 hex characters): {b}"
            )));
        }
        withdrawn.insert(b.clone());
    }
    if let Some(raw) = o.seq {
        let n = number(raw)
            .filter(|n| n.is_finite() && n.fract() == 0.0 && *n >= 1.0 && *n <= SAFE as f64)
            .ok_or_else(|| refused("--seq must be a positive integer"))? as u64;
        if n < seq {
            return Err(refused(format!(
                "--seq {n} is older than --from's ({})",
                seq.saturating_sub(1)
            )));
        }
        seq = n;
    }
    seq = seq.max(1);
    let mut warnings = vec![];
    if let Some(list) = o.served {
        let releases = list["releases"]
            .as_array()
            .filter(|r| !r.is_empty())
            .ok_or_else(|| refused("--served is not a v1 bento/home release list"))?;
        if list["type"] != SERVED_TYPE || list["v"] != SERVED_V {
            return Err(refused("--served is not a v1 bento/home release list"));
        }
        let mut ids = Vec::new();
        for r in releases {
            let libraries = r["origins"]
                .as_object()
                .map(|sites| {
                    sites
                        .values()
                        .filter(|s| s["role"] == "library")
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            let scripts = if libraries.len() == 1 {
                libraries[0]["files"]["/"]["scripts"].as_array()
            } else {
                None
            };
            let id = scripts
                .filter(|s| s.len() == 1)
                .and_then(|s| s[0].get("sha256"));
            if id.is_none_or(|id| !hex(id)) {
                return Err(refused(format!("--served: the release signed at {} has no build id (one library origin whose / carries exactly one inline script)",r["at"])));
            }
            ids.push(id.unwrap().as_str().unwrap().to_string());
        }
        let served = ids
            .iter()
            .enumerate()
            .filter(|(i, _)| releases[*i]["withdrawn"] != true)
            .map(|(_, id)| id.as_str())
            .collect::<BTreeSet<_>>();
        let (mut missing, mut current, mut unmarked) = (vec![], vec![], vec![]);
        for (i, r) in releases.iter().enumerate() {
            let id = &ids[i];
            let label = format!(
                "{id} (the release signed at {})",
                r["at"]
                    .as_str()
                    .map_or_else(|| r["at"].to_string(), str::to_string)
            );
            if r["withdrawn"] == true && !withdrawn.contains(id) {
                if served.contains(id.as_str()) {
                    warnings.push(format!("the list withdraws {label}, but a release it still serves carries the same build id, so the kill switch cannot withdraw it (that would stop the served one too). Left out; the tripwire's list still flags it."));
                } else {
                    missing.push(label.clone());
                }
            }
            if r["withdrawn"] != true && withdrawn.contains(id) {
                if i == 0 {
                    current.push(label)
                } else {
                    unmarked.push(label)
                }
            }
        }
        let fail = |message: String| {
            let mut e = refused(message);
            if !warnings.is_empty() {
                e.message = format!("warning: {}\n{}", warnings.join("\nwarning: "), e.message);
            }
            e
        };
        if !missing.is_empty() {
            return Err(fail(format!(
                "the release list withdraws {} this status does not: {}. Pass --withdraw for each.",
                if missing.len() == 1 {
                    "a release"
                } else {
                    "releases"
                },
                missing.join(", ")
            )));
        }
        if !current.is_empty() {
            return Err(fail(format!("this status withdraws the build the release list serves as current: {}. Sign and publish the list naming the new release, and deploy it, first.",current.join(", "))));
        }
        if !unmarked.is_empty() {
            return Err(fail(format!("this status withdraws {} the release list carries but does not withdraw: {}. Withdraw it in the list first (sign-home-web-served.mjs --withdraw <its at>).",if unmarked.len()==1{"a build"}else{"builds"},unmarked.join(", "))));
        }
    }
    Ok(StatusDraft {
        payload: json!({"app":"bento-home-status","seq":seq,"at":o.at,"withdrawn":withdrawn.into_iter().collect::<Vec<_>>()}),
        warnings,
    })
}
pub fn next_served(
    held: Option<&Value>,
    release: &Value,
    at: &str,
    withdraw: &[String],
) -> Result<Value, ToolError> {
    next_served_typed(held, release, at, withdraw, SERVED_TYPE)
}
pub(crate) fn next_served_typed(
    held: Option<&Value>,
    release: &Value,
    at: &str,
    withdraw: &[String],
    type_id: &str,
) -> Result<Value, ToolError> {
    let mut older = if let Some(held) = held {
        if held["type"] != type_id
            || held["v"] != SERVED_V
            || safe_integer(&held["serial"]).is_none()
        {
            return Err(refused(format!(
                "the held release list is not a v1 {type_id} list"
            )));
        }
        let older = held["releases"]
            .as_array()
            .ok_or_else(|| refused("the held release list has no releases array"))?;
        if older.iter().any(|r| !r.is_object()) {
            return Err(refused("the held release list has a non-object release"));
        }
        older.clone()
    } else {
        vec![]
    };
    for w in withdraw {
        let hits = older
            .iter()
            .enumerate()
            .filter(|(_, r)| r["at"] == w.as_str())
            .map(|(i, _)| i)
            .collect::<Vec<_>>();
        if hits.len() != 1 {
            return Err(refused(format!("--withdraw {w}: the held list has {} releases signed at that time (exactly one required)",hits.len())));
        }
        if !older[hits[0]].is_object() {
            return Err(refused("a held release is not an object"));
        }
        older[hits[0]]["withdrawn"] = json!(true);
    }
    let serial = held.map_or(Ok(1), |h| {
        let n = safe_integer(&h["serial"]).unwrap();
        if !(0..SAFE as i64).contains(&n) {
            Err(refused("the held list serial cannot be incremented safely"))
        } else {
            Ok(n as u64 + 1)
        }
    })?;
    let mut releases = vec![release.clone()];
    releases.extend(older);
    releases.truncate(KEEP);
    Ok(json!({"type":type_id,"v":SERVED_V,"serial":serial,"at":at,"releases":releases}))
}
fn number(raw: &str) -> Option<f64> {
    let s = raw.trim_matches(crate::release_pins::js_space);
    if s.is_empty() {
        return Some(0.0);
    }
    for (prefix, base) in [("0x", 16), ("0b", 2), ("0o", 8)] {
        if s.to_ascii_lowercase().starts_with(prefix) {
            return u64::from_str_radix(&s[2..], base).ok().map(|n| n as f64);
        }
    }
    s.parse().ok()
}
