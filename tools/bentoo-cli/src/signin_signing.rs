// SPDX-License-Identifier: MIT
//! Offline sign-in release lists. Source exports are evaluated without Node,
//! key paths are explicit, and local output reuses the retained artifact writer.
mod commands;
mod describe;
mod module_data;
#[cfg(test)]
mod oracle;
#[cfg(test)]
mod tests;
use crate::home_signing::{self as shared, Artifacts, CommandPlan, InputSnapshot, ToolError};
pub use commands::{handles, plan, run};
pub use describe::{describe_signin, Description};
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    io,
    path::{Path, PathBuf},
};
pub const SIGNIN_TYPE: &str = "bento/id-signin/served";
pub const SIGNIN_ORIGIN: &str = "https://signin.id.bento.page";
const LIMIT: u64 = 16 * 1024 * 1024;
fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}
fn refused(message: impl std::fmt::Display) -> ToolError {
    ToolError {
        exit_code: 2,
        message: message.to_string(),
    }
}
fn hash(bytes: impl AsRef<[u8]>) -> String {
    use sha2::{Digest, Sha256};
    format!("{:x}", Sha256::digest(bytes.as_ref()))
}
fn authorities(root: &Path) -> io::Result<InputSnapshot> {
    let mut snapshot = InputSnapshot::authorities(root)?;
    for (name, pin) in [
        (
            "scripts/sign-signin-served.mjs",
            "8448a531ec86bc1c40582be0ea20d03f89d8ca0a42d9ea6c9442af3db5b308a3",
        ),
        (
            "scripts/lib/signin-served.mjs",
            "14e46f4258c76776292bfac08cddb5e464cc4da0a08437d267a2c6c3daf03cde",
        ),
    ] {
        if hash(
            snapshot
                .text(&root.join(name), 1024 * 1024)?
                .replace("\r\n", "\n"),
        ) != pin
        {
            return Err(invalid(format!(
                "complete original sign-in signing authority changed: {name}"
            )));
        }
    }
    Ok(snapshot)
}
pub struct SigningOptions<'a> {
    pub key: &'a Path,
    pub held: Option<&'a Path>,
    pub dir: Option<&'a Path>,
    pub origin: Option<&'a str>,
    pub first: bool,
    pub dev: bool,
    pub withdraw: &'a [String],
    pub at: &'a str,
}
pub fn next_signin(
    held: Option<&Value>,
    release: &Value,
    at: &str,
    withdraw: &[String],
) -> Result<Value, ToolError> {
    shared::next_served_typed(held, release, at, withdraw, SIGNIN_TYPE)
}
pub fn sign(root: &Path, o: &SigningOptions<'_>) -> Result<Artifacts, ToolError> {
    sign_using(root, o, None)
}
fn sign_using(
    root: &Path,
    o: &SigningOptions<'_>,
    test_anchor: Option<&Value>,
) -> Result<Artifacts, ToolError> {
    if o.first == o.held.is_some() {
        return Err(refused("pass --held <the published list>, or --first for the very first list (exactly one of them)"));
    }
    if o.first && !o.withdraw.is_empty() {
        return Err(refused("--withdraw needs a held list"));
    }
    if !o.dev && (o.dir.is_some() || o.origin.is_some()) {
        return Err(refused("--dir and --origin are for rehearsals (--dev): a release lists server/signin at https://signin.id.bento.page"));
    }
    let mut snapshot = authorities(root)?;
    let key = snapshot.json(o.key, 64 * 1024)?;
    let anchor = match test_anchor {
        Some(k) => k.clone(),
        None => snapshot.public_anchor(root)?,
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
    let held=o.held.map(|p|->Result<Value,ToolError>{if crate::home_web_serve::read_verified_file(p,LIMIT)?.is_none(){return Err(refused(format!("no list at {}: a held list must exist (the very first list passes --first instead)",p.display())));}let raw=snapshot.text(p,LIMIT)?;Ok(crate::release_artifacts::verify_envelope(&raw,if release{&anchor}else{&key["public"]})?)}).transpose()?;
    let default = root.join("server/signin");
    let description = describe::capture(
        root,
        o.dir.unwrap_or(&default),
        o.origin.unwrap_or(SIGNIN_ORIGIN),
        o.at,
        &mut snapshot,
    )?;
    let list = next_signin(held.as_ref(), &description.release, o.at, o.withdraw)?;
    snapshot.verify()?;
    let payload = crate::release_artifacts::payload_json(&list)?;
    let envelope = crate::release_artifacts::sign_payload_key_json(&payload, &key)?;
    shared::from_snapshot(envelope, BTreeMap::new(), vec![], snapshot, o.held)
        .map_err(ToolError::from)
}
#[cfg(test)]
fn sign_with_test_anchor(
    root: &Path,
    o: &SigningOptions<'_>,
    anchor: &Value,
) -> Result<Artifacts, ToolError> {
    sign_using(root, o, Some(anchor))
}
