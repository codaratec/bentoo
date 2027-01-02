// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native counterpart of the packaged type sealed-document browser rig.
//! The original wrapper is pinned; an identity-sealed type document leaves no
//! plaintext in IndexedDB or in a save, shows the neutral tab title, refuses
//! unknown envelopes neutrally and purges an earlier unsealed snapshot in Chrome
//! over CDP, with an unsealed control on every row.
use crate::browser::{Browser, Page};
use crate::sealed_boot::{
    self, Request, Scratch, Session,
};
use regex::Regex;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::Path,
};

const SOURCE: &str = "scripts/test-type-sealed-browser.mjs";
const PIN: &str = "406247e86a77332a7de4c4e5599439fe4b6a0d719d5e9c2d8f903b69d689709d";
const MARKER: &str = "zq-sealed-marker-7731";

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}

fn approve(root: &Path) -> io::Result<()> {
    let source = fs::read_to_string(root.join(SOURCE))?;
    let pin = format!(
        "{:x}",
        Sha256::digest(source.replace("\r\n", "\n").as_bytes())
    );
    if pin != PIN {
        return Err(invalid(
            "type sealed original source changed; review its complete body before updating the pin",
        ));
    }
    Ok(())
}

fn check(results: &mut Vec<(bool, String)>, condition: bool, message: impl Into<String>) {
    let message = message.into();
    println!(
        "  {}    {}",
        if condition { "ok" } else { "FAIL" },
        message
    );
    results.push((condition, message));
}

fn js_list(values: &[String]) -> String {
    serde_json::to_string(values).unwrap_or_else(|_| "[]".into())
}

fn js_string(value: &str) -> String {
    serde_json::to_string(value).unwrap_or_else(|_| "\"\"".into())
}

fn joined(values: &[String]) -> String {
    values.join(", ")
}

fn banner(page: &mut Page) -> io::Result<bool> {
    Ok(page.evaluate("!!document.querySelector('.t-recover')")? == true)
}

fn edit(page: &mut Page, text: &str) -> io::Result<()> {
    let point = page.evaluate(
        "(()=>{const e=document.querySelector('#paper p[data-kind=para]');if(!e)return null;const r=e.getBoundingClientRect();return {x:r.x+4,y:r.y+r.height/2}})()",
    )?;
    let (x, y) = (
        point["x"]
            .as_f64()
            .ok_or_else(|| invalid("missing first paragraph"))?,
        point["y"]
            .as_f64()
            .ok_or_else(|| invalid("missing first paragraph"))?,
    );
    sealed_boot::mouse_click(page, x, y)?;
    sealed_boot::press(page, "End")?;
    sealed_boot::type_text(page, &format!(" {text}"))?;
    sealed_boot::sleep_ms(4500);
    Ok(())
}

fn refusal_url(shell: &Path, dir: &Path) -> io::Result<String> {
    let html = fs::read_to_string(shell)?;
    let env = r#"{"format":"bento/enc","v":1,"kdf":"hkdf-kdoc","it":300000,"salt":"AAAA","iv":"AAAA","data":"AAAA"}"#;
    let title_re = Regex::new(r"<title>[^<]*</title>").map_err(|e| invalid(e.to_string()))?;
    let mut out = title_re
        .replacen(&html, 1, "<title>Secret memo — bento/type</title>")
        .into_owned();
    let open_re = Regex::new(r#"<script[^>]*id="bento-doc"[^>]*>"#).map_err(|e| invalid(e.to_string()))?;
    let open = open_re
        .find(&out)
        .ok_or_else(|| invalid("could not build the refusal fixture"))?;
    let close_at = out[open.end()..]
        .find("</script>")
        .map(|offset| offset + open.end())
        .ok_or_else(|| invalid("could not build the refusal fixture"))?;
    out = format!(
        "{}\n{}\n{}",
        &out[..open.end()],
        env,
        &out[close_at..]
    );
    if !out.contains("<title>Secret memo") || !out.contains("bento/enc") {
        return Err(invalid("could not build the refusal fixture"));
    }
    fs::create_dir_all(dir)?;
    let path = dir.join("refused.html");
    fs::write(&path, out)?;
    sealed_boot::file_url(&path)
}

fn fixed_doc(doc_id: &str, title: &str) -> String {
    json!({
        "format":"bento/type",
        "docId":doc_id,
        "title":title,
        "body":[{"id":"p1","kind":"para","text":format!("{title} opening paragraph.")}]
    })
    .to_string()
}

fn open_errors(session: &mut Session) -> String {
    session.collect_errors();
    js_list(&session.errors)
}

fn title_of(page: &mut Page) -> io::Result<String> {
    Ok(page
        .evaluate("document.title")?
        .as_str()
        .unwrap_or("")
        .to_string())
}

pub fn handles(command: &str) -> bool {
    command == "test-type-sealed-browser"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(invalid(format!("unexpected argument: {other}"))),
        }
    }
    approve(root)?;
    let scratch = Scratch::new("type-sealed")?;
    let shell = sealed_boot::build_sealed_shell(root, "type", &scratch.join("shell"))?;
    let dir = scratch.join("docs");
    let mut results: Vec<(bool, String)> = vec![];

    for sealed_mode in [false, true] {
        let label = if sealed_mode {
            "sealed"
        } else {
            "UNSEALED control"
        };
        println!("\n{label}\n");
        let browser = Browser::launch()?;
        let mut session = sealed_boot::open_sealed(
            &browser,
            "type",
            &shell,
            &dir,
            if sealed_mode { "sealed" } else { "unsealed" },
            if sealed_mode {
                Request::sealed()
            } else {
                Request::unsealed()
            },
        )?;
        let doc_title = session
            .page
            .evaluate("window.bento.doc.title")?
            .as_str()
            .unwrap_or("")
            .to_string();
        edit(&mut session.page, MARKER)?;
        let in_doc = session
            .page
            .evaluate(&format!(
                "JSON.stringify(window.bento.doc).includes({})",
                json!(MARKER)
            ))?
            == true;
        check(
            &mut results,
            in_doc,
            format!("{label}: the edit is in the document"),
        );
        let hits = sealed_boot::scan_indexed_db(&mut session.page, MARKER)?;
        if sealed_mode {
            check(
                &mut results,
                hits.is_empty(),
                format!(
                    "{label}: no IndexedDB record holds the edit (no recovery, no version){}",
                    if hits.is_empty() {
                        String::new()
                    } else {
                        format!(" — found in {}", joined(&hits))
                    }
                ),
            );
        } else {
            check(
                &mut results,
                !hits.is_empty(),
                format!(
                    "{label}: the edit IS in IndexedDB ({}), so the scan can see a leak",
                    joined(&hits)
                ),
            );
        }
        let title = title_of(&mut session.page)?;
        if sealed_mode {
            check(
                &mut results,
                title == "bentoo/type",
                format!(
                    "{label}: the tab title is the neutral \"bentoo/type\" ({})",
                    js_string(&title)
                ),
            );
        } else {
            check(
                &mut results,
                !doc_title.is_empty() && title.contains(&doc_title),
                format!(
                    "{label}: the tab title shows the document's own title ({})",
                    js_string(&title)
                ),
            );
        }
        if sealed_mode {
            let saved = sealed_boot::saved_file(&mut session.page)?;
            let has_preview = saved.file.contains("data-bento-preview");
            let has_marker = saved.file.contains(MARKER);
            check(
                &mut results,
                !has_preview && !has_marker && !saved.file.contains(&doc_title),
                format!(
                    "{label}: a save would write no preview and no plaintext (preview {has_preview}, marker {has_marker})"
                ),
            );
        }
        let errors = open_errors(&mut session);
        check(
            &mut results,
            session.errors.is_empty(),
            format!("{label}: no page error ({errors})"),
        );
        sealed_boot::close_page(&mut session.page);
        drop(browser);
    }

    // 5. copies left by an earlier UNSEALED session, on the same storage
    println!("\nleft over from an unsealed session\n");
    let a_mark = "zq-alpha-left-over-4417";
    let b_mark = "zq-bravo-other-doc-5521";
    let ctx = Browser::launch()?;
    let mut a = sealed_boot::open_sealed(
        &ctx,
        "type",
        &shell,
        &dir,
        "alpha",
        Request::unsealed().doc(&fixed_doc("doc-alpha", "Alpha")),
    )?;
    edit(&mut a.page, a_mark)?;
    let mut b = sealed_boot::open_sealed(
        &ctx,
        "type",
        &shell,
        &dir,
        "bravo",
        Request::unsealed().doc(&fixed_doc("doc-bravo", "Bravo")),
    )?;
    edit(&mut b.page, b_mark)?;
    sealed_boot::close_page(&mut b.page);
    let hits_a = sealed_boot::scan_indexed_db(&mut a.page, a_mark)?;
    let hits_b = sealed_boot::scan_indexed_db(&mut a.page, b_mark)?;
    check(
        &mut results,
        !hits_a.is_empty() && !hits_b.is_empty(),
        "both unsealed sessions left plaintext copies on this storage (the fixture is real)",
    );
    sealed_boot::close_page(&mut a.page);
    let mut ctl = sealed_boot::open_sealed(
        &ctx,
        "type",
        &shell,
        &dir,
        "ctl",
        Request::unsealed().url(&a.url),
    )?;
    sealed_boot::sleep_ms(1500);
    check(
        &mut results,
        banner(&mut ctl.page)?,
        "control: an unsealed reboot of the same document still offers the recovery banner",
    );
    sealed_boot::close_page(&mut ctl.page);
    let mut sealed_a = sealed_boot::open_sealed(
        &ctx,
        "type",
        &shell,
        &dir,
        "sealed-a",
        Request::sealed().url(&a.url),
    )?;
    sealed_boot::sleep_ms(1500);
    check(
        &mut results,
        !banner(&mut sealed_a.page)?,
        "sealed: the left-over plaintext is NOT offered (no recovery banner)",
    );
    let a_hits = sealed_boot::scan_indexed_db(&mut sealed_a.page, a_mark)?;
    check(
        &mut results,
        a_hits.is_empty(),
        format!(
            "sealed: none of that document's left-over text remains (no recovery, no version){}",
            if a_hits.is_empty() {
                String::new()
            } else {
                format!(" — found in {}", joined(&a_hits))
            }
        ),
    );
    let b_hits = sealed_boot::scan_indexed_db(&mut sealed_a.page, b_mark)?;
    check(
        &mut results,
        !b_hits.is_empty(),
        "another document's copy survives: the purge is for this docId only",
    );
    let refused = refusal_url(&shell, &dir)?;
    let mut rp = ctx.page()?;
    rp.command("Page.enable", json!({}))?;
    rp.command("Runtime.enable", json!({}))?;
    rp.set_mock_routes(vec![])?;
    rp.command("Page.navigate", json!({"url": refused.as_str()}))?;
    sealed_boot::wait_until(
        &mut rp,
        "document.readyState === 'complete' && !!document.body",
        10_000,
    )?;
    sealed_boot::sleep_ms(1500);
    check(
        &mut results,
        !banner(&mut rp)?,
        "a refused file offers no recovery banner",
    );
    sealed_boot::close_page(&mut rp);
    drop(ctx);

    // 4. the refusal
    println!("\nrefusal\n");
    let browser = Browser::launch()?;
    let mut p = browser.page()?;
    p.command("Page.enable", json!({}))?;
    p.command("Runtime.enable", json!({}))?;
    p.set_mock_routes(vec![])?;
    p.command("Page.navigate", json!({"url": refused.as_str()}))?;
    let _ = sealed_boot::wait_until(
        &mut p,
        "document.body.textContent.includes('This file could not be opened')",
        15_000,
    )?;
    let r: Value = p.evaluate(
        "({ title: document.title, refused: window.bento?.refused === true })",
    )?;
    let refused_flag = r["refused"].as_bool() == Some(true);
    let title = r["title"].as_str().unwrap_or("");
    check(
        &mut results,
        refused_flag && title == "bentoo/type",
        format!(
            "a file type refuses shows the title \"bentoo/type\", not its own <title> ({}, refused {refused_flag})",
            js_string(title)
        ),
    );
    sealed_boot::close_page(&mut p);
    drop(browser);

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    println!();
    println!("{passed}/{} checks passed", results.len());
    if machine {
        println!(
            "{}",
            json!({"command":"test-type-sealed-browser","passed":passed,"checks":results.len(),"failures":results.len()-passed})
        );
    }
    if passed != results.len() {
        return Err(invalid("type sealed checks failed"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_type_sealed_pins_the_complete_original() {
        let source = fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../scripts/test-type-sealed-browser.mjs"
        ))
        .unwrap();
        let normalized = source.replace("\r\n", "\n");
        assert_eq!(format!("{:x}", Sha256::digest(normalized.as_bytes())), PIN);
        assert!(handles("test-type-sealed-browser"));
        assert!(!handles("test-type-sealed-browser-extra"));
    }
}
