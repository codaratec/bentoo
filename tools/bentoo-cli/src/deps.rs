// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Download immutable source archives and native tools. Never execute package scripts.
use base64::{engine::general_purpose::STANDARD, Engine};
use flate2::read::GzDecoder;
use serde_json::{json, Value};
use sha2::{Digest, Sha256, Sha512};
use std::{
    collections::BTreeSet,
    fs,
    io::{self, Read},
    path::{Component, Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

pub struct NativeDeps {
    pub esbuild: PathBuf,
    pub typescript: PathBuf,
    pub modules: PathBuf,
}
fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.to_string())
}
fn json_file(path: &Path) -> io::Result<Value> {
    serde_json::from_slice(&fs::read(path)?).map_err(invalid)
}

pub fn prepare(root: &Path) -> io::Result<NativeDeps> {
    let lock = json_file(&root.join("slides/package-lock.json"))?;
    let packages = lock["packages"]
        .as_object()
        .ok_or_else(|| invalid("package lock has no package map"))?;
    let cache = root.join("tools/bentoo-cli/.cache");
    fs::create_dir_all(&cache)?;
    let mut closure = BTreeSet::new();
    let mut pending = Vec::new();
    for name in ["moveable", "reveal.js", "selecto", "@types/reveal.js"] {
        pending.push(resolve_package(packages, "", name)?);
    }
    while let Some(key) = pending.pop() {
        if !closure.insert(key.clone()) {
            continue;
        }
        let package = &packages[&key];
        if package["hasInstallScript"].as_bool() == Some(true) {
            return Err(invalid(format!(
                "browser source package {key} requires an install script"
            )));
        }
        if let Some(dependencies) = package["dependencies"].as_object() {
            for name in dependencies.keys() {
                pending.push(resolve_package(packages, &key, name)?);
            }
        }
    }
    for key in &closure {
        install(&cache.join(key), &packages[key])?;
    }
    let platform = platform()?;
    let esbuild_key = format!("node_modules/@esbuild/{platform}");
    let esbuild_spec = packages
        .get(&esbuild_key)
        .ok_or_else(|| invalid(format!("esbuild platform {platform} is not locked")))?;
    let esbuild_dir = cache.join(&esbuild_key);
    install(&esbuild_dir, esbuild_spec)?;
    let tools = json_file(&root.join("tools/bentoo-cli/native-tools.lock.json"))?;
    let ts_name = format!("@typescript/typescript-{platform}");
    let ts_spec = tools["packages"]
        .as_array()
        .and_then(|entries| entries.iter().find(|v| v["name"] == ts_name))
        .ok_or_else(|| invalid("native TypeScript platform is not locked"))?;
    let ts_dir = cache.join("node_modules").join(&ts_name);
    install(&ts_dir, ts_spec)?;
    let esbuild = esbuild_dir.join(if cfg!(windows) {
        "esbuild.exe"
    } else {
        "bin/esbuild"
    });
    let typescript = ts_dir.join(if cfg!(windows) {
        "lib/tsc.exe"
    } else {
        "lib/tsc"
    });
    if !esbuild.is_file() || !typescript.is_file() {
        return Err(invalid(
            "locked native tool package has an unexpected executable layout",
        ));
    }
    println!(
        "native tools: esbuild {}, TypeScript {}; {} locked browser/type source packages",
        esbuild_spec["version"],
        ts_spec["version"],
        closure.len()
    );
    Ok(NativeDeps {
        esbuild,
        typescript,
        modules: cache.join("node_modules"),
    })
}

fn platform() -> io::Result<String> {
    let os = match std::env::consts::OS {
        "windows" => "win32",
        "macos" => "darwin",
        "linux" => "linux",
        _ => {
            return Err(invalid(
                "native tool bootstrap supports Windows, macOS and Linux",
            ))
        }
    };
    let arch = match std::env::consts::ARCH {
        "x86_64" => "x64",
        "aarch64" => "arm64",
        _ => return Err(invalid("native tool bootstrap supports x64 and arm64")),
    };
    Ok(format!("{os}-{arch}"))
}

fn resolve_package(
    packages: &serde_json::Map<String, Value>,
    from: &str,
    name: &str,
) -> io::Result<String> {
    if name.is_empty() || name.contains("..") || name.contains('\\') {
        return Err(invalid("invalid locked package name"));
    }
    let mut parent = from.to_string();
    loop {
        let key = if parent.is_empty() {
            format!("node_modules/{name}")
        } else {
            format!("{parent}/node_modules/{name}")
        };
        if packages.contains_key(&key) {
            return Ok(key);
        }
        if parent.is_empty() {
            return Err(invalid(format!(
                "dependency {name} from {from} has no locked resolution"
            )));
        }
        parent = parent
            .rsplit_once("/node_modules/")
            .map_or(String::new(), |(a, _)| a.to_string());
    }
}

fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn cached(destination: &Path, integrity: &str) -> bool {
    let Ok(marker) = json_file(&destination.join(".bentoo-integrity.json")) else {
        return false;
    };
    if marker["integrity"] != integrity {
        return false;
    }
    let Some(files) = marker["files"].as_object() else {
        return false;
    };
    !files.is_empty()
        && files.iter().all(|(name, hash)| {
            let path = destination.join(name);
            safe_relative(Path::new(name))
                && fs::symlink_metadata(&path)
                    .is_ok_and(|m| m.is_file() && !m.file_type().is_symlink())
                && fs::read(path).is_ok_and(|b| Some(digest(&b).as_str()) == hash.as_str())
        })
}

fn install(destination: &Path, spec: &Value) -> io::Result<()> {
    let integrity = spec["integrity"]
        .as_str()
        .ok_or_else(|| invalid("locked archive lacks integrity"))?;
    if cached(destination, integrity) {
        return Ok(());
    }
    let expected = integrity
        .strip_prefix("sha512-")
        .ok_or_else(|| invalid("archive must have SHA-512 integrity"))?;
    let expected = STANDARD.decode(expected).map_err(invalid)?;
    let url = spec["resolved"]
        .as_str()
        .ok_or_else(|| invalid("locked archive lacks URL"))?;
    if !url.starts_with("https://registry.npmjs.org/") || url.contains('?') || url.contains('#') {
        return Err(invalid(
            "locked archives must use the immutable npm registry HTTPS URL",
        ));
    }
    println!("fetching locked source/native archive: {url}");
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(120))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(invalid)?;
    let response = client
        .get(url)
        .send()
        .map_err(invalid)?
        .error_for_status()
        .map_err(invalid)?;
    let mut bytes = Vec::new();
    response
        .take(64 * 1024 * 1024 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > 64 * 1024 * 1024 || Sha512::digest(&bytes)[..] != expected {
        return Err(invalid("locked archive size or SHA-512 integrity mismatch"));
    }
    let parent = destination
        .parent()
        .ok_or_else(|| invalid("archive destination has no parent"))?;
    fs::create_dir_all(parent)?;
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(invalid)?
        .as_nanos();
    let staging = parent.join(format!(".bentoo-extract-{}-{nonce}", std::process::id()));
    fs::create_dir(&staging)?;
    let result = extract(&bytes, &staging, spec, integrity);
    if result.is_ok() {
        // Both paths are direct, explicitly constructed children of this tool's cache.
        // Never traverse an existing symlink during cleanup.
        if destination.exists() {
            let meta = fs::symlink_metadata(destination)?;
            if meta.file_type().is_symlink() {
                return Err(invalid("refusing to replace linked dependency directory"));
            }
            fs::remove_dir_all(destination)?;
        }
        fs::rename(&staging, destination)?;
    } else {
        fs::remove_dir_all(&staging)?;
    }
    result
}

fn safe_relative(path: &Path) -> bool {
    !path.as_os_str().is_empty()
        && path.components().all(|c| matches!(c, Component::Normal(_)))
        && !path.to_string_lossy().contains(':')
}

fn extract(bytes: &[u8], staging: &Path, spec: &Value, integrity: &str) -> io::Result<()> {
    let mut archive = tar::Archive::new(GzDecoder::new(bytes));
    let mut files = serde_json::Map::new();
    let mut total = 0u64;
    for (index, entry) in archive.entries()?.enumerate() {
        if index > 20_000 {
            return Err(invalid("archive entry budget exceeded"));
        }
        let mut entry = entry?;
        if entry.path_bytes().contains(&b'\\') {
            return Err(invalid("backslash archive paths are forbidden"));
        }
        let path = entry.path()?.to_path_buf();
        if !safe_relative(&path) {
            return Err(invalid("unsafe archive entry path"));
        }
        let relative: PathBuf = path.components().skip(1).collect();
        if relative.as_os_str().is_empty() {
            continue;
        }
        if !safe_relative(&relative) {
            return Err(invalid("unsafe archive package path"));
        }
        let kind = entry.header().entry_type();
        if kind.is_dir() {
            continue;
        }
        if !kind.is_file() {
            return Err(invalid("archive links and special files are forbidden"));
        }
        let length = entry.size();
        total = total
            .checked_add(length)
            .ok_or_else(|| invalid("archive length overflow"))?;
        if length > 96 * 1024 * 1024 || total > 256 * 1024 * 1024 {
            return Err(invalid("expanded archive budget exceeded"));
        }
        let target = staging.join(&relative);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut content = Vec::new();
        entry.read_to_end(&mut content)?;
        let name = relative.to_string_lossy().replace('\\', "/");
        if files
            .insert(name, Value::String(digest(&content)))
            .is_some()
        {
            return Err(invalid("duplicate archive file"));
        }
        fs::write(&target, &content)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(
                &target,
                fs::Permissions::from_mode(entry.header().mode()? & 0o755),
            )?;
        }
    }
    let package = json_file(&staging.join("package.json"))?;
    if package["version"] != spec["version"] {
        return Err(invalid("archive package version differs from lock"));
    }
    if spec.get("name").is_some() && package["name"] != spec["name"] {
        return Err(invalid("archive package name differs from lock"));
    }
    fs::write(
        staging.join(".bentoo-integrity.json"),
        serde_json::to_vec(&json!({ "integrity":integrity, "files":files })).map_err(invalid)?,
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn locked_nested_dependency_resolution() {
        let map =
            json!({"node_modules/a":{},"node_modules/b":{},"node_modules/a/node_modules/b":{}})
                .as_object()
                .unwrap()
                .clone();
        assert_eq!(
            resolve_package(&map, "node_modules/a", "b").unwrap(),
            "node_modules/a/node_modules/b"
        );
        assert_eq!(
            resolve_package(&map, "node_modules/b", "a").unwrap(),
            "node_modules/a"
        );
        assert!(resolve_package(&map, "", "missing").is_err());
    }
    #[test]
    fn archive_paths_cannot_escape() {
        for name in ["../escape", "/absolute", "C:/evil", "package/../evil", ""] {
            assert!(!safe_relative(Path::new(name)), "{name}");
        }
        assert!(safe_relative(Path::new("package/lib/tool.exe")));
    }
    fn fixture(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let gzip = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        let mut builder = tar::Builder::new(gzip);
        for (path, bytes) in entries {
            let mut header = tar::Header::new_gnu();
            header.set_size(bytes.len() as u64);
            header.set_mode(0o644);
            header.set_cksum();
            builder.append_data(&mut header, path, *bytes).unwrap();
        }
        builder.into_inner().unwrap().finish().unwrap()
    }
    #[test]
    fn verified_source_extraction_and_cache_detect_modified_files() {
        let parent = std::env::temp_dir();
        let dir = parent.join(format!(
            "bentoo-native-deps-test-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&dir).unwrap();
        let spec = json!({"name":"fixture","version":"1.0.0"});
        let data = fixture(&[
            (
                "package/package.json",
                br#"{"name":"fixture","version":"1.0.0"}"#,
            ),
            ("package/lib/source.js", b"export const a=1"),
        ]);
        extract(&data, &dir, &spec, "sha512-fixture").unwrap();
        assert!(cached(&dir, "sha512-fixture"));
        assert!(!cached(&dir, "sha512-other"));
        fs::write(dir.join("lib/source.js"), b"changed").unwrap();
        assert!(!cached(&dir, "sha512-fixture"));
        let duplicates = fixture(&[
            ("package/package.json", b"{}"),
            ("package/package.json", b"{}"),
        ]);
        assert!(extract(&duplicates, &dir, &spec, "invalid")
            .unwrap_err()
            .to_string()
            .contains("duplicate"));
        assert_eq!(dir.parent(), Some(parent.as_path()));
        assert!(dir
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("bentoo-native-deps-test-"));
        fs::remove_dir_all(dir).unwrap();
    }
}
