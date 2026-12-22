// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides inspector-copy browser rig.
//! The original wrapper is pinned; every tab, slide and layer walk comes from
//! Rust/CDP, without Playwright or a JavaScript host process.
use crate::browser::{Browser, Page};
use regex::Regex;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{collections::BTreeSet, fs, io, path::Path, thread, time::Duration};

const SOURCE: &str = "scripts/test-slides-copy-browser.mjs";
const PIN: &str = "1563db2d8e514decdf90b45e6e91dfe236fcda4b26eee6c8ae602d00aad2e0d1";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
const RAW: &str = r"^[a-z0-9]+(?:-[a-z0-9]+)+$";
const RETIRED: [&str; 17] = [
    "State of",
    "Morph id",
    "Pair with",
    "Backdrop",
    "Reveal step",
    "Ambient",
    "Lap easing",
    "Hover dim",
    "Default set",
    "Preview set",
    "Unnumbered",
    "V-align",
    "Grad. angle",
    "Start tip",
    "End tip",
    "Enter secs",
    "Zoom secs",
];
const RENAMED_EN: [&str; 15] = [
    "Variant of",
    "On hover",
    "Hover group",
    "Show on hover of",
    "Morph name",
    "Morph with",
    "Entrance",
    "Appears on click",
    "Pan & zoom",
    "Layout role",
    "Blend mode",
    "Blur behind",
    "Skip numbering",
    "Slide name",
    "Vertical align",
];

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
            "slides copy original source changed; review its complete body before updating the pin",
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

fn arrive(browser: &Browser, shell: &str, locale: &str) -> io::Result<Page> {
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1440,"height":1000,"deviceScaleFactor":1,"mobile":false}),
    )?;
    page.command("Emulation.setLocaleOverride", json!({"locale":locale}))?;
    // The shipped shell resolves its language from localStorage['bento-lang']
    // only (kernel/src/i18n.ts: resolve() starts every fresh install in English
    // regardless of navigator.language). Playwright's `locale` in the original
    // rig sets navigator.language/Accept-Language, but the catalog pack the
    // rig means to exercise is keyed by bento-lang, so seed the same language
    // the rig's pt-BR/en-US branches assert without touching any assertion.
    let lang = if locale == "pt-BR" { "pt-BR" } else { "en" };
    page.command(
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source":format!("try{{localStorage.setItem('bento-lang','{lang}')}}catch(e){{}}")}),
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
    page.wait("!!window.bento?.doc && !!document.querySelector('.ed-props .ed-tabs')")?;
    Ok(page)
}

fn click_nth(page: &mut Page, selector: &str, index: usize) -> io::Result<()> {
    let expression = format!(
        "(()=>{{const n=document.querySelectorAll({selector})[{index}];if(!n)throw Error('missing nth control');n.scrollIntoView({{block:'center'}});const r=n.getBoundingClientRect();if(!r.width||!r.height)throw Error('hidden nth control');return {{x:r.x+r.width/2,y:r.y+r.height/2}}}})()",
        selector = json!(selector),
        index = index
    );
    let at = page.evaluate(&expression)?;
    let x = at["x"]
        .as_f64()
        .ok_or_else(|| invalid("control has no x"))?;
    let y = at["y"]
        .as_f64()
        .ok_or_else(|| invalid("control has no y"))?;
    for kind in ["mouseMoved", "mousePressed", "mouseReleased"] {
        page.command(
            "Input.dispatchMouseEvent",
            json!({
                "type":kind,
                "x":x,
                "y":y,
                "button":if kind == "mouseMoved" { "none" } else { "left" },
                "buttons":if kind == "mousePressed" { 1 } else { 0 },
                "clickCount":1,
                "pointerType":"mouse"
            }),
        )?;
    }
    Ok(())
}

fn page_click(page: &mut Page, expression: &str) -> io::Result<()> {
    page.evaluate(expression)?;
    Ok(())
}

fn words(page: &mut Page) -> io::Result<Vec<String>> {
    let value = page.evaluate(
        "[...document.querySelectorAll('.ed-props .ed-row > span:first-child, .ed-props .ed-mini > span, .ed-props > .ed-section, .ed-props option, .ed-props .ed-seg button')].map((n)=>n.textContent.trim())",
    )?;
    Ok(value
        .as_array()
        .unwrap_or(&Vec::new())
        .iter()
        .map(|value| value.as_str().unwrap_or("").into())
        .collect())
}

fn tab_count(page: &mut Page) -> io::Result<usize> {
    Ok(page
        .evaluate("document.querySelectorAll('.ed-props .ed-tabs [role=\"tab\"]').length")?
        .as_u64()
        .unwrap_or(0) as usize)
}

fn take(page: &mut Page, seen: &mut BTreeSet<String>) -> io::Result<()> {
    for index in 0..tab_count(page)? {
        click_nth(page, ".ed-props .ed-tabs [role=\"tab\"]", index)?;
        for word in words(page)? {
            seen.insert(word);
        }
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

fn slide_count(page: &mut Page) -> io::Result<usize> {
    Ok(page
        .evaluate("window.bento.doc.slides.length")?
        .as_u64()
        .unwrap_or(0) as usize)
}

fn element_ids(page: &mut Page, slide: usize) -> io::Result<Vec<String>> {
    let expression = format!(
        "window.bento.doc.slides[{slide}].elements.map((e)=>e.id)",
        slide = slide
    );
    let value = page.evaluate(&expression)?;
    Ok(value
        .as_array()
        .unwrap_or(&Vec::new())
        .iter()
        .map(|value| value.as_str().unwrap_or("").into())
        .collect())
}

fn check(results: &mut Vec<(bool, String)>, condition: bool, message: String) {
    println!("  {}    {}", if condition { "ok" } else { "FAIL" }, message);
    results.push((condition, message));
}

fn listed(items: &[String], prefix: &str) -> String {
    if items.is_empty() {
        String::new()
    } else {
        format!("{prefix}{}", items.join(", "))
    }
}

fn run_locale(browser: &Browser, shell: &str, locale: &str) -> io::Result<Vec<(bool, String)>> {
    let mut page = arrive(browser, shell, locale)?;
    let tag = format!("[{locale}]");
    let mut results = Vec::new();
    let mut seen = BTreeSet::new();

    for slide in 0..slide_count(&mut page)? {
        page_click(
            &mut page,
            &format!(
                "document.querySelectorAll('.ed-sidebar .ed-thumb')[{slide}].click()",
                slide = slide
            ),
        )?;
        thread::sleep(Duration::from_millis(150));
        escape(&mut page)?;
        thread::sleep(Duration::from_millis(100));
        take(&mut page, &mut seen)?;
        for id in element_ids(&mut page, slide)? {
            let expression = format!(
                "document.querySelector('.ed-layer[data-id=\"{id}\"]')?.click()",
                id = id
            );
            page_click(&mut page, &expression)?;
            thread::sleep(Duration::from_millis(80));
            take(&mut page, &mut seen)?;
        }
    }

    let all: Vec<String> = seen.into_iter().collect();
    check(
        &mut results,
        all.len() > 200,
        format!(
            "{tag} the walk read the inspector ({} distinct labels and options)",
            all.len()
        ),
    );
    let raw_pattern = Regex::new(RAW).map_err(invalid)?;
    let raw: Vec<String> = all
        .iter()
        .filter(|word| raw_pattern.is_match(word))
        .cloned()
        .collect();
    check(
        &mut results,
        raw.is_empty(),
        format!(
            "{tag} no stored value shows as a label{}",
            listed(&raw, ": ")
        ),
    );
    let back: Vec<String> = all
        .iter()
        .filter(|word| RETIRED.contains(&word.as_str()))
        .cloned()
        .collect();
    check(
        &mut results,
        back.is_empty(),
        format!("{tag} no retired wording{}", listed(&back, ": ")),
    );
    if locale == "pt-BR" {
        let english: Vec<String> = all
            .iter()
            .filter(|word| RENAMED_EN.contains(&word.as_str()))
            .cloned()
            .collect();
        check(
            &mut results,
            english.is_empty(),
            format!(
                "{tag} the renamed rows are translated{}",
                listed(&english, " — still English: ")
            ),
        );
    } else {
        let found: Vec<&str> = RENAMED_EN
            .iter()
            .copied()
            .filter(|word| all.iter().any(|seen| seen == word))
            .collect();
        check(
            &mut results,
            found.len() >= 10,
            format!(
                "{tag} the new wording is on screen ({}/{})",
                found.len(),
                RENAMED_EN.len()
            ),
        );
    }
    let errors: Vec<String> = page
        .take_events()
        .into_iter()
        .filter(|event| event["method"] == "Runtime.exceptionThrown")
        .map(|event| event["params"]["exceptionDetails"].to_string())
        .collect();
    check(
        &mut results,
        errors.is_empty(),
        if errors.is_empty() {
            format!("{tag} no page errors")
        } else {
            format!("{tag} no page errors: {}", errors.join(" | "))
        },
    );
    page.command("Page.close", json!({}))?;
    Ok(results)
}

pub fn handles(command: &str) -> bool {
    command == "test-slides-copy-browser"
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
    let mut results = Vec::new();
    for locale in ["en-US", "pt-BR"] {
        results.extend(run_locale(&browser, &shell, locale)?);
    }
    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let failed = results.len() - passed;
    if machine {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "command":"test-slides-copy-browser",
                "shell":shell,
                "shell_sha256":shell_hash,
                "original_source_sha256":PIN,
                "locales":["en-US","pt-BR"],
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
            "{failed} slides copy browser checks failed"
        )));
    }
    println!("slides inspector: no stored values or retired wording across the showcase, in both languages");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_copy_pins_the_complete_original() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(handles("test-slides-copy-browser"));
        assert!(!handles("test-slides-help-sheet-browser"));
        assert_eq!(normalized_hash(&root.join(SOURCE)).unwrap(), PIN);
        let pattern = Regex::new(RAW).unwrap();
        assert!(pattern.is_match("focus-group"));
        assert!(!pattern.is_match("Fill"));
    }
}
