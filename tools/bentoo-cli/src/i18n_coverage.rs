// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native counterpart of the slides language coverage gate.
//! Reads the generated `packed.ts` table and on-demand language packs with SWC,
//! never executing JavaScript.
use crate::i18n_catalog::{decode_packed, exported_object, invalid, object_literal_keys, parse};
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path};

const SOURCE: &str = "scripts/test-i18n-coverage.mjs";
const PIN: &str = "5991b893b6cb54ebb15997e684e556af480ebd1b71058d302796463a4fc6e8e1";
const CORE_DIR: &str = "slides/src/i18n";

fn pin(source: &str) -> String {
    format!(
        "{:x}",
        Sha256::digest(source.replace("\r\n", "\n").as_bytes())
    )
}
fn bar(have: usize, total: usize) -> String {
    let filled = ((have as f64 / total as f64) * 20.0).round() as usize;
    format!(
        "{}{}",
        "█".repeat(filled),
        "·".repeat(20usize.saturating_sub(filled))
    )
}
fn pct(have: usize, total: usize) -> String {
    format!("{:.1}", (have as f64 / total as f64) * 100.0)
}

pub fn handles(command: &str) -> bool {
    command == "test-i18n-coverage"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    let mut quiet = false;
    let mut packs_min: f64 = 90.0;
    let mut iter = args.iter().skip(1);
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--json" => machine = true,
            "--quiet" => quiet = true,
            "--packs-min" => {
                let value = iter
                    .next()
                    .ok_or_else(|| invalid("--packs-min requires a number"))?;
                packs_min = value.parse().map_err(invalid)?;
            }
            other => return Err(invalid(format!("unexpected argument: {other}"))),
        }
    }
    let source = fs::read_to_string(root.join(SOURCE))?;
    if pin(&source) != PIN {
        return Err(invalid(
            "test-i18n-coverage.mjs changed; review its body before updating the pin",
        ));
    }
    let packed = decode_packed(&fs::read_to_string(root.join(CORE_DIR).join("packed.ts"))?)?;
    let keys = packed.table.len();
    if keys == 0 {
        return Err(invalid(
            "test-i18n-coverage: no keys found in packed.ts — has build-i18n.mjs run?",
        ));
    }
    let locales = &packed.locales;
    let mut results: Vec<(bool, String)> = Vec::new();
    let mut check = |condition: bool, message: String| {
        println!("  {}    {}", if condition { "ok" } else { "FAIL" }, message);
        results.push((condition, message));
    };
    check(
        !locales.is_empty() && keys > 500,
        format!(
            "packed.ts decodes {keys} keys across {} core locales",
            locales.len()
        ),
    );

    if !quiet {
        println!("\ncore catalogs — shipped in every saved file ({keys} strings)");
    }
    for (i, locale) in locales.iter().enumerate() {
        let missing: Vec<&String> = packed
            .table
            .iter()
            .filter(|(_, vals)| vals.get(i).is_none_or(|v| v.is_none()))
            .map(|(k, _)| k)
            .collect();
        let have = keys - missing.len();
        if !quiet {
            println!(
                "  {locale:<9} {} {:>4}/{keys}  {}%",
                bar(have, keys),
                have,
                pct(have, keys)
            );
        }
        if !missing.is_empty() {
            println!(
                "  FAIL {locale} is missing {} string(s) — core catalogs must be complete:",
                missing.len()
            );
            for k in missing.iter().take(12) {
                println!("    {k:?}");
            }
            if missing.len() > 12 {
                println!("    …and {} more", missing.len() - 12);
            }
        }
        check(
            missing.is_empty(),
            format!("core {locale}: {have}/{keys} strings translated"),
        );
    }

    let pack_dir = root.join(CORE_DIR).join("packs");
    let mut pack_files: Vec<String> = fs::read_dir(&pack_dir)?
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|f| f.ends_with(".ts"))
        .collect();
    pack_files.sort();
    let mut packs: Vec<(String, usize, Vec<String>)> = Vec::new();
    for file in &pack_files {
        let src = fs::read_to_string(pack_dir.join(file))?;
        let module = parse(&src, file)?;
        let strings = exported_object(&module, "strings")?.ok_or_else(|| {
            invalid(format!(
                "test-i18n-coverage: {file} does not export a `strings` object"
            ))
        })?;
        let present: Vec<String> = object_literal_keys(&strings);
        let missing: Vec<String> = packed
            .table
            .keys()
            .filter(|k| !present.iter().any(|p| p == *k))
            .cloned()
            .collect();
        packs.push((
            file.trim_end_matches(".ts").to_string(),
            keys - missing.len(),
            missing,
        ));
    }
    packs.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| a.0.cmp(&b.0)));

    if !quiet {
        println!("\nlanguage packs — downloaded on demand, re-publishable without a release");
    }
    for (lang, have, missing) in &packs {
        let percent: f64 = pct(*have, keys).parse().map_err(invalid)?;
        let under = percent < packs_min;
        if !quiet {
            println!(
                "  {lang:<9} {} {:>4}/{keys}  {}%{}",
                bar(*have, keys),
                have,
                pct(*have, keys),
                if under { "  ← below floor" } else { "" }
            );
        }
        if under {
            println!(
                "  FAIL pack {lang} at {}% is below the {packs_min}% floor (missing {}).",
                pct(*have, keys),
                missing.len()
            );
            for k in missing.iter().take(8) {
                println!("    {k:?}");
            }
            if missing.len() > 8 {
                println!("    …and {} more", missing.len() - 8);
            }
        }
        check(
            !under,
            format!(
                "pack {lang}: {have}/{keys} ({}) above {packs_min}% floor",
                pct(*have, keys)
            ),
        );
    }
    let worst = packs
        .first()
        .map(|(lang, have, _)| format!("{lang} at {}%", pct(*have, keys)));
    if !quiet {
        println!(
            "\n  core: {} locales, all complete required\n  packs: {}, floor {}%{}",
            locales.len(),
            packs.len(),
            packs_min,
            worst
                .as_deref()
                .map(|w| format!(", lowest {w}"))
                .unwrap_or_default()
        );
    }
    let passed = results.iter().filter(|(ok, _)| *ok).count();
    println!("\n{passed}/{} checks passed", results.len());
    if machine {
        println!(
            "{}",
            serde_json::json!({"command":"test-i18n-coverage","passed":passed,"checks":results.len(),"failures":results.len()-passed})
        );
    }
    if passed != results.len() {
        return Err(invalid("language coverage: FAILED"));
    }
    println!("language coverage: OK\n");
    Ok(())
}
