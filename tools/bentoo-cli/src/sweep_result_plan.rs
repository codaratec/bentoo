// SPDX-License-Identifier: MIT
//! Read-only advisory replay of the original `scripts/sweep.mjs` check-result
//! assembly: `countOf()`, the failure/skip/not-run classification and the
//! green/red decision. It interprets a caller-supplied check JSON and never
//! runs a check, checks out a commit, writes a receipt or grants release
//! eligibility. All timestamps and identity fields come from the caller.
use serde_json::{json, Map, Value};
use std::{collections::BTreeSet, fs, io, path::PathBuf};

const MAX_CHECK_JSON: u64 = 32 * 1024 * 1024;
const USAGE: &str = "bentoo sweep-result-plan CHECK.json [--sha SHA] [--release APP] [--base TEXT] [--subject TEXT] [--seconds N] [--finished ISO] [--logs TEXT] [--code N] [--json]\n  Advisory replay of the original sweep receipt decision; no check runs, no receipt is written.\n  Exit: 0 would-green, 1 would-red, 2 invalid arguments.";

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message.to_string())
}

struct Params {
    sha: String,
    scope: String,
    base: Option<String>,
    subject: String,
    seconds: i64,
    finished: String,
    logs: Option<String>,
    code: u64,
}

fn option_value(args: &[String], at: usize) -> io::Result<&str> {
    args.get(at + 1)
        .filter(|next| !next.starts_with('-'))
        .map(String::as_str)
        .ok_or_else(|| invalid("sweep-result-plan option requires a value"))
}

fn bounded_text(value: &str, flag: &str, max: usize) -> io::Result<String> {
    if value.is_empty() || value.len() > max {
        return Err(invalid(format!("{flag} must be 1-{max} characters")));
    }
    Ok(value.to_owned())
}

fn sha(value: &str) -> io::Result<String> {
    if !matches!(value.len(), 40 | 64) || !value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(invalid("sweep-result-plan --sha needs a full object ID"));
    }
    Ok(value.to_owned())
}

fn check_json(value: &str) -> io::Result<Value> {
    let path = PathBuf::from(value);
    let meta = fs::symlink_metadata(&path)
        .map_err(|error| invalid(format!("sweep-result-plan cannot read check JSON: {error}")))?;
    if meta.file_type().is_symlink() || !meta.is_file() || meta.len() > MAX_CHECK_JSON {
        return Err(invalid(
            "sweep-result-plan needs a bounded regular check JSON file",
        ));
    }
    serde_json::from_slice(&fs::read(&path)?)
        .map_err(|error| invalid(format!("invalid check JSON: {error}")))
}

/// JS coerces `r.status` into an object key; a missing field is `undefined`.
fn status_key(item: &Value) -> String {
    match item.get("status") {
        None => "undefined".to_owned(),
        Some(Value::String(value)) => value.clone(),
        Some(value) => value.to_string(),
    }
}

/// Original `!!x.flaky`: only false, null, zero and empty string are falsey.
fn truthy(value: Option<&Value>) -> bool {
    match value {
        None => false,
        Some(Value::Bool(value)) => *value,
        Some(Value::Null) => false,
        Some(Value::Number(value)) => value.as_f64().is_none_or(|number| number != 0.0),
        Some(Value::String(value)) => !value.is_empty(),
        Some(_) => true,
    }
}

/// Original `({ id: x.id, label: x.label, ... })`: absent keys vanish under
/// JSON.stringify, present nulls stay null.
fn fields(item: &Value, names: &[&str]) -> Value {
    let mut out = Map::new();
    for name in names {
        if let Some(value) = item.get(name) {
            out.insert((*name).to_owned(), value.clone());
        }
    }
    Value::Object(out)
}

fn assemble(check: &Value, params: &Params) -> io::Result<Value> {
    let results = check
        .get("result")
        .and_then(|result| result.get("results"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut failures = Vec::new();
    let mut skipped = Vec::new();
    let mut not_here = Vec::new();
    let mut counts = Map::new();
    for item in &results {
        if !item.is_object() {
            return Err(invalid("check result rows must be objects"));
        }
        let status = status_key(item);
        let count = counts.get(&status).and_then(Value::as_u64).unwrap_or(0) + 1;
        counts.insert(status.clone(), json!(count));
        match status.as_str() {
            "FAIL" => {
                let mut failure = fields(item, &["id", "label", "note", "log"]);
                failure
                    .as_object_mut()
                    .expect("fields returns an object")
                    .insert("flaky".to_owned(), json!(truthy(item.get("flaky"))));
                failures.push(failure);
            }
            "SKIP" => skipped.push(fields(item, &["id", "label", "note"])),
            "not here" => not_here.push(fields(item, &["id", "label", "note"])),
            _ => {}
        }
    }
    if params.code != 0 && failures.is_empty() {
        failures.push(json!({
            "id": "check",
            "label": format!("check.mjs exit {}", params.code),
            "note": "see sweep.log",
        }));
    }
    let not_run = check
        .get("result")
        .and_then(|result| result.get("left"))
        .and_then(Value::as_array)
        .map(|left| {
            left.iter()
                .map(|item| {
                    let mut value = Map::new();
                    for (to, from) in [("id", "id"), ("note", "reason")] {
                        if let Some(field) = item.get(from) {
                            value.insert(to.to_owned(), field.clone());
                        }
                    }
                    Value::Object(value)
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let ok = params.code == 0 && failures.is_empty() && skipped.is_empty() && not_here.is_empty();
    Ok(json!({
        "sha": params.sha,
        "scope": params.scope,
        "base": params.base,
        "ok": ok,
        "finished": params.finished,
        "subject": params.subject,
        "seconds": params.seconds,
        "counts": Value::Object(counts),
        "failures": failures,
        "skipped": skipped,
        "notHere": not_here,
        "notRun": not_run,
        "logs": params.logs,
        "firstBad": null,
    }))
}

struct Built {
    value: Value,
    summary: String,
    json: bool,
    exit: u8,
}

fn build(args: &[String]) -> io::Result<Built> {
    let file = args
        .get(1)
        .filter(|value| !value.starts_with('-'))
        .ok_or_else(|| invalid(USAGE))?;
    let check = check_json(file)?;
    let mut params = Params {
        sha: String::new(),
        scope: "all".to_owned(),
        base: None,
        subject: String::new(),
        seconds: 0,
        finished: String::new(),
        logs: None,
        code: 0,
    };
    let mut seen = BTreeSet::new();
    let mut json_output = false;
    let mut at = 2;
    while at < args.len() {
        let option = args[at].as_str();
        let once = |name: &str, seen: &mut BTreeSet<String>| -> io::Result<()> {
            if !seen.insert(name.to_owned()) {
                return Err(invalid(format!("repeated {name}")));
            }
            Ok(())
        };
        match option {
            "--sha" => {
                once(option, &mut seen)?;
                params.sha = sha(option_value(args, at)?)?;
                at += 2;
            }
            "--release" => {
                once(option, &mut seen)?;
                let app = option_value(args, at)?;
                if !crate::runtime::APPS.contains(&app) {
                    return Err(invalid("unknown release application"));
                }
                params.scope = format!("release-{app}");
                at += 2;
            }
            "--base" => {
                once(option, &mut seen)?;
                params.base = Some(bounded_text(option_value(args, at)?, "--base", 256)?);
                at += 2;
            }
            "--subject" => {
                once(option, &mut seen)?;
                params.subject = bounded_text(option_value(args, at)?, "--subject", 1024)?;
                at += 2;
            }
            "--seconds" => {
                once(option, &mut seen)?;
                let value = option_value(args, at)?;
                params.seconds = value
                    .parse::<i64>()
                    .ok()
                    .filter(|seconds| (0..=86_400).contains(seconds))
                    .ok_or_else(|| invalid("--seconds needs 0-86400"))?;
                at += 2;
            }
            "--finished" => {
                once(option, &mut seen)?;
                params.finished = bounded_text(option_value(args, at)?, "--finished", 64)?;
                at += 2;
            }
            "--logs" => {
                once(option, &mut seen)?;
                params.logs = Some(bounded_text(option_value(args, at)?, "--logs", 1024)?);
                at += 2;
            }
            "--code" => {
                once(option, &mut seen)?;
                let value = option_value(args, at)?;
                params.code = value
                    .parse::<u64>()
                    .ok()
                    .filter(|code| *code <= 255)
                    .ok_or_else(|| invalid("--code needs 0-255"))?;
                at += 2;
            }
            "--json" => {
                json_output = true;
                at += 1;
            }
            _ => return Err(invalid("unknown sweep-result-plan option")),
        }
    }
    if params.sha.is_empty() {
        return Err(invalid("sweep-result-plan requires --sha"));
    }
    if params.finished.is_empty() {
        return Err(invalid("sweep-result-plan requires --finished"));
    }
    let receipt = assemble(&check, &params)?;
    let typed: crate::sweep_status::Receipt = serde_json::from_value(receipt.clone())
        .map_err(|error| invalid(format!("assembled receipt is unreadable: {error}")))?;
    let summary = crate::sweep_status::summary_line(Some(&typed), &params.sha);
    Ok(Built {
        value: json!({
            "advisory": true,
            "release_eligible": false,
            "mutates": false,
            "receipt": receipt,
            "summary": summary,
        }),
        summary,
        json: json_output,
        exit: u8::from(!receipt["ok"].as_bool().unwrap_or(false)),
    })
}

pub fn handles(argument: &str) -> bool {
    argument == "sweep-result-plan"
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
    match build(args) {
        Ok(built) => {
            if built.json {
                println!("{}", serde_json::to_string(&built.value).map_err(invalid)?);
            } else {
                println!("{}", built.summary);
            }
            Ok(built.exit)
        }
        Err(error) if error.kind() == io::ErrorKind::InvalidInput => {
            eprintln!("bentoo: {error}");
            Ok(2)
        }
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod oracle;
#[cfg(test)]
mod tests {
    use super::*;
    use std::{env, path::Path};

    fn arguments(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).to_owned()).collect()
    }

    fn fixture(dir: &Path, name: &str, check: Value) -> String {
        let path = dir.join(name);
        fs::write(&path, check.to_string()).unwrap();
        path.to_string_lossy().into_owned()
    }

    #[test]
    fn assembly_matches_the_original_green_and_red_rules() {
        let dir = env::temp_dir().join(format!("bentoo-result-plan-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let sha = "a".repeat(40);
        let green = fixture(
            &dir,
            "green.json",
            json!({"result":{"results":[{"status":"ok","id":"a"},{"status":"cached","id":"b"}],"left":[]}}),
        );
        let mut args = arguments(&[
            "sweep-result-plan",
            green.as_str(),
            "--sha",
            sha.as_str(),
            "--finished",
            "2026-12-09T00:00:00.000Z",
        ]);
        let built = build(&args).unwrap();
        assert_eq!(built.exit, 0);
        assert_eq!(built.value["receipt"]["ok"], true);
        assert_eq!(built.value["receipt"]["counts"]["ok"], 1);
        assert_eq!(built.value["receipt"]["counts"]["cached"], 1);

        let red = fixture(
            &dir,
            "red.json",
            json!({"result":{"results":[
                {"status":"ok","id":"a"},
                {"status":"FAIL","id":"f","label":"format","flaky":true},
                {"status":"SKIP","id":"s","label":"skip"},
                {"status":"not here","id":"n","label":"absent"},
                {"status":7}
            ],"left":[{"id":"x","reason":"no toolchain"}]}}),
        );
        args = arguments(&[
            "sweep-result-plan",
            red.as_str(),
            "--sha",
            sha.as_str(),
            "--finished",
            "2026-12-09T00:00:00.000Z",
            "--release",
            "slides",
            "--base",
            "v1.2.3",
            "--seconds",
            "125",
            "--code",
            "1",
        ]);
        let built = build(&args).unwrap();
        assert_eq!(built.exit, 1);
        assert_eq!(built.value["receipt"]["scope"], "release-slides");
        assert_eq!(built.value["receipt"]["counts"]["7"], 1);
        assert_eq!(built.value["receipt"]["failures"][0]["flaky"], true);
        assert_eq!(built.value["receipt"]["notRun"][0]["note"], "no toolchain");

        let empty = fixture(&dir, "empty.json", json!({"result":{}}));
        let args = arguments(&[
            "sweep-result-plan",
            empty.as_str(),
            "--sha",
            sha.as_str(),
            "--finished",
            "2026-12-09T00:00:00.000Z",
            "--code",
            "3",
        ]);
        let built = build(&args).unwrap();
        assert_eq!(built.value["receipt"]["failures"][0]["id"], "check");
        assert_eq!(
            built.value["receipt"]["failures"][0]["label"],
            "check.mjs exit 3"
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn arguments_are_bounded_and_never_issue_a_release_proof() {
        let dir = env::temp_dir().join(format!("bentoo-result-plan-args-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let file = fixture(&dir, "check.json", json!({}));
        let bad = |values: &[&str]| {
            let mut args = arguments(&["sweep-result-plan", file.as_str()]);
            args.extend(values.iter().map(|value| (*value).to_owned()));
            run(&args).unwrap() == 2
        };
        assert!(bad(&["--nope"]));
        assert!(bad(&["--sha", "abc"]));
        assert!(bad(&[
            "--sha",
            "a".repeat(40).as_str(),
            "--sha",
            "b".repeat(40).as_str()
        ]));
        assert!(bad(&["--release", "unknown"]));
        assert!(bad(&["--code", "256"]));
        assert!(bad(&["--seconds", "-1"]));
        assert!(bad(&["--finished"]));
        assert!(run(&arguments(&["sweep-result-plan", "missing.json"])).unwrap() == 2);
        let args = arguments(&[
            "sweep-result-plan",
            file.as_str(),
            "--json",
            "--sha",
            "a".repeat(40).as_str(),
            "--finished",
            "2026-12-09T00:00:00.000Z",
        ]);
        let built = build(&args).unwrap();
        assert_eq!(built.value["advisory"], true);
        assert_eq!(built.value["release_eligible"], false);
        assert_eq!(built.value["mutates"], false);
        fs::remove_dir_all(&dir).unwrap();
    }
}
