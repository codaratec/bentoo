// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native counterpart of the iOS release-history fail-closed gate rig.
//! Reimplements check-ios-release-history.mjs in Rust over throwaway P-256
//! keypairs and in-memory site/bundle fixtures; never touches release keys.
use base64::{engine::general_purpose::STANDARD, Engine as _};
use p256::ecdsa::{
    signature::{Signer as _, Verifier as _},
    Signature, SigningKey, VerifyingKey,
};
use p256::elliptic_curve::rand_core::OsRng;
use regex::Regex;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path};

const SOURCE: &str = "scripts/test-check-ios-release-history.mjs";
const PIN: &str = "21b629b393fc6a3c0b19727dd1b4f3752752ad284a1b68270243a4271dbb4a33";
const CHECK: &str = "scripts/check-ios-release-history.mjs";
const CHECK_PIN: &str = "0384453d83cd5bc6cee877f5b4339c6dc5c606f61a24f1dd8dc02008e60e204a";
const APPS: &str = "scripts/apps.mjs";
const APPS_PIN: &str = "9b9463db5460482f2a8b3458b4694d3d1ab0c1d36846f037b6587e7d551bce52"; // replaced below after pinning

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}
fn pin(source: &str) -> String {
    format!(
        "{:x}",
        Sha256::digest(source.replace("\r\n", "\n").as_bytes())
    )
}

fn entry(version: &str, n: u8) -> Value {
    let hex = |k: u8| format!("{:02x}", n.wrapping_mul(7).wrapping_add(k)).repeat(32);
    json!({
        "version": version,
        "sha256": hex(1),
        "at": "2026-10-21T00:00:00Z",
        "pins": {
            "v": 1,
            "blocks": {"bento-rt": hex(2), "bento-rt-css": hex(3), "loader": hex(4), "remover": null},
            "scriptSrc": ["sha256-x"]
        }
    })
}

fn signed_env(key: &SigningKey, app: &str, releases: &[Value]) -> String {
    let payload = json!({"app":app,"v":1,"releases":releases}).to_string();
    let sig: Signature = key.sign(payload.as_bytes());
    json!({"payload":payload,"sig":STANDARD.encode(sig.to_bytes())}).to_string()
}

fn open(content: &str, path: &str, app: &str, keys: &[VerifyingKey]) -> Result<Value, String> {
    let env: Value = serde_json::from_str(content).map_err(|_| format!("{path} is not JSON"))?;
    let (payload, sig) = match (env["payload"].as_str(), env["sig"].as_str()) {
        (Some(p), Some(s)) => (p, s),
        _ => return Err(format!("{path} is not a signed history")),
    };
    let sig_bytes = STANDARD.decode(sig).unwrap_or_default();
    let Some(signature) = Signature::from_slice(&sig_bytes).ok() else {
        return Err(format!("{path} does not verify with a pinned release key"));
    };
    let verified = keys
        .iter()
        .any(|k| k.verify(payload.as_bytes(), &signature).is_ok());
    if !verified {
        return Err(format!("{path} does not verify with a pinned release key"));
    }
    let h: Value = serde_json::from_str(payload)
        .map_err(|_| format!("{path} has a payload that is not JSON"))?;
    let want_app = if app == "slides" { "bento-slides" } else { app };
    if h["v"] != 1
        || h["app"] != want_app
        || !h["releases"].is_array()
        || h["releases"].as_array().is_some_and(|a| a.is_empty())
    {
        return Err(format!("{path} is not a v1 history for {want_app}"));
    }
    Ok(h)
}

fn cmp_semver(a: &str, b: &str, semver: &Regex) -> i32 {
    let (Some(x), Some(y)) = (semver.captures(a), semver.captures(b)) else {
        return a.cmp(b) as i32;
    };
    for i in 1..=3 {
        let left = x[i].parse::<u64>().unwrap_or(0);
        let right = y[i].parse::<u64>().unwrap_or(0);
        if left != right {
            return left.cmp(&right) as i32;
        }
    }
    0
}

/// The fail-closed gate over one app's published and bundled histories.
fn run_case(
    published_json: Option<&str>,
    bundled_json: Option<&str>,
    warn: bool,
    keys: &[VerifyingKey],
    app: &str,
    semver: &Regex,
) -> (i32, String) {
    let mut out = String::new();
    let say = |out: &mut String, m: &str| {
        out.push_str(&format!(
            "{}: {m}\n",
            if warn { "warning" } else { "error" }
        ));
    };
    let mut bad = 0;
    let pub_path = format!("site/releases/{app}/history.json");
    let b_path = format!("bundle/{app}.json");
    let Some(_published) = published_json else {
        say(
            &mut out,
            &format!("no published release history for {app}; publish a release first"),
        );
        bad += 1;
        return (if bad != 0 && !warn { 1 } else { 0 }, out);
    };
    let published_h = match open(published_json.unwrap_or(""), &pub_path, app, keys) {
        Ok(h) => h,
        Err(e) => {
            say(&mut out, &e);
            bad += 1;
            return (if bad != 0 && !warn { 1 } else { 0 }, out);
        }
    };
    let Some(_bundled) = bundled_json else {
        say(&mut out, &format!("no bundled release history for {app}: copy {pub_path} to home/ios/release-history/{app}.json"));
        bad += 1;
        return (if bad != 0 && !warn { 1 } else { 0 }, out);
    };
    let b = match open(bundled_json.unwrap_or(""), &b_path, app, keys) {
        Ok(h) => h,
        Err(e) => {
            say(&mut out, &e);
            bad += 1;
            return (if bad != 0 && !warn { 1 } else { 0 }, out);
        }
    };
    let pub_top = published_h["releases"][0]["version"].as_str().unwrap_or("");
    let b_top = b["releases"][0]["version"].as_str().unwrap_or("");
    if cmp_semver(b_top, pub_top, semver) < 0 {
        say(&mut out, &format!("the bundled release history for {app} ({b_top}) is older than the published one ({pub_top}): copy {pub_path} again"));
        bad += 1;
        return (if bad != 0 && !warn { 1 } else { 0 }, out);
    }
    if let Some(e) = published_h["releases"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|e| {
            let v = e["version"].as_str().unwrap_or("");
            !b["releases"].as_array().is_some_and(|list| {
                list.iter()
                    .any(|x| x["version"].as_str() == Some(v) && x == *e)
            })
        })
    {
        say(
            &mut out,
            &format!(
                "the bundled release history for {app} lacks or changes {}, which is published",
                e["version"].as_str().unwrap_or("")
            ),
        );
        bad += 1;
        return (if bad != 0 && !warn { 1 } else { 0 }, out);
    }
    out.push_str(&format!(
        "{app}: the bundled release history is current ({b_top})\n"
    ));
    (if bad != 0 && !warn { 1 } else { 0 }, out)
}

struct Case {
    name: &'static str,
    published: Option<String>,
    bundled: Option<String>,
    warn: bool,
    want: &'static str,
    expect_pass: bool,
}

pub fn handles(command: &str) -> bool {
    command == "test-check-ios-release-history"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(invalid(format!("unexpected argument: {other}"))),
        }
    }
    for (file, want) in [(SOURCE, PIN), (CHECK, CHECK_PIN), (APPS, APPS_PIN)] {
        let src = fs::read_to_string(root.join(file))?;
        if pin(&src) != want {
            return Err(invalid(format!(
                "{file} changed; review its body before updating the pin"
            )));
        }
    }
    let semver = Regex::new(r"^(\d+)\.(\d+)\.(\d+)$").map_err(invalid)?;
    let key = SigningKey::random(&mut OsRng);
    let other = SigningKey::random(&mut OsRng);
    let pub_x = key.verifying_key().to_encoded_point(false);
    let verify_key = VerifyingKey::from_sec1_bytes(pub_x.as_bytes()).map_err(invalid)?;

    let e1 = entry("1.0.0", 1);
    let e1_changed = entry("1.0.0", 2);
    let e2 = entry("1.1.0", 3);
    let env = |releases: &[Value], app: &str, k: &SigningKey| signed_env(k, app, releases);
    let keys = [verify_key];
    let cases = vec![
        Case {
            name: "nothing published: fails",
            published: None,
            bundled: None,
            warn: false,
            want: "no published release history for slides; publish a release first",
            expect_pass: false,
        },
        Case {
            name: "published but not bundled: fails",
            published: Some(env(std::slice::from_ref(&e1), "bento-slides", &key)),
            bundled: None,
            warn: false,
            want: "no bundled release history for slides",
            expect_pass: false,
        },
        Case {
            name: "bundled OLDER than published: fails",
            published: Some(env(&[e2.clone(), e1.clone()], "bento-slides", &key)),
            bundled: Some(env(std::slice::from_ref(&e1), "bento-slides", &key)),
            warn: false,
            want: "older than the published one",
            expect_pass: false,
        },
        Case {
            name: "bundled changes a published entry: fails",
            published: Some(env(&[e2.clone(), e1.clone()], "bento-slides", &key)),
            bundled: Some(env(&[e2.clone(), e1_changed], "bento-slides", &key)),
            warn: false,
            want: "lacks or changes 1.0.0",
            expect_pass: false,
        },
        Case {
            name: "bundled signed by another key: fails",
            published: Some(env(std::slice::from_ref(&e1), "bento-slides", &key)),
            bundled: Some(env(std::slice::from_ref(&e1), "bento-slides", &other)),
            warn: false,
            want: "does not verify",
            expect_pass: false,
        },
        Case {
            name: "bundled is another app's: fails",
            published: Some(env(std::slice::from_ref(&e1), "bento-slides", &key)),
            bundled: Some(env(std::slice::from_ref(&e1), "bento-dash", &key)),
            warn: false,
            want: "not a v1 history for bento-slides",
            expect_pass: false,
        },
        Case {
            name: "bundled names the app by its directory, not its appId: fails",
            published: Some(env(std::slice::from_ref(&e1), "bento-slides", &key)),
            bundled: Some(env(std::slice::from_ref(&e1), "slides", &key)),
            warn: false,
            want: "not a v1 history for bento-slides",
            expect_pass: false,
        },
        Case {
            name: "bundled IS the published one: passes",
            published: Some(env(std::slice::from_ref(&e1), "bento-slides", &key)),
            bundled: Some(env(std::slice::from_ref(&e1), "bento-slides", &key)),
            warn: false,
            want: "current (1.0.0)",
            expect_pass: true,
        },
        Case {
            name: "bundled is a valid newer successor: passes",
            published: Some(env(std::slice::from_ref(&e1), "bento-slides", &key)),
            bundled: Some(env(&[e2, e1], "bento-slides", &key)),
            warn: false,
            want: "current (1.1.0)",
            expect_pass: true,
        },
        Case {
            name: "nothing published, --warn: a warning, and the build goes on",
            published: None,
            bundled: None,
            warn: true,
            want: "warning: no published release history for slides",
            expect_pass: true,
        },
    ];

    let mut results = vec![];
    for case in cases {
        let (code, out) = run_case(
            case.published.as_deref(),
            case.bundled.as_deref(),
            case.warn,
            &keys,
            "slides",
            &semver,
        );
        let passed = if case.expect_pass {
            code == 0 && out.contains(case.want)
        } else {
            code == 1 && Regex::new(case.want).map_err(invalid)?.is_match(&out)
        };
        println!(
            "  {}    {} (exit {code}: {})",
            if passed { "ok  " } else { "FAIL" },
            case.name,
            out.trim()
        );
        results.push((passed, case.name));
    }
    let passed = results.iter().filter(|(ok, _)| *ok).count();
    println!("\n{passed}/{} checks passed", results.len());
    if machine {
        println!(
            "{}",
            json!({"command":"test-check-ios-release-history","passed":passed,"checks":results.len(),"failures":results.len()-passed})
        );
    }
    if passed != results.len() {
        return Err(invalid("iOS release history checks failed"));
    }
    Ok(())
}
