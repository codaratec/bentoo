// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides empty-section-fold browser rig.
//! The original wrapper is pinned; every assertion is driven through the real
//! inspector with trusted Chrome/CDP clicks, without Playwright or Node.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path, thread, time::Duration};

const SOURCE: &str = "scripts/test-slides-empty-fold-browser.mjs";
const PIN: &str = "30dbdd8bede92b115a8efa3797924e8da9fa6adab77a54bd5c90ecdd7d75c59f";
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
            "slides empty-fold original source changed; review its complete body before updating the pin",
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
        json!({"width":1440,"height":1000,"deviceScaleFactor":1,"mobile":false}),
    )?;
    page.command(
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source":r#"try{localStorage.setItem('bento-slideshow-started','1');localStorage.setItem('bento-panel-tab','"format"');localStorage.setItem('bento-panel-open','{"Shadow":false}')}catch(e){}"#}),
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
    page.wait("!!window.bento?.doc && !!document.querySelector('.ed-props .ed-tabs')")?;
    Ok(page)
}

fn load(page: &mut Page) -> io::Result<()> {
    let expression = r#"(()=>{const d=JSON.parse(JSON.stringify(window.bento.doc));
        d.slides=[{id:'s1',background:'#ffffff',transition:'none',notes:'',elements:[
            {id:'r',type:'shape',shape:'rect',x:100,y:100,w:200,h:100,rotation:0,opacity:1,
             fill:'#ff0000',stroke:'transparent',strokeWidth:0,radius:0}]}];
        return !!window.bento.loadDoc(JSON.stringify(d))})()"#;
    if page.evaluate(expression)? != true {
        return Err(invalid("slides empty-fold rig could not load its document"));
    }
    page.wait("!!document.querySelector('.ed-layer[data-id=\"r\"]')")?;
    thread::sleep(Duration::from_millis(300));
    page.evaluate(
        r#"document.querySelector('.ed-layer[data-id="r"]')?.dispatchEvent(new MouseEvent('click',{bubbles:true}))"#,
    )?;
    thread::sleep(Duration::from_millis(300));
    Ok(())
}

fn section_state(page: &mut Page, key: &str) -> io::Result<Value> {
    let literal = serde_json::to_string(key).map_err(invalid)?;
    page.evaluate(&format!(
        r#"((k)=>{{const h=document.querySelector('.ed-props .ed-section[data-key="'+k+'"]');if(!h)return null;return {{flat:h.classList.contains('ed-sec-flat'),closed:h.classList.contains('closed'),chevron:h.classList.contains('ed-sec-toggle'),role:h.getAttribute('role'),tab:h.getAttribute('tabindex'),expanded:h.getAttribute('aria-expanded'),cursor:getComputedStyle(h).cursor}}}})({literal})"#
    ))
}

fn click_point(page: &mut Page, expression: &str, what: &str) -> io::Result<()> {
    let location = page.evaluate(expression)?;
    let (Some(x), Some(y)) = (location["x"].as_f64(), location["y"].as_f64()) else {
        return Err(invalid(format!("{what} has no clickable point")));
    };
    page.command(
        "Input.dispatchMouseEvent",
        json!({"type":"mouseMoved","x":x,"y":y}),
    )
    .map(|_| ())?;
    for kind in ["mousePressed", "mouseReleased"] {
        page.command(
            "Input.dispatchMouseEvent",
            json!({"type":kind,"x":x,"y":y,"button":"left",
                   "buttons":if kind == "mousePressed" { 1 } else { 0 },
                   "clickCount":1}),
        )
        .map(|_| ())?;
    }
    Ok(())
}

fn click_section(page: &mut Page, key: &str) -> io::Result<()> {
    let literal = serde_json::to_string(key).map_err(invalid)?;
    click_point(
        page,
        &format!(
            r#"((k)=>{{const h=document.querySelector('.ed-props .ed-section[data-key="'+k+'"]');if(!h)return null;const r=h.getBoundingClientRect();return {{x:r.x+60,y:r.y+10}}}})({literal})"#
        ),
        "the section header",
    )
}

fn click_shadow_action(page: &mut Page) -> io::Result<()> {
    click_point(
        page,
        r#"(()=>{const h=document.querySelector('.ed-props .ed-section[data-key="Shadow"] .ed-sec-act:not(.ed-sec-cat)');if(!h)return null;const r=h.getBoundingClientRect();return r.width&&r.height?{x:r.x+r.width/2,y:r.y+r.height/2}:null})()"#,
        "the Shadow add action",
    )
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
    let shadow = section_state(page, "Shadow")?;
    check(
        &mut results,
        shadow["flat"] == true && shadow["chevron"] == true && shadow["closed"] == false,
        "Shadow with no shadow shows the open chevron, never folded — even though it was stored folded".into(),
    );
    check(
        &mut results,
        shadow["role"].is_null() && shadow["tab"].is_null() && shadow["expanded"].is_null(),
        "and it is no button: no role, no tab stop, no aria-expanded".into(),
    );
    check(
        &mut results,
        shadow["cursor"].as_str() != Some("pointer"),
        "nor does it offer a pointing hand".into(),
    );
    click_section(page, "Shadow")?;
    thread::sleep(Duration::from_millis(200));
    check(
        &mut results,
        section_state(page, "Shadow")?["closed"] == false,
        "a click on it folds nothing".into(),
    );

    let fill = section_state(page, "Fill")?;
    check(
        &mut results,
        fill["flat"] == false && fill["role"] == "button" && fill["tab"] == "0",
        "Fill is still a fold button".into(),
    );
    click_section(page, "Fill")?;
    thread::sleep(Duration::from_millis(250));
    check(
        &mut results,
        section_state(page, "Fill")?["closed"] == true,
        "and still folds".into(),
    );
    click_section(page, "Fill")?;
    thread::sleep(Duration::from_millis(250));

    click_shadow_action(page)?;
    thread::sleep(Duration::from_millis(300));
    let after = section_state(page, "Shadow")?;
    check(
        &mut results,
        after["flat"] == false && after["role"] == "button",
        "with a shadow, Shadow is a fold button again".into(),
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
    command == "test-slides-empty-fold-browser"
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
                "command":"test-slides-empty-fold-browser",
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
            "{failed} slides empty-fold browser checks failed"
        )));
    }
    println!("slides empty inspector sections: inert until they have content");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_empty_fold_pins_the_complete_original() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(handles("test-slides-empty-fold-browser"));
        assert!(!handles("test-slides-handles-browser"));
        assert_eq!(normalized_hash(&root.join(SOURCE)).unwrap(), PIN);
    }
}
