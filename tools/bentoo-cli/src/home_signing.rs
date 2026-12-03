// SPDX-License-Identifier: MIT
//! Offline home status/release-list artifacts. Keys are always explicit;
//! construction and signing never discover keys, fetch, publish or deploy.
mod commands;
mod describe;
mod io_guard;
#[cfg(test)]
mod oracle;
mod output;
mod policy;
#[cfg(test)]
mod row_oracle;
#[cfg(test)]
mod tests;

pub use commands::{handles, plan, CommandPlan, EnvelopeSnapshot, Kind};
pub use describe::{
    describe_build, document_elements, document_scripts, inline_script_texts, Description,
};
pub(crate) use io_guard::Inputs as InputSnapshot;
pub use io_guard::Receipt as InputReceipt;
pub use output::{run, write_plan, Emission, OutputReport};
pub(crate) use policy::next_served_typed;
pub use policy::{next_served, status_payload, StatusDraft, StatusPolicy};
use serde::Serialize;
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    fmt, io,
    path::{Path, PathBuf},
};

pub const SERVED_TYPE: &str = "bento/home-web/served";
pub const SERVED_V: u8 = 1;
pub const KEEP: usize = 24;
pub const SAFE: u64 = 9_007_199_254_740_991;
pub const JSON_LIMIT: u64 = 16 * 1024 * 1024;

pub(crate) fn clock_iso(raw: Option<&str>) -> Result<String, ToolError> {
    let at = raw.map_or_else(commands::now, |s| Ok(s.to_string()))?;
    if !commands::iso_milliseconds(&at) {
        return Err(refused(
            "--at must be a valid UTC ISO timestamp with milliseconds (YYYY-MM-DDTHH:MM:SS.sssZ)",
        ));
    }
    Ok(at)
}

#[derive(Debug)]
pub struct ToolError {
    pub exit_code: u8,
    pub message: String,
}
impl fmt::Display for ToolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}
impl std::error::Error for ToolError {}
impl From<io::Error> for ToolError {
    fn from(e: io::Error) -> Self {
        Self {
            exit_code: 1,
            message: e.to_string(),
        }
    }
}
fn refused(message: impl fmt::Display) -> ToolError {
    ToolError {
        exit_code: 2,
        message: message.to_string(),
    }
}
fn invalid(message: impl fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}
fn hash(bytes: impl AsRef<[u8]>) -> String {
    use sha2::{Digest, Sha256};
    format!("{:x}", Sha256::digest(bytes.as_ref()))
}
fn safe_integer(v: &Value) -> Option<i64> {
    let n = v.as_f64()?;
    if n.is_finite() && n.fract() == 0.0 && n.abs() <= SAFE as f64 {
        Some(n as i64)
    } else {
        None
    }
}
fn hex(v: &Value) -> bool {
    v.as_str().is_some_and(|s| {
        s.len() == 64
            && s.bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    })
}
fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|n| n != 0.0),
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}

pub struct StatusOptions<'a> {
    pub key: &'a Path,
    pub from: Option<&'a Path>,
    pub served: Option<&'a Path>,
    pub first: bool,
    pub seq: Option<&'a str>,
    pub withdraw: &'a [String],
    pub at: &'a str,
}
pub struct ServedOptions<'a> {
    pub key: &'a Path,
    pub build: &'a Path,
    pub held: Option<&'a Path>,
    pub first: bool,
    pub dev: bool,
    pub withdraw: &'a [String],
    pub at: &'a str,
}
#[derive(Debug, Serialize)]
pub struct Artifacts {
    pub envelope: String,
    /// Script text keyed by its SHA-256, without filename suffix.
    pub scripts: BTreeMap<String, String>,
    pub warnings: Vec<String>,
    pub inputs: Vec<InputReceipt>,
    #[serde(skip_serializing)]
    pub prior_envelope: Option<EnvelopeSnapshot>,
    #[serde(skip_serializing)]
    snapshot: io_guard::Inputs,
}

/// Bind a sibling offline artifact tool to exact retained inputs, without
/// exposing private input bytes through the output report or Debug.
pub(crate) fn from_snapshot(
    envelope: String,
    scripts: BTreeMap<String, String>,
    warnings: Vec<String>,
    snapshot: InputSnapshot,
    prior: Option<&Path>,
) -> io::Result<Artifacts> {
    snapshot.verify()?;
    Ok(Artifacts {
        envelope,
        scripts,
        warnings,
        inputs: snapshot.receipts(),
        prior_envelope: snapshot.envelope(prior),
        snapshot,
    })
}

/// Recheck held direct files and complete directory entries immediately before
/// publication. The private key snapshot remains private and is never Debug or
/// JSON output; public receipts alone do not prove that no served file appeared.
pub fn verify_inputs(artifacts: &Artifacts) -> io::Result<()> {
    artifacts.snapshot.verify()
}

/// Outputs may not change any tree the release description captured. This
/// applies even when a verified --held/--from envelope is also a served asset.
/// The caller checks both its envelope target and script-sidecar directory
/// before creating output and again at its final pre-mutation boundary.
pub fn check_output_destination(artifacts: &Artifacts, destination: &Path) -> io::Result<()> {
    artifacts.snapshot.check_output_destination(destination)
}

pub fn sign_status(root: &Path, options: &StatusOptions<'_>) -> Result<Artifacts, ToolError> {
    sign_status_using(root, options, None)
}
fn sign_status_using(
    root: &Path,
    o: &StatusOptions<'_>,
    test_anchor: Option<&Value>,
) -> Result<Artifacts, ToolError> {
    let mut inputs = io_guard::Inputs::authorities(root)?;
    let key = inputs.json(o.key, 64 * 1024)?;
    let anchor = match test_anchor {
        Some(k) => k.clone(),
        None => inputs.public_anchor(root)?,
    };
    let release = ["kty", "crv", "x", "y"]
        .iter()
        .all(|k| key["public"][k] == anchor[k]);
    let verify = if release { &anchor } else { &key["public"] };
    if o.from.is_some() && o.first {
        return Err(refused(
            "--from and --first contradict each other: --first is only for the very first status",
        ));
    }
    if release && o.from.is_none() && !o.first {
        return Err(refused("--from <the published releases/home/status.json> is required with the release key (or --first, when no status has ever been published): a status signed from nothing starts at seq 1 and drops its withdrawals"));
    }
    let from = o
        .from
        .map(|p| {
            let raw = inputs.text(p, JSON_LIMIT)?;
            crate::release_artifacts::verify_envelope(&raw, verify)
                .map_err(|e| invalid(format!("{}: {e}", p.display())))
        })
        .transpose()
        .map_err(|e| refused(e.to_string()))?;
    // Keep the original ordering: validate the prior status and new sequence
    // before requiring or reading the release list.
    let initial = status_payload(&StatusPolicy {
        from: from.as_ref(),
        served: None,
        seq: o.seq,
        withdraw: o.withdraw,
        at: o.at,
    })?;
    if release && o.served.is_none() {
        return Err(refused("--served <the published releases/home-web/served.json> is required with the release key: it is the one source of what is withdrawn"));
    }
    let served = o
        .served
        .map(|p| {
            let raw = inputs.text(p, JSON_LIMIT)?;
            crate::release_artifacts::verify_envelope(&raw, verify)
                .map_err(|e| invalid(format!("{}: {e}", p.display())))
        })
        .transpose()
        .map_err(|e| refused(e.to_string()))?;
    let draft = if served.is_some() {
        status_payload(&StatusPolicy {
            from: from.as_ref(),
            served: served.as_ref(),
            seq: o.seq,
            withdraw: o.withdraw,
            at: o.at,
        })?
    } else {
        initial
    };
    inputs.verify()?;
    let payload = crate::release_artifacts::payload_json(&draft.payload)?;
    let envelope = crate::release_artifacts::sign_payload_key_json(&payload, &key)?;
    inputs.verify()?;
    Ok(Artifacts {
        envelope,
        scripts: BTreeMap::new(),
        warnings: draft.warnings,
        inputs: inputs.receipts(),
        prior_envelope: inputs.envelope(o.from),
        snapshot: inputs,
    })
}
pub fn sign_served(root: &Path, options: &ServedOptions<'_>) -> Result<Artifacts, ToolError> {
    sign_served_using(root, options, None)
}
fn sign_served_using(
    root: &Path,
    o: &ServedOptions<'_>,
    test_anchor: Option<&Value>,
) -> Result<Artifacts, ToolError> {
    if o.first == o.held.is_some() {
        return Err(refused("pass --held <the published list>, or --first for the very first list (exactly one of them)"));
    }
    if o.first && !o.withdraw.is_empty() {
        return Err(refused("--withdraw needs a held list"));
    }
    let mut inputs = io_guard::Inputs::authorities(root)?;
    let info = inputs.json(&o.build.join("build.json"), JSON_LIMIT)?;
    if !o.dev
        && ["dev", "testKey", "mutant"]
            .iter()
            .any(|k| truthy(&info[k]))
    {
        return Err(refused("the build is a development, test-key or mutant build: a release lists only a production build (rehearsals pass --dev)"));
    }
    if !o.dev && info["libraryOrigin"] != "https://home.bento.page" {
        return Err(refused(format!("the build's library origin is {}: a release lists only https://home.bento.page (rehearsals pass --dev)",info["libraryOrigin"])));
    }
    let key = inputs.json(o.key, 64 * 1024)?;
    let anchor = match test_anchor {
        Some(k) => k.clone(),
        None => inputs.public_anchor(root)?,
    };
    let release = ["kty", "crv", "x", "y"]
        .iter()
        .all(|k| key["public"][k] == anchor[k]);
    if !o.dev && !release {
        return Err(refused(
            "--key is not the release key (a rehearsal passes --dev)",
        ));
    }
    if o.dev && release {
        return Err(refused(
            "--dev signs with a throwaway key, never the release key",
        ));
    }
    let verify = if release { &anchor } else { &key["public"] };
    let held = o
        .held
        .map(|p| {
            if crate::home_web_serve::read_verified_file(p, JSON_LIMIT)?.is_none() {
                return Err(refused(format!("no list at {}: a held list must exist (the very first list passes --first instead)",p.display())));
            }
            let raw = inputs.text(p, JSON_LIMIT)?;
            crate::release_artifacts::verify_envelope(&raw, verify).map_err(ToolError::from)
        })
        .transpose()?;
    let description = describe::capture(o.build, o.at, &mut inputs)?;
    let list = next_served(held.as_ref(), &description.release, o.at, o.withdraw)?;
    inputs.verify()?;
    let payload = crate::release_artifacts::payload_json(&list)?;
    let envelope = crate::release_artifacts::sign_payload_key_json(&payload, &key)?;
    inputs.verify()?;
    Ok(Artifacts {
        envelope,
        scripts: description.inline_scripts,
        warnings: vec![],
        inputs: inputs.receipts(),
        prior_envelope: inputs.envelope(o.held),
        snapshot: inputs,
    })
}

#[cfg(test)]
pub(crate) fn status_with_test_anchor(
    root: &Path,
    o: &StatusOptions<'_>,
    anchor: &Value,
) -> Result<Artifacts, ToolError> {
    sign_status_using(root, o, Some(anchor))
}
#[cfg(test)]
pub(crate) fn served_with_test_anchor(
    root: &Path,
    o: &ServedOptions<'_>,
    anchor: &Value,
) -> Result<Artifacts, ToolError> {
    sign_served_using(root, o, Some(anchor))
}
