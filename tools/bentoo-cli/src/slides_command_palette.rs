// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides command-palette browser rig. The
//! original wrapper is pinned; every assertion is driven through the real
//! editor with trusted Chrome/CDP mouse and key events, without Playwright or
//! a JavaScript host process.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path, thread, time::Duration};

const SOURCE: &str = "scripts/test-slides-command-palette-browser.mjs";
const PIN: &str = "a94a01940d95180ee9790f34aab2a76394bdc794d3a0188857df810b422b2343";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";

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
            "slides command-palette original source changed; review its complete body before updating the pin",
        ));
    }
    let shell = root.join(SHELL).canonicalize().map_err(|_| {
        invalid(
            "slides packaged shell is missing; build it with bentoo build --app slides --single before running this rig",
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
    page.wait("!!window.bento?.doc && !!document.querySelector('.ed-stage-scale [data-el-id]')")?;
    if page.evaluate("(()=>{window.__bentoPageErrors=[];window.addEventListener('error',e=>window.__bentoPageErrors.push(String(e.message)));return true})()")? != true {
        return Err(invalid("command-palette rig could not install its page-error audit"));
    }
    Ok(page)
}

fn platform_modifier(page: &mut Page) -> io::Result<u32> {
    if page.evaluate("/Mac|iPhone|iPad/.test(navigator.platform)")? == true {
        Ok(4)
    } else {
        Ok(2)
    }
}

fn dispatch(
    page: &mut Page,
    down: &str,
    key: &str,
    code: &str,
    number: u32,
    modifiers: u32,
    text: Option<&str>,
) -> io::Result<()> {
    for kind in [down, "keyUp"] {
        let mut params = json!({
            "type":kind,
            "key":key,
            "code":code,
            "windowsVirtualKeyCode":number,
            "nativeVirtualKeyCode":number,
            "modifiers":if kind == "keyUp" { 0 } else { modifiers }
        });
        if kind == down {
            if let Some(value) = text {
                params["text"] = json!(value);
                params["unmodifiedText"] = json!(value);
            }
        }
        page.command("Input.dispatchKeyEvent", params)?;
    }
    Ok(())
}

/// Functional keys use `rawKeyDown` like Playwright's `keyboard.press`;
/// Enter carries `\r` so editable fields see the browser's insertParagraph.
fn press(
    page: &mut Page,
    key: &str,
    code: &str,
    number: u32,
    modifiers: u32,
    text: Option<&str>,
) -> io::Result<()> {
    let down = if text.is_some() {
        "keyDown"
    } else {
        "rawKeyDown"
    };
    dispatch(page, down, key, code, number, modifiers, text)
}

/// Playwright's `keyboard.type`: one trusted key event per character.
fn type_text(page: &mut Page, text: &str) -> io::Result<()> {
    for character in text.chars() {
        let value = character.to_string();
        let (key_name, code, number, modifiers) = match character {
            'a'..='z' => (
                value.clone(),
                format!("Key{}", character.to_ascii_uppercase()),
                u32::from(character) - u32::from('a') + 65,
                0,
            ),
            '0'..='9' => (
                value.clone(),
                format!("Digit{character}"),
                u32::from(character) - u32::from('0') + 48,
                0,
            ),
            ' ' => (" ".into(), "Space".into(), 32, 0),
            other => return Err(invalid(format!("unsupported rig character: {other:?}"))),
        };
        dispatch(
            page,
            "keyDown",
            &key_name,
            &code,
            number,
            modifiers,
            Some(&value),
        )?;
    }
    Ok(())
}

fn click_xy(page: &mut Page, x: f64, y: f64) -> io::Result<()> {
    for kind in ["mouseMoved", "mousePressed", "mouseReleased"] {
        page.command(
            "Input.dispatchMouseEvent",
            json!({"type":kind,"x":x,"y":y,"button":"left",
                   "buttons":if kind == "mousePressed" { 1 } else { 0 },
                   "clickCount":1}),
        )?;
    }
    Ok(())
}

fn click_selector(page: &mut Page, selector: &str, fx: f64, fy: f64) -> io::Result<()> {
    let selector = json!(selector);
    let expression = format!(
        "((s)=>{{const e=document.querySelector(s);if(!e)return null;const r=e.getBoundingClientRect();return {{x:r.x+r.width*{fx},y:r.y+r.height*{fy}}}}})({selector})"
    );
    let location = page.evaluate(&expression)?;
    let (Some(x), Some(y)) = (location["x"].as_f64(), location["y"].as_f64()) else {
        return Err(invalid(format!("{selector} has no visible box")));
    };
    click_xy(page, x, y)
}

fn boolean(page: &mut Page, expression: &str) -> io::Result<bool> {
    Ok(page.evaluate(expression)? == true)
}

fn count(page: &mut Page, expression: &str) -> io::Result<usize> {
    let value = page.evaluate(expression)?;
    value
        .as_u64()
        .map(|n| n as usize)
        .ok_or_else(|| invalid(format!("expected a count, got {value}")))
}

fn text(page: &mut Page, expression: &str) -> io::Result<String> {
    let value = page.evaluate(expression)?;
    value
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| invalid(format!("expected a string, got {value}")))
}

fn n_els(page: &mut Page) -> io::Result<usize> {
    count(
        page,
        "(()=>{const i=[...document.querySelectorAll('.ed-thumb')].findIndex(t=>t.classList.contains('active'));return window.bento.doc.slides[Math.max(0,i)].elements.length})()",
    )
}

fn selection(page: &mut Page) -> io::Result<Value> {
    page.evaluate("window.bento.selection")
}

fn slide_at(page: &mut Page) -> io::Result<i64> {
    let value = page.evaluate(
        "[...document.querySelectorAll('.ed-thumb')].findIndex(t=>t.classList.contains('active'))",
    )?;
    value
        .as_i64()
        .ok_or_else(|| invalid("no active slide thumb"))
}

fn side_open(page: &mut Page) -> io::Result<bool> {
    boolean(
        page,
        "!!(!document.querySelector('.ed-root')?.classList.contains('left-collapsed') && (document.querySelector('.ed-sidebar')?.getBoundingClientRect().width ?? 0) > 40)",
    )
}

fn cmdk_open(page: &mut Page) -> io::Result<bool> {
    boolean(page, "!!document.querySelector('.ed-cmdk')")
}

fn first_cmd(page: &mut Page) -> io::Result<String> {
    text(
        page,
        "document.querySelector('.ed-cmdk-list li')?.dataset.cmd ?? ''",
    )
}

fn list_cmds(page: &mut Page) -> io::Result<Vec<String>> {
    let value = page.evaluate(
        "[...document.querySelectorAll('.ed-cmdk-list li')].map(l=>l.dataset.cmd ?? '')",
    )?;
    Ok(value
        .as_array()
        .map(|rows| {
            rows.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default())
}

fn check(results: &mut Vec<(bool, String)>, condition: bool, message: String) {
    println!("  {}    {}", if condition { "ok" } else { "FAIL" }, message);
    results.push((condition, message));
}

fn run_scenarios(page: &mut Page) -> io::Result<Vec<(bool, String)>> {
    let mut results = Vec::new();
    let mut events = Vec::new();
    events.extend(page.take_events());
    let error_mark = events.len();
    let mod_key = platform_modifier(page)?;
    const SHIFT: u32 = 8;

    click_xy(page, 700.0, 120.0)?;
    press(page, "Escape", "Escape", 27, 0, None)?;
    press(page, "k", "KeyK", 75, mod_key, None)?;
    check(
        &mut results,
        cmdk_open(page)?,
        "⌘K opens the palette".into(),
    );
    check(
        &mut results,
        boolean(
            page,
            "document.activeElement?.classList.contains('ed-cmdk-input')",
        )?,
        "its input has focus".into(),
    );
    let all = count(page, "document.querySelectorAll('.ed-cmdk-list li').length")?;
    check(
        &mut results,
        all > 20,
        format!("it lists the commands ({all})"),
    );
    check(
        &mut results,
        boolean(
            page,
            "[...document.querySelectorAll('.ed-cmdk-list kbd')].some(k=>k.textContent==='F5')",
        )?,
        "shortcuts show as key chips".into(),
    );

    type_text(page, "add tab")?;
    let first = first_cmd(page)?;
    check(
        &mut results,
        first == "insert-table",
        format!("a fuzzy query picks \"Add a table\" first ({first})"),
    );
    let filtered = count(page, "document.querySelectorAll('.ed-cmdk-list li').length")?;
    check(
        &mut results,
        filtered < all,
        "typing filters the list".into(),
    );

    for _ in 0..3 {
        press(page, "Backspace", "Backspace", 8, 0, None)?;
    }
    type_text(page, "xt box")?;
    let before = n_els(page)?;
    press(page, "Enter", "Enter", 13, 0, Some("\r"))?;
    check(
        &mut results,
        !cmdk_open(page)?,
        "Enter closes the palette".into(),
    );
    thread::sleep(Duration::from_millis(200));
    click_selector(page, ".ed-stage-scale", 0.5, 0.85)?;
    thread::sleep(Duration::from_millis(250));
    press(page, "Escape", "Escape", 27, 0, None)?;
    let after = n_els(page)?;
    check(
        &mut results,
        after == before + 1,
        format!("Enter ran the chosen command — a text box was added ({before} → {after})"),
    );
    let added = selection(page)?;

    press(page, "k", "KeyK", 75, mod_key, None)?;
    let recent = first_cmd(page)?;
    check(
        &mut results,
        recent == "insert-text",
        "the command just used is listed first next time".into(),
    );
    press(page, "ArrowDown", "ArrowDown", 40, 0, None)?;
    check(
        &mut results,
        text(page, "document.querySelector('.ed-cmdk-list li:nth-child(2)')?.getAttribute('aria-selected') ?? ''")? == "true",
        "↓ moves the choice".into(),
    );
    press(page, "Escape", "Escape", 27, 0, None)?;
    check(&mut results, !cmdk_open(page)?, "Esc closes it".into());
    check(
        &mut results,
        selection(page)? == added,
        "Esc in the palette leaves the selection alone".into(),
    );

    check(
        &mut results,
        added.as_array().is_some_and(|rows| rows.len() == 1),
        format!("the new text box is selected ({})", added),
    );
    let n0 = n_els(page)?;
    press(page, "d", "KeyD", 68, mod_key, None)?;
    check(
        &mut results,
        n_els(page)? == n0 + 1,
        "⌘D duplicates the selection".into(),
    );
    press(page, "z", "KeyZ", 90, mod_key, None)?;
    check(&mut results, n_els(page)? == n0, "⌘Z undoes it".into());
    press(page, "Z", "KeyZ", 90, mod_key | SHIFT, None)?;
    check(&mut results, n_els(page)? == n0 + 1, "⇧⌘Z redoes it".into());
    press(page, "z", "KeyZ", 90, mod_key, None)?;
    press(page, "z", "KeyZ", 90, mod_key, None)?;
    check(
        &mut results,
        n_els(page)? == before,
        "undo walks back to the deck as it was".into(),
    );

    click_xy(page, 700.0, 120.0)?;
    press(page, "Escape", "Escape", 27, 0, None)?;
    press(page, "a", "KeyA", 65, mod_key, None)?;
    press(page, "k", "KeyK", 75, mod_key, None)?;
    type_text(page, "distribute")?;
    let dist = list_cmds(page)?;
    check(
        &mut results,
        dist.first()
            .is_some_and(|cmd| cmd.starts_with("distribute-")),
        format!(
            "the other tools' word finds the command — \"distribute\" → {}",
            dist.iter().take(2).cloned().collect::<Vec<_>>().join(", ")
        ),
    );
    press(page, "Escape", "Escape", 27, 0, None)?;
    press(page, "Escape", "Escape", 27, 0, None)?;

    let was_open = side_open(page)?;
    press(page, "[", "BracketLeft", 219, 0, None)?;
    thread::sleep(Duration::from_millis(350));
    check(
        &mut results,
        side_open(page)? != was_open,
        "[ still toggles the slide list".into(),
    );
    press(page, "[", "BracketLeft", 219, 0, None)?;
    thread::sleep(Duration::from_millis(350));

    press(page, "Escape", "Escape", 27, 0, None)?;
    let s0 = slide_at(page)?;
    press(page, "PageDown", "PageDown", 34, 0, None)?;
    let s1 = slide_at(page)?;
    check(
        &mut results,
        s1 == s0 + 1,
        format!("PageDown walks to the next slide ({s0} → {s1})"),
    );
    press(page, "PageUp", "PageUp", 33, 0, None)?;

    click_selector(page, ".ed-topbar .ed-title", 0.5, 0.5)?;
    press(page, "k", "KeyK", 75, mod_key, None)?;
    check(
        &mut results,
        !cmdk_open(page)?,
        "⌘K does not open while a text field has focus".into(),
    );
    let s2 = slide_at(page)?;
    press(page, "PageDown", "PageDown", 34, 0, None)?;
    check(
        &mut results,
        slide_at(page)? == s2,
        "PageDown in a field is the field's own key".into(),
    );
    press(page, "Escape", "Escape", 27, 0, None)?;

    let value = page.evaluate(
        "[...document.querySelectorAll('.ed-group-history .ed-btn')].map(b=>b.getAttribute('title') ?? b.dataset.hint ?? '')",
    )?;
    let undo_titles: Vec<String> = value
        .as_array()
        .map(|rows| {
            rows.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    check(
        &mut results,
        undo_titles
            .iter()
            .any(|title| title.starts_with("Undo (⌘Z)") || title.starts_with("Undo (CtrlZ)")),
        format!(
            "Undo's tooltip carries its keys from the list ({})",
            undo_titles.first().cloned().unwrap_or_default()
        ),
    );

    events.extend(page.take_events());
    let mut errors: Vec<String> = events[error_mark..]
        .iter()
        .filter(|event| event["method"] == "Runtime.exceptionThrown")
        .map(|event| event["params"]["exceptionDetails"].to_string())
        .collect();
    let page_errors = page.evaluate("window.__bentoPageErrors || []")?;
    if let Some(rows) = page_errors.as_array() {
        errors.extend(rows.iter().filter_map(Value::as_str).map(str::to_string));
    }
    check(
        &mut results,
        errors.is_empty(),
        format!(
            "no page errors{}",
            if errors.is_empty() {
                String::new()
            } else {
                format!(": {}", errors.join(" | "))
            }
        ),
    );
    Ok(results)
}

pub fn handles(command: &str) -> bool {
    command == "test-slides-command-palette-browser"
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
    let results = run_scenarios(&mut page)?;
    page.command("Page.close", json!({}))?;
    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let failed = results.len() - passed;
    if machine {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "command":"test-slides-command-palette-browser",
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
            "{failed} slides command-palette browser checks failed"
        )));
    }
    println!("slides command palette: keyboard commands and their keys work in the real editor");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_command_palette_pins_the_complete_original() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(handles("test-slides-command-palette-browser"));
        assert!(!handles("test-slides-typed-list-browser"));
        assert_eq!(normalized_hash(&root.join(SOURCE)).unwrap(), PIN);
    }
}
