// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native counterpart of the app payload fingerprint rig.
//! Reimplements the pinned `scripts/lib/apphash.mjs` matcher and checks the
//! release scripts share it and refuse payload-less shells.
use regex::Regex;
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path};

const SOURCE: &str = "scripts/test-apphash.ts";
const PIN: &str = "91864cdbfdf2e14d55e709b5ec2de2b26a67b5860cdc42d33ae571d99af06d23";
const HELPER: &str = "scripts/lib/apphash.mjs";
const HELPER_PIN: &str = "fb856dfb2b996a409b0ab87ca70f09dd753162b37f93754dddf65afd80b41e4e";
const PAYLOAD: &str = "scripts/lib/payload.mjs";
const PAYLOAD_PIN: &str = "7976763ffbcee58272d1711d65b062dabbe8d6f1e85abbf1e59b6c972c1cb897";
const GATE: &str = "kernel/src/gate1.ts";
const GATE_PIN: &str = "c4433f6787235d0c4b0debe28a81aebc19372e891b5bd09b233c9506b4d35c0c";
const PAYLOAD_TYPES: [&str; 3] = ["bento/deflate-b64", "bento/deflate-b86", "bento/lzma-b91"];
const B86: [&str; 2] = ["k#9$Qz!r*~^;`(a)", "Zp%&-_.{}|:?@[]"];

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

fn shell(kind: &str, payloads: &[&str]) -> String {
    let mut out = String::from(
        "<!doctype html><html><head><script type=\"application/json\" id=\"bento-doc\">{}</script></head><body>",
    );
    for p in payloads {
        out.push_str(&format!(
            "<script type=\"bento/{kind}\" data-kind=\"js\">{p}</script>"
        ));
    }
    out.push_str("</body></html>");
    out
}

fn app_hash(html: &str, block: &Regex) -> Option<String> {
    let body: String = block
        .captures_iter(html)
        .map(|caps| caps[1].to_string())
        .collect();
    if body.is_empty() {
        return None;
    }
    Some(format!("{:x}", Sha256::digest(body.as_bytes())))
}

fn same_app(a: Option<&str>, b: Option<&str>) -> bool {
    a.is_some() && a == b
}

fn strip_comments(source: &str) -> String {
    source
        .lines()
        .filter(|line| !line.trim_start().starts_with("//"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Rust equivalent of `/[!=]==\s*(shellHash|freshHash|curHash)\b(?!\s*===?\s*null)/`
/// after `src.replace(/(shellHash|freshHash) === null/g, '')`.
fn direct_hash_compare(cleaned: &str, re: &Regex, null_tail: &Regex) -> bool {
    re.find_iter(cleaned)
        .any(|m| !null_tail.is_match(&cleaned[m.end()..]))
}

pub fn handles(command: &str) -> bool {
    command == "test-apphash"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(invalid(format!("unexpected argument: {other}"))),
        }
    }
    let pinned = [
        (SOURCE, PIN),
        (HELPER, HELPER_PIN),
        (PAYLOAD, PAYLOAD_PIN),
        (GATE, GATE_PIN),
    ];
    for (file, want) in pinned {
        let source = fs::read_to_string(root.join(file))?;
        if pin(&source) != want {
            return Err(invalid(format!(
                "{file} changed; review its body before updating the pin"
            )));
        }
    }
    let block = Regex::new(r##"type="bento/(?:deflate-b(?:64|86)|lzma-b91)"[^>]*>([^<]+)<"##)
        .map_err(invalid)?;
    let old_matcher =
        Regex::new(r##"type="bento/deflate-b64"[^>]*>([A-Za-z0-9+/=]+)<"##).map_err(invalid)?;
    let hex64 = Regex::new(r"^[0-9a-f]{64}$").map_err(invalid)?;
    let import_helper =
        Regex::new(r"import \{ appHash, sameApp \} from '\./lib/apphash\.mjs'").map_err(invalid)?;
    let app_hash_eq = Regex::new(r"appHash\([^)]*\)\s*[!=]==").map_err(invalid)?;
    let hash_cmp = Regex::new(r"[!=]==\s*(shellHash|freshHash|curHash)\b").map_err(invalid)?;
    let null_clean = Regex::new(r"(shellHash|freshHash) === null").map_err(invalid)?;
    let null_tail = Regex::new(r"^\s*===?\s*null").map_err(invalid)?;

    let mut results = vec![];
    println!("\nappHash");
    let h86 = app_hash(&shell("deflate-b86", &B86), &block);
    check(
        &mut results,
        h86.as_deref().is_some_and(|h| hex64.is_match(h)),
        "a deflate-b86 shell hashes",
    );
    check(
        &mut results,
        app_hash(&shell("deflate-b64", &["QUJD", "REVG"]), &block).is_some(),
        "a deflate-b64 shell (pre-1.2.0) hashes",
    );
    let h91 = app_hash(&shell("lzma-b91", &B86), &block);
    check(
        &mut results,
        h91.is_some() && h91 == h86,
        "an lzma-b91 shell hashes, and by its text alone (the type is not part of the hash)",
    );
    check(
        &mut results,
        app_hash(&shell("lzma-b86", &B86), &block).is_none()
            && app_hash(&shell("deflate-b91", &B86), &block).is_none(),
        "a pairing that never shipped is not a payload block",
    );
    let gate = fs::read_to_string(root.join(GATE))?;
    let data_types_re =
        Regex::new(r"export const DATA_TYPES[^=]*=\s*new Set\(\[([^\]]*)\]\)").map_err(invalid)?;
    let data_types = data_types_re
        .captures(&gate)
        .ok_or_else(|| invalid("kernel/src/gate1.ts: DATA_TYPES set not found"))?[1]
        .to_string();
    let mut gate_payloads: Vec<String> = Regex::new(r"'([^']+)'")
        .map_err(invalid)?
        .captures_iter(&data_types)
        .map(|c| c[1].to_string())
        .filter(|t| t.starts_with("bento/"))
        .collect();
    gate_payloads.sort();
    let mut payload_types = PAYLOAD_TYPES
        .iter()
        .map(|s| (*s).to_string())
        .collect::<Vec<_>>();
    payload_types.sort();
    check(
        &mut results,
        gate_payloads == payload_types,
        format!(
            "the scripts read exactly the payload types the gate calls data ({})",
            gate_payloads.join(", ")
        ),
    );
    check(
        &mut results,
        app_hash(&shell("deflate-b86", &B86), &block) == h86,
        "deterministic",
    );
    check(
        &mut results,
        app_hash(
            &shell("deflate-b86", &[B86[0], &format!("{}x", B86[1])]),
            &block,
        ) != h86,
        "any payload byte changes it",
    );
    let split = [
        format!("{}{}", B86[0], &B86[1][..3]),
        B86[1][3..].to_string(),
    ];
    check(
        &mut results,
        app_hash(&shell("deflate-b86", &[&split[0], &split[1]]), &block) == h86,
        "the payload, not how it is split across blocks, is what is hashed",
    );
    check(
        &mut results,
        app_hash(
            "<!doctype html><html><body><p>no runtime</p></body></html>",
            &block,
        )
        .is_none(),
        "a file with no payload blocks is null",
    );
    let b86_shell = shell("deflate-b86", &B86);
    check(
        &mut results,
        old_matcher.find_iter(&b86_shell).count() == 0 && h86.is_some(),
        "the pre-#495 matcher finds nothing in a b86 shell; appHash finds it",
    );

    println!("\nsameApp");
    let h64 = app_hash(&shell("deflate-b64", &["QUJD"]), &block);
    check(
        &mut results,
        same_app(h86.as_deref(), h86.as_deref()),
        "the same payload matches",
    );
    check(
        &mut results,
        !same_app(h86.as_deref(), h64.as_deref()),
        "a different payload does not",
    );
    check(
        &mut results,
        !same_app(None, None),
        "null never matches null — \"cannot tell\" is not \"the same\"",
    );
    check(
        &mut results,
        !same_app(None, h86.as_deref()) && !same_app(h86.as_deref(), None),
        "null never matches a hash",
    );

    println!("\nthe scripts use it, and refuse a payload-less shell");
    for file in ["scripts/publish-site.mjs", "scripts/reseed-guestbook.mjs"] {
        let src = strip_comments(&fs::read_to_string(root.join(file))?);
        check(
            &mut results,
            import_helper.is_match(&src)
                && !src.contains("deflate-b")
                && !src.contains("createHash"),
            format!("{file}: imports the shared helper, keeps no private matcher"),
        );
        let cleaned = null_clean.replace_all(&src, "");
        check(
            &mut results,
            !app_hash_eq.is_match(&src) && !direct_hash_compare(&cleaned, &hash_cmp, &null_tail),
            format!("{file}: compares hashes only through sameApp"),
        );
    }
    let ps = strip_comments(&fs::read_to_string(root.join("scripts/publish-site.mjs"))?);
    check(
        &mut results,
        ps.contains("if (shellHash === null) die("),
        "publish-site: a release shell with no payload is a refusal",
    );
    let rs = strip_comments(&fs::read_to_string(
        root.join("scripts/reseed-guestbook.mjs"),
    )?);
    let guard = rs.find("if (freshHash === null)");
    let first_use = rs.find("freshHash.slice");
    check(
        &mut results,
        guard.is_some() && first_use.is_some_and(|u| u > guard.unwrap()),
        "reseed-guestbook: stops on a payload-less shell before any freshHash.slice",
    );

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    println!("\n{passed}/{} checks passed", results.len());
    if machine {
        println!(
            "{}",
            serde_json::json!({"command":"test-apphash","passed":passed,"checks":results.len(),"failures":results.len()-passed})
        );
    }
    if passed != results.len() {
        return Err(invalid("app hash checks failed"));
    }
    Ok(())
}
