// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native counterpart of the dead catalog key gate.
//! Collects parsed string literals and identifier property names from the
//! bundled slides + kernel sources with SWC, then compares against `PACKED`.
use crate::i18n_catalog::{decode_packed, invalid, parse};
use sha2::{Digest, Sha256};
use std::{collections::BTreeSet, fs, io, path::Path};
use swc_ecma_ast::{Expr, Lit, Prop, PropName};
use swc_ecma_visit::{Visit, VisitWith};

const SOURCE: &str = "scripts/test-i18n-dead-keys.mjs";
const PIN: &str = "c868e8e9a076e67e9154a7a1ab7ba4ddabf018ce5a56bf87c768a70d728e02db";
const ROOTS: [&str; 2] = ["slides/src", "kernel/src"];
const CORE_DIR: &str = "slides/src/i18n";

fn pin(source: &str) -> String {
    format!(
        "{:x}",
        Sha256::digest(source.replace("\r\n", "\n").as_bytes())
    )
}

#[derive(Default)]
struct Literals(BTreeSet<String>);

impl Visit for Literals {
    fn visit_expr(&mut self, n: &Expr) {
        match n {
            Expr::Lit(Lit::Str(s)) => {
                self.0.insert(s.value.to_string_lossy().into_owned());
            }
            Expr::Tpl(t) if t.exprs.is_empty() => {
                if let Some(first) = t.quasis.first() {
                    self.0.insert(
                        first
                            .cooked
                            .as_ref()
                            .map(|c| c.to_string_lossy().into_owned())
                            .unwrap_or_else(|| first.raw.to_string()),
                    );
                }
            }
            _ => {}
        }
        n.visit_children_with(self);
    }
    fn visit_prop_name(&mut self, n: &PropName) {
        if let PropName::Str(s) = n {
            self.0.insert(s.value.to_string_lossy().into_owned());
        }
        n.visit_children_with(self);
    }
    fn visit_prop(&mut self, n: &Prop) {
        match n {
            Prop::KeyValue(kv) => {
                if let PropName::Ident(i) = &kv.key {
                    self.0.insert(i.sym.to_string());
                }
            }
            Prop::Shorthand(i) => {
                self.0.insert(i.sym.to_string());
            }
            _ => {}
        }
        n.visit_children_with(self);
    }
}

fn walk(dir: &Path, core_dir: &Path, literals: &mut Literals) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name == "node_modules" || path == core_dir {
                continue;
            }
            walk(&path, core_dir, literals)?;
        } else {
            let name = entry.file_name().to_string_lossy().into_owned();
            if [".ts", ".tsx", ".mts", ".js", ".mjs"]
                .iter()
                .any(|ext| name.ends_with(ext))
            {
                let src = fs::read_to_string(&path)?;
                let module = parse(&src, &path.to_string_lossy())?;
                module.visit_with(&mut *literals);
            }
        }
    }
    Ok(())
}

pub fn handles(command: &str) -> bool {
    command == "test-i18n-dead-keys"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(invalid(format!("unexpected argument: {other}"))),
        }
    }
    let source = fs::read_to_string(root.join(SOURCE))?;
    if pin(&source) != PIN {
        return Err(invalid(
            "test-i18n-dead-keys.mjs changed; review its body before updating the pin",
        ));
    }
    let core_dir = root.join(CORE_DIR);
    let packed = decode_packed(&fs::read_to_string(core_dir.join("packed.ts"))?)?;
    let keys: Vec<String> = packed.table.keys().cloned().collect();
    if keys.is_empty() {
        return Err(invalid(
            "test-i18n-dead-keys: no keys in packed.ts — has build-i18n.mjs run?",
        ));
    }
    let mut literals = Literals::default();
    for r in ROOTS {
        walk(&root.join(r), &core_dir, &mut literals)?;
    }
    let dead: Vec<&String> = keys.iter().filter(|k| !literals.0.contains(*k)).collect();
    let mut results: Vec<(bool, String)> = Vec::new();
    let mut check = |condition: bool, message: String| {
        println!("  {}    {}", if condition { "ok" } else { "FAIL" }, message);
        results.push((condition, message));
    };
    check(
        keys.len() > 500 && packed.locales.len() == 8,
        format!(
            "packed.ts decodes {} keys across {} core locales",
            keys.len(),
            packed.locales.len()
        ),
    );
    check(
        literals.0.len() > keys.len(),
        format!(
            "bundled sources (slides/src, kernel/src) yield {} distinct parsed literals",
            literals.0.len()
        ),
    );
    for k in &dead {
        println!("  dead {k:?}");
    }
    check(
        dead.is_empty(),
        format!(
            "i18n dead keys: OK ({} catalog keys, 0 built at run time; {} dead)",
            keys.len(),
            dead.len()
        ),
    );
    let passed = results.iter().filter(|(ok, _)| *ok).count();
    println!("\n{passed}/{} checks passed", results.len());
    if machine {
        println!(
            "{}",
            serde_json::json!({"command":"test-i18n-dead-keys","passed":passed,"checks":results.len(),"failures":results.len()-passed})
        );
    }
    if passed != results.len() {
        return Err(invalid("dead catalog keys found"));
    }
    Ok(())
}
