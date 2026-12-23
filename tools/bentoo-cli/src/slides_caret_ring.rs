// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides caret-ring browser rig.
//! The original wrapper is pinned; every click, key and clipped screenshot
//! comes from Rust/CDP, without Playwright or a JavaScript host process.
use crate::browser::{Browser, Page};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path, thread, time::Duration};

const SOURCE: &str = "scripts/test-slides-caret-ring-browser.mjs";
const PIN: &str = "6ed866cece14e861b137e2eacd18ab1c9fef31e7bbe1115ccdd4101e24dba2de";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
const TEXT_AT: &str = "(()=>{const inner=document.querySelector('.ed-stage-scale [data-el-id=\"t1\"] .bento-text-inner');const r=document.createRange();r.selectNodeContents(inner.firstChild);const b=r.getBoundingClientRect();return [Math.round(b.left*100)/100,Math.round(b.top*100)/100]})()";
const MEASURE: &str = r#"(()=>{const inner=document.querySelector('.ed-stage-scale [data-el-id="t1"] .bento-text-inner');const sel=getSelection(),rg=sel.getRangeAt(0);const r=rg.getClientRects()[0]??rg.getBoundingClientRect();const ir=inner.getBoundingClientRect(),cs=getComputedStyle(inner);const mid=r.top+r.height/2;const over=(x)=>document.elementsFromPoint(x,mid).filter((e)=>e.closest?.('.moveable-control-box')).length;const box=document.querySelector('.ed-stage-scale .moveable-control-box');return {editing:inner.isContentEditable&&document.activeElement===inner,collapsed:rg.collapsed&&rg.startOffset===0,caret:[r.left,r.top,r.height],innerLeft:ir.left,shadow:cs.boxShadow,outline:cs.outlineStyle,offset:parseFloat(cs.outlineOffset),boxVisible:box?getComputedStyle(box).visibility:'none',overCaret:over(r.left+0.25)+over(r.left-0.75)}})()"#;
const BLUE_COUNT: &str = r#"(async(b64)=>{const img=new Image();img.src='data:image/png;base64,'+b64;await img.decode();const c=document.createElement('canvas');c.width=img.width;c.height=img.height;const x=c.getContext('2d');x.drawImage(img,0,0);const d=x.getImageData(0,0,img.width,img.height).data;let n=0;for(let i=0;i<d.length;i+=4)if(d[i+2]-d[i]>60&&d[i+2]>150)n++;return n})"#;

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
            "slides caret-ring original source changed; review its complete body before updating the pin",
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

fn arrive(browser: &Browser, shell: &str, theme: &str) -> io::Result<Page> {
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
    page.wait("!!window.bento?.doc")?;
    let setup = format!(
        "(()=>{{document.documentElement.dataset.theme={};const d=JSON.parse(JSON.stringify(window.bento.doc));d.slides=[{{id:'s1',background:'#ffffff',elements:[{{id:'t1',type:'text',x:200,y:200,w:600,h:200,rotation:0,opacity:1,html:'First line<br>Second line',fontSize:40,color:'#1e2a3a'}}]}}];window.bento.loadDoc(JSON.stringify(d));return true}})()",
        json!(theme)
    );
    page.evaluate(&setup)?;
    thread::sleep(Duration::from_millis(400));
    Ok(page)
}

fn key(page: &mut Page, kind: &str, name: &str, code: &str, vk: u32) -> io::Result<()> {
    page.command(
        "Input.dispatchKeyEvent",
        json!({"type":kind,"key":name,"code":code,
               "windowsVirtualKeyCode":vk,"nativeVirtualKeyCode":vk,"modifiers":0}),
    )?;
    Ok(())
}

fn mouse(
    page: &mut Page,
    kind: &str,
    x: f64,
    y: f64,
    buttons: u32,
    click_count: u32,
) -> io::Result<()> {
    page.command(
        "Input.dispatchMouseEvent",
        json!({
            "type":kind,
            "x":x,
            "y":y,
            "button":if kind == "mouseMoved" { "none" } else { "left" },
            "buttons":buttons,
            "clickCount":click_count,
            "pointerType":"mouse"
        }),
    )?;
    Ok(())
}

fn click_at(page: &mut Page, x: f64, y: f64, double: bool) -> io::Result<()> {
    mouse(page, "mouseMoved", x, y, 0, 1)?;
    let counts: &[u32] = if double { &[1, 2] } else { &[1] };
    for &count in counts {
        mouse(page, "mousePressed", x, y, 1, count)?;
        mouse(page, "mouseReleased", x, y, 0, count)?;
    }
    Ok(())
}

fn text_at(page: &mut Page) -> io::Result<(f64, f64)> {
    let value = page.evaluate(TEXT_AT)?;
    Ok((
        value[0].as_f64().unwrap_or_default(),
        value[1].as_f64().unwrap_or_default(),
    ))
}

fn checks(results: &mut Vec<(bool, String)>, condition: bool, message: impl Into<String>) {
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

fn scenario(browser: &Browser, shell: &str, theme: &str) -> io::Result<Vec<(bool, String)>> {
    let mut results = Vec::new();
    println!("\n{theme}\n");
    let mut page = arrive(browser, shell, theme)?;
    let before = text_at(&mut page)?;
    let node = page.evaluate(
        "(()=>{const b=document.querySelector('.ed-stage-scale [data-el-id=\"t1\"]')?.getBoundingClientRect();if(!b)return null;return {x:b.x,y:b.y}})()",
    )?;
    let px = node["x"]
        .as_f64()
        .ok_or_else(|| invalid("text box has no x"))?
        + 80.0;
    let py = node["y"]
        .as_f64()
        .ok_or_else(|| invalid("text box has no y"))?
        + 20.0;
    click_at(&mut page, px, py, true)?;
    thread::sleep(Duration::from_millis(250));
    key(&mut page, "rawKeyDown", "ArrowLeft", "ArrowLeft", 37)?;
    key(&mut page, "keyUp", "ArrowLeft", "ArrowLeft", 37)?;
    thread::sleep(Duration::from_millis(250));
    let m = page.evaluate(MEASURE)?;
    checks(
        &mut results,
        m["editing"].as_bool().unwrap_or(false) && m["collapsed"].as_bool().unwrap_or(false),
        "a real double-click enters editing, and ← puts the caret at the start",
    );
    let caret_x = m["caret"][0].as_f64().unwrap_or_default();
    let caret_y = m["caret"][1].as_f64().unwrap_or_default();
    let caret_h = m["caret"][2].as_f64().unwrap_or_default();
    let inner_left = m["innerLeft"].as_f64().unwrap_or_default();
    checks(
        &mut results,
        (caret_x - inner_left).abs() < 0.6,
        format!("the caret is at the text box's left edge (caret {caret_x}, edge {inner_left})"),
    );
    let shadow = m["shadow"].as_str().unwrap_or("").to_string();
    let outline = m["outline"].as_str().unwrap_or("").to_string();
    let offset = m["offset"].as_f64().unwrap_or_default();
    checks(
        &mut results,
        shadow == "none" && outline == "solid" && offset >= 2.0,
        format!("the ring is an outline held {offset}px off the box, no hugging shadow ({shadow})"),
    );
    let box_visible = m["boxVisible"].as_str().unwrap_or("").to_string();
    let over_caret = m["overCaret"].as_i64().unwrap_or_default();
    checks(
        &mut results,
        box_visible == "hidden" && over_caret == 0,
        format!("Moveable's leftover lines are not drawn over the caret ({box_visible}, {over_caret} hits)"),
    );
    let shot = page.command(
        "Page.captureScreenshot",
        json!({"format":"png","clip":{
            "x":caret_x - 2.0,"y":caret_y + 3.0,
            "width":2,"height":(caret_h - 6.0).max(4.0),"scale":1
        }}),
    )?;
    let b64 = shot["data"]
        .as_str()
        .ok_or_else(|| invalid("Page.captureScreenshot returned no data"))?;
    let blue = page.evaluate(&format!("{BLUE_COUNT}({})", json!(b64)))?;
    let blue = blue.as_i64().unwrap_or_default();
    checks(
        &mut results,
        blue == 0,
        format!("no ring-blue pixel in the strip beside the caret ({blue})"),
    );
    let during = text_at(&mut page)?;
    checks(
        &mut results,
        during == before,
        format!(
            "the text did not move when editing started ({:?} -> {:?})",
            before, during
        ),
    );
    key(&mut page, "rawKeyDown", "Escape", "Escape", 27)?;
    key(&mut page, "keyUp", "Escape", "Escape", 27)?;
    thread::sleep(Duration::from_millis(200));
    click_at(&mut page, px, py, false)?;
    thread::sleep(Duration::from_millis(250));
    let back = page.evaluate(
        "(()=>{const b=document.querySelector('.ed-stage-scale .moveable-control-box');return b?getComputedStyle(b).visibility:'none'})()",
    )?;
    let back = back.as_str().unwrap_or("").to_string();
    checks(
        &mut results,
        back == "visible",
        format!("after the edit, the selected box shows its controls again ({back})"),
    );
    let found = errors(&mut page);
    checks(
        &mut results,
        found.is_empty(),
        if found.is_empty() {
            "no page errors".to_string()
        } else {
            format!("no page errors: {}", found.join("; "))
        },
    );
    page.command("Page.close", json!({}))?;
    Ok(results)
}

pub fn handles(command: &str) -> bool {
    command == "test-slides-caret-ring-browser"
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
    for theme in ["light", "dark"] {
        results.extend(scenario(&browser, &shell, theme)?);
    }
    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let failed = results.len() - passed;
    if machine {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "command":"test-slides-caret-ring-browser",
                "shell":shell,
                "shell_sha256":shell_hash,
                "original_source_sha256":PIN,
                "themes":["light","dark"],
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
            "{failed} slides caret-ring browser checks failed"
        )));
    }
    println!("slides caret at line start: outline ring, hidden control box, clean pixel strip");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_caret_ring_pins_the_complete_original() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(handles("test-slides-caret-ring-browser"));
        assert!(!handles("test-slides-minimal-doc-browser"));
        assert_eq!(normalized_hash(&root.join(SOURCE)).unwrap(), PIN);
        assert!(BLUE_COUNT.contains("getImageData"));
    }
}
