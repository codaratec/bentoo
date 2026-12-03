// SPDX-License-Identifier: MIT
use super::*;
pub fn handles(command: &str) -> bool {
    matches!(command, "home-hosting-check" | "id-hosting-check")
}
pub fn run(args: &[String], default_root: &Path) -> Result<u8, crate::home_signing::ToolError> {
    execute(args, default_root).map_err(|e| crate::home_signing::ToolError {
        exit_code: 2,
        message: e.to_string(),
    })
}
fn execute(args: &[String], default_root: &Path) -> io::Result<u8> {
    if args.first().is_some_and(|s| s == "id-hosting-check") {
        return identity(args, default_root);
    }
    if args.first().is_none_or(|s| !handles(s)) {
        return Err(invalid("expected home-hosting-check"));
    }
    let mut dir = None;
    let mut root = default_root.to_path_buf();
    let mut json_mode = false;
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--json" => json_mode = true,
            "--root" => {
                i += 1;
                root = evidence::absolute(
                    args.get(i)
                        .filter(|s| !s.starts_with('-'))
                        .ok_or_else(|| invalid("--root requires a value"))?,
                )?;
            }
            s if !s.starts_with('-') && dir.is_none() => {
                dir = Some((s.to_string(), evidence::absolute(s)?))
            }
            s => return Err(invalid(format!("unknown home-hosting-check argument: {s}"))),
        }
        i += 1;
    }
    let (raw, dir) =
        dir.ok_or_else(|| invalid("usage: home-hosting-check DIR (a home/web build)"))?;
    let Some(result) = home_web_hosting_problems(&root, &dir)? else {
        return Err(invalid(format!(
            "{raw} is not a home/web build (no library/index.html and library/_headers)"
        )));
    };
    if json_mode {
        println!(
            "{}",
            serde_json::to_string_pretty(&result).map_err(invalid)?
        );
    } else {
        for p in &result.problems {
            println!("  FAIL  {p}");
        }
        println!(
            "{}: bentoo/home hosting rules over {} paths ({})",
            if result.problems.is_empty() {
                "ok"
            } else {
                "FAIL"
            },
            result.paths.len(),
            result.paths.join(" ")
        );
    }
    Ok(u8::from(!result.problems.is_empty()))
}
fn identity(args: &[String], default_root: &Path) -> io::Result<u8> {
    let mut values: BTreeMap<&str, &str> = BTreeMap::new();
    let (mut live, mut json_mode) = (false, false);
    let (mut zones, mut paths) = (vec![], vec![]);
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--live" => live = true,
            "--json" => json_mode = true,
            flag @ ("--site"
            | "--zone"
            | "--signin"
            | "--void"
            | "--path"
            | "--allow-unreachable"
            | "--observations"
            | "--root") => {
                let value = args
                    .get(i + 1)
                    .filter(|s| !s.is_empty() && !s.starts_with("--"))
                    .ok_or_else(|| invalid(format!("{flag} requires a value")))?;
                if flag == "--zone" {
                    zones.push(value.as_str());
                } else if flag == "--path" {
                    paths.push(value.as_str());
                } else {
                    values.entry(flag).or_insert(value);
                }
                i += 1;
            }
            s => return Err(invalid(format!("unknown id-hosting-check option: {s}"))),
        }
        i += 1;
    }
    if live && values.contains_key("--observations") {
        return Err(invalid("--live and --observations are separate modes; recorded observations are not live evidence"));
    }
    let root = values
        .get("--root")
        .map(|s| evidence::absolute(s))
        .transpose()?
        .unwrap_or_else(|| default_root.to_path_buf());
    let mut reads = evidence::ReadSet::new(&root)?;
    let mut rows = repo::repo(&mut reads, &root)?;
    if let Some(site) = values.get("--site") {
        let site_path = evidence::absolute(site)?;
        let mut result = repo::scan(&mut reads, &site_path, None, site)?;
        if result.checked == 0 {
            result.fails.push(format!(
                "{site} holds no files: a pass here would be vacuous"
            ));
        }
        rows.push(Row::plain(
            "apex-staged",
            "the staged bento.page tree carries no passkey association",
            result.checked,
            result.fails,
        ));
    }
    let mut hosts = default_hosts();
    if let Some(signin) = values.get("--signin") {
        hosts.insert("signin".into(), signin.to_string());
    }
    let mut listings = vec![];
    for zone in zones {
        listings.push((
            zone.to_string(),
            reads.text(&evidence::absolute(zone)?, 16 * 1024 * 1024)?,
        ));
    }
    let mut observations = None;
    let recorded = values.get("--observations");
    if live || recorded.is_some() {
        let void = values.get("--void").copied().unwrap_or(VOID_PATH);
        if !void.starts_with('/') {
            return Err(invalid("--void wants the void page's path, /..."));
        }
        let mut extra = vec![];
        for path in paths {
            let (role, p) = path.split_once(':').ok_or_else(|| {
                invalid("--path wants ROLE:/path with ROLE one of rp, signin, home, apex")
            })?;
            if !hosts.contains_key(role) || !p.starts_with('/') {
                return Err(invalid(
                    "--path wants ROLE:/path with ROLE one of rp, signin, home, apex",
                ));
            }
            extra.push((role.into(), p.into()));
        }
        let obs = if let Some(file) = recorded {
            let raw = reads.text(&evidence::absolute(file)?, 16 * 1024 * 1024)?;
            serde_json::from_str::<Vec<Value>>(&raw).map_err(invalid)?
        } else {
            transport::gather(
                &hosts,
                &GatherOptions {
                    extra_paths: extra,
                    void_path: Some(void.into()),
                    label: None,
                },
            )?
        };
        let options = EvaluationOptions {
            live: true,
            hosts: hosts.clone(),
            void_path: Some(void.into()),
            allow_unreachable: values
                .get("--allow-unreachable")
                .copied()
                .unwrap_or("")
                .split(',')
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect(),
        };
        rows.extend(evaluate(&obs, &options)?);
        observations = Some(obs);
    }
    rows.extend(zone_rows(&listings, live || recorded.is_some(), &hosts)?);
    reads.verify()?;
    let failed = rows.iter().filter(|r| !r.fails.is_empty()).count();
    if json_mode {
        println!("{}",serde_json::to_string_pretty(&json!({"command":"id-hosting-check","mode":if live{"live"}else if recorded.is_some(){"observations"}else{"repo"},"networkPerformed":live,"rows":rows,"observations":observations,"inputs":reads.snapshot.receipts(),"published":false})).map_err(invalid)?);
    } else {
        for row in &rows {
            println!(
                "{}  {:<22} {} [{} checked]",
                if row.fails.is_empty() { "ok  " } else { "FAIL" },
                row.id,
                row.title,
                row.checked
            );
            for failure in &row.fails {
                println!("        - {failure}");
            }
            for note in row.notes.as_deref().unwrap_or(&[]) {
                println!("        · {note}");
            }
        }
        if failed == 0 {
            println!("all {} rows hold", rows.len());
        } else {
            println!("{failed} row(s) failed");
        }
    }
    Ok(u8::from(failed != 0))
}
