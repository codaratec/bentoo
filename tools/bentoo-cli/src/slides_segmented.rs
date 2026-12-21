// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides inspector segmented-control rig.
//! The original wrapper is pinned; all controls are driven through Rust/CDP,
//! without Playwright or a JavaScript host process.
use crate::browser::{Browser, Page};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path, thread, time::Duration};

const SOURCE: &str = "scripts/test-slides-segmented-browser.mjs";
const PIN: &str = "da1160690891443c957769ef1eab863b3bc1de00e7b5a1851f445c93b174cb50";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
const LOAD: &str = r#"(()=>{const d=JSON.parse(JSON.stringify(window.bento.doc));d.slides=[{id:'s1',background:'#ffffff',elements:[{id:'txt',type:'text',x:200,y:200,w:500,h:160,rotation:0,opacity:1,html:'Hello',fontSize:40,color:'#1E2A3A',align:'left',valign:'top',textStroke:{width:2,color:'#000000'}}]}];window.bento.loadDoc(JSON.stringify(d));return true})()"#;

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
            "slides segmented original source changed; review its complete body before updating the pin",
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
    page.evaluate(LOAD)?;
    thread::sleep(Duration::from_millis(400));
    Ok(page)
}

fn point(page: &mut Page, expression: &str) -> io::Result<(f64, f64)> {
    let value = page.evaluate(expression)?;
    let x = value["x"]
        .as_f64()
        .ok_or_else(|| invalid("control has no x"))?;
    let y = value["y"]
        .as_f64()
        .ok_or_else(|| invalid("control has no y"))?;
    Ok((x, y))
}

fn mouse_event(page: &mut Page, kind: &str, x: f64, y: f64, buttons: u32) -> io::Result<()> {
    page.command(
        "Input.dispatchMouseEvent",
        json!({
            "type":kind,
            "x":x,
            "y":y,
            "button":if kind == "mouseMoved" { "none" } else { "left" },
            "buttons":buttons,
            "clickCount":1,
            "pointerType":"mouse"
        }),
    )?;
    Ok(())
}

fn click_point(page: &mut Page, (x, y): (f64, f64)) -> io::Result<()> {
    mouse_event(page, "mouseMoved", x, y, 0)?;
    mouse_event(page, "mousePressed", x, y, 1)?;
    mouse_event(page, "mouseReleased", x, y, 0)?;
    Ok(())
}

fn click_nth(page: &mut Page, selector: &str, index: usize) -> io::Result<()> {
    let expression = format!(
        "(()=>{{const n=document.querySelectorAll({selector})[{index}];if(!n)throw Error('missing nth control');n.scrollIntoView({{block:'center'}});const r=n.getBoundingClientRect();if(!r.width||!r.height)throw Error('hidden nth control');return {{x:r.x+r.width/2,y:r.y+r.height/2}}}})()",
        selector = json!(selector),
        index = index
    );
    let at = point(page, &expression)?;
    click_point(page, at)
}

fn click_text(page: &mut Page, selector: &str, text: &str) -> io::Result<()> {
    let expression = format!(
        "(()=>{{const n=[...document.querySelectorAll({selector})].find(n=>(n.textContent||'').includes({text}));if(!n)throw Error('missing text control');n.scrollIntoView({{block:'center'}});const r=n.getBoundingClientRect();if(!r.width||!r.height)throw Error('hidden text control');return {{x:r.x+r.width/2,y:r.y+r.height/2}}}})()",
        selector = json!(selector),
        text = json!(text)
    );
    let at = point(page, &expression)?;
    click_point(page, at)
}

fn visible_segments(page: &mut Page) -> io::Result<usize> {
    Ok(page
        .evaluate(
            "[...document.querySelectorAll('.ed-props .ed-seg')].filter(n=>n.offsetParent!==null&&n.getBoundingClientRect().width>0).length",
        )?
        .as_u64()
        .unwrap_or(0) as usize)
}

fn model(page: &mut Page) -> io::Result<String> {
    Ok(page
        .evaluate("(()=>{const e=window.bento.doc.slides[0].elements[0];return `${e.align}/${e.valign}/${e.textStroke?.fill ?? 'filled'}`})()")?
        .as_str()
        .unwrap_or("")
        .into())
}

fn pressed_align(page: &mut Page) -> io::Result<String> {
    Ok(page
        .evaluate("document.querySelector('.ed-props .ed-seg[aria-label=\"Align\"] button[aria-checked=\"true\"]')?.getAttribute('aria-label')||''")?
        .as_str()
        .unwrap_or("")
        .into())
}

fn shared_line(page: &mut Page) -> io::Result<bool> {
    Ok(page
        .evaluate(
            "(()=>{const a=document.querySelector('.ed-props .ed-seg[aria-label=\"Align\"]'),v=document.querySelector('.ed-props .ed-seg[aria-label=\"Vertical align\"]');return !!a&&!!v&&a.parentElement===v.parentElement&&a.parentElement.classList.contains('ed-line')})()",
        )? == true)
}

fn duplicate_selects(page: &mut Page) -> io::Result<bool> {
    Ok(page
        .evaluate(
            "[...document.querySelectorAll('.ed-props select')].map(s=>[...s.options].map(o=>o.value).join(',')).some(v=>/^(left,center,right|top,middle,bottom|filled,hollow)$/.test(v))",
        )? == true)
}

fn clipped(page: &mut Page) -> io::Result<Vec<String>> {
    let value = page.evaluate(
        "[...document.querySelectorAll('.ed-props .ed-seg button')].filter(b=>b.scrollWidth>b.clientWidth+1).map(b=>b.textContent||'')",
    )?;
    Ok(value
        .as_array()
        .unwrap_or(&Vec::new())
        .iter()
        .map(|value| value.as_str().unwrap_or("").into())
        .collect())
}

fn drain_errors(page: &mut Page) -> Vec<String> {
    page.take_events()
        .into_iter()
        .filter(|event| event["method"] == "Runtime.exceptionThrown")
        .map(|event| event["params"]["exceptionDetails"].to_string())
        .collect()
}

fn check(results: &mut Vec<(bool, String)>, condition: bool, message: String) {
    println!("  {}    {}", if condition { "ok" } else { "FAIL" }, message);
    results.push((condition, message));
}

fn named_list(values: &[String]) -> String {
    values.join(", ")
}

fn run_locale(browser: &Browser, shell: &str, locale: &str) -> io::Result<Vec<(bool, String)>> {
    let mut page = arrive(browser, shell, locale)?;
    let tag = format!("[{locale}]");
    let mut results = Vec::new();

    let point = point(
        &mut page,
        "(()=>{const r=document.querySelector('.ed-stage-scale [data-el-id=\"txt\"]').getBoundingClientRect();return {x:r.x+r.width/2,y:r.y+r.height/2}})()",
    )?;
    click_point(&mut page, point)?;
    thread::sleep(Duration::from_millis(300));

    if locale == "en-US" {
        let count = visible_segments(&mut page)?;
        check(
            &mut results,
            count == 3,
            format!("{tag} Align, V-align and Interior are segmented ({count})"),
        );
        let align = ".ed-props .ed-seg[aria-label=\"Align\"] button";
        let buttons = page
            .evaluate(&format!(
                "document.querySelectorAll({}).length",
                json!(align)
            ))?
            .as_u64()
            .unwrap_or(0);
        check(
            &mut results,
            buttons == 3,
            format!("{tag} all three alignments are visible at rest"),
        );
        click_nth(&mut page, align, 1)?;
        thread::sleep(Duration::from_millis(250));
        let state = model(&mut page)?;
        check(
            &mut results,
            state == "center/top/filled",
            format!("{tag} one click centres the text ({state})"),
        );
        let pressed = pressed_align(&mut page)?;
        check(
            &mut results,
            pressed == "Center",
            format!("{tag} the pressed segment follows the model"),
        );
        click_nth(
            &mut page,
            ".ed-props .ed-seg[aria-label=\"Vertical align\"] button",
            2,
        )?;
        thread::sleep(Duration::from_millis(250));
        let state = model(&mut page)?;
        check(
            &mut results,
            state == "center/bottom/filled",
            format!("{tag} one click sets V-align ({state})"),
        );
        let line = shared_line(&mut page)?;
        check(
            &mut results,
            line,
            format!("{tag} Align and V-align share one line"),
        );
        click_text(
            &mut page,
            ".ed-props .ed-seg[aria-label=\"Interior\"] button",
            "Hollow",
        )?;
        thread::sleep(Duration::from_millis(250));
        let state = model(&mut page)?;
        check(
            &mut results,
            state == "center/bottom/none",
            format!("{tag} a word segment sets Interior ({state})"),
        );
        let duplicate = duplicate_selects(&mut page)?;
        check(
            &mut results,
            !duplicate,
            format!("{tag} no <select> left for these choices"),
        );
    }

    let clipped = clipped(&mut page)?;
    check(
        &mut results,
        clipped.is_empty(),
        if clipped.is_empty() {
            format!("{tag} no segment is cut off")
        } else {
            format!("{tag} no segment is cut off: {}", named_list(&clipped))
        },
    );
    let errors = drain_errors(&mut page);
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
    command == "test-slides-segmented-browser"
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
                "command":"test-slides-segmented-browser",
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
            "{failed} slides segmented browser checks failed"
        )));
    }
    println!("slides inspector: segmented controls are complete, single-click and unclipped in both locales");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_segmented_pins_the_complete_original() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(handles("test-slides-segmented-browser"));
        assert!(!handles("test-slides-press-handoff-browser"));
        assert_eq!(normalized_hash(&root.join(SOURCE)).unwrap(), PIN);
        assert!(LOAD.contains("textStroke"));
    }
}
