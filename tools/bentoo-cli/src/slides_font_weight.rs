// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides embedded-font-weight browser rig.
//! The original wrapper and its font fixtures are pinned; every file chooser,
//! font import and width measurement comes from Rust/CDP, without Playwright or
//! a JavaScript host process.
use crate::browser::{Browser, Page};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

const SOURCE: &str = "scripts/test-slides-font-weight-browser.mjs";
const PIN: &str = "dc33e0efd94c2c28eb5257782cd9c09cb03f1b4d5b53925709893dbcbdb1bdac";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
const FONTDATA: &str = "slides/src/fontdata.ts";
const FONTDATA_PIN: &str = "aee129ba8e6cd0bc65b0951835f59b031c73fc1616326a881a457481ecd654a7";
const FIXTURES: &[(&str, &str)] = &[
    (
        "scripts/fixtures/fonts/BentoWeightStatic.ttf",
        "8fe3a6a805d075d4a718f88b0727b4c9d5ba16c787823d5c3c8264d78c5b0ce9",
    ),
    (
        "scripts/fixtures/fonts/BentoWeightStatic.woff2",
        "f2a73a51643fecb428a3d84a27fe8faf3581778d2964a765a3185534f9155d24",
    ),
    (
        "scripts/fixtures/fonts/BentoWeightVar.ttf",
        "84d3703d1acfa2cac3c98e75de1c414e7872726d7fadf5242066b3ebc507cc18",
    ),
    (
        "scripts/fixtures/fonts/BentoWeightVar.woff",
        "6e56c4ca744323752cdfc4725b4b129cc91bc87bee34c36befab37a72c581aa7",
    ),
    (
        "scripts/fixtures/fonts/BentoWeightVar.woff2",
        "b89211e4e611a0c50e6b1646fcc829ba4c56a07664991543e576797c76446963",
    ),
];
const BOOT: &str = "!!window.bento?.doc && !!document.querySelector('.ed-title')";
const EMBED: &str = "＋ Embed font file…";
const SELECT_FONT: &str = r#"(l)=>{const s=document.querySelector('.ed-props select[aria-label="Font"]');if(!s)return false;const o=[...s.options].find((o)=>o.textContent.trim()===l);if(!o)return false;s.value=o.value;s.dispatchEvent(new Event('change',{bubbles:true}));return true}"#;
const TEXT: &str = r#"(id,y,weight,family)=>({id,type:'text',x:100,y,w:1100,h:120,rotation:0,opacity:1,html:'HHHHHHHH',fontSize:80,fontWeight:weight,color:'#1e2a3a',...(family?{fontFamily:family}:{})})"#;
const WIDTHS: &str = r#"(()=>['w400','w700'].map((id)=>{const inner=document.querySelector(`.ed-stage-scale [data-el-id="${id}"] .bento-text-inner`);const r=document.createRange();r.selectNodeContents(inner);return r.getBoundingClientRect().width}))()"#;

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

fn raw_hash(path: &Path) -> io::Result<String> {
    Ok(format!("{:x}", Sha256::digest(fs::read(path)?)))
}

fn approve(root: &Path) -> io::Result<(String, String, PathBuf)> {
    let source_hash = normalized_hash(&root.join(SOURCE))?;
    if source_hash != PIN {
        return Err(invalid(
            "slides font-weight original source changed; review its complete body before updating the pin",
        ));
    }
    if raw_hash(&root.join(FONTDATA))? != FONTDATA_PIN {
        return Err(invalid("slides fontdata.ts changed; review the instrument variable font before updating the pin"));
    }
    for (path, pin) in FIXTURES {
        if raw_hash(&root.join(path))? != *pin {
            return Err(invalid(format!(
                "font fixture {path} changed; review it before updating the pin"
            )));
        }
    }
    let shell = root.join(SHELL).canonicalize().map_err(|_| {
        invalid(
            "slides packaged shell is missing; build it with bentoo build --app slides before running this rig",
        )
    })?;
    let shell_hash = raw_hash(&shell)?;
    let fontdata = fs::read_to_string(root.join(FONTDATA))?;
    let marker = "INSTRUMENT_VAR = 'data:font/woff2;base64,";
    let encoded = fontdata
        .split_once(marker)
        .and_then(|(_, rest)| rest.split_once('\''))
        .map(|(data, _)| data)
        .ok_or_else(|| invalid("fontdata.ts has no INSTRUMENT_VAR base64 payload"))?;
    let scratch = std::env::temp_dir().join(format!("bento-font-weight-{}", std::process::id()));
    fs::create_dir_all(&scratch)?;
    fs::write(
        scratch.join("InstrumentSans.woff2"),
        STANDARD.decode(encoded).map_err(invalid)?,
    )?;
    Ok((shell.to_string_lossy().into_owned(), shell_hash, scratch))
}

fn arrive(browser: &Browser, shell: &str) -> io::Result<Page> {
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
    let url =
        reqwest::Url::from_file_path(shell).map_err(|_| invalid("invalid packaged shell path"))?;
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

fn wait_family(page: &mut Page, family: &str) -> io::Result<bool> {
    let expression = format!(
        "window.bento.doc.fonts?.some((f)=>f.family==={}) === true",
        json!(family)
    );
    let until = Instant::now() + Duration::from_secs(10);
    loop {
        if page.evaluate(&expression)? == true {
            return Ok(true);
        }
        if Instant::now() >= until {
            return Ok(false);
        }
        thread::sleep(Duration::from_millis(50));
    }
}

fn import_font(page: &mut Page, file: &Path) -> io::Result<bool> {
    page.command(
        "Page.setInterceptFileChooserDialog",
        json!({"enabled":true}),
    )?;
    page.clear_file_chooser();
    let selected = page.evaluate(&format!("({SELECT_FONT})({})", json!(EMBED)))?;
    if selected != true {
        return Ok(false);
    }
    let until = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(node) = page.take_file_chooser() {
            page.command(
                "DOM.setFileInputFiles",
                json!({"backendNodeId":node,"files":[file]}),
            )?;
            return Ok(true);
        }
        page.evaluate("true")?;
        if Instant::now() >= until {
            return Err(invalid("font embed file chooser did not open"));
        }
        thread::sleep(Duration::from_millis(20));
    }
}

fn load_single_text(page: &mut Page) -> io::Result<()> {
    let ok = page.evaluate(&format!(
        "(()=>{{const d=JSON.parse(JSON.stringify(window.bento.doc));d.slides=[{{id:'s1',background:'#ffffff',elements:[({TEXT})('t1',100,400,null)]}}];d.fonts=[];return !!window.bento.loadDoc(JSON.stringify(d))}})()"
    ))?;
    if ok != true {
        return Err(invalid("could not load the single-text fixture"));
    }
    thread::sleep(Duration::from_millis(300));
    let point = page.evaluate(
        "(()=>{const r=document.querySelector('.ed-stage-scale [data-el-id=\"t1\"]').getBoundingClientRect();return {x:r.x+r.width/2,y:r.y+r.height/2}})()",
    )?;
    click_xy(
        page,
        point["x"].as_f64().unwrap_or(0.0),
        point["y"].as_f64().unwrap_or(0.0),
    )?;
    thread::sleep(Duration::from_millis(200));
    Ok(())
}

fn width(page: &mut Page, faces: &[Value], asset: &str) -> io::Result<(f64, f64)> {
    let family = faces[0]["family"].as_str().unwrap_or("");
    let ok = page.evaluate(&format!(
        "(()=>{{const d=JSON.parse(JSON.stringify(window.bento.doc));d.slides=[{{id:'s1',background:'#ffffff',elements:[({TEXT})('w400',100,400,{0}),({TEXT})('w700',300,700,{0})]}}];d.fonts={1};d.assets={{...d.assets,'weight-test':{2}}};return !!window.bento.loadDoc(JSON.stringify(d))}})()",
        json!(family),
        json!(faces),
        json!(asset)
    ))?;
    if ok != true {
        return Err(invalid("could not load the width fixture"));
    }
    page.evaluate("document.fonts.ready")?;
    thread::sleep(Duration::from_millis(300));
    let widths = page.evaluate(WIDTHS)?;
    Ok((
        widths[0].as_f64().unwrap_or(0.0),
        widths[1].as_f64().unwrap_or(0.0),
    ))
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
    command == "test-slides-font-weight-browser"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(invalid(format!("unexpected argument: {other}"))),
        }
    }
    let (shell, shell_hash, scratch) = approve(root)?;
    let rows = [
        (
            "variable ttf",
            root.join("scripts/fixtures/fonts/BentoWeightVar.ttf"),
            "BentoWeightVar",
            Some("100 900"),
            None,
        ),
        (
            "variable woff",
            root.join("scripts/fixtures/fonts/BentoWeightVar.woff"),
            "BentoWeightVar",
            Some("100 900"),
            None,
        ),
        (
            "variable woff2 (measured)",
            root.join("scripts/fixtures/fonts/BentoWeightVar.woff2"),
            "BentoWeightVar",
            Some("100 900"),
            None,
        ),
        (
            "Instrument Sans woff2 (measured)",
            scratch.join("InstrumentSans.woff2"),
            "InstrumentSans",
            Some("400 700"),
            None,
        ),
        (
            "static ttf",
            root.join("scripts/fixtures/fonts/BentoWeightStatic.ttf"),
            "BentoWeightStatic",
            Some("700"),
            Some("italic"),
        ),
        (
            "static woff2",
            root.join("scripts/fixtures/fonts/BentoWeightStatic.woff2"),
            "BentoWeightStatic",
            None,
            None,
        ),
    ];
    let asset = format!(
        "data:font/ttf;base64,{}",
        STANDARD.encode(fs::read(
            root.join("scripts/fixtures/fonts/BentoWeightVar.ttf")
        )?)
    );

    let browser = Browser::launch()?;
    let mut results = Vec::new();
    let mut page = arrive(&browser, &shell)?;
    for (name, path, family, weight, style) in rows {
        println!("\n{name}\n");
        load_single_text(&mut page)?;
        let chosen = import_font(&mut page, &path)?;
        let arrived = chosen && wait_family(&mut page, family)?;
        let entry = if arrived {
            page.evaluate(&format!(
                "window.bento.doc.fonts.find((f)=>f.family==={})",
                json!(family)
            ))?
        } else {
            json!({})
        };
        let got = json!({"weight": entry.get("weight"), "style": entry.get("style")});
        let want = json!({"weight": weight, "style": style});
        check(
            &mut results,
            arrived && got == want,
            format!("doc.fonts states {want} (got {got})"),
        );
    }

    println!("\nrendering\n");
    let (real400, real700) = width(
        &mut page,
        &[json!({"family": "Bento Weight Embedded", "asset": "weight-test", "weight": "100 900"})],
        &asset,
    )?;
    let (old400, old700) = width(
        &mut page,
        &[json!({"family": "Bento Weight Old", "asset": "weight-test"})],
        &asset,
    )?;
    let ratio = |a: f64, b: f64| (b / a * 100.0).round() / 100.0;
    let real_ratio = ratio(real400, real700);
    let old_ratio = ratio(old400, old700);
    check(
        &mut results,
        real_ratio > 1.4,
        format!("declared 100 900: 700 renders the font's own bold, {real_ratio}x the 400 width"),
    );
    check(
        &mut results,
        old_ratio < 1.1,
        format!("control, declared normal: 700 is faux bold of 400, {old_ratio}x"),
    );
    check(
        &mut results,
        (real400 - old400).abs() < 1.0,
        format!(
            "both render the same 400 ({} vs {}px)",
            real400.round(),
            old400.round()
        ),
    );
    let found = errors(&mut page);
    check(
        &mut results,
        found.is_empty(),
        format!("no page errors ({})", found.join("; ")),
    );
    page.command("Page.close", json!({}))?;
    let _ = fs::remove_dir_all(&scratch);

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let failed = results.len() - passed;
    if machine {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "command":"test-slides-font-weight-browser",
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
            "{failed} slides font-weight browser checks failed"
        )));
    }
    println!(
        "slides fonts: embedded faces declare real weights and 700 renders the font's own bold"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_font_weight_pins_the_complete_original() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(handles("test-slides-font-weight-browser"));
        assert!(!handles("test-slides-recovery-off-browser"));
        assert_eq!(normalized_hash(&root.join(SOURCE)).unwrap(), PIN);
        assert_eq!(raw_hash(&root.join(FONTDATA)).unwrap(), FONTDATA_PIN);
        for (path, pin) in FIXTURES {
            assert_eq!(raw_hash(&root.join(path)).unwrap(), *pin, "{path}");
        }
        assert!(SELECT_FONT.contains("aria-label"));
    }
}
