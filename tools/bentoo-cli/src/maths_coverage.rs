// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native counterpart of the maths-lite / Temml vocabulary coverage gate.
//! Serves the erased TypeScript maths modules and the frozen fixtures to real
//! Chrome over a loopback mock origin and compares the tree normalisation there.
use crate::{browser::Browser, webext_id::strip::erase};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path};

const SOURCE: &str = "scripts/test-maths-coverage.ts";
const PIN: &str = "8c29f46520441a93c608071d5976f619a505a4e3d43cf392a4eddf37ad160a18";
const COVERAGE: &str = "scripts/fixtures/maths-coverage.json";
const COVERAGE_PIN: &str = "c743dcf2ddd23ab26ca3b3e90ec6e5f633b76911496d3bf7db15f7e9e5e45e01";
const COMMON: &str = "scripts/fixtures/maths-common.json";
const COMMON_PIN: &str = "95c07be8f157b3828f9ace8f894cf79e9b74c688672c952aad7164a8562dc1a9";
const TREE: &str = "scripts/lib/mathml-tree.ts";
const TREE_PIN: &str = "2741bc70de2ae0e8e0253d0f663263bb1b19b4acdea16eed1dc3e2e9a095d088";
const ORIGIN: &str = "http://127.0.0.1:9/";

const MATHS: [(&str, &str); 8] = [
    (
        "ast",
        "ff425de02c604688cc78c27cacd240657f08f6141e1b2ce6017776fd1a742e8e",
    ),
    (
        "delimiters",
        "c54c56dae953188b8e82238f99fe362b5e667f91d840229d06e0cfbf4a65b451",
    ),
    (
        "index",
        "3881f9ea1bddd162c11c69501f960e2fb8e3e7f68032a283bf19e62957f9dee9",
    ),
    (
        "latex",
        "df89caa4ab716ace611eea570f3c04acd91035e3978de5586d5c3a4a7fad6153",
    ),
    (
        "mathml",
        "94a0de1eaa246d581ade5a1c5ca77a6c278ad0ee8f5d517e131bc09ef0be63da",
    ),
    (
        "mhchem",
        "9dd7ea9469d2a625450dc5e719167645f5fbaad738f0ac318f717be31f22c203",
    ),
    (
        "symbols",
        "1ec1f2a8c58697c806775588025bb724540a63a0383340833687d7b8799cfd02",
    ),
    (
        "typst",
        "818f316ec676b73ef357735bb4d5a90287690128dd340d7cccba75f68c33c90b",
    ),
];

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}
fn pin(source: &str) -> String {
    format!(
        "{:x}",
        Sha256::digest(source.replace("\r\n", "\n").as_bytes())
    )
}
fn check(results: &mut Vec<(bool, String)>, condition: bool, message: impl Into<String>) {
    let message = message.into();
    println!("  {}    {}", if condition { "ok" } else { "FAIL" }, message);
    results.push((condition, message));
}

fn erased_module(root: &Path, path: &str, rewrites: &[(String, String)]) -> io::Result<Vec<u8>> {
    let source = fs::read_to_string(root.join(path))?;
    let mut js = erase(&source, path)?;
    for (from, to) in rewrites {
        js = js
            .replace(&format!("'{from}'"), &format!("'{to}'"))
            .replace(&format!("\"{from}\""), &format!("\"{to}\""));
    }
    Ok(js.into_bytes())
}

const HARNESS: &str = r#"(async () => {
  const [{ renderMath }, { treeKey }] = await Promise.all([
    import('/maths/index.mjs'),
    import('/mathml-tree.mjs'),
  ]);
  const fix = await (await fetch('/fixtures/maths-coverage.json')).json();
  const common = await (await fetch('/fixtures/maths-common.json')).json();
  const results = fix.forms.map((f) => {
    const ml = renderMath(f.src, { display: f.display });
    const drawn = !!ml && ml.includes('<svg role="img" aria-label=');
    return { cmd: f.cmd, ours: !!ml, drawn, same: !!ml && (drawn || treeKey(ml) === f.tree) };
  });
  const renders = results.filter((r) => r.ours).length;
  const identical = results.filter((r) => r.same).length;
  const covered = new Set(results.filter((r) => r.ours).map((r) => r.cmd));
  const lost = fix.covered.filter((c) => !covered.has(c));
  const nulls = common.mustRender
    .filter((f) => renderMath(f.src, { display: !!f.display }) === null)
    .map((f) => f.src);
  return {
    temml: fix.temml, frozen: fix.frozen, forms: results.length,
    renders, identical, drawn: results.filter((r) => r.drawn).length,
    floor: fix.floor, coveredCount: fix.covered.length, lost,
    commonCount: common.mustRender.length, nulls,
  };
})()"#;

pub fn handles(command: &str) -> bool {
    command == "test-maths-coverage"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(invalid(format!("unexpected argument: {other}"))),
        }
    }
    for (file, want) in [
        (SOURCE, PIN),
        (COVERAGE, COVERAGE_PIN),
        (COMMON, COMMON_PIN),
        (TREE, TREE_PIN),
    ] {
        let source = fs::read_to_string(root.join(file))?;
        if pin(&source) != want {
            return Err(invalid(format!(
                "{file} changed; review its body before updating the pin"
            )));
        }
    }
    for (name, want) in MATHS {
        let file = format!("slides/src/maths/{name}.ts");
        let source = fs::read_to_string(root.join(&file))?;
        if pin(&source) != want {
            return Err(invalid(format!(
                "{file} changed; review its body before updating the pin"
            )));
        }
    }

    let mut routes = Vec::new();
    for (name, _) in MATHS {
        let mut rewrites = Vec::new();
        for (dep, _) in MATHS {
            rewrites.push((format!("./{dep}.ts"), format!("/maths/{dep}.mjs")));
        }
        routes.push((
            format!("{ORIGIN}maths/{name}.mjs"),
            200,
            "text/javascript; charset=utf-8".into(),
            erased_module(root, &format!("slides/src/maths/{name}.ts"), &rewrites)?,
        ));
    }
    routes.push((
        format!("{ORIGIN}mathml-tree.mjs"),
        200,
        "text/javascript; charset=utf-8".into(),
        erased_module(root, TREE, &[])?,
    ));
    for (file, url) in [
        (COVERAGE, "fixtures/maths-coverage.json"),
        (COMMON, "fixtures/maths-common.json"),
    ] {
        routes.push((
            format!("{ORIGIN}{url}"),
            200,
            "application/json; charset=utf-8".into(),
            fs::read(root.join(file))?,
        ));
    }
    let html = "<!doctype html><html><head><meta charset=\"utf-8\"><title>maths coverage</title></head><body></body></html>";
    routes.push((
        ORIGIN.into(),
        200,
        "text/html; charset=utf-8".into(),
        html.as_bytes().to_vec(),
    ));

    let browser = Browser::launch()?;
    let mut page = browser.page()?;
    page.set_mock_routes(routes)?;
    page.command("Page.navigate", json!({"url":ORIGIN}))?;
    page.wait("document.readyState === 'complete'")?;
    let result: Value = page.evaluate(HARNESS)?;
    let obj = result
        .as_object()
        .ok_or_else(|| invalid("maths coverage harness did not return a report"))?;
    let num = |key: &str| -> io::Result<u64> {
        obj.get(key)
            .and_then(Value::as_u64)
            .ok_or_else(|| invalid(format!("maths coverage report missing {key}")))
    };
    let strs = |key: &str| -> io::Result<Vec<String>> {
        obj.get(key)
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .ok_or_else(|| invalid(format!("maths coverage report missing {key}")))
    };
    let floor = obj
        .get("floor")
        .ok_or_else(|| invalid("maths coverage report missing floor"))?;
    let floor_renders = floor["renders"]
        .as_u64()
        .ok_or_else(|| invalid("floor.renders"))?;
    let floor_identical = floor["identical"]
        .as_u64()
        .ok_or_else(|| invalid("floor.identical"))?;
    let lost = strs("lost")?;
    let nulls = strs("nulls")?;
    let renders = num("renders")?;
    let identical = num("identical")?;
    let forms = num("forms")?;
    let covered = num("coveredCount")?;
    let common = num("commonCount")?;
    let drawn = num("drawn")?;
    let temml = obj["temml"].as_str().unwrap_or("?");
    let frozen = obj["frozen"].as_str().unwrap_or("?");
    println!("Temml {temml}'s vocabulary ({forms} commands and environments, frozen {frozen})\n");

    let mut results = vec![];
    check(
        &mut results,
        lost.is_empty(),
        format!(
            "no covered command falls back to raw text{} ({covered} covered)",
            if lost.is_empty() {
                String::new()
            } else {
                format!(" — lost: {}", lost.join(" "))
            }
        ),
    );
    check(
        &mut results,
        renders >= floor_renders,
        format!("renders {renders} of {forms}, floor {floor_renders}"),
    );
    check(
        &mut results,
        identical >= floor_identical,
        format!(
            "tree-identical to Temml {identical} ({drawn} of them arrows drawn in svg on purpose), floor {floor_identical}"
        ),
    );
    println!("\nthe common tier (scripts/fixtures/maths-common.json)\n");
    check(
        &mut results,
        nulls.is_empty(),
        format!(
            "every commonly typed formula renders ({}/{}){}",
            common - nulls.len() as u64,
            common,
            if nulls.is_empty() {
                String::new()
            } else {
                format!("\n        null: {}", nulls.join("\n              "))
            }
        ),
    );
    let egress = page.take_mock_log();
    let unexpected: Vec<&String> = egress.iter().filter(|u| !u.starts_with(ORIGIN)).collect();
    check(
        &mut results,
        unexpected.is_empty(),
        format!(
            "no egress outside the lab origin ({} requests)",
            egress.len()
        ),
    );
    let passed = results.iter().filter(|(ok, _)| *ok).count();
    println!("\n{passed}/{} checks passed", results.len());
    if machine {
        println!(
            "{}",
            json!({"command":"test-maths-coverage","passed":passed,"checks":results.len(),"failures":results.len()-passed})
        );
    }
    if passed != results.len() {
        return Err(invalid("maths coverage checks failed"));
    }
    Ok(())
}
