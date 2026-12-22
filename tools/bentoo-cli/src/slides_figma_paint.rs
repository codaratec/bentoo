// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides Figma-style paint browser rig.
//! The original wrapper is pinned; every scenario comes from Rust/CDP without
//! Playwright or a JavaScript host process.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path, thread, time::Duration};

const SOURCE: &str = "scripts/test-slides-figma-paint-browser.mjs";
const PIN: &str = "167c4d2c82e90e6f7dc502cd971c0e19c08e5f649e95f5cb7e8a404f6c957179";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
const LOAD: &str = r#"(()=>{const d=JSON.parse(JSON.stringify(window.bento.doc));d.slides=[{id:'s1',background:'#ffffff',transition:'none',notes:'',elements:[{id:'r',type:'shape',shape:'rect',x:100,y:100,w:200,h:100,rotation:0,opacity:1,fill:'#ff0000',stroke:'#0000ff',strokeWidth:4,radius:0,shadow:{x:0,y:4,blur:8,color:'rgba(0,0,0,0.3)'},blur:2},{id:'k',type:'shape',shape:'rect',x:400,y:100,w:200,h:100,rotation:0,opacity:1,fill:'#00ff00',stroke:'transparent',strokeWidth:0,radius:0,fills:[{color:'#00ff00'},{color:'rgba(0,0,255,0.5)'}]}]}];window.bento.loadDoc(JSON.stringify(d));return true})()"#;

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
            "slides figma-paint original source changed; review its complete body before updating the pin",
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
        json!({"source":"try{localStorage.setItem('bento-slideshow-started','1');localStorage.setItem('bento-panel-tab','\"format\"')}catch(e){}"}),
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

fn click(page: &mut Page, selector: &str) -> io::Result<()> {
    let expression = format!(
        "(()=>{{const n=document.querySelector({selector});if(!n)throw Error('missing control: '+{selector});n.click();return true}})()",
        selector = json!(selector)
    );
    page.evaluate(&expression)?;
    Ok(())
}

fn click_all_first(page: &mut Page, selector: &str) -> io::Result<()> {
    let expression = format!(
        "(()=>{{const n=document.querySelector({selector});if(!n)throw Error('missing control: '+{selector});n.click();return true}})()",
        selector = json!(selector)
    );
    page.evaluate(&expression)?;
    Ok(())
}

fn select(page: &mut Page, id: &str) -> io::Result<()> {
    let expression = format!(
        "(()=>{{document.querySelector('.ed-layer[data-id=\"{id}\"]')?.dispatchEvent(new MouseEvent('click',{{bubbles:true}}));return true}})()",
        id = id
    );
    page.evaluate(&expression)?;
    thread::sleep(Duration::from_millis(300));
    Ok(())
}

fn element(page: &mut Page, id: &str) -> io::Result<Value> {
    let expression = format!(
        "JSON.parse(JSON.stringify(window.bento.doc.slides[0].elements.find((e)=>e.id==={id})))",
        id = json!(id)
    );
    page.evaluate(&expression)
}

fn undo(page: &mut Page) -> io::Result<()> {
    page.evaluate("(()=>{window.bento.undo();return true})()")?;
    thread::sleep(Duration::from_millis(250));
    Ok(())
}

fn body(key: &str) -> String {
    format!(".ed-props .ed-section[data-key=\"{key}\"] + .ed-section-body")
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

fn run_scenarios(page: &mut Page) -> io::Result<Vec<(bool, String)>> {
    let mut results = Vec::new();
    page.evaluate(LOAD)?;
    thread::sleep(Duration::from_millis(300));
    select(page, "r")?;

    // headers: ⠿ and +
    let heads = page.evaluate(
        "['Fill','Stroke','Shadow','Blur'].map((k)=>{const h=[...document.querySelectorAll('.ed-props .ed-section')].find((x)=>x.dataset.key===k);return {k,cat:!!h?.querySelector('.ed-sec-cat')}})",
    )?;
    let all_cat = heads
        .as_array()
        .map(|rows| rows.iter().all(|row| row["cat"].as_bool().unwrap_or(false)))
        .unwrap_or(false);
    let flags = heads
        .as_array()
        .map(|rows| {
            rows.iter()
                .map(|row| format!("{}:{}", row["k"].as_str().unwrap_or(""), row["cat"]))
                .collect::<Vec<_>>()
                .join(" ")
        })
        .unwrap_or_default();
    check(
        &mut results,
        all_cat,
        format!("Fill, Stroke, Shadow and Blur head with the ⠿ catalog ({flags})"),
    );
    let no_pickers = page.evaluate(
        "[...document.querySelectorAll('.ed-props .ed-section[data-key=\"Fill\"] + .ed-section-body .ed-color-open, .ed-props .ed-section[data-key=\"Stroke\"] + .ed-section-body .ed-color-open')].every((b)=>b.offsetParent===null)",
    )? == true;
    check(
        &mut results,
        no_pickers,
        "the fields carry no picker button of their own — the ⠿ is the one entry point",
    );
    click(page, ".ed-props .ed-section[data-key=\"Fill\"] .ed-sec-cat")?;
    thread::sleep(Duration::from_millis(250));
    let tokpick = page
        .evaluate("document.querySelectorAll('.ed-tokpick').length")?
        .as_u64()
        .unwrap_or(0);
    check(
        &mut results,
        tokpick == 1,
        "Fill’s ⠿ opens the colours & tokens picker",
    );
    let manage_count = page.evaluate(
        "[...document.querySelectorAll('.ed-tokpick *')].filter((x)=>x.textContent.includes('Manage tokens')&&[...x.childNodes].some((n)=>n.nodeType===3&&n.textContent.includes('Manage tokens'))).length",
    )?
    .as_u64()
    .unwrap_or(0);
    check(
        &mut results,
        manage_count == 1,
        "its foot offers Manage tokens",
    );
    page.evaluate(
        "(()=>{const n=[...document.querySelectorAll('.ed-tokpick *')].find((x)=>x.textContent.includes('Manage tokens')&&[...x.childNodes].some((c)=>c.nodeType===3&&c.textContent.includes('Manage tokens')));n?.click();return true})()",
    )?;
    thread::sleep(Duration::from_millis(300));
    let tokens_view = page.evaluate(
        "document.querySelector('.ed-side-tabs [data-view=\"tokens\"]')?.getAttribute('aria-selected')==='true'",
    )? == true;
    check(
        &mut results,
        tokens_view,
        "Manage tokens opens the Tokens view",
    );
    // Escape and return to the layers side tab, then reselect r
    for kind in ["rawKeyDown", "keyUp"] {
        page.command(
            "Input.dispatchKeyEvent",
            json!({"type":kind,"key":"Escape","code":"Escape","windowsVirtualKeyCode":27,"nativeVirtualKeyCode":27,"modifiers":0}),
        )?;
    }
    click(page, ".ed-side-tabs [data-view=\"layers\"]")?;
    select(page, "r")?;

    // 👁 hides, kept; one undo brings it back
    let eye = |page: &mut Page, key: &str| -> io::Result<()> {
        click_all_first(page, &format!("{} .ed-paintrow .ed-paint-eye", body(key)))?;
        thread::sleep(Duration::from_millis(300));
        Ok(())
    };
    eye(page, "Fill")?;
    let r = element(page, "r")?;
    let fill_drawn = page.evaluate(
        "getComputedStyle(document.querySelector('.ed-stage-scale [data-el-id=\"r\"] svg rect, .ed-stage-scale [data-el-id=\"r\"] svg path')).fill",
    )?;
    let drawn = fill_drawn.as_str().unwrap_or("");
    check(
        &mut results,
        r["fillHidden"].as_bool().unwrap_or(false) && r["fill"].as_str() == Some("#ff0000"),
        format!(
            "a fill hides and its colour is kept (fillHidden {}, fill {})",
            r["fillHidden"], r["fill"]
        ),
    );
    check(
        &mut results,
        drawn == "transparent" || drawn == "rgba(0, 0, 0, 0)" || drawn == "none",
        format!("…and the canvas stops drawing it ({drawn})"),
    );
    undo(page)?;
    let r = element(page, "r")?;
    check(
        &mut results,
        !r["fillHidden"].as_bool().unwrap_or(false),
        "one undo shows it again",
    );
    select(page, "r")?;
    eye(page, "Stroke")?;
    let r = element(page, "r")?;
    check(
        &mut results,
        r["strokeHidden"].as_bool().unwrap_or(false) && r["strokeWidth"].as_f64() == Some(4.0),
        "a stroke hides, its width kept",
    );
    undo(page)?;
    select(page, "r")?;
    eye(page, "Shadow")?;
    let r = element(page, "r")?;
    check(
        &mut results,
        r["shadowHidden"].as_bool().unwrap_or(false) && r.get("shadow").is_some(),
        "a shadow hides, kept",
    );
    let filter = page.evaluate(
        "getComputedStyle(document.querySelector('.ed-stage-scale [data-el-id=\"r\"]')).filter",
    )?;
    let filter_str = filter.as_str().unwrap_or("");
    check(
        &mut results,
        !filter_str.contains("drop-shadow"),
        "…and the canvas drops it",
    );
    undo(page)?;
    select(page, "r")?;
    eye(page, "Blur")?;
    let r = element(page, "r")?;
    check(
        &mut results,
        r["blurHidden"].as_bool().unwrap_or(false) && r["blur"].as_f64() == Some(2.0),
        "a blur hides, kept",
    );
    undo(page)?;
    select(page, "k")?;
    eye(page, "Fill")?;
    let k = element(page, "k")?;
    let layer_hidden = k["fills"]
        .as_array()
        .map(|fills| fills.iter().any(|f| f["hidden"].as_bool().unwrap_or(false)))
        .unwrap_or(false);
    check(
        &mut results,
        layer_hidden,
        "a stack layer’s 👁 hides that layer",
    );
    undo(page)?;

    // − removes; + adds
    select(page, "r")?;
    click(
        page,
        &format!("{} .ed-paintrow .ed-paint-remove", body("Blur")),
    )?;
    thread::sleep(Duration::from_millis(300));
    let r = element(page, "r")?;
    check(
        &mut results,
        r.get("blur").is_none(),
        "a blur’s − removes it",
    );
    undo(page)?;
    select(page, "r")?;
    click(
        page,
        &format!("{} .ed-paintrow .ed-paint-remove", body("Fill")),
    )?;
    thread::sleep(Duration::from_millis(300));
    let r = element(page, "r")?;
    check(
        &mut results,
        r["fill"].as_str() == Some("transparent"),
        "a fill’s − removes it",
    );
    click(
        page,
        ".ed-props .ed-section[data-key=\"Fill\"] .ed-sec-act:not(.ed-sec-cat)",
    )?;
    thread::sleep(Duration::from_millis(300));
    let r = element(page, "r")?;
    check(
        &mut results,
        r["fill"].as_str() != Some("transparent"),
        "the header’s + gives the fill back",
    );

    // one column
    select(page, "r")?;
    let g = page.evaluate(
        "(()=>{const uniq=(sel)=>[...new Set([...document.querySelectorAll(sel)].map((b)=>Math.round(b.getBoundingClientRect().right)))];return {eyes:uniq('.ed-props .ed-paint-eye'),rem:uniq('.ed-props .ed-paint-remove'),cats:uniq('.ed-props .ed-sec-cat'),plus:uniq('.ed-props .ed-sec-cat + .ed-sec-act')}})()",
    )?;
    let eyes = g["eyes"].as_array().unwrap_or(&Vec::new()).clone();
    let rem = g["rem"].as_array().unwrap_or(&Vec::new()).clone();
    let cats = g["cats"].as_array().unwrap_or(&Vec::new()).clone();
    let plus = g["plus"].as_array().unwrap_or(&Vec::new()).clone();
    check(
        &mut results,
        eyes.len() == 1 && rem.len() == 1,
        format!("👁 and − sit in one column in every section ({eyes:?} / {rem:?})"),
    );
    let eye_right = eyes.first().and_then(Value::as_f64).unwrap_or(-1.0);
    let rem_right = rem.first().and_then(Value::as_f64).unwrap_or(-1.0);
    let cat_ok = cats.len() == 1
        && (cats.first().and_then(Value::as_f64).unwrap_or(-999.0) - eye_right).abs() <= 1.0;
    let plus_ok = plus.is_empty()
        || (plus.first().and_then(Value::as_f64).unwrap_or(-999.0) - rem_right).abs() <= 1.0;
    check(
        &mut results,
        cat_ok && plus_ok,
        format!("the header’s ⠿ sits over 👁 and + over − ({cats:?}/{eyes:?}, {plus:?}/{rem:?})"),
    );
    let found = errors(page);
    check(
        &mut results,
        found.is_empty(),
        if found.is_empty() {
            "no page errors".to_string()
        } else {
            format!("no page errors: {}", found.join(" | "))
        },
    );
    Ok(results)
}

pub fn handles(command: &str) -> bool {
    command == "test-slides-figma-paint-browser"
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
                "command":"test-slides-figma-paint-browser",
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
            "{failed} slides figma-paint browser checks failed"
        )));
    }
    println!(
        "slides paint: ⠿ catalog, 👁 hides kept in the model, − removes, + adds, one aligned column"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_figma_paint_pins_the_complete_original() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(handles("test-slides-figma-paint-browser"));
        assert!(!handles("test-slides-select-tool-browser"));
        assert_eq!(normalized_hash(&root.join(SOURCE)).unwrap(), PIN);
        assert!(!LOAD.contains("shadowHidden"));
        assert!(LOAD.contains("window.bento.loadDoc"));
    }
}
