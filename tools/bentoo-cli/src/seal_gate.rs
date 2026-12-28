// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native counterpart of the sealed-test key-handoff gate control.
//! The release shell built from the same source must pass the full native
//! conformance gate, while a sealtest shell whose runtime payload carries the
//! test-key hook must be refused FOR THE HOOK — inside a deflated payload, not
//! by a plain scan of the HTML.
use crate::{shell_gate, type_i18n::pin};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    num::NonZeroU64,
    path::{Path, PathBuf},
};

const SOURCE: &str = "scripts/test-seal-gate.mjs";
const PIN: &str = "7cb5307bb49348b086a423b81be66f1a8ca65057ae5f98209b0db2b720818310";
const PACKAGE: &str = "slides/package.json";
const PACKAGE_PIN: &str = "7ff593ac3b68c1cce749e7eec24222d286db50e1abe9bc7d064064bddc427eee";
const RELEASE: &str = "slides/dist-single/bentoo_slides.bento.html";
const SEAL: &str = "__bentoTestSeal";

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}

fn deflate_raw(text: &str) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    zopfli::compress(
        zopfli::Options {
            iteration_count: NonZeroU64::new(1).unwrap(),
            maximum_block_splits: 0,
            ..Default::default()
        },
        zopfli::Format::Deflate,
        text.as_bytes(),
        &mut bytes,
    )
    .map_err(invalid)?;
    let restored = miniz_oxide::inflate::decompress_to_vec_with_limit(&bytes, text.len())
        .map_err(|e| invalid(format!("deflate round-trip failed: {e:?}")))?;
    if restored != text.as_bytes() {
        return Err(invalid("deflate payload did not round-trip byte exactly"));
    }
    Ok(bytes)
}

/// A compressed shell whose runtime payload carries the sealed-test hook.
/// Its raw HTML is hook-free, so only decoding the deflated payload can see it.
fn synthetic_sealtest() -> io::Result<String> {
    let runtime = format!("'use strict';var {SEAL} = {{}};window.bento = {{ doc: {{}} }};");
    let encoded = STANDARD.encode(deflate_raw(&runtime)?);
    Ok(format!(
        "<!DOCTYPE html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>t</title>\n\
         <script type=\"application/bento+json\" id=\"bento-doc\">{{\"format\":\"bento/slides\"}}</script></head>\n\
         <body><script id=\"bento-rt\" type=\"bento/deflate-b64\" data-len=\"{}\">{}</script></body></html>\n",
        encoded.len(),
        encoded
    ))
}

pub fn handles(command: &str) -> bool {
    command == "test-seal-gate"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(invalid(format!("unexpected argument: {other}"))),
        }
    }
    for (file, want) in [(SOURCE, PIN), (PACKAGE, PACKAGE_PIN)] {
        let src = fs::read_to_string(root.join(file))?;
        if pin(&src) != want {
            return Err(invalid(format!(
                "{file} changed; review its body before updating the pin"
            )));
        }
    }
    // The original rig builds dist-sealtest with `npm run build:sealtest`;
    // pin the script that wires that build so this control cannot drift.
    let package: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(root.join(PACKAGE))?).map_err(invalid)?;
    if !package["scripts"]["build:sealtest"]
        .as_str()
        .is_some_and(|s| s.contains("--sealtest"))
    {
        return Err(invalid(
            "slides/package.json build:sealtest no longer passes --sealtest",
        ));
    }
    // Native shell-gate's own authority pins cover shell-gate.mjs and its codecs.
    shell_gate::check_authorities(root).map_err(invalid)?;

    let release_path = root.join(RELEASE);
    let release_html = fs::read_to_string(&release_path)?;
    let test_html = synthetic_sealtest()?;
    let tmp_dir = std::env::temp_dir().join(format!(
        "bentoo-seal-gate-{}-{}",
        std::process::id(),
        Sha256::digest(test_html.as_bytes())
            .iter()
            .take(4)
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
    ));
    fs::create_dir_all(&tmp_dir)?;
    let test_path: PathBuf = tmp_dir.join("sealtest.bento.html");
    fs::write(&test_path, &test_html)?;

    let mut results = vec![];
    let mut check = |ok: bool, message: String| {
        println!("  {}    {}", if ok { "ok" } else { "FAIL" }, message);
        results.push((ok, message));
    };
    let refusal = |result: Result<shell_gate::GateReport, shell_gate::GateError>| match result {
        Ok(_) => None,
        Err(e) => Some(e.message),
    };

    let r1 = refusal(shell_gate::gate_file(root, &test_path));
    let hook = r1
        .as_deref()
        .is_some_and(|m| m.contains("sealed-test key handoff"));
    check(
        hook,
        format!(
            "the full gate refuses the sealtest shell, for the hook ({})",
            r1.as_deref().unwrap_or("passed")
        ),
    );
    check(
        hook && r1.as_deref().is_some_and(|m| m.contains("payload #")),
        "it found the hook INSIDE a deflated payload: a plain scan of the HTML would not".into(),
    );
    check(
        !test_html.contains(SEAL),
        "control: the hook is not visible in the raw HTML of the test shell".into(),
    );
    check(
        shell_gate::check_no_test_seal(&release_html).is_ok(),
        "the release shell carries no hook".into(),
    );
    let r5 = refusal(shell_gate::gate_file(root, &release_path));
    check(
        r5.is_none(),
        format!(
            "the full gate passes the release shell ({})",
            r5.as_deref().unwrap_or("passed")
        ),
    );

    let _ = fs::remove_dir_all(&tmp_dir);
    let passed = results.iter().filter(|(ok, _)| *ok).count();
    println!("\n{passed}/{} checks passed", results.len());
    if machine {
        println!(
            "{}",
            serde_json::json!({"command":"test-seal-gate","passed":passed,"checks":results.len(),"failures":results.len()-passed})
        );
    }
    if passed != results.len() {
        return Err(invalid("seal gate checks failed"));
    }
    Ok(())
}
