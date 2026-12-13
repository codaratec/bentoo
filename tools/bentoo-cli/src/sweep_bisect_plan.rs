// SPDX-License-Identifier: MIT
//! Read-only advisory replay of the original pure `scripts/sweep.mjs`
//! `bisect()` decision sequence. It never runs a check, checks out a commit,
//! reads a receipt, writes a receipt, or grants release eligibility. In
//! particular it does not use `check_runner::sweep::bisect`, which adds a
//! stricter "newest commit is known bad" precondition.
use serde_json::{json, Value};
use std::{collections::BTreeSet, io};

const MAX_COMMITS: usize = 200;
const MAX_INPUT: usize = 64 * 1024;
const USAGE: &str = "bentoo sweep-bisect-plan --commits SHA,SHA,... [--bad SHA,SHA,...] [--json]\n  Replay the original pure sweep bisect decisions (advisory; no check run).\n  Commits are oldest first; at most 200 full object IDs. Exit 0 planned, 2 invalid.";

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message.to_string())
}

fn sha_list(value: &str, flag: &str) -> io::Result<Vec<String>> {
    if value.is_empty() || value.len() > MAX_INPUT {
        return Err(invalid(format!(
            "{flag} must be a bounded comma-separated SHA list"
        )));
    }
    let list = value
        .split(',')
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .map(str::to_owned)
        .collect::<Vec<_>>();
    if list.is_empty() {
        return Err(invalid(format!("{flag} needs at least one commit")));
    }
    for item in &list {
        if !matches!(item.len(), 40 | 64) || !item.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(invalid(format!(
                "{flag} needs full 40 or 64 hex object IDs"
            )));
        }
    }
    Ok(list)
}

fn option_value(args: &[String], at: usize) -> io::Result<&str> {
    args.get(at + 1)
        .filter(|next| !next.starts_with('-'))
        .map(String::as_str)
        .ok_or_else(|| invalid("sweep-bisect-plan option requires a value"))
}

/// Exact `bisect()` from `scripts/sweep.mjs:94-107`, with set membership as
/// the `isBad` callback. It deliberately has no newest-bad precondition.
fn replay(commits: &[String], bad: &[String]) -> io::Result<Value> {
    if commits.is_empty() {
        return Err(invalid("cannot replay an empty bisect range"));
    }
    let bad = bad.iter().map(String::as_str).collect::<BTreeSet<_>>();
    let mut low = 0usize;
    let mut high = commits.len() - 1;
    let mut checked = Vec::new();
    while low < high {
        let mid = (low + high) / 2;
        let is_bad = bad.contains(commits[mid].as_str());
        checked.push(json!({"sha": commits[mid], "bad": is_bad}));
        if is_bad {
            high = mid;
        } else {
            low = mid + 1;
        }
    }
    Ok(json!({"sha": commits[high], "checked": checked}))
}

struct Built {
    plan: Value,
    summary: String,
    json: bool,
}

fn build(args: &[String]) -> io::Result<Built> {
    let mut commits_flag = None;
    let mut bad_flag = None;
    let mut json = false;
    let mut at = 1;
    while at < args.len() {
        match args[at].as_str() {
            "--commits" => {
                if commits_flag.is_some() {
                    return Err(invalid("repeated --commits"));
                }
                commits_flag = Some(option_value(args, at)?);
            }
            "--bad" => {
                if bad_flag.is_some() {
                    return Err(invalid("repeated --bad"));
                }
                bad_flag = Some(option_value(args, at)?);
            }
            "--json" => json = true,
            _ => return Err(invalid("unknown sweep-bisect-plan option")),
        }
        at += if matches!(args[at].as_str(), "--json") {
            1
        } else {
            2
        };
    }

    let commits = sha_list(commits_flag.ok_or_else(|| invalid(USAGE))?, "--commits")?;
    if commits.len() > MAX_COMMITS {
        return Err(invalid("sweep-bisect-plan accepts at most 200 commits"));
    }
    let bad = bad_flag
        .map(|value| sha_list(value, "--bad"))
        .transpose()?
        .unwrap_or_default();
    let result = replay(&commits, &bad)?;
    let first = result["sha"].as_str().unwrap();
    let probes = result["checked"].as_array().unwrap().len();
    let summary = format!(
        "bisect plan {} commits -> {} after {} probe{} (advisory; no check run)",
        commits.len(),
        &first[..9],
        probes,
        if probes == 1 { "" } else { "s" }
    );
    Ok(Built {
        plan: json!({
            "advisory": true,
            "release_eligible": false,
            "mutates": false,
            "commits": commits,
            "bad": bad,
            "result": result,
        }),
        summary,
        json,
    })
}

pub fn handles(argument: &str) -> bool {
    argument == "sweep-bisect-plan"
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
                println!("{}", serde_json::to_string(&built.plan).map_err(invalid)?);
            } else {
                println!("{}", built.summary);
            }
            Ok(0)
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

    fn arguments(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).to_owned()).collect()
    }

    fn commits(count: usize, digit: char) -> Vec<String> {
        (0..count)
            .map(|index| format!("{digit}{index:039}"))
            .collect()
    }

    #[test]
    fn replay_matches_the_original_pure_decision_sequence() {
        let range = commits(7, 'a');
        let bad = vec![range[4].clone(), range[5].clone(), range[6].clone()];
        let result = replay(&range, &bad).unwrap();
        assert_eq!(result["sha"], range[4]);
        assert_eq!(
            result["checked"],
            json!([
                {"sha": range[3], "bad": false},
                {"sha": range[5], "bad": true},
                {"sha": range[4], "bad": true}
            ])
        );

        let result = replay(&range, &[]).unwrap();
        assert_eq!(result["sha"], range[6]);
        assert_eq!(
            result["checked"],
            json!([{"sha": range[3], "bad": false}, {"sha": range[5], "bad": false}])
        );

        let single = commits(1, 'b');
        assert_eq!(
            replay(&single, &[]).unwrap(),
            json!({"sha": single[0], "checked": []})
        );
    }

    #[test]
    fn arguments_are_bounded_and_never_touch_release_proofs() {
        let sha = "f".repeat(40);
        let bad = |values: &[&str]| run(&arguments(values)).unwrap() == 2;
        assert!(bad(&["sweep-bisect-plan"]));
        assert!(bad(&["sweep-bisect-plan", "--commits"]));
        assert!(bad(&["sweep-bisect-plan", "--commits", "short"]));
        assert!(bad(&[
            "sweep-bisect-plan",
            "--commits",
            &sha,
            "--commits",
            &sha
        ]));
        assert!(bad(&[
            "sweep-bisect-plan",
            "--commits",
            &sha,
            "--bad",
            "nope"
        ]));
        assert!(bad(&["sweep-bisect-plan", "--commits", &sha, "--nope"]));
        let too_many = (0..201)
            .map(|index| format!("{index:040x}"))
            .collect::<Vec<_>>()
            .join(",");
        assert!(bad(&["sweep-bisect-plan", "--commits", &too_many]));

        let args = arguments(&["sweep-bisect-plan", "--commits", &sha, "--json"]);
        let built = build(&args).unwrap();
        assert_eq!(built.plan["advisory"], true);
        assert_eq!(built.plan["release_eligible"], false);
        assert_eq!(built.plan["mutates"], false);
        assert_eq!(built.plan["result"]["checked"], json!([]));
    }
}
