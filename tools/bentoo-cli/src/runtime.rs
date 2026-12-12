// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Independent app WASM builds and verification. No JavaScript host is needed.

use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    env, fs, io,
    path::{Path, PathBuf},
    process::Command,
};
use wasmi::{Config, Engine, Linker, Module, Store, StoreLimits, StoreLimitsBuilder};

pub const APPS: [&str; 8] = [
    "slides", "spaces", "dash", "type", "draw", "form", "talk", "mail",
];
const MAX_WASM: usize = 32 * 1024 * 1024;
const MAX_REPLY: usize = 1024 * 1024;

#[derive(Debug, Clone)]
pub struct RuntimeReport {
    pub app: String,
    pub bytes: usize,
    pub wasm_sha256: String,
    pub source_sha256: String,
}

fn error(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}
fn sha256(bytes: impl AsRef<[u8]>) -> String {
    format!("{:x}", Sha256::digest(bytes.as_ref()))
}
fn apps(app: Option<&str>) -> io::Result<Vec<&str>> {
    match app {
        Some(app) if APPS.contains(&app) => Ok(vec![app]),
        Some(_) => Err(error("runtime app must name one of the eight applications")),
        None => Ok(APPS.to_vec()),
    }
}
fn rust_files(dir: &Path, result: &mut Vec<PathBuf>) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        if kind.is_symlink() {
            return Err(error(format!(
                "runtime source must not be a symlink: {}",
                entry.path().display()
            )));
        }
        if kind.is_dir() {
            rust_files(&entry.path(), result)?;
        } else if entry.path().extension().is_some_and(|ext| ext == "rs") {
            result.push(entry.path());
        }
    }
    Ok(())
}

/// Match build-runtime.mjs: relative filename, LF-normalized UTF-8 source and
/// trailing newline, sorted by JavaScript's UTF-16 string ordering.
pub fn source_hash(root: &Path, app: &str) -> io::Result<String> {
    apps(Some(app))?;
    let crate_dir = root.join("runtime");
    let mut paths: Vec<PathBuf> = ["Cargo.toml", "Cargo.lock", "core/Cargo.toml"]
        .iter()
        .map(|name| crate_dir.join(name))
        .collect();
    paths.push(crate_dir.join(format!("apps/{app}/Cargo.toml")));
    rust_files(&crate_dir.join("core/src"), &mut paths)?;
    rust_files(&crate_dir.join(format!("apps/{app}/src")), &mut paths)?;
    let mut files = Vec::new();
    for path in paths {
        let name = path
            .strip_prefix(&crate_dir)
            .map_err(|_| error("runtime path escaped its crate"))?
            .to_str()
            .ok_or_else(|| error("runtime filename is not UTF-8"))?
            .replace('\\', "/");
        files.push((name, fs::read_to_string(path)?.replace("\r\n", "\n")));
    }
    files.sort_by(|a, b| {
        let native = |name: &str| {
            if cfg!(windows) {
                name.replace('/', "\\")
            } else {
                name.to_owned()
            }
        };
        native(&a.0).encode_utf16().cmp(native(&b.0).encode_utf16())
    });
    let mut hash = Sha256::new();
    for (name, text) in files {
        hash.update(name.as_bytes());
        hash.update(b"\n");
        hash.update(text.as_bytes());
        hash.update(b"\n");
    }
    Ok(format!("{:x}", hash.finalize()))
}

/// Instantiate the actual module with no imports, exercise its owned-buffer
/// ABI, and check app-specific capabilities. Fuel and memory bounds also make
/// verification terminate for damaged or hostile generated artifacts.
pub fn capabilities(binary: &[u8], app: &str) -> io::Result<Value> {
    apps(Some(app))?;
    if binary.is_empty() || binary.len() > MAX_WASM {
        return Err(error("embedded WASM exceeds the verification budget"));
    }
    if !binary.starts_with(b"\0asm\x01\0\0\0") {
        return Err(error("runtime must be a version-1 WASM binary"));
    }
    let mut config = Config::default();
    config.consume_fuel(true);
    let engine = Engine::new(&config);
    let module =
        Module::new(&engine, binary).map_err(|e| error(format!("invalid runtime WASM: {e}")))?;
    if module.imports().next().is_some() {
        return Err(error(
            "embedded runtime must be self-contained with no imports",
        ));
    }
    let limits = StoreLimitsBuilder::new()
        .memory_size(64 * 1024 * 1024)
        .instances(1)
        .memories(1)
        .tables(2)
        .build();
    let mut store = Store::new(&engine, limits);
    store.limiter(|limits: &mut StoreLimits| limits);
    store
        .set_fuel(50_000_000)
        .map_err(|e| error(e.to_string()))?;
    let instance = Linker::new(&engine)
        .instantiate(&mut store, &module)
        .and_then(|instance| instance.start(&mut store))
        .map_err(|e| error(format!("runtime instantiation failed: {e}")))?;
    let memory = instance
        .get_memory(&store, "memory")
        .ok_or_else(|| error("runtime has no exported memory"))?;
    let alloc = instance
        .get_typed_func::<i32, i32>(&store, "bentoo_alloc")
        .map_err(|e| error(e.to_string()))?;
    let dispatch = instance
        .get_typed_func::<(i32, i32), i32>(&store, "bentoo_dispatch")
        .map_err(|e| error(e.to_string()))?;
    let result_len = instance
        .get_typed_func::<(), i32>(&store, "bentoo_result_len")
        .map_err(|e| error(e.to_string()))?;
    let free = instance
        .get_typed_func::<(i32, i32), ()>(&store, "bentoo_free")
        .map_err(|e| error(e.to_string()))?;
    let input = br#"{"op":"capabilities"}"#;
    let ptr = alloc
        .call(&mut store, input.len() as i32)
        .map_err(|e| error(format!("runtime allocation failed: {e}")))?;
    if ptr == 0 {
        return Err(error("runtime allocation returned null"));
    }
    let mut reply_ptr = 0;
    let mut reply_len = 0;
    let response = (|| {
        memory
            .write(&mut store, ptr as u32 as usize, input)
            .map_err(|e| error(e.to_string()))?;
        reply_ptr = dispatch
            .call(&mut store, (ptr, input.len() as i32))
            .map_err(|e| error(format!("runtime dispatch failed: {e}")))?;
        reply_len = result_len
            .call(&mut store, ())
            .map_err(|e| error(e.to_string()))?;
        let len = reply_len as u32 as usize;
        if reply_ptr == 0 || len == 0 || len > MAX_REPLY {
            return Err(error("missing or oversized runtime capabilities"));
        }
        let input_start = ptr as u32 as usize;
        let reply_start = reply_ptr as u32 as usize;
        if reply_start < input_start + input.len() && input_start < reply_start.saturating_add(len)
        {
            return Err(error(
                "runtime reply overlaps the caller-owned input buffer",
            ));
        }
        let mut bytes = vec![0; len];
        memory
            .read(&store, reply_ptr as u32 as usize, &mut bytes)
            .map_err(|e| error(e.to_string()))?;
        let reply: Value = serde_json::from_slice(&bytes)
            .map_err(|e| error(format!("runtime capabilities are not UTF-8 JSON: {e}")))?;
        if reply["ok"] != true
            || reply["protocol"] != 1
            || reply["app"] != app
            || reply["name"] != format!("bentoo/{app}/runtime")
            || !reply["features"]
                .as_array()
                .is_some_and(|features| features.iter().all(Value::is_string))
        {
            return Err(error(format!(
                "wrong app or incompatible capabilities in bentoo/{app} runtime"
            )));
        }
        Ok(reply)
    })();
    let input_freed = free.call(&mut store, (ptr, input.len() as i32));
    let reply_freed = if reply_ptr != 0 && reply_len != 0 {
        free.call(&mut store, (reply_ptr, reply_len))
    } else {
        Ok(())
    };
    let reply = response?;
    input_freed.map_err(|e| error(format!("runtime input free failed: {e}")))?;
    reply_freed.map_err(|e| error(format!("runtime reply free failed: {e}")))?;
    Ok(reply)
}

fn constant<'a>(source: &'a str, name: &str) -> io::Result<&'a str> {
    let prefix = format!("export const {name} = '");
    let mut pieces = source.match_indices(&prefix);
    let (at, _) = pieces
        .next()
        .ok_or_else(|| error(format!("missing embedded runtime constant {name}")))?;
    if pieces.next().is_some() {
        return Err(error(format!("duplicate embedded runtime constant {name}")));
    }
    source[at + prefix.len()..]
        .split_once('\'')
        .map(|(value, _)| value)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| error(format!("invalid embedded runtime constant {name}")))
}

pub fn check_source(root: &Path, app: &str, source: &str) -> io::Result<RuntimeReport> {
    apps(Some(app))?;
    if source.len() > MAX_WASM * 2 {
        return Err(error(
            "embedded runtime source exceeds the verification budget",
        ));
    }
    if constant(source, "APP_ID")? != app {
        return Err(error(format!("wrong app in bentoo/{app} embedded runtime")));
    }
    let binary = STANDARD
        .decode(constant(source, "WASM_BASE64")?)
        .map_err(|e| error(format!("invalid embedded runtime base64: {e}")))?;
    let binary_hash = sha256(&binary);
    let source_hash = source_hash(root, app)?;
    if constant(source, "WASM_SHA256")? != binary_hash
        || constant(source, "SOURCE_SHA256")? != source_hash
    {
        return Err(error(format!(
            "bentoo/{app}: stale embedded runtime; rebuild the app runtime"
        )));
    }
    capabilities(&binary, app)?;
    Ok(RuntimeReport {
        app: app.into(),
        bytes: binary.len(),
        wasm_sha256: binary_hash,
        source_sha256: source_hash,
    })
}

pub fn check(root: &Path, app: Option<&str>) -> io::Result<Vec<RuntimeReport>> {
    apps(app)?
        .into_iter()
        .map(|app| {
            check_source(
                root,
                app,
                &fs::read_to_string(root.join(app).join("src/runtime-bytes.generated.ts"))?,
            )
        })
        .collect()
}

fn rust_flags(root: &Path) -> String {
    let mut flags = env::var("CARGO_ENCODED_RUSTFLAGS").unwrap_or_else(|_| {
        env::var("RUSTFLAGS")
            .unwrap_or_default()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join("\x1f")
    });
    if !flags.is_empty() {
        flags.push('\x1f');
    }
    flags.push_str(&format!("--remap-path-prefix={}=.", root.display()));
    flags
}

/// Build each app crate independently; only that app's validated binary is
/// embedded in its own payload. No combined suite module is produced.
pub fn build(root: &Path, app: Option<&str>) -> io::Result<Vec<RuntimeReport>> {
    let canonical = root.canonicalize()?;
    // Windows canonical paths have a verbatim prefix that rustc's ordinary
    // source paths do not. Keep remap-path-prefix meaningful for both forms.
    let root = PathBuf::from(
        canonical
            .to_str()
            .ok_or_else(|| error("repository path is not UTF-8"))?
            .strip_prefix("\\\\?\\")
            .unwrap_or(canonical.to_str().unwrap()),
    );
    let selected = apps(app)?;
    let target = env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .map(|path| {
            if path.is_absolute() {
                path
            } else {
                root.join(path)
            }
        })
        .unwrap_or_else(|| root.join("runtime/target"));
    let mut reports = Vec::new();
    for app in selected {
        let before = source_hash(&root, app)?;
        let status = Command::new("cargo")
            .args(["build", "--manifest-path"])
            .arg(root.join("runtime/Cargo.toml"))
            .args([
                "--target",
                "wasm32-unknown-unknown",
                "--release",
                "--locked",
                "--package",
                &format!("bentoo-{app}-runtime"),
            ])
            .current_dir(&root)
            .env_remove("RUSTFLAGS")
            .env("CARGO_ENCODED_RUSTFLAGS", rust_flags(&root))
            .status()?;
        if !status.success() {
            return Err(error(format!(
                "cargo failed building bentoo/{app} runtime ({status})"
            )));
        }
        let binary = fs::read(target.join(format!(
            "wasm32-unknown-unknown/release/bentoo_{app}_runtime.wasm"
        )))?;
        capabilities(&binary, app)?;
        let hash = sha256(&binary);
        let source_hash = source_hash(&root, app)?;
        if source_hash != before {
            return Err(error(format!(
                "bentoo/{app} runtime sources changed during compilation"
            )));
        }
        let generated = format!("// Generated by scripts/build-runtime.mjs; do not edit.\n// Only this app WASM is embedded in its signed runtime payload.\nexport const APP_ID = '{app}' as const\nexport const WASM_BASE64 = '{}'\nexport const WASM_SHA256 = '{hash}'\nexport const SOURCE_SHA256 = '{source_hash}'\n", STANDARD.encode(&binary));
        fs::write(
            root.join(app).join("src/runtime-bytes.generated.ts"),
            generated,
        )?;
        reports.push(RuntimeReport {
            app: app.into(),
            bytes: binary.len(),
            wasm_sha256: hash,
            source_sha256: source_hash,
        });
    }
    Ok(reports)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root() -> PathBuf {
        let module = Path::new(file!());
        let module = if module.is_absolute() {
            module.to_path_buf()
        } else {
            Path::new(env!("CARGO_MANIFEST_DIR")).join(module)
        };
        module
            .parent()
            .unwrap()
            .ancestors()
            .nth(3)
            .unwrap()
            .to_path_buf()
    }
    fn embedded(app: &str) -> String {
        fs::read_to_string(root().join(app).join("src/runtime-bytes.generated.ts")).unwrap()
    }

    #[test]
    fn all_eight_committed_binaries_execute_the_real_abi_and_match_source_hashes() {
        let reports = check(&root(), None).unwrap();
        assert_eq!(reports.len(), 8);
        for report in reports {
            assert!(report.bytes > 1000);
            assert_eq!(report.wasm_sha256.len(), 64);
        }
    }

    #[test]
    fn stale_source_hash_and_wrong_app_never_pass_verification() {
        let source = embedded("slides");
        let stale = source.replace(constant(&source, "SOURCE_SHA256").unwrap(), &"0".repeat(64));
        assert!(check_source(&root(), "slides", &stale)
            .unwrap_err()
            .to_string()
            .contains("stale"));
        assert!(check_source(&root(), "dash", &source)
            .unwrap_err()
            .to_string()
            .contains("wrong app"));
        let binary = STANDARD
            .decode(constant(&source, "WASM_BASE64").unwrap())
            .unwrap();
        assert!(capabilities(&binary, "dash")
            .unwrap_err()
            .to_string()
            .contains("wrong app"));
    }

    #[test]
    fn malformed_or_incomplete_abi_and_base64_are_refused() {
        assert!(capabilities(b"not wasm", "slides").is_err());
        assert!(capabilities(b"(module)", "slides").is_err());
        assert!(capabilities(b"\0asm\x01\0\0\0", "slides").is_err());
        let source = embedded("slides");
        let bad = source.replace(constant(&source, "WASM_BASE64").unwrap(), "!!!!");
        assert!(check_source(&root(), "slides", &bad).is_err());
        assert!(check_source(&root(), "../slides", &source).is_err());
    }

    fn leb(mut value: u32) -> Vec<u8> {
        let mut out = Vec::new();
        loop {
            let byte = (value & 127) as u8;
            value >>= 7;
            out.push(byte | if value != 0 { 128 } else { 0 });
            if value == 0 {
                return out;
            }
        }
    }
    fn section(module: &mut Vec<u8>, kind: u8, bytes: &[u8]) {
        module.push(kind);
        module.extend(leb(bytes.len() as u32));
        module.extend(bytes);
    }
    fn positive_i32(value: u32) -> Vec<u8> {
        let mut bytes = leb(value);
        if bytes.last().unwrap() & 64 != 0 {
            *bytes.last_mut().unwrap() |= 128;
            bytes.push(0);
        }
        bytes
    }
    fn fixture(reply: &[u8], infinite: bool, imported: bool, out_of_bounds: bool) -> Vec<u8> {
        let mut wasm = b"\0asm\x01\0\0\0".to_vec();
        section(
            &mut wasm,
            1,
            &[
                4, 0x60, 1, 0x7f, 1, 0x7f, 0x60, 2, 0x7f, 0x7f, 1, 0x7f, 0x60, 0, 1, 0x7f, 0x60, 2,
                0x7f, 0x7f, 0,
            ],
        );
        if imported {
            section(&mut wasm, 2, &[1, 3, b'e', b'n', b'v', 1, b'x', 0, 3]);
        }
        section(&mut wasm, 3, &[4, 0, 1, 2, 3]);
        section(&mut wasm, 5, &[1, 0, 1]);
        let mut exports = vec![5];
        for (index, name) in [
            "memory",
            "bentoo_alloc",
            "bentoo_dispatch",
            "bentoo_result_len",
            "bentoo_free",
        ]
        .iter()
        .enumerate()
        {
            exports.extend(leb(name.len() as u32));
            exports.extend(name.as_bytes());
            exports.push(if index == 0 { 2 } else { 0 });
            exports.extend(leb(if index == 0 {
                0
            } else {
                (index - 1 + usize::from(imported)) as u32
            }));
        }
        section(&mut wasm, 7, &exports);
        let mut dispatch = vec![0];
        if infinite {
            dispatch.extend([3, 0x40, 0x0c, 0, 0x0b]);
        }
        dispatch.push(0x41);
        dispatch.extend(positive_i32(if out_of_bounds { 65530 } else { 2048 }));
        dispatch.push(0x0b);
        let mut len = vec![0, 0x41];
        len.extend(positive_i32(reply.len() as u32));
        len.push(0x0b);
        let mut code = vec![4];
        for body in [
            vec![0, 0x41, 0x80, 0x08, 0x0b],
            dispatch,
            len,
            vec![0, 0x0b],
        ] {
            code.extend(leb(body.len() as u32));
            code.extend(body);
        }
        section(&mut wasm, 10, &code);
        let mut data = vec![1, 0, 0x41, 0x80, 0x10, 0x0b];
        data.extend(leb(reply.len() as u32));
        data.extend(reply);
        section(&mut wasm, 11, &data);
        wasm
    }

    #[test]
    fn no_imports_bounds_utf8_and_fuel_gates_are_exercised() {
        let reply = br#"{"ok":true,"protocol":1,"app":"slides","name":"bentoo/slides/runtime","features":[]}"#;
        assert!(capabilities(&fixture(reply, false, false, false), "slides").is_ok());
        let mut aliased = fixture(reply, false, false, false);
        let dispatch = aliased
            .windows(5)
            .position(|bytes| bytes == [0, 0x41, 0x80, 0x10, 0x0b])
            .unwrap();
        aliased[dispatch + 3] = 0x08;
        assert!(capabilities(&aliased, "slides")
            .unwrap_err()
            .to_string()
            .contains("overlaps"));
        assert!(capabilities(&fixture(reply, false, true, false), "slides")
            .unwrap_err()
            .to_string()
            .contains("no imports"));
        assert!(capabilities(&fixture(reply, false, false, true), "slides").is_err());
        assert!(
            capabilities(&fixture(&[255], false, false, false), "slides")
                .unwrap_err()
                .to_string()
                .contains("UTF-8 JSON")
        );
        assert!(capabilities(&fixture(reply, true, false, false), "slides")
            .unwrap_err()
            .to_string()
            .contains("fuel"));
    }
}
