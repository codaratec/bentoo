// SPDX-License-Identifier: MIT
//! Collect unsigned historical release entries from verified, same-commit Git
//! blobs and actual browser saves. No signing, fetching, checkout or publishing.
mod git;
#[cfg(test)]
mod tests;

use crate::{home_signing::InputSnapshot, release_pins};
use serde::Serialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
};

const AUTHORITIES: &[(&str, &str)] = &[
    (
        "scripts/backfill-history.mjs",
        "bd0418a4a96d50247717523cb114fba6e3f952f30b542c37c7a3bff07196fa45",
    ),
    (
        "scripts/sign-payload.mjs",
        "6f2c66d694ed87cd5a4864a5acbb0746db31803bc46784b21976d63d01166104",
    ),
    (
        "scripts/lib/release-pins.mjs",
        "86e0aa0029fcfec8bf3b915a7f13a7c6f16f864d37b1b97387f2ec27b2adc0c9",
    ),
    (
        "scripts/lib/saved-by.mjs",
        "491cae5813e669002459292827aad8f599361b63b6a4d34514baf591f72a4e92",
    ),
];
const JSON_LIMIT: u64 = 16 << 20;
const SHELL_LIMIT: usize = 128 << 20;
fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}
fn sha(bytes: impl AsRef<[u8]>) -> String {
    format!("{:x}", Sha256::digest(bytes.as_ref()))
}
fn js_text(value: Option<&Value>) -> String {
    match value {
        None => "undefined".into(),
        Some(Value::Null) => "null".into(),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Object(_)) => "[object Object]".into(),
        Some(Value::Array(a)) => a
            .iter()
            .map(|v| {
                if v.is_null() {
                    String::new()
                } else {
                    js_text(Some(v))
                }
            })
            .collect::<Vec<_>>()
            .join(","),
        Some(v) => v.to_string(),
    }
}
fn relative(path: &str) -> io::Result<()> {
    if path.len() > 256
        || path.split('/').any(|p| {
            p.is_empty()
                || matches!(p, "." | "..")
                || p.contains(['\\', ':', '\0'])
                || p.chars().any(char::is_control)
        })
    {
        return Err(invalid(
            "release directory must be a bounded relative path of normal components",
        ));
    }
    Ok(())
}
pub struct Options<'a> {
    pub site: &'a Path,
    pub dir: &'a str,
    pub app: &'a str,
    pub reference: &'a str,
    pub public_key: Option<&'a Value>,
}
#[derive(Debug, Serialize)]
pub struct Publication {
    pub commit: String,
    pub manifest: Option<git::BlobReceipt>,
    pub shell: Option<git::BlobReceipt>,
    pub outcome: &'static str,
}
#[derive(Debug, Serialize)]
pub struct Report {
    pub command: &'static str,
    pub unsigned: bool,
    pub published: bool,
    pub release_eligible: bool,
    pub site: PathBuf,
    pub head: String,
    pub verification_key: &'static str,
    pub public_key_sha256: String,
    pub entries: Vec<Value>,
    pub refused: Vec<String>,
    pub unpinnable: Vec<String>,
    pub publications: Vec<Publication>,
}
pub struct Collection {
    pub report: Report,
    snapshot: InputSnapshot,
    repository: git::History,
}
impl std::fmt::Debug for Collection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UnsignedHistoryCollection")
            .field("report", &self.report)
            .finish_non_exhaustive()
    }
}
impl Collection {
    pub fn verify(&self) -> io::Result<()> {
        self.snapshot.verify()?;
        self.repository.verify()
    }
    fn destination(&self, path: &Path) -> io::Result<()> {
        self.snapshot.check_output_destination(path)?;
        self.repository.check_output(path)
    }
}
/// Save bytes, never a guessed remover or a serialization API. Test doubles
/// replace only the browser boundary; native pin derivation/verification stays.
trait Saver {
    fn saved(&mut self, shell: &[u8]) -> io::Result<String>;
}
struct BrowserSaver {
    stage: crate::deck_assets::Stage,
    next: usize,
}
impl BrowserSaver {
    fn new() -> io::Result<Self> {
        Ok(Self {
            stage: crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize()?)?,
            next: 0,
        })
    }
}
impl Saver for BrowserSaver {
    fn saved(&mut self, shell: &[u8]) -> io::Result<String> {
        self.next += 1;
        let path = self
            .stage
            .path
            .join(format!("release-{:05}.html", self.next));
        fs::write(&path, shell)?;
        Ok(crate::pins_browser::saved_by(&path, true)?.html)
    }
}

fn collect(root: &Path, options: &Options<'_>, saver: &mut impl Saver) -> io::Result<Collection> {
    relative(options.dir)?;
    if options.app.is_empty()
        || options.app.len() > 128
        || options.app.chars().any(char::is_control)
    {
        return Err(invalid(
            "release app identity is empty or exceeds its bound",
        ));
    }
    let mut snapshot = InputSnapshot::new();
    for (path, pin) in AUTHORITIES {
        let bytes = snapshot.read(&root.join(path), 1 << 20)?;
        let text = std::str::from_utf8(&bytes).map_err(invalid)?;
        if sha(text.replace("\r\n", "\n")) != *pin {
            return Err(invalid(format!(
                "complete original backfill authority changed: {path}"
            )));
        }
    }
    let public = if let Some(key) = options.public_key {
        if key.get("d").is_some() {
            return Err(invalid(
                "backfill verification requires a public key without private material",
            ));
        }
        key.clone()
    } else {
        snapshot.public_anchor(root)?
    };
    // Validate even an empty history against a real EC point, not just labels.
    crate::site_verify::validate_public_key(&public)?;
    let mut repository = git::History::open(options.site, options.reference)?;
    let path = format!("releases/{}/manifest.json", options.dir);
    let commits = repository.publications(&path)?;
    let mut report = Report {
        command: "history-backfill",
        unsigned: true,
        published: false,
        release_eligible: false,
        site: repository.path().to_path_buf(),
        head: repository.head().into(),
        verification_key: if options.public_key.is_some() {
            "explicit-public-key"
        } else {
            "shipped-updater-public-key"
        },
        public_key_sha256: sha(crate::release_artifacts::payload_json(&public)?),
        entries: vec![],
        refused: vec![],
        unpinnable: vec![],
        publications: vec![],
    };
    let mut pinned = BTreeMap::<String, usize>::new();
    for commit in commits {
        let mut publication = Publication {
            commit: commit.clone(),
            manifest: None,
            shell: None,
            outcome: "refused",
        };
        let manifest = repository.blob(&commit, &path, JSON_LIMIT as usize)?;
        let verified = match manifest {
            None => Err(invalid("manifest missing from the publication commit")),
            Some(blob) => {
                publication.manifest = Some(blob.receipt);
                crate::release_artifacts::verify_envelope(
                    &String::from_utf8_lossy(&blob.bytes),
                    &public,
                )
            }
        };
        let payload = match verified {
            Ok(value) => value,
            Err(e) => {
                report
                    .refused
                    .push(format!("{}: manifest signature ({e})", &commit[..8]));
                report.publications.push(publication);
                continue;
            }
        };
        if payload["app"] != options.app {
            report.refused.push(format!(
                "{}: manifest is for {}",
                &commit[..8],
                js_text(payload.get("app"))
            ));
            report.publications.push(publication);
            continue;
        }
        let version = payload["version"]
            .as_str()
            .filter(|s| s.len() <= 1024)
            .ok_or_else(|| invalid("signed manifest version must be a bounded string"))?
            .to_string();
        if pinned.contains_key(&version)
            || report
                .unpinnable
                .iter()
                .any(|u| u.starts_with(&format!("{version}:")))
        {
            publication.outcome = "duplicate";
            report.publications.push(publication);
            continue;
        }
        let url = payload["url"]
            .as_str()
            .ok_or_else(|| invalid("signed manifest URL is not a string"))?;
        // Deliberately literal: the original uses url.split('/').pop(), with
        // no URL decoding or removal of query/fragment text.
        let filename = url.rsplit('/').next().unwrap_or("");
        relative(filename)?;
        if filename.contains('/') {
            return Err(invalid("signed shell filename has multiple components"));
        }
        let shell_path = format!("releases/{}/{filename}", options.dir);
        let Some(shell) = repository.blob(&commit, &shell_path, SHELL_LIMIT)? else {
            report.refused.push(format!(
                "{version}: no shell {filename} in {}",
                &commit[..8]
            ));
            report.publications.push(publication);
            continue;
        };
        publication.shell = Some(shell.receipt);
        let digest = sha(&shell.bytes);
        if payload["sha256"] != digest {
            report.refused.push(format!(
                "{version}: shell sha256 does not match its signed manifest"
            ));
            report.publications.push(publication);
            continue;
        }
        let html = String::from_utf8_lossy(&shell.bytes);
        let blocks = release_pins::scan_blocks(&html);
        let pinnable = ["bento-rt", "bento-rt-css"].iter().all(|id| {
            blocks
                .iter()
                .filter(|b| b.id.as_deref() == Some(*id))
                .count()
                == 1
        }) && release_pins::executable_scripts(&blocks).len() == 1;
        if !pinnable {
            report
                .unpinnable
                .push(format!("{version}: no compressed runtime blocks"));
            publication.outcome = "unpinnable";
            report.publications.push(publication);
            continue;
        }
        let saved = saver.saved(&shell.bytes)?;
        let pins = release_pins::derive_pins(&html, &saved, true).map_err(invalid)?;
        let problems = release_pins::check_against_pins(&saved, &pins);
        if let Some(problem) = problems.first() {
            report.refused.push(format!(
                "{version}: its own save does not match its pins ({problem})"
            ));
            report.publications.push(publication);
            continue;
        }
        let mut entry = serde_json::Map::new();
        entry.insert("version".into(), json!(version));
        entry.insert("sha256".into(), json!(digest));
        if let Some(at) = payload.get("at") {
            entry.insert("at".into(), at.clone());
        }
        entry.insert("pins".into(), pins.to_json());
        pinned.insert(version, report.entries.len());
        report.entries.push(Value::Object(entry));
        publication.outcome = "pinned";
        report.publications.push(publication);
    }
    let result = Collection {
        report,
        snapshot,
        repository,
    };
    result.verify()?;
    Ok(result)
}

#[derive(Debug)]
pub struct CliError {
    pub exit_code: u8,
    pub message: String,
}
impl From<io::Error> for CliError {
    fn from(e: io::Error) -> Self {
        Self {
            exit_code: 1,
            message: e.to_string(),
        }
    }
}
fn usage(message: impl std::fmt::Display) -> CliError {
    CliError {
        exit_code: 2,
        message: message.to_string(),
    }
}
pub fn handles(command: &str) -> bool {
    command == "history-backfill"
}
pub fn run(args: &[String], default_root: &Path) -> Result<(), CliError> {
    let mut values = BTreeMap::new();
    let mut json_output = false;
    let mut i = 1;
    while i < args.len() {
        let flag = args[i].as_str();
        if flag == "--json" {
            if json_output {
                return Err(usage("repeated --json"));
            }
            json_output = true;
            i += 1;
            continue;
        }
        if !matches!(
            flag,
            "--root"
                | "--site"
                | "--dir"
                | "--app"
                | "--out"
                | "--ref"
                | "--public-key"
                | "--backup-dir"
        ) {
            return Err(usage(format!("unknown history-backfill option {flag}")));
        }
        let value = args
            .get(i + 1)
            .filter(|s| !s.is_empty() && !s.starts_with("--"))
            .ok_or_else(|| usage(format!("{flag} requires a value")))?;
        if values.insert(flag, value.as_str()).is_some() {
            return Err(usage(format!("repeated {flag}")));
        }
        i += 2;
    }
    for required in ["--site", "--dir", "--app", "--out"] {
        if !values.contains_key(required) {
            return Err(usage(format!("history-backfill requires {required}")));
        }
    }
    let absolute = |s: &str| -> io::Result<PathBuf> {
        let p = PathBuf::from(s);
        Ok(if p.is_absolute() {
            p
        } else {
            std::env::current_dir()?.join(p)
        })
    };
    let root = crate::canonical_root(
        values
            .get("--root")
            .map_or(Ok(default_root.to_path_buf()), |s| absolute(s))?,
    )?;
    if crate::recipe_hash::fingerprint(&root.join("tools/bentoo-cli"))?
        != env!("BENTOO_COMPILED_RECIPE")
    {
        return Err(invalid("native history collector is stale; rebuild bentoo").into());
    }
    let public_file = values
        .get("--public-key")
        .map(|s| absolute(s))
        .transpose()?;
    let public_bytes = public_file
        .as_ref()
        .map(|p| {
            crate::home_web_serve::read_verified_file(p, 64 << 10)?
                .ok_or_else(|| invalid("explicit public key missing"))
        })
        .transpose()?;
    let public: Option<Value> = public_bytes
        .as_ref()
        .map(|b| serde_json::from_slice(b).map_err(invalid))
        .transpose()?;
    let site = absolute(values["--site"])?;
    let options = Options {
        site: &site,
        dir: values["--dir"],
        app: values["--app"],
        reference: values.get("--ref").copied().unwrap_or("HEAD"),
        public_key: public.as_ref(),
    };
    let mut saver = BrowserSaver::new()?;
    let mut collection = collect(&root, &options, &mut saver)?;
    if let (Some(path), Some(bytes)) = (public_file, public_bytes) {
        if collection.snapshot.read(&path, 64 << 10)? != bytes {
            return Err(invalid("explicit public key changed during collection").into());
        }
    }
    let out = crate::native_file_ops::normalized_file_path(&absolute(values["--out"])?)?;
    let backup = values
        .get("--backup-dir")
        .map(|s| absolute(s))
        .transpose()?;
    collection.destination(&out)?;
    if let Some(path) = &backup {
        collection.destination(&path.join(".backfill-archive-probe"))?;
    }
    let protected = collection
        .snapshot
        .receipts()
        .into_iter()
        .map(|r| r.path)
        .chain(collection.repository.protected_files())
        .collect::<Vec<_>>();
    // Compare identities before the initial possible-collision read.
    if let Ok((_, target_id)) = crate::native_file_ops::file_identity(&out) {
        for path in &protected {
            if crate::native_file_ops::file_identity(path).is_ok_and(|(_, id)| id == target_id) {
                return Err(invalid("history output aliases a retained input").into());
            }
        }
    }
    let prior = crate::home_web_serve::read_verified_file(&out, JSON_LIMIT)?;
    let bytes = (serde_json::to_string_pretty(&collection.report.entries).map_err(invalid)? + "\n")
        .into_bytes();
    let artifact = crate::artifact_output::write_artifact_unaliased(
        &root,
        &out,
        &bytes,
        prior.as_deref(),
        &protected,
        backup.as_deref(),
        &mut || {
            collection.verify()?;
            collection.destination(&out)?;
            if let Some(path) = &backup {
                collection.destination(&path.join(".backfill-archive-probe"))?;
            }
            Ok(())
        },
    )?;
    if json_output {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({"history":collection.report,"output":artifact}))
                .map_err(invalid)?
        );
    } else {
        println!(
            "{} publications; {} versions pinned; {} unpinnable; {} refused",
            collection.report.publications.len(),
            collection.report.entries.len(),
            collection.report.unpinnable.len(),
            collection.report.refused.len()
        );
        for refusal in &collection.report.refused {
            println!("  REFUSED: {refusal}");
        }
        println!(
            "Unsigned entries: {}; retained evidence: {}",
            artifact.target.display(),
            artifact.archive.display()
        );
    }
    if !collection.report.refused.is_empty() {
        return Err(CliError {
            exit_code: 1,
            message: format!(
                "{} historical publications refused",
                collection.report.refused.len()
            ),
        });
    }
    Ok(())
}
