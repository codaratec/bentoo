// SPDX-License-Identifier: MIT
//! Read-only access to the same bounded mutable PUBLIC directory module used
//! by the builder. This does not introduce another key parser or weaken the
//! builder's stronger point validation. Callers apply their own original shape
//! contract to the returned data. No private key location is inspected.
use super::{
    build,
    compiler::Compiler,
    inputs::{self, Snapshot, DIRECTORY_MODULE},
    policy, DirectoryInputReceipt,
};
use serde_json::{json, Value};
use std::{io, path::Path};

pub fn pinned_directory_data(
    root: &Path,
) -> io::Result<(Option<Value>, Vec<DirectoryInputReceipt>)> {
    super::check_recipe(root)?;
    let snapshot = Snapshot::capture(root)?;
    if !snapshot.files.contains_key(DIRECTORY_MODULE) {
        snapshot.recheck()?;
        return Ok((None, snapshot.receipts()));
    }
    let stage = crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize()?)?;
    let native = crate::deps::verify_installed(root)?;
    let mut compiler = Compiler::new(&snapshot, &native, &stage.path, false)?;
    let bundle = compiler.bundle(DIRECTORY_MODULE, &json!({}), true)?;
    let browser = crate::browser::Browser::launch_with_proxy(
        &"127.0.0.1:9".parse().map_err(inputs::invalid)?,
    )?;
    let mut page = build::driver(&browser, &stage.path)?;
    let data = policy::directory_data_module(&mut page, &bundle.javascript)?;
    let value = if data == "export {};" {
        None
    } else {
        let raw = data
            .strip_prefix("export const DIRECTORY_KEYS=")
            .and_then(|s| s.strip_suffix(';'))
            .ok_or_else(|| inputs::invalid("untyped directory module data result"))?;
        Some(serde_json::from_str(raw).map_err(inputs::invalid)?)
    };
    let mut receipts = snapshot.receipts();
    for item in &bundle.inputs {
        let bytes = inputs::read(&compiler.repo.join(&item.path), 16 * 1024 * 1024)?;
        if inputs::hash(&bytes) != item.staged_sha256 {
            return Err(inputs::invalid("staged directory compiler input changed"));
        }
        receipts.push(DirectoryInputReceipt {
            path: format!("@staged/{}", item.path),
            bytes: bytes.len() as u64,
            sha256: item.staged_sha256.clone(),
            canonical_lf: false,
        });
    }
    let executable = inputs::read(&compiler.executable, 64 * 1024 * 1024)?;
    if inputs::hash(&executable) != compiler.executable_sha256 {
        return Err(inputs::invalid("private native directory compiler changed"));
    }
    receipts.push(DirectoryInputReceipt {
        path: "@native-esbuild".into(),
        bytes: executable.len() as u64,
        sha256: compiler.executable_sha256,
        canonical_lf: false,
    });
    snapshot.recheck()?;
    Ok((value, receipts))
}
