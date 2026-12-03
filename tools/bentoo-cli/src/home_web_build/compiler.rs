// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
use super::inputs::{direct, hash, invalid, read, Snapshot};
use crate::{deps::NativeDeps, release_artifacts};
use regex::RegexBuilder;
use serde::Serialize;
use serde_json::Value;
use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
    process::Command,
};
#[derive(Clone, Serialize)]
pub struct CompilerInput {
    pub path: String,
    pub staged_sha256: String,
    pub source_sha256: Option<String>,
}
#[derive(Clone)]
pub struct Bundle {
    pub javascript: String,
    #[cfg(test)]
    pub original_compiler_text: String,
    pub inputs: Vec<CompilerInput>,
    pub entry: String,
    #[cfg(test)]
    pub defines: Value,
}
pub struct Compiler {
    pub repo: PathBuf,
    pub executable: PathBuf,
    pub executable_sha256: String,
    known: BTreeMap<PathBuf, (String, Option<String>)>,
    serial: usize,
    ambient_absent: Vec<PathBuf>,
}
impl Compiler {
    pub fn new(
        snapshot: &Snapshot,
        native: &NativeDeps,
        directory: &Path,
        brand: bool,
    ) -> io::Result<Self> {
        direct(directory)?;
        let repo = directory.join("repo");
        fs::create_dir(&repo)?;
        let staged = snapshot.write_sources(&repo, brand)?;
        let mut known = BTreeMap::new();
        for (path, digest) in staged {
            let rel = path
                .strip_prefix(&repo)
                .map_err(invalid)?
                .to_string_lossy()
                .replace('\\', "/");
            let original = snapshot.files.get(&rel).map(hash);
            known.insert(path.canonicalize()?, (digest, original));
        }
        let bytes = read(&native.esbuild, 64 * 1024 * 1024)?;
        if hash(&bytes) != native.esbuild_sha256 {
            return Err(invalid(
                "installed native compiler bytes differ from its verified source archive",
            ));
        }
        let executable = directory.join(if cfg!(windows) {
            "esbuild.exe"
        } else {
            "esbuild"
        });
        fs::write(&executable, &bytes)?;
        fs::set_permissions(&executable, fs::metadata(&native.esbuild)?.permissions())?;
        let version = Command::new(&executable)
            .arg("--version")
            .env_remove("NODE_OPTIONS")
            .env_remove("NODE_PATH")
            .output()?;
        if !version.status.success() || String::from_utf8_lossy(&version.stdout).trim() != "0.28.1"
        {
            return Err(invalid(
                "home builder requires the reviewed native esbuild 0.28.1",
            ));
        }
        Ok(Self {
            repo,
            executable,
            executable_sha256: native.esbuild_sha256.clone(),
            known,
            serial: 0,
            ambient_absent: super::inputs::absent_ancestors(directory.parent())?,
        })
    }
    pub fn generated(&mut self, name: &str, source: &str) -> io::Result<String> {
        if !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.')
        {
            return Err(invalid("unsafe native home check entry name"));
        }
        let path = self.repo.join(name);
        fs::write(&path, source)?;
        self.known
            .insert(path.canonicalize()?, (hash(source), None));
        Ok(name.into())
    }
    pub fn bundle(&mut self, entry: &str, defines: &Value, esm: bool) -> io::Result<Bundle> {
        self.bundle_mode(entry, defines, esm, true)
    }
    #[cfg(test)]
    pub fn bundle_cli(&mut self, entry: &str, defines: &Value, esm: bool) -> io::Result<Bundle> {
        self.bundle_mode(entry, defines, esm, false)
    }
    fn bundle_mode(
        &mut self,
        entry: &str,
        defines: &Value,
        esm: bool,
        service: bool,
    ) -> io::Result<Bundle> {
        super::inputs::recheck_absent(&self.ambient_absent)?;
        if hash(read(&self.executable, 64 * 1024 * 1024)?) != self.executable_sha256 {
            return Err(invalid(
                "private home compiler bytes changed before execution",
            ));
        }
        self.serial += 1;
        let path = self.repo.join(entry);
        direct(&path)?;
        let output = self
            .repo
            .parent()
            .unwrap()
            .join(format!("bundle-{}.js", self.serial));
        let meta = output.with_extension("meta.json");
        let mut command = Command::new(&self.executable);
        command
            .current_dir(&self.repo)
            .arg(&path)
            .args([
                "--bundle",
                if esm { "--format=esm" } else { "--format=iife" },
                "--minify",
                "--platform=browser",
                "--target=es2022",
                "--log-level=warning",
                "--legal-comments=none",
            ])
            .arg(format!("--outfile={}", output.display()))
            .arg(format!("--metafile={}", meta.display()))
            .env_remove("NODE_OPTIONS")
            .env_remove("NODE_PATH");
        let map = defines
            .as_object()
            .ok_or_else(|| invalid("home compiler definitions must be an object"))?;
        for (key, value) in map {
            if !key.bytes().all(|b| b.is_ascii_uppercase() || b == b'_') {
                return Err(invalid("unsafe home compiler definition key"));
            }
            command.arg(format!(
                "--define:{key}={}",
                release_artifacts::payload_json(value)?
            ));
        }
        let metadata: Value = if service {
            let flags = command
                .get_args()
                .skip(1)
                .map(|s| {
                    let s = s.to_string_lossy().into_owned();
                    if s.starts_with("--metafile=") {
                        "--metafile".into()
                    } else {
                        s
                    }
                })
                .collect();
            let response = super::service::build(&self.executable, &self.repo, &path, flags)?;
            let meta = &response["metafile"];
            if let Some(s) = meta.as_str() {
                serde_json::from_str(s).map_err(invalid)?
            } else if let Some(a) = meta.as_array() {
                let bytes = a
                    .iter()
                    .map(|v| {
                        v.as_u64()
                            .and_then(|n| u8::try_from(n).ok())
                            .ok_or_else(|| invalid("invalid compiler metadata bytes"))
                    })
                    .collect::<io::Result<Vec<_>>>()?;
                serde_json::from_slice(&bytes).map_err(invalid)?
            } else {
                return Err(invalid(format!(
                    "native home compiler returned no metadata; response keys {:?}",
                    response.as_object().map(|o| o.keys().collect::<Vec<_>>())
                )));
            }
        } else {
            let result = command.output()?;
            // Warnings can mean an undeclared/missing ancestor tsconfig, which
            // changes emitted class semantics without appearing in the input graph.
            if !result.status.success() || !result.stderr.is_empty() {
                return Err(invalid(format!(
                    "native home compiler refused {entry}: {}",
                    String::from_utf8_lossy(&result.stderr)
                        .chars()
                        .take(4096)
                        .collect::<String>()
                )));
            }
            serde_json::from_slice(&read(&meta, 16 * 1024 * 1024)?).map_err(invalid)?
        };
        let inputs = metadata["inputs"]
            .as_object()
            .ok_or_else(|| invalid("home compiler supplied no actual input graph"))?;
        if inputs.is_empty() {
            return Err(invalid("home compiler input graph is empty"));
        }
        let mut evidence = vec![];
        for name in inputs.keys() {
            // esbuild materializes object/array --define expressions as
            // synthetic input modules. Bind them to the actual exact define
            // text and metadata byte count; never treat arbitrary virtual
            // paths as trusted source files.
            if let Some(key) = name
                .strip_prefix("<define:")
                .and_then(|s| s.strip_suffix('>'))
            {
                let value = map
                    .get(key)
                    .filter(|v| v.is_object() || v.is_array())
                    .ok_or_else(|| invalid("undeclared synthetic compiler definition"))?;
                let text = release_artifacts::payload_json(value)?;
                if inputs[name]["bytes"].as_u64() != Some(text.len() as u64)
                    || inputs[name]["imports"]
                        .as_array()
                        .is_none_or(|v| !v.is_empty())
                {
                    return Err(invalid(format!("native synthetic compiler definition evidence changed: {name} {} expected {} bytes",inputs[name],text.len())));
                }
                evidence.push(CompilerInput {
                    path: name.clone(),
                    staged_sha256: hash(text),
                    source_sha256: None,
                });
                continue;
            }
            let path = self
                .repo
                .join(name)
                .canonicalize()
                .map_err(|e| invalid(format!("home compiler input graph {name}: {e}")))?;
            direct(&path)?;
            let (expected, original) = self
                .known
                .get(&path)
                .ok_or_else(|| invalid("home compiler consumed an undeclared source"))?;
            let bytes = read(&path, 16 * 1024 * 1024)?;
            if hash(bytes) != *expected {
                return Err(invalid("home staged compiler input changed"));
            }
            evidence.push(CompilerInput {
                path: path
                    .strip_prefix(&self.repo)
                    .map_err(invalid)?
                    .to_string_lossy()
                    .replace('\\', "/"),
                staged_sha256: expected.clone(),
                source_sha256: original.clone(),
            });
        }
        for record in metadata["outputs"]
            .as_object()
            .ok_or_else(|| invalid("home compiler supplied no output graph"))?
            .values()
        {
            if record["imports"].as_array().is_none_or(|v| !v.is_empty()) {
                return Err(invalid(
                    "home single-file compiler output retains an external import",
                ));
            }
        }
        evidence.sort_by(|a, b| a.path.cmp(&b.path));
        super::inputs::recheck_absent(&self.ambient_absent)?;
        let original_compiler_text =
            String::from_utf8(read(&output, 32 * 1024 * 1024)?).map_err(invalid)?;
        let javascript = inline_javascript(&original_compiler_text)?;
        Ok(Bundle {
            javascript,
            #[cfg(test)]
            original_compiler_text,
            inputs: evidence,
            entry: entry.into(),
            #[cfg(test)]
            defines: defines.clone(),
        })
    }
}
pub fn inline_javascript(source: &str) -> io::Result<String> {
    let close = RegexBuilder::new(r"</(script)")
        .case_insensitive(true)
        .unicode(false)
        .build()
        .map_err(invalid)?;
    let opens = RegexBuilder::new(r"<(!--|script)")
        .case_insensitive(true)
        .unicode(false)
        .build()
        .map_err(invalid)?;
    let escaped = close.replace_all(source, r"<\/$1");
    Ok(opens.replace_all(&escaped, r"\x3C$1").trim().to_string())
}
