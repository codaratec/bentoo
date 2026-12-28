// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native counterpart of the publish deletion-gate rig.
//! Reuses the pinned read-only site-inventory algorithms to prove that a
//! missing artifact trips the gate, an excluded path is not a deletion, and
//! superseded language packs are replacements rather than losses. This is a
//! decision-gate conformance rig; it never publishes or deletes `site/`.
use crate::site_inventory::{
    check_authority, group_deletions, planned_deletions, superseded_packs, walk,
};
use sha2::{Digest, Sha256};
use std::{collections::HashMap, fs, io, path::Path};

const SOURCE: &str = "scripts/test-publish-gate.mjs";
const PIN: &str = "42d7c9612ed908070b54c31ded28dd4662e15ab22652d6c6ccea15714a1901f4";

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}
fn pin(source: &str) -> String {
    format!(
        "{:x}",
        Sha256::digest(source.replace("\r\n", "\n").as_bytes())
    )
}
fn tree(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_string()).collect()
}

pub fn handles(command: &str) -> bool {
    command == "test-publish-gate"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(invalid(format!("unexpected argument: {other}"))),
        }
    }
    let src = fs::read_to_string(root.join(SOURCE))?;
    if pin(&src) != PIN {
        return Err(invalid(format!(
            "{SOURCE} changed; review its body before updating the pin"
        )));
    }
    check_authority(root)?;

    let published = tree(&[
        "index.html",
        "CNAME",
        ".nojekyll",
        "agents.md",
        "LICENSE",
        "releases/slides/Bento_Slides.bento.html",
        "releases/slides/manifest.json",
        "releases/slides/packs.json",
        "releases/slides/packs/bento-slides-1.0.13-ko.pack.json",
        "releases/slides/packs/bento-slides-1.0.13-ru.pack.json",
        "slides/index.html",
        "gallery/orbital-dark-immersive.bento.html",
        "guestbook/index.html",
        "guestbook.bento.html",
        "skills/bento-slides/SKILL.md",
    ]);
    let spaces_staged = tree(&[
        "index.html",
        "CNAME",
        ".nojekyll",
        "releases/spaces/Bento_Spaces.bento.html",
        "releases/spaces/manifest.json",
        "spaces/index.html",
    ]);
    let slides_1014 = tree(&[
        "index.html",
        "CNAME",
        ".nojekyll",
        "agents.md",
        "LICENSE",
        "releases/slides/Bento_Slides.bento.html",
        "releases/slides/manifest.json",
        "releases/slides/packs.json",
        "releases/slides/packs/bento-slides-1.0.14-ko.pack.json",
        "releases/slides/packs/bento-slides-1.0.14-ru.pack.json",
        "slides/index.html",
        "gallery/orbital-dark-immersive.bento.html",
        "guestbook/index.html",
        "guestbook.bento.html",
        "skills/bento-slides/SKILL.md",
    ]);

    let mut results: Vec<(bool, String)> = vec![];
    let mut ok = |cond: bool, message: String| {
        println!("  {}    {}", if cond { "ok  " } else { "FAIL" }, message);
        results.push((cond, message));
    };

    let spaces_deletions = planned_deletions(&published, &spaces_staged, &[".git".into()]);
    ok(
        spaces_deletions.len() == 12,
        format!(
            "a spaces-shaped publish is reported as deleting 12 live files (got {})",
            spaces_deletions.len()
        ),
    );
    for critical in [
        "releases/slides/manifest.json",
        "releases/slides/packs.json",
        "releases/slides/Bento_Slides.bento.html",
        "releases/slides/packs/bento-slides-1.0.13-ko.pack.json",
    ] {
        ok(
            spaces_deletions.iter().any(|p| p == critical),
            format!("the update/pack channel artifact {critical} is caught"),
        );
    }

    ok(
        planned_deletions(&published, &published, &[".git".into()]).is_empty(),
        "republishing exactly what is live deletes nothing".into(),
    );

    let no_guestbook_deck: Vec<String> = published
        .iter()
        .filter(|p| p.as_str() != "guestbook.bento.html")
        .cloned()
        .collect();
    ok(
        planned_deletions(
            &published,
            &no_guestbook_deck,
            &[".git".into(), "guestbook.bento.html".into()],
        )
        .is_empty(),
        "a path excluded from the mirror is not counted as a deletion".into(),
    );
    ok(
        planned_deletions(&published, &no_guestbook_deck, &[".git".into()])
            .iter()
            .any(|p| p == "guestbook.bento.html"),
        "the same path IS a deletion when it is not excluded — the exclusion is doing the work"
            .into(),
    );
    ok(
        planned_deletions(&published, &[], &[".git".into(), "releases".into()])
            .iter()
            .all(|p| !p.starts_with("releases/")),
        "excluding a directory covers everything under it".into(),
    );
    ok(
        planned_deletions(&published, &[], &[".git".into(), "guestbook".into()])
            .iter()
            .any(|p| p == "guestbook.bento.html"),
        "excluding \"guestbook\" does NOT swallow the sibling file \"guestbook.bento.html\"".into(),
    );

    let groups: HashMap<String, usize> = group_deletions(&spaces_deletions).into_iter().collect();
    ok(
        groups.get("releases") == Some(&5),
        format!(
            "the shell, manifest, index and 2 packs collapse into one \"releases\" line (got {})",
            groups.get("releases").copied().unwrap_or(0)
        ),
    );
    ok(
        groups.get("agents.md") == Some(&1),
        "a top-level file is its own group".into(),
    );

    let tmp = std::env::temp_dir().join(format!("bento-gate-{}", std::process::id()));
    let walk_result = (|| -> io::Result<Vec<String>> {
        for rel in ["a.txt", "sub/b.txt", ".git/HEAD", "sub/deep/c.txt"] {
            let path = tmp.join(rel);
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::write(&path, b"x")?;
        }
        let mut found = walk(&tmp)?;
        for path in &mut found {
            *path = path.replace('\\', "/");
        }
        found.sort();
        Ok(found)
    })();
    let found = match walk_result {
        Ok(found) => found,
        Err(error) => {
            let _ = fs::remove_dir_all(&tmp);
            return Err(error);
        }
    };
    fs::remove_dir_all(&tmp)?;
    let expected = ["a.txt", "sub/b.txt", "sub/deep/c.txt"];
    ok(
        found == expected,
        format!(
            "walk() returns relative paths and never enters .git (got {})",
            serde_json::to_string(&found).map_err(invalid)?
        ),
    );

    let superseded = superseded_packs(&published, &slides_1014);
    ok(
        superseded.len() == 2,
        format!(
            "both older packs are recognised as superseded (got {})",
            superseded.len()
        ),
    );
    ok(
        planned_deletions(&published, &slides_1014, &[".git".into()])
            .iter()
            .filter(|p| !superseded.contains(p))
            .count()
            == 0,
        "an ordinary slides release plans no deletions once superseded packs are excused".into(),
    );
    let dropped_korean: Vec<String> = slides_1014
        .iter()
        .filter(|p| !p.contains("-ko."))
        .cloned()
        .collect();
    ok(
        !superseded_packs(&published, &dropped_korean)
            .iter()
            .any(|p| p.contains("-ko.")),
        "a language this build no longer ships is NOT excused — dropping Korean is a real deletion"
            .into(),
    );
    ok(
        superseded_packs(&published, &spaces_staged).is_empty(),
        "a spaces release excuses no slides packs — it stages none of them".into(),
    );
    ok(
        superseded_packs(&published, &published).is_empty(),
        "a republish of the same versions excuses nothing (same version is not superseded)".into(),
    );
    ok(
        superseded_packs(
            &published,
            &["releases/spaces/packs/bento-spaces-1.0.0-ko.pack.json".into()],
        )
        .is_empty(),
        "another app's pack for the same language does not excuse this app's".into(),
    );

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    println!("\n{passed}/{} checks passed", results.len());
    if machine {
        println!(
            "{}",
            serde_json::json!({
                "command": "test-publish-gate",
                "passed": passed,
                "checks": results.len(),
                "failures": results.len() - passed
            })
        );
    }
    if passed != results.len() {
        return Err(invalid("publish gate checks failed"));
    }
    Ok(())
}
