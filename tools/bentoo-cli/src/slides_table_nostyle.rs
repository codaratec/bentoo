// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides table-nostyle browser rig.
//! The original wrapper is pinned; every document, dialog and click comes from
//! Rust/CDP, without Playwright or a JavaScript host process.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::{Path, PathBuf},
    thread,
    time::Duration,
};

const SOURCE: &str = "scripts/test-slides-table-nostyle-browser.mjs";
const PIN: &str = "4faa3d2cbe7ceedc92baab54bcc33904df3b27b080c618c0faa54ebf7dc6b030";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
const OPEN: &str = "<script type=\"application/bento+json\" id=\"bento-doc\">";
const CLOSE: &str = concat!("</scr", "ipt>");
const BOOT: &str = "!!window.bento?.doc && !!document.querySelector('.ed-topbar .ed-logo') && !document.getElementById('bento-splash')";
const TABLE: &str = "!!document.querySelector('.ed-stage-scale [data-el-id=\"tb\"]')";
const INSPECT: &str = r#"(()=>{const el=window.bento.doc.slides[0].elements.find((e)=>e.id==='tb');return {selected:window.bento.selection.includes('tb'),panel:[...document.querySelectorAll('.ed-props .ed-row')].some((r)=>/Header row/.test(r.textContent)),style:el&&el.style}})()"#;
const GIVEN: &str = r##"{"borderWidth":3,"borderColor":"#ff0000","fontSize":22}"##;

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
            "slides table-nostyle original source changed; review its complete body before updating the pin",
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

fn table(extra: Value) -> Value {
    let mut element = json!({
        "id": "tb", "type": "table", "x": 200, "y": 160, "w": 600, "h": 240,
        "rotation": 0, "opacity": 1, "header": true,
        "columns": [{"w": 1}, {"w": 1}],
        "rows": [
            {"cells": [{"html": "A"}, {"html": "B"}]},
            {"cells": [{"html": "1"}, {"html": "2"}]}
        ]
    });
    if let (Some(object), Some(extra)) = (element.as_object_mut(), extra.as_object()) {
        for (key, value) in extra {
            object.insert(key.clone(), value.clone());
        }
    }
    element
}

fn deck(element: Value) -> Value {
    json!({
        "format": "bento/slides", "version": 1, "title": "tables",
        "size": {"width": 1280, "height": 720},
        "theme": {"background": "#ffffff", "color": "#1E2A3A", "accent": "#f7a600", "fontFamily": "system-ui"},
        "slides": [{"id": "s1", "background": "#ffffff", "transition": "none", "notes": "", "elements": [element]}]
    })
}

fn compact_json(value: &Value) -> io::Result<String> {
    serde_json::to_string(value)
        .map_err(invalid)
        .map(|json| json.replace('<', "\\u003c"))
}

struct Fixture {
    dir: PathBuf,
    shell: String,
    at: usize,
    close_at: usize,
    sequence: usize,
}

impl Fixture {
    fn new(shell_path: &str) -> io::Result<Self> {
        let shell = fs::read_to_string(shell_path)?;
        let at = shell
            .find(OPEN)
            .ok_or_else(|| invalid("packaged shell has no #bento-doc open tag"))?
            + OPEN.len();
        let close_at = shell
            .find(CLOSE)
            .filter(|position| *position >= at)
            .ok_or_else(|| invalid("packaged shell has no #bento-doc close tag"))?;
        let dir = std::env::temp_dir().join(format!("bento-table-nostyle-{}", std::process::id()));
        fs::create_dir_all(&dir)?;
        Ok(Self {
            dir,
            shell,
            at,
            close_at,
            sequence: 0,
        })
    }

    fn write(&mut self, doc: &Value) -> io::Result<String> {
        self.sequence += 1;
        let path = self.dir.join(format!("d{:03}.bento.html", self.sequence));
        let html = format!(
            "{}{}{}",
            &self.shell[..self.at],
            compact_json(doc)?,
            &self.shell[self.close_at..]
        );
        fs::write(&path, html)?;
        Ok(path.to_string_lossy().into_owned())
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn arrive(browser: &Browser, file: &str) -> io::Result<Page> {
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Page.bringToFront", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.set_accept_dialogs(true);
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
        reqwest::Url::from_file_path(file).map_err(|_| invalid("invalid temporary deck path"))?;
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
    thread::sleep(Duration::from_millis(150));
    Ok(true)
}

fn select_table(page: &mut Page) -> io::Result<Value> {
    page.wait(TABLE)?;
    let point = page.evaluate(
        "(()=>{const b=document.querySelector('.ed-stage-scale [data-el-id=\"tb\"]').getBoundingClientRect();return {x:b.x+12,y:b.y+12}})()",
    )?;
    click_xy(
        page,
        point["x"].as_f64().unwrap_or(0.0),
        point["y"].as_f64().unwrap_or(0.0),
    )?;
    thread::sleep(Duration::from_millis(300));
    page.evaluate(INSPECT)
}

fn errors(page: &mut Page) -> Vec<String> {
    page.take_events()
        .into_iter()
        .filter(|event| event["method"] == "Runtime.exceptionThrown")
        .map(|event| event["params"]["exceptionDetails"].to_string())
        .collect()
}

fn check(results: &mut Vec<(bool, String)>, condition: bool, message: impl Into<String>) {
    let message = message.into();
    println!("  {}    {}", if condition { "ok" } else { "FAIL" }, message);
    results.push((condition, message));
}

fn verdict(results: &mut Vec<(bool, String)>, kind: &str, observed: &Value, found: &[String]) {
    let style = &observed["style"];
    let filled = style.is_object()
        && style["borderWidth"].is_number()
        && style["borderColor"] != json!("#ff0000");
    let passed =
        found.is_empty() && observed["selected"] == true && observed["panel"] == true && filled;
    check(
        results,
        passed,
        format!(
            "{}: opens, selects, shows the table panel, carries a style{}",
            kind,
            if !found.is_empty() {
                format!(" — {}", found[0].chars().take(90).collect::<String>())
            } else if observed["panel"] == true {
                String::new()
            } else {
                " — no table panel".into()
            }
        ),
    );
}

fn scenario(
    browser: &Browser,
    fixture: &mut Fixture,
    name: &str,
    element: Value,
    results: &mut Vec<(bool, String)>,
) -> io::Result<()> {
    println!("\n{name}\n");
    let given: Value = serde_json::from_str(GIVEN).map_err(invalid)?;
    // 1. file boot
    {
        let file = fixture.write(&deck(element.clone()))?;
        let mut page = arrive(browser, &file)?;
        let observed = select_table(&mut page)?;
        let found = errors(&mut page);
        verdict(results, "file boot", &observed, &found);
        page.command("Page.close", json!({}))?;
    }
    // 2. loadDoc, over a starter deck that booted
    {
        let file = fixture.write(&deck(table(json!({"style": given.clone()}))))?;
        let mut page = arrive(browser, &file)?;
        let payload = compact_json(&deck(element.clone()))?;
        let loaded = page.evaluate(&format!("!!window.bento.loadDoc({})", json!(payload)))?;
        check(results, loaded == true, "loadDoc accepts it");
        let observed = select_table(&mut page)?;
        let found = errors(&mut page);
        verdict(results, "loadDoc", &observed, &found);
        page.command("Page.close", json!({}))?;
    }
    // 3. Replace from JSON, through the dialog
    {
        let file = fixture.write(&deck(table(json!({"style": given.clone()}))))?;
        let mut page = arrive(browser, &file)?;
        let opened = click_selector(&mut page, ".ed-logo")?;
        let clicked =
            opened && click_selector(&mut page, ".ed-file-menu [data-cmd=\"replace-json\"]")?;
        check(
            results,
            clicked,
            "Replace from JSON dialog opens from the File menu",
        );
        let payload = compact_json(&deck(element.clone()))?;
        let filled = page.evaluate(&format!(
            "(()=>{{const s=document.querySelector('.ed-about-json');if(!s)return false;s.value={};s.dispatchEvent(new Event('input',{{bubbles:true}}));return true}})()",
            json!(payload)
        ))?;
        check(
            results,
            filled == true,
            "Replace from JSON textarea accepts the document",
        );
        let submitted = click_selector(&mut page, ".ed-about .ed-btn-primary")?;
        check(
            results,
            submitted,
            "Replace from JSON submit button is pressed",
        );
        thread::sleep(Duration::from_millis(400));
        page.evaluate("document.querySelector('.ed-about-overlay')?.remove()")?;
        let observed = select_table(&mut page)?;
        let found = errors(&mut page);
        verdict(results, "Replace from JSON", &observed, &found);
        page.command("Page.close", json!({}))?;
    }
    Ok(())
}

pub fn handles(command: &str) -> bool {
    command == "test-slides-table-nostyle-browser"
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
    let mut fixture = Fixture::new(&shell)?;
    let mut results = Vec::new();
    let given: Value = serde_json::from_str(GIVEN).map_err(invalid)?;
    for (name, extra) in [
        ("no style", json!({})),
        ("style: null", json!({"style": null})),
        ("style: a string", json!({"style": "boxed"})),
    ] {
        scenario(&browser, &mut fixture, name, table(extra), &mut results)?;
    }
    println!("\na style that was given is kept\n");
    {
        let file = fixture.write(&deck(table(json!({"style": given.clone()}))))?;
        let mut page = arrive(&browser, &file)?;
        let observed = select_table(&mut page)?;
        let found = errors(&mut page);
        check(
            &mut results,
            found.is_empty() && observed["panel"] == true && observed["style"] == given,
            format!("the given style is untouched ({})", observed["style"]),
        );
        page.command("Page.close", json!({}))?;
    }
    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let failed = results.len() - passed;
    if machine {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "command":"test-slides-table-nostyle-browser",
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
            "{failed} slides table-nostyle browser checks failed"
        )));
    }
    println!("slides table: missing or non-object style is filled on every load path");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_table_nostyle_pins_the_complete_original() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(handles("test-slides-table-nostyle-browser"));
        assert!(!handles("test-slides-sidebar-click-browser"));
        assert_eq!(normalized_hash(&root.join(SOURCE)).unwrap(), PIN);
        assert_eq!(CLOSE, concat!("</scr", "ipt>"));
        let given: Value = serde_json::from_str(GIVEN).unwrap();
        let with_style = table(json!({"style": given.clone()}));
        assert_eq!(with_style["style"], given);
        assert!(compact_json(&deck(with_style))
            .unwrap()
            .contains("\"borderWidth\":3"));
    }
}
