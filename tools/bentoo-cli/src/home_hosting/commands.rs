// SPDX-License-Identifier: MIT
use super::*;
pub fn handles(command: &str) -> bool {
    command == "home-hosting-check"
}
pub fn run(args: &[String], default_root: &Path) -> Result<u8, crate::home_signing::ToolError> {
    execute(args, default_root).map_err(|e| crate::home_signing::ToolError {
        exit_code: 2,
        message: e.to_string(),
    })
}
fn execute(args: &[String], default_root: &Path) -> io::Result<u8> {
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
            "{}: bento/home hosting rules over {} paths ({})",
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
