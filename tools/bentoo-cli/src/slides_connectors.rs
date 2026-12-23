// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides connector-routing browser rig.
//! The original wrapper is pinned; every saved deck, loadDoc and check comes
//! from Rust/CDP, without Playwright or a JavaScript host process.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path, thread, time::Duration};

const SOURCE: &str = "scripts/test-slides-connectors-browser.mjs";
const PIN: &str = "9ced8151ef27bd7d64bbfcc8348b15fd0731d4621fe3c5ba86a2272e9ced395f";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
const OPEN: &str = "<script type=\"application/bento+json\" id=\"bento-doc\">";
const CLOSE: &str = concat!("</scr", "ipt>");
const BOOT: &str = "!!window.bento?.doc && !!document.querySelector('.ed-logo')";
const THUMBS: &str =
    "!!window.bento?.doc && !!document.querySelector('.ed-sidebar .ed-thumb[data-index=\"1\"]')";
const STATE: &str = r#"(()=>({conn:window.bento.doc.slides[1].elements.find((e)=>e.id==='conn'),current:!!document.querySelector('.ed-stage-scale [data-el-id="A"]')&&!document.querySelector('.ed-stage-scale [data-el-id="B"]'),dirty:!!document.querySelector('.ed-dirty.on')}))()"#;
const THUMB: &str = r#"(()=>{const t=document.querySelector('.ed-sidebar .ed-thumb[data-index="1"] [data-el-id="conn"]');return t?{left:parseFloat(t.style.left),width:parseFloat(t.style.width)}:null})()"#;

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
            "slides connectors original source changed; review its complete body before updating the pin",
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

fn box_el(id: &str, x: i64) -> Value {
    json!({"id":id,"type":"shape","shape":"rect","x":x,"y":300,"w":200,"h":100,"rotation":0,"opacity":1,"fill":"#5E7699"})
}

fn stale_deck(base: &Value) -> Value {
    let mut deck = base.clone();
    deck["slides"] = json!([
        {"id":"s1","background":"#ffffff","elements":[box_el("A", 100)]},
        {"id":"s2","background":"#ffffff","elements":[
            box_el("A", 100), box_el("B", 800),
            {"id":"conn","type":"shape","shape":"line","x":20,"y":20,"w":40,"h":2,
             "rotation":0,"opacity":1,"fill":"#1E2A3A","strokeWidth":3,
             "from":{"el":"A"},"to":{"el":"B"}}
        ]}
    ]);
    deck
}

fn ends(el: &Value) -> Option<((f64, f64), (f64, f64))> {
    let x = el["x"].as_f64()?;
    let y = el["y"].as_f64()?;
    let w = el["w"].as_f64()?;
    let h = el["h"].as_f64()?;
    let rotation = el["rotation"].as_f64().unwrap_or(0.0);
    let angle = rotation * std::f64::consts::PI / 180.0;
    let cx = x + w / 2.0;
    let cy = y + h / 2.0;
    let dx = angle.cos() * w / 2.0;
    let dy = angle.sin() * w / 2.0;
    Some(((cx - dx, cy - dy), (cx + dx, cy + dy)))
}

fn routed(el: &Value) -> bool {
    ends(el).is_some_and(|((ax, ay), (bx, by))| {
        (ax - 300.0).abs() < 1.5
            && (ay - 350.0).abs() < 1.5
            && (bx - 800.0).abs() < 1.5
            && (by - 350.0).abs() < 1.5
    })
}

fn arrive(browser: &Browser, url: &str) -> io::Result<Page> {
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Page.bringToFront", json!({}))?;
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
    page.command("Page.navigate", json!({"url":url}))?;
    page.wait(BOOT)?;
    Ok(page)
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
    command == "test-slides-connectors-browser"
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
    let shell_url = reqwest::Url::from_file_path(&shell)
        .map_err(|_| invalid("invalid packaged shell path"))?
        .to_string();
    let shell_source = fs::read_to_string(&shell)?;
    let at = shell_source
        .find(OPEN)
        .ok_or_else(|| invalid("packaged shell has no #bento-doc open tag"))?
        + OPEN.len();
    let close_at = shell_source
        .find(CLOSE)
        .filter(|position| *position >= at)
        .ok_or_else(|| invalid("packaged shell has no #bento-doc close tag"))?;

    let browser = Browser::launch()?;
    let mut results = Vec::new();
    let mut page = arrive(&browser, &shell_url)?;
    let base = page.evaluate("JSON.parse(JSON.stringify(window.bento.doc))")?;
    let stale = stale_deck(&base);
    let payload = serde_json::to_string(&stale)
        .map_err(invalid)?
        .replace('<', "\\u003c");
    let dir = std::env::temp_dir().join(format!("bento-493-{}", std::process::id()));
    fs::create_dir_all(&dir)?;
    let file = dir.join("stale-connectors.bento.html");
    fs::write(
        &file,
        format!(
            "{}{}{}",
            &shell_source[..at],
            payload,
            &shell_source[close_at..]
        ),
    )?;
    let file_url = reqwest::Url::from_file_path(&file)
        .map_err(|_| invalid("invalid temporary deck path"))?
        .to_string();

    println!("\na deck saved with stale connector endpoints\n");
    page.command("Page.navigate", json!({"url":file_url}))?;
    page.wait(THUMBS)?;
    thread::sleep(Duration::from_millis(600));
    let state = page.evaluate(STATE)?;
    check(
        &mut results,
        state["current"] == true,
        "slide 1 is the one on screen",
    );
    let conn = &state["conn"];
    let endpoints = ends(conn)
        .map(|((ax, ay), (bx, by))| format!("{:.0},{:.0} → {:.0},{:.0}", ax, ay, bx, by))
        .unwrap_or_else(|| "missing".into());
    check(
        &mut results,
        routed(conn),
        format!("slide 2's connector opens on A's and B's borders ({endpoints})"),
    );
    let thumb = page.evaluate(THUMB)?;
    let want_x = conn["x"].as_f64().unwrap_or(-1.0);
    let want_w = conn["w"].as_f64().unwrap_or(-1.0);
    let matches = thumb["left"]
        .as_f64()
        .is_some_and(|left| (left - want_x).abs() < 0.5)
        && thumb["width"]
            .as_f64()
            .is_some_and(|width| (width - want_w).abs() < 0.5);
    check(
        &mut results,
        matches,
        format!(
            "slide 2's thumbnail draws it there (left {}, width {})",
            thumb["left"], thumb["width"]
        ),
    );
    check(
        &mut results,
        state["dirty"] != true,
        "opening it is not an edit — the deck is not dirty",
    );
    page.evaluate("!!window.bento.undo()")?;
    thread::sleep(Duration::from_millis(200));
    let after_undo =
        page.evaluate("window.bento.doc.slides[1].elements.find((e)=>e.id==='conn')")?;
    check(
        &mut results,
        routed(&after_undo),
        "⌘Z does not bring the stale endpoints back (routing made no undo step)",
    );

    println!("\na deck put in with loadDoc\n");
    page.command("Page.navigate", json!({"url":shell_url}))?;
    page.wait(BOOT)?;
    let loaded = page.evaluate(&format!(
        "!!window.bento.loadDoc({})",
        json!(serde_json::to_string(&stale).map_err(invalid)?)
    ))?;
    check(
        &mut results,
        loaded == true,
        "loadDoc accepts the stale connector deck",
    );
    thread::sleep(Duration::from_millis(400));
    let via_load = page.evaluate("window.bento.doc.slides[1].elements.find((e)=>e.id==='conn')")?;
    check(
        &mut results,
        routed(&via_load),
        "slide 2 — not the slide on screen — is routed after loadDoc",
    );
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
    let _ = fs::remove_dir_all(&dir);

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let failed = results.len() - passed;
    if machine {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "command":"test-slides-connectors-browser",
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
            "{failed} slides connectors browser checks failed"
        )));
    }
    println!("slides connectors: stale endpoints route on every slide, silently, on file boot and loadDoc");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_connectors_pins_the_complete_original() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(handles("test-slides-connectors-browser"));
        assert!(!handles("test-slides-font-weight-browser"));
        assert_eq!(normalized_hash(&root.join(SOURCE)).unwrap(), PIN);
        assert_eq!(CLOSE, concat!("</scr", "ipt>"));
        let stale = stale_deck(&json!({"docId":"x"}));
        assert_eq!(stale["slides"].as_array().unwrap().len(), 2);
        assert!(routed(&json!({"x":300,"y":350,"w":500,"h":0,"rotation":0})));
    }
}
