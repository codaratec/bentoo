// SPDX-License-Identifier: MIT
//! Explicit Chrome oracle for the read-only sweep worktree/lock layout. The
//! original naming expressions execute from the pinned `scripts/sweep.mjs`
//! bytes; no worktree is created, no lock is taken and no receipt is written.
#![cfg(test)]
use super::*;
use crate::browser::Browser;
use sha2::{Digest, Sha256};
use std::path::Path;

const PIN: &str = "167c9508db420c131486dfb77cb59345af6664913af6a8014492f22a02dd6a78";

fn arguments(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| (*value).to_owned()).collect()
}

fn pure_source() -> io::Result<String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let raw = fs::read_to_string(root.join("scripts/sweep.mjs"))?;
    let normalized = raw.replace("\r\n", "\n");
    let hash = Sha256::digest(normalized.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    if hash != PIN {
        return Err(invalid("original sweep authority changed; review the worktree/lock naming oracle before updating the pin"));
    }
    Ok(normalized)
}

fn block(source: &str, start_marker: &str, end_marker: &str) -> io::Result<String> {
    let start = source
        .find(start_marker)
        .ok_or_else(|| invalid("missing original sweep block"))?;
    let rest = &source[start..];
    let end = rest
        .find(end_marker)
        .ok_or_else(|| invalid("missing original sweep block end"))?;
    Ok(rest[..end].trim_end().to_owned())
}

fn statement(source: &str, marker: &str) -> io::Result<String> {
    let start = source
        .find(marker)
        .ok_or_else(|| invalid("missing original sweep statement"))?;
    let end = source[start..]
        .find('\n')
        .map(|offset| start + offset)
        .unwrap_or(source.len());
    Ok(source[start..end].trim().to_owned())
}

fn module_source(source: &str) -> io::Result<String> {
    let constants = block(source, "const ROOT = resolve(", "const git =")?;
    let result_file = block(source, "/** A result's file:", "/** One line for a result.")
        .map(|text| text.replace("export ", ""))?;
    let worktree = statement(source, "  const dir = join(WT_ROOT, name)")?;
    let lock = statement(source, "  const dir = join(WT_ROOT, `${name}.lock`)")?;
    let logs = statement(source, "  const logs = join(CACHE, 'sweep-logs'")?;
    let pid_line = statement(source, "writeFileSync(join(dir, 'pid')")?;
    let pid = pid_line
        .strip_prefix("writeFileSync(")
        .and_then(|value| value.strip_suffix(", String(process.pid))"))
        .ok_or_else(|| invalid("original sweep pid path expression changed"))?;
    Ok(format!(
        "{constants}\n{result_file}\nexport const layout = (name, sha, stamp) => {{\n  const worktree = (() => {{\n    {worktree}\n    return dir\n  }})();\n  const lock = (() => {{\n    {lock}\n    return dir\n  }})();\n  const dir = lock;\n  const logs = (() => {{\n    {logs}\n    return logs\n  }})();\n  return {{\n    sweeps: SWEEPS,\n    wt_root: WT_ROOT,\n    worktree,\n    lock,\n    pid_file: {pid},\n    result_all: resultFile(sha, SWEEPS, 'all'),\n    result_release: Object.fromEntries(APPS.map(app => [app, resultFile(sha, SWEEPS, `release-${{app}}`)])),\n    logs,\n  }};\n}};\nexport {{APPS, resultFile}};\n"
    ))
}

#[test]
#[ignore = "requires Chrome; original sweep naming expressions are advisory only"]
fn chrome_original_sweep_worktree_layout_matches_native_reader() {
    let source = pure_source().unwrap();
    let module = module_source(&source).unwrap();
    let commit = "a".repeat(40);
    let name = "main";
    let stamp = "2026-12-09T10-11-12-000Z";
    let cache = "cache";
    let worktrees = "wt";
    let separator = if cfg!(windows) { "\\" } else { "/" };
    let expression = format!(
        r#"(async()=>{{
const SEP={sep};
const CACHE_VALUE={cache};
const WT_VALUE={worktrees};
globalThis.join=(...parts)=>parts.filter(Boolean).join(SEP);
globalThis.cacheRoot=()=>CACHE_VALUE;
globalThis.homedir=()=>'';
globalThis.resolve=(...parts)=>parts.join(SEP);
globalThis.dirname=()=>'';
globalThis.fileURLToPath=()=>'';
globalThis.process={{env:{{BENTO_SWEEP_WORKTREES:WT_VALUE}}}};
const url=URL.createObjectURL(new Blob([{source}],{{type:'text/javascript'}}));
const mod=await import(url);URL.revokeObjectURL(url);
return mod.layout({name},{sha},{stamp});
}})()"#,
        sep = serde_json::to_string(separator).unwrap(),
        cache = serde_json::to_string(cache).unwrap(),
        worktrees = serde_json::to_string(worktrees).unwrap(),
        source = serde_json::to_string(&module).unwrap(),
        name = serde_json::to_string(name).unwrap(),
        sha = serde_json::to_string(&commit).unwrap(),
        stamp = serde_json::to_string(stamp).unwrap()
    );

    let browser = Browser::launch().unwrap();
    let mut page = browser.page().unwrap();
    let actual = page.evaluate(&expression).unwrap();
    let args = arguments(&[
        "sweep-worktree-plan",
        &commit,
        "--name",
        name,
        "--worktrees",
        worktrees,
        "--cache",
        cache,
        "--stamp",
        stamp,
        "--json",
    ]);
    let native = build(&args).unwrap().plan;
    let mut assertions = 0usize;
    let mut failures = Vec::new();
    for field in [
        "sweeps",
        "wt_root",
        "worktree",
        "lock",
        "pid_file",
        "result_all",
        "result_release",
        "logs",
    ] {
        assertions += 1;
        if native[field] != actual[field] {
            failures.push(format!(
                "{field}: native {} != original {}",
                native[field], actual[field]
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert_eq!(assertions, 8);
}
