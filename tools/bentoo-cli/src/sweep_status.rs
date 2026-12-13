// SPDX-License-Identifier: MIT
//! Read-only interpreter for historical Node sweep receipts. It reproduces
//! `scripts/sweep.mjs` result naming, one-line summary and `--status` exit
//! codes, but it never runs a check, writes a receipt, replaces a native
//! receipt, or grants release eligibility. Node receipts remain migration
//! oracles; native proofs continue to live in `check_runner::sweep`.
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    env, fs, io,
    path::{Path, PathBuf},
};

const MAX_RECEIPT: u64 = 32 * 1024 * 1024;
fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message.to_string())
}
const USAGE: &str = "bentoo sweep-status <sha> [--release APP] [--dir PATH] [--status] [--json]\n  Read a historical Node sweep receipt (advisory only; never a release proof).\n  Exit: 0 green, 1 red, 3 no receipt.";

#[derive(Debug, Deserialize)]
struct Failure {
    #[serde(default)]
    label: Option<String>,
    #[serde(default)]
    flaky: bool,
}
#[derive(Debug, Deserialize)]
struct FirstBad {
    #[serde(default)]
    sha: Option<String>,
    #[serde(default)]
    subject: Option<String>,
    #[serde(default)]
    why: Option<String>,
}
#[derive(Debug, Deserialize)]
pub struct Receipt {
    #[serde(default)]
    sha: Option<String>,
    #[serde(default)]
    scope: Option<String>,
    #[serde(default)]
    base: Option<String>,
    #[serde(default)]
    ok: bool,
    #[serde(default)]
    seconds: Option<f64>,
    #[serde(default)]
    counts: BTreeMap<String, f64>,
    #[serde(default)]
    failures: Vec<Failure>,
    #[serde(default, rename = "notRun")]
    not_run: Vec<Value>,
    #[serde(default)]
    logs: Option<String>,
    #[serde(default, rename = "firstBad")]
    first_bad: Option<FirstBad>,
}
impl Receipt {
    fn field(&self) -> Value {
        json!({
            "sha":self.sha,"scope":self.scope,"base":self.base,"ok":self.ok,
            "seconds":self.seconds,"counts":self.counts,
            "failures":self.failures.iter().map(|f|json!({"label":f.label,"flaky":f.flaky})).collect::<Vec<_>>(),
            "notRun":self.not_run,"logs":self.logs,
            "firstBad":self.first_bad.as_ref().map(|first|json!({"sha":first.sha,"subject":first.subject,"why":first.why})),
        })
    }
}
fn sha(value: &str) -> io::Result<()> {
    if !matches!(value.len(), 40 | 64) || !value.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(invalid("sweep-status commit must be a full object ID"));
    }
    Ok(())
}
fn scope(app: Option<&str>) -> io::Result<String> {
    match app {
        None => Ok("all".to_owned()),
        Some(app) if crate::runtime::APPS.contains(&app) => Ok(format!("release-{app}")),
        Some(_) => Err(invalid("unknown release application")),
    }
}
fn result_file(dir: &Path, commit: &str, run_scope: &str) -> PathBuf {
    dir.join(if run_scope == "all" {
        format!("{commit}.json")
    } else {
        format!("{commit}.{run_scope}.json")
    })
}
pub fn default_sweeps_dir() -> io::Result<PathBuf> {
    if let Some(dir) = env::var_os("BENTO_CHECK_CACHE") {
        return Ok(PathBuf::from(dir).join("sweeps"));
    }
    let home = if cfg!(windows) {
        env::var_os("USERPROFILE")
    } else {
        env::var_os("HOME")
    }
    .ok_or_else(|| invalid("sweep-status requires a home directory or BENTO_CHECK_CACHE"))?;
    Ok(PathBuf::from(home)
        .join(".cache")
        .join("bento-check")
        .join("sweeps"))
}
/// Node's `readJson` returns null on any bad receipt; unsafe file shapes are
/// still refused here rather than silently interpreted.
fn read_receipt(dir: &Path, commit: &str, run_scope: &str) -> io::Result<Option<Receipt>> {
    let path = result_file(dir, commit, run_scope);
    let meta = match fs::symlink_metadata(&path) {
        Ok(meta) => meta,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    if meta.file_type().is_symlink() || !meta.is_file() || meta.len() > MAX_RECEIPT {
        return Err(invalid("sweep receipt must be a bounded regular file"));
    }
    Ok(serde_json::from_slice(&fs::read(path)?).ok())
}
fn number(value: f64) -> String {
    if value.fract() == 0.0 && value.abs() < 9_007_199_254_740_992.0 {
        format!("{}", value as i64)
    } else {
        value.to_string()
    }
}
fn short(value: &Option<String>) -> String {
    value
        .as_deref()
        .map(|text| text.chars().take(9).collect::<String>())
        .unwrap_or_else(|| "undefined".to_owned())
}
/// Exact `summaryLine` of `scripts/sweep.mjs:64-74`; `fallback` is only used
/// for the missing-receipt status line, never by the original function.
pub fn summary_line(receipt: Option<&Receipt>, fallback: &str) -> String {
    let Some(receipt) = receipt else {
        return format!(
            "sweep {}: none yet",
            fallback.chars().take(9).collect::<String>()
        );
    };
    let head = match receipt.scope.as_deref() {
        Some(scope) if scope != "all" => format!(
            "release check ({} since {}) {}",
            scope.chars().skip(8).collect::<String>(),
            receipt.base.as_deref().unwrap_or("undefined"),
            short(&receipt.sha)
        ),
        _ => format!("sweep {}", short(&receipt.sha)),
    };
    let took = receipt
        .seconds
        .map(|seconds| format!(", {} min", (seconds / 60.0).round() as i64))
        .unwrap_or_default();
    let count = |key: &str| receipt.counts.get(key).copied().unwrap_or(0.0);
    let skip = if count("SKIP") != 0.0 {
        format!(", {} skipped", number(count("SKIP")))
    } else {
        String::new()
    };
    let not_here = if count("not here") != 0.0 {
        format!(", {} not here", number(count("not here")))
    } else {
        String::new()
    };
    let not_run = if !receipt.not_run.is_empty() {
        format!(
            "; NOT RUN {} deep-tier steps (another runner's toolchain)",
            receipt.not_run.len()
        )
    } else {
        String::new()
    };
    let counts = format!(
        " ({} passed, {} cached{}{}{})",
        number(count("ok")),
        number(count("cached")),
        skip,
        not_here,
        not_run
    );
    let green = format!("{head}: green{counts}{took}");
    if receipt.ok {
        return green;
    }
    let fails = receipt
        .failures
        .iter()
        .map(|failure| {
            format!(
                "{}{}",
                failure.label.as_deref().unwrap_or("undefined"),
                if failure.flaky {
                    " (flaky: passed alone)"
                } else {
                    ""
                }
            )
        })
        .collect::<Vec<_>>()
        .join("; ");
    let bad = match &receipt.first_bad {
        Some(first) => match first.sha.as_deref() {
            Some(sha) if !sha.is_empty() => format!(
                "; first bad {} \"{}\"",
                sha.chars().take(9).collect::<String>(),
                first.subject.as_deref().unwrap_or("undefined")
            ),
            _ => first
                .why
                .as_deref()
                .map(|why| format!("; {why}"))
                .unwrap_or_default(),
        },
        None => String::new(),
    };
    let logs = receipt
        .logs
        .as_deref()
        .map(|logs| format!("; logs {logs}"))
        .unwrap_or_default();
    format!(
        "{head}: RED: {}{}{}{}{}",
        if fails.is_empty() {
            "see the log"
        } else {
            &fails
        },
        bad,
        counts,
        took,
        logs
    )
}
/// Advisory equivalent of `isGreen`: it reads the same legacy files but is
/// never used by release commands and never accepts a native receipt.
pub fn is_green(dir: &Path, commit: &str, app: Option<&str>) -> io::Result<bool> {
    sha(commit)?;
    let run_scope = scope(app)?;
    let green = |receipt: Option<Receipt>| {
        receipt.is_some_and(|receipt| receipt.ok && receipt.sha.as_deref() == Some(commit))
    };
    if green(read_receipt(dir, commit, "all")?) {
        return Ok(true);
    }
    if app.is_some() && green(read_receipt(dir, commit, &run_scope)?) {
        return Ok(true);
    }
    Ok(false)
}
pub fn handles(argument: &str) -> bool {
    argument == "sweep-status"
}
pub fn run(args: &[String]) -> io::Result<u8> {
    if args
        .iter()
        .skip(1)
        .any(|arg| matches!(arg.as_str(), "--help" | "-h"))
    {
        println!("{USAGE}");
        return Ok(0);
    }
    let commit = args
        .get(1)
        .filter(|value| !value.starts_with('-'))
        .ok_or_else(|| invalid(USAGE))?;
    sha(commit)?;
    let mut app = None;
    let mut dir = None;
    let mut json = false;
    let mut at = 2;
    while at < args.len() {
        match args[at].as_str() {
            "--release" => {
                if app.is_some() {
                    return Err(invalid("repeated --release"));
                }
                app = Some(
                    args.get(at + 1)
                        .filter(|value| !value.starts_with('-'))
                        .ok_or_else(|| invalid("--release requires an application"))?
                        .as_str(),
                );
                at += 2;
            }
            "--dir" => {
                if dir.is_some() {
                    return Err(invalid("repeated --dir"));
                }
                dir = Some(PathBuf::from(
                    args.get(at + 1)
                        .filter(|value| !value.starts_with('-'))
                        .ok_or_else(|| invalid("--dir requires a path"))?,
                ));
                at += 2;
            }
            "--status" => at += 1, // this command is the status query
            "--json" => {
                json = true;
                at += 1;
            }
            _ => return Err(invalid("unknown sweep-status option")),
        }
    }
    let run_scope = scope(app)?;
    let dir = dir.map(Ok).unwrap_or_else(default_sweeps_dir)?;
    let receipt = read_receipt(&dir, commit, &run_scope)?;
    let summary = summary_line(receipt.as_ref(), commit);
    let exit = match &receipt {
        Some(receipt) => u8::from(!receipt.ok),
        None => 3,
    };
    if json {
        println!(
            "{}",
            json!({
                "advisory":true,"release_eligible":false,"status":if exit==0 {"green"} else if exit==1 {"red"} else {"none"},
                "summary":summary,"sha":commit,"scope":run_scope,"dir":dir.to_string_lossy(),
                "green":is_green(&dir, commit, app)?,"receipt":receipt.as_ref().map(Receipt::field),
            })
        );
    } else {
        println!("{summary}");
    }
    Ok(exit)
}
#[cfg(test)]
mod oracle;
#[cfg(test)]
mod tests {
    use super::*;
    fn receipt(value: Value) -> Receipt {
        serde_json::from_value(value).unwrap()
    }
    fn green_all(commit: &str) -> Value {
        json!({"sha":commit,"scope":"all","ok":true,"seconds":125,
            "counts":{"ok":44,"cached":3,"SKIP":1,"not here":2},"notRun":[{"id":"x"}],"failures":[]})
    }
    #[test]
    fn summary_lines_match_the_original_node_source() {
        let a = "a".repeat(40);
        let b = "b".repeat(40);
        let c = "c".repeat(40);
        assert_eq!(
            summary_line(Some(&receipt(green_all(&a))), &a),
            "sweep aaaaaaaaa: green (44 passed, 3 cached, 1 skipped, 2 not here; NOT RUN 1 deep-tier steps (another runner's toolchain)), 2 min"
        );
        assert_eq!(
            summary_line(
                Some(&receipt(json!({"sha":b,"scope":"release-slides","base":"v1.2.3","ok":false,
                    "counts":{"ok":10,"cached":0},"failures":[{"label":"convert/docx","flaky":true},{"label":"site-check"}],
                    "notRun":[],"logs":"/tmp/log","firstBad":{"sha":c,"subject":"bad commit"}}))),
                &b
            ),
            "release check (slides since v1.2.3) bbbbbbbbb: RED: convert/docx (flaky: passed alone); site-check; first bad ccccccccc \"bad commit\" (10 passed, 0 cached); logs /tmp/log"
        );
        assert_eq!(
            summary_line(
                Some(&receipt(
                    json!({"sha":a,"scope":"all","ok":false,"counts":{},"failures":[],"notRun":[],
                    "firstBad":{"why":"no green before"}})
                )),
                &a
            ),
            "sweep aaaaaaaaa: RED: see the log; no green before (0 passed, 0 cached)"
        );
        assert_eq!(
            summary_line(None, &a),
            format!("sweep {}: none yet", &a[..9])
        );
    }
    #[test]
    fn result_names_and_identity_rules_are_bounded() {
        let dir = PathBuf::from("sweeps");
        let commit = "f".repeat(40);
        assert_eq!(
            result_file(&dir, &commit, "all"),
            dir.join(format!("{commit}.json"))
        );
        assert_eq!(
            result_file(&dir, &commit, "release-slides"),
            dir.join(format!("{commit}.release-slides.json"))
        );
        assert!(sha("deadbeef").is_err());
        assert!(sha(&"z".repeat(40)).is_err());
        assert!(sha(&commit).is_ok());
        assert_eq!(scope(None).unwrap(), "all");
        assert_eq!(scope(Some("draw")).unwrap(), "release-draw");
        assert!(scope(Some("unknown")).is_err());
    }
    #[test]
    fn receipts_are_read_only_and_never_become_release_proofs() {
        let dir = env::temp_dir().join(format!("bentoo-sweep-status-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let sha = "e".repeat(40);
        assert!(read_receipt(&dir, &sha, "all").unwrap().is_none());
        fs::write(result_file(&dir, &sha, "all"), "{not json").unwrap();
        assert!(read_receipt(&dir, &sha, "all").unwrap().is_none());
        fs::write(result_file(&dir, &sha, "all"), green_all(&sha).to_string()).unwrap();
        let receipt = read_receipt(&dir, &sha, "all").unwrap().unwrap();
        assert!(receipt.ok);
        assert!(is_green(&dir, &sha, None).unwrap());
        assert!(!is_green(&dir, &"d".repeat(40), None).unwrap());
        // A release file does not make a native release proof; this is advisory only.
        fs::write(
            result_file(&dir, &sha, "release-slides"),
            json!({"sha":sha,"scope":"release-slides","ok":true}).to_string(),
        )
        .unwrap();
        assert!(is_green(&dir, &sha, Some("slides")).unwrap());
        assert!(crate::check_runner::sweep::read_result(&dir, &sha, "all")
            .unwrap()
            .is_none());
        fs::remove_dir_all(&dir).unwrap();
    }
    #[test]
    fn cli_refuses_unknown_options_and_invalid_scopes() {
        let sha = "1".repeat(40);
        let bad = |args: &[&str]| {
            run(&args.iter().map(|arg| (*arg).to_owned()).collect::<Vec<_>>()).is_err()
        };
        assert!(bad(&["sweep-status"]));
        assert!(bad(&["sweep-status", "abc"]));
        assert!(bad(&["sweep-status", &sha, "--nope"]));
        assert!(bad(&["sweep-status", &sha, "--release", "wrong"]));
        assert!(bad(&["sweep-status", &sha, "--release"]));
        assert!(bad(&["sweep-status", &sha, "--dir"]));
        assert!(bad(&["sweep-status", &sha, "--dir", "a", "--dir", "b"]));
    }
}
