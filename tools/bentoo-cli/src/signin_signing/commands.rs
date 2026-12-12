// SPDX-License-Identifier: MIT
use super::*;
pub fn handles(command: &str) -> bool {
    command == "sign-signin-served"
}
struct Parsed {
    root: PathBuf,
    plan: CommandPlan,
    backup: Option<PathBuf>,
    json: bool,
}
fn absolute(s: &str) -> io::Result<PathBuf> {
    let p = PathBuf::from(s);
    Ok(if p.is_absolute() {
        p
    } else {
        std::env::current_dir()?.join(p)
    })
}
fn parse(args: &[String], default_root: &Path) -> Result<Parsed, ToolError> {
    if args.first().is_none_or(|s| !handles(s)) {
        return Err(refused("expected sign-signin-served"));
    }
    let mut values = BTreeMap::new();
    let (mut first, mut dev, mut json) = (false, false, false);
    let mut withdraw = vec![];
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--first" => first = true,
            "--dev" => dev = true,
            "--json" => {
                if json {
                    return Err(refused("duplicate --json"));
                }
                json = true;
            }
            flag @ ("--root" | "--key" | "--out" | "--held" | "--dir" | "--origin" | "--at"
            | "--withdraw" | "--backup-dir") => {
                let value = args
                    .get(i + 1)
                    .filter(|s| !s.is_empty() && !s.starts_with("--"))
                    .ok_or_else(|| refused(format!("{flag} is missing its value")))?;
                if flag == "--withdraw" {
                    withdraw.push(value.clone());
                } else {
                    values.insert(flag, value.as_str());
                }
                i += 1;
            }
            flag => {
                return Err(refused(format!(
                    "unknown sign-signin-served option: {flag}"
                )))
            }
        }
        i += 1;
    }
    let root = values
        .get("--root")
        .map(|s| absolute(s))
        .transpose()?
        .unwrap_or_else(|| default_root.into());
    let key = absolute(values.get("--key").ok_or_else(|| {
        refused("--key is required; no implicit private key location is searched")
    })?)?;
    let output = absolute(
        values
            .get("--out")
            .ok_or_else(|| refused("--out <file> is required"))?,
    )?;
    let dir = values.get("--dir").map(|s| absolute(s)).transpose()?;
    let held = values.get("--held").map(|s| absolute(s)).transpose()?;
    let backup = values
        .get("--backup-dir")
        .map(|s| absolute(s))
        .transpose()?;
    let at = shared::clock_iso(values.get("--at").copied())?;
    let artifacts = sign(
        &root,
        &SigningOptions {
            key: &key,
            held: held.as_deref(),
            dir: dir.as_deref(),
            origin: values.get("--origin").copied(),
            first,
            dev,
            withdraw: &withdraw,
            at: &at,
        },
    )?;
    Ok(Parsed {
        root,
        plan: CommandPlan {
            kind: shared::Kind::Served,
            artifacts,
            output: Some(output),
            key_path: key,
            scripts_dir: None,
        },
        backup,
        json,
    })
}
pub fn plan(args: &[String], default_root: &Path) -> Result<CommandPlan, ToolError> {
    Ok(parse(args, default_root)?.plan)
}
pub fn run(args: &[String], default_root: &Path) -> Result<(), ToolError> {
    let parsed = parse(args, default_root)?;
    let emission = shared::write_plan(&parsed.root, &parsed.plan, parsed.backup.as_deref())?;
    match emission {
        shared::Emission::Written(mut report) => {
            report.command = "sign-signin-served";
            if parsed.json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&report).map_err(io::Error::from)?
                );
            } else {
                println!(
                    "sign-signin-served: wrote {} (sha256 {}; {:?}); evidence {}",
                    report.artifact.target.display(),
                    report.artifact.after_sha256,
                    report.artifact.mode,
                    report.artifact.archive.display()
                );
            }
        }
        shared::Emission::PublicEnvelope(_) => {
            return Err(refused("sign-signin-served requires local --out"))
        }
    }
    Ok(())
}
