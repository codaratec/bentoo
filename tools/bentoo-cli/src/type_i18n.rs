// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native counterpart of the bento/type i18n coverage gate.
//! Replicates the exact `t()` key sweep and checks SWC-parsed catalogs and the
//! packed shipping table without executing Node or the generated modules.
use crate::i18n_catalog::{exported_object, parse};
use regex::Regex;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, fs, io, path::Path};

const SOURCE: &str = "scripts/test-type-i18n.ts";
const PIN: &str = "0d70e1a4c5492968953e855f0155c4feacdea9ef493077fcf00550f72cc7918d";
const BUILDER: &str = "scripts/build-type-i18n.mjs";
const BUILDER_PIN: &str = "ba7b46eadbc626ee6dbdcf8ab1b07be16e2ddb0e595fd8623c283f7e239339ee";
const PACKED: &str = "type/src/i18n/packed.ts";
const PACKED_PIN: &str = "bf34cc078995afca73035b2a62b2c4b1c501c949eb491a58e976668f161caa4a";
const DIR_PIN: &str = "7743bcc0420d118e0c7d087137e49e843a47c8f125d451d7b27e288ab4392ea0";
const LOCALES: [&str; 8] = ["ja", "zh-Hans", "zh-Hant", "es", "fr", "de", "it", "pt"];
const LOCAL_PINS: [&str; 8] = [
    "7817d0afa9be5b4a5f1f721f66ed7a20ce96af27a8fa247dfa06d8c297c0cf6a",
    "794087f052588b1585a80fa15f67f12993981762586b1b18418f6a83968955e3",
    "267611911262fbdd5ebf7c1c4dfa8a5115fb4907f2dfb2c3c1de5933ceebc67d",
    "e62a1f1d2b9208279cfdafde527162b41755e1a4418b5f0ef672f9abbcfd29ae",
    "9f81f6d6ae49f1296440d63b7c20cd208599f8c6b7996eb97f5cbc37e8d348f3",
    "c28b0d3a77c52f668fea1516ad4c55f1f511e50f02b7784f1ff6e96cc1bb1623",
    "ce4dab1f2528ab0865b5cce05019f57bb2f87d5862e66ac12fd6d8dfca3edc91",
    "c8d7213bc0bf3b08d020efc06a659850bcd1f2c0c277ebcda9e899ce6989b135",
];

pub(crate) fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}
pub(crate) fn pin(source: &str) -> String {
    format!(
        "{:x}",
        Sha256::digest(source.replace("\r\n", "\n").as_bytes())
    )
}
pub(crate) fn check(
    results: &mut Vec<(bool, String)>,
    condition: bool,
    message: impl Into<String>,
    failure_detail: Option<String>,
) {
    let mut message = message.into();
    if !condition {
        if let Some(detail) = failure_detail {
            message.push_str(&detail);
        }
    }
    println!("  {}    {}", if condition { "ok" } else { "FAIL" }, message);
    results.push((condition, message));
}

fn sources(root: &Path, subdir: &str) -> io::Result<Vec<String>> {
    fn walk(base: &Path, dir: &Path, out: &mut Vec<String>) -> io::Result<()> {
        let mut entries: Vec<_> = fs::read_dir(dir)?.collect::<io::Result<_>>()?;
        entries.sort_by_key(|e| e.file_name());
        for entry in entries {
            let path = entry.path();
            if path.is_dir() {
                if entry.file_name() != "i18n" {
                    walk(base, &path, out)?;
                }
            } else if path.extension().is_some_and(|e| e == "ts") {
                out.push(
                    path.strip_prefix(base)
                        .map_err(invalid)?
                        .to_string_lossy()
                        .replace('\\', "/"),
                );
            }
        }
        Ok(())
    }
    let mut out = vec![];
    walk(root, &root.join(subdir), &mut out)?;
    Ok(out)
}

fn is_js_space(c: char) -> bool {
    c.is_whitespace() || c == '\u{feff}'
}

pub(crate) fn collect_from_file(
    src: &str,
    keys: &mut std::collections::BTreeSet<String>,
    call: &Regex,
) {
    let chars: Vec<char> = src.chars().collect();
    for m in call.find_iter(src) {
        let mut i = src[..m.start() + 2].chars().count();
        let skip_ws = |i: &mut usize| {
            while *i < chars.len() && is_js_space(chars[*i]) {
                *i += 1;
            }
        };
        skip_ws(&mut i);
        if i >= chars.len() || !matches!(chars[i], '\'' | '"' | '`') {
            continue;
        }
        let mut full = String::new();
        let mut ok2 = true;
        let mut had_template = false;
        loop {
            skip_ws(&mut i);
            if i >= chars.len() {
                ok2 = false;
                break;
            }
            let q = chars[i];
            if matches!(q, '\'' | '"' | '`') {
                let mut j = i + 1;
                let mut raw = String::new();
                while j < chars.len() {
                    if chars[j] == '\\' && j + 1 < chars.len() {
                        raw.push(chars[j]);
                        raw.push(chars[j + 1]);
                        j += 2;
                        continue;
                    }
                    if chars[j] == q {
                        j += 1;
                        break;
                    }
                    raw.push(chars[j]);
                    j += 1;
                }
                if q == '`' {
                    had_template = true;
                } else if q == '\'' {
                    full += &raw.replace("\\'", "'").replace("\\\\", "\\");
                } else {
                    let quoted = format!("\"{raw}\"");
                    full += &serde_json::from_str::<String>(&quoted).unwrap_or(raw);
                }
                i = j;
            } else {
                ok2 = false;
                break;
            }
            skip_ws(&mut i);
            if i < chars.len() && chars[i] == '+' {
                i += 1;
                continue;
            }
            break;
        }
        if ok2 && !had_template {
            keys.insert(full);
        }
    }
}

pub(crate) fn catalog_entries_in(
    root: &Path,
    subdir: &str,
    locale: &str,
) -> io::Result<BTreeMap<String, String>> {
    let file = format!("{subdir}/{locale}.ts");
    let src = fs::read_to_string(root.join(&file))?;
    let module = parse(&src, &file)?;
    let export_name = match locale {
        "zh-Hans" => "zhHans",
        "zh-Hant" => "zhHant",
        other => other,
    };
    let obj = exported_object(&module, export_name)?
        .ok_or_else(|| invalid(format!("{file} has no export const {export_name} object")))?;
    let mut map = BTreeMap::new();
    for prop in obj.props {
        let swc_ecma_ast::PropOrSpread::Prop(prop) = prop else {
            continue;
        };
        let swc_ecma_ast::Prop::KeyValue(kv) = *prop else {
            continue;
        };
        let key = match &kv.key {
            swc_ecma_ast::PropName::Str(s) => s.value.to_string_lossy().into_owned(),
            swc_ecma_ast::PropName::Ident(i) => i.sym.to_string(),
            swc_ecma_ast::PropName::Num(n) => n.value.to_string(),
            _ => continue,
        };
        if let swc_ecma_ast::Expr::Lit(swc_ecma_ast::Lit::Str(s)) = &*kv.value {
            map.insert(key, s.value.to_string_lossy().into_owned());
        }
    }
    Ok(map)
}

pub(crate) fn placeholders(s: &str) -> std::collections::BTreeSet<String> {
    Regex::new(r"\{[a-zA-Z]+\}")
        .expect("static placeholder regex")
        .find_iter(s)
        .map(|m| m.as_str().to_string())
        .collect()
}

pub(crate) fn sweep_keys(
    root: &Path,
    subdir: &str,
    dir_pin: &str,
) -> io::Result<std::collections::BTreeSet<String>> {
    let src_files = sources(root, subdir)?;
    let mut lines: Vec<String> = src_files
        .iter()
        .map(|path| {
            let src = fs::read_to_string(root.join(path))?;
            Ok(format!("{}  {}", pin(&src), path))
        })
        .collect::<io::Result<_>>()?;
    lines.sort();
    if format!(
        "{:x}",
        Sha256::digest(
            lines
                .join(
                    "
"
                )
                .as_bytes()
        )
    ) != dir_pin
    {
        return Err(invalid(format!(
            "{subdir} changed; review its body before updating the directory pin"
        )));
    }
    let call = Regex::new(r"(?-u:\b)t\(").map_err(invalid)?;
    let mut keys = std::collections::BTreeSet::new();
    for path in &src_files {
        collect_from_file(&fs::read_to_string(root.join(path))?, &mut keys, &call);
    }
    Ok(keys)
}

pub fn handles(command: &str) -> bool {
    command == "test-type-i18n"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(invalid(format!("unexpected argument: {other}"))),
        }
    }
    for (file, want) in [(SOURCE, PIN), (BUILDER, BUILDER_PIN), (PACKED, PACKED_PIN)] {
        let src = fs::read_to_string(root.join(file))?;
        if pin(&src) != want {
            return Err(invalid(format!(
                "{file} changed; review its body before updating the pin"
            )));
        }
    }
    for (locale, want) in LOCALES.iter().zip(LOCAL_PINS) {
        let file = format!("type/src/i18n/{locale}.ts");
        let src = fs::read_to_string(root.join(&file))?;
        if pin(&src) != want {
            return Err(invalid(format!(
                "{file} changed; review its body before updating the pin"
            )));
        }
    }
    let source_keys = sweep_keys(root, "type/src", DIR_PIN)?;

    let mut results = vec![];
    check(
        &mut results,
        !source_keys.is_empty(),
        format!("source sweep found {} t() keys", source_keys.len()),
        None,
    );

    let catalogs: BTreeMap<&str, BTreeMap<String, String>> = LOCALES
        .iter()
        .map(|loc| Ok((*loc, catalog_entries_in(root, "type/src/i18n", loc)?)))
        .collect::<io::Result<_>>()?;

    for loc in LOCALES {
        let cat_keys: std::collections::BTreeSet<&String> = catalogs[loc].keys().collect();
        for other in LOCALES {
            if other == loc {
                continue;
            }
            let missing: Vec<&String> = catalogs[other]
                .keys()
                .filter(|k| !cat_keys.contains(k))
                .collect();
            check(
                &mut results,
                missing.is_empty(),
                format!("{loc}.ts has every key {other}.ts has"),
                Some(format!(
                    " (missing {}, e.g. {:?})",
                    missing.len(),
                    missing.first().map(|s| s.as_str())
                )),
            );
        }
    }
    for loc in LOCALES {
        let missing: Vec<&String> = source_keys
            .iter()
            .filter(|k| !catalogs[loc].contains_key(*k))
            .collect();
        check(
            &mut results,
            missing.is_empty(),
            format!("{loc}.ts covers every source string"),
            Some(format!(
                " (missing {}, e.g. {:?})",
                missing.len(),
                missing.first().map(|s| s.as_str())
            )),
        );
    }
    let mut placeholder_failures = vec![];
    for key in &source_keys {
        let wanted = placeholders(key);
        if wanted.is_empty() {
            continue;
        }
        for loc in LOCALES {
            let Some(val) = catalogs[loc].get(key) else {
                continue;
            };
            let got = placeholders(val);
            if wanted != got {
                placeholder_failures.push(format!("{loc}: placeholder mismatch in {key:?}"));
            }
        }
    }
    check(
        &mut results,
        placeholder_failures.is_empty(),
        "every {placeholder} survives translation, all locales",
        if placeholder_failures.is_empty() {
            None
        } else {
            Some(format!(
                " ({}: {})",
                placeholder_failures.len(),
                placeholder_failures.join("; ")
            ))
        },
    );
    for loc in LOCALES {
        let stale: Vec<&String> = catalogs[loc]
            .keys()
            .filter(|k| !source_keys.contains(*k))
            .collect();
        check(
            &mut results,
            stale.is_empty(),
            format!("{loc}.ts has no stale keys"),
            Some(format!(
                " ({} stale, e.g. {:?})",
                stale.len(),
                stale.first().map(|s| s.as_str())
            )),
        );
    }

    let packed_src = fs::read_to_string(root.join(PACKED))?;
    let locales_re = Regex::new(r"PACKED_LOCALES\s*=\s*(\[[^\]]*\])").map_err(invalid)?;
    let raw_locales = locales_re
        .captures(&packed_src)
        .and_then(|c| c.get(1))
        .ok_or_else(|| invalid("packed.ts has no PACKED_LOCALES"))?
        .as_str()
        .replace('\'', "\"");
    let packed_locales: Vec<String> = serde_json::from_str(&raw_locales).map_err(invalid)?;
    check(
        &mut results,
        packed_locales == LOCALES,
        "packed.ts locale columns match LOCALES",
        Some(format!(" (got {packed_locales:?})")),
    );
    let rows_re =
        Regex::new(r#"(?m)^  ("(?:[^"\\]|\\.)*"):\s*(\[[\s\S]*?\]),$"#).map_err(invalid)?;
    let mut packed_keys = std::collections::BTreeSet::new();
    let mut packed_mismatch = 0usize;
    for caps in rows_re.captures_iter(&packed_src) {
        let key: String = serde_json::from_str(&caps[1]).map_err(invalid)?;
        packed_keys.insert(key.clone());
        let Ok(vals) = serde_json::from_str::<Vec<Value>>(&caps[2]) else {
            continue;
        };
        for (i, loc) in LOCALES.iter().enumerate() {
            let expected = catalogs[loc].get(&key);
            let got = vals.get(i).and_then(|v| v.as_str());
            if got != expected.map(String::as_str) {
                packed_mismatch += 1;
            }
        }
    }
    check(
        &mut results,
        packed_mismatch == 0,
        "packed.ts translations match the per-locale catalogs",
        Some(format!(" ({packed_mismatch} mismatched cell(s))")),
    );
    let missing_from_packed: Vec<&String> = source_keys
        .iter()
        .filter(|k| !packed_keys.contains(*k))
        .collect();
    let stale_in_packed: Vec<&String> = packed_keys
        .iter()
        .filter(|k| !source_keys.contains(*k))
        .collect();
    check(
        &mut results,
        missing_from_packed.is_empty() && stale_in_packed.is_empty(),
        "packed.ts key set matches the source sweep exactly",
        Some(format!(
            " (packed.ts missing {}, packed.ts has {} stale)",
            missing_from_packed.len(),
            stale_in_packed.len()
        )),
    );

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    println!("\n{passed}/{} checks passed", results.len());
    if machine {
        println!(
            "{}",
            serde_json::json!({"command":"test-type-i18n","passed":passed,"checks":results.len(),"failures":results.len()-passed})
        );
    }
    if passed != results.len() {
        return Err(invalid("type i18n checks failed"));
    }
    Ok(())
}
