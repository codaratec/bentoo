// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Local, Node-free construction of home/web's separate library/frame sites.
//! Runtime code and the security scanner remain the original browser modules;
//! native Rust owns actual input snapshots, compiler execution and output.
#[cfg(test)]
#[path = "home_web_build/browser_tests.rs"]
mod browser_tests;
#[path = "home_web_build/build.rs"]
mod build;
#[path = "home_web_build/compiler.rs"]
mod compiler;
#[path = "home_web_build/directory.rs"]
mod directory;
pub use directory::pinned_directory_data;
pub use inputs::InputReceipt as DirectoryInputReceipt;
#[path = "home_web_build/inputs.rs"]
mod inputs;
#[path = "home_web_build/options.rs"]
mod options;
#[cfg(test)]
#[path = "home_web_build/oracle.rs"]
mod oracle;
#[path = "home_web_build/output.rs"]
mod output;
pub use output::FILES;
#[path = "home_web_build/policy.rs"]
mod policy;
#[path = "home_web_build/render.rs"]
mod render;
#[path = "home_web_build/service.rs"]
mod service;
#[cfg(test)]
#[path = "home_web_build/tests.rs"]
mod tests;
pub use options::Options;
use serde::Serialize;
use serde_json::{json, Value};
use std::{collections::BTreeMap, io, path::Path};

/// Execute trusted host code in the existing bounded, capability-authenticated
/// worker. Inputs are data; callers must keep their script construction fixed.
pub(crate) fn bounded_worker(page: &mut crate::browser::Page, script: &str) -> io::Result<Value> {
    policy::execute(page, script)
}
#[derive(Serialize)]
pub struct FileReceipt {
    pub path: String,
    pub bytes: usize,
    pub sha256: String,
}
#[derive(Serialize)]
pub struct Report {
    pub command: &'static str,
    pub check: bool,
    pub output: Option<String>,
    pub settings: Value,
    pub compiler: Value,
    pub inputs: Vec<inputs::InputReceipt>,
    pub external_inputs: Vec<build::ExternalInput>,
    pub files: Vec<FileReceipt>,
    pub publication: Value,
}
/// Compile in an owned temporary directory. Publication is a separate guarded
/// operation; --check validates all original source rules and signatures but
/// returns no artifact tree and never repairs an absent dependency cache.
pub struct Artifacts {
    pub report: Report,
    pub files: BTreeMap<String, Vec<u8>>,
}
pub fn compile(root: &Path, options: &Options) -> io::Result<Artifacts> {
    check_recipe(root)?;
    let mut prepared = build::Prepared::new(root, options, true)?;
    let mut settings = serde_json::Map::new();
    for key in [
        "libraryOrigin",
        "frameOrigin",
        "releaseBase",
        "dev",
        "testKey",
        "saveCap",
        "identity",
        "identityPort",
        "directoryKeySource",
        "live",
        "syncOrigins",
    ] {
        settings.insert(key.into(), prepared.model[key].clone());
    }
    let inputs = prepared.snapshot.receipts();
    let external_inputs = prepared.external_receipts();
    let mut report = Report {
        command: "home-web-build",
        check: options.check,
        output: None,
        settings: Value::Object(settings),
        compiler: json!({"version":"0.28.1","sha256":prepared.compiler.executable_sha256,"transport":"native-go-service","recipe":env!("BENTOO_COMPILED_RECIPE"),"bundles":[]}),
        inputs,
        external_inputs,
        files: vec![],
        publication: json!({"scope":"owned-cache-only","mode":null,"wholeTreeAtomic":false}),
    };
    let files = if options.check {
        BTreeMap::new()
    } else {
        let output = prepared.render(true)?;
        report.settings = output.info;
        report.compiler["bundles"]=json!(output.bundles.iter().map(|b|json!({"entry":b.entry,"bytes":b.javascript.len(),"sha256":inputs::hash(&b.javascript),"inputs":b.inputs})).collect::<Vec<_>>());
        output.files
    };
    prepared.recheck()?;
    report.files = files
        .iter()
        .map(|(path, b)| FileReceipt {
            path: path.clone(),
            bytes: b.len(),
            sha256: inputs::hash(b),
        })
        .collect();
    Ok(Artifacts { report, files })
}
/// Default output is a new workspace. Explicit --out is confined to this
/// tool's owned cache and may rebuild the same tree through its guarded journal.
pub fn build(root: &Path, options: &Options) -> io::Result<Report> {
    let mut artifacts = compile(root, options)?;
    if options.check {
        artifacts.report.output =
            output::check_target(root, options.out.as_deref(), options.workspace.as_deref())?
                .map(|p| p.to_string_lossy().into_owned());
        artifacts.report.publication["mode"] = json!("read-only-check");
    } else {
        let receipts = serde_json::to_value(&artifacts.report).map_err(inputs::invalid)?;
        let (path, was_existing) = output::publish_with_mode(
            root,
            options.out.as_deref(),
            options.workspace.as_deref(),
            &artifacts.files,
            &receipts,
        )?;
        artifacts.report.output = Some(path.to_string_lossy().into_owned());
        artifacts.report.publication["mode"] = json!(if was_existing {
            if cfg!(windows) {
                "windows-pinned-in-place/1"
            } else if cfg!(target_os = "linux") {
                "linux-retaining-exchange/1"
            } else {
                "fresh-directory-no-replace"
            }
        } else {
            "fresh-directory-no-replace"
        });
        artifacts.report.publication["recovery"]=json!("process-interruption-only; partial or foreign bytes retain evidence and refuse automatic recovery");
        artifacts.report.publication["writerProtection"]=json!("ordinary file writes and rename sharing; pre-existing writable memory mappings are outside this protection");
        artifacts.report.publication["archiveLimit"] =
            json!({"generations":128,"bytes":512*1024*1024});
    }
    Ok(artifacts.report)
}
pub fn run(args: &[String], default_root: &Path) -> io::Result<()> {
    let (root, options) = Options::parse(args, default_root)?;
    let report = build(&root, &options)?;
    if args.iter().any(|a| a == "--json") {
        println!(
            "{}",
            serde_json::to_string_pretty(&report).map_err(inputs::invalid)?
        )
    } else if report.check {
        println!("home-web-build: original checks passed; artifact tree unchanged")
    } else {
        println!(
            "home-web-build: {} (10 files; {})",
            report.output.as_deref().unwrap_or(""),
            report.publication["mode"].as_str().unwrap_or("owned-cache")
        );
    }
    Ok(())
}
pub fn handles(command: &str) -> bool {
    command == "home-web-build"
}
pub fn check_recipe(root: &Path) -> io::Result<()> {
    if crate::recipe_hash::fingerprint(&root.join("tools/bentoo-cli"))?
        != env!("BENTOO_COMPILED_RECIPE")
    {
        return Err(inputs::invalid(
            "native home builder executable is stale; rebuild bentoo",
        ));
    }
    Ok(())
}
