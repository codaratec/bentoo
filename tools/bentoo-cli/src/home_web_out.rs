// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native counterpart of the home/web output-placement rig.
//! Reuses the pinned folder-identity containment rules in
//! `home_release::paths` (device/inode identity, not path text): symlinks,
//! case variants, `..hw` children, dangling symlinks and sibling look-alikes
//! are all decided by OS identity. The native preparation is read-only: it
//! never creates or empties an output folder.
use crate::home_release::{holds_earlier_build, prepare_home_web_out, within};
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path};

const SOURCE: &str = "scripts/test-home-web-out.mjs";
const PIN: &str = "f04e8da17a531c395c0e62d9c80033fa3c59f7d14887f7cc81895453ce5cbdaf";
const ORACLE: &str = "scripts/home-web-release.mjs";
const ORACLE_PIN: &str = "a85f7afec9973b11f775992759d1008f9e210414a4780e44c7e5e632cec9db22";
const BUILD_JSON: &str =
    r#"{"libraryOrigin":"x","frameOrigin":"y","dev":true,"testKey":true,"histories":[]}"#;

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}
fn pin(source: &str) -> String {
    format!(
        "{:x}",
        Sha256::digest(source.replace("\r\n", "\n").as_bytes())
    )
}
fn symlink_dir(target: &Path, link: &Path) -> io::Result<()> {
    #[cfg(windows)]
    {
        std::os::windows::fs::symlink_dir(target, link)
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(target, link)
    }
}

pub fn handles(command: &str) -> bool {
    command == "test-home-web-out"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(invalid(format!("unexpected argument: {other}"))),
        }
    }
    for (file, want) in [(SOURCE, PIN), (ORACLE, ORACLE_PIN)] {
        let src = fs::read_to_string(root.join(file))?;
        if pin(&src) != want {
            return Err(invalid(format!(
                "{file} changed; review its body before updating the pin"
            )));
        }
    }

    let work = std::env::temp_dir().join(format!("bento-home-web-out-{}", std::process::id()));
    let result = (|| -> io::Result<Vec<(bool, String)>> {
        let _ = fs::remove_dir_all(&work);
        fs::create_dir_all(&work)?;
        let mk = |parts: &[&str]| -> io::Result<std::path::PathBuf> {
            let dir = parts.iter().fold(work.clone(), |p, name| p.join(name));
            fs::create_dir_all(&dir)?;
            Ok(dir)
        };
        let mut results: Vec<(bool, String)> = vec![];
        let mut ok = |cond: bool, message: String| {
            println!("  {}    {}", if cond { "ok  " } else { "FAIL" }, message);
            results.push((cond, message));
        };

        println!("=== within: by folder identity");
        let site = mk(&["site"])?;
        let elsewhere = mk(&["elsewhere"])?;
        symlink_dir(&site, &elsewhere.join("link"))?;
        let case_insensitive = work.join("SITE").exists();

        ok(
            within(&site.join("hw"), &site)? && within(&site, &site)?,
            "a child of the site, and the site itself, are inside".into(),
        );
        ok(
            within(&site.join("..hw"), &site)?,
            "a child named ..hw is inside".into(),
        );
        ok(
            within(&elsewhere.join("link").join("hw"), &site)?,
            "a path through a symlink to the site is inside".into(),
        );
        ok(
            within(&work.join("SITE").join("hw"), &site)? == case_insensitive,
            format!(
                "a case variant is inside exactly when the disk is case-insensitive ({} here)",
                if case_insensitive {
                    "it is"
                } else {
                    "it is not"
                }
            ),
        );
        ok(
            !within(&work.join("site.home-web"), &site)?
                && !within(&work.join("sitex").join("hw"), &site)?,
            "positive control: the <site>.home-web sibling and a look-alike name are outside"
                .into(),
        );
        ok(
            within(&site, &work)? && !within(&work, &site)?,
            "containment runs one way: the parent holds the site, not the reverse".into(),
        );
        ok(
            !within(&work.join("x"), &work.join("no-such-folder"))?,
            "nothing is inside a folder that does not exist".into(),
        );
        {
            let fresh = mk(&["dg", "site"])?;
            let dg = mk(&["dg"])?;
            symlink_dir(&fresh.join("releases"), &dg.join("dl"))?;
            let error = within(&dg.join("dl").join("hw"), &fresh)
                .err()
                .map(|e| e.to_string())
                .unwrap_or_default();
            ok(
                error.contains("symlink to nothing"),
                "a path through a symlink to a folder that does not exist yet (inside the site) is refused".into(),
            );
            ok(
                !within(&dg.join("site.home-web"), &fresh)?,
                "positive control: a new sibling beside it is still outside".into(),
            );
        }

        if cfg!(target_os = "macos") && Path::new("/System/Volumes/Data").exists() {
            println!("  home-web out: macOS firmlink row requires a Darwin firmlink mutant harness; see the original rig on the home-ios job");
        } else {
            println!("  home-web out: SKIPPED — the /System/Volumes/Data firmlink exists only on macOS (the home-ios job runs this row)");
        }

        println!("\n=== prepareHomeWebOut");
        let pub_dir = mk(&["published"])?;
        let build = |dir: &str, extra: &[(&str, &str)]| -> io::Result<()> {
            mk(&[dir])?;
            fs::write(work.join(dir).join("build.json"), BUILD_JSON)?;
            for (name, content) in extra {
                fs::write(work.join(dir).join(name), content)?;
            }
            Ok(())
        };
        let prep = |out: &Path| -> String {
            match prepare_home_web_out(&site, out, Some(&pub_dir)) {
                Ok(plan) => {
                    assert!(!plan.writes_performed);
                    String::new()
                }
                Err(error) => error.to_string(),
            }
        };

        let inside_site = site.join("hw");
        let msg = prep(&inside_site);
        ok(
            msg.contains("inside the site") && !inside_site.exists(),
            "an output inside the site: refused, nothing created in it".into(),
        );
        ok(
            prep(&work).contains("contains the site"),
            "an output containing the site: refused".into(),
        );
        let inside_pub = pub_dir.join("hw");
        let msg = prep(&inside_pub);
        ok(
            msg.contains("inside the published tree") && !inside_pub.exists(),
            "an output inside the published tree: refused, nothing created in it".into(),
        );
        {
            let site2 = mk(&["outer", "site2"])?;
            let pub_inside = mk(&["outer", "pubhome", "published"])?;
            let msg = prepare_home_web_out(
                &site2,
                &work.join("outer").join("pubhome"),
                Some(&pub_inside),
            )
            .err()
            .map(|e| e.to_string())
            .unwrap_or_default();
            ok(
                msg.contains("contains the published tree"),
                "an output containing the published tree: refused".into(),
            );
        }
        {
            let bogus = mk(&["bogus"])?;
            fs::write(bogus.join("CANARY"), b"keep")?;
            fs::write(bogus.join("build.json"), b"{}")?;
            ok(
                !holds_earlier_build(&bogus)
                    && prep(&bogus).contains("holds something other")
                    && bogus.join("CANARY").exists(),
                "a folder whose build.json is not a build's: refused, kept".into(),
            );
        }
        {
            let earlier = mk(&["earlier"])?;
            build("earlier", &[("index.html", "old")])?;
            let plan = prepare_home_web_out(&site, &earlier, Some(&pub_dir))?;
            ok(
                holds_earlier_build(&earlier) && plan.earlier_build && !plan.writes_performed,
                "positive control: an earlier build is accepted by the read-only native plan"
                    .into(),
            );
            let fresh = work.join("fresh");
            let plan = prepare_home_web_out(&site, &fresh, Some(&pub_dir))?;
            ok(
                !plan.earlier_build && !plan.writes_performed && !fresh.exists(),
                "positive control: a new folder is accepted, and not created here".into(),
            );
        }
        Ok(results)
    })();
    let _ = fs::remove_dir_all(&work);
    let results = result?;

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    println!("\n{passed}/{} checks passed", results.len());
    if machine {
        println!(
            "{}",
            serde_json::json!({
                "command": "test-home-web-out",
                "passed": passed,
                "checks": results.len(),
                "failures": results.len() - passed
            })
        );
    }
    if passed != results.len() {
        return Err(invalid("home/web output placement checks failed"));
    }
    Ok(())
}
