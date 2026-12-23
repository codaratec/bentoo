// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides sidebar-click browser rig.
//! The original wrapper is pinned; every thumb geometry and click comes from
//! Rust/CDP, without Playwright or a JavaScript host process.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path, thread, time::Duration};

const SOURCE: &str = "scripts/test-slides-sidebar-click-browser.mjs";
const PIN: &str = "d1b4014f9c8b523d021ac4794f3dd7b0db93b3ad5fc26b926fcfb4ae2192fb0f";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
const OPEN: &str = "<script type=\"application/bento+json\" id=\"bento-doc\">";
const CLOSE: &str = concat!("</scr", "ipt>");
const SEED: &str = "try{localStorage.setItem('bento-slideshow-started','1')}catch(e){}";
const BOOT: &str = "!!window.bento?.doc && !!document.querySelector('.ed-sidebar .ed-thumb')";
const GEOM: &str = r#"(i)=>{const sb=document.querySelector('.ed-sidebar'),sr=sb.getBoundingClientRect();const r=sb.querySelector(`.ed-thumb[data-index="${i}"]`).getBoundingClientRect();return {scroll:Math.round(sb.scrollTop),top:Math.round(r.top),bottom:Math.round(r.bottom),visTop:Math.round(sr.top),visBottom:Math.round(sr.top+sb.clientHeight)}}"#;
const UNDER: &str = r#"([x,y])=>{const t=document.elementFromPoint(x,y)?.closest('.ed-thumb');return t?window.bento.doc.slides[Number(t.dataset.index)]?.id:null}"#;
const CENTRED: &str = r#"(i)=>{const sb=document.querySelector('.ed-sidebar'),sr=sb.getBoundingClientRect();const r=sb.querySelector(`.ed-thumb[data-index="${i}"]`).getBoundingClientRect();return Math.max(0,Math.round(sb.scrollTop+r.top-sr.top-(sb.clientHeight-r.height)/2))}"#;
const STRADDLING: &str = r#"(()=>{const sb=document.querySelector('.ed-sidebar'),bot=sb.getBoundingClientRect().top+sb.clientHeight;for(let y=0;y<=200;y+=10){sb.scrollTop=y;const t=[...sb.querySelectorAll('.ed-thumb')].find((n)=>{const r=n.getBoundingClientRect();return r.top<bot-20&&r.bottom>bot+10});if(t)return window.bento.doc.slides[Number(t.dataset.index)].id}return null})()"#;
const ACTIVE: &str = r#"(()=>window.bento.doc.slides[[...document.querySelectorAll('.ed-sidebar .ed-thumb')].findIndex((n)=>n.classList.contains('active'))]?.id)()"#;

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
            "slides sidebar-click original source changed; review its complete body before updating the pin",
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

fn make_slides() -> Vec<Value> {
    fn add(slides: &mut Vec<Value>, id: &str, extra: Value) {
        let mut slide = json!({
            "id": id, "background": "#ffffff", "transition": "none", "notes": "",
            "elements": [{"id": format!("t-{id}"), "type": "text", "x": 100, "y": 100, "w": 800, "h": 120, "html": format!("<p>{id}</p>")}]
        });
        if let (Some(object), Some(extra)) = (slide.as_object_mut(), extra.as_object()) {
            for (key, value) in extra {
                object.insert(key.clone(), value.clone());
            }
        }
        slides.push(slide);
    }
    let mut slides = Vec::new();
    for n in 1..=13 {
        let id = format!("s{n:02}");
        let extra = if n == 4 || n == 11 {
            json!({"hidden": true})
        } else {
            json!({})
        };
        add(&mut slides, &id, extra);
        if n == 6 {
            add(&mut slides, "s06a", json!({"stateOf": "s06"}));
            add(&mut slides, "s06b", json!({"stateOf": "s06"}));
        }
        if n == 13 {
            add(&mut slides, "s13a", json!({"stateOf": "s13"}));
        }
    }
    add(&mut slides, "s14", json!({}));
    add(&mut slides, "s15", json!({}));
    slides
}

fn deck(slides: &[Value]) -> Value {
    json!({
        "format": "bento/slides", "version": 1, "docId": "sidebar-click", "title": "sidebar",
        "size": {"width": 1280, "height": 720},
        "theme": {"background": "#ffffff", "color": "#1E2A3A", "accent": "#f7a600", "fontFamily": "system-ui"},
        "slides": slides
    })
}

fn arrive(browser: &Browser, file: &str) -> io::Result<Page> {
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Page.bringToFront", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command(
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source":SEED}),
    )?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1440,"height":800,"deviceScaleFactor":1,"mobile":false}),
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
    thread::sleep(Duration::from_millis(800));
    Ok(page)
}

fn call(page: &mut Page, function: &str, arg: Value) -> io::Result<Value> {
    page.evaluate(&format!("({function})({})", arg))
}

fn geom(page: &mut Page, index: usize) -> io::Result<Value> {
    call(page, GEOM, json!(index))
}

fn under(page: &mut Page, x: f64, y: f64) -> io::Result<Value> {
    call(page, UNDER, json!([x, y]))
}

fn centred(page: &mut Page, index: usize) -> io::Result<f64> {
    Ok(call(page, CENTRED, json!(index))?.as_f64().unwrap_or(0.0))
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

fn press(page: &mut Page, name: &str, code: &str, vk: u32) -> io::Result<()> {
    key(page, "rawKeyDown", name, code, vk, 0)?;
    key(page, "keyUp", name, code, vk, 0)
}

fn set_up(page: &mut Page, index: usize, scroll: f64) -> io::Result<()> {
    page.evaluate(&format!(
        "(()=>{{document.querySelectorAll('.ed-sidebar .ed-thumb')[{}].click();return true}})()",
        index
    ))?;
    thread::sleep(Duration::from_millis(200));
    page.evaluate(&format!(
        "(()=>{{document.querySelector('.ed-sidebar').scrollTop={};return true}})()",
        scroll
    ))?;
    thread::sleep(Duration::from_millis(150));
    Ok(())
}

fn click_target(page: &mut Page, before: &Value) -> io::Result<(Value, Value)> {
    let top = before["top"].as_f64().unwrap_or(0.0);
    let vis_top = before["visTop"].as_f64().unwrap_or(0.0);
    let x = 60.0;
    let y = top.max(vis_top) + 12.0;
    click_xy(page, x, y)?;
    thread::sleep(Duration::from_millis(500));
    Ok((before.clone(), under(page, x, y)?))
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
    command == "test-slides-sidebar-click-browser"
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
    let slides = make_slides();
    let index = |id: &str| -> usize {
        slides
            .iter()
            .position(|slide| slide["id"] == id)
            .unwrap_or(usize::MAX)
    };
    let shell_source = fs::read_to_string(&shell)?;
    let at = shell_source
        .find(OPEN)
        .ok_or_else(|| invalid("packaged shell has no #bento-doc open tag"))?
        + OPEN.len();
    let close_at = shell_source
        .find(CLOSE)
        .filter(|position| *position >= at)
        .ok_or_else(|| invalid("packaged shell has no #bento-doc close tag"))?;
    let dir = std::env::temp_dir().join(format!("bento-sidebar-click-{}", std::process::id()));
    fs::create_dir_all(&dir)?;
    let file = dir.join("deck.bento.html");
    let payload = serde_json::to_string(&deck(&slides))
        .map_err(invalid)?
        .replace('<', "\\u003c");
    fs::write(
        &file,
        format!(
            "{}{}{}",
            &shell_source[..at],
            payload,
            &shell_source[close_at..]
        ),
    )?;

    let browser = Browser::launch()?;
    let mut results = Vec::new();
    let run_result = (|| -> io::Result<()> {
        let mut page = arrive(&browser, &file.to_string_lossy())?;

        println!("a fully visible thumb, the current slide scrolled out of view\n");
        for (from, target, what) in [
            (
                "s01",
                "s08",
                "a plain slide (current one above, off-screen)",
            ),
            ("s01", "s06", "a parent with states"),
            ("s01", "s06a", "a state slide"),
            ("s01", "s11", "a hidden slide"),
            (
                "s15",
                "s03",
                "a plain slide (current one below, off-screen)",
            ),
            ("s15", "s04", "a hidden slide (current one below)"),
        ] {
            let scroll = centred(&mut page, index(target))?;
            set_up(&mut page, index(from), scroll)?;
            let pre = geom(&mut page, index(from))?;
            let before = geom(&mut page, index(target))?;
            let fully = before["top"].as_f64().unwrap_or(0.0)
                >= before["visTop"].as_f64().unwrap_or(0.0)
                && before["bottom"].as_f64().unwrap_or(0.0)
                    <= before["visBottom"].as_f64().unwrap_or(0.0);
            let offscreen = pre["bottom"].as_f64().unwrap_or(0.0)
                <= pre["visTop"].as_f64().unwrap_or(0.0)
                || pre["top"].as_f64().unwrap_or(0.0) >= pre["visBottom"].as_f64().unwrap_or(0.0);
            if !fully || !offscreen {
                check(
                    &mut results,
                    false,
                    format!("{what}: set-up (target fully visible {fully}, {from} off-screen {offscreen})"),
                );
                continue;
            }
            let (before, after_under) = click_target(&mut page, &before)?;
            let after = geom(&mut page, index(target))?;
            let stays = after["scroll"] == before["scroll"]
                && (after["top"].as_f64().unwrap_or(0.0) - before["top"].as_f64().unwrap_or(0.0))
                    .abs()
                    <= 1.0
                && after_under == target;
            check(
                &mut results,
                stays,
                format!(
                    "{what}: list stays put — scroll {}→{}, thumb {}→{}px, under the pointer: {}",
                    before["scroll"], after["scroll"], before["top"], after["top"], after_under
                ),
            );
        }

        println!("\na partly visible thumb\n");
        set_up(&mut page, index("s01"), 0.0)?;
        let target = page.evaluate(STRADDLING)?;
        let target = target.as_str();
        if let Some(target) = target {
            thread::sleep(Duration::from_millis(150));
            let before = geom(&mut page, index(target))?;
            let (before, after_under) = click_target(&mut page, &before)?;
            let after = geom(&mut page, index(target))?;
            check(
                &mut results,
                after_under == target,
                format!(
                    "{target}, partly visible: it may be revealed (scroll {}→{}), and it is still the one under the pointer ({after_under})",
                    before["scroll"], after["scroll"]
                ),
            );
        } else {
            check(
                &mut results,
                false,
                "set-up: a thumb straddling the bottom edge",
            );
        }

        println!("\nkeyboard navigation still reveals\n");
        set_up(&mut page, index("s01"), 0.0)?;
        click_xy(&mut page, 700.0, 400.0)?;
        press(&mut page, "Escape", "Escape", 27)?;
        for _ in 0..12 {
            press(&mut page, "PageDown", "PageDown", 34)?;
            thread::sleep(Duration::from_millis(60));
        }
        thread::sleep(Duration::from_millis(400));
        let current = page.evaluate(ACTIVE)?;
        let current = current.as_str().unwrap_or("");
        if !current.is_empty() {
            let g = geom(&mut page, index(current))?;
            let top = g["top"].as_f64().unwrap_or(0.0);
            let bottom = g["bottom"].as_f64().unwrap_or(0.0);
            let vis_top = g["visTop"].as_f64().unwrap_or(0.0);
            let vis_bottom = g["visBottom"].as_f64().unwrap_or(0.0);
            check(
                &mut results,
                top >= vis_top - 1.0 && bottom <= vis_bottom + 1.0,
                format!(
                    "after paging to {current} from the keyboard, its thumb is in view ({top:.0}–{bottom:.0} within {vis_top:.0}–{vis_bottom:.0})"
                ),
            );
        } else {
            check(
                &mut results,
                false,
                "after paging to none from the keyboard, its thumb is in view (no thumb)",
            );
        }
        let found = errors(&mut page);
        check(
            &mut results,
            found.is_empty(),
            if found.is_empty() {
                "no page error".to_string()
            } else {
                format!("no page error — {}", found[0])
            },
        );
        page.command("Page.close", json!({}))?;
        Ok(())
    })();
    let _ = fs::remove_dir_all(&dir);
    run_result?;

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let failed = results.len() - passed;
    if machine {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "command":"test-slides-sidebar-click-browser",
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
            "{failed} slides sidebar-click browser checks failed"
        )));
    }
    println!("slides sidebar: clicking a thumb never moves the list under the pointer");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_sidebar_click_pins_the_complete_original() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(handles("test-slides-sidebar-click-browser"));
        assert!(!handles("test-slides-table-nostyle-browser"));
        assert_eq!(normalized_hash(&root.join(SOURCE)).unwrap(), PIN);
        assert_eq!(make_slides().len(), 18);
    }
}
