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
    let native = if snapshot.files.contains_key(DIRECTORY_MODULE) {
        Some(crate::deps::verify_installed(root)?)
    } else {
        None
    };
    captured_directory_data(snapshot, native.as_ref())
}
fn captured_directory_data(
    snapshot: Snapshot,
    native: Option<&crate::deps::NativeDeps>,
) -> io::Result<(Option<Value>, Vec<DirectoryInputReceipt>)> {
    if !snapshot.files.contains_key(DIRECTORY_MODULE) {
        snapshot.recheck()?;
        return Ok((None, snapshot.receipts()));
    }
    let stage = crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize()?)?;
    let native = native.ok_or_else(|| {
        inputs::invalid("public directory module has no verified native compiler")
    })?;
    let mut compiler = Compiler::new(&snapshot, native, &stage.path, false)?;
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires verified native esbuild and Chrome; actual owned directory module source and sticky capability controls"]
    fn native_directory_hook_compiles_actual_public_modules_and_rejects_caught_capabilities() {
        let root = crate::default_root().unwrap().canonicalize().unwrap();
        let source = Snapshot::capture(&root).unwrap();
        let stage =
            crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize().unwrap()).unwrap();
        let fixture = stage.path.join("source");
        std::fs::create_dir(&fixture).unwrap();
        // Only the bounded builder snapshot, never a 24k-file repository copy.
        for (path, bytes) in &source.files {
            let to = fixture.join(path);
            std::fs::create_dir_all(to.parent().unwrap()).unwrap();
            std::fs::write(to, bytes).unwrap();
        }
        let native = crate::deps::verify_installed(&root).unwrap();
        let module = fixture.join(DIRECTORY_MODULE);
        for (text, expected) in [
            (
                format!(
                    "export const DIRECTORY_KEYS=Object.freeze({{\"test-1\":\"{}\"}});",
                    "A".repeat(87)
                ),
                Some(json!({"test-1":"A".repeat(87)})),
            ),
            ("export const SOMETHING_ELSE=1;".into(), None),
            ("export const DIRECTORY_KEYS={};".into(), Some(json!({}))),
        ] {
            std::fs::write(&module, &text).unwrap();
            let snapshot = Snapshot::capture(&fixture).unwrap();
            let (value, receipts) = captured_directory_data(snapshot, Some(&native)).unwrap();
            assert_eq!(value, expected);
            assert!(receipts
                .iter()
                .any(|r| r.path == format!("@staged/{DIRECTORY_MODULE}")));
            assert!(receipts.iter().any(|r| r.path == "@native-esbuild"));
            assert_eq!(std::fs::read_to_string(&module).unwrap(), text);
        }
        for text in [
            "export const DIRECTORY_KEYS={get 'test-1'(){return 'secret'}};",
            "try{fetch('https://must-not-connect.invalid')}catch{};export const DIRECTORY_KEYS={};",
            "export const DIRECTORY_KEYS={",
        ] {
            std::fs::write(&module, text).unwrap();
            let snapshot = Snapshot::capture(&fixture).unwrap();
            assert!(
                captured_directory_data(snapshot, Some(&native)).is_err(),
                "must reject {text}"
            );
        }
        source.recheck().unwrap();
    }
}
