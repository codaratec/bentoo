// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides preview-tiers browser rig.
//! The original wrapper is pinned; every saved preview comes from Rust/CDP,
//! without Playwright or a JavaScript host process.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::Path,
    thread,
    time::{Duration, Instant},
};

const SOURCE: &str = "scripts/test-slides-preview-tiers-browser.mjs";
const PIN: &str = "2a35a2b65d73211ca16abbc53579b0f28138012a38d068107d6e0e16e3252e23";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
const OPEN: &str = "<script type=\"application/bento+json\" id=\"bento-doc\">";
const CLOSE: &str = concat!("</scr", "ipt>");
const BOOT: &str = "!!window.bento?.doc && !!document.querySelector('.ed-topbar')";
const PREVIEW: &str = r#"(()=>{const html=window.bento.serialize();const d=new DOMParser().parseFromString(html,'text/html');const pv=d.querySelector('[data-bento-preview]:not(script)');if(!pv)return {tier:0,copies:0,bytes:0};const out=pv.outerHTML;const copies=(out.match(/data:image\/png/g)||[]).length;const tinted=/linear-gradient\(135deg/.test(out);return {tier:copies?1:tinted?2:3,copies,bytes:new TextEncoder().encode(out).length}})()"#;
const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}

fn normalized_hash(path: &Path) -> io::Result<String> {
    let source = fs::read_to_string(path)?;
    Ok(format!(
        "{:x}",
        Sha256::digest(source.replace("\r\n", "\n").as_bytes())
    ))
}

fn approve(root: &Path) -> io::Result<(String, String)> {
    let source_hash = normalized_hash(&root.join(SOURCE))?;
    if source_hash != PIN {
        return Err(invalid(
            "slides preview-tiers original source changed; review its complete body before updating the pin",
        ));
    }
    let shell = root.join(SHELL).canonicalize().map_err(|_| {
        invalid(
            "slides packaged shell is missing; build it with bentoo build --app slides before running this rig",
        )
    })?;
    let shell_hash = format!("{:x}", Sha256::digest(fs::read(&shell)?));
    Ok((shell.to_string_lossy().into_owned(), shell_hash))
}

fn b64(bytes: usize, seed: u32) -> String {
    let mut out = String::with_capacity(bytes);
    let mut x = seed;
    for _ in 0..bytes {
        x = x.wrapping_mul(1103515245).wrapping_add(12345) & 0x7fff_ffff;
        out.push(ALPHABET[(x % 64) as usize] as char);
    }
    out
}

fn img(kb: usize, seed: u32) -> String {
    format!("data:image/png;base64,{}", b64(kb * 1024, seed))
}

fn images(srcs: &[String]) -> Vec<Value> {
    srcs.iter()
        .enumerate()
        .map(|(i, src)| {
            json!({
                "id": format!("i{i}"), "type": "image",
                "x": 80 + i as i64 * 380, "y": 120, "w": 340, "h": 220,
                "rotation": 0, "opacity": 1, "src": src
            })
        })
        .collect()
}

fn deck(elements: Vec<Value>) -> Value {
    json!({
        "format": "bento/slides", "version": 1, "docId": "preview-tiers", "title": "tiers",
        "size": {"width": 1280, "height": 720},
        "theme": {"background": "#ffffff", "color": "#1E2A3A", "accent": "#f7a600", "fontFamily": "system-ui"},
        "slides": [{"id": "s1", "background": "#ffffff", "transition": "none", "notes": "", "elements": elements}]
    })
}

fn same(kb: usize, count: usize) -> Vec<String> {
    let src = img(kb, 7);
    vec![src; count]
}

fn cases() -> Vec<(String, Vec<Value>, i64, i64)> {
    let mut cases = Vec::new();
    let mut add = |name: &str, elements: Vec<Value>, tier: i64, copies: i64| {
        cases.push((name.to_string(), elements, tier, copies));
    };
    add("one 33 KB image, used twice", images(&same(33, 2)), 1, 1);
    add(
        "one 20 KB image, used three times",
        images(&same(20, 3)),
        1,
        1,
    );
    add(
        "two different 20 KB images",
        images(&[img(20, 1), img(20, 2)]),
        1,
        2,
    );
    add("one 62 KB image, alone (fits)", images(&[img(62, 7)]), 1, 1);
    add(
        "one 70 KB image, alone (does not fit)",
        images(&[img(70, 7)]),
        2,
        0,
    );
    add(
        "three 3 MB images (the fast path)",
        images(&[img(3072, 1), img(3072, 2), img(3072, 3)]),
        2,
        0,
    );
    cases
}

fn wait_boot(page: &mut Page) -> io::Result<()> {
    let until = Instant::now() + Duration::from_secs(30);
    loop {
        if page.evaluate(BOOT)? == true {
            return Ok(());
        }
        if Instant::now() >= until {
            return Err(invalid(format!("browser condition timed out: {BOOT}")));
        }
        thread::sleep(Duration::from_millis(50));
    }
}

fn check(results: &mut Vec<(bool, String)>, condition: bool, message: impl Into<String>) {
    let message = message.into();
    println!("  {}    {}", if condition { "ok" } else { "FAIL" }, message);
    results.push((condition, message));
}

pub fn handles(command: &str) -> bool {
    command == "test-slides-preview-tiers-browser"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(invalid(format!("unexpected argument: {other}"))),
        }
    }
    let (shell, shell_hash) = approve(root)?;
    let shell_source = fs::read_to_string(&shell)?;
    let at = shell_source
        .find(OPEN)
        .ok_or_else(|| invalid("packaged shell has no #bento-doc open tag"))?
        + OPEN.len();
    let close_at = shell_source
        .find(CLOSE)
        .filter(|position| *position >= at)
        .ok_or_else(|| invalid("packaged shell has no #bento-doc close tag"))?;
    let dir = std::env::temp_dir().join(format!("bento-preview-tiers-{}", std::process::id()));
    fs::create_dir_all(&dir)?;

    let browser = Browser::launch()?;
    let mut results = Vec::new();
    let run_result = (|| -> io::Result<()> {
        for (name, elements, tier, copies) in cases() {
            let mut page = browser.page()?;
            page.command("Page.enable", json!({}))?;
            page.command("Page.bringToFront", json!({}))?;
            page.command("Runtime.enable", json!({}))?;
            page.command(
                "Emulation.setDeviceMetricsOverride",
                json!({"width":1280,"height":800,"deviceScaleFactor":1,"mobile":false}),
            )?;
            page.command(
                "Fetch.enable",
                json!({"patterns":[
                    {"urlPattern":"http://*","requestStage":"Request"},
                    {"urlPattern":"https://*","requestStage":"Request"}
                ]}),
            )?;
            let slug: String = name
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
                .collect();
            let file = dir.join(format!("{slug}.bento.html"));
            let payload = serde_json::to_string(&deck(elements))
                .map_err(invalid)?
                .replace('<', "\\u003c");
            fs::write(
                &file,
                format!(
                    "{}{}{}",
                    &shell_source[..at],
                    payload,
                    &shell_source[close_at..]
                ),
            )?;
            let url = reqwest::Url::from_file_path(&file)
                .map_err(|_| invalid("invalid temporary deck path"))?;
            page.command("Page.navigate", json!({"url":url.as_str()}))?;
            wait_boot(&mut page)?;
            let observed = page.evaluate(PREVIEW)?;
            let label = |tier: i64| -> &'static str {
                match tier {
                    0 => "no preview",
                    1 => "tier 1 (images)",
                    2 => "tier 2 (tinted boxes)",
                    _ => "tier 3 (title card)",
                }
            };
            let passed = observed["tier"] == tier && (tier != 1 || observed["copies"] == copies);
            check(
                &mut results,
                passed,
                format!(
                    "{name}: {}{} — got {}{} ({} bytes)",
                    label(tier),
                    if tier == 1 {
                        format!(", image data held {copies}×")
                    } else {
                        String::new()
                    },
                    label(observed["tier"].as_i64().unwrap_or(0)),
                    if observed["tier"] == 1 {
                        format!(", {}×", observed["copies"])
                    } else {
                        String::new()
                    },
                    observed["bytes"]
                ),
            );
            page.command("Page.close", json!({}))?;
        }
        Ok(())
    })();
    let _ = fs::remove_dir_all(&dir);
    run_result?;

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let failed = results.len() - passed;
    if machine {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "command":"test-slides-preview-tiers-browser",
                "shell":shell,
                "shell_sha256":shell_hash,
                "original_source_sha256":PIN,
                "checks":results.len(),
                "passed":passed,
                "failed":failed
            }))
            .map_err(invalid)?
        );
    }
    println!("\n{passed}/{} checks passed", results.len());
    if failed > 0 {
        return Err(invalid(format!(
            "{failed} slides preview-tiers browser checks failed"
        )));
    }
    println!("slides preview: image hoisting and the fast path keep the right tier");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_preview_tiers_pins_the_complete_original() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(handles("test-slides-preview-tiers-browser"));
        assert!(!handles("test-slides-sidebar-click-browser"));
        assert_eq!(normalized_hash(&root.join(SOURCE)).unwrap(), PIN);
        assert_eq!(b64(4, 7).len(), 4);
        assert_eq!(cases().len(), 6);
    }
}
