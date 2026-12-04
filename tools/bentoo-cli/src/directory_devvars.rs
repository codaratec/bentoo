// SPDX-License-Identifier: AGPL-3.0-only
// Native port of server/directory/lever.mjs devvars and logkeys.mjs minting.
// The original directory tooling's license is in server/directory/LICENSE.
//! Local TEST credentials only: the complete `lever.mjs devvars` branch.
//! No directory requests, default key discovery, drill execution or publication.
mod keys;
#[cfg(test)]
mod oracle;
mod output;
mod sources;
#[cfg(test)]
mod tests;
#[cfg(test)]
pub(crate) use oracle::{bundle_original_lever, bundle_original_logkeys, node_jwk_host_adapter};

use std::{
    io,
    path::{Path, PathBuf},
};

pub fn handles(command: &str) -> bool {
    command == "directory-devvars"
}

#[derive(Clone)]
pub struct Options {
    pub out: PathBuf,
    pub key: PathBuf,
}

pub struct Outcome {
    pub code: u8,
    pub message: String,
}

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}

fn refusal(message: impl Into<String>) -> Outcome {
    Outcome {
        code: 2,
        message: message.into(),
    }
}

const USAGE: &str = "devvars needs --out <path for .dev.vars> --key <path for the drill key>";

fn options(args: &[String]) -> Result<Options, Outcome> {
    let mut out = None;
    let mut key = None;
    let mut i = 0;
    while i < args.len() {
        let slot = match args[i].as_str() {
            "--out" => &mut out,
            "--key" => &mut key,
            _ => {
                return Err(refusal(format!(
                    "unsupported directory-devvars argument: {}",
                    args[i]
                )))
            }
        };
        i += 1;
        let Some(value) = args
            .get(i)
            .filter(|v| !v.is_empty() && !v.starts_with("--"))
        else {
            return Err(refusal(USAGE));
        };
        // Original option parsing uses the final occurrence.
        *slot = Some(PathBuf::from(value));
        i += 1;
    }
    match (out, key) {
        (Some(out), Some(key)) => Ok(Options { out, key }),
        _ => Err(refusal(USAGE)),
    }
}

/// Generate fresh credentials before testing output existence, as the original
/// branch does. Both parents must exist. Existing files are never opened/read.
pub fn generate(root: &Path, options: &Options) -> io::Result<Outcome> {
    let snapshot = sources::capture(root)?;
    let material = keys::Material::fresh()?;
    let files = material.files()?;
    snapshot.verify()?;
    output::write_pair(options, &files, || snapshot.verify(), |_| Ok(()))
}

/// `args` contains only arguments following `directory-devvars`. Original
/// success/refusal messages go to stdout; unexpected failures are returned.
pub fn run(args: &[String], root: &Path) -> io::Result<u8> {
    let mut selected_root = root.to_path_buf();
    let mut rest = Vec::new();
    let mut at = 0;
    while at < args.len() {
        if args[at] == "--root" {
            at += 1;
            let Some(value) = args
                .get(at)
                .filter(|value| !value.is_empty() && !value.starts_with("--"))
            else {
                println!("directory-devvars --root needs a path");
                return Ok(2);
            };
            selected_root = PathBuf::from(value);
        } else {
            rest.push(args[at].clone());
        }
        at += 1;
    }
    let result = match options(&rest) {
        Ok(options) => generate(&crate::canonical_root(selected_root)?, &options)?,
        Err(refused) => refused,
    };
    println!("{}", result.message);
    Ok(result.code)
}
