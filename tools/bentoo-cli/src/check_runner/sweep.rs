// SPDX-License-Identifier: MIT
//! Native sweep bookkeeping. A selected partial run never becomes a release
//! certificate; this module never checks out, cleans, publishes or signs.
use super::*;
#[derive(Debug, Clone, Serialize)]
pub struct SinceGreen {
    pub commits: Vec<String>,
    pub green: Option<String>,
}
#[derive(Debug, Clone, Serialize)]
pub struct BisectResult {
    pub sha: String,
    pub checked: Vec<Probe>,
}
#[derive(Debug, Clone, Serialize)]
pub struct Probe {
    pub sha: String,
    pub bad: bool,
}
fn sha(value: &str) -> io::Result<()> {
    if !matches!(value.len(), 40 | 64) || !value.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(invalid("sweep commit must be a full object ID"));
    }
    Ok(())
}
fn scope(value: &str) -> io::Result<()> {
    if value == "all"
        || value
            .strip_prefix("release-")
            .is_some_and(|app| crate::runtime::APPS.contains(&app))
    {
        Ok(())
    } else {
        Err(invalid("invalid sweep scope"))
    }
}
pub fn result_file(directory: &Path, commit: &str, run_scope: &str) -> io::Result<PathBuf> {
    sha(commit)?;
    scope(run_scope)?;
    Ok(directory.join(if run_scope == "all" {
        format!("{commit}.native.json")
    } else {
        format!("{commit}.{run_scope}.native.json")
    }))
}
pub fn read_result(
    directory: &Path,
    commit: &str,
    run_scope: &str,
) -> io::Result<Option<RunReport>> {
    let path = result_file(directory, commit, run_scope)?;
    let meta = match fs::symlink_metadata(&path) {
        Ok(meta) => meta,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    if meta.file_type().is_symlink() || !meta.is_file() || meta.len() > 32 * 1024 * 1024 {
        return Err(invalid("sweep receipt must be a bounded regular file"));
    }
    let report: RunReport = serde_json::from_slice(&fs::read(path)?).map_err(invalid)?;
    if report.commit != commit || report.scope != run_scope || report.format != 1 {
        return Err(invalid(
            "sweep receipt identity does not match its filename",
        ));
    }
    Ok(Some(report))
}
pub fn remember(directory: &Path, report: &RunReport) -> io::Result<PathBuf> {
    let path = result_file(directory, &report.commit, &report.scope)?;
    // Historical Node sweep files are deliberately never accepted or replaced.
    // Unique native evidence is append-only; replacing a receipt requires the
    // caller to choose another owned result directory, not delete an old pass.
    if path.exists() {
        return Err(invalid(
            "native sweep result already exists; select another result directory",
        ));
    }
    evidence::write_json(&path, report)?;
    Ok(path)
}
pub fn valid_release_proof(report: &RunReport, commit: &str, app: Option<&str>) -> bool {
    let hash = |value: &str| {
        value.len() == 64
            && value
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    };
    report.format == 1
        && report.commit == commit
        && report.ok
        && report.complete
        && report.release_eligible
        && !report.dry_run
        && report.cache_policy == "no-pass-reuse"
        && report.diagnostics.is_empty()
        && !report.results.is_empty()
        && report.results.iter().all(|r| {
            r.status == Status::Passed
                && !r.flaky
                && r.rerun.is_none()
                && hash(&r.key)
                && r.log_sha256.as_deref().is_some_and(hash)
        })
        && report.providers.iter().all(|r| r.status == Status::Passed)
        && hash(&report.source_sha256)
        && hash(&report.staged_source_sha256)
        && hash(&report.staged_artifacts_sha256)
        && hash(&report.definition_sha256)
        && hash(&report.executable_sha256)
        && hash(&report.recipe_sha256)
        && hash(&report.environment_sha256)
        && ((report.scope == "all" && report.mode == Mode::Full && report.omitted.is_empty())
            || (app.is_some_and(|app| report.scope == format!("release-{app}"))
                && report.mode == Mode::Release
                && report.base.is_some()))
}
pub fn is_green(directory: &Path, commit: &str, app: Option<&str>) -> io::Result<bool> {
    sha(commit)?;
    if let Some(app) = app {
        if !crate::runtime::APPS.contains(&app) {
            return Err(invalid("unknown release application"));
        }
    }
    if read_result(directory, commit, "all")?
        .as_ref()
        .is_some_and(|report| valid_release_proof(report, commit, app))
    {
        return Ok(true);
    }
    if let Some(app) = app {
        if read_result(directory, commit, &format!("release-{app}"))?
            .as_ref()
            .is_some_and(|report| valid_release_proof(report, commit, Some(app)))
        {
            return Ok(true);
        }
    }
    Ok(false)
}
pub fn summary_line(report: Option<&RunReport>) -> String {
    let Some(report) = report else {
        return "native sweep: none".into();
    };
    let mut counts = BTreeMap::new();
    for result in &report.results {
        *counts.entry(format!("{:?}", result.status)).or_insert(0) += 1;
    }
    let failed = report
        .results
        .iter()
        .filter(|r| r.status != Status::Passed)
        .map(|r| {
            format!(
                "{}{}",
                r.id,
                if r.flaky {
                    " (flaky: passed alone)"
                } else {
                    ""
                }
            )
        })
        .collect::<Vec<_>>();
    format!(
        "native {} {}: {} ({} passed, {} not passed; {} ms; release eligible: {}){}",
        report.scope,
        &report.commit[..report.commit.len().min(9)],
        if report.ok {
            "passed selected native checks"
        } else {
            "RED"
        },
        counts.get("Passed").unwrap_or(&0),
        report.results.len() - counts.get("Passed").copied().unwrap_or(0),
        report.milliseconds,
        report.release_eligible,
        if failed.is_empty() {
            String::new()
        } else {
            format!(": {}", failed.join("; "))
        }
    )
}
pub fn since_green(
    root: &Path,
    git: &Path,
    directory: &Path,
    commit: &str,
    limit: usize,
) -> io::Result<SinceGreen> {
    sha(commit)?;
    if limit == 0 || limit > 10_000 {
        return Err(invalid("invalid sweep history limit"));
    }
    let text = String::from_utf8(evidence::git(
        root,
        git,
        &[
            "rev-list",
            "--first-parent",
            &format!("--max-count={limit}"),
            commit,
        ],
    )?)
    .map_err(invalid)?;
    let mut after = vec![];
    for line in text.lines() {
        sha(line)?;
        if line != commit && is_green(directory, line, None)? {
            after.reverse();
            return Ok(SinceGreen {
                commits: after,
                green: Some(line.into()),
            });
        }
        after.push(line.into());
    }
    after.reverse();
    Ok(SinceGreen {
        commits: after,
        green: None,
    })
}
pub fn bisect<F>(commits: &[String], mut is_bad: F) -> io::Result<BisectResult>
where
    F: FnMut(&str) -> io::Result<bool>,
{
    if commits.is_empty() {
        return Err(invalid("cannot bisect an empty commit range"));
    }
    let mut low = 0;
    let mut high = commits.len() - 1;
    let mut checked = vec![];
    // The newest commit is expected to be bad, but verify that precondition
    // instead of naming a false first-bad result for an all-green range.
    if !is_bad(&commits[high])? {
        return Err(invalid("bisect range has no known bad newest commit"));
    }
    checked.push(Probe {
        sha: commits[high].clone(),
        bad: true,
    });
    while low < high {
        let mid = (low + high) / 2;
        let bad = is_bad(&commits[mid])?;
        checked.push(Probe {
            sha: commits[mid].clone(),
            bad,
        });
        if bad {
            high = mid;
        } else {
            low = mid + 1;
        }
    }
    Ok(BisectResult {
        sha: commits[high].clone(),
        checked,
    })
}
