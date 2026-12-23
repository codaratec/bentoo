// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides Reveal preview-overlay rig.
//! The original wrapper is pinned; real mouse clicks, DOM/frame reads and
//! blocked HTTP(S) egress come from Rust/CDP, without Playwright or a JS host.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path, thread, time::Duration};

const SOURCE: &str = "scripts/test-slides-reveal-preview-browser.mjs";
const PIN: &str = "a6cff7bead0da38d65190fff06cb8edb77cf4d0c0777de77a654514b3e0660dd";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
const OPEN: &str = "<script type=\"application/bento+json\" id=\"bento-doc\">";
const CLOSE: &str = concat!("</scr", "ipt>");
const J: &str = "javascript:parent.__pwned=1";
const PAYLOADS: &[(&str, &str)] = &[
    ("data-preview-link", J),
    ("data-preview-link", "about:blank#frame"),
    ("data-preview-image", "https://egress.invalid/img.png"),
    ("data-preview-video", "https://egress.invalid/v.mp4"),
    ("data-background-iframe", "https://egress.invalid/bg"),
];
const SEL: &str =
    "[data-preview-link],[data-preview-image],[data-preview-video],[data-background-iframe]";
const READY: &str = "!!window.bento?.doc && !!document.querySelector('.ed-topbar')";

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
            "slides reveal-preview original source changed; review its complete body before updating the pin",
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

fn svg_for((attribute, value): (&str, &str)) -> String {
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 100 100\"><g {attribute}=\"{value}\"><rect width=\"100\" height=\"100\" fill=\"red\"/></g></svg>"
    )
}

fn els(prefix: &str) -> Vec<Value> {
    PAYLOADS
        .iter()
        .enumerate()
        .map(|(i, payload)| {
            json!({"id":format!("{prefix}{i}"),"type":"svg","x":20+i*250,"y":100,
                   "w":220,"h":220,"rotation":0,"opacity":1,"markup":svg_for(*payload)})
        })
        .collect()
}

fn blank(id: &str) -> Value {
    json!({"format":"bento/slides","version":1,"docId":id,"title":"b","size":{"width":1280,"height":720},
           "slides":[{"id":"s0","background":"#fff","transition":"none","notes":"","elements":[]}]})
}

fn deck(id: &str) -> Value {
    let mut doc = blank(id);
    doc["slides"] =
        json!([{"id":"s1","background":"#fff","transition":"none","notes":"","elements":els("e")}]);
    doc
}

fn write(dir: &Path, shell: &str, name: &str, doc: &Value) -> io::Result<String> {
    let at = shell
        .find(OPEN)
        .ok_or_else(|| invalid("packaged shell has no #bento-doc open tag"))?
        + OPEN.len();
    let close_at = shell[at..]
        .find(CLOSE)
        .map(|position| at + position)
        .ok_or_else(|| invalid("packaged shell has no #bento-doc close tag"))?;
    let payload = serde_json::to_string(doc)
        .map_err(invalid)?
        .replace('<', "\\u003c");
    let file = dir.join(name);
    fs::write(
        &file,
        format!("{}{}{}", &shell[..at], payload, &shell[close_at..]),
    )?;
    reqwest::Url::from_file_path(&file)
        .map(|url| url.to_string())
        .map_err(|_| invalid("invalid temporary deck path"))
}

fn init_script() -> io::Result<String> {
    let payloads = serde_json::to_string(PAYLOADS).map_err(invalid)?;
    Ok(format!(
        "(()=>{{try{{localStorage.setItem('bento-slideshow-started','1')}}catch{{}};window.__pre={{seen:0,hostile:0,planted:0}};const payloads={payloads};const sel={sel};new MutationObserver((muts)=>{{for(const m of muts)for(const n of m.addedNodes){{if(n.nodeType!==1)continue;for(const g of [n,...(n.querySelectorAll?.('svg g')||[])]){{if(!g.matches?.('svg g')||!g.closest('.reveal .slides')||!g.querySelector(':scope > rect')||g.__planted)continue;g.__planted=1;window.__pre.seen++;if(g.matches(sel))window.__pre.hostile++;const [a,v]=payloads[window.__pre.planted++%payloads.length];g.setAttribute(a,v)}}}}}}).observe(document,{{childList:true,subtree:true}});return true}})()",
        sel = json!(SEL)
    ))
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

fn click_menu_item(page: &mut Page, container: &str, label: &str) -> io::Result<bool> {
    let point = page.evaluate(&format!(
        "(()=>{{const b=[...document.querySelectorAll({})].find((e)=>e.textContent.trim()==={});if(!b)return null;const r=b.getBoundingClientRect();return {{x:r.x+r.width/2,y:r.y+r.height/2}}}})()",
        json!(format!("{container} *")),
        json!(label)
    ))?;
    let Some(x) = point["x"].as_f64() else {
        return Ok(false);
    };
    click_xy(page, x, point["y"].as_f64().unwrap_or(0.0))?;
    thread::sleep(Duration::from_millis(250));
    Ok(true)
}

fn check(results: &mut Vec<(bool, String)>, condition: bool, message: impl Into<String>) {
    let message = message.into();
    println!("  {}    {}", if condition { "ok" } else { "FAIL" }, message);
    results.push((condition, message));
}

fn scenario<F>(
    browser: &Browser,
    init: &str,
    label: &str,
    prepare: F,
    results: &mut Vec<(bool, String)>,
) -> io::Result<()>
where
    F: FnOnce(&mut Page, &mut Vec<(bool, String)>) -> io::Result<()>,
{
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Page.bringToFront", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command(
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source":init}),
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
    prepare(&mut page, results)?;
    click_selector(&mut page, ".ed-present-pill .ed-pill-caret")?;
    click_menu_item(
        &mut page,
        ".ed-present-pill .ed-menu",
        "Present in this tab",
    )?;
    page.wait("!!document.querySelector('.reveal .slides section.present [data-el-id]')")?;
    thread::sleep(Duration::from_millis(800));
    page.evaluate(
        "(()=>{window.__hits=0;document.addEventListener('click',(e)=>{if(e.target.closest?.('.reveal .slides [data-el-id]'))window.__hits++},true);return true})()",
    )?;
    let pre = page.evaluate("window.__pre")?;
    let seen = pre["seen"].as_i64().unwrap_or(0);
    let hostile = pre["hostile"].as_i64().unwrap_or(0);
    check(
        results,
        seen >= 1 && hostile == 0,
        format!(
            "{label}: LAYER 2, the sanitizer stripped every trigger attribute on render ({hostile} of {seen} shapes carried one)"
        ),
    );
    let planted = page.evaluate(&format!(
        "(()=>[window.__pre.planted,document.querySelectorAll('.reveal .slides '+{}).length])()",
        json!(SEL)
    ))?;
    let total = planted[0].as_i64().unwrap_or(0);
    let matching = planted[1].as_i64().unwrap_or(0);
    check(
        results,
        total >= PAYLOADS.len() as i64 && matching == total,
        format!(
            "{label}: CONTROL, {total} planted attributes are in the rendered slide ({matching} match the trigger selector)"
        ),
    );
    let rects = page.evaluate(
        "[...document.querySelectorAll('.reveal .slides section.present [data-el-id] rect')].map((r)=>{const b=r.getBoundingClientRect();return {x:b.x+b.width/2,y:b.y+b.height/2}})",
    )?;
    let points = rects.as_array().map(Vec::as_slice).unwrap_or(&[]);
    check(
        results,
        points.len() >= PAYLOADS.len() && points.len() % PAYLOADS.len() == 0,
        format!("{label}: {} shapes to click", points.len()),
    );
    for point in points {
        click_xy(
            &mut page,
            point["x"].as_f64().unwrap_or(0.0),
            point["y"].as_f64().unwrap_or(0.0),
        )?;
        thread::sleep(Duration::from_millis(250));
    }
    let hits = page.evaluate("window.__hits")?.as_i64().unwrap_or(-1);
    check(
        results,
        hits == points.len() as i64,
        format!(
            "{label}: CONTROL, all {} clicks reached a shape ({hits})",
            points.len()
        ),
    );
    let state = page.evaluate(
        "({pwned:!!window.__pwned,frames:document.querySelectorAll('iframe').length,overlay:document.querySelectorAll('.r-overlay').length})",
    )?;
    let events = page.take_events();
    let egress: Vec<String> = events
        .iter()
        .filter(|event| event["method"] == "Fetch.requestPaused")
        .filter_map(|event| event["params"]["request"]["url"].as_str().map(String::from))
        .filter(|url| url.contains("egress.invalid"))
        .collect();
    let errs: Vec<String> = events
        .iter()
        .filter(|event| event["method"] == "Runtime.exceptionThrown")
        .map(|event| event["params"]["exceptionDetails"].to_string())
        .collect();
    check(
        results,
        state["pwned"] != true,
        format!("{label}: no script ran"),
    );
    check(
        results,
        state["frames"] == 0 && state["overlay"] == 0,
        format!(
            "{label}: no frame or overlay opened (frames {}, overlays {})",
            state["frames"], state["overlay"]
        ),
    );
    check(
        results,
        egress.is_empty(),
        format!(
            "{label}: nothing fetched {}",
            serde_json::to_string(&egress).map_err(invalid)?
        ),
    );
    check(
        results,
        errs.is_empty(),
        format!("{label}: no page errors {}", errs.join("|")),
    );
    page.command("Page.close", json!({}))?;
    Ok(())
}

pub fn handles(command: &str) -> bool {
    command == "test-slides-reveal-preview-browser"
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
    let init = init_script()?;
    let dir = std::env::temp_dir().join(format!("reveal-preview-{}", std::process::id()));
    fs::create_dir_all(&dir)?;
    let browser = Browser::launch()?;
    let mut results = Vec::new();

    scenario(
        &browser,
        &init,
        "file boot",
        |page, _| {
            let url = write(&dir, &shell_html, "boot.bento.html", &deck("rp-boot"))?;
            page.command("Page.navigate", json!({"url":url}))?;
            page.wait(READY)
        },
        &mut results,
    )?;

    scenario(
        &browser,
        &init,
        "window.bento.loadDoc",
        |page, results| {
            let url = write(&dir, &shell_html, "blank1.bento.html", &blank("rp-blank1"))?;
            page.command("Page.navigate", json!({"url":url}))?;
            page.wait(READY)?;
            let accepted = page.evaluate(&format!(
                "!!window.bento.loadDoc({})",
                json!(serde_json::to_string(&deck("rp-load")).map_err(invalid)?)
            ))?;
            check(results, accepted == true, "loadDoc accepted the deck");
            Ok(())
        },
        &mut results,
    )?;

    scenario(
        &browser,
        &init,
        "bento clip paste (slides, then elements)",
        |page, results| {
            let url = write(&dir, &shell_html, "blank2.bento.html", &blank("rp-blank2"))?;
            page.command("Page.navigate", json!({"url":url}))?;
            page.wait(READY)?;
            let doc = deck("x");
            let clips = [
                json!({"__bento":"clip","kind":"slides","slides":doc["slides"]}),
                json!({"__bento":"clip","kind":"elements","elements":els("c")}),
            ];
            for clip in clips {
                page.evaluate(&format!(
                    "(()=>{{const dt=new DataTransfer();dt.setData('text/plain',{});document.dispatchEvent(new ClipboardEvent('paste',{{clipboardData:dt,bubbles:true,cancelable:true}}));return true}})()",
                    json!(serde_json::to_string(&clip).map_err(invalid)?)
                ))?;
                thread::sleep(Duration::from_millis(500));
            }
            let counts = page
                .evaluate("window.bento.doc.slides.map((s)=>s.elements.length).join('/')")?
                .as_str()
                .unwrap_or("")
                .to_string();
            check(
                results,
                counts.chars().any(|c| c.is_ascii_digit() && c != '0'),
                format!("clip pastes landed ({counts})"),
            );
            let clicked = page.evaluate(
                "(()=>{const i=window.bento.doc.slides.findIndex((s)=>s.elements.length>=5);const t=document.querySelectorAll('.ed-sidebar .ed-thumb')[i];if(!t)return false;t.click();return true})()",
            )?;
            if clicked != true {
                return Err(invalid("no pasted slide thumbnail to select"));
            }
            thread::sleep(Duration::from_millis(300));
            Ok(())
        },
        &mut results,
    )?;

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let failed = results.len() - passed;
    if machine {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "command":"test-slides-reveal-preview-browser",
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
    println!("{passed}/{} checks passed", results.len());
    if failed > 0 {
        return Err(invalid(format!(
            "{failed} slides reveal-preview browser checks failed"
        )));
    }
    println!("slides Reveal: hostile preview attributes never open a frame or run script");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_reveal_preview_pins_the_complete_original() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(handles("test-slides-reveal-preview-browser"));
        assert!(!handles("test-slides-swatch-egress-browser"));
        assert_eq!(normalized_hash(&root.join(SOURCE)).unwrap(), PIN);
        assert_eq!(PAYLOADS.len(), 5);
        assert_eq!(CLOSE, concat!("</scr", "ipt>"));
    }
}
