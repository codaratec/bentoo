// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides hover-steady browser rig. The
//! original wrapper is pinned; hover and Alt measurement are driven with
//! trusted Chrome/CDP input, without Playwright or a JavaScript host process.
use crate::browser::{Browser, Page};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path, thread, time::Duration};

const SOURCE: &str = "scripts/test-slides-hover-steady-browser.mjs";
const PIN: &str = "ffa86591ddc4b1a5fbae3f75bd1998019254f4a8902359fc652120e403f46bf4";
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
            "slides hover-steady original source changed; review its complete body before updating the pin",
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
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source":"try{localStorage.setItem('bento-slideshow-started','1')}catch(e){}"}),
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
    Ok(page)
}

fn load(page: &mut Page) -> io::Result<()> {
    let expression = r#"(()=>{const d=JSON.parse(JSON.stringify(window.bento.doc));
        const r=(id,x,y,w,h)=>({id,type:'shape',shape:'rect',x,y,w,h,rotation:0,opacity:1,
            fill:'#4b8cf5',stroke:'transparent',strokeWidth:0,radius:0});
        d.slides=[{id:'s',background:'#fff',transition:'none',notes:'',elements:[
            r('in',200,200,200,120),
            r('off',d.size.width-150,d.size.height-100,900,700)]}];
        return !!window.bento.loadDoc(JSON.stringify(d))})()"#;
    if page.evaluate(expression)? != true {
        return Err(invalid(
            "slides hover-steady rig could not load its document",
        ));
    }
    page.wait(
        "['in','off'].every(id=>!!document.querySelector(`.ed-stage-scale [data-el-id=\"${id}\"]`))",
    )?;
    thread::sleep(Duration::from_millis(400));
    Ok(())
}

fn scroll_signature(page: &mut Page) -> io::Result<String> {
    let value = page.evaluate(
        r#"(()=>{const s=document.querySelector('.ed-scroll');const st=document.querySelector('.ed-stage-scale').getBoundingClientRect();return `${s.scrollWidth}x${s.scrollHeight}@${s.scrollLeft},${s.scrollTop}|${Math.round(st.left)},${Math.round(st.top)}`})()"#,
    )?;
    value
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| invalid("the canvas scroll has no signature"))
}

fn visible_point(page: &mut Page, id: &str) -> io::Result<(f64, f64)> {
    let literal = serde_json::to_string(id).map_err(invalid)?;
    let expression = format!(
        r#"((id)=>{{const e=document.querySelector('.ed-stage-scale [data-el-id="'+id+'"]');if(!e)return null;const b=e.getBoundingClientRect(),s=document.querySelector('.ed-scroll').getBoundingClientRect();return {{x:Math.max(b.left,s.left)+8,y:Math.max(b.top,s.top)+8}}}})({literal})"#
    );
    let location = page.evaluate(&expression)?;
    let (Some(x), Some(y)) = (location["x"].as_f64(), location["y"].as_f64()) else {
        return Err(invalid(format!("{id} element has no visible point")));
    };
    Ok((x, y))
}

fn hover(page: &mut Page, x: f64, y: f64) -> io::Result<()> {
    page.command(
        "Input.dispatchMouseEvent",
        json!({"type":"mouseMoved","x":x,"y":y}),
    )
    .map(|_| ())
}

fn alt_key(page: &mut Page, down: bool) -> io::Result<()> {
    page.command(
        "Input.dispatchKeyEvent",
        json!({
            "type":if down { "keyDown" } else { "keyUp" },
            "key":"Alt",
            "code":"AltLeft",
            "windowsVirtualKeyCode":18,
            "nativeVirtualKeyCode":18,
            "modifiers":if down { 1 } else { 0 }
        }),
    )
    .map(|_| ())
}

fn exceptions(page: &mut Page) -> Vec<String> {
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

fn run_scenarios(page: &mut Page) -> io::Result<Vec<(bool, String)>> {
    let mut results = Vec::new();

    load(page)?;
    let rest = scroll_signature(page)?;
    let mut moved = 0;
    for id in ["off", "in", "off"] {
        let (x, y) = visible_point(page, id)?;
        for delta in [0.0, 12.0, 24.0] {
            hover(page, x + delta, y + delta)?;
            thread::sleep(Duration::from_millis(80));
            if scroll_signature(page)? != rest {
                moved += 1;
            }
        }
    }
    let outlined = page.evaluate("!!document.querySelector('.ed-hover-box')")? == true;
    check(
        &mut results,
        outlined,
        "hovering draws the pick outline".into(),
    );
    check(
        &mut results,
        moved == 0,
        format!(
            "hovering an element that runs off the slide moves nothing — scroll size, scroll position and the slide stay put (changed on {moved} of 9 moves)"
        ),
    );

    page.evaluate(
        r#"document.querySelector('.ed-layer[data-id="in"]')?.dispatchEvent(new MouseEvent('click',{bubbles:true}))"#,
    )?;
    thread::sleep(Duration::from_millis(200));
    let (x, y) = visible_point(page, "off")?;
    hover(page, x, y)?;
    alt_key(page, true)?;
    thread::sleep(Duration::from_millis(150));
    let with_alt = scroll_signature(page)?;
    alt_key(page, false)?;
    check(
        &mut results,
        with_alt.split('|').next() == rest.split('|').next(),
        format!(
            "Alt-measuring to it does not grow the scroll area either ({} → {})",
            rest.split('|').next().unwrap_or(""),
            with_alt.split('|').next().unwrap_or("")
        ),
    );

    let errors = exceptions(page);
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
    command == "test-slides-hover-steady-browser"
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
                "command":"test-slides-hover-steady-browser",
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
            "{failed} slides hover-steady browser checks failed"
        )));
    }
    println!("slides hover: pick outline and Alt measurement never grow the canvas");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_hover_steady_pins_the_complete_original() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(handles("test-slides-hover-steady-browser"));
        assert!(!handles("test-slides-steady-chrome-browser"));
        assert_eq!(normalized_hash(&root.join(SOURCE)).unwrap(), PIN);
    }
}
