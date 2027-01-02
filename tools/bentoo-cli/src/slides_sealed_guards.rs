// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native counterpart of the packaged slides sealed-guards browser rig.
//! The original wrapper is pinned; a deck sealed by the identity seal keeps its
//! content out of IndexedDB and its saves, keeps its password menu items keyed
//! to the password, and never offers or keeps an earlier unsealed snapshot —
//! measured in Chrome over CDP, with unsealed controls.
use crate::browser::{Browser, Page};
use crate::sealed_boot::{self, Request, Scratch, Session};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

const SOURCE: &str = "scripts/test-slides-sealed-guards-browser.mjs";
const PIN: &str = "c1d3c8176e25a186dd4e15f0b7f2874dd4ff83628635e38faf8c93b479a49894";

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
            "slides sealed-guards original source changed; review its complete body before updating the pin",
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

fn visible_expression(selector: &str) -> String {
    format!(
        "(()=>{{const e=document.querySelector({});if(!e)return false;const r=e.getBoundingClientRect();return r.width>0&&r.height>0&&getComputedStyle(e).display!=='none'&&getComputedStyle(e).visibility!=='hidden'}})()",
        json!(selector)
    )
}

fn edit(page: &mut Page, mark: &str) -> io::Result<()> {
    page.evaluate(&format!(
        "(()=>{{const m={mark};const d=structuredClone(window.bento.doc);d.title=m;const el=d.slides?.[0]?.elements?.find((e)=>e.type==='text');if(el)el.html=`<p>${{m}}</p>`;window.bento.loadDoc(JSON.stringify(d));return true}})()",
        mark = json!(mark)
    ))?;
    sealed_boot::sleep_ms(4000);
    Ok(())
}

fn edit_to(page: &mut Page, mark: &str) -> io::Result<()> {
    page.evaluate(&format!(
        "(()=>{{const m={mark};const d=structuredClone(window.bento.doc);d.slides[0].elements[0].html=`<p>${{m}}</p>`;window.bento.loadDoc(JSON.stringify(d));return true}})()",
        mark = json!(mark)
    ))?;
    sealed_boot::sleep_ms(4000);
    Ok(())
}

fn save_menu(page: &mut Page) -> io::Result<String> {
    sealed_boot::click_sel(page, ".ed-split-caret")?;
    sealed_boot::sleep_ms(80);
    let items = page
        .evaluate(
            "(()=>{const e=document.querySelector('.ed-save-menu');return e?e.innerText:''})()",
        )?
        .as_str()
        .unwrap_or("")
        .to_string();
    sealed_boot::press(page, "Escape")?;
    sealed_boot::mouse_click(page, 5.0, 880.0)?;
    Ok(items)
}

fn banner(page: &mut Page) -> io::Result<bool> {
    sealed_boot::wait_until(page, &visible_expression(".ed-recover"), 2500)
}

fn version_rows(page: &mut Page) -> io::Result<usize> {
    sealed_boot::click_sel(page, ".ed-logo")?;
    sealed_boot::sleep_ms(120);
    sealed_boot::click_sel(page, ".ed-file-menu [data-cmd=\"version-history\"]")?;
    if !sealed_boot::wait_until(page, &visible_expression(".ed-version-box"), 3000)? {
        return Err(invalid("selector .ed-version-box did not become visible"));
    }
    let n = sealed_boot::count_at(page, ".ed-version-box .ed-version-row")?;
    page.evaluate("(()=>{document.querySelector('.ed-about-overlay')?.remove();return true})()")?;
    Ok(n)
}

fn wait_download(dir: &Path, millis: u64) -> bool {
    let until = std::time::Instant::now() + std::time::Duration::from_millis(millis);
    let mut last_size = 0u64;
    loop {
        let mut files: Vec<_> = fs::read_dir(dir)
            .map(|entries| {
                entries
                    .flatten()
                    .map(|entry| {
                        let name = entry.file_name().to_string_lossy().to_string();
                        let size = entry.metadata().ok().map(|m| m.len()).unwrap_or(0);
                        (name, size)
                    })
                    .collect()
            })
            .unwrap_or_default();
        files.sort();
        let crdownload = files.iter().any(|(name, _)| name.ends_with(".crdownload"));
        if !crdownload {
            if let Some((_, size)) = files.iter().find(|(name, _)| !name.ends_with(".crdownload")) {
                if *size > 0 && *size == last_size {
                    return true;
                }
                last_size = *size;
            }
        }
        if std::time::Instant::now() >= until {
            return false;
        }
        sealed_boot::sleep_ms(50);
    }
}

fn closes(results: &mut Vec<(bool, String)>, sealed: Session, what: &str) {
    match sealed.close() {
        Ok(()) => check(
            results,
            true,
            format!(
                "{what}: the kernel store refused nothing (slides' own guards stopped every plaintext read and write)"
            ),
        ),
        Err(error) => check(
            results,
            false,
            format!(
                "{what}: {}",
                error.lines().next().unwrap_or(error.as_str())
            ),
        ),
    }
}

fn deck(doc_id: &str, text: &str) -> String {
    json!({
        "format":"bento/slides","version":1,"docId":doc_id,"title":format!("deck {doc_id}"),
        "size":{"width":1280,"height":720},
        "theme":{"background":"#ffffff","color":"#1E2A3A","accent":"#f7a600","fontFamily":"system-ui"},
        "slides":[{"id":"s1","background":"#ffffff","transition":"none","notes":"","elements":[{"id":"t1","type":"text","x":100,"y":100,"w":600,"h":80,"html":format!("<p>{text}</p>")}]}]
    })
    .to_string()
}

pub fn handles(command: &str) -> bool {
    command == "test-slides-sealed-guards-browser"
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
    let mark = format!(
        "ZZSEALEDGUARD{}",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(invalid)?
            .as_millis()
    );
    let scratch = Scratch::new("slides-sealed-guards")?;
    let shell = sealed_boot::build_sealed_shell(root, "slides", &scratch.join("shell"))?;
    let dir = scratch.join("docs");
    let mut results: Vec<(bool, String)> = vec![];

    println!("sealed by identity (no password)\n");
    {
        let browser = Browser::launch()?;
        let mut sealed = sealed_boot::open_sealed(
            &browser,
            "slides",
            &shell,
            &dir,
            "sealed",
            Request::sealed(),
        )?;
        sealed.page.evaluate(
            "(()=>{try{localStorage.setItem('bento-slideshow-started','1')}catch{}return true})()",
        )?;
        edit(&mut sealed.page, &mark)?;
        let live_title = sealed
            .page
            .evaluate("window.bento.doc.title")?
            .as_str()
            .unwrap_or("")
            .to_string();
        check(
            &mut results,
            live_title == mark,
            "the edit landed in the live deck (the scans below are real)",
        );
        let after_autosave = sealed_boot::scan_indexed_db(&mut sealed.page, &mark)?;
        check(
            &mut results,
            after_autosave.is_empty(),
            format!(
                "after the autosave: no IndexedDB record carries the content ({})",
                if after_autosave.is_empty() {
                    "none".to_string()
                } else {
                    joined(&after_autosave)
                }
            ),
        );
        sealed
            .page
            .evaluate("(()=>{try{delete window.showSaveFilePicker}catch{}return true})()")?;
        let downloads = scratch.join("downloads");
        fs::create_dir_all(&downloads)?;
        sealed.page.command(
            "Browser.setDownloadBehavior",
            json!({"behavior":"allow","downloadPath":downloads.to_string_lossy()}),
        )?;
        sealed_boot::press(&mut sealed.page, "Control+s")?;
        let downloaded = wait_download(&downloads, 15_000);
        check(
            &mut results,
            downloaded,
            "⌘S saved (a download), so the save checkpoint ran",
        );
        sealed_boot::sleep_ms(800);
        let after_save = sealed_boot::scan_indexed_db(&mut sealed.page, &mark)?;
        check(
            &mut results,
            after_save.is_empty(),
            format!(
                "after ⌘S: still none ({})",
                if after_save.is_empty() {
                    "none".to_string()
                } else {
                    joined(&after_save)
                }
            ),
        );
        let saved = sealed_boot::saved_file(&mut sealed.page)?;
        let env: serde_json::Value =
            serde_json::from_str(&saved.body).unwrap_or(serde_json::Value::Null);
        let neutral = regex::Regex::new(r"<title>[^<]*ZZSEALED")
            .map_err(|e| invalid(e.to_string()))?;
        check(
            &mut results,
            env["format"].as_str() == Some("bento/enc")
                && !saved.file.contains(&mark)
                && !saved.file.contains("data-bento-preview")
                && !neutral.is_match(&saved.file),
            "the saved file: a sealed envelope, neutral <title>, no preview, no content",
        );
        let menu = save_menu(&mut sealed.page)?;
        check(
            &mut results,
            menu.contains("Save with password")
                && !menu.contains("Change password")
                && !menu.contains("Save without password"),
            "the password items follow the password, not the seal: \"Save with password…\" is offered, \"Change password…\"/\"Save without password\" are not",
        );
        sealed.collect_errors();
        check(
            &mut results,
            sealed.errors.is_empty(),
            format!(
                "no page error{}",
                if sealed.errors.is_empty() {
                    String::new()
                } else {
                    format!(" — {}", sealed.errors[0])
                }
            ),
        );
        closes(&mut results, sealed, "the sealed edit, autosave and ⌘S");
        drop(browser);
    }

    println!("\nunsealed control (same shell, no key handed over)\n");
    {
        let browser = Browser::launch()?;
        let mut opened = sealed_boot::open_sealed(
            &browser,
            "slides",
            &shell,
            &dir,
            "unsealed",
            Request::unsealed(),
        )?;
        edit(&mut opened.page, &mark)?;
        let hits = sealed_boot::scan_indexed_db(&mut opened.page, &mark)?;
        check(
            &mut results,
            !hits.is_empty(),
            format!(
                "the unsealed edit DOES reach IndexedDB ({}), so the scan can see a leak",
                if hits.is_empty() {
                    "none".to_string()
                } else {
                    joined(&hits)
                }
            ),
        );
        sealed_boot::close_page(&mut opened.page);
        drop(browser);
    }

    // --- 4. a sealed document never offers or keeps an unsealed snapshot
    println!("\nan unsealed snapshot left from an earlier session\n");
    let ma = format!("{mark}A");
    let mb = format!("{mark}B");

    // control: unsealed, then unsealed again on the same storage
    {
        let ctx = Browser::launch()?;
        let doc = deck("rig-sealed-ctl", "original");
        let mut first = sealed_boot::open_sealed(
            &ctx,
            "slides",
            &shell,
            &dir,
            "ctl-first",
            Request::unsealed().doc(&doc),
        )?;
        edit_to(&mut first.page, &ma)?;
        let hits = sealed_boot::scan_indexed_db(&mut first.page, &ma)?;
        check(
            &mut results,
            !hits.is_empty(),
            "control: the unsealed edit left a snapshot",
        );
        sealed_boot::close_page(&mut first.page);
        let mut again = sealed_boot::open_sealed(
            &ctx,
            "slides",
            &shell,
            &dir,
            "ctl-again",
            Request::unsealed().url(&first.url),
        )?;
        check(
            &mut results,
            banner(&mut again.page)?,
            "control: an unsealed reboot DOES offer it back (the checks below can see an offer)",
        );
        check(
            &mut results,
            version_rows(&mut again.page)? > 0,
            "control: and its version history lists it",
        );
        sealed_boot::close_page(&mut again.page);
        drop(ctx);
    }

    // sealed boot over a leftover snapshot, beside another document's snapshot
    {
        let ctx = Browser::launch()?;
        let doc_a = deck("rig-sealed-a", "original");
        let doc_b = deck("rig-sealed-b", "original");
        let mut a = sealed_boot::open_sealed(
            &ctx,
            "slides",
            &shell,
            &dir,
            "a",
            Request::unsealed().doc(&doc_a),
        )?;
        edit_to(&mut a.page, &ma)?;
        let mut b = sealed_boot::open_sealed(
            &ctx,
            "slides",
            &shell,
            &dir,
            "b",
            Request::unsealed().doc(&doc_b),
        )?;
        edit_to(&mut b.page, &mb)?;
        let hits_a = sealed_boot::scan_indexed_db(&mut b.page, &ma)?;
        let hits_b = sealed_boot::scan_indexed_db(&mut b.page, &mb)?;
        check(
            &mut results,
            !hits_a.is_empty() && !hits_b.is_empty(),
            "two unsealed sessions left a snapshot each (A and B)",
        );
        sealed_boot::close_page(&mut a.page);
        sealed_boot::close_page(&mut b.page);
        let mut s = sealed_boot::open_sealed(
            &ctx,
            "slides",
            &shell,
            &dir,
            "a-sealed",
            Request::sealed().url(&a.url),
        )?;
        check(
            &mut results,
            !banner(&mut s.page)?,
            "sealed boot of A: no Restore banner",
        );
        check(
            &mut results,
            version_rows(&mut s.page)? == 0,
            "sealed boot of A: nothing in version history",
        );
        let left_a = sealed_boot::scan_indexed_db(&mut s.page, &ma)?;
        check(
            &mut results,
            left_a.is_empty(),
            format!(
                "sealed boot of A: A's unsealed snapshot is deleted ({})",
                if left_a.is_empty() {
                    "none left".to_string()
                } else {
                    joined(&left_a)
                }
            ),
        );
        let left_b = sealed_boot::scan_indexed_db(&mut s.page, &mb)?;
        check(
            &mut results,
            !left_b.is_empty(),
            format!(
                "another document's snapshot survives ({})",
                if left_b.is_empty() {
                    "GONE".to_string()
                } else {
                    joined(&left_b)
                }
            ),
        );
        s.collect_errors();
        check(
            &mut results,
            s.errors.is_empty(),
            format!(
                "no page error{}",
                if s.errors.is_empty() {
                    String::new()
                } else {
                    format!(" — {}", s.errors[0])
                }
            ),
        );
        closes(
            &mut results,
            s,
            "the sealed boot of A, its purge and its version history",
        );
        drop(ctx);
    }

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    println!();
    println!("{passed}/{} checks passed", results.len());
    if machine {
        println!(
            "{}",
            json!({"command":"test-slides-sealed-guards-browser","passed":passed,"checks":results.len(),"failures":results.len()-passed})
        );
    }
    if passed != results.len() {
        return Err(invalid("slides sealed-guards checks failed"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_slides_sealed_guards_pins_the_complete_original() {
        let source = fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../scripts/test-slides-sealed-guards-browser.mjs"
        ))
        .unwrap();
        let normalized = source.replace("\r\n", "\n");
        assert_eq!(format!("{:x}", Sha256::digest(normalized.as_bytes())), PIN);
        assert!(handles("test-slides-sealed-guards-browser"));
        assert!(!handles("test-slides-sealed-guards-browser-extra"));
    }
}
