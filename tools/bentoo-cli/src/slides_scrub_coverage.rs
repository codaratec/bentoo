// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides inspector scrub-coverage rig.
//! The original wrapper is pinned; every field walk comes from the real editor
//! through Rust/CDP, without Playwright or a JavaScript host process.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{collections::BTreeSet, fs, io, path::Path, thread, time::Duration};

const SOURCE: &str = "scripts/test-slides-scrub-coverage-browser.mjs";
const PIN: &str = "c5fa91716885d55480b1eb1df41b2b4c32213180455fd41194efe98b02757145";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
const EXEMPT: &str = ".ed-pie-val, .ed-chart-grid input";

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
            "slides scrub-coverage original source changed; review its complete body before updating the pin",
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
    page.command("Runtime.enable", json!({}))?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1440,"height":1000,"deviceScaleFactor":1,"mobile":false}),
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
    page.wait("!!window.bento?.doc && !!document.querySelector('.ed-stage-scale [data-el-id]')")?;
    Ok(page)
}

fn click_nth(page: &mut Page, selector: &str, index: usize) -> io::Result<()> {
    let expression = format!(
        "(()=>{{const n=document.querySelectorAll({selector})[{index}];if(!n)throw Error('missing nth control');n.scrollIntoView({{block:'center'}});const r=n.getBoundingClientRect();if(!r.width||!r.height)throw Error('hidden nth control');return {{x:r.x+r.width/2,y:r.y+r.height/2}}}})()",
        selector = json!(selector),
        index = index
    );
    let point = page.evaluate(&expression)?;
    for kind in ["mousePressed", "mouseReleased"] {
        page.command(
            "Input.dispatchMouseEvent",
            json!({"type":kind,"x":point["x"],"y":point["y"],"button":"left","clickCount":1}),
        )?;
    }
    Ok(())
}

fn escape(page: &mut Page) -> io::Result<()> {
    for kind in ["rawKeyDown", "keyUp"] {
        page.command(
            "Input.dispatchKeyEvent",
            json!({
                "type":kind,
                "key":"Escape",
                "code":"Escape",
                "windowsVirtualKeyCode":27,
                "nativeVirtualKeyCode":27,
                "modifiers":0
            }),
        )?;
    }
    Ok(())
}

fn inspect(page: &mut Page, with_layers: bool) -> io::Result<Value> {
    let mut expression = String::from("(()=>{const exempt=");
    expression.push_str(&json!(EXEMPT).to_string());
    expression.push_str(
        r#";const inputs=[...document.querySelectorAll('.ed-props input.ed-num')];const orphans=inputs.filter(i=>!i.matches(exempt)&&i.offsetParent!==null).filter(i=>{const own=i.closest('.ed-row, .ed-mini');const label=own?.querySelector(':scope > .ed-scrub');const chip=[i.previousElementSibling,i.nextElementSibling].some(n=>n?.classList.contains('ed-scrub'));return !(label&&(own.matches('.ed-mini')||own.querySelectorAll("input.ed-num").length===1))&&!chip}).map(i=>i.closest('.ed-row')?.firstElementChild?.textContent||i.title||i.placeholder||'(no caption)');const layers="#,
    );
    if with_layers {
        expression.push_str(
            r#"[...document.querySelectorAll('.ed-layers .ed-layer')].map(n=>(n.textContent||'').trim())"#,
        );
    } else {
        expression.push_str("[]");
    }
    expression.push_str(";return {fields:inputs.length,orphans,layers}})()");
    page.evaluate(&expression)
}

fn add_orphans(seen: &mut BTreeSet<String>, where_: &str, state: &Value) {
    if let Some(orphans) = state["orphans"].as_array() {
        for orphan in orphans {
            seen.insert(format!(
                "{where_}: {}",
                orphan.as_str().unwrap_or("(no caption)")
            ));
        }
    }
}

fn field_count(state: &Value) -> usize {
    state["fields"].as_u64().unwrap_or(0) as usize
}

struct Coverage {
    results: Vec<(bool, String)>,
    fields: usize,
    slides: usize,
    orphans: usize,
}

fn check(results: &mut Vec<(bool, String)>, condition: bool, message: String) {
    println!("  {}    {}", if condition { "ok" } else { "FAIL" }, message);
    results.push((condition, message));
}

fn run_scenarios(page: &mut Page) -> io::Result<Coverage> {
    let slides = page
        .evaluate("window.bento.doc.slides.length")?
        .as_u64()
        .unwrap_or(0) as usize;
    let mut seen = BTreeSet::new();
    let mut fields = 0usize;
    for s in 0..slides {
        click_nth(page, ".ed-sidebar .ed-thumb", s)?;
        thread::sleep(Duration::from_millis(250));
        escape(page)?;
        thread::sleep(Duration::from_millis(150));

        let state = inspect(page, true)?;
        fields += field_count(&state);
        add_orphans(&mut seen, &format!("slide {} (slide panel)", s + 1), &state);

        let layers = state["layers"].as_array().cloned().unwrap_or_default();
        for (r, name) in layers.iter().enumerate() {
            let name = name.as_str().unwrap_or("").to_string();
            let expression = format!(
                "(()=>{{const n=document.querySelectorAll('.ed-layers .ed-layer')[{}];if(!n)throw Error('missing layer');n.click();return true}})()",
                r
            );
            page.evaluate(&expression)?;
            thread::sleep(Duration::from_millis(150));
            let state = inspect(page, false)?;
            fields += field_count(&state);
            add_orphans(&mut seen, &format!("slide {} \"{name}\"", s + 1), &state);
        }
    }

    let errors: Vec<String> = page
        .take_events()
        .into_iter()
        .filter(|event| event["method"] == "Runtime.exceptionThrown")
        .map(|event| event["params"]["exceptionDetails"].to_string())
        .collect();
    let mut results = Vec::new();
    check(
        &mut results,
        fields > 100,
        format!("the walk saw the inspector's numeric fields ({fields} across {slides} slides)"),
    );
    check(
        &mut results,
        seen.is_empty(),
        if seen.is_empty() {
            "every numeric field has a scrub handle".into()
        } else {
            format!(
                "every numeric field has a scrub handle:\n          {}",
                seen.iter()
                    .cloned()
                    .collect::<Vec<_>>()
                    .join("\n          ")
            )
        },
    );
    check(
        &mut results,
        errors.is_empty(),
        if errors.is_empty() {
            "no page errors".into()
        } else {
            format!("no page errors: {}", errors.join(" | "))
        },
    );
    Ok(Coverage {
        results,
        fields,
        slides,
        orphans: seen.len(),
    })
}

pub fn handles(command: &str) -> bool {
    command == "test-slides-scrub-coverage-browser"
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
    let browser = Browser::launch()?;
    let mut page = arrive(&browser, &shell)?;
    let Coverage {
        results,
        fields,
        slides,
        orphans,
    } = run_scenarios(&mut page)?;
    page.command("Page.close", json!({}))?;
    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let failed = results.len() - passed;
    if machine {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "command":"test-slides-scrub-coverage-browser",
                "shell":shell,
                "shell_sha256":shell_hash,
                "original_source_sha256":PIN,
                "fields":fields,
                "slides":slides,
                "orphans":orphans,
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
            "{failed} slides scrub-coverage browser checks failed"
        )));
    }
    println!(
        "slides inspector: every visible numeric field across the showcase deck has a scrub handle"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_scrub_coverage_pins_the_complete_original() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(handles("test-slides-scrub-coverage-browser"));
        assert!(!handles("test-slides-drag-copy-browser"));
        assert_eq!(normalized_hash(&root.join(SOURCE)).unwrap(), PIN);
        assert!(EXEMPT.contains("ed-chart-grid input"));
    }
}
