// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides PowerPoint import/export link rig.
//! The original wrapper is pinned; every menu click, window.open request and
//! translation check comes from Rust/CDP, without Playwright or a JS host.
use crate::browser::{Browser, Page};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path, thread, time::Duration};

const SOURCE: &str = "scripts/test-slides-import-link-browser.mjs";
const PIN: &str = "a93a5b80e8b86c961fdd77b1d04d14ace34e54970bbe132e713dfd13711c1f0d";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
const RECORDER: &str = "(()=>{window.__bentoOpened=[];window.open=(...a)=>{window.__bentoOpened.push(a.map(String));return null};return true})()";
const BOOT: &str = "!!window.bento?.doc && !!document.querySelector('.ed-logo')";
const ROWS: &str = r#"[...document.querySelectorAll('.ed-file-menu > .ed-btn')].map((b)=>({name:b.getAttribute('aria-label')??b.querySelector('span')?.firstChild?.textContent?.trim()??b.textContent.trim(),title:b.title,h:Math.round(b.getBoundingClientRect().height)}))"#;
const SET_LANG: &str = r#"(l)=>{document.querySelector('.ed-topbar [data-cmd="preferences"]').click();const sel=document.querySelector('.ed-prefs select');sel.value=[...sel.options].find((o)=>o.textContent.trim()===l).value;sel.dispatchEvent(new Event('change'));document.querySelectorAll('.ed-about-overlay').forEach((o)=>o.remove());return true}"#;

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
            "slides import-link original source changed; review its complete body before updating the pin",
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

fn arrive(browser: &Browser, shell: &str) -> io::Result<Page> {
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Page.bringToFront", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command(
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source":RECORDER}),
    )?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1440,"height":900,"deviceScaleFactor":1,"mobile":false}),
    )?;
    page.command(
        "Fetch.enable",
        json!({"patterns":[
            {"urlPattern":"http://*","requestStage":"Request"},
            {"urlPattern":"https://*","requestStage":"Request"}
        ]}),
    )?;
    let url =
        reqwest::Url::from_file_path(shell).map_err(|_| invalid("invalid packaged shell path"))?;
    page.command("Page.navigate", json!({"url":url.as_str()}))?;
    page.wait(BOOT)?;
    Ok(page)
}

fn click_xy(page: &mut Page, x: f64, y: f64) -> io::Result<()> {
    for (kind, buttons) in [("mouseMoved", 0), ("mousePressed", 1), ("mouseReleased", 0)] {
        page.command(
            "Input.dispatchMouseEvent",
            json!({
                "type":kind,"x":x,"y":y,
                "button":if kind == "mouseMoved" { "none" } else { "left" },
                "buttons":buttons,"clickCount":1,"pointerType":"mouse"
            }),
        )?;
    }
    Ok(())
}

fn click_selector(page: &mut Page, selector: &str) -> io::Result<bool> {
    let point = page.evaluate(&format!(
        "(()=>{{const e=document.querySelector({});if(!e)return null;const r=e.getBoundingClientRect();return {{x:r.x+r.width/2,y:r.y+r.height/2}}}})()",
        json!(selector)
    ))?;
    let Some(x) = point["x"].as_f64() else {
        return Ok(false);
    };
    click_xy(page, x, point["y"].as_f64().unwrap_or(0.0))?;
    thread::sleep(Duration::from_millis(120));
    Ok(true)
}

fn click_named(page: &mut Page, name: &str) -> io::Result<bool> {
    let point = page.evaluate(&format!(
        "(()=>{{const b=[...document.querySelectorAll('.ed-file-menu > .ed-btn')].find((b)=>b.getAttribute('aria-label')==={0}||b.textContent.trim().startsWith({0}));if(!b)return null;const r=b.getBoundingClientRect();return {{x:r.x+r.width/2,y:r.y+r.height/2}}}})()",
        json!(name)
    ))?;
    let Some(x) = point["x"].as_f64() else {
        return Ok(false);
    };
    click_xy(page, x, point["y"].as_f64().unwrap_or(0.0))?;
    thread::sleep(Duration::from_millis(200));
    Ok(true)
}

fn check(results: &mut Vec<(bool, String)>, condition: bool, message: impl Into<String>) {
    let message = message.into();
    println!("  {}    {}", if condition { "ok" } else { "FAIL" }, message);
    results.push((condition, message));
}

fn errors(page: &mut Page) -> Vec<String> {
    page.take_events()
        .into_iter()
        .filter(|event| event["method"] == "Runtime.exceptionThrown")
        .map(|event| event["params"]["exceptionDetails"].to_string())
        .collect()
}

pub fn handles(command: &str) -> bool {
    command == "test-slides-import-link-browser"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(io::Error::other(format!("unexpected argument: {other}"))),
        }
    }
    let (shell, shell_hash) = approve(root)?;
    let browser = Browser::launch()?;
    let mut results = Vec::new();
    let mut page = arrive(&browser, &shell)?;
    let shell_url = page.evaluate("location.href")?;
    let entries = [
        (
            "Import PowerPoint…",
            "https://bento.page/convert?from=pptx",
            "PowerPoint importieren",
            false,
        ),
        (
            "Export for PowerPoint…",
            "https://bento.page/convert",
            "Für PowerPoint exportieren",
            true,
        ),
    ];

    println!("the entries\n");
    click_selector(&mut page, ".ed-logo")?;
    let rows = page.evaluate(ROWS)?;
    let names: Vec<&str> = rows
        .as_array()
        .map(|array| {
            array
                .iter()
                .filter_map(|row| row["name"].as_str())
                .collect()
        })
        .unwrap_or_default();
    let imp = names
        .iter()
        .position(|name| *name == entries[0].0)
        .unwrap_or(usize::MAX);
    let exp = names
        .iter()
        .position(|name| *name == entries[1].0)
        .unwrap_or(usize::MAX);
    let in_save = page.evaluate(
        "[...document.querySelectorAll('.ed-save-menu .ed-btn')].some((b)=>/PowerPoint/.test(b.textContent))",
    )?;
    check(
        &mut results,
        imp != usize::MAX && exp > imp && in_save != true,
        format!(
            "Import PowerPoint… then Export for PowerPoint… in the File menu, neither in Save ({})",
            names.join(" · ")
        ),
    );
    for (name, _, _, export) in entries {
        let row = rows
            .as_array()
            .and_then(|array| array.iter().find(|r| r["name"] == name));
        let height = row.and_then(|r| r["h"].as_i64()).unwrap_or(999);
        check(
            &mut results,
            row.is_some() && height <= 32,
            format!("{name}: one line ({height}px)"),
        );
        let tip = row
            .and_then(|r| r["title"].as_str())
            .unwrap_or("")
            .to_string();
        let good = tip.contains("bento.page")
            && tip.contains("new tab")
            && tip.contains("internet")
            && (!export || tip.contains("not uploaded"));
        check(
            &mut results,
            good,
            format!(
                "{name}: tooltip names bento.page, a new tab and the connection{} (\"{tip}\")",
                if export {
                    ", and that the deck is not uploaded"
                } else {
                    ""
                }
            ),
        );
    }

    println!("\nthe clicks\n");
    for (name, url, _, _) in entries {
        page.evaluate("window.__bentoOpened=[]")?;
        let _ = page.take_events();
        let open = page.evaluate(
            "document.querySelector('.ed-file-menu')?.closest('.ed-dropdown')?.classList.contains('open') === true",
        )?;
        if open != true {
            click_selector(&mut page, ".ed-logo")?;
        }
        click_named(&mut page, name)?;
        let opened = page.evaluate("window.__bentoOpened")?;
        let first = opened.as_array().and_then(|array| array.first());
        let exact = opened.as_array().is_some_and(|array| {
            array.len() == 1
                && first.is_some_and(|call| {
                    call[0] == url
                        && call[1] == "_blank"
                        && call[2]
                            .as_str()
                            .is_some_and(|features| features.contains("noopener"))
                })
        });
        check(
            &mut results,
            exact,
            format!("{name}: asks for {url} in one new tab with no opener ({opened})"),
        );
        let requests: Vec<String> = page
            .take_events()
            .into_iter()
            .filter(|event| event["method"] == "Fetch.requestPaused")
            .filter_map(|event| event["params"]["request"]["url"].as_str().map(String::from))
            .collect();
        check(
            &mut results,
            requests.is_empty(),
            format!("{name}: no network request leaves the rig ({requests:?})"),
        );
        check(
            &mut results,
            page.evaluate("location.href")? == shell_url,
            format!("{name}: this document stays where it was"),
        );
        let closed = page.evaluate(
            "document.querySelector('.ed-file-menu')?.closest('.ed-dropdown')?.classList.contains('open') !== true",
        )?;
        check(
            &mut results,
            closed == true,
            format!("{name}: the menu closes"),
        );
    }

    println!("\ntranslated\n");
    let set_lang = |page: &mut Page, label: &str| -> io::Result<()> {
        let ok = page.evaluate(&format!("({SET_LANG})({})", json!(label)))?;
        if ok != true {
            return Err(io::Error::other("language selector is missing"));
        }
        Ok(())
    };
    set_lang(&mut page, "Deutsch")?;
    click_selector(&mut page, ".ed-logo")?;
    let de = page.evaluate(ROWS)?;
    let de_names: Vec<&str> = de
        .as_array()
        .map(|array| {
            array
                .iter()
                .filter_map(|row| row["name"].as_str())
                .collect()
        })
        .unwrap_or_default();
    for (_, _, german, _) in entries {
        check(
            &mut results,
            de_names.iter().any(|name| name.starts_with(german)),
            format!("German shows \"{german}…\""),
        );
    }
    set_lang(&mut page, "English")?;
    let found = errors(&mut page);
    check(
        &mut results,
        found.is_empty(),
        if found.is_empty() {
            "no page errors".to_string()
        } else {
            format!("no page errors: {}", found.join("; "))
        },
    );
    page.command("Page.close", json!({}))?;

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let failed = results.len() - passed;
    if machine {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "command":"test-slides-import-link-browser",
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
            "{failed} slides import-link browser checks failed"
        )));
    }
    println!("slides File menu: PowerPoint import/export links, tooltips, noopener and German");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_import_link_pins_the_complete_original() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(handles("test-slides-import-link-browser"));
        assert!(!handles("test-slides-scrub-browser"));
        assert_eq!(normalized_hash(&root.join(SOURCE)).unwrap(), PIN);
        assert!(RECORDER.contains("__bentoOpened"));
    }
}
