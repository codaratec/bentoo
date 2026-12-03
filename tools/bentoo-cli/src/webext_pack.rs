// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Complete local WebExtension package validation and reproducible ZIP output.
//! No publication, key discovery, external archiver or JavaScript host.
#[path = "webext_pack/archive.rs"]
mod archive;
#[path = "webext_pack/inputs.rs"]
mod inputs;
#[cfg(test)]
#[path = "webext_pack/oracle.rs"]
mod oracle;
#[cfg(test)]
#[path = "webext_pack/tests.rs"]
mod tests;
#[path = "webext_pack/validate.rs"]
mod validate;
use serde::Serialize;
use serde_json::{json, Value};
use std::{fs, io, io::Write, path::Path};
pub const SOURCE: &str = "scripts/pack-webext.mjs";
pub const SOURCE_PIN: &str = "6380fae80fc4ff758af16f7a909008ff482aa7ad5fa58b916cbc6a6069fcb516";
fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}
fn write_new(path: &Path, bytes: &[u8]) -> io::Result<()> {
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?
        .write_all(bytes)
}
#[derive(Clone, Default)]
pub struct Options {
    pub check: bool,
    pub workspace: Option<String>,
}
#[derive(Serialize)]
pub struct Report {
    pub command: &'static str,
    pub check: bool,
    pub output: Option<String>,
    pub version: Value,
    pub files: Vec<inputs::FileReceipt>,
    pub excluded: Vec<String>,
    pub problems: Vec<String>,
    pub archive: Value,
    pub original_source_sha256: String,
}
pub fn handles(command: &str) -> bool {
    command == "webext-pack"
}
pub fn build(root: &Path, options: &Options) -> io::Result<Report> {
    inputs::direct(root)?;
    if let Some(name) = options.workspace.as_deref() {
        inputs::workspace(name)?;
    }
    if crate::recipe_hash::fingerprint(&root.join("tools/bentoo-cli"))?
        != env!("BENTOO_COMPILED_RECIPE")
    {
        return Err(invalid("native extension packer is stale; rebuild bentoo"));
    }
    let tree = inputs::Tree::capture(root)?;
    let validation = validate::validate(&tree)?;
    tree.recheck()?;
    let mut report = Report {
        command: "webext-pack",
        check: options.check,
        output: None,
        version: validation
            .manifest
            .as_ref()
            .map_or(Value::Null, |m| m["version"].clone()),
        files: validation
            .payload
            .iter()
            .map(|p| tree.receipt(p))
            .collect::<io::Result<_>>()?,
        excluded: validation.excluded,
        problems: validation.problems,
        archive: json!({"compression":"raw-deflate; miniz_oxide level 9","legacyZlibBitParity":false,"deterministic":true,"dosDate":"2000-01-01","scope":"new-owned-cache-only"}),
        original_source_sha256: tree.authority_sha256.clone(),
    };
    if !report.problems.is_empty() {
        return Ok(report);
    }
    if options.check {
        return Ok(report);
    }
    let version = report
        .version
        .as_str()
        .ok_or_else(|| invalid("packaging requires a string version for its output filename"))?;
    if version.is_empty()
        || version.len() > 128
        || version.chars().any(|c| {
            c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
        })
    {
        return Err(invalid(
            "unsafe extension package version in output filename",
        ));
    }
    let entries = validation
        .payload
        .iter()
        .map(|name| Ok((name.as_str(), tree.bytes(name)?)))
        .collect::<io::Result<Vec<_>>>()?;
    let bytes = archive::zip(&entries)?;
    let sha = inputs::hash(&bytes);
    let release = json!({"version":report.version,"url":format!("https://github.com/nyblnet/bento/releases/tag/tray-v{version}"),"sha256":sha});
    let release_bytes = format!(
        "{}\n",
        serde_json::to_string_pretty(&release).map_err(invalid)?
    )
    .into_bytes();
    let parent = inputs::cache(root)?;
    let stage = crate::deck_assets::owned_stage(&parent)?;
    let name = options.workspace.clone().unwrap_or_else(inputs::fresh_name);
    inputs::workspace(&name)?;
    let target = parent.join(name);
    let zip_name = format!("bento-home-{version}.zip");
    write_new(&stage.path.join(&zip_name), &bytes)?;
    write_new(&stage.path.join("tray-release.json"), &release_bytes)?;
    write_new(&stage.path.join(".bentoo-webext-pack.json"), &serde_json::to_vec_pretty(&json!({"format":"bentoo/webext-package/1","source":tree.authority_sha256,"recipe":env!("BENTOO_COMPILED_RECIPE"),"files":report.files,"zip":{"name":zip_name,"bytes":bytes.len(),"sha256":sha},"release":{"bytes":release_bytes.len(),"sha256":inputs::hash(&release_bytes)}})).map_err(invalid)?)?;
    tree.recheck()?;
    stage.owned()?;
    stage.publish(&target)?;
    report.output = Some(target.to_string_lossy().into_owned());
    report.archive["name"] = json!(zip_name);
    report.archive["bytes"] = json!(bytes.len());
    report.archive["sha256"] = json!(sha);
    Ok(report)
}
pub fn run(args: &[String], default_root: &Path) -> io::Result<()> {
    let (mut root, mut options) = (default_root.to_path_buf(), Options::default());
    let mut json_output = false;
    let mut i = 1;
    if args.first().is_none_or(|a| !handles(a)) {
        return Err(invalid("expected webext-pack command"));
    }
    while i < args.len() {
        match args[i].as_str() {
            "--check" => options.check = true,
            "--json" => json_output = true,
            "--root" | "--workspace" => {
                let flag = args[i].clone();
                i += 1;
                let v = args
                    .get(i)
                    .filter(|s| !s.is_empty() && !s.starts_with("--"))
                    .ok_or_else(|| invalid(format!("{flag} needs a value")))?;
                if flag == "--root" {
                    root = v.into()
                } else {
                    options.workspace = Some(v.clone())
                }
            }
            other => return Err(invalid(format!("unknown webext-pack argument: {other}"))),
        }
        i += 1;
    }
    inputs::direct(&root)?;
    let root = root.canonicalize()?;
    let report = build(&root, &options)?;
    if json_output {
        println!(
            "{}",
            serde_json::to_string_pretty(&report).map_err(invalid)?
        )
    } else {
        println!("webext-pack: {} files", report.files.len());
        for p in &report.problems {
            eprintln!("  {p}")
        }
        if report.problems.is_empty() {
            println!(
                "{}",
                report
                    .output
                    .as_deref()
                    .unwrap_or("package is valid (nothing written)")
            )
        }
    }
    if report.problems.is_empty() {
        Ok(())
    } else {
        Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("{} extension package problems", report.problems.len()),
        ))
    }
}
