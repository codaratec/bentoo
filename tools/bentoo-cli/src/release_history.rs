// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native counterpart of scripts/test-release-history.ts (K4, security §36).
//! Reuses the gate-1 pin scanner and the native release-history/signing path,
//! driving sign-history end to end with a throwaway P-256 TEST key only.
use crate::{
    release_artifacts::{self, sign_history, SignHistoryOptions},
    release_pins::{self, Pins},
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use p256::ecdsa::SigningKey;
use p256::elliptic_curve::rand_core::OsRng;
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use std::{
    cmp::Ordering,
    fs, io,
    path::{Path, PathBuf},
};

const SOURCE: &str = "scripts/test-release-history.ts";
const PIN: &str = "f24fac7b56bd7687444968ba4407a65b6019842a720e8f19de5000f2b5c01cf7";
const HISTORY_LIB: &str = "scripts/lib/release-history.mjs";
const HISTORY_PIN: &str = "6405cb5cedd793793241714f9e722a20e5354faf5763fa1824bf0f0fba85c807";
const PINS_LIB: &str = "scripts/lib/release-pins.mjs";
const PINS_PIN: &str = "86e0aa0029fcfec8bf3b915a7f13a7c6f16f864d37b1b97387f2ec27b2adc0c9";
const SIGN_HISTORY: &str = "scripts/sign-history.mjs";
const SIGN_HISTORY_PIN: &str = "d076ca9302ef513efd43774ee9a2c7d83aad2812135370cd795e841d02d2a109";
const SIGN_PAYLOAD: &str = "scripts/sign-payload.mjs";
const SIGN_PAYLOAD_PIN: &str = "6f2c66d694ed87cd5a4864a5acbb0746db31803bc46784b21976d63d01166104";
const GATE1: &str = "kernel/src/gate1.ts";
const GATE1_PIN: &str = "c4433f6787235d0c4b0debe28a81aebc19372e891b5bd09b233c9506b4d35c0c";
const AT: &str = "2026-10-21T00:00:00.000Z";
const S: &str = "scr";

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}
fn pin(source: &str) -> String {
    format!(
        "{:x}",
        Sha256::digest(source.replace("\r\n", "\n").as_bytes())
    )
}
fn sha_hex(bytes: impl AsRef<[u8]>) -> String {
    format!("{:x}", Sha256::digest(bytes.as_ref()))
}
fn version(value: &str) -> Option<[f64; 3]> {
    let parts: Vec<_> = value.split('.').collect();
    if parts.len() != 3
        || parts
            .iter()
            .any(|p| p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit()))
    {
        return None;
    }
    Some([
        parts[0].parse().ok()?,
        parts[1].parse().ok()?,
        parts[2].parse().ok()?,
    ])
}
/// Frozen gate1.ts cmpVersion uses JavaScript Number, including rounding above 2^53.
fn cmp_version(a: &str, b: &str) -> Ordering {
    for (x, y) in version(a).unwrap().into_iter().zip(version(b).unwrap()) {
        let d = x - y;
        if d < 0.0 {
            return Ordering::Less;
        }
        if d > 0.0 {
            return Ordering::Greater;
        }
    }
    Ordering::Equal
}
fn payload_json(value: &Value) -> String {
    serde_json::to_string(value).unwrap_or_default()
}

#[derive(Clone, Default)]
struct HtmlOpts {
    rt: Option<String>,
    css: Option<String>,
    loader: Option<String>,
    remover: Option<Option<String>>,
    extra: Option<String>,
}
fn html(o: &HtmlOpts) -> String {
    let open = format!("<{S}ipt");
    let close = format!("</{S}ipt>");
    let remover = match &o.remover {
        None => format!(
            "<div data-bento-preview=\"1\">p</div><{open} data-bento-preview=\"1\">rm(){close}>"
        ),
        Some(None) => String::new(),
        Some(Some(code)) => format!(
            "<div data-bento-preview=\"1\">p</div><{open} data-bento-preview=\"1\">{code}{close}>"
        ),
    };
    format!(
        concat!(
            "<!DOCTYPE html><html><head><{open} type=\"application/bento+json\" id=\"bento-doc\">{{}}{close}>",
            "<{open} type=\"bento/deflate-b86\" id=\"bento-rt-css\">{css}{close}>",
            "<{open} type=\"bento/deflate-b86\" id=\"bento-rt\">{rt}{close}>",
            "<{open}>{loader}{close}>{extra}</head><body>{remover}</body></html>"
        ),
        open = open,
        close = close,
        css = o.css.as_deref().unwrap_or("CSS1"),
        rt = o.rt.as_deref().unwrap_or("RT1"),
        loader = o.loader.as_deref().unwrap_or("load1()"),
        extra = o.extra.as_deref().unwrap_or(""),
        remover = remover,
    )
}
fn release(version: &str, o: &HtmlOpts) -> (Value, String) {
    let mut shell_opts = o.clone();
    shell_opts.remover = Some(None);
    let shell = html(&shell_opts);
    let saved = html(o);
    let digest: String = format!("{}{}", version.replace('.', ""), "a".repeat(64))
        .chars()
        .take(64)
        .collect();
    let pins = release_pins::derive_pins(&shell, &saved, false).expect("synthetic release pins");
    (
        json!({
            "version": version,
            "sha256": digest,
            "at": AT,
            "pins": pins.to_json()
        }),
        saved,
    )
}
fn history(app: &str, releases: Vec<Value>) -> Value {
    json!({"app": app, "v": 1, "releases": releases})
}
fn next_history(app: &str, held: Option<&Value>, entry: &Value) -> io::Result<Value> {
    release_artifacts::next_history(app, held, entry)
}
/// The host's acceptHistory() anti-rollback rule from kernel/src/gate1.ts.
fn accept_history(held: Option<&Value>, incoming: &Value, app: &str) -> Result<(), String> {
    release_artifacts::validate_history(incoming).map_err(|e| format!("malformed: {e}"))?;
    if incoming["app"] != app {
        return Err(format!("for {}, not {app}", incoming["app"]));
    }
    let Some(held) = held else { return Ok(()) };
    let incoming_releases = incoming["releases"].as_array().unwrap();
    let held_releases = held["releases"].as_array().unwrap();
    if incoming_releases.is_empty()
        || (!held_releases.is_empty()
            && cmp_version(
                incoming_releases[0]["version"].as_str().unwrap(),
                held_releases[0]["version"].as_str().unwrap(),
            ) == Ordering::Less)
    {
        return Err("rollback: its newest release is older than the newest already held".into());
    }
    for kept in held_releases {
        let Some(there) = incoming_releases
            .iter()
            .find(|e| e["version"] == kept["version"])
        else {
            return Err(format!(
                "rollback: it lacks {}, which is already held",
                kept["version"].as_str().unwrap_or("")
            ));
        };
        if payload_json(there) != payload_json(kept) {
            return Err(format!(
                "{} changed: a history never changes an entry",
                kept["version"]
            ));
        }
    }
    Ok(())
}
/// The host's matchRelease(): ONE entry matching EVERY block, or UNKNOWN.
fn match_release(history: &Value, html: &str) -> Option<String> {
    let rt_blocks: Vec<_> = release_pins::scan_blocks(html)
        .into_iter()
        .filter(|b| b.id.as_deref() == Some("bento-rt"))
        .collect();
    if rt_blocks.len() != 1 {
        return None;
    }
    let rt_hash = sha_hex(rt_blocks[0].text);
    let full: Vec<&Value> = history["releases"]
        .as_array()?
        .iter()
        .filter(|entry| entry["pins"]["blocks"]["bento-rt"] == rt_hash)
        .filter(|entry| {
            Pins::from_json(&entry["pins"])
                .ok()
                .is_some_and(|pins| release_pins::check_against_pins(html, &pins).is_empty())
        })
        .collect();
    (full.len() == 1).then(|| full[0]["version"].as_str().unwrap_or("").to_string())
}
fn throwaway_key(dir: &Path) -> (PathBuf, Value) {
    let secret = SigningKey::random(&mut OsRng);
    let point = secret.verifying_key().to_encoded_point(false);
    let bytes = point.as_bytes();
    let jwk = json!({
        "kty": "EC",
        "crv": "P-256",
        "x": URL_SAFE_NO_PAD.encode(&bytes[1..33]),
        "y": URL_SAFE_NO_PAD.encode(&bytes[33..65]),
    });
    let mut private = jwk.clone();
    private["d"] = json!(URL_SAFE_NO_PAD.encode(secret.to_bytes()));
    let pair = json!({"private": private, "public": jwk.clone()});
    let key_path = dir.join("key.json");
    let public_path = dir.join("public.json");
    fs::write(&key_path, pair.to_string()).unwrap();
    fs::write(&public_path, jwk.to_string()).unwrap();
    (key_path, jwk)
}
#[allow(clippy::too_many_arguments)]
fn sign_cmd(
    app: &str,
    version: &str,
    shell: &Path,
    pins: &Path,
    held: Option<&Path>,
    key: &Path,
    public: &Value,
    out: &Path,
) -> bool {
    let entry = match sign_history(&SignHistoryOptions {
        app,
        version,
        shell,
        pins,
        key,
        held,
        seed: None,
        trusted_public_key: public,
        at: AT,
    }) {
        Ok(envelope) => envelope,
        Err(_) => return false,
    };
    fs::write(out, entry).is_ok()
}

pub fn handles(command: &str) -> bool {
    command == "test-release-history"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(invalid(format!("unexpected argument: {other}"))),
        }
    }
    for (path, expected) in [
        (SOURCE, PIN),
        (HISTORY_LIB, HISTORY_PIN),
        (PINS_LIB, PINS_PIN),
        (SIGN_HISTORY, SIGN_HISTORY_PIN),
        (SIGN_PAYLOAD, SIGN_PAYLOAD_PIN),
        (GATE1, GATE1_PIN),
    ] {
        let source = fs::read_to_string(root.join(path))?;
        if pin(&source) != expected {
            return Err(invalid(format!(
                "{path} changed; review its body before updating the pin"
            )));
        }
    }

    let mut checks: Vec<(bool, String)> = Vec::new();
    let mut ok = |cond: bool, msg: &str| checks.push((cond, msg.to_string()));

    let r1 = release("1.0.0", &HtmlOpts::default());
    let r2 = release(
        "1.1.0",
        &HtmlOpts {
            loader: Some("load2()".into()),
            ..Default::default()
        },
    );
    let r3 = release(
        "1.2.0",
        &HtmlOpts {
            rt: Some("RT3".into()),
            loader: Some("load3()".into()),
            ..Default::default()
        },
    );

    // the history only grows (nextHistory)
    let h1 = next_history("bento-test", None, &r1.0).unwrap();
    ok(
        h1["releases"].as_array().is_some_and(|r| r.len() == 1)
            && release_artifacts::validate_history(&h1).is_ok(),
        "the first history holds the first release",
    );
    let h2 = next_history("bento-test", Some(&h1), &r2.0).unwrap();
    ok(
        h2["releases"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["version"].as_str().unwrap())
            .collect::<Vec<_>>()
            .join(",")
            == "1.1.0,1.0.0",
        "a newer release is added, newest first",
    );
    ok(
        next_history("bento-test", Some(&h2), &r2.0).unwrap()["releases"]
            .as_array()
            .unwrap()
            .len()
            == 2,
        "re-signing the same release is a no-op",
    );
    ok(
        next_history(
            "bento-test",
            Some(&h2),
            &release("1.0.5", &HtmlOpts::default()).0,
        )
        .is_err(),
        "a release older than the newest held is refused",
    );
    let mut changed = r2.0.clone();
    changed["sha256"] = json!("b".repeat(64));
    ok(
        next_history("bento-test", Some(&h2), &changed).is_err(),
        "a changed entry for a held version is refused",
    );
    ok(
        next_history(
            "bento-other",
            Some(&h2),
            &release("2.0.0", &HtmlOpts::default()).0,
        )
        .is_err(),
        "a history held for another app is refused",
    );

    // a host accepts a history only forward (acceptHistory)
    let h3 = next_history("bento-test", Some(&h2), &r3.0).unwrap();
    ok(
        accept_history(None, &h1, "bento-test").is_ok(),
        "the first history a host sees is accepted",
    );
    ok(
        accept_history(Some(&h2), &h3, "bento-test").is_ok(),
        "a newer history that keeps every held entry is accepted",
    );
    ok(
        accept_history(Some(&h2), &h2, "bento-test").is_ok(),
        "the same history again is accepted",
    );
    let lacks = history(
        "bento-test",
        h3["releases"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["version"] != "1.0.0")
            .cloned()
            .collect(),
    );
    ok(
        accept_history(Some(&h2), &lacks, "bento-test").is_err_and(|r| r.contains("lacks 1.0.0")),
        "ROLLBACK refused: a history lacking an entry the host holds",
    );
    ok(
        accept_history(Some(&h3), &h2, "bento-test").is_err_and(|r| r.contains("older")),
        "ROLLBACK refused: a replayed older history (lower newest version)",
    );
    let mut changed = h3.clone();
    for entry in changed["releases"].as_array_mut().unwrap() {
        if entry["version"] == "1.0.0" {
            entry["sha256"] = json!("c".repeat(64));
        }
    }
    ok(
        accept_history(Some(&h3), &changed, "bento-test").is_err(),
        "a history that changes a held entry is refused",
    );
    ok(
        accept_history(None, &h3, "bento-other").is_err(),
        "another app's history is refused",
    );
    let reversed = history(
        "bento-test",
        h3["releases"]
            .as_array()
            .unwrap()
            .iter()
            .rev()
            .cloned()
            .collect(),
    );
    ok(
        accept_history(None, &reversed, "bento-test").is_err(),
        "a history not newest-first is refused",
    );

    // a file matches ONE release on EVERY block, or is UNKNOWN (matchRelease)
    ok(
        match_release(&h3, &r1.1).as_deref() == Some("1.0.0"),
        "a 1.0.0 file matches 1.0.0",
    );
    ok(
        match_release(&h3, &r2.1).as_deref() == Some("1.1.0"),
        "1.0.0 and 1.1.0 share a runtime; the loader tells them apart",
    );
    ok(
        match_release(
            &h3,
            &html(&HtmlOpts {
                loader: Some("loadX()".into()),
                ..Default::default()
            }),
        )
        .is_none(),
        "a known runtime with an unknown loader is UNKNOWN (a partial match)",
    );
    ok(
        match_release(
            &h3,
            &html(&HtmlOpts {
                remover: Some(Some("rmX()".into())),
                ..Default::default()
            }),
        )
        .is_none(),
        "an unknown remover is UNKNOWN",
    );
    ok(
        match_release(
            &h3,
            &html(&HtmlOpts {
                css: Some("CSSX".into()),
                ..Default::default()
            }),
        )
        .is_none(),
        "an unknown stylesheet block is UNKNOWN",
    );
    ok(
        match_release(
            &h3,
            &html(&HtmlOpts {
                extra: Some(format!("<{S}ipt>evil()</{S}ipt>")),
                ..Default::default()
            }),
        )
        .is_none(),
        "an extra executable script is UNKNOWN",
    );
    ok(
        match_release(
            &h3,
            &html(&HtmlOpts {
                extra: Some(format!(
                    "<{S}ipt type=\"bento/deflate-b86\" id=\"bento-rt\">RT1</{S}ipt>"
                )),
                ..Default::default()
            }),
        )
        .is_none(),
        "two bento-rt blocks are UNKNOWN (exactly one per id)",
    );
    ok(
        match_release(
            &h3,
            &html(&HtmlOpts {
                rt: Some("RTX".into()),
                ..Default::default()
            }),
        )
        .is_none(),
        "an unknown runtime is UNKNOWN",
    );
    let mut twin_entry = r1.0.clone();
    twin_entry["version"] = json!("1.3.0");
    let mut releases = vec![twin_entry];
    releases.extend(h3["releases"].as_array().unwrap().iter().cloned());
    let twin = history("bento-test", releases);
    ok(
        match_release(&twin, &r1.1).is_none(),
        "two entries with identical blocks are ambiguous: UNKNOWN",
    );

    // the grammar (security, 2026-10-21): only Bento data types are inert; foreign markup is UNKNOWN
    {
        let genuine = r1.1.clone();
        ok(
            match_release(&h3, &genuine).as_deref() == Some("1.0.0"),
            "control: the genuine file matches",
        );
        let head = |extra: &str| genuine.replace("</head>", &format!("{extra}</head>"));
        let body = |extra: &str| genuine.replace("</body>", &format!("{extra}</body>"));
        let rows: Vec<(&str, String)> = vec![
            (
                "an external <script src=…>",
                head(&format!(
                    "<{S}ipt src=\"https://evil.example/x.js\"></{S}ipt>"
                )),
            ),
            (
                "a script of an unknown type",
                head(&format!("<{S}ipt type=\"text/x-template\">x</{S}ipt>")),
            ),
            (
                "an inline type=\"module\" script",
                head(&format!("<{S}ipt type=\"module\">x</{S}ipt>")),
            ),
            (
                "type=\"Module\" (another case)",
                head(&format!("<{S}ipt type=\"Module\">x</{S}ipt>")),
            ),
            (
                "type=\"text/JavaScript\" (a JS type, mixed case)",
                head(&format!("<{S}ipt type=\"text/JavaScript\">x</{S}ipt>")),
            ),
            (
                "a data type in different case",
                genuine.replace(
                    "type=\"application/bento+json\"",
                    "type=\"Application/Bento+JSON\"",
                ),
            ),
            ("an uppercase <SCRIPT>", head("<SCRIPT>x</SCRIPT>")),
            (
                "a NUL inside the type attribute name",
                genuine.replace(
                    "type=\"bento/deflate-b86\" id=\"bento-rt\"",
                    "ty\0pe=\"bento/deflate-b86\" id=\"bento-rt\"",
                ),
            ),
            (
                "an <iframe>",
                body("<iframe src=\"https://evil.example/\"></iframe>"),
            ),
            ("an <object>", body("<object data=\"x\"></object>")),
            ("an <embed>", body("<embed src=\"x\">")),
            ("a <base>", head("<base href=\"https://evil.example/\">")),
            (
                "a <meta> refresh",
                head("<meta http-equiv=\"refresh\" content=\"0;url=https://evil.example/\">"),
            ),
            (
                "a <meta> CSP",
                head("<meta http-equiv='Content-Security-Policy' content=\"script-src *\">"),
            ),
            (
                "an on*= attribute",
                genuine.replace("<body>", "<body onload=\"evil()\">"),
            ),
            (
                "a comment holding a <script>, before the loader",
                head(&format!("<!-- <{S}ipt>evil()</{S}ipt> -->")),
            ),
            (
                "a <script> inside <textarea>",
                body(&format!("<textarea><{S}ipt>x</{S}ipt></textarea>")),
            ),
            (
                "a <script> inside <title>",
                head(&format!("<title><{S}ipt>x</{S}ipt></title>")),
            ),
            (
                "a <script> inside <style>",
                head(&format!("<style>/* <{S}ipt>x</{S}ipt> */</style>")),
            ),
            (
                "the document block holding a raw \"<\"",
                genuine.replace("id=\"bento-doc\">{}<", "id=\"bento-doc\">{\"x\":\"<b>\"}<"),
            ),
            (
                "\"<!--<script\" inside the document block",
                genuine.replace(
                    "id=\"bento-doc\">{}<",
                    &format!("id=\"bento-doc\">{{\"x\":\"<!--<{S}ipt>\"}}<"),
                ),
            ),
        ];
        for (name, candidate) in rows {
            ok(
                match_release(&h3, &candidate).is_none(),
                &format!("UNKNOWN: {name}"),
            );
        }
        let single_quoted =
            genuine.replace("type=\"bento/deflate-b86\"", "type='bento/deflate-b86'");
        ok(
            match_release(&h3, &single_quoted).as_deref() == Some("1.0.0"),
            "single-quoted attributes parse the same (still matches)",
        );
        let unquoted = genuine.replace("type=\"bento/deflate-b86\"", "type=bento/deflate-b86");
        ok(
            match_release(&h3, &unquoted).as_deref() == Some("1.0.0"),
            "unquoted attributes parse the same (still matches)",
        );
        let space_close = genuine.replace(
            &format!("id=\"bento-rt\">RT1</{S}ipt>"),
            &format!("id=\"bento-rt\">RT1</{S}ipt >"),
        );
        ok(
            match_release(&h3, &space_close).as_deref() == Some("1.0.0"),
            "\"</script >\" closes a block like \"</script>\"",
        );
    }

    // sign-history.mjs, end to end with a TEST key
    {
        let dir = std::env::temp_dir().join(format!("bentoo-history-{}", std::process::id()));
        fs::create_dir_all(&dir)?;
        let (key, public) = throwaway_key(&dir);
        let shell = dir.join("shell.html");
        fs::write(
            &shell,
            html(&HtmlOpts {
                remover: Some(None),
                ..Default::default()
            }),
        )?;
        let pins = dir.join("pins.json");
        fs::write(&pins, r1.0["pins"].to_string())?;
        let h1_path = dir.join("h1.json");
        ok(
            sign_cmd(
                "bento-test",
                "1.0.0",
                &shell,
                &pins,
                None,
                &key,
                &public,
                &h1_path,
            ),
            "the first history is signed",
        );
        let first = release_artifacts::verify_envelope(&fs::read_to_string(&h1_path)?, &public);
        ok(
            first.is_ok_and(|v| {
                v["releases"]
                    .as_array()
                    .is_some_and(|r| r.len() == 1 && r[0]["version"] == "1.0.0")
            }),
            "and verifies, with the release in it",
        );
        let h2_path = dir.join("h2.json");
        ok(
            sign_cmd(
                "bento-test",
                "1.1.0",
                &shell,
                &pins,
                Some(&h1_path),
                &key,
                &public,
                &h2_path,
            ),
            "a newer release is appended to the held history",
        );
        ok(
            release_artifacts::verify_envelope(&fs::read_to_string(&h2_path)?, &public)
                .is_ok_and(|v| v["releases"].as_array().is_some_and(|r| r.len() == 2)),
            "and the new history holds both",
        );
        ok(
            !sign_cmd(
                "bento-test",
                "1.0.5",
                &shell,
                &pins,
                Some(&h2_path),
                &key,
                &public,
                &dir.join("bad.json"),
            ),
            "an older release is refused by the CLI",
        );
        let mut envelope: Map<String, Value> =
            serde_json::from_str(&fs::read_to_string(&h2_path)?).unwrap();
        envelope["payload"] = json!(envelope["payload"]
            .as_str()
            .unwrap()
            .replace("1.0.0", "0.9.0"));
        let tampered = dir.join("tampered.json");
        fs::write(&tampered, Value::Object(envelope).to_string())?;
        ok(
            !sign_cmd(
                "bento-test",
                "1.2.0",
                &shell,
                &pins,
                Some(&tampered),
                &key,
                &public,
                &dir.join("bad2.json"),
            ),
            "a held history with a broken signature is refused, never re-signed",
        );
        let _ = fs::remove_dir_all(&dir);
    }

    let passed = checks.iter().filter(|(ok, _)| *ok).count();
    println!("\n{passed}/{} checks passed", checks.len());
    if machine {
        println!(
            "{}",
            json!({
                "command": "test-release-history",
                "passed": passed,
                "checks": checks.len(),
                "failures": checks.len() - passed
            })
        );
    }
    for (ok, message) in &checks {
        if !ok {
            eprintln!("  FAIL  {message}");
        }
    }
    if passed != checks.len() {
        return Err(invalid("release history checks failed"));
    }
    Ok(())
}
