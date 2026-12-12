// SPDX-License-Identifier: MIT
//! Git only compares two fresh local copies. It never opens the supplied
//! published repo's index, invokes hooks/filters, fetches or creates commits.
use super::*;
use std::{
    io::Read,
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};
fn drain(mut input: impl Read, limit: usize, overflow: &AtomicBool) -> io::Result<Vec<u8>> {
    let mut bytes = vec![];
    let mut chunk = [0; 8192];
    loop {
        let n = input.read(&mut chunk)?;
        if n == 0 {
            break;
        }
        let available = limit.saturating_sub(bytes.len());
        bytes.extend_from_slice(&chunk[..n.min(available)]);
        if n > available {
            overflow.store(true, Ordering::Release)
        }
    }
    Ok(bytes)
}
pub fn diff(stage: &Path) -> io::Result<Vec<u8>> {
    let empty = stage.join(".empty-git-config");
    tree::write_new(&empty, b"")?;
    // A fresh empty bare context prevents repository discovery and has neither
    // a worktree/index nor inherited per-directory attributes. These are local
    // review metadata, outside both compared trees; no commit is created.
    let repository = stage.join(".git-review");
    let repository_directory = crate::artifact_output::ensure_directory(&repository)?;
    for dir in ["objects", "refs", "info"] {
        fs::create_dir(repository.join(dir))?;
    }
    tree::write_new(&repository.join("HEAD"), b"ref: refs/heads/unused\n")?;
    tree::write_new(
        &repository.join("config"),
        b"[core]\nrepositoryformatversion = 0\nbare = true\n",
    )?;
    tree::write_new(&repository.join("info").join("attributes"), b"")?;
    let mut command = Command::new(std::env::var_os("BENTOO_GIT").unwrap_or_else(|| "git".into()));
    // Includes trace destinations and future Git-specific overrides: inherited
    // diagnostics must not write into either supposedly read-only input tree.
    for (name, _) in std::env::vars_os() {
        // Windows environment names are case-insensitive; remove lowercase
        // trace/config overrides too. Conservative ASCII folding is harmless
        // on other platforms and leaves no inherited Git-specific channel.
        if name
            .to_string_lossy()
            .to_ascii_uppercase()
            .starts_with("GIT_")
        {
            command.env_remove(name);
        }
    }
    command
        .current_dir(stage)
        .args([
            "--no-pager",
            "--literal-pathspecs",
            "-c",
            "core.fsmonitor=false",
            "-c",
            "core.hooksPath=",
            "-c",
            "core.autocrlf=false",
            "-c",
            "core.safecrlf=false",
            "-c",
            "core.attributesFile=.empty-git-config",
            "-c",
            "protocol.allow=never",
            "-c",
            "diff.external=",
            "-c",
            "color.ui=false",
            "diff",
            "--no-index",
            "--no-ext-diff",
            "--no-textconv",
            "--binary",
            "--",
            "published",
            "mirror",
        ])
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_COMMON_DIR")
        .env_remove("GIT_INDEX_FILE")
        .env_remove("GIT_OBJECT_DIRECTORY")
        .env_remove("GIT_ALTERNATE_OBJECT_DIRECTORIES")
        .env_remove("GIT_CONFIG_COUNT")
        .env_remove("GIT_CONFIG_PARAMETERS")
        .env_remove("GIT_EXTERNAL_DIFF")
        .env_remove("GIT_DIFF_OPTS")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_DIR", ".git-review")
        .env("GIT_CONFIG_GLOBAL", ".empty-git-config")
        .env("GIT_ATTR_NOSYSTEM", "1")
        .env(
            "GIT_CEILING_DIRECTORIES",
            stage
                .parent()
                .ok_or_else(|| invalid("Git diff stage has no parent"))?,
        )
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    repository_directory.check()?;
    let mut child = command.spawn()?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| invalid("Git diff stdout unavailable"))?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| invalid("Git diff stderr unavailable"))?;
    let overflow = Arc::new(AtomicBool::new(false));
    let f = overflow.clone();
    let out = std::thread::spawn(move || drain(stdout, 128 << 20, &f));
    let f = overflow.clone();
    let err = std::thread::spawn(move || drain(stderr, 64 << 10, &f));
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Ok(status),
            Ok(None)
                if !overflow.load(Ordering::Acquire)
                    && start.elapsed() < Duration::from_secs(60) =>
            {
                std::thread::sleep(Duration::from_millis(10))
            }
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                break Err(invalid("local Git diff exceeded its time/byte bound"));
            }
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                break Err(e);
            }
        }
    };
    let out = out
        .join()
        .map_err(|_| invalid("Git diff output reader panicked"))??;
    let err = err
        .join()
        .map_err(|_| invalid("Git diff diagnostic reader panicked"))??;
    let status = status?;
    if overflow.load(Ordering::Acquire) || !matches!(status.code(), Some(0 | 1)) || !err.is_empty()
    {
        return Err(invalid(format!(
            "local Git diff refused: {}",
            String::from_utf8_lossy(&err)
        )));
    }
    Ok(out)
}
