// SPDX-License-Identifier: MIT
//! Explicit authenticated archive backup. No production defaults or live reseed.
mod options;
mod source;
mod store;
#[cfg(test)]
mod tests;
mod transport;

use serde::Serialize;
use serde_json::{json, Value};
use std::{collections::BTreeMap, io, path::Path};

const BODY_LIMIT: usize = 16 << 20;
const BATCH_LIMIT: usize = 128 << 20;
const KEY_LIMIT: usize = 4096;
fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}
fn hash(bytes: impl AsRef<[u8]>) -> String {
    crate::build_receipt::hash(bytes.as_ref())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Report {
    command: &'static str,
    operation_complete: bool,
    all_available_mirrored: bool,
    existing_bytes_verified: bool,
    daemon_archives: usize,
    pulled: usize,
    skipped_existing: usize,
    total_archive_files: usize,
    downloads: Vec<Value>,
    http_skipped: Vec<Value>,
    local_write_uncertain: bool,
    error: Option<String>,
    sources: Vec<source::Receipt>,
    limits: Value,
    pagination: &'static str,
    release_eligible: bool,
}
impl Report {
    fn new(sources: Vec<source::Receipt>) -> Self {
        Self {
            command: "guestbook-archive-pull",
            operation_complete: false,
            all_available_mirrored: false,
            existing_bytes_verified: false,
            daemon_archives: 0,
            pulled: 0,
            skipped_existing: 0,
            total_archive_files: 0,
            downloads: vec![],
            http_skipped: vec![],
            local_write_uncertain: false,
            error: None,
            sources,
            limits: json!({"statusBytes":1<<20,"archiveBytes":BODY_LIMIT,"batchBytes":BATCH_LIMIT,"keys":KEY_LIMIT,"requestSeconds":30,"redirects":20,"redirectScope":"same-origin status/archive GET only; no owner/seed/roll/kill","filenameAdmission":"portable single ASCII leaf; no URL/path controls","jsonAdmission":"object; archives absent/null/string array; bounded representable JSON","retainedWriter":"16MiB/object;128 generations;512MiB/history"}),
            pagination: "single-status-list;original-source-has-no-pagination",
            release_eligible: false,
        }
    }
}
struct Failure {
    report: Box<Report>,
    message: String,
}
type Result<T> = std::result::Result<T, Failure>;
type BeforeCommit<'a> = dyn FnMut(&Path) -> io::Result<()> + 'a;

#[derive(Default)]
struct Hooks<'a> {
    before_commit: Option<&'a mut BeforeCommit<'a>>,
}

fn execute(root: &Path, options: &options::Options, hooks: &mut Hooks<'_>) -> Result<Report> {
    let sources = source::Authorities::capture(root).map_err(|e| Failure {
        report: Box::new(Report::new(vec![])),
        message: e.to_string(),
    })?;
    let mut report = Report::new(sources.receipts());
    let key = source::AdminKey::read(&options.key).map_err(|_| Failure {
        report: Box::new(Report::new(sources.receipts())),
        message: "cannot read a bounded, nonempty ASCII admin key from the explicit direct file"
            .into(),
    })?;
    let result = (|| -> io::Result<()> {
        let store = store::Store::open(&options.out, &key.path, &key.identity)?;
        report.total_archive_files = store.total()?;
        let client = transport::Client::new(&options.base, key.header()?)?;
        let status = client.get("status", 1 << 20, true)?;
        if !(200..300).contains(&status.status) {
            return Err(invalid(format!(
                "status returned HTTP {} (response body withheld; {} bytes, SHA-256 {})",
                status.status,
                status.body.len(),
                hash(&status.body)
            )));
        }
        let decoded = String::from_utf8_lossy(&status.body);
        let status: Value =
            serde_json::from_str(decoded.strip_prefix('\u{feff}').unwrap_or(&decoded))
                .map_err(|_| invalid("status is not valid admitted JSON"))?;
        let object = status
            .as_object()
            .ok_or_else(|| invalid("status JSON must be an object"))?;
        let keys = match object.get("archives") {
            None | Some(Value::Null) => Vec::new(),
            Some(Value::Array(keys)) if keys.len() <= KEY_LIMIT => keys
                .iter()
                .map(|key| {
                    key.as_str()
                        .map(str::to_owned)
                        .ok_or_else(|| invalid("status archives must contain only string keys"))
                })
                .collect::<io::Result<Vec<_>>>()?,
            _ => return Err(invalid("status archives must be a bounded array or null")),
        };
        report.daemon_archives = keys.len();
        // Validate every path before any archive GET/write. Invalid daemon data
        // is refused, never filtered or treated as a successful empty backup.
        for name in &keys {
            store::local_name(name)?;
            if name.contains(key.token()) {
                return Err(invalid("daemon archive name reflects the admin credential"));
            }
        }
        let mut owned = BTreeMap::<String, (Vec<u8>, crate::native_file_ops::FileIdentity)>::new();
        let mut total = 0usize;
        for name in keys {
            sources.verify()?;
            key.check()?;
            store.check()?;
            let leaf = store::local_name(&name)?;
            store.protect(&leaf, &key.identity)?;
            // Deliberately never update initial_names: the original fetches
            // duplicate new keys again and counts each successful write.
            if store.initial_names.contains(&leaf) {
                report.skipped_existing += 1;
                continue;
            }
            let response = client.get(&name, BODY_LIMIT, false)?;
            if !(200..300).contains(&response.status) {
                report
                    .http_skipped
                    .push(json!({"key":key.redact(&name),"status":response.status}));
                continue;
            }
            total = total
                .checked_add(response.body.len())
                .ok_or_else(|| invalid("archive batch byte overflow"))?;
            if total > BATCH_LIMIT {
                return Err(invalid("archive batch byte budget exceeded"));
            }
            let previous = owned.get(&leaf);
            if let Some((_, expected)) = previous {
                store.require_identity(&leaf, expected)?;
            }
            let target = store.path(&leaf);
            let mut callback = || {
                sources.verify()?;
                key.check()?;
                store.check()?;
                if let Some(hook) = hooks.before_commit.as_mut() {
                    hook(&target)?;
                }
                Ok(())
            };
            let written = store.write(
                store::WriteRequest {
                    root,
                    name: &leaf,
                    bytes: &response.body,
                    prior: previous.map(|(bytes, _)| bytes.as_slice()),
                    backup: options.backup.as_deref(),
                    protected_key: &key.path,
                },
                &mut callback,
            );
            let evidence = match written {
                Ok(evidence) => evidence,
                Err(error) => {
                    report.local_write_uncertain = true;
                    return Err(error);
                }
            };
            let identity = store.identity(&leaf)?;
            report.pulled += 1;
            report.downloads.push(key.redact_value(json!({"key":name,"bytes":response.body.len(),"sha256":hash(&response.body),"evidence":evidence})));
            owned.insert(leaf, (response.body, identity));
            report.total_archive_files = store.total()?;
        }
        sources.verify()?;
        key.check()?;
        store.check()?;
        report.operation_complete = true;
        report.all_available_mirrored = report.http_skipped.is_empty();
        Ok(())
    })();
    match result {
        Ok(()) => Ok(report),
        Err(error) => {
            let message = key.redact(&error.to_string());
            report.error = Some(message.clone());
            Err(Failure {
                report: Box::new(report),
                message,
            })
        }
    }
}

pub fn handles(command: &str) -> bool {
    command == "guestbook-archive-pull"
}
pub fn run(args: &[String], default_root: &Path) -> io::Result<()> {
    let options = options::Options::parse(args, default_root)?;
    crate::deck_assets::check_recipe(&options.root)?;
    let result = execute(&options.root, &options, &mut Hooks::default());
    let (report, failure) = match result {
        Ok(report) => (report, None),
        Err(error) => (*error.report, Some(error.message)),
    };
    if options.json {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        for skipped in &report.http_skipped {
            eprintln!(
                "archive {} returned HTTP {} (skipped)",
                skipped["key"], skipped["status"]
            );
        }
        println!("archive pull: {} new writes · {} on daemon · {} total archive names; all requested archives mirrored: {}", report.pulled, report.daemon_archives, report.total_archive_files, report.all_available_mirrored);
    }
    failure.map_or(Ok(()), |message| Err(invalid(message)))
}
