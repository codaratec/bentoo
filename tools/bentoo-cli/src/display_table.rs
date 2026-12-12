// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Frozen identity display tables, generated directly from pinned Unicode data.
//! No platform Unicode library, Node process, browser or network is used here.
#[cfg(test)]
#[path = "display_table/oracle.rs"]
mod oracle;
#[path = "display_table/render.rs"]
mod render;
#[cfg(test)]
#[path = "display_table/tests.rs"]
mod tests;
#[path = "display_table/ucd.rs"]
mod ucd;
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    io::Write,
    path::{Path, PathBuf},
};
const KERNEL_SOURCE: &str = "scripts/gen-display-table.ts";
const KERNEL_PIN: &str = "146f2c135679a180dc8a17601930fc5356af46e03fffc8e076cfec922667f9e9";
const DESKTOP_SOURCE: &str = "home/desktop/agent/gen-display-table.mjs";
const DESKTOP_PIN: &str = "3b4cca9cce095760377e1a82e267121fd7f5b1040458456fd39d3bf1ad9e62a3";
const DATA: &str = "tools/bentoo-cli/data/unicode17/DerivedGeneralCategory.txt.gz";
const LICENSE: &str = "tools/bentoo-cli/data/unicode17/LICENSE.txt";
const LICENSE_PIN: &str = "e7a93b009565cfce55919a381437ac4db883e9da2126fa28b91d12732bc53d96";
const FIXTURE: &str = "kernel/fixtures/identity-v1.json";
const KERNEL_OUTPUT: &str = "kernel/src/display-table.ts";
const DESKTOP_OUTPUT: &str = "home/desktop/agent/src/display_table.rs";
fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}
fn hash(bytes: impl AsRef<[u8]>) -> String {
    format!("{:x}", Sha256::digest(bytes.as_ref()))
}
#[cfg(test)]
fn text(bytes: &[u8]) -> io::Result<&str> {
    std::str::from_utf8(bytes).map_err(invalid)
}
fn path(root: &Path, relative: &str) -> PathBuf {
    let mut out = root.to_path_buf();
    for part in relative.split('/') {
        out.push(part);
    }
    out
}
fn read(path: &Path) -> io::Result<Option<Vec<u8>>> {
    crate::home_web_serve::read_verified_file(path, 16 << 20)
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    All,
    Kernel,
    Desktop,
}
impl Target {
    fn parse(value: &str) -> io::Result<Self> {
        match value {
            "all" => Ok(Self::All),
            "kernel" => Ok(Self::Kernel),
            "desktop" => Ok(Self::Desktop),
            _ => Err(invalid("--target must be all, kernel or desktop")),
        }
    }
    fn files(self) -> Vec<&'static str> {
        match self {
            Self::All => vec![KERNEL_OUTPUT, DESKTOP_OUTPUT],
            Self::Kernel => vec![KERNEL_OUTPUT],
            Self::Desktop => vec![DESKTOP_OUTPUT],
        }
    }
}
#[derive(Clone, Debug)]
pub enum Mode {
    Check,
    Workspace(String),
    Write(PathBuf),
}
struct Inputs {
    root: PathBuf,
    snapshot: crate::home_signing::InputSnapshot,
    ranges: Vec<(u32, u32)>,
    protected: Vec<PathBuf>,
}
impl Inputs {
    fn capture(root: &Path) -> io::Result<Self> {
        let root = root.canonicalize()?;
        crate::deck_assets::direct(&root)?;
        let mut snapshot = crate::home_signing::InputSnapshot::new();
        let mut protected = Vec::new();
        for (source, pin) in [(KERNEL_SOURCE, KERNEL_PIN), (DESKTOP_SOURCE, DESKTOP_PIN)] {
            let source_path = path(&root, source);
            let source_text = snapshot.text(&source_path, 128 << 10)?;
            if hash(source_text.replace("\r\n", "\n")) != pin {
                return Err(invalid(format!(
                    "complete original display-table generator changed: {source}"
                )));
            }
            protected.push(source_path);
        }
        let packed = snapshot.read(&path(&root, DATA), 128 << 10)?;
        let raw_ucd = ucd::unpack(&packed)?;
        protected.push(path(&root, DATA));
        let license = snapshot.text(&path(&root, LICENSE), 16 << 10)?;
        if hash(license.replace("\r\n", "\n")) != LICENSE_PIN {
            return Err(invalid("pinned Unicode data license changed"));
        }
        protected.push(path(&root, LICENSE));
        let categories = ucd::parse(&raw_ucd)?;
        let ranges = ucd::ranges(&categories);
        let fixture = snapshot.json(&path(&root, FIXTURE), 16 << 20)?;
        let actual = ucd::fixture(&fixture)?;
        if actual != ranges {
            return Err(invalid("identity fixture displayForbidden differs from frozen Unicode 17.0; a format decision is required, not an automatic table rewrite"));
        }
        protected.push(path(&root, FIXTURE));
        snapshot.verify()?;
        Ok(Self {
            root,
            snapshot,
            ranges,
            protected,
        })
    }
    fn verify(&self) -> io::Result<()> {
        self.snapshot.verify()
    }
}
#[derive(Debug, Serialize)]
pub struct FileReport {
    pub target: &'static str,
    pub output_sha256: String,
    pub current_sha256: Option<String>,
    pub stale: bool,
    pub output: Option<PathBuf>,
    pub retained_previous: Option<crate::artifact_output::Report>,
}
#[derive(Debug, Serialize)]
pub struct Report {
    pub command: &'static str,
    pub unicode: &'static str,
    pub check: bool,
    pub stale: bool,
    pub ranges: usize,
    pub codepoints: u32,
    pub ucd_sha256: &'static str,
    pub sources: Value,
    pub files: Vec<FileReport>,
    pub workspace: Option<PathBuf>,
    pub runtime_dependency: &'static str,
    pub hardening: &'static [&'static str],
}
fn body(target: &str, ranges: &[(u32, u32)]) -> io::Result<String> {
    match target {
        KERNEL_OUTPUT => Ok(render::kernel(ranges)),
        DESKTOP_OUTPUT => Ok(render::desktop(ranges)),
        _ => Err(invalid("unknown display table output")),
    }
}
pub fn generate(root: &Path, target: Target, mode: &Mode) -> io::Result<Report> {
    if matches!(target, Target::All) && matches!(mode, Mode::Write(_)) {
        return Err(invalid(
            "--out requires explicit --target kernel or desktop",
        ));
    }
    let inputs = Inputs::capture(root)?;
    let mut files = Vec::new();
    let mut outputs = Vec::new();
    for name in target.files() {
        let output = body(name, &inputs.ranges)?.into_bytes();
        let target_path = match mode {
            Mode::Write(p) => {
                if p.is_absolute() {
                    p.clone()
                } else {
                    path(&inputs.root, &p.to_string_lossy())
                }
            }
            _ => path(&inputs.root, name),
        };
        if matches!(mode, Mode::Write(_))
            && target_path.exists()
            && crate::native_file_ops::file_link_count(&target_path)? != 1
        {
            return Err(invalid(
                "display-table output must have exactly one hard link",
            ));
        }
        if matches!(mode, Mode::Write(_)) {
            for protected in &inputs.protected {
                if crate::home_release::within(&target_path, protected)? {
                    return Err(invalid("display-table output is a protected input"));
                }
            }
        }
        let current = read(&target_path)?;
        files.push(FileReport {
            target: name,
            output_sha256: hash(&output),
            current_sha256: current.as_ref().map(hash),
            stale: current.as_deref() != Some(output.as_slice()),
            output: None,
            retained_previous: None,
        });
        outputs.push((target_path, output, current));
    }
    let mut report = Report {
        command: "display-table",
        unicode: "17.0",
        check: matches!(mode, Mode::Check),
        stale: files.iter().any(|f| f.stale),
        ranges: inputs.ranges.len(),
        codepoints: ucd::POINTS as u32,
        ucd_sha256: ucd::RAW_PIN,
        sources: serde_json::to_value(inputs.snapshot.receipts())?,
        files,
        workspace: None,
        runtime_dependency: "pure Rust; pinned complete Unicode data; no Node/browser/network",
        hardening: &[
            "fixed complete original generator recipes",
            "complete Unicode17 category partition with no overlaps or gaps",
            "identity fixture must agree with official frozen17 policy",
            "no implicit source write; explicit retained single-file output",
        ],
    };
    inputs.verify()?;
    match mode {
        Mode::Check => {}
        Mode::Workspace(name) => {
            if name.is_empty()
                || name.len() > 100
                || !name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
                || !name.as_bytes()[0].is_ascii_alphanumeric()
            {
                return Err(invalid("display-table workspace needs 1–100 ASCII letters, digits, '_' or '-', starting with a letter or digit"));
            }
            let parent = path(&inputs.root, "tools/bentoo-cli/.cache/display-table");
            let held = crate::artifact_output::ensure_directory(&parent)?;
            let stage = crate::deck_assets::owned_stage(held.path())?;
            for (index, (_, bytes, _)) in outputs.iter().enumerate() {
                let filename = Path::new(report.files[index].target).file_name().unwrap();
                let destination = stage.path.join(filename);
                let mut file = fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&destination)?;
                file.write_all(bytes)?;
                file.sync_all()?;
            }
            inputs.verify()?;
            for (destination, _, before) in &outputs {
                if read(destination)?.as_ref() != before.as_ref() {
                    return Err(invalid(
                        "display-table current output changed while generating workspace",
                    ));
                }
            }
            let destination = held.path().join(name);
            report.workspace = Some(destination.clone());
            for file in &mut report.files {
                file.output = Some(destination.join(Path::new(file.target).file_name().unwrap()));
            }
            let mut receipt = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(stage.path.join("receipt.json"))?;
            receipt.write_all(&serde_json::to_vec_pretty(&report)?)?;
            receipt.sync_all()?;
            // Windows directory moves require every output child to be closed.
            // Keep the protected parent guard, but release the completed child
            // before the existing owned no-replace publication operation.
            drop(receipt);
            held.check()?;
            stage.publish(&destination).map_err(|error| {
                io::Error::new(
                    error.kind(),
                    format!("display-table workspace publication: {error}"),
                )
            })?;
            held.check()?;
        }
        Mode::Write(_) => {
            let (destination, bytes, before) = &outputs[0];
            let retained = crate::artifact_output::write_artifact_unaliased(
                &inputs.root,
                destination,
                bytes,
                before.as_deref(),
                &inputs.protected,
                None,
                &mut || inputs.verify(),
            )?;
            report.files[0].output = Some(destination.clone());
            report.files[0].retained_previous = Some(retained);
        }
    }
    inputs.verify()?;
    if !matches!(mode, Mode::Write(_)) {
        for (destination, _, before) in outputs {
            if read(&destination)?.as_ref() != before.as_ref() {
                return Err(invalid("display-table current output changed during check"));
            }
        }
    }
    Ok(report)
}
pub fn handles(command: &str) -> bool {
    command == "display-table"
}
pub fn run(args: &[String], default_root: &Path) -> io::Result<()> {
    if args.first().is_none_or(|a| !handles(a)) {
        return Err(invalid("expected display-table command"));
    }
    let (mut root, mut target, mut mode, mut machine) =
        (default_root.to_path_buf(), Target::All, Mode::Check, false);
    let (mut selected, mut seen_root, mut seen_target) = (false, false, false);
    let mut at = 1;
    while at < args.len() {
        match args[at].as_str() {
            "--json" => {
                if machine {
                    return Err(invalid("repeated --json"));
                }
                machine = true;
            }
            "--check" => {
                if selected {
                    return Err(invalid("choose exactly one display-table mode"));
                }
                selected = true;
                mode = Mode::Check;
            }
            flag @ ("--root" | "--target" | "--workspace" | "--out") => {
                at += 1;
                let value = args
                    .get(at)
                    .filter(|a| !a.is_empty() && !a.starts_with("--"))
                    .ok_or_else(|| invalid("display-table option needs a value"))?;
                match flag {
                    "--root" => {
                        if seen_root {
                            return Err(invalid("repeated --root"));
                        }
                        seen_root = true;
                        root = PathBuf::from(value);
                    }
                    "--target" => {
                        if seen_target {
                            return Err(invalid("repeated --target"));
                        }
                        seen_target = true;
                        target = Target::parse(value)?;
                    }
                    _ => {
                        if selected {
                            return Err(invalid("choose exactly one display-table mode"));
                        }
                        selected = true;
                        mode = if flag == "--workspace" {
                            Mode::Workspace(value.clone())
                        } else {
                            Mode::Write(PathBuf::from(value))
                        };
                    }
                }
            }
            other => return Err(invalid(format!("unknown display-table option {other}"))),
        }
        at += 1;
    }
    let report = generate(&root, target, &mode)?;
    if machine {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        println!(
            "Unicode {} display tables: {} ranges, {}",
            report.unicode,
            report.ranges,
            if report.stale {
                "stale current output"
            } else {
                "current output matches"
            }
        );
        for file in &report.files {
            if let Some(path) = &file.output {
                println!("wrote {}", path.display());
            }
        }
    }
    if report.check && report.stale {
        return Err(invalid("display tables are stale; generate an explicit review workspace before updating the selected output"));
    }
    Ok(())
}
