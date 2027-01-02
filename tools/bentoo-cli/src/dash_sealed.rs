// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native counterpart of the packaged dash sealed-workbook browser rig.
//! The original wrapper is pinned; an identity-sealed workbook leaves no
//! plaintext in recovery or version history, saves and titles neutrally, refuses
//! a dropped workbook, and purges an earlier unsealed snapshot in Chrome over
//! CDP, with an unsealed control on every row.
use crate::browser::{Browser, Page};
use crate::sealed_boot::{self, Request, Scratch, Session};
use regex::Regex;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::Path,
};

const SOURCE: &str = "scripts/test-dash-sealed-browser.mjs";
const PIN: &str = "a20925b1effffca8b11e60e0eaea9b4eccdd3ec055041cff67cddb4d0fc56deb";
const MARKER: &str = "SEALRIG-7f3a91";
const APP: &str = "bentoo/dash";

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
            "dash sealed original source changed; review its complete body before updating the pin",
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

fn joined(values: &[String]) -> String {
    values.join(", ")
}

fn retitle(page: &mut Page, text: &str) -> io::Result<()> {
    sealed_boot::fill_sel(page, ".dx-title", text)?;
    page.evaluate(
        "(()=>{const el=document.querySelector('.dx-title');if(!el)throw new Error('missing .dx-title');el.dispatchEvent(new Event('input',{bubbles:true}));return true})()",
    )?;
    Ok(())
}

fn collect_errors(session: &mut Session) -> String {
    session.collect_errors();
    serde_json::to_string(&session.errors).unwrap_or_else(|_| "[]".into())
}

fn hits_in_stores(hits: &[String], stores: &[&str]) -> Vec<String> {
    stores
        .iter()
        .filter(|store| {
            hits.iter()
                .any(|hit| hit.ends_with(&format!("/{store}")))
        })
        .map(|store| store.to_string())
        .collect()
}

fn close_sealed(results: &mut Vec<(bool, String)>, session: Session, what: &str) {
    match session.close() {
        Ok(()) => check(
            results,
            true,
            format!("SEALED {what}: the kernel store refused no plaintext read or write"),
        ),
        Err(error) => check(
            results,
            false,
            format!(
                "SEALED {what}: the kernel store refused no plaintext read or write — {error}"
            ),
        ),
    }
}

fn dropped_workbook(shell: &Path) -> io::Result<String> {
    let html = fs::read_to_string(shell)?;
    let doc = json!({
        "format":"bento/dash","version":1,"policy":"bento-dash-1","docId":"dropped-1","title":"Dropped workbook",
        "sheets":[{"id":"s","kind":"table","name":"D","rids":[[1,1]],"nextRid":2,
            "columns":[{"id":"v","name":"V","type":"number"}],
            "data":{"v":{"enc":"raw","v":[1]}},"steps":[]}]
    });
    let json_text = doc.to_string().replace('<', "\\u003c");
    let re = Regex::new(r#"(<script type="application/bento\+json" id="bento-doc">)[\s\S]*?(</script>)"#)
        .map_err(|e| invalid(e.to_string()))?;
    let replacement = format!(
        "<script type=\"application/bento+json\" id=\"bento-doc\">{json_text}</script>"
    );
    Ok(re.replacen(&html, 1, replacement).into_owned())
}

fn fixed_doc(doc_id: &str, title: &str) -> String {
    json!({
        "format":"bento/dash","version":1,"policy":"bento-dash-1","docId":doc_id,"title":title,
        "sheets":[{"id":"s","kind":"table","name":"D","rids":[[1,1]],"nextRid":2,
            "columns":[{"id":"v","name":"V","type":"number"}],
            "data":{"v":{"enc":"raw","v":[1]}},"steps":[]}]
    })
    .to_string()
}

pub fn handles(command: &str) -> bool {
    command == "test-dash-sealed-browser"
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
    let scratch = Scratch::new("dash-sealed")?;
    let shell = sealed_boot::build_sealed_shell(root, "dash", &scratch.join("shell"))?;
    let dir = scratch.join("docs");
    let mut results: Vec<(bool, String)> = vec![];

    // ---- rows 1–3 on the shared test document, sealed and unsealed
    let neutral = Regex::new(r"<title>bentoo/dash</title>").map_err(|e| invalid(e.to_string()))?;
    let preview_re =
        Regex::new(r"<[^>]*data-bento-preview[\s\S]*?<script data-bento-preview")
            .map_err(|e| invalid(e.to_string()))?;
    for sealed in [true, false] {
        println!("\n{}", if sealed { "SEALED" } else { "unsealed control" });
        let browser = Browser::launch()?;
        let mut session = sealed_boot::open_sealed(
            &browser,
            "dash",
            &shell,
            &dir,
            if sealed { "sealed" } else { "unsealed" },
            if sealed {
                Request::sealed()
            } else {
                Request::unsealed()
            },
        )?;
        let t0 = session
            .page
            .evaluate("[document.title, window.bento.doc.title]")?;
        let title0 = t0[0].as_str().unwrap_or("").to_string();
        let doc_title = t0[1].as_str().unwrap_or("").to_string();
        if sealed {
            check(
                &mut results,
                title0 == APP,
                format!("at boot the tab says only \"{APP}\" — got \"{title0}\""),
            );
        } else {
            check(
                &mut results,
                title0 != APP && title0.contains(&doc_title),
                format!(
                    "CONTROL: unsealed, the tab shows the workbook title at boot — \"{title0}\""
                ),
            );
        }
        retitle(&mut session.page, MARKER)?;
        sealed_boot::click_nth(&mut session.page, ".dg-cell", 12)?;
        sealed_boot::type_text(&mut session.page, &format!("{MARKER}-cell"))?;
        sealed_boot::press_enter(&mut session.page)?;
        sealed_boot::sleep_ms(3600);
        let hits = sealed_boot::scan_indexed_db(&mut session.page, MARKER)?;
        let in_recovery: Vec<String> = hits
            .iter()
            .filter(|hit| hit.ends_with("/recovery"))
            .cloned()
            .collect();
        let in_versions: Vec<String> = hits
            .iter()
            .filter(|hit| hit.ends_with("/versions"))
            .cloned()
            .collect();
        if sealed {
            let none_or = |list: &[String]| {
                if list.is_empty() {
                    "none".to_string()
                } else {
                    joined(list)
                }
            };
            check(
                &mut results,
                in_recovery.is_empty(),
                format!(
                    "no plaintext RECOVERY snapshot ({})",
                    none_or(&in_recovery)
                ),
            );
            check(
                &mut results,
                in_versions.is_empty(),
                format!(
                    "no plaintext VERSION in the timeline ({})",
                    none_or(&in_versions)
                ),
            );
            check(
                &mut results,
                hits.is_empty(),
                format!(
                    "nothing else in IndexedDB carries it either ({})",
                    none_or(&hits)
                ),
            );
        } else {
            check(
                &mut results,
                !in_recovery.is_empty(),
                format!(
                    "CONTROL: unsealed, a recovery snapshot DOES carry the marker ({})",
                    joined(&in_recovery)
                ),
            );
            check(
                &mut results,
                !in_versions.is_empty(),
                format!(
                    "CONTROL: unsealed, a version DOES carry the marker ({})",
                    joined(&in_versions)
                ),
            );
        }
        let title = session
            .page
            .evaluate("document.title")?
            .as_str()
            .unwrap_or("")
            .to_string();
        if sealed {
            check(
                &mut results,
                title == APP,
                format!("after a rename the tab still says only \"{APP}\" — got \"{title}\""),
            );
        } else {
            check(
                &mut results,
                title.contains(MARKER),
                format!("CONTROL: unsealed, the tab follows the rename — \"{title}\""),
            );
        }
        if sealed {
            let saved = sealed_boot::saved_file(&mut session.page)?;
            check(
                &mut results,
                !saved.file.contains(MARKER),
                "the saved file carries the marker nowhere — not in the body, the preview or the <title>",
            );
            check(
                &mut results,
                neutral.is_match(&saved.file),
                "and its <title> is the neutral app name",
            );
            check(
                &mut results,
                !saved.file.contains("data-bento-preview"),
                "and it carries NO preview element at all",
            );
        } else {
            let html = session
                .page
                .evaluate("window.bento.serializeAuto()")?
                .as_str()
                .unwrap_or("")
                .to_string();
            check(
                &mut results,
                html.contains(MARKER),
                "CONTROL: unsealed, the saved file does carry it (preview, title, body)",
            );
            let preview = preview_re.find(&html).map(|m| m.as_str()).unwrap_or("");
            check(
                &mut results,
                preview.contains(&format!("{MARKER}-cell")),
                "CONTROL: unsealed, the PREVIEW itself draws the marked cell — so the sealed row can see a preview leak",
            );
        }
        let errors = collect_errors(&mut session);
        check(
            &mut results,
            session.errors.is_empty(),
            format!(
                "no page errors{}",
                if session.errors.is_empty() {
                    String::new()
                } else {
                    format!(" — {errors}")
                }
            ),
        );
        if sealed {
            close_sealed(&mut results, session, "rows 1–3");
        } else {
            sealed_boot::close_page(&mut session.page);
        }
        drop(browser);
    }

    // ---- row 5: drop-open
    let dropped = dropped_workbook(&shell)?;
    for sealed in [true, false] {
        let browser = Browser::launch()?;
        let mut session = sealed_boot::open_sealed(
            &browser,
            "dash",
            &shell,
            &dir,
            if sealed { "drop-sealed" } else { "drop-unsealed" },
            if sealed {
                Request::sealed()
            } else {
                Request::unsealed()
            },
        )?;
        session.page.set_accept_dialogs(true);
        session.page.evaluate(&format!(
            "(()=>{{const html={html};const dt=new DataTransfer();dt.items.add(new File([html],'dropped.bento.html',{{type:'text/html'}}));document.dispatchEvent(new DragEvent('drop',{{dataTransfer:dt,bubbles:true,cancelable:true}}));return true}})()",
            html = json!(dropped)
        ))?;
        sealed_boot::sleep_ms(800);
        let state: Value = session
            .page
            .evaluate("({title: window.bento.doc.title, refused: document.body.innerText.includes('encrypted workbook open')})")?;
        let title = state["title"].as_str().unwrap_or("").to_string();
        let refused = state["refused"].as_bool() == Some(true);
        if sealed {
            check(
                &mut results,
                refused && title != "Dropped workbook",
                format!(
                    "SEALED: a dropped workbook is refused, not adopted under this document's seal (title \"{title}\")"
                ),
            );
        } else {
            check(
                &mut results,
                !refused && title == "Dropped workbook",
                format!("CONTROL: unsealed, the dropped workbook opens (title \"{title}\")"),
            );
        }
        if sealed {
            close_sealed(&mut results, session, "drop-open");
        } else {
            sealed_boot::close_page(&mut session.page);
        }
        drop(browser);
    }

    // ---- row 4: reading a plaintext snapshot back, and purging it
    {
        let other = "OTHERWB-2c8d40";
        let stores = ["recovery", "versions"];
        let ctx = Browser::launch()?;
        let fixed_a = fixed_doc("seal-rig-fixed", "Fixed");
        let fixed_b = fixed_doc("seal-rig-other", "Other");
        let mut a = sealed_boot::open_sealed(
            &ctx,
            "dash",
            &shell,
            &dir,
            "fixed",
            Request::unsealed().doc(&fixed_a),
        )?;
        retitle(&mut a.page, MARKER)?;
        sealed_boot::sleep_ms(3600);
        let a_hits = sealed_boot::scan_indexed_db(&mut a.page, MARKER)?;
        check(
            &mut results,
            hits_in_stores(&a_hits, &stores).len() == 2,
            "CONTROL: an unsealed session leaves this workbook's plaintext in /recovery AND /versions",
        );
        a.reload().map_err(invalid)?;
        sealed_boot::sleep_ms(600);
        check(
            &mut results,
            sealed_boot::count_at(&mut a.page, ".dxr-bar")? == 1,
            "CONTROL: unsealed, reopening OFFERS it — the read-back path runs",
        );
        sealed_boot::close_page(&mut a.page);
        let mut c = sealed_boot::open_sealed(
            &ctx,
            "dash",
            &shell,
            &dir,
            "other",
            Request::unsealed().doc(&fixed_b),
        )?;
        retitle(&mut c.page, other)?;
        sealed_boot::sleep_ms(3600);
        let c_hits = sealed_boot::scan_indexed_db(&mut c.page, other)?;
        check(
            &mut results,
            hits_in_stores(&c_hits, &stores).len() == 2,
            "CONTROL: a second workbook's plaintext is in /recovery AND /versions on the same storage",
        );
        let mut b = sealed_boot::open_sealed(
            &ctx,
            "dash",
            &shell,
            &dir,
            "fixed-sealed",
            Request::sealed().url(&a.url),
        )?;
        sealed_boot::sleep_ms(600);
        check(
            &mut results,
            sealed_boot::count_at(&mut b.page, ".dxr-bar")? == 0,
            "SEALED: the same workbook on the same storage does NOT offer the plaintext snapshot",
        );
        close_sealed(&mut results, b, "read-back");
        let left = hits_in_stores(
            &sealed_boot::scan_indexed_db(&mut c.page, MARKER)?,
            &stores,
        );
        check(
            &mut results,
            left.is_empty(),
            format!(
                "SEALED: after the sealed boot, none of this workbook's plaintext is kept (found in: {})",
                if left.is_empty() {
                    "nothing".to_string()
                } else {
                    joined(&left)
                }
            ),
        );
        let other_hits = sealed_boot::scan_indexed_db(&mut c.page, other)?;
        check(
            &mut results,
            hits_in_stores(&other_hits, &stores).len() == 2,
            "the second workbook's snapshot and versions survive the purge",
        );
        drop(ctx);
    }

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    println!();
    println!("{passed}/{} checks passed", results.len());
    if machine {
        println!(
            "{}",
            json!({"command":"test-dash-sealed-browser","passed":passed,"checks":results.len(),"failures":results.len()-passed})
        );
    }
    if passed != results.len() {
        return Err(invalid("dash sealed checks failed"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;


    #[test]
    fn native_dash_sealed_pins_the_complete_original() {
        let source = fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../scripts/test-dash-sealed-browser.mjs"
        ))
        .unwrap();
        let normalized = source.replace("\r\n", "\n");
        assert_eq!(format!("{:x}", Sha256::digest(normalized.as_bytes())), PIN);
        assert!(handles("test-dash-sealed-browser"));
        assert!(!handles("test-dash-sealed-browser-extra"));
    }
}
