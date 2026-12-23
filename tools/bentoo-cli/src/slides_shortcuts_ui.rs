// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides shortcuts-dialog browser rig.
//! The original wrapper is pinned; every click, key and search comes from
//! Rust/CDP, without Playwright or a JavaScript host process.
use crate::browser::{Browser, Page};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path, thread, time::Duration};

const SOURCE: &str = "scripts/test-slides-shortcuts-ui-browser.mjs";
const PIN: &str = "7fdcd84c81f058ff981b1e4ea14206eced02c79dedbebd222fbb6965c47cd443";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
const CTRL: u32 = 2;
const SHIFT: u32 = 8;
const KEYED: [&str; 22] = [
    "Save",
    "Undo",
    "Redo",
    "Duplicate",
    "Group",
    "Ungroup",
    "Move",
    "Select only",
    "Frame",
    "Add auto layout",
    "Zoom in",
    "Fit the slide",
    "Present",
    "Command palette",
    "Keyboard shortcuts",
    "Select all",
    "Align left",
    "Space evenly across",
    "Flip horizontal",
    "Create component",
    "Print or save as PDF…",
    "Preferences",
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
            "slides shortcuts-ui original source changed; review its complete body before updating the pin",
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
    page.command("Page.bringToFront", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1440,"height":900,"deviceScaleFactor":1,"mobile":false}),
    )?;
    page.command("Emulation.setLocaleOverride", json!({"locale":locale}))?;
    let lang = if locale == "pt-BR" { "pt-BR" } else { "en" };
    let seed = format!(
        "try{{localStorage.setItem('bento-slideshow-started','1');localStorage.setItem('bento-lang',{})}}catch(e){{}}",
        json!(lang)
    );
    page.command(
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source":seed}),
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
    page.wait("!!window.bento?.doc && !!document.querySelector('.ed-stage-scale')")?;
    let pt = page.evaluate(
        "(()=>{const b=document.querySelector('.ed-stage-scale')?.getBoundingClientRect();if(!b)return null;return {x:b.x+4,y:b.y+4}})()",
    )?;
    let x = pt["x"].as_f64().ok_or_else(|| invalid("stage has no x"))?;
    let y = pt["y"].as_f64().ok_or_else(|| invalid("stage has no y"))?;
    mouse_click(&mut page, x, y)?;
    Ok(page)
}

fn key(
    page: &mut Page,
    kind: &str,
    name: &str,
    code: &str,
    vk: u32,
    modifiers: u32,
) -> io::Result<()> {
    page.command(
        "Input.dispatchKeyEvent",
        json!({"type":kind,"key":name,"code":code,
               "windowsVirtualKeyCode":vk,"nativeVirtualKeyCode":vk,"modifiers":modifiers}),
    )?;
    Ok(())
}

fn press(page: &mut Page, name: &str, code: &str, vk: u32, modifiers: u32) -> io::Result<()> {
    key(page, "rawKeyDown", name, code, vk, modifiers)?;
    key(page, "keyUp", name, code, vk, 0)
}

fn mouse_click(page: &mut Page, x: f64, y: f64) -> io::Result<()> {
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

fn click_selector(page: &mut Page, selector: &str) -> io::Result<()> {
    let expression = format!(
        "(()=>{{const b=document.querySelector({})?.getBoundingClientRect();if(!b)return null;return {{x:b.x+b.width/2,y:b.y+b.height/2}}}})()",
        json!(selector)
    );
    let pt = page.evaluate(&expression)?;
    let x = pt["x"]
        .as_f64()
        .ok_or_else(|| invalid("selector has no x"))?;
    let y = pt["y"]
        .as_f64()
        .ok_or_else(|| invalid("selector has no y"))?;
    mouse_click(page, x, y)?;
    thread::sleep(Duration::from_millis(100));
    Ok(())
}

fn focus_selector(page: &mut Page, selector: &str) -> io::Result<()> {
    page.evaluate(&format!(
        "(()=>{{document.querySelector({})?.focus();return true}})()",
        json!(selector)
    ))?;
    Ok(())
}

fn exists(page: &mut Page, selector: &str) -> io::Result<bool> {
    Ok(page
        .evaluate(&format!("!!document.querySelector({})", json!(selector)))?
        .as_bool()
        .unwrap_or(false))
}

fn strings(page: &mut Page, expression: &str) -> io::Result<Vec<String>> {
    let value = page.evaluate(expression)?;
    Ok(value
        .as_array()
        .unwrap_or(&Vec::new())
        .iter()
        .filter_map(|v| v.as_str().map(str::to_string))
        .collect())
}

fn names(page: &mut Page) -> io::Result<Vec<String>> {
    strings(
        page,
        "[...document.querySelectorAll('.ed-keys-row .ed-keys-name')].map((x)=>x.textContent)",
    )
}

fn type_search(page: &mut Page, q: &str) -> io::Result<()> {
    page.evaluate(&format!(
        "(()=>{{const s=document.querySelector('.ed-keys-search');if(!s)return false;s.value={};s.dispatchEvent(new Event('input',{{bubbles:true}}));return true}})()",
        json!(q)
    ))?;
    thread::sleep(Duration::from_millis(80));
    Ok(())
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

fn wait_open(page: &mut Page) -> io::Result<bool> {
    let until = std::time::Instant::now() + Duration::from_secs(2);
    loop {
        if exists(page, ".ed-keys")? {
            return Ok(true);
        }
        if std::time::Instant::now() >= until {
            return Ok(false);
        }
        thread::sleep(Duration::from_millis(50));
    }
}

fn scenarios(browser: &Browser, shell: &str) -> io::Result<Vec<(bool, String)>> {
    let mut results = Vec::new();
    let mut page = arrive(browser, shell, "en-US")?;

    println!("\n1. three ways in\n");
    press(&mut page, "?", "Slash", 191, SHIFT)?;
    check(&mut results, wait_open(&mut page)?, "? opens it");
    check(
        &mut results,
        page.evaluate("document.activeElement?.classList.contains('ed-keys-search')")?
            .as_bool()
            .unwrap_or(false),
        "…with the search field focused",
    );
    press(&mut page, "Escape", "Escape", 27, 0)?;
    thread::sleep(Duration::from_millis(100));
    check(
        &mut results,
        !exists(&mut page, ".ed-keys")?,
        "Esc closes it",
    );
    click_selector(&mut page, ".ed-stage-scale")?;
    press(&mut page, "/", "Slash", 191, CTRL)?;
    check(&mut results, wait_open(&mut page)?, "⌘/ (Ctrl+/) opens it");
    press(&mut page, "Escape", "Escape", 27, 0)?;
    thread::sleep(Duration::from_millis(100));
    click_selector(&mut page, ".ed-topbar [data-cmd=\"help\"]")?;
    check(
        &mut results,
        wait_open(&mut page)?,
        "the bar's ⌨ button opens it",
    );

    println!("\n2. search\n");
    type_search(&mut page, "duplicate")?;
    check(
        &mut results,
        names(&mut page)?.contains(&"Duplicate".to_string()),
        "by name: \"duplicate\" finds Duplicate",
    );
    for q in ["ctrl+d", "cmd d", "⌘D"] {
        type_search(&mut page, q)?;
        check(
            &mut results,
            names(&mut page)?.contains(&"Duplicate".to_string()),
            format!("by keys: \"{q}\" finds Duplicate"),
        );
    }
    type_search(&mut page, "shift a")?;
    check(
        &mut results,
        names(&mut page)?.contains(&"Add auto layout".to_string()),
        "by keys: \"shift a\" finds Add auto layout",
    );
    type_search(&mut page, "zzqqxx")?;
    check(
        &mut results,
        exists(&mut page, ".ed-keys-empty")?,
        "nothing matching says so",
    );
    let hints = strings(
        &mut page,
        "[...document.querySelectorAll('.ed-keys-row .ed-keys-hint')].map((x)=>x.textContent)",
    )?;
    check(&mut results, hints.is_empty(), "…and lists nothing");
    type_search(&mut page, "group")?;
    let hints = strings(
        &mut page,
        "[...document.querySelectorAll('.ed-keys-row .ed-keys-hint')].map((x)=>x.textContent)",
    )?;
    check(
        &mut results,
        hints.iter().any(|h| h.contains("Arrange")),
        "a match carries its category",
    );

    println!("\n3. the rail\n");
    type_search(&mut page, "")?;
    click_selector(&mut page, ".ed-keys-cat[data-group=\"present\"]")?;
    let heads = strings(
        &mut page,
        "[...document.querySelectorAll('.ed-keys-group')].map((x)=>x.textContent)",
    )?;
    check(
        &mut results,
        heads.len() == 1 && heads[0].to_lowercase().contains("present"),
        format!("Present shows only Present ({})", heads.join(", ")),
    );
    check(
        &mut results,
        names(&mut page)?.contains(&"End the show".to_string()),
        "…its keys included",
    );
    click_selector(&mut page, ".ed-keys-cat[data-group=\"all\"]")?;

    println!("\n4. complete, once each\n");
    let all = names(&mut page)?;
    let bad: Vec<String> = KEYED
        .iter()
        .filter(|k| all.iter().filter(|n| *n == *k).count() != 1)
        .map(|k| format!("{}: {}", k, all.iter().filter(|n| *n == k).count()))
        .collect();
    check(
        &mut results,
        bad.is_empty(),
        format!(
            "each keyed command is listed exactly once{}",
            if bad.is_empty() {
                String::new()
            } else {
                format!(" — {}", bad.join(", "))
            }
        ),
    );
    let groups = strings(
        &mut page,
        "[...document.querySelectorAll('.ed-keys-group')].map((x)=>x.textContent)",
    )?;
    check(
        &mut results,
        groups.iter().any(|g| g.to_lowercase().contains("mouse")),
        "gestures have their Mouse & trackpad group",
    );
    let aria = page.evaluate(
        "(()=>{const r=[...document.querySelectorAll('.ed-keys-row')].find((x)=>x.textContent.includes('Duplicate'));return r?.getAttribute('aria-label')??''})()",
    )?;
    let aria = aria.as_str().unwrap_or("");
    check(
        &mut results,
        aria.contains("Duplicate, Command D") || aria.contains("Duplicate, Ctrl D"),
        "a row reads aloud as its name and its keys",
    );

    println!("\n5. keyboard and focus\n");
    focus_selector(&mut page, ".ed-keys-search")?;
    press(&mut page, "ArrowDown", "ArrowDown", 40, 0)?;
    check(
        &mut results,
        page.evaluate("document.activeElement?.classList.contains('ed-keys-row')")?
            .as_bool()
            .unwrap_or(false),
        "↓ goes from the search into the rows",
    );
    focus_selector(&mut page, ".ed-keys-search")?;
    type_search(&mut page, "save")?;
    press(&mut page, "Escape", "Escape", 27, 0)?;
    thread::sleep(Duration::from_millis(80));
    let value = page.evaluate("document.querySelector('.ed-keys-search')?.value")?;
    check(
        &mut results,
        exists(&mut page, ".ed-keys")? && value.as_str() == Some(""),
        "Esc clears the search first",
    );
    press(&mut page, "Escape", "Escape", 27, 0)?;
    thread::sleep(Duration::from_millis(100));
    check(
        &mut results,
        !exists(&mut page, ".ed-keys")?,
        "…then closes",
    );
    check(
        &mut results,
        page.evaluate("document.activeElement?.dataset?.cmd === 'help'")?
            .as_bool()
            .unwrap_or(false),
        "focus goes back to the ⌨ button that opened it",
    );
    let found = errors(&mut page);
    check(
        &mut results,
        found.is_empty(),
        if found.is_empty() {
            "no page errors".to_string()
        } else {
            format!("no page errors: {}", found.join(" | "))
        },
    );
    page.command("Page.close", json!({}))?;

    println!("\n6. in Portuguese\n");
    let mut pt = arrive(browser, shell, "pt-BR")?;
    press(&mut pt, "?", "Slash", 191, SHIFT)?;
    check(&mut results, wait_open(&mut pt)?, "? opens it in pt-BR");
    type_search(&mut pt, "duplicar")?;
    check(
        &mut results,
        !names(&mut pt)?.is_empty(),
        "the interface language's name finds it (\"duplicar\")",
    );
    type_search(&mut pt, "duplicate")?;
    check(
        &mut results,
        !names(&mut pt)?.is_empty(),
        "…and the English name still does",
    );
    pt.command("Page.close", json!({}))?;
    Ok(results)
}

pub fn handles(command: &str) -> bool {
    command == "test-slides-shortcuts-ui-browser"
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
    let results = scenarios(&browser, &shell)?;
    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let failed = results.len() - passed;
    if machine {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "command":"test-slides-shortcuts-ui-browser",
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
            "{failed} slides shortcuts-ui browser checks failed"
        )));
    }
    println!("slides keyboard shortcuts dialog: openers, search, rail, completeness and focus");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_shortcuts_ui_pins_the_complete_original() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(handles("test-slides-shortcuts-ui-browser"));
        assert!(!handles("test-slides-caret-ring-browser"));
        assert_eq!(normalized_hash(&root.join(SOURCE)).unwrap(), PIN);
        assert_eq!(KEYED.len(), 22);
    }
}
