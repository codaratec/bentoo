// SPDX-License-Identifier: MIT
//! Read-only advisory layout for the historical Node sweep's worktree, lock,
//! result and log paths. It reproduces `scripts/sweep.mjs` naming rules but
//! never runs git/npm/check, changes the filesystem, takes a lock, writes a
//! receipt, replaces a native receipt, or grants release eligibility.
use serde_json::{json, Map, Value};
use std::{
    env, fs, io,
    path::{Path, PathBuf},
};

const MAX_PID: u64 = 1024 * 1024;
const USAGE: &str = "bentoo sweep-worktree-plan <sha> [--name NAME] [--worktrees DIR] [--cache DIR] [--stamp ISO] [--json]\n  Read-only advisory worktree/lock path layout (never mutates or grants release).\n  Exit: 0 planned, 2 invalid arguments.";

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message.to_string())
}

fn sha(value: &str) -> io::Result<()> {
    if !matches!(value.len(), 40 | 64) || !value.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(invalid(
            "sweep-worktree-plan commit must be a full object ID",
        ));
    }
    Ok(())
}

fn worktree_name(value: &str) -> io::Result<()> {
    if value.is_empty()
        || value.len() > 64
        || !value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err(invalid(
            "sweep-worktree-plan name must be 1-64 ASCII letters, digits, '-' or '_'",
        ));
    }
    Ok(())
}

fn stamp(value: &str) -> io::Result<()> {
    if value.is_empty()
        || value.len() > 64
        || value
            .bytes()
            .any(|b| matches!(b, b'/' | b'\\' | b':' | b'.'))
    {
        return Err(invalid(
            "sweep-worktree-plan stamp must be a safe ISO-style token",
        ));
    }
    Ok(())
}

fn home_dir() -> io::Result<PathBuf> {
    let home = if cfg!(windows) {
        env::var_os("USERPROFILE")
    } else {
        env::var_os("HOME")
    }
    .ok_or_else(|| invalid("sweep-worktree-plan requires a home directory or --cache"))?;
    Ok(PathBuf::from(home))
}

fn cache_dir(flag: Option<&str>) -> io::Result<PathBuf> {
    if let Some(value) = flag {
        return Ok(PathBuf::from(value));
    }
    if let Some(value) = env::var_os("BENTO_CHECK_CACHE") {
        return Ok(PathBuf::from(value));
    }
    Ok(home_dir()?.join(".cache").join("bento-check"))
}

fn worktrees_dir(flag: Option<&str>, cache: &Path) -> io::Result<PathBuf> {
    if let Some(value) = flag {
        return Ok(PathBuf::from(value));
    }
    if let Some(value) = env::var_os("BENTO_SWEEP_WORKTREES") {
        return Ok(PathBuf::from(value));
    }
    Ok(cache.join("wt"))
}

fn result_file(sweeps: &Path, commit: &str, scope: &str) -> PathBuf {
    sweeps.join(if scope == "all" {
        format!("{commit}.json")
    } else {
        format!("{commit}.{scope}.json")
    })
}

/// Never follows a symlink: an observed path that is one fails closed.
fn observe_metadata(path: &Path) -> io::Result<Option<fs::Metadata>> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() => Err(invalid(
            "sweep-worktree-plan refuses symlinks in observed paths",
        )),
        Ok(metadata) => Ok(Some(metadata)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

fn observe_exists(path: &Path) -> io::Result<bool> {
    Ok(observe_metadata(path)?.is_some())
}

fn observe_pid(path: &Path) -> io::Result<Option<u64>> {
    let Some(metadata) = observe_metadata(path)? else {
        return Ok(None);
    };
    if !metadata.is_file() || metadata.len() > MAX_PID {
        return Err(invalid("sweep lock pid must be a bounded regular file"));
    }
    let bytes = fs::read(path)?;
    Ok(String::from_utf8_lossy(&bytes).trim().parse::<u64>().ok())
}

fn path_value(path: &Path) -> Value {
    Value::String(path.to_string_lossy().into_owned())
}

fn option_value(args: &[String], at: usize) -> io::Result<&str> {
    args.get(at + 1)
        .filter(|next| !next.starts_with('-'))
        .map(String::as_str)
        .ok_or_else(|| invalid("sweep-worktree-plan option requires a value"))
}

struct Built {
    plan: Value,
    summary: String,
    json: bool,
}

fn build(args: &[String]) -> io::Result<Built> {
    let commit = args
        .get(1)
        .filter(|value| !value.starts_with('-'))
        .ok_or_else(|| invalid(USAGE))?;
    sha(commit)?;

    let mut name = "main";
    let mut name_flag = false;
    let mut worktrees_flag = None;
    let mut cache_flag = None;
    let mut stamp_flag = None;
    let mut json = false;
    let mut at = 2;
    while at < args.len() {
        match args[at].as_str() {
            "--name" => {
                if name_flag {
                    return Err(invalid("repeated --name"));
                }
                name_flag = true;
                name = option_value(args, at)?;
                worktree_name(name)?;
            }
            "--worktrees" => {
                if worktrees_flag.is_some() {
                    return Err(invalid("repeated --worktrees"));
                }
                worktrees_flag = Some(option_value(args, at)?);
            }
            "--cache" => {
                if cache_flag.is_some() {
                    return Err(invalid("repeated --cache"));
                }
                cache_flag = Some(option_value(args, at)?);
            }
            "--stamp" => {
                if stamp_flag.is_some() {
                    return Err(invalid("repeated --stamp"));
                }
                stamp_flag = Some(option_value(args, at)?);
                stamp(stamp_flag.unwrap())?;
            }
            "--json" => json = true,
            _ => return Err(invalid("unknown sweep-worktree-plan option")),
        }
        at += if matches!(args[at].as_str(), "--json") {
            1
        } else {
            2
        };
    }

    let cache = cache_dir(cache_flag)?;
    let sweeps = cache.join("sweeps");
    let wt_root = worktrees_dir(worktrees_flag, &cache)?;
    let worktree = wt_root.join(name);
    let lock = wt_root.join(format!("{name}.lock"));
    let pid_file = lock.join("pid");
    let result_all = result_file(&sweeps, commit, "all");
    let mut release = Map::new();
    for app in crate::runtime::APPS {
        let scope = format!("release-{app}");
        release.insert(
            (*app).to_owned(),
            path_value(&result_file(&sweeps, commit, &scope)),
        );
    }
    let logs = stamp_flag.map(|value| {
        cache
            .join("sweep-logs")
            .join(format!("{}-{}", &commit[..12], value))
    });

    let observed = json!({
        "worktree_git_entry": observe_exists(&worktree.join(".git"))?,
        "lock_dir": observe_exists(&lock)?,
        "pid": observe_pid(&pid_file)?,
    });
    let plan = json!({
        "advisory": true,
        "release_eligible": false,
        "mutates": false,
        "sha": commit,
        "name": name,
        "cache": path_value(&cache),
        "sweeps": path_value(&sweeps),
        "wt_root": path_value(&wt_root),
        "worktree": path_value(&worktree),
        "lock": path_value(&lock),
        "pid_file": path_value(&pid_file),
        "result_all": path_value(&result_all),
        "result_release": Value::Object(release),
        "logs": logs.as_deref().map(path_value).unwrap_or(Value::Null),
        "observed": observed,
    });
    let summary = format!(
        "sweep plan {}: name={} worktree={} lock={} (advisory; no writes)",
        &commit[..9],
        name,
        worktree.display(),
        lock.display()
    );
    Ok(Built {
        plan,
        summary,
        json,
    })
}

pub fn handles(argument: &str) -> bool {
    argument == "sweep-worktree-plan"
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
    use std::collections::BTreeMap;

    fn arguments(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).to_owned()).collect()
    }

    fn tree(root: &Path) -> BTreeMap<String, Vec<u8>> {
        fn walk(dir: &Path, prefix: &str, out: &mut BTreeMap<String, Vec<u8>>) {
            for entry in fs::read_dir(dir).unwrap() {
                let entry = entry.unwrap();
                let relative = format!("{prefix}{}", entry.file_name().to_string_lossy());
                if entry.file_type().unwrap().is_dir() {
                    out.insert(format!("{relative}/"), Vec::new());
                    walk(&entry.path(), &format!("{relative}/"), out);
                } else {
                    out.insert(relative, fs::read(entry.path()).unwrap());
                }
            }
        }
        let mut out = BTreeMap::new();
        walk(root, "", &mut out);
        out
    }

    #[test]
    fn plan_reproduces_the_node_layout_and_observes_without_writing() {
        let root = env::temp_dir().join(format!("bentoo-sweep-plan-{}", std::process::id()));
        let cache = root.join("cache");
        let worktrees = root.join("wt");
        fs::create_dir_all(cache.join("sweep-logs")).unwrap();
        fs::create_dir_all(worktrees.join("main")).unwrap();
        fs::create_dir_all(worktrees.join("main.lock")).unwrap();
        fs::write(worktrees.join("main/.git"), "gitdir: elsewhere").unwrap();
        fs::write(worktrees.join("main.lock/pid"), "4242\n").unwrap();
        let before = tree(&root);

        let commit = "a".repeat(40);
        let stamp = "2026-12-09T10-11-12-000Z";
        let args = arguments(&[
            "sweep-worktree-plan",
            &commit,
            "--name",
            "main",
            "--worktrees",
            worktrees.to_str().unwrap(),
            "--cache",
            cache.to_str().unwrap(),
            "--stamp",
            stamp,
            "--json",
        ]);
        let built = build(&args).unwrap();
        assert!(built.json);
        assert_eq!(built.plan["advisory"], true);
        assert_eq!(built.plan["release_eligible"], false);
        assert_eq!(built.plan["mutates"], false);
        assert_eq!(built.plan["sha"], commit);
        assert_eq!(built.plan["name"], "main");
        assert_eq!(built.plan["sweeps"], path_value(&cache.join("sweeps")));
        assert_eq!(built.plan["wt_root"], path_value(&worktrees));
        assert_eq!(built.plan["worktree"], path_value(&worktrees.join("main")));
        assert_eq!(built.plan["lock"], path_value(&worktrees.join("main.lock")));
        assert_eq!(
            built.plan["pid_file"],
            path_value(&worktrees.join("main.lock").join("pid"))
        );
        assert_eq!(
            built.plan["result_all"],
            path_value(&cache.join("sweeps").join(format!("{commit}.json")))
        );
        assert_eq!(
            built.plan["result_release"]["slides"],
            path_value(
                &cache
                    .join("sweeps")
                    .join(format!("{commit}.release-slides.json"))
            )
        );
        assert_eq!(
            built.plan["logs"],
            path_value(
                &cache
                    .join("sweep-logs")
                    .join(format!("{}-{}", &commit[..12], stamp))
            )
        );
        assert_eq!(built.plan["observed"]["worktree_git_entry"], true);
        assert_eq!(built.plan["observed"]["lock_dir"], true);
        assert_eq!(built.plan["observed"]["pid"], 4242);
        assert_eq!(tree(&root), before);
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn arguments_are_bounded_and_never_mutate_release_state() {
        let commit = "f".repeat(40);
        let bad = |values: &[&str]| run(&arguments(values)).unwrap() == 2;
        assert!(bad(&["sweep-worktree-plan"]));
        assert!(bad(&["sweep-worktree-plan", "short"]));
        assert!(bad(&["sweep-worktree-plan", &commit, "--nope"]));
        assert!(bad(&["sweep-worktree-plan", &commit, "--name", "../x"]));
        assert!(bad(&["sweep-worktree-plan", &commit, "--name", "a/b"]));
        assert!(bad(&[
            "sweep-worktree-plan",
            &commit,
            "--name",
            "one",
            "--name",
            "two"
        ]));
        assert!(bad(&["sweep-worktree-plan", &commit, "--stamp", "a/b"]));
        assert!(bad(&["sweep-worktree-plan", &commit, "--stamp", "a:b"]));
        assert!(bad(&["sweep-worktree-plan", &commit, "--cache"]));
        assert!(bad(&[
            "sweep-worktree-plan",
            &commit,
            "--worktrees",
            "a",
            "--worktrees",
            "b"
        ]));
        assert!(
            crate::check_runner::sweep::read_result(Path::new("unused"), &commit, "all")
                .unwrap()
                .is_none()
        );
    }
}
