// SPDX-License-Identifier: MIT
//! Read-only advisory replay of the original `scripts/sweep.mjs` `lock()`
//! decision tree. It reports what the historical lock would do without
//! creating, writing or removing anything, probing real processes, running a
//! check, or granting release eligibility.
use serde_json::{json, Value};
use std::{
    collections::BTreeSet,
    env, fs, io,
    path::{Path, PathBuf},
};

const MAX_PID: u64 = 1024 * 1024;
const USAGE: &str = "bentoo sweep-lock-status <name> [--worktrees DIR] [--alive PID,...] [--contended] [--json]\n  Advisory decision of the original sweep lock (never takes or removes a lock).\n  Exit: 0 would acquire, 1 busy/blocked, 2 invalid arguments.";

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message.to_string())
}

fn worktree_name(value: &str) -> io::Result<()> {
    if value.is_empty()
        || value.len() > 64
        || !value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err(invalid(
            "sweep-lock-status name must be 1-64 ASCII letters, digits, '-' or '_'",
        ));
    }
    Ok(())
}

fn worktrees_dir(flag: Option<&str>) -> io::Result<PathBuf> {
    if let Some(value) = flag {
        return Ok(PathBuf::from(value));
    }
    if let Some(value) = env::var_os("BENTO_SWEEP_WORKTREES") {
        return Ok(PathBuf::from(value));
    }
    let sweeps = crate::sweep_status::default_sweeps_dir()?;
    Ok(sweeps.parent().unwrap_or(&sweeps).join("wt"))
}

fn alive_list(value: &str) -> io::Result<BTreeSet<i64>> {
    let mut out = BTreeSet::new();
    if value.is_empty() {
        return Ok(out);
    }
    if value.len() > 64 * 1024 {
        return Err(invalid(
            "--alive must be a bounded comma-separated PID list",
        ));
    }
    for item in value
        .split(',')
        .map(str::trim)
        .filter(|item| !item.is_empty())
    {
        let pid = item
            .parse::<i64>()
            .map_err(|_| invalid("--alive needs integer process IDs"))?;
        out.insert(pid);
    }
    Ok(out)
}

fn option_value(args: &[String], at: usize) -> io::Result<&str> {
    args.get(at + 1)
        .filter(|next| !next.starts_with('-'))
        .map(String::as_str)
        .ok_or_else(|| invalid("sweep-lock-status option requires a value"))
}

fn metadata(path: &Path) -> io::Result<Option<fs::Metadata>> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() => {
            Err(invalid("sweep-lock-status refuses symlinks in lock paths"))
        }
        Ok(metadata) => Ok(Some(metadata)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

fn observed_pid(path: &Path) -> io::Result<i64> {
    let Some(meta) = metadata(path)? else {
        return Ok(0);
    };
    if !meta.is_file() || meta.len() > MAX_PID {
        return Err(invalid("sweep lock pid must be a bounded regular file"));
    }
    let bytes = fs::read(path)?;
    Ok(String::from_utf8_lossy(&bytes)
        .trim()
        .parse::<i64>()
        .unwrap_or(0))
}

struct Decision {
    lock: PathBuf,
    pid_file: PathBuf,
    ok: bool,
    action: &'static str,
    attempts: u8,
    pid: i64,
    error: Option<String>,
}

impl Decision {
    fn value(&self, name: &str, worktrees: &Path) -> Value {
        json!({
            "advisory": true,
            "release_eligible": false,
            "mutates": false,
            "name": name,
            "worktrees": worktrees.to_string_lossy(),
            "lock": self.lock.to_string_lossy(),
            "pid_file": self.pid_file.to_string_lossy(),
            "ok": self.ok,
            "action": self.action,
            "attempts": self.attempts,
            "pid": self.pid,
            "error": self.error,
        })
    }
}

fn decide(
    worktrees: &Path,
    name: &str,
    alive: &BTreeSet<i64>,
    contended: bool,
) -> io::Result<Decision> {
    let lock = worktrees.join(format!("{name}.lock"));
    let pid_file = lock.join("pid");
    let decision = |ok, action, attempts, pid, error| Decision {
        lock: lock.clone(),
        pid_file: pid_file.clone(),
        ok,
        action,
        attempts,
        pid,
        error,
    };

    let Some(meta) = metadata(&lock)? else {
        return Ok(decision(true, "acquire", 1, 0, None));
    };
    if !meta.is_dir() {
        return Ok(if contended {
            decision(
                false,
                "blocked",
                2,
                0,
                Some(format!("sweep: could not lock {}", lock.display())),
            )
        } else {
            decision(true, "takeover", 2, 0, None)
        });
    }

    let pid = observed_pid(&pid_file)?;
    if pid != 0 && alive.contains(&pid) {
        return Ok(decision(
            false,
            "busy",
            1,
            pid,
            Some(format!(
                "sweep: the {name} worktree is busy (pid {pid}); wait for it, or use --name"
            )),
        ));
    }
    if contended {
        Ok(decision(
            false,
            "blocked",
            2,
            pid,
            Some(format!("sweep: could not lock {}", lock.display())),
        ))
    } else {
        Ok(decision(true, "takeover", 2, pid, None))
    }
}

struct Built {
    value: Value,
    summary: String,
    json: bool,
    exit: u8,
}

fn build(args: &[String]) -> io::Result<Built> {
    let name = args
        .get(1)
        .filter(|value| !value.starts_with('-'))
        .ok_or_else(|| invalid(USAGE))?;
    worktree_name(name)?;

    let mut worktrees_flag = None;
    let mut alive_flag = None;
    let mut contended = false;
    let mut json = false;
    let mut at = 2;
    while at < args.len() {
        match args[at].as_str() {
            "--worktrees" => {
                if worktrees_flag.is_some() {
                    return Err(invalid("repeated --worktrees"));
                }
                worktrees_flag = Some(option_value(args, at)?);
            }
            "--alive" => {
                if alive_flag.is_some() {
                    return Err(invalid("repeated --alive"));
                }
                alive_flag = Some(option_value(args, at)?);
            }
            "--contended" => contended = true,
            "--json" => json = true,
            _ => return Err(invalid("unknown sweep-lock-status option")),
        }
        at += if matches!(args[at].as_str(), "--contended" | "--json") {
            1
        } else {
            2
        };
    }

    let worktrees = worktrees_dir(worktrees_flag)?;
    let alive = alive_flag.map(alive_list).transpose()?.unwrap_or_default();
    let result = decide(&worktrees, name, &alive, contended)?;
    let summary = match &result.error {
        Some(error) => error.clone(),
        None => format!(
            "sweep lock {name}: would {} at {} (advisory; no lock taken)",
            result.action,
            result.lock.display()
        ),
    };
    Ok(Built {
        value: result.value(name, &worktrees),
        summary,
        json,
        exit: u8::from(!result.ok),
    })
}

pub fn handles(argument: &str) -> bool {
    argument == "sweep-lock-status"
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
    use std::collections::BTreeMap;

    fn arguments(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).to_owned()).collect()
    }

    fn tree(root: &Path) -> BTreeMap<String, Vec<u8>> {
        let mut out = BTreeMap::new();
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
        walk(root, "", &mut out);
        out
    }

    #[test]
    fn lock_decisions_match_the_original_branches_without_writing() {
        let root = env::temp_dir().join(format!("bentoo-lock-status-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let before = tree(&root);
        let fresh = decide(&root, "main", &BTreeSet::new(), false).unwrap();
        assert_eq!(fresh.action, "acquire");
        assert_eq!(fresh.attempts, 1);
        assert!(fresh.ok);

        let lock = root.join("main.lock");
        fs::create_dir_all(&lock).unwrap();
        fs::write(lock.join("pid"), "4242\n").unwrap();
        let alive = BTreeSet::from([4242]);
        let busy = decide(&root, "main", &alive, false).unwrap();
        assert!(!busy.ok);
        assert_eq!(busy.action, "busy");
        assert_eq!(
            busy.error.as_deref(),
            Some("sweep: the main worktree is busy (pid 4242); wait for it, or use --name")
        );

        let stale = decide(&root, "main", &BTreeSet::new(), false).unwrap();
        assert!(stale.ok);
        assert_eq!(stale.action, "takeover");
        assert_eq!(stale.attempts, 2);
        let blocked = decide(&root, "main", &BTreeSet::new(), true).unwrap();
        assert!(!blocked.ok);
        assert_eq!(blocked.action, "blocked");
        assert_eq!(
            blocked.error.as_deref(),
            Some(format!("sweep: could not lock {}", lock.display()).as_str())
        );
        assert_eq!(tree(&root).len(), before.len() + 2);
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn arguments_are_bounded_and_never_touch_release_proofs() {
        let bad = |values: &[&str]| run(&arguments(values)).unwrap() == 2;
        assert!(bad(&["sweep-lock-status"]));
        assert!(bad(&["sweep-lock-status", "../x"]));
        assert!(bad(&["sweep-lock-status", "main", "--nope"]));
        assert!(bad(&["sweep-lock-status", "main", "--worktrees"]));
        assert!(bad(&["sweep-lock-status", "main", "--alive", "abc"]));
        assert!(bad(&[
            "sweep-lock-status",
            "main",
            "--worktrees",
            "a",
            "--worktrees",
            "b"
        ]));
        let built = build(&arguments(&[
            "sweep-lock-status",
            "main",
            "--worktrees",
            "unused",
            "--contended",
            "--json",
        ]))
        .unwrap();
        assert_eq!(built.value["advisory"], true);
        assert_eq!(built.value["release_eligible"], false);
        assert_eq!(built.value["mutates"], false);
    }
}
