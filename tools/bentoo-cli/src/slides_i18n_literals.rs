// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native counterpart of the untranslated literal gate.
//! Parses `t('literal')` calls and core catalog keys with SWC, deriving the
//! locale list from `scripts/build-i18n.mjs` (never from prose).
use crate::i18n_catalog::{invalid, parse};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, fs, io, path::Path};
use swc_ecma_ast::{Callee, Expr, Lit, MemberProp, Prop, PropName};
use swc_ecma_visit::{Visit, VisitWith};

const SOURCE: &str = "scripts/test-slides-i18n-literals.mjs";
const PIN: &str = "612cd23b84416945b9ebbef8644cd54f7b515a1b3563cd4020c39e1ca827979e";
const BUILDER: &str = "scripts/build-i18n.mjs";
const BUILDER_PIN: &str = "28e0cb5ec2b07071d5583532af2c915d18d94cb767c386dde6f8c9a4bfcabb96";
const SRC_DIR: &str = "slides/src";
const CORE_DIR: &str = "slides/src/i18n";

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

struct Calls<'a> {
    source: &'a str,
    file: &'a str,
    calls: &'a mut BTreeMap<String, String>,
}

fn literal_text(expr: &Expr) -> Option<String> {
    match expr {
        Expr::Lit(Lit::Str(s)) => Some(s.value.to_string_lossy().into_owned()),
        Expr::Tpl(t) if t.exprs.is_empty() => t.quasis.first().map(|q| {
            q.cooked
                .as_ref()
                .map(|c| c.to_string_lossy().into_owned())
                .unwrap_or_else(|| q.raw.to_string())
        }),
        _ => None,
    }
}

impl Visit for Calls<'_> {
    fn visit_call_expr(&mut self, n: &swc_ecma_ast::CallExpr) {
        let name = match &n.callee {
            Callee::Expr(expr) => match &**expr {
                Expr::Ident(i) => i.sym.as_ref(),
                Expr::Member(m) => match &m.prop {
                    MemberProp::Ident(i) => i.sym.as_ref(),
                    _ => "",
                },
                _ => "",
            },
            _ => "",
        };
        if name == "t" {
            if let Some(first) = n.args.first() {
                if let Some(key) = literal_text(&first.expr) {
                    if !self.calls.contains_key(&key) {
                        let offset = (n.span.lo.0 as usize)
                            .saturating_sub(1)
                            .min(self.source.len());
                        let line = self.source.as_bytes()[..offset]
                            .iter()
                            .filter(|&&b| b == b'\n')
                            .count()
                            + 1;
                        self.calls.insert(key, format!("{}:{line}", self.file));
                    }
                }
            }
        }
        n.visit_children_with(self);
    }
}

struct CatalogKeys(BTreeMap<String, usize>);

impl Visit for CatalogKeys {
    fn visit_prop(&mut self, n: &Prop) {
        if let Prop::KeyValue(kv) = n {
            let key = match &kv.key {
                PropName::Str(s) => Some(s.value.to_string_lossy().into_owned()),
                PropName::Ident(i) => Some(i.sym.to_string()),
                PropName::Num(num) => Some(num.value.to_string()),
                _ => None,
            };
            if let Some(key) = key {
                *self.0.entry(key).or_insert(0) += 1;
            }
        }
        n.visit_children_with(self);
    }
}

fn walk_calls(
    dir: &Path,
    core_dir: &Path,
    root: &Path,
    calls: &mut BTreeMap<String, String>,
) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            if path != core_dir {
                walk_calls(&path, core_dir, root, calls)?;
            }
        } else {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.ends_with(".ts") && !name.ends_with(".d.ts") {
                let src = fs::read_to_string(&path)?;
                let module = parse(&src, &name)?;
                let rel = path
                    .strip_prefix(root)
                    .unwrap_or(&path)
                    .to_string_lossy()
                    .into_owned();
                module.visit_with(&mut Calls {
                    source: &src,
                    file: &rel,
                    calls,
                });
            }
        }
    }
    Ok(())
}

pub fn handles(command: &str) -> bool {
    command == "test-slides-i18n-literals"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    let mut list = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            "--list" => list = true,
            other => return Err(invalid(format!("unexpected argument: {other}"))),
        }
    }
    for (file, want) in [(SOURCE, PIN), (BUILDER, BUILDER_PIN)] {
        let source = fs::read_to_string(root.join(file))?;
        if pin(&source) != want {
            return Err(invalid(format!(
                "{file} changed; review its body before updating the pin"
            )));
        }
    }
    let builder = fs::read_to_string(root.join(BUILDER))?;
    let re = regex::Regex::new(r"const LOCALES = (\[[^\]]*\])").map_err(invalid)?;
    let array = re
        .captures(&builder)
        .ok_or_else(|| invalid("build-i18n.mjs: LOCALES list not found"))?[1]
        .replace('\'', "\"");
    let locales: Vec<String> = serde_json::from_str(&array).map_err(invalid)?;
    let core_dir = root.join(CORE_DIR);
    let mut calls = BTreeMap::new();
    walk_calls(&root.join(SRC_DIR), &core_dir, root, &mut calls)?;
    let mut catalogs: BTreeMap<String, BTreeMap<String, usize>> = BTreeMap::new();
    for locale in &locales {
        let file = core_dir.join(format!("{locale}.ts"));
        let src = fs::read_to_string(&file)?;
        let module = parse(&src, &format!("{locale}.ts"))?;
        let mut keys = CatalogKeys(BTreeMap::new());
        module.visit_with(&mut keys);
        catalogs.insert(locale.clone(), keys.0);
    }
    let mut results: Vec<(bool, String)> = Vec::new();
    check(
        &mut results,
        locales.len() == 8,
        format!(
            "eight core locales read from build-i18n.mjs ({})",
            locales.join(", ")
        ),
    );
    check(
        &mut results,
        calls.len() > 500,
        format!(
            "the scan finds the editor's t() calls ({} literal keys)",
            calls.len()
        ),
    );
    check(
        &mut results,
        calls.contains_key("Bring to front") && calls.contains_key("Stacking order"),
        "the scan reaches the inspector (two known keys)",
    );
    check(
        &mut results,
        locales
            .iter()
            .all(|l| catalogs.get(l).is_some_and(|keys| keys.len() > 500)),
        "every core catalog parses to its keys",
    );
    let mut missing = Vec::new();
    for (key, where_at) in &calls {
        let lacking: Vec<&String> = locales
            .iter()
            .filter(|l| !catalogs.get(*l).is_some_and(|keys| keys.contains_key(key)))
            .collect();
        if !lacking.is_empty() {
            missing.push(format!(
                "{key:?} ({where_at}) — missing in {}",
                if lacking.len() == locales.len() {
                    "every catalog".to_string()
                } else {
                    lacking
                        .iter()
                        .map(|s| s.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                }
            ));
        }
    }
    check(
        &mut results,
        missing.is_empty(),
        format!(
            "every literal t() key is in all {} core catalogs",
            locales.len()
        ),
    );
    for m in &missing {
        println!("        {m}");
    }
    if list {
        for (key, where_at) in &calls {
            println!("  {where_at}  {key:?}");
        }
    }
    let passed = results.iter().filter(|(ok, _)| *ok).count();
    println!("\n{passed}/{} checks passed", results.len());
    if machine {
        println!(
            "{}",
            serde_json::json!({"command":"test-slides-i18n-literals","passed":passed,"checks":results.len(),"failures":results.len()-passed})
        );
    }
    if passed != results.len() {
        return Err(invalid("untranslated literal keys found"));
    }
    Ok(())
}
