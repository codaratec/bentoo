// SPDX-License-Identifier: MIT
//! Explicit, best-effort guestbook re-shelling. No key or origin discovery.
mod document;
mod options;
mod source;
#[cfg(test)]
mod tests;
mod transport;

use serde::Serialize;
use serde_json::{json, Value};
use std::{io, path::Path};

const SHELL_LIMIT: usize = 16 << 20;
const REPLY_LIMIT: usize = 1 << 20;
fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}
fn hash(bytes: impl AsRef<[u8]>) -> String {
    crate::build_receipt::hash(bytes.as_ref())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
enum Outcome {
    AlreadyCurrent,
    DryRun,
    Seeded,
    Skipped,
    Unknown,
    Refused,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Report {
    command: &'static str,
    outcome: Outcome,
    operation_complete: bool,
    dry_run: bool,
    put_attempted: bool,
    seed_acknowledged: bool,
    fresh_app_hash: Option<String>,
    current_app_hash: Option<String>,
    get_status: Option<u16>,
    put_status: Option<u16>,
    current_bytes: usize,
    reshelled_bytes: usize,
    response_bytes: usize,
    warning: Option<&'static str>,
    sources: Vec<source::Receipt>,
    limits: Value,
    release_eligible: bool,
}
impl Report {
    fn new(dry: bool, sources: Vec<source::Receipt>) -> Self {
        Self {
            command: "guestbook-reseed",
            outcome: Outcome::Skipped,
            operation_complete: false,
            dry_run: dry,
            put_attempted: false,
            seed_acknowledged: false,
            fresh_app_hash: None,
            current_app_hash: None,
            get_status: None,
            put_status: None,
            current_bytes: 0,
            reshelled_bytes: 0,
            response_bytes: 0,
            warning: None,
            sources,
            limits: json!({"shellBytes":SHELL_LIMIT,"currentBytes":SHELL_LIMIT,"replyBytes":REPLY_LIMIT,"requestSeconds":30,"connectSeconds":10,"redirects":20,"redirectScope":"same-origin; GET public guestbook only; PUT seed only; no query/credentials","jsonAdmission":"bounded representable JSON; complete document preserved under ECMAScript JSON.stringify","spliceAdmission":"original replacement-string semantics; document-changing dollar substitutions refused","networkWrite":"explicit authenticated PUT seed; no retries, roll, owner, snapshot or kill","bestEffort":"legacy operational skips exit 0; inspect outcome and operationComplete"}),
            release_eligible: false,
        }
    }
    fn skipped(&mut self, warning: &'static str) {
        self.outcome = if self.put_attempted {
            Outcome::Unknown
        } else {
            Outcome::Skipped
        };
        self.warning = Some(warning);
    }
}
struct Failure {
    report: Box<Report>,
    message: &'static str,
}
type Result<T> = std::result::Result<T, Failure>;
type BeforePut<'a> = dyn FnMut() -> io::Result<()> + 'a;
#[derive(Default)]
struct Hooks<'a> {
    before_put: Option<&'a mut BeforePut<'a>>,
}

fn execute(root: &Path, options: &options::Options, hooks: &mut Hooks<'_>) -> Result<Report> {
    let sources = source::Authorities::capture(root).map_err(|_| {
        let mut report = Report::new(options.dry, vec![]);
        report.outcome = Outcome::Refused;
        Failure {
            report: Box::new(report),
            message: "guestbook reseed original authorities are missing or changed",
        }
    })?;
    let mut report = Report::new(options.dry, sources.receipts());
    // Metadata/identity admission happens before either explicit input is read.
    // Missing input is the original best-effort skip; unsafe objects are errors.
    let inputs = match source::Inputs::capture(&options.shell, &options.key) {
        Ok(Some(value)) => value,
        Ok(None) => {
            report.skipped("explicit fresh shell or admin-key file is missing");
            return Ok(report);
        }
        Err(_) => {
            report.outcome = Outcome::Refused;
            return Err(Failure {
                report: Box::new(report),
                message: "explicit shell/key input admission refused (direct distinct bounded files required)",
            });
        }
    };
    if inputs.key_empty() {
        report.skipped("explicit admin-key file is empty");
        return Ok(report);
    }
    let fresh = inputs.shell();
    let Some(fresh_hash) = document::app_hash(fresh) else {
        report.skipped("explicit fresh shell carries no runtime payload blocks");
        return Ok(report);
    };
    report.fresh_app_hash = Some(fresh_hash.clone());
    let operation = (|| -> io::Result<()> {
        document::gate(root, fresh)?;
        inputs.verify()?;
        sources.verify()?;
        let client = transport::Client::new(&options.base, inputs.header()?)?;
        let current = match client.get() {
            Ok(value) => value,
            Err(_) => {
                report.skipped("daemon GET transport, redirect, timeout or response budget failed");
                return Ok(());
            }
        };
        report.get_status = Some(current.status);
        report.current_bytes = current.body.len();
        if !(200..300).contains(&current.status) {
            report.skipped("daemon GET returned a non-success HTTP status");
            return Ok(());
        }
        let current_text = document::response_text(&current.body);
        let current_hash = document::app_hash(&current_text);
        report.current_app_hash = current_hash.clone();
        if current_hash.as_ref() == Some(&fresh_hash) {
            inputs.verify()?;
            sources.verify()?;
            report.outcome = Outcome::AlreadyCurrent;
            report.operation_complete = true;
            return Ok(());
        }
        let doc = match document::extract(&current_text) {
            Ok(value) => value,
            Err(_) => {
                report.skipped("daemon current deck has no admitted document JSON block");
                return Ok(());
            }
        };
        let reshelled = document::splice_original(fresh, &doc)?;
        if !document::diagnostic_fields_admitted(&doc) {
            report.skipped(
                "daemon document diagnostic fields fail the original re-seed flow; no seed sent",
            );
            return Ok(());
        }
        // This explicit safety boundary must never silently correct the legacy
        // String.replace dollar semantics, or PUT a changed identity/document.
        document::verify_preserved(fresh, &reshelled, &doc)?;
        document::gate(root, &reshelled)?;
        report.reshelled_bytes = reshelled.len();
        inputs.verify()?;
        sources.verify()?;
        if options.dry {
            report.outcome = Outcome::DryRun;
            report.operation_complete = true;
            return Ok(());
        }
        if let Some(before) = hooks.before_put.as_mut() {
            before()?;
        }
        inputs.verify()?;
        sources.verify()?;
        report.put_attempted = true;
        let response = match client.put(reshelled) {
            Ok(value) => value,
            Err(_) => {
                report.skipped(
                    "seed PUT failed or its acknowledgement is unknown; no automatic retry",
                );
                return Ok(());
            }
        };
        report.put_status = Some(response.status);
        report.response_bytes = response.body.len();
        if !(200..300).contains(&response.status) {
            report.skipped("seed PUT returned a non-success HTTP status; body withheld");
            return Ok(());
        }
        report.outcome = Outcome::Seeded;
        report.seed_acknowledged = true;
        report.operation_complete = true;
        sources.verify()?;
        inputs.verify()?;
        Ok(())
    })();
    match operation {
        Ok(()) => Ok(report),
        Err(_) => {
            report.outcome = if report.put_attempted {
                Outcome::Unknown
            } else {
                Outcome::Refused
            };
            report.operation_complete = false;
            Err(Failure {
                report: Box::new(report),
                message: "guestbook reseed safety/source/input/splice guard refused; no document or credential details disclosed",
            })
        }
    }
}

pub fn handles(command: &str) -> bool {
    command == "guestbook-reseed"
}
pub fn run(args: &[String], default_root: &Path) -> io::Result<()> {
    let options = options::Options::parse(args, default_root)?;
    crate::guestbook::check_recipe(&options.root)?;
    let result = execute(&options.root, &options, &mut Hooks::default());
    let report = match &result {
        Ok(report) => report,
        Err(failure) => &failure.report,
    };
    if options.json {
        println!("{}", serde_json::to_string_pretty(report).map_err(invalid)?);
    } else {
        println!(
            "guestbook reseed: {:?}; complete={}; dry={}; PUT attempted={}; seed acknowledged={}",
            report.outcome,
            report.operation_complete,
            report.dry_run,
            report.put_attempted,
            report.seed_acknowledged
        );
        if let Some(warning) = report.warning {
            eprintln!("guestbook re-seed skipped: {warning}");
        }
    }
    result
        .map(|_| ())
        .map_err(|failure| invalid(failure.message))
}
