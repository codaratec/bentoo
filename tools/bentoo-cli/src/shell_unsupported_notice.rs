// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native counterpart of the unsupported-browser notice rig.
//! Builds synthetic shells with the native packer for each app, opens them in
//! Chrome with TextDecoder removed and verifies that the loader's one message
//! names that app's kind of file and no other; the packaged slides shell is
//! checked the same way when present.
use crate::{browser::Browser, pack, shell_gate, type_i18n::pin};
use serde_json::json;
use std::{fs, io, path::Path, thread, time::Duration};

const SOURCE: &str = "scripts/test-shell-unsupported-notice-browser.mjs";
const PIN: &str = "5cc1db73075c1b58d5f67af50e3eaa55128b67f65832b0bb6207990a0d65b969";
const LOADER: &str = "tools/bentoo-cli/src/pack/assets/loader.js";
const LOADER_PIN: &str = "8e73cb3ddf60197d966218c22e6648a9a59d0e7462b9d76a2c7d2922060c9abf";
const POSTBUILD: &str = "scripts/postbuild-compress.mjs";
const POSTBUILD_PIN: &str = "f3815234aab76c1a26270d18693c60f2119379ca1d5492a21b258e2e463718f2";
const SLIDES_SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
const NO_DECODER: &str = "delete window.TextDecoder";

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}

fn want(app: &str) -> &'static str {
    match app {
        "slides" => "This is a bentoo/slides presentation.",
        "dash" => "This is a bentoo/dash spreadsheet.",
        "spaces" => "This is a bentoo/spaces space.",
        "type" => "This is a bentoo/type document.",
        other => panic!("unexpected app {other}"),
    }
}

fn synthetic(app: &str) -> String {
    format!(
        "<!DOCTYPE html><html><head><meta charset=\"UTF-8\"><title>t</title>\n\
         <meta name=\"generator\" content=\"bento-{app}\">\n\
         <script type=\"module\" crossorigin>var __bentoTransient = '[data-bento-transient]'; window.bento = {{ doc: {{}} }}</script>\n\
         <style rel=\"stylesheet\" crossorigin>#app{{color:red}}</style>\n\
         <script type=\"application/bento+json\" id=\"bento-doc\">{{}}</script></head>\n\
         <body><style>#bento-splash{{opacity:.5}}</style><div id=\"bento-splash\"><div>splash</div></div><div id=\"app\"></div></body></html>"
    )
}

fn check(results: &mut Vec<(bool, String)>, ok: bool, message: impl Into<String>) {
    let message = message.into();
    println!("  {}    {}", if ok { "ok" } else { "FAIL" }, message);
    results.push((ok, message));
}

fn notice(browser: &Browser, file: &Path) -> io::Result<String> {
    let url = reqwest::Url::from_file_path(file)
        .map_err(|_| invalid("invalid synthetic shell path"))?
        .to_string();
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command(
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source":NO_DECODER}),
    )?;
    page.command("Page.navigate", json!({"url":url}))?;
    let until = std::time::Instant::now() + Duration::from_secs(8);
    loop {
        let text = page.evaluate("document.body?.innerText ?? ''")?;
        if text
            .as_str()
            .is_some_and(|t| t.contains("needs a browser released") || t.contains("needs a current browser"))
        {
            break;
        }
        if std::time::Instant::now() >= until {
            break;
        }
        thread::sleep(Duration::from_millis(100));
    }
    let text = page
        .evaluate("document.body?.innerText ?? ''")?
        .as_str()
        .unwrap_or("")
        .to_string();
    let _ = page.command("Page.close", json!({}));
    Ok(text)
}

pub fn handles(command: &str) -> bool {
    command == "test-shell-unsupported-notice-browser"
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
        (LOADER, LOADER_PIN),
        (POSTBUILD, POSTBUILD_PIN),
    ] {
        let src = fs::read_to_string(root.join(file))?;
        if pin(&src) != want {
            return Err(invalid(format!(
                "{file} changed; review its body before updating the pin"
            )));
        }
    }
    shell_gate::check_authorities(root).map_err(invalid)?;

    let dir = std::env::temp_dir().join(format!("bentoo-loader-notice-{}", std::process::id()));
    fs::create_dir_all(&dir)?;
    let browser = Browser::launch()?;
    let mut results = vec![];
    let mut failed = false;
    for app in ["slides", "dash", "spaces", "type"] {
        let html = pack::pack_html(root, app, &synthetic(app)).map_err(invalid)?;
        let file = dir.join(format!("{app}.html"));
        fs::write(&file, html)?;
        let text = match notice(&browser, &file) {
            Ok(text) => text,
            Err(error) => {
                failed = true;
                check(&mut results, false, format!("{app}: could not be checked — {error}"));
                continue;
            }
        };
        let expected = want(app);
        let others: Vec<&str> = ["slides", "dash", "spaces", "type"]
            .into_iter()
            .filter(|other| *other != app)
            .filter(|other| text.contains(want(other)))
            .collect();
        let found = text.contains(expected);
        let seen = text
            .split_once("This is a ")
            .and_then(|(_, rest)| rest.split_once('.'))
            .map(|(head, _)| format!("This is a {head}."))
            .unwrap_or_else(|| "nothing".into());
        check(
            &mut results,
            found && others.is_empty(),
            format!(
                "{app}: \"{expected}\"{}",
                if found {
                    String::new()
                } else {
                    format!(" — got \"{seen}\"")
                }
            ),
        );
    }
    let real = root.join(SLIDES_SHELL);
    if real.is_file() {
        let text = notice(&browser, &real)?;
        let expected = want("slides");
        check(
            &mut results,
            text.contains(expected) && !text.contains("spreadsheet"),
            format!("the built slides shell says \"{expected}\""),
        );
    } else {
        println!("  skip  the built slides shell (not built)");
    }
    let _ = fs::remove_dir_all(&dir);
    let passed = results.iter().filter(|(ok, _)| *ok).count();
    println!();
    println!("{passed}/{} checks passed", results.len());
    if machine {
        println!(
            "{}",
            json!({"command":"test-shell-unsupported-notice-browser","passed":passed,"checks":results.len(),"failures":results.len()-passed})
        );
    }
    if failed || passed != results.len() {
        return Err(invalid("shell unsupported notice checks failed"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};

    #[test]
    fn native_shell_unsupported_notice_pins_the_complete_original() {
        let source = fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../scripts/test-shell-unsupported-notice-browser.mjs"
        ))
        .unwrap();
        let normalized = source.replace("\r\n", "\n");
        assert_eq!(format!("{:x}", Sha256::digest(normalized.as_bytes())), PIN);
        assert!(handles("test-shell-unsupported-notice-browser"));
        assert!(!handles("test-shell-unsupported-notice-browser-extra"));
    }
}
