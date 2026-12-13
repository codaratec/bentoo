// SPDX-License-Identifier: MIT
//! Read-only advisory replay of the original pure `scripts/sweep.mjs`
//! `sinceGreen()` helper. It takes the rev-list lines from the caller, reads
//! historical Node receipts, and never runs git/check, writes a receipt,
//! replaces a native receipt, or grants release eligibility. The stricter
//! `check_runner::sweep::since_green` is deliberately not used here.
use serde_json::{json, Value};
use std::{fs, io, path::Path};

const MAX_RECEIPT: u64 = 32 * 1024 * 1024;
const MAX_COMMITS: usize = 200;
const USAGE: &str = "bentoo sweep-since-green-plan <sha> --commits SHA,SHA,... [--dir PATH] [--json]\n  Replay the original sinceGreen lines from a caller-supplied rev-list (advisory).\n  Commits are newest first and must start with <sha>. Exit 0 planned, 2 invalid.";

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message.to_string())
}

fn sha(value: &str) -> io::Result<()> {
    if !matches!(value.len(), 40 | 64) || !value.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(invalid(
            "sweep-since-green-plan needs full 40 or 64 hex object IDs",
        ));
    }
    Ok(())
}

fn commit_list(value: &str) -> io::Result<Vec<String>> {
    if value.is_empty() || value.len() > 64 * 1024 {
        return Err(invalid(
            "--commits must be a bounded comma-separated SHA list",
        ));
    }
    let list = value
        .split(',')
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .map(str::to_owned)
        .collect::<Vec<_>>();
    if list.is_empty() || list.len() > MAX_COMMITS {
        return Err(invalid("--commits needs 1 to 200 full object IDs"));
    }
    for item in &list {
        sha(item)?;
    }
    Ok(list)
}

fn option_value(args: &[String], at: usize) -> io::Result<&str> {
    args.get(at + 1)
        .filter(|next| !next.starts_with('-'))
        .map(String::as_str)
        .ok_or_else(|| invalid("sweep-since-green-plan option requires a value"))
}

/// Node's `readResult` returns null for a missing or unreadable JSON receipt.
/// Symbolic links and oversized files are refused here instead of guessed.
fn node_receipt_ok(dir: &Path, commit: &str) -> io::Result<bool> {
    let path = dir.join(format!("{commit}.json"));
    let metadata = match fs::symlink_metadata(&path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error),
    };
    if metadata.file_type().is_symlink() || !metadata.is_file() || metadata.len() > MAX_RECEIPT {
        return Err(invalid("Node sweep receipt must be a bounded regular file"));
    }
    let value = match serde_json::from_slice::<Value>(&fs::read(path)?) {
        Ok(value) => value,
        Err(_) => return Ok(false),
    };
    Ok(value.get("ok").and_then(Value::as_bool).unwrap_or(false))
}

/// Exact `sinceGreen()` loop from `scripts/sweep.mjs:82-92`, with the caller
/// supplying rev-list lines and receipts supplying only the `ok` field.
fn replay(target: &str, lines: &[String], dir: &Path) -> io::Result<Value> {
    let mut after = Vec::new();
    for commit in lines {
        if commit != target && node_receipt_ok(dir, commit)? {
            after.reverse();
            return Ok(json!({"commits": after, "green": commit}));
        }
        after.push(commit);
    }
    after.reverse();
    Ok(json!({"commits": after, "green": Value::Null}))
}

struct Built {
    plan: Value,
    summary: String,
    json: bool,
}

fn build(args: &[String]) -> io::Result<Built> {
    let target = args
        .get(1)
        .filter(|value| !value.starts_with('-'))
        .ok_or_else(|| invalid(USAGE))?;
    sha(target)?;

    let mut commits_flag = None;
    let mut dir_flag = None;
    let mut json = false;
    let mut at = 2;
    while at < args.len() {
        match args[at].as_str() {
            "--commits" => {
                if commits_flag.is_some() {
                    return Err(invalid("repeated --commits"));
                }
                commits_flag = Some(option_value(args, at)?);
            }
            "--dir" => {
                if dir_flag.is_some() {
                    return Err(invalid("repeated --dir"));
                }
                dir_flag = Some(option_value(args, at)?);
            }
            "--json" => json = true,
            _ => return Err(invalid("unknown sweep-since-green-plan option")),
        }
        at += if matches!(args[at].as_str(), "--json") {
            1
        } else {
            2
        };
    }

    let lines = commit_list(commits_flag.ok_or_else(|| invalid(USAGE))?)?;
    if lines.first().map(String::as_str) != Some(target.as_str()) {
        return Err(invalid("--commits must begin with the target commit"));
    }
    let dir = dir_flag
        .map(|value| Ok(Path::new(value).to_path_buf()))
        .unwrap_or_else(crate::sweep_status::default_sweeps_dir)?;
    let result = replay(target, &lines, &dir)?;
    let green = result["green"].as_str();
    let summary = match green {
        Some(commit) => format!(
            "since-green plan {}: {} commits after {} (advisory; no check run)",
            &target[..9],
            result["commits"].as_array().unwrap().len(),
            &commit[..9]
        ),
        None => format!(
            "since-green plan {}: {} commits, no green before (advisory; no check run)",
            &target[..9],
            result["commits"].as_array().unwrap().len()
        ),
    };
    Ok(Built {
        plan: json!({
            "advisory": true,
            "release_eligible": false,
            "mutates": false,
            "sha": target,
            "dir": dir.to_string_lossy(),
            "commits": lines,
            "result": result,
        }),
        summary,
        json,
    })
}

pub fn handles(argument: &str) -> bool {
    argument == "sweep-since-green-plan"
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
    use std::{collections::BTreeMap, env};

    fn arguments(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).to_owned()).collect()
    }

    fn commit(digit: char, index: usize) -> String {
        format!("{digit}{index:039}")
    }

    fn tree(root: &Path) -> BTreeMap<String, Vec<u8>> {
        let mut out = BTreeMap::new();
        for entry in fs::read_dir(root).unwrap() {
            let entry = entry.unwrap();
            out.insert(
                entry.file_name().to_string_lossy().into_owned(),
                fs::read(entry.path()).unwrap(),
            );
        }
        out
    }

    #[test]
    fn replay_uses_only_node_ok_and_ignores_the_target_commit() {
        let root = env::temp_dir().join(format!("bentoo-since-green-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let target = commit('a', 0);
        let lines = vec![
            target.clone(),
            commit('a', 1),
            commit('a', 2),
            commit('a', 3),
            commit('a', 4),
        ];
        fs::write(
            root.join(format!("{target}.json")),
            json!({"ok": true, "sha": target}).to_string(),
        )
        .unwrap();
        fs::write(
            root.join(format!("{}.json", lines[2])),
            json!({"ok": true, "sha": "mismatch"}).to_string(),
        )
        .unwrap();
        let before = tree(&root);

        let result = replay(&target, &lines, &root).unwrap();
        assert_eq!(result["green"], lines[2]);
        assert_eq!(result["commits"], json!([lines[1], target]));
        assert_eq!(tree(&root), before);

        let none = replay(&target, &lines[..2], &root).unwrap();
        assert_eq!(none["green"], Value::Null);
        assert_eq!(none["commits"], json!([lines[1], target]));
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn arguments_are_bounded_and_never_touch_release_proofs() {
        let target = commit('f', 0);
        let bad = |values: &[&str]| run(&arguments(values)).unwrap() == 2;
        assert!(bad(&["sweep-since-green-plan"]));
        assert!(bad(&[
            "sweep-since-green-plan",
            "short",
            "--commits",
            &target
        ]));
        assert!(bad(&["sweep-since-green-plan", &target]));
        assert!(bad(&["sweep-since-green-plan", &target, "--commits"]));
        assert!(bad(&[
            "sweep-since-green-plan",
            &target,
            "--commits",
            &commit('a', 1)
        ]));
        assert!(bad(&[
            "sweep-since-green-plan",
            &target,
            "--commits",
            &target,
            "--commits",
            &target
        ]));
        assert!(bad(&[
            "sweep-since-green-plan",
            &target,
            "--commits",
            &target,
            "--dir"
        ]));

        let args = arguments(&[
            "sweep-since-green-plan",
            &target,
            "--commits",
            &target,
            "--dir",
            "unused",
            "--json",
        ]);
        let built = build(&args).unwrap();
        assert_eq!(built.plan["advisory"], true);
        assert_eq!(built.plan["release_eligible"], false);
        assert_eq!(built.plan["mutates"], false);
        assert_eq!(built.plan["result"]["green"], Value::Null);
    }
}
