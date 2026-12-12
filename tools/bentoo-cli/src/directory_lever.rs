// SPDX-License-Identifier: AGPL-3.0-only
// Port of server/directory/lever.mjs; see server/directory/LICENSE.
//! Explicit maintainer keygen/open/run/close. Dry by default, no drill or
//! implicit keys. Tests must use only fixture keys and loopback directories.
mod crypto;
mod engine;
mod http;
#[cfg(test)]
mod http_tests;
mod options;
#[cfg(test)]
mod oracle;
#[cfg(test)]
mod tests;
mod values;
use crate::home_signing::InputSnapshot;
use sha2::{Digest, Sha256};
use std::{
    io,
    path::{Path, PathBuf},
};

pub fn handles(command: &str) -> bool {
    command == "directory-lever"
}
fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}
fn hash(bytes: impl AsRef<[u8]>) -> String {
    format!("{:x}", Sha256::digest(bytes.as_ref()))
}
fn authorities(root: &Path) -> io::Result<InputSnapshot> {
    let mut inputs = InputSnapshot::new();
    for (path, pin) in [
        (
            "server/directory/lever.mjs",
            "d53c436948744dab1dea822e55d276b75f6859db5b0aafabaa64eb3969f28710",
        ),
        (
            "server/directory/src/lever.js",
            "cc59cf0e8bfd6a7f039e3263b031b7c75f23ce054631b7298ad9868b22a0533a",
        ),
        (
            "kernel/src/statements.ts",
            "224f29ec843cb88b80501d00cd52e0c6bb6c5068aee3284b6ea033d49361a6e1",
        ),
    ] {
        let source = inputs
            .text(&root.join(path), 1024 * 1024)?
            .replace("\r\n", "\n");
        if source.contains('\r') || hash(source) != pin {
            return Err(invalid(format!(
                "directory lever complete authority changed: {path}"
            )));
        }
    }
    Ok(inputs)
}
pub struct Outcome {
    pub code: u8,
    pub logs: Vec<String>,
    pub totals: Option<[f64; 11]>,
}
impl Outcome {
    fn usage(message: impl Into<String>) -> Self {
        Self {
            code: 2,
            logs: vec![message.into()],
            totals: None,
        }
    }
}
/// Arguments following `directory-lever`. ISO support is explicit UTC/date-only
/// or an offset; non-ISO/local-time Date.parse variants are not admitted.
pub fn run(args: &[String], default_root: &Path) -> io::Result<u8> {
    let (root, args) = options::root(args, default_root)?;
    let parsed = match options::parse(&args) {
        Ok(v) => v,
        Err(v) => {
            let v = *v;
            for line in v.logs {
                println!("{line}")
            }
            return Ok(v.code);
        }
    };
    let mut inputs = authorities(&root)?;
    let outcome = match parsed {
        options::Parsed::Keygen(path) => crypto::keygen(&path, &inputs)?,
        options::Parsed::Operate(options) => {
            use std::io::Write;
            let key = crypto::read(&options.key, &mut inputs)?;
            let mut channel = http::Channel::new(&options.directory, key, inputs)?;
            let mut stdout = io::stdout().lock();
            let outcome = engine::operate_streaming(&options, &mut channel, &mut |line| {
                writeln!(stdout, "{line}")?;
                stdout.flush()
            })?;
            // Cursor/output lines have already been flushed at their original
            // point in the loop, so interruption retains the resume cursor.
            return Ok(outcome.code);
        }
    };
    for line in outcome.logs {
        println!("{line}")
    }
    let _totals = outcome.totals;
    Ok(outcome.code)
}
