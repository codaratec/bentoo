// SPDX-License-Identifier: MIT
//! A finite Cargo/Rust configuration admission and retained-input receipt.
//!
//! This does not sandbox dependency build scripts or proc macros. The executor
//! separately binds their locked sources and the actual Cargo/rustc toolchain.
//! Cargo searches its working directory, every ancestor, and CARGO_HOME:
//! https://doc.rust-lang.org/cargo/reference/config.html#hierarchical-structure

use crate::{home_signing::InputSnapshot, native_file_ops::HeldDirectory};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::{OsStr, OsString},
    io,
    path::{Path, PathBuf},
};

const MAX_CONFIG: u64 = 256 * 1024;
const MAX_CONFIGS: usize = 256;
const MAX_KEYS: usize = 256;

fn invalid(message: impl ToString) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message.to_string())
}

fn hash(bytes: impl AsRef<[u8]>) -> String {
    format!("{:x}", Sha256::digest(bytes.as_ref()))
}

#[derive(PartialEq, Eq)]
struct Environment {
    // Raw OS values are private: hashes bind them without report/log disclosure.
    values: BTreeMap<String, Vec<u8>>,
}

fn os_bytes(value: &OsStr) -> Vec<u8> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        value.encode_wide().flat_map(u16::to_le_bytes).collect()
    }
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        value.as_bytes().to_vec()
    }
    #[cfg(not(any(windows, unix)))]
    {
        value.to_string_lossy().as_bytes().to_vec()
    }
}

fn same_directory(left: &Path, right: &Path) -> io::Result<bool> {
    let left = crate::native_file_ops::hold_directory(left)?;
    let right = crate::native_file_ops::hold_directory(right)?;
    let same = crate::deck_assets::handle_identity(left.handle())?
        == crate::deck_assets::handle_identity(right.handle())?;
    left.check()?;
    right.check()?;
    Ok(same)
}

fn environment(
    values: impl IntoIterator<Item = (OsString, OsString)>,
    cargo_home: &Path,
) -> io::Result<Environment> {
    let mut captured = BTreeMap::new();
    for (key, value) in values {
        let spelling = key.to_string_lossy();
        let key = spelling.to_ascii_uppercase();
        if !key.starts_with("CARGO") && !key.starts_with("RUST") {
            continue;
        }
        if !spelling.is_ascii() || captured.contains_key(&key) {
            return Err(invalid("ambiguous Cargo/Rust environment variable name"));
        }
        // Windows environment names are case-insensitive. Unix names are not:
        // folding an inert lowercase spelling into the active uppercase name
        // would let a later real toolchain override retain the same receipt.
        #[cfg(not(windows))]
        if spelling.as_ref() != key {
            return Err(invalid("noncanonical Cargo/Rust environment variable name"));
        }
        let allowed = match key.as_str() {
            "CARGO_HOME" => {
                let path = PathBuf::from(&value);
                path.is_absolute() && same_directory(&path, cargo_home)?
            }
            "CARGO_BUILD_JOBS" => value == OsStr::new("1"),
            "CARGO_PROFILE_DEV_DEBUG" | "CARGO_PROFILE_TEST_DEBUG" => value == OsStr::new("0"),
            // Tool resolution/hash/sysroot is the executor's independent proof.
            // Ordinary diagnostics do not select tests or compiler switches.
            "RUSTUP_HOME" | "RUSTUP_TOOLCHAIN" | "RUST_LOG" | "RUST_BACKTRACE"
            | "RUST_LIB_BACKTRACE" => true,
            _ => false,
        };
        if !allowed {
            // Never include the value: config/env overrides can contain tokens.
            return Err(invalid(format!(
                "unsupported native-test Cargo/Rust environment variable: {key}"
            )));
        }
        captured.insert(key, os_bytes(&value));
    }
    Ok(Environment { values: captured })
}

fn host_triple(host: &str) -> io::Result<()> {
    if host.len() > 128
        || host.split('-').count() < 3
        || host.split('-').any(|part| {
            part.is_empty() || !part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        })
    {
        return Err(invalid("unsupported native-test host triple"));
    }
    Ok(())
}

fn unquoted_comment(line: &str) -> io::Result<&str> {
    let mut quote = None;
    let mut escape = false;
    for (index, ch) in line.char_indices() {
        if escape {
            escape = false;
            continue;
        }
        match (quote, ch) {
            (Some('"'), '\\') => escape = true,
            (Some(expected), actual) if expected == actual => quote = None,
            (None, '"' | '\'') => quote = Some(ch),
            (None, '#') => return Ok(&line[..index]),
            _ => {}
        }
    }
    if quote.is_some() || escape {
        return Err(invalid(
            "unsupported multiline or unterminated Cargo config string",
        ));
    }
    Ok(line)
}

fn string(value: &str) -> io::Result<String> {
    let text = if value.starts_with('\'') && value.ends_with('\'') && value.len() >= 2 {
        let body = &value[1..value.len() - 1];
        if body.contains('\'') {
            return Err(invalid("unsupported Cargo config literal string"));
        }
        body.to_owned()
    } else if value.len() >= 2 && value.starts_with('"') && value.ends_with('"') {
        // Finite common TOML/JSON string subset. Reject JSON-only surrogate
        // escapes and TOML multiline/unicode escapes rather than approximating.
        let mut escaped = false;
        for ch in value[1..value.len() - 1].chars() {
            if escaped {
                if !matches!(ch, '\\' | '"') {
                    return Err(invalid("unsupported Cargo config string escape"));
                }
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            }
        }
        serde_json::from_str::<String>(value).map_err(|_| invalid("invalid Cargo config string"))?
    } else {
        return Err(invalid(
            "Cargo config value is not an admitted plain string",
        ));
    };
    if text.len() > 4096 || text.chars().any(char::is_control) {
        return Err(invalid("unsupported or oversized Cargo config string"));
    }
    Ok(text)
}

fn integer(value: &str, max: u32) -> bool {
    !value.is_empty()
        && value.bytes().all(|b| b.is_ascii_digit())
        && value
            .parse::<u32>()
            .is_ok_and(|number| number <= max && number.to_string() == value)
}

fn boolean(value: &str) -> bool {
    matches!(value, "true" | "false")
}

fn one_of(value: &str, values: &[&str]) -> bool {
    string(value).is_ok_and(|value| values.contains(&value.as_str()))
}

fn section(text: &str, host: &str) -> io::Result<String> {
    match text {
        "build" | "profile.dev" | "profile.release" => Ok(text.into()),
        _ => {
            let target = text
                .strip_prefix("target.")
                .ok_or_else(|| invalid("unsupported Cargo config section"))?;
            let target = if target.starts_with(['\'', '"']) {
                string(target)?
            } else {
                target.to_owned()
            };
            host_triple(&target)?;
            if target == host {
                return Err(invalid("actual host target configuration is not admitted"));
            }
            Ok(format!("target.{target}"))
        }
    }
}

/// This accepts only bounded primitive values with the same meaning in Cargo.
/// Unknown TOML syntax is refused, never skipped or interpreted as an alias.
fn config_keys(bytes: &[u8], host: &str) -> io::Result<Vec<String>> {
    if bytes.len() as u64 > MAX_CONFIG {
        return Err(invalid("Cargo config exceeds its byte bound"));
    }
    let text = std::str::from_utf8(bytes).map_err(|_| invalid("Cargo config is not UTF8"))?;
    if text
        .chars()
        .any(|ch| ch.is_control() && !matches!(ch, '\r' | '\n' | '\t'))
        || text.replace("\r\n", "").contains('\r')
    {
        return Err(invalid("unsupported Cargo config control character"));
    }
    let mut table = None;
    let mut sections = BTreeSet::new();
    let mut keys = BTreeSet::new();
    for raw in text.lines() {
        let line = unquoted_comment(raw)?.trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') {
            let body = line
                .strip_prefix('[')
                .and_then(|value| value.strip_suffix(']'))
                .ok_or_else(|| invalid("unsupported Cargo config table syntax"))?;
            let approved = section(body.trim(), host)?;
            if !sections.insert(approved.clone()) {
                return Err(invalid("duplicate Cargo config table"));
            }
            table = Some(approved);
            continue;
        }
        let table = table
            .as_deref()
            .ok_or_else(|| invalid("root/dotted Cargo config keys are not admitted"))?;
        let (key, value) = line
            .split_once('=')
            .ok_or_else(|| invalid("unsupported Cargo config assignment"))?;
        let key = key.trim();
        let value = value.trim();
        let allowed = match (table, key) {
            ("build", "jobs") => integer(value, 256) && value != "0",
            ("build" | "profile.dev", "incremental") => boolean(value),
            ("profile.dev" | "profile.release", "opt-level") => {
                integer(value, 3) || one_of(value, &["s", "z"])
            }
            ("profile.dev", "debug") => {
                boolean(value)
                    || integer(value, 2)
                    || one_of(
                        value,
                        &[
                            "none",
                            "limited",
                            "full",
                            "line-tables-only",
                            "line-directives-only",
                        ],
                    )
            }
            ("profile.release", "lto") => boolean(value) || one_of(value, &["off", "thin", "fat"]),
            ("profile.release", "codegen-units") => integer(value, 256) && value != "0",
            ("profile.release", "panic") => one_of(value, &["unwind", "abort"]),
            (target, "linker") if target.starts_with("target.") => {
                string(value).is_ok_and(|value| !value.is_empty())
            }
            _ => false,
        };
        if !allowed {
            return Err(invalid("unsupported Cargo config key or primitive value"));
        }
        if keys.len() >= MAX_KEYS || !keys.insert(format!("{table}.{key}")) {
            return Err(invalid("duplicate or excessive Cargo config keys"));
        }
    }
    Ok(keys.into_iter().collect())
}

struct Config {
    path: PathBuf,
    present: bool,
    sha256: Option<String>,
    bytes: usize,
    keys: Vec<String>,
}

pub(super) struct BuildEnvironment {
    host: String,
    cargo_home: PathBuf,
    environment: Environment,
    inputs: InputSnapshot,
    configs: Vec<Config>,
    holds: Vec<HeldDirectory>,
}

impl BuildEnvironment {
    /// `root` is the actual Cargo working directory, not merely manifest parent.
    /// No file or directory is created and credentials are never enumerated/read.
    pub fn capture(root: &Path, cargo_home: &Path, host: &str) -> io::Result<Self> {
        Self::capture_with(root, cargo_home, host, std::env::vars_os())
    }

    fn capture_with(
        root: &Path,
        cargo_home: &Path,
        host: &str,
        values: impl IntoIterator<Item = (OsString, OsString)>,
    ) -> io::Result<Self> {
        host_triple(host)?;
        let root_hold = crate::native_file_ops::hold_directory(root)?;
        let cargo_hold = crate::native_file_ops::hold_directory(cargo_home)?;
        let root = root_hold.path();
        let cargo_home = cargo_hold.path().to_path_buf();
        let environment = environment(values, &cargo_home)?;
        let mut directories: Vec<_> = root.ancestors().map(|path| path.join(".cargo")).collect();
        directories.push(cargo_home.clone());
        let mut seen = BTreeSet::new();
        directories.retain(|path| seen.insert(path.clone()));
        if directories.len() * 2 > MAX_CONFIGS {
            return Err(invalid("Cargo config discovery exceeds directory bound"));
        }
        let mut inputs = InputSnapshot::new();
        let mut configs = Vec::new();
        for directory in directories {
            let mut pair = Vec::new();
            for leaf in ["config", "config.toml"] {
                let path = directory.join(leaf);
                let bytes = crate::home_web_serve::read_verified_file(&path, MAX_CONFIG)?;
                let (sha256, count, keys) = if let Some(bytes) = bytes.as_ref() {
                    let captured = inputs.read(&path, MAX_CONFIG)?;
                    if captured.as_slice() != bytes.as_slice() {
                        return Err(invalid("Cargo config changed while capturing"));
                    }
                    (Some(hash(bytes)), bytes.len(), config_keys(bytes, host)?)
                } else {
                    (None, 0, Vec::new())
                };
                pair.push(Config {
                    path,
                    present: bytes.is_some(),
                    sha256,
                    bytes: count,
                    keys,
                });
            }
            if pair.iter().all(|config| config.present) {
                return Err(invalid("both Cargo config and config.toml exist; ambiguous configuration is not admitted"));
            }
            configs.extend(pair);
        }
        let result = Self {
            host: host.to_owned(),
            cargo_home,
            environment,
            inputs,
            configs,
            holds: vec![root_hold, cargo_hold],
        };
        result.verify_inputs()?;
        Ok(result)
    }

    fn verify_inputs(&self) -> io::Result<()> {
        for hold in &self.holds {
            hold.check()?;
        }
        self.inputs.verify()?;
        for config in &self.configs {
            if !config.present
                && crate::home_web_serve::read_verified_file(&config.path, MAX_CONFIG)?.is_some()
            {
                return Err(invalid("previously missing Cargo configuration appeared"));
            }
        }
        Ok(())
    }

    /// Call before/after compilation and before each list/run phase. In addition
    /// to bytes, all originally missing config paths are checked for appearance.
    pub fn verify(&self) -> io::Result<()> {
        self.verify_with(std::env::vars_os())
    }

    fn verify_with(
        &self,
        values: impl IntoIterator<Item = (OsString, OsString)>,
    ) -> io::Result<()> {
        if environment(values, &self.cargo_home)? != self.environment {
            return Err(invalid("Cargo/Rust environment changed since capture"));
        }
        self.verify_inputs()
    }

    pub fn proof(&self) -> Value {
        let digest =
            hash(serde_json::to_vec(&self.environment.values).expect("byte-map serialization"));
        json!({
            "kind": "native-cargo-environment/1",
            "host": self.host,
            "cargo_home": self.cargo_home,
            "environment_sha256": digest,
            "environment_keys": self.environment.values.keys().collect::<Vec<_>>(),
            "configs": self.configs.iter().map(|config| json!({
                "path": config.path,
                "present": config.present,
                "bytes": config.bytes,
                "sha256": config.sha256,
                "admitted_keys": config.keys,
            })).collect::<Vec<_>>()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        sync::atomic::{AtomicU64, Ordering},
        time::{SystemTime, UNIX_EPOCH},
    };
    const HOST: &str = "x86_64-pc-windows-msvc";
    static NEXT: AtomicU64 = AtomicU64::new(0);

    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "bentoo-cargo-policy-{}-{}-{}",
                std::process::id(),
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap()
                    .as_nanos(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir_all(path.join("root/deep")).unwrap();
            fs::create_dir_all(path.join("cargo-home")).unwrap();
            Self(path)
        }
        fn capture(&self) -> io::Result<BuildEnvironment> {
            BuildEnvironment::capture_with(
                &self.0.join("root/deep"),
                &self.0.join("cargo-home"),
                HOST,
                [],
            )
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn finite_profile_configuration_preserves_known_global_shape() {
        let bytes = br#"[build]
jobs = 24
incremental = true
[target.x86_64-unknown-linux-gnu]
linker = 'opaque-nonhost-linker'
[profile.dev]
opt-level = 0
debug = true
incremental = true
[profile.release]
opt-level = 3
lto = "thin" # trailing comment
codegen-units = 16
panic = "unwind"
"#;
        let keys = config_keys(bytes, HOST).unwrap();
        assert_eq!(keys.len(), 10);
        assert!(keys.contains(&"target.x86_64-unknown-linux-gnu.linker".into()));
        assert!(config_keys(bytes, "x86_64-unknown-linux-gnu").is_err());
        assert!(config_keys(b"[profile.dev]\nopt-level='z'\ndebug='line-tables-only'\nincremental=false\n[profile.release]\nlto=false\ncodegen-units=256\npanic='abort'\n", HOST).is_ok());
    }

    #[test]
    fn unknown_config_execution_redirects_and_unsupported_toml_fail_closed() {
        for text in [
            "[build]\nrustflags=['--cfg','fake']",
            "[build]\nrustc='fake'",
            "[build]\nrustc-wrapper='fake'",
            "[build]\nrustc-workspace-wrapper='fake'",
            "[build]\ntarget='other'",
            "[build]\ntarget-dir='outside'",
            "[build]\nbuild-dir='outside'",
            "[env]\nTOKEN='secret'",
            "[registries.private]\ntoken='secret'",
            "[source.crates-io]\nreplace-with='fake'",
            "include='outside'",
            "[alias]\ntest='!fake'",
            "[target.x86_64-pc-windows-msvc]\nlinker='fake'",
            "[target.'cfg(unix)']\nlinker='fake'",
            "[target.a-b-c]\nrunner='fake'",
            "[target.a-b-c]\nrustflags='fake'",
            "[profile.dev.package.'*']\nopt-level=0",
            "[profile.test]\ndebug=0",
            "[build]\njobs=1\njobs=2",
            "[build]\njobs=1\n[build]\nincremental=true",
            "[build]\n'jobs'=1",
            "[build]\njobs=1_0",
            "[build]\njobs=-1",
            "[build]\njobs=0",
            "[build]\njobs=257",
            "[profile.dev]\ndebug=3",
            "[profile.release]\nlto='fake'",
            "[profile.release]\npanic='fake'",
            "[[build]]\njobs=1",
            "[build]\njobs={ value=1 }",
            "[build]\njobs=1\r",
            "[target.a-b-c]\nlinker=\"a\\nsecret\"",
            "[target.a-b-c]\nlinker=\"unterminated",
            "[target.a-b-c]\nlinker=\"\"\"multiline\"\"\"",
            "[target.a-b-c]\nlinker='a' trailing",
            "[target.a-b-c]\nlinker='a#b'\nunknown='x'",
        ] {
            let error = config_keys(text.as_bytes(), HOST).unwrap_err();
            assert!(!error.to_string().contains("secret"));
        }
        assert!(config_keys(&[0xff], HOST).is_err());
        assert!(config_keys(&vec![b'#'; MAX_CONFIG as usize + 1], HOST).is_err());
        assert!(config_keys(
            b"[target.\"a-b-c\"]\nlinker=\"C:\\\\opaque\\\\compiler.exe\"\n",
            HOST
        )
        .is_ok());
    }

    #[test]
    fn environment_admits_only_exact_operational_values_and_redacts_all_values() {
        let fixture = Fixture::new();
        let home = fixture.0.join("cargo-home");
        let accepted = vec![
            ("CARGO_BUILD_JOBS".into(), "1".into()),
            ("CARGO_PROFILE_DEV_DEBUG".into(), "0".into()),
            ("CARGO_PROFILE_TEST_DEBUG".into(), "0".into()),
            ("RUSTUP_TOOLCHAIN".into(), "not-public-value".into()),
            ("CARGO_HOME".into(), home.as_os_str().into()),
        ];
        let captured =
            BuildEnvironment::capture_with(&fixture.0.join("root"), &home, HOST, accepted).unwrap();
        let report = captured.proof().to_string();
        assert!(!report.contains("not-public-value"));
        assert!(report.contains("CARGO_BUILD_JOBS"));
        for (key, value) in [
            ("RUSTFLAGS", ""),
            ("RUSTDOCFLAGS", "secret"),
            ("RUSTC", "secret"),
            ("RUSTC_BOOTSTRAP", "1"),
            ("RUSTC_WRAPPER", "secret"),
            ("RUST_TEST_THREADS", "1"),
            ("RUST_TEST_NOCAPTURE", "0"),
            ("RUST_TEST_SHUFFLE", "false"),
            ("CARGO_ENCODED_RUSTFLAGS", ""),
            ("CARGO_ENCODED_RUSTDOCFLAGS", ""),
            ("CARGO_BUILD_JOBS", "2"),
            ("CARGO_PROFILE_DEV_DEBUG", "false"),
            ("CARGO_PROFILE_TEST_DEBUG", "1"),
            ("CARGO_BUILD_TARGET", "secret"),
            ("CARGO_TARGET_DIR", "secret"),
            ("CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER", "secret"),
            ("CARGO_ALIAS_TEST", "secret"),
            ("CARGO_REGISTRIES_PRIVATE_TOKEN", "secret"),
            ("CARGO_CONFIG", "secret"),
            ("rustflags", "secret"),
        ] {
            let error = environment([(key.into(), value.into())], &home)
                .err()
                .unwrap();
            assert!(!error.to_string().contains("secret"));
        }
        assert!(environment(
            [("CARGO_HOME".into(), fixture.0.join("root").into_os_string())],
            &home
        )
        .is_err());
        assert!(environment(
            [
                ("RUST_LOG".into(), "one".into()),
                ("rust_log".into(), "two".into())
            ],
            &home
        )
        .is_err());
    }

    #[test]
    fn environment_presence_changes_are_verified_without_process_global_mutation() {
        let fixture = Fixture::new();
        let captured = fixture.capture().unwrap();
        captured.verify_with([]).unwrap();
        assert!(captured
            .verify_with([("CARGO_BUILD_JOBS".into(), "1".into())])
            .is_err());
        assert!(captured
            .verify_with([("RUST_TEST_NOCAPTURE".into(), "0".into())])
            .is_err());
        let with_value = BuildEnvironment::capture_with(
            &fixture.0.join("root"),
            &fixture.0.join("cargo-home"),
            HOST,
            [("RUST_LOG".into(), "private-diagnostic-value".into())],
        )
        .unwrap();
        with_value
            .verify_with([("RUST_LOG".into(), "private-diagnostic-value".into())])
            .unwrap();
        assert!(with_value.verify_with([]).is_err());
        assert!(with_value
            .verify_with([("RUST_LOG".into(), "different-private-value".into())])
            .is_err());
        assert!(!with_value
            .proof()
            .to_string()
            .contains("private-diagnostic-value"));
    }

    #[cfg(not(windows))]
    #[test]
    fn unix_environment_case_never_equates_inert_and_active_toolchain_keys() {
        let fixture = Fixture::new();
        let home = fixture.0.join("cargo-home");
        for key in [
            "rustup_toolchain",
            "Rustup_Toolchain",
            "rust_log",
            "cargo_build_jobs",
        ] {
            assert!(environment([(key.into(), "1".into())], &home).is_err());
        }
        assert!(environment([("RUSTUP_TOOLCHAIN".into(), "1".into())], &home).is_ok());
    }

    #[test]
    fn complete_config_discovery_captures_ancestors_global_and_missing_paths() {
        let fixture = Fixture::new();
        let root_config = fixture.0.join("root/.cargo/config.toml");
        fs::create_dir_all(root_config.parent().unwrap()).unwrap();
        fs::write(&root_config, "[build]\njobs=2\n").unwrap();
        let global_config = fixture.0.join("cargo-home/config.toml");
        fs::write(&global_config, "[profile.dev]\ndebug=0\n").unwrap();
        let captured = fixture.capture().unwrap();
        captured.verify_inputs().unwrap();
        assert!(captured
            .configs
            .iter()
            .any(|input| input.path == root_config && input.present));
        assert!(captured
            .configs
            .iter()
            .any(|input| input.path == global_config && input.present));
        assert!(captured.configs.iter().any(|input| input.path
            == fixture.0.join("root/deep/.cargo/config")
            && !input.present));
        fs::write(&global_config, "[profile.dev]\ndebug=1\n").unwrap();
        assert!(captured.verify_inputs().is_err());
        fs::write(&global_config, "[profile.dev]\ndebug=0\n").unwrap();
        captured.verify_inputs().unwrap();
        fs::create_dir_all(fixture.0.join("root/deep/.cargo")).unwrap();
        fs::write(
            fixture.0.join("root/deep/.cargo/config"),
            "[build]\njobs=1\n",
        )
        .unwrap();
        assert!(captured.verify_inputs().is_err());
    }

    #[test]
    fn dual_config_missing_or_nonregular_sources_are_never_ignored() {
        let fixture = Fixture::new();
        let home = fixture.0.join("cargo-home");
        fs::write(home.join("config"), "[build]\njobs=1\n").unwrap();
        fs::write(home.join("config.toml"), "[build]\njobs=1\n").unwrap();
        assert!(fixture.capture().is_err());
        fs::remove_file(home.join("config")).unwrap();
        let captured = fixture.capture().unwrap();
        fs::remove_file(home.join("config.toml")).unwrap();
        assert!(captured.verify_inputs().is_err());
        fs::create_dir(home.join("config.toml")).unwrap();
        assert!(fixture.capture().is_err());
    }

    #[cfg(unix)]
    #[test]
    fn config_links_and_late_missing_parent_links_are_rejected() {
        use std::os::unix::fs::symlink;
        let fixture = Fixture::new();
        let external = fixture.0.join("external");
        fs::create_dir(&external).unwrap();
        fs::write(external.join("config.toml"), "[build]\njobs=1\n").unwrap();
        let captured = fixture.capture().unwrap();
        symlink(&external, fixture.0.join("root/deep/.cargo")).unwrap();
        assert!(captured.verify_inputs().is_err());
        assert!(fixture.capture().is_err());
        fs::remove_file(fixture.0.join("root/deep/.cargo")).unwrap();
        symlink(
            external.join("config.toml"),
            fixture.0.join("cargo-home/config.toml"),
        )
        .unwrap();
        assert!(fixture.capture().is_err());
    }
}
