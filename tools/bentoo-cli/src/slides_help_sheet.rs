// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides keyboard-shortcuts help-sheet rig.
//! The original wrapper is pinned; every locale, viewport and `?` key press
//! comes from Rust/CDP, without Playwright or a JavaScript host process.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path, thread, time::Duration};

const SOURCE: &str = "scripts/test-slides-help-sheet-browser.mjs";
const PIN: &str = "fa780368c23f2b49f7ffb8272c0dceb4939a9bfaa7fd33cd5135935c1b6cc1db";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
const LOCALES: [&str; 3] = ["en-US", "pt-BR", "de-DE"];
const VIEWPORTS: [(u32, u32); 3] = [(1440, 900), (1280, 800), (390, 844)];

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
            "slides help-sheet original source changed; review its complete body before updating the pin",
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

fn arrive(
    browser: &Browser,
    shell: &str,
    locale: &str,
    width: u32,
    height: u32,
) -> io::Result<Page> {
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":width,"height":height,"deviceScaleFactor":1,"mobile":false}),
    )?;
    page.command("Emulation.setLocaleOverride", json!({"locale":locale}))?;
    page.command(
        "Fetch.enable",
        json!({"patterns":[
            {"urlPattern":"http://*","requestStage":"Request"},
            {"urlPattern":"https://*","requestStage":"Request"}
        ]}),
    )?;
    page.command(
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source":"try{localStorage.setItem('bento-slideshow-started','1')}catch(e){}"}),
    )?;
    let url =
        reqwest::Url::from_file_path(shell).map_err(|_| invalid("invalid packaged shell path"))?;
    page.command("Page.navigate", json!({"url":url.as_str()}))?;
    page.wait("!!window.bento?.doc && !!document.querySelector('.ed-stage-scale')")?;
    page.evaluate("document.querySelector('.ed-keys-overlay, .ed-about-overlay')?.remove()")?;
    Ok(page)
}

fn click_stage(page: &mut Page) -> io::Result<()> {
    let at = page.evaluate(
        "(()=>{const r=document.querySelector('.ed-stage-scale').getBoundingClientRect();return {x:r.x+4,y:r.y+4}})()",
    )?;
    let x = at["x"].as_f64().ok_or_else(|| invalid("stage has no x"))?;
    let y = at["y"].as_f64().ok_or_else(|| invalid("stage has no y"))?;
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

fn press_question(page: &mut Page) -> io::Result<()> {
    let params = json!({
        "type":"keyDown",
        "key":"?",
        "code":"Slash",
        "windowsVirtualKeyCode":191,
        "nativeVirtualKeyCode":191,
        "modifiers":8,
        "text":"?",
        "unmodifiedText":"?"
    });
    page.command("Input.dispatchKeyEvent", params)?;
    page.command(
        "Input.dispatchKeyEvent",
        json!({
            "type":"keyUp",
            "key":"?",
            "code":"Slash",
            "windowsVirtualKeyCode":191,
            "nativeVirtualKeyCode":191,
            "modifiers":0
        }),
    )?;
    Ok(())
}

fn opened(page: &mut Page) -> io::Result<bool> {
    let until = std::time::Instant::now() + Duration::from_secs(3);
    loop {
        let value = page.evaluate("!!document.querySelector('.ed-keys')")?;
        if value == true {
            return Ok(true);
        }
        if std::time::Instant::now() >= until {
            return Ok(false);
        }
        thread::sleep(Duration::from_millis(50));
    }
}

fn number(value: &Value, field: &str) -> f64 {
    value[field].as_f64().unwrap_or(0.0)
}

fn strings(value: &Value, field: &str) -> Vec<String> {
    value[field]
        .as_array()
        .map(|array| {
            array
                .iter()
                .map(|item| item.as_str().unwrap_or("").into())
                .collect()
        })
        .unwrap_or_default()
}

fn check(results: &mut Vec<(bool, String)>, condition: bool, message: String) {
    println!("  {}    {}", if condition { "ok" } else { "FAIL" }, message);
    results.push((condition, message));
}

fn message_list(items: &[String]) -> String {
    if items.is_empty() {
        String::new()
    } else {
        format!(
            ": {}",
            items
                .iter()
                .take(3)
                .cloned()
                .collect::<Vec<_>>()
                .join(" | ")
        )
    }
}

fn run_case(
    browser: &Browser,
    shell: &str,
    locale: &str,
    width: u32,
    height: u32,
) -> io::Result<Vec<(bool, String)>> {
    let mut page = arrive(browser, shell, locale, width, height)?;
    let tag = format!("[{locale} {width}×{height}]");
    let mut results = Vec::new();
    click_stage(&mut page)?;
    press_question(&mut page)?;

    let is_open = opened(&mut page)?;
    check(
        &mut results,
        is_open,
        format!("{tag} ? opens the shortcuts dialog"),
    );
    if !is_open {
        page.command("Page.close", json!({}))?;
        return Ok(results);
    }

    let r = page.evaluate(
        r#"(()=>{const rect=(n)=>n.getBoundingClientRect();const box=rect(document.querySelector('.ed-keys')),list=rect(document.querySelector('.ed-keys-list'));const rows=[...document.querySelectorAll('.ed-keys-row')].filter((n)=>n.offsetParent);const hit=(a,b)=>a.left<b.right-1&&b.left<a.right-1&&a.top<b.bottom-1&&b.top<a.bottom-1;const overlaps=rows.filter((row)=>hit(rect(row.querySelector('.ed-keys-name')),rect(row.querySelector('.ed-keys-keys')))).map((r)=>r.textContent.slice(0,30));const outside=rows.filter((row)=>{const b=rect(row);return b.left<list.left-9||b.right>list.right+9}).map((r)=>r.textContent.slice(0,30));const rights=rows.map((row)=>Math.round(rect(row.querySelector('.ed-keys-keys')).right));const kbd=document.querySelector('.ed-keys-keys kbd');const cut=[...document.querySelectorAll('.ed-keys-cat > span:first-child')].filter((s)=>s.scrollWidth>s.clientWidth+1).map((s)=>s.textContent);return {w:box.width,h:box.height,vw:innerWidth,vh:innerHeight,overlaps,outside,ragged:Math.max(...rights)-Math.min(...rights),rows:rows.length,font:getComputedStyle(kbd).fontFamily,cut}})()"#,
    )?;
    let w = number(&r, "w");
    let h = number(&r, "h");
    let vw = number(&r, "vw");
    let vh = number(&r, "vh");
    let ragged = number(&r, "ragged");
    let rows = number(&r, "rows");
    let font = r["font"].as_str().unwrap_or("");
    let overlaps = strings(&r, "overlaps");
    let outside = strings(&r, "outside");
    let cut = strings(&r, "cut");

    check(
        &mut results,
        rows > 60.0,
        format!("{tag} the dialog lists the shortcuts ({rows:.0} rows)"),
    );
    check(
        &mut results,
        overlaps.is_empty(),
        format!(
            "{tag} no row's keys overlap its name{}",
            message_list(&overlaps)
        ),
    );
    check(
        &mut results,
        outside.is_empty(),
        format!(
            "{tag} every row stays inside the list{}",
            message_list(&outside)
        ),
    );
    check(
        &mut results,
        w <= vw && h <= vh,
        format!(
            "{tag} the dialog fits the window ({}×{} of {}×{})",
            w.round() as i64,
            h.round() as i64,
            vw as i64,
            vh as i64
        ),
    );
    check(
        &mut results,
        ragged <= 1.0,
        format!(
            "{tag} every row's keycaps end on one right edge (spread {}px)",
            ragged as i64
        ),
    );
    check(
        &mut results,
        !font.to_ascii_lowercase().contains("mono"),
        format!(
            "{tag} keycaps in the interface face ({})",
            font.split(',').next().unwrap_or("")
        ),
    );
    check(
        &mut results,
        cut.is_empty(),
        format!(
            "{tag} no category name is cut{}",
            if cut.is_empty() {
                String::new()
            } else {
                format!(": {}", cut.join(", "))
            }
        ),
    );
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
    command == "test-slides-help-sheet-browser"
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
    for locale in LOCALES {
        for (width, height) in VIEWPORTS {
            results.extend(run_case(&browser, &shell, locale, width, height)?);
        }
    }
    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let failed = results.len() - passed;
    if machine {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "command":"test-slides-help-sheet-browser",
                "shell":shell,
                "shell_sha256":shell_hash,
                "original_source_sha256":PIN,
                "locales":LOCALES,
                "viewports":VIEWPORTS,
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
            "{failed} slides help-sheet browser checks failed"
        )));
    }
    println!("slides shortcuts dialog: rows, keycaps, categories and fit hold across locales and viewports");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_help_sheet_pins_the_complete_original() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(handles("test-slides-help-sheet-browser"));
        assert!(!handles("test-slides-handles-browser"));
        assert_eq!(normalized_hash(&root.join(SOURCE)).unwrap(), PIN);
        assert_eq!(LOCALES.len() * VIEWPORTS.len(), 9);
    }
}
