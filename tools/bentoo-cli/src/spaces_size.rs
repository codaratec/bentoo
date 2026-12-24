// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native counterpart of the shell-size budget rig.
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path};

const SOURCE: &str = "scripts/test-spaces-size.mjs";
const PIN: &str = "f1b67d8d6e665eb726d3ebca5a3236a4247838033973bc5b7294a5f9eb7b85ea";
const BUDGETS: &str = "scripts/size-budgets.json";
const BUDGETS_PIN: &str = "402c77915ef52cd2bf289ee1abde1d61c82c45710f7a17dce3d199ad19101a29";

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}
fn pin(source: &str) -> String {
    format!(
        "{:x}",
        Sha256::digest(source.replace("\r\n", "\n").as_bytes())
    )
}

pub fn handles(command: &str) -> bool {
    command == "test-spaces-size"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(invalid(format!("unexpected argument: {other}"))),
        }
    }
    for (file, want) in [(SOURCE, PIN), (BUDGETS, BUDGETS_PIN)] {
        let source = fs::read_to_string(root.join(file))?;
        if pin(&source) != want {
            return Err(invalid(format!(
                "{file} changed; review its body before updating the pin"
            )));
        }
    }
    let budgets: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(root.join(BUDGETS))?).map_err(invalid)?;
    let shells = budgets["shells"]
        .as_object()
        .ok_or_else(|| invalid("size-budgets.json: shells object not found"))?;
    let mut passed = 0usize;
    let mut checks = 0usize;
    let mut failures = Vec::new();
    for (name, budget) in shells {
        let path = budget["path"].as_str().unwrap_or_default();
        let bytes = match fs::metadata(root.join(path)) {
            Ok(meta) => meta.len(),
            Err(_) => {
                println!("  skip  {name} — not built ({path})");
                continue;
            }
        };
        checks += 1;
        if budget["enforce"] == serde_json::json!(false) {
            let reference = budget["reference"].as_u64().unwrap_or(bytes);
            let drift = bytes as i64 - reference as i64;
            let since = if drift == 0 {
                "at reference".to_string()
            } else {
                format!(
                    "{}{} B since reference",
                    if drift > 0 { "+" } else { "" },
                    drift
                )
            };
            println!("  track {name:<8} {:>7} B  ({since}, no ceiling)", bytes);
            passed += 1;
            continue;
        }
        let max = budget["max"]
            .as_u64()
            .ok_or_else(|| invalid(format!("{name}: missing max")))?;
        let head = format!(
            "{name:<8} {:>7} B  of {max} B  ({:.1}%)",
            bytes,
            (bytes as f64 / max as f64) * 100.0
        );
        if bytes > max {
            println!("  FAIL  {head}");
            failures.push(format!(
                "        over by {} B. Either give the bytes back, or raise \"{name}\".max in scripts/size-budgets.json IN THIS COMMIT and say in the message what bought them. Do not raise it silently.",
                bytes - max
            ));
        } else {
            println!("  ok    {head}");
            passed += 1;
        }
    }
    for line in &failures {
        println!("{line}");
    }
    let summary = if failures.is_empty() {
        "\nall shells within their limits".to_string()
    } else {
        format!("\n{} shell(s) over budget", failures.len())
    };
    println!("{summary}");
    println!("{passed}/{checks} checks passed");
    if machine {
        println!(
            "{}",
            serde_json::json!({"command":"test-spaces-size","passed":passed,"checks":checks,"failures":failures.len()})
        );
    }
    if !failures.is_empty() {
        return Err(invalid("shell size budget exceeded"));
    }
    Ok(())
}
