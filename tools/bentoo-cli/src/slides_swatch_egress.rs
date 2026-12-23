// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides colour-swatch egress rig.
//! The original wrapper is pinned; Rust-owned Fetch routes serve the offline
//! deck and log every payload-origin request, with no Playwright or JS host.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    fs, io,
    path::Path,
    thread,
    time::{Duration, Instant},
};

const SOURCE: &str = "scripts/test-slides-swatch-egress-browser.mjs";
const PIN: &str = "f131a8e2943660d06360535687a92d6f42d2919a696b81d4b2ac17840cbc9df5";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
const OPEN: &str = "<script type=\"application/bento+json\" id=\"bento-doc\">";
const CLOSE: &str = concat!("</scr", "ipt>");
// Original routes http://h.t; CDP fulfills https://h.t from Rust so an
// https://deck.test/ page does not silently drop the passive mixed content.
const O: &str = "https://h.t";
const DECK: &str = "https://deck.test/";
const BOOT: &str = "!!window.bento?.doc && !!document.querySelector('.ed-topbar')";
const INIT: &str = "(()=>{try{localStorage.setItem('bento-slideshow-started','1');localStorage.setItem('bento-offline','on')}catch{};return true})()";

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
            "slides swatch-egress original source changed; review its complete body before updating the pin",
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

fn rect(id: &str, x: i64, fill: &str) -> Value {
    json!({"id":id,"type":"shape","shape":"rect","x":x,"y":100,"w":200,"h":150,
           "rotation":0,"opacity":1,"fill":fill,"stroke":"#000000","strokeWidth":0})
}

fn theme() -> Value {
    json!({"background":"#ffffff","color":"#111111","accent":"#2f6df6","fontFamily":"system-ui",
           "tokens":{"set":{"ink":{"type":"color","values":{"default":"#123456"}}}}})
}

fn write_deck(dir: &Path, shell: &str, name: &str, doc: &Value) -> io::Result<Vec<u8>> {
    let at = shell
        .find(OPEN)
        .ok_or_else(|| invalid("packaged shell has no #bento-doc block"))?
        + OPEN.len();
    let close_at = shell[at..]
        .find(CLOSE)
        .map(|position| at + position)
        .ok_or_else(|| invalid("packaged shell has no closing #bento-doc boundary"))?;
    let json_text = serde_json::to_string(doc)
        .map_err(invalid)?
        .replace('<', "\\u003c");
    let html = format!("{}{}{}", &shell[..at], json_text, &shell[close_at..]);
    let path = dir.join(name);
    fs::write(&path, html.as_bytes())?;
    Ok(html.into_bytes())
}

fn arrive(browser: &Browser, name: &str, html: &[u8]) -> io::Result<Page> {
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Page.bringToFront", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command(
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source":INIT}),
    )?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1440,"height":900,"deviceScaleFactor":1,"mobile":false}),
    )?;
    page.set_mock_routes(vec![
        (format!("{O}/"), 200, "image/png".into(), vec![]),
        (
            format!("{DECK}{name}"),
            200,
            "text/html".into(),
            html.to_vec(),
        ),
    ])?;
    page.command("Page.navigate", json!({"url":format!("{DECK}{name}")}))?;
    page.wait(BOOT)?;
    thread::sleep(Duration::from_millis(400));
    Ok(page)
}

fn click_selector(page: &mut Page, selector: &str) -> io::Result<bool> {
    let point = page.evaluate(&format!(
        "(()=>{{const e=document.querySelector({});if(!e)return null;const r=e.getBoundingClientRect();return {{x:r.x+r.width/2,y:r.y+r.height/2}}}})()",
        json!(selector)
    ))?;
    let Some(x) = point["x"].as_f64() else {
        return Ok(false);
    };
    for (kind, buttons) in [("mouseMoved", 0), ("mousePressed", 1), ("mouseReleased", 0)] {
        page.command(
            "Input.dispatchMouseEvent",
            json!({
                "type":kind,"x":x,"y":point["y"].as_f64().unwrap_or(0.0),
                "button":if kind == "mouseMoved" { "none" } else { "left" },
                "buttons":buttons,"clickCount":1,"pointerType":"mouse"
            }),
        )?;
    }
    thread::sleep(Duration::from_millis(300));
    Ok(true)
}

fn control(page: &mut Page) -> io::Result<()> {
    page.evaluate(&format!(
        "(()=>{{const d=document.createElement('div');d.style.cssText=`width:20px;height:20px;background-image:url({}/CONTROL)`;document.body.appendChild(d);d.getBoundingClientRect()}})()",
        O
    ))?;
    thread::sleep(Duration::from_millis(400));
    Ok(())
}

fn hits(page: &mut Page, into: &mut BTreeSet<String>) {
    for url in page.take_mock_log() {
        if let Some(path) = url.strip_prefix(&format!("{O}/")) {
            into.insert(path.to_string());
        }
    }
}

fn check(results: &mut Vec<(bool, String)>, condition: bool, message: impl Into<String>) {
    let message = message.into();
    println!("  {}    {}", if condition { "ok" } else { "FAIL" }, message);
    results.push((condition, message));
}

fn report(results: &mut Vec<(bool, String)>, label: &str, found: &BTreeSet<String>) {
    check(
        results,
        found.contains("CONTROL"),
        format!(
            "{label}: positive control — a raw url() on this page IS fetched ({})",
            found.iter().cloned().collect::<Vec<_>>().join(", ")
        ),
    );
    let leaked: Vec<&str> = found
        .iter()
        .map(String::as_str)
        .filter(|item| *item != "CONTROL")
        .collect();
    check(
        results,
        leaked.is_empty(),
        format!(
            "{label}: no document colour fetched anything{}",
            if leaked.is_empty() {
                String::new()
            } else {
                format!(" — {}", leaked.join(", "))
            }
        ),
    );
}

pub fn handles(command: &str) -> bool {
    command == "test-slides-swatch-egress-browser"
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
    let shell_html = fs::read_to_string(&shell)?;
    let dir = std::env::temp_dir().join(format!("bento-swatch-{}", std::process::id()));
    fs::create_dir_all(&dir)?;
    let browser = Browser::launch()?;
    let mut results = Vec::new();

    println!("\nthe Morph with picker\n");
    {
        let doc = json!({
            "format":"bento/slides","version":1,"docId":"swatch-morph","title":"m",
            "size":{"width":1280,"height":720},"theme":theme(),
            "slides":[
                {"id":"s1","background":"#ffffff","transition":"none","notes":"",
                 "elements":[rect("bad",100,&format!("url({O}/morph-hint)")),rect("good",400,"#00aa00")]},
                {"id":"s2","background":"#ffffff","transition":"morph","notes":"",
                 "elements":[rect("me",100,"#ff0000")]}
            ]
        });
        let html = write_deck(&dir, &shell_html, "morph.bento.html", &doc)?;
        let mut page = arrive(&browser, "morph.bento.html", &html)?;
        control(&mut page)?;
        let second = page.evaluate(
            "(()=>{const t=document.querySelectorAll('.ed-sidebar .ed-thumb')[1];if(!t)return false;t.click();return true})()",
        )?;
        if second != true {
            return Err(invalid("second slide thumbnail is missing"));
        }
        thread::sleep(Duration::from_millis(400));
        click_selector(&mut page, ".ed-stage-scale [data-el-id=\"me\"]")?;
        page.evaluate("document.querySelector('.ed-morph-pick-btn')?.click()")?;
        thread::sleep(Duration::from_millis(600));
        let swatches = page.evaluate(
            "[...document.querySelectorAll('.ed-morph-pick .ed-morph-hint')].map((h)=>getComputedStyle(h).backgroundColor)",
        )?;
        let list: Vec<&str> = swatches
            .as_array()
            .map(|a| a.iter().filter_map(|v| v.as_str()).collect())
            .unwrap_or_default();
        check(
            &mut results,
            list.len() == 2 && list.contains(&"rgb(0, 170, 0)"),
            format!(
                "the picker drew both candidates' swatches, the plain one in its colour ({})",
                list.join(" / ")
            ),
        );
        let mut found = BTreeSet::new();
        hits(&mut page, &mut found);
        page.command("Page.close", json!({}))?;
        report(&mut results, "Morph with picker", &found);
    }

    println!("\nthe colour popover's Tokens list, after a collaborator's edit\n");
    {
        let doc = json!({
            "format":"bento/slides","version":1,"docId":"swatch-tokens","title":"t",
            "size":{"width":1280,"height":720},"theme":theme(),
            "slides":[{"id":"s1","background":"#ffffff","transition":"none","notes":"",
                       "elements":[rect("z",100,"#aabbcc")]}]
        });
        let html = write_deck(&dir, &shell_html, "tokens.bento.html", &doc)?;
        let mut a = arrive(&browser, "tokens.bento.html", &html)?;
        thread::sleep(Duration::from_millis(100));
        let mut b = arrive(&browser, "tokens.bento.html", &html)?;
        thread::sleep(Duration::from_millis(300));
        control(&mut a)?;
        b.evaluate(&format!(
            "(()=>{{window.bento.doc.theme.tokens.set.brand={{type:'color',values:{{default:`url({O}/token-chip)`}}}};window.bento.sync.flush();return true}})()"
        ))?;
        let until = Instant::now() + Duration::from_secs(5);
        let mut arrived = false;
        while Instant::now() < until {
            if a.evaluate("!!window.bento.doc.theme.tokens?.set?.brand")? == true {
                arrived = true;
                break;
            }
            thread::sleep(Duration::from_millis(100));
        }
        check(
            &mut results,
            arrived,
            "the collaborator's token reached this tab as written",
        );
        click_selector(&mut a, ".ed-stage-scale [data-el-id=\"z\"]")?;
        a.evaluate("document.querySelector('.ed-props [data-paint]')?.click()")?;
        thread::sleep(Duration::from_millis(400));
        a.evaluate("document.querySelector('.ed-cpop-kinds [data-kind=\"tokens\"]')?.click()")?;
        thread::sleep(Duration::from_millis(600));
        let chips = a.evaluate(
            "[...document.querySelectorAll('.ed-cpop-tokens .ed-swatch')].map((c)=>getComputedStyle(c).backgroundColor)",
        )?;
        let list: Vec<&str> = chips
            .as_array()
            .map(|arr| arr.iter().filter_map(|v| v.as_str()).collect())
            .unwrap_or_default();
        check(
            &mut results,
            list.len() == 2 && list.contains(&"rgb(18, 52, 86)"),
            format!(
                "the Tokens list drew both chips, the plain token in its colour ({})",
                list.join(" / ")
            ),
        );
        let mut found = BTreeSet::new();
        hits(&mut a, &mut found);
        hits(&mut b, &mut found);
        a.command("Page.close", json!({}))?;
        b.command("Page.close", json!({}))?;
        report(&mut results, "Tokens list after a peer's edit", &found);
    }

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let failed = results.len() - passed;
    if machine {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "command":"test-slides-swatch-egress-browser",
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
            "{failed} slides swatch-egress browser checks failed"
        )));
    }
    println!("slides swatches: Morph picker and Tokens chips gate document colours without egress");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_swatch_egress_pins_the_complete_original() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(handles("test-slides-swatch-egress-browser"));
        assert!(!handles("test-slides-reveal-preview-browser"));
        assert_eq!(normalized_hash(&root.join(SOURCE)).unwrap(), PIN);
        assert_eq!(
            OPEN,
            "<script type=\"application/bento+json\" id=\"bento-doc\">"
        );
        assert_eq!(CLOSE, concat!("</scr", "ipt>"));
    }
}
