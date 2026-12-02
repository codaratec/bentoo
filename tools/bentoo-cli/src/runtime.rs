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

/// A bounded, persistent owned-buffer ABI host. A successful error reply is
/// ordinary protocol data and leaves the same instance/history available. A
/// WASM trap poisons the host: executing a half-unwound Rust instance again
/// would falsely claim that its internal borrows/state had been restored.
pub struct RuntimeHost {
    store: Store<StoreLimits>,
    memory: wasmi::Memory,
    alloc_fn: wasmi::TypedFunc<i32, i32>,
    dispatch_fn: wasmi::TypedFunc<(i32, i32), i32>,
    len_fn: wasmi::TypedFunc<(), i32>,
    free_fn: wasmi::TypedFunc<(i32, i32), ()>,
    per_call: u64,
    remaining: u64,
    trapped: bool,
}
impl RuntimeHost {
    pub fn new(binary: &[u8]) -> io::Result<Self> {
        Self::with_fuel(binary, 100_000_000, 25_000_000_000)
    }
    pub fn with_fuel(binary: &[u8], per_call: u64, total: u64) -> io::Result<Self> {
        if per_call == 0 || total == 0 {
            return Err(error("runtime fuel budget must be positive"));
        }
        let mut config = Config::default();
        config.consume_fuel(true);
        let engine = Engine::new(&config);
        let module = validated_module(&engine, binary)?;
        let limits = StoreLimitsBuilder::new()
            .memory_size(64 * 1024 * 1024)
            .instances(1)
            .memories(1)
            .tables(2)
            .build();
        let mut store = Store::new(&engine, limits);
        store.limiter(|limits: &mut StoreLimits| limits);
        let initial = per_call.min(total);
        store.set_fuel(initial).map_err(|e| error(e.to_string()))?;
        let instance = Linker::new(&engine)
            .instantiate(&mut store, &module)
            .and_then(|i| i.start(&mut store))
            .map_err(|e| error(format!("runtime instantiation failed: {e}")))?;
        let left = store.get_fuel().map_err(|e| error(e.to_string()))?;
        Ok(Self {
            memory: instance
                .get_memory(&store, "memory")
                .ok_or_else(|| error("runtime has no exported memory"))?,
            alloc_fn: instance
                .get_typed_func::<i32, i32>(&store, "bentoo_alloc")
                .map_err(|e| error(e.to_string()))?,
            dispatch_fn: instance
                .get_typed_func::<(i32, i32), i32>(&store, "bentoo_dispatch")
                .map_err(|e| error(e.to_string()))?,
            len_fn: instance
                .get_typed_func::<(), i32>(&store, "bentoo_result_len")
                .map_err(|e| error(e.to_string()))?,
            free_fn: instance
                .get_typed_func::<(i32, i32), ()>(&store, "bentoo_free")
                .map_err(|e| error(e.to_string()))?,
            store,
            per_call,
            remaining: total - (initial - left),
            trapped: false,
        })
    }
    fn metered<T>(&mut self, body: impl FnOnce(&mut Self) -> io::Result<T>) -> io::Result<T> {
        if self.trapped {
            return Err(error("runtime instance previously trapped"));
        }
        let allowance = self.per_call.min(self.remaining);
        if allowance == 0 {
            return Err(error("runtime cumulative fuel budget exceeded"));
        }
        self.store
            .set_fuel(allowance)
            .map_err(|e| error(e.to_string()))?;
        let result = body(self);
        let left = self.store.get_fuel().map_err(|e| error(e.to_string()))?;
        self.remaining = self
            .remaining
            .saturating_sub(allowance.saturating_sub(left));
        result
    }
    fn trap(&mut self, e: wasmi::Error) -> io::Error {
        self.trapped = true;
        error(format!("runtime ABI trapped: {e}"))
    }
    fn allocate(&mut self, len: u32) -> io::Result<u32> {
        match self.alloc_fn.call(&mut self.store, len as i32) {
            Ok(p) => Ok(p as u32),
            Err(e) => Err(self.trap(e)),
        }
    }
    fn release(&mut self, ptr: u32, len: u32) -> io::Result<()> {
        match self.free_fn.call(&mut self.store, (ptr as i32, len as i32)) {
            Ok(()) => Ok(()),
            Err(e) => Err(self.trap(e)),
        }
    }
    fn reply(&mut self, ptr: u32, input: Option<(u32, u32)>) -> io::Result<Value> {
        let out = match self.dispatch_fn.call(
            &mut self.store,
            (ptr as i32, input.map_or(0, |(_, n)| n) as i32),
        ) {
            Ok(p) => p as u32,
            Err(e) => return Err(self.trap(e)),
        };
        let length = match self.len_fn.call(&mut self.store, ()) {
            Ok(n) => n as u32,
            Err(e) => return Err(self.trap(e)),
        };
        let response = (|| {
            if out == 0 || length == 0 || length as usize > MAX_REPLY {
                return Err(error("missing or oversized runtime reply"));
            }
            if let Some((p, n)) = input {
                let input_start = u64::from(p);
                let reply_start = u64::from(out);
                if reply_start < input_start + u64::from(n)
                    && input_start < reply_start + u64::from(length)
                {
                    return Err(error(
                        "runtime reply overlaps the caller-owned input buffer",
                    ));
                }
            }
            let data = self.read(out, length)?;
            serde_json::from_slice(&data)
                .map_err(|e| error(format!("runtime reply is not UTF-8 JSON: {e}")))
        })();
        if out != 0 && length != 0 {
            let released = self.release(out, length);
            if response.is_ok() {
                released?
            }
        }
        response
    }
    pub fn send(&mut self, request: &Value) -> io::Result<Value> {
        self.send_bytes(&serde_json::to_vec(request)?)
    }
    pub fn send_bytes(&mut self, input: &[u8]) -> io::Result<Value> {
        if input.is_empty() || input.len() > 16 * 1024 * 1024 {
            return Err(error("runtime request exceeds host input budget"));
        }
        self.metered(|host| {
            let ptr = host.allocate(input.len() as u32)?;
            if ptr == 0 {
                return Err(error("runtime allocation returned null"));
            }
            let response = (|| {
                host.write(ptr, input)?;
                let result = host.reply(ptr, Some((ptr, input.len() as u32)))?;
                if host.read(ptr, input.len() as u32)? != input {
                    return Err(error("dispatch changed caller-owned input"));
                }
                Ok(result)
            })();
            if host.trapped {
                return response;
            }
            let released = host.release(ptr, input.len() as u32);
            let result = response?;
            released?;
            Ok(result)
        })
    }
    pub fn alloc(&mut self, len: u32) -> io::Result<u32> {
        self.metered(|host| host.allocate(len))
    }
    pub fn free(&mut self, ptr: u32, len: u32) -> io::Result<()> {
        self.metered(|host| host.release(ptr, len))
    }
    pub fn dispatch_buffer(&mut self, ptr: u32, len: u32) -> io::Result<Value> {
        self.metered(|host| host.reply(ptr, Some((ptr, len))))
    }
    pub fn write(&mut self, ptr: u32, data: &[u8]) -> io::Result<()> {
        self.memory
            .write(&mut self.store, ptr as usize, data)
            .map_err(|e| error(e.to_string()))
    }
    pub fn read(&self, ptr: u32, len: u32) -> io::Result<Vec<u8>> {
        if len as usize > 16 * 1024 * 1024 {
            return Err(error("runtime memory read exceeds host budget"));
        }
        let mut bytes = vec![0; len as usize];
        self.memory
            .read(&self.store, ptr as usize, &mut bytes)
            .map_err(|e| error(e.to_string()))?;
        Ok(bytes)
    }
    pub fn remaining_fuel(&self) -> u64 {
        self.remaining
    }
}
fn validated_module(engine: &Engine, binary: &[u8]) -> io::Result<Module> {
    if binary.is_empty() || binary.len() > MAX_WASM {
        return Err(error("embedded WASM exceeds the verification budget"));
    }
    if !binary.starts_with(b"\0asm\x01\0\0\0") {
        return Err(error("runtime must be a version-1 WASM binary"));
    }
    let module =
        Module::new(engine, binary).map_err(|e| error(format!("invalid runtime WASM: {e}")))?;
    if module.imports().next().is_some() {
        return Err(error(
            "embedded runtime must be self-contained with no imports",
        ));
    }
    Ok(module)
}
/// Check capabilities using the same real, bounded persistent ABI host as the
/// native runtime regression runner. Existing validator limits remain intact.
pub fn capabilities(binary: &[u8], app: &str) -> io::Result<Value> {
    apps(Some(app))?;
    let mut host = RuntimeHost::with_fuel(binary, 50_000_000, 50_000_000)?;
    let reply = host.send(&serde_json::json!({"op":"capabilities"}))?;
    if reply["ok"] != true
        || reply["protocol"] != 1
        || reply["app"] != app
        || reply["name"] != format!("bentoo/{app}/runtime")
        || !reply["features"]
            .as_array()
            .is_some_and(|f| f.iter().all(Value::is_string))
    {
        return Err(error(format!(
            "wrong app or incompatible capabilities in bentoo/{app} runtime"
        )));
    }
    Ok(reply)
}
#[path = "runtime_tests.rs"]
pub mod tests_runner;

pub fn constant<'a>(source: &'a str, name: &str) -> io::Result<&'a str> {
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

    #[test]
    fn fuel_is_per_operation_and_cumulative_traps_are_not_reused() {
        let reply=br#"{"ok":true,"protocol":1,"app":"slides","name":"bentoo/slides/runtime","features":[]}"#;
        let mut host =
            RuntimeHost::with_fuel(&fixture(reply, false, false, false), 100, 30).unwrap();
        let start = host.remaining_fuel();
        let mut calls = 0;
        loop {
            match host.alloc(0) {
                Ok(_) => calls += 1,
                Err(e) => {
                    assert!(e.to_string().contains("fuel"));
                    break;
                }
            }
            if calls > 100 {
                panic!("cumulative fuel was silently replenished")
            }
        }
        assert!(calls > 1);
        assert!(host.remaining_fuel() < start);
        let mut infinite =
            RuntimeHost::with_fuel(&fixture(reply, true, false, false), 1000, 10000).unwrap();
        assert!(infinite
            .send(&serde_json::json!({"op":"capabilities"}))
            .unwrap_err()
            .to_string()
            .contains("fuel"));
        assert!(infinite
            .alloc(1)
            .unwrap_err()
            .to_string()
            .contains("previously trapped"));
    }
}
