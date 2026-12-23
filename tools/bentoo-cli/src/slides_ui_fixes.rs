// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides editor-UI fixes rig.
//! The original wrapper is pinned; gradient-stop keys, Mixed fields, sheet
//! capture, ⌘K/⌘G/⌥⌘K, language switching and reader mode run in Chrome.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::{Path, PathBuf},
    thread,
    time::Duration,
};

const SOURCE: &str = "scripts/test-slides-ui-fixes-browser.mjs";
const PIN: &str = "9cdc340aeb0d32e18bdbd211b1af2a60e958f3938ff1c49b8af4d58db4d1c364";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
const BOOT: &str = "!!window.bento?.doc && !!document.querySelector('.ed-props .ed-tabs')";
const READER_BOOT: &str = "!!window.bento?.doc && !!document.querySelector('.ed-topbar') && !document.getElementById('bento-splash')";
const OPEN: &str = "<script type=\"application/bento+json\" id=\"bento-doc\">";
const CLOSE: &str = concat!("</scr", "ipt>");
const INIT: &str = "try{localStorage.setItem('bento-slideshow-started','1')}catch{}";

const ELS: &str = r##"[
  {"id":"a","type":"shape","shape":"rect","x":100,"y":100,"w":200,"h":100,"rotation":0,"opacity":1,"fill":"#ff0000","stroke":"transparent","strokeWidth":0,"radius":0},
  {"id":"b","type":"shape","shape":"rect","x":400,"y":100,"w":300,"h":100,"rotation":0,"opacity":1,"fill":"#ff0000","stroke":"transparent","strokeWidth":0,"radius":0},
  {"id":"g","type":"shape","shape":"rect","x":800,"y":100,"w":200,"h":100,"rotation":0,"opacity":1,"fill":"#ff0000","stroke":"transparent","strokeWidth":0,"radius":0,
   "fillGradient":{"angle":90,"stops":[{"at":0,"color":"#ff0000"},{"at":1,"color":"#0000ff"}]}},
  {"id":"h","type":"shape","shape":"rect","x":800,"y":400,"w":200,"h":100,"rotation":0,"opacity":1,"fill":"#ff0000","stroke":"transparent","strokeWidth":0,"radius":0,
   "fillGradient":{"angle":90,"stops":[{"at":0,"color":"#ff0000"},{"at":0.05,"color":"#00ff00"},{"at":1,"color":"#0000ff"}]}}
]"##;

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}

fn approve(root: &Path) -> io::Result<()> {
    let source = fs::read_to_string(root.join(SOURCE))?;
    let pin = format!(
        "{:x}",
        Sha256::digest(source.replace("\r\n", "\n").as_bytes())
    );
    if pin != PIN {
        return Err(invalid("slides ui-fixes original source changed; review its complete body before updating the pin"));
    }
    let shell = root.join(SHELL).canonicalize().map_err(|_| {
        invalid("slides packaged shell is missing; build it with bentoo build --app slides")
    })?;
    let _ =
        reqwest::Url::from_file_path(&shell).map_err(|_| invalid("invalid packaged shell path"))?;
    Ok(())
}

fn check(results: &mut Vec<(bool, String)>, condition: bool, message: impl Into<String>) {
    let message = message.into();
    println!("  {}    {}", if condition { "ok" } else { "FAIL" }, message);
    results.push((condition, message));
}

fn exceptions(page: &mut Page) -> Vec<String> {
    page.take_events()
        .into_iter()
        .filter(|event| event["method"] == "Runtime.exceptionThrown")
        .map(|event| event["params"]["exceptionDetails"].to_string())
        .collect()
}

fn mouse(page: &mut Page, kind: &str, x: f64, y: f64, buttons: i32) -> io::Result<()> {
    page.command(
        "Input.dispatchMouseEvent",
        json!({
            "type":kind,"x":x,"y":y,"modifiers":0,
            "button":if buttons > 0 || kind == "mouseReleased" { "left" } else { "none" },
            "buttons":buttons,"clickCount":1,"pointerType":"mouse"
        }),
    )?;
    Ok(())
}

fn click_selector(page: &mut Page, selector: &str) -> io::Result<()> {
    let point = page.evaluate(&format!(
        "(()=>{{const e=document.querySelector({});if(!e)return null;e.scrollIntoView({{block:'center',inline:'nearest'}});const r=e.getBoundingClientRect();return {{x:r.x+r.width/2,y:r.y+r.height/2}}}})()",
        json!(selector)
    ))?;
    let (Some(x), Some(y)) = (point["x"].as_f64(), point["y"].as_f64()) else {
        return Err(invalid(format!("missing element {selector}")));
    };
    for kind in ["mouseMoved", "mousePressed", "mouseReleased"] {
        mouse(page, kind, x, y, if kind == "mousePressed" { 1 } else { 0 })?;
    }
    thread::sleep(Duration::from_millis(150));
    Ok(())
}

fn key(
    page: &mut Page,
    name: &str,
    code: &str,
    vk: u32,
    modifiers: u32,
    text: Option<&str>,
) -> io::Result<()> {
    let down = if text.is_some() {
        "keyDown"
    } else {
        "rawKeyDown"
    };
    for kind in [down, "keyUp"] {
        let mut params = json!({
            "type":kind,"key":name,"code":code,
            "windowsVirtualKeyCode":vk,"nativeVirtualKeyCode":vk,
            "modifiers":if kind == down { modifiers } else { 0 }
        });
        if kind == down {
            if let Some(value) = text {
                params["text"] = json!(value);
                params["unmodifiedText"] = json!(value);
            }
        }
        page.command("Input.dispatchKeyEvent", params)?;
    }
    Ok(())
}

fn type_text(page: &mut Page, text: &str) -> io::Result<()> {
    for ch in text.chars() {
        let vk = if ch.is_ascii_alphabetic() {
            ch.to_ascii_uppercase() as u32
        } else if ch == ' ' {
            32
        } else {
            ch as u32
        };
        key(
            page,
            &ch.to_string(),
            &format!("Key{}", ch.to_ascii_uppercase()),
            vk,
            0,
            Some(&ch.to_string()),
        )?;
    }
    Ok(())
}

fn load(page: &mut Page) -> io::Result<()> {
    page.evaluate(&format!(
        "(()=>{{const d=JSON.parse(JSON.stringify(window.bento.doc));d.slides=[{{id:'s1',background:'#ffffff',transition:'none',notes:'',elements:{}}}];return !!window.bento.loadDoc(JSON.stringify(d))}})()",
        ELS
    ))?;
    thread::sleep(Duration::from_millis(300));
    Ok(())
}

fn n(page: &mut Page) -> io::Result<u64> {
    Ok(page
        .evaluate("window.bento.doc.slides[0].elements.length")?
        .as_u64()
        .unwrap_or(0))
}

fn el(page: &mut Page, id: &str) -> io::Result<Value> {
    let v = page.evaluate(&format!(
        "JSON.stringify(window.bento.doc.slides[0].elements.find((e)=>e.id==={})??null)",
        json!(id)
    ))?;
    serde_json::from_str(v.as_str().unwrap_or("null")).map_err(invalid)
}

fn select(page: &mut Page, id: &str, add: bool) -> io::Result<()> {
    page.evaluate(&format!(
        "document.querySelector('.ed-layer[data-id=\"{id}\"]')?.dispatchEvent(new MouseEvent('click',{{bubbles:true,shiftKey:{add}}}));true",
        add = add
    ))?;
    thread::sleep(Duration::from_millis(200));
    Ok(())
}

fn blur(page: &mut Page) -> io::Result<()> {
    page.evaluate("document.activeElement?.blur();true")?;
    Ok(())
}

/// JS expression that resolves the labelled `.ed-mini` input.
fn field_expr(label: &str) -> String {
    format!(
        "(()=>{{const m=[...document.querySelectorAll('.ed-props .ed-layer-block .ed-mini')].find((x)=>[...x.querySelectorAll(':scope > span')].some((s)=>s.textContent.trim()==={}));return m?.querySelector('input')??null}})()",
        json!(label)
    )
}

fn field_value(page: &mut Page, label: &str) -> io::Result<String> {
    Ok(page
        .evaluate(&format!("({})?.value??''", field_expr(label)))?
        .as_str()
        .unwrap_or("")
        .to_string())
}

fn field_focus(page: &mut Page, label: &str) -> io::Result<()> {
    page.evaluate(&format!("({})?.focus();true", field_expr(label)))?;
    Ok(())
}

fn field_fill(page: &mut Page, label: &str, value: &str, enter: bool) -> io::Result<()> {
    page.evaluate(&format!(
        "(()=>{{const e={};if(!e)return false;e.focus();e.value={};e.dispatchEvent(new Event('input',{{bubbles:true}}));e.dispatchEvent(new Event('change',{{bubbles:true}}));return true}})()",
        field_expr(label),
        json!(value)
    ))?;
    if enter {
        key(page, "Enter", "Enter", 13, 0, Some("\r"))?;
    }
    blur(page)?;
    thread::sleep(Duration::from_millis(200));
    Ok(())
}

fn focus_stop(page: &mut Page, selector: &str, index: usize) -> io::Result<()> {
    let ok = page.evaluate(&format!("(()=>{{const e=document.querySelectorAll({})[{}];if(!e)return false;e.focus();return true}})()", json!(selector), index))? == true;
    if !ok {
        return Err(invalid(format!("missing stop {selector}[{index}]")));
    }
    Ok(())
}

fn synthetic(page: &mut Page, expr: &str) -> io::Result<Value> {
    page.evaluate(expr)
}

pub fn handles(command: &str) -> bool {
    command == "test-slides-ui-fixes-browser"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(io::Error::other(format!("unexpected argument: {other}"))),
        }
    }
    approve(root)?;
    let url = reqwest::Url::from_file_path(root.join(SHELL))
        .map_err(|_| invalid("invalid packaged shell path"))?
        .to_string();
    let browser = Browser::launch()?;
    let mut results = Vec::new();
    let mut errors = Vec::new();
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Page.bringToFront", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1440,"height":1000,"deviceScaleFactor":1,"mobile":false}),
    )?;
    page.command(
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source":INIT}),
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
    load(&mut page)?;

    println!("\n1. gradient stops own their keys");
    select(&mut page, "g", false)?;
    let stops = page
        .evaluate("document.querySelectorAll('.ed-props .ed-gradbar-stop').length")?
        .as_u64()
        .unwrap_or(0);
    check(
        &mut results,
        stops == 2,
        format!("the panel shows the two stops ({stops})"),
    );
    focus_stop(&mut page, ".ed-props .ed-gradbar-stop", 0)?;
    key(&mut page, "Backspace", "Backspace", 8, 0, None)?;
    thread::sleep(Duration::from_millis(200));
    let g_stops = el(&mut page, "g")?["fillGradient"]["stops"]
        .as_array()
        .map(|a| a.len())
        .unwrap_or(0) as u64;
    check(
        &mut results,
        n(&mut page)? == 4 && g_stops == 2,
        "Backspace on a stop with two left deletes neither the stop nor the element",
    );
    load(&mut page)?;
    select(&mut page, "g", false)?;
    focus_stop(&mut page, ".ed-props .ed-gradbar-stop", 0)?;
    let gx = el(&mut page, "g")?["x"].clone();
    key(&mut page, "ArrowUp", "ArrowUp", 38, 0, None)?;
    thread::sleep(Duration::from_millis(200));
    let g = el(&mut page, "g")?;
    check(
        &mut results,
        g["x"] == gx && g["y"] == 100,
        "an arrow on a stop does not nudge the element",
    );
    load(&mut page)?;
    select(&mut page, "g", false)?;
    focus_stop(&mut page, ".ed-props .ed-gradbar-stop", 1)?;
    key(&mut page, "Enter", "Enter", 13, 0, Some("\r"))?;
    thread::sleep(Duration::from_millis(100));
    let pressed = page.evaluate("[...document.querySelectorAll('.ed-props .ed-gradbar-stop')].map((x)=>x.getAttribute('aria-pressed')).join(',')")?.as_str().unwrap_or("").to_string();
    check(
        &mut results,
        pressed == "false,true",
        "Enter selects the focused stop",
    );
    select(&mut page, "h", false)?;
    focus_stop(&mut page, ".ed-props .ed-gradbar-stop", 0)?;
    key(&mut page, "ArrowRight", "ArrowRight", 39, 8, None)?;
    thread::sleep(Duration::from_millis(300));
    let ats = el(&mut page, "h")?["fillGradient"]["stops"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|s| s["at"].to_string())
                .collect::<Vec<_>>()
                .join(",")
        })
        .unwrap_or_default();
    check(
        &mut results,
        ats == "0.05,0.1,1",
        format!("Shift+→ moves the stop past its neighbour and the stops re-sort ([{ats}])"),
    );
    let active = page
        .evaluate("document.activeElement?.getAttribute('aria-label')??''")?
        .as_str()
        .unwrap_or("")
        .to_string();
    check(
        &mut results,
        active.contains("10%"),
        format!("focus follows the moved stop, which says where it is ({active})"),
    );
    load(&mut page)?;
    select(&mut page, "g", false)?;
    click_selector(&mut page, ".ed-props .ed-gradchip")?;
    let pop_stops = page
        .evaluate("document.querySelectorAll('.ed-cpop .ed-gradbar-stop').length")?
        .as_u64()
        .unwrap_or(0);
    check(
        &mut results,
        pop_stops == 2,
        "the colour popover shows the stops too",
    );
    focus_stop(&mut page, ".ed-cpop .ed-gradbar-stop", 0)?;
    key(&mut page, "Backspace", "Backspace", 8, 0, None)?;
    key(&mut page, "ArrowLeft", "ArrowLeft", 37, 0, None)?;
    thread::sleep(Duration::from_millis(200));
    check(
        &mut results,
        n(&mut page)? == 4 && el(&mut page, "g")?["x"] == gx,
        "in the popover, Backspace and the arrows leave the element where it is",
    );
    key(&mut page, "Escape", "Escape", 27, 0, None)?;
    thread::sleep(Duration::from_millis(150));

    println!("\n2. Mixed fields work per element");
    load(&mut page)?;
    select(&mut page, "a", false)?;
    select(&mut page, "b", true)?;
    check(
        &mut results,
        field_value(&mut page, "X")?.is_empty(),
        "X differs: the field is empty (Mixed)",
    );
    field_focus(&mut page, "X")?;
    key(&mut page, "ArrowUp", "ArrowUp", 38, 0, None)?;
    blur(&mut page)?;
    thread::sleep(Duration::from_millis(200));
    check(
        &mut results,
        el(&mut page, "a")?["x"] == 101 && el(&mut page, "b")?["x"] == 401,
        format!(
            "↑ steps each element from its own x ({} / {})",
            el(&mut page, "a")?["x"],
            el(&mut page, "b")?["x"]
        ),
    );
    field_fill(&mut page, "W", "*2", true)?;
    check(
        &mut results,
        el(&mut page, "a")?["w"] == 400 && el(&mut page, "b")?["w"] == 600,
        format!(
            "*2 doubles each width ({} / {})",
            el(&mut page, "a")?["w"],
            el(&mut page, "b")?["w"]
        ),
    );
    field_fill(&mut page, "W", "+10", true)?;
    check(
        &mut results,
        el(&mut page, "a")?["w"] == 410 && el(&mut page, "b")?["w"] == 610,
        "+10 adds to each",
    );
    field_fill(&mut page, "W", "50", true)?;
    check(
        &mut results,
        el(&mut page, "a")?["w"] == 50 && el(&mut page, "b")?["w"] == 50,
        "a plain value sets them all",
    );

    println!("\n3. nothing behind a sheet");
    load(&mut page)?;
    blur(&mut page)?;
    key(&mut page, "Escape", "Escape", 27, 0, None)?;
    key(&mut page, "R", "KeyR", 82, 8, Some("R"))?;
    thread::sleep(Duration::from_millis(150));
    check(
        &mut results,
        n(&mut page)? == 4,
        "⇧R is not R: nothing inserted",
    );
    key(&mut page, "?", "Slash", 191, 8, Some("?"))?;
    thread::sleep(Duration::from_millis(200));
    check(
        &mut results,
        page.evaluate("!!document.querySelector('.ed-about-overlay')")? == true,
        "the ? sheet is open",
    );
    for (name, code, vk, ch) in [
        ("r", "KeyR", 82, "r"),
        ("t", "KeyT", 84, "t"),
        ("f", "KeyF", 70, "f"),
    ] {
        key(&mut page, name, code, vk, 0, Some(ch))?;
    }
    select(&mut page, "a", false)?;
    key(&mut page, "A", "KeyA", 65, 8, Some("A"))?;
    thread::sleep(Duration::from_millis(200));
    check(
        &mut results,
        n(&mut page)? == 4,
        format!(
            "R, T, F and ⇧A behind the sheet insert nothing ({} elements)",
            n(&mut page)?
        ),
    );
    key(&mut page, "Escape", "Escape", 27, 0, None)?;
    key(&mut page, "Escape", "Escape", 27, 0, None)?;
    thread::sleep(Duration::from_millis(100));

    println!("\n4. the ⌘K palette");
    blur(&mut page)?;
    key(&mut page, "Escape", "Escape", 27, 0, None)?;
    key(&mut page, "k", "KeyK", 75, 2, Some("k"))?;
    thread::sleep(Duration::from_millis(100));
    type_text(&mut page, "add tab")?;
    synthetic(&mut page, "document.querySelector('.ed-cmdk-input')?.dispatchEvent(new KeyboardEvent('keydown',{key:'Enter',isComposing:true,keyCode:229,bubbles:true,cancelable:true}));true")?;
    thread::sleep(Duration::from_millis(150));
    check(
        &mut results,
        page.evaluate("!!document.querySelector('.ed-cmdk')")? == true && n(&mut page)? == 4,
        "the Enter that ends an IME composition runs nothing",
    );
    key(&mut page, "Escape", "Escape", 27, 0, None)?;
    thread::sleep(Duration::from_millis(100));
    page.evaluate("document.querySelector('[data-cmd=\"undo\"]')?.focus();true")?;
    key(&mut page, "k", "KeyK", 75, 2, Some("k"))?;
    thread::sleep(Duration::from_millis(100));
    key(&mut page, "Escape", "Escape", 27, 0, None)?;
    thread::sleep(Duration::from_millis(100));
    check(
        &mut results,
        page.evaluate("document.activeElement?.getAttribute('data-cmd')==='undo'")? == true,
        "Esc hands focus back to where ⌘K was pressed",
    );

    println!("\n5. ⌘G with nothing to group");
    blur(&mut page)?;
    key(&mut page, "Escape", "Escape", 27, 0, None)?;
    let prevented = synthetic(&mut page, "(()=>{const e=new KeyboardEvent('keydown',{key:'g',code:'KeyG',metaKey:true,ctrlKey:true,bubbles:true,cancelable:true});document.body.dispatchEvent(e);return e.defaultPrevented})()")? == true;
    check(
        &mut results,
        prevented,
        "⌘G is the editor's even when it does nothing (no browser Find next)",
    );

    println!("\n6. ⌥⌘K by letter, by key only when Option made a symbol");
    load(&mut page)?;
    let press = |p: &mut Page, k: &str, code: &str| -> io::Result<()> {
        p.evaluate(&format!(
            "document.body.dispatchEvent(new KeyboardEvent('keydown',{{key:{},code:{},altKey:true,metaKey:true,ctrlKey:true,bubbles:true,cancelable:true}}));true",
            json!(k), json!(code)
        ))?;
        Ok(())
    };
    select(&mut page, "a", false)?;
    press(&mut page, "t", "KeyK")?;
    thread::sleep(Duration::from_millis(150));
    check(
        &mut results,
        el(&mut page, "a")?["component"].is_null(),
        "⌥⌘ on a key that types t does not create a component",
    );
    press(&mut page, "k", "KeyT")?;
    thread::sleep(Duration::from_millis(150));
    check(
        &mut results,
        !el(&mut page, "a")?["component"].is_null(),
        "⌥⌘ on the key that types k does",
    );
    page.evaluate("window.bento.undo();true")?;
    thread::sleep(Duration::from_millis(150));
    select(&mut page, "a", false)?;
    press(&mut page, "˚", "KeyK")?;
    thread::sleep(Duration::from_millis(150));
    check(
        &mut results,
        !el(&mut page, "a")?["component"].is_null(),
        "when Option made a symbol, the physical K decides",
    );
    page.evaluate("window.bento.undo();true")?;
    thread::sleep(Duration::from_millis(150));

    println!("\n7. a language switch does not stack overlays");
    check(
        &mut results,
        page.evaluate("!document.querySelector('.ed-modhint')?.hasAttribute('aria-live')")? == true,
        "the modifier line is not a live region",
    );
    let lang_select = "select[aria-labelledby=\"ed-prefs-lang\"]";
    let mut switched = Vec::new();
    for (lang, code) in [("Deutsch", "de"), ("English", "en")] {
        if page.evaluate(&format!("!document.querySelector({})", json!(lang_select)))? == true {
            key(&mut page, ",", "Comma", 188, 2, Some(","))?;
            let until = std::time::Instant::now() + Duration::from_secs(5);
            while std::time::Instant::now() < until {
                if page.evaluate(&format!("!!document.querySelector({})", json!(lang_select)))?
                    == true
                {
                    break;
                }
                thread::sleep(Duration::from_millis(50));
            }
        }
        let chosen = page.evaluate(&format!(
            "(()=>{{const s=document.querySelector({});const o=[...s.options].find((x)=>x.textContent.trim()==={});if(!o)return false;s.value=o.value;s.dispatchEvent(new Event('change',{{bubbles:true}}));return true}})()",
            json!(lang_select), json!(lang)
        ))? == true;
        thread::sleep(Duration::from_millis(400));
        switched.push(
            chosen
                && page.evaluate(&format!("window.bento.i18n.locale()==={}", json!(code)))? == true,
        );
    }
    check(
        &mut results,
        switched.iter().all(|x| *x),
        format!(
            "the language really switched, twice ({})",
            switched
                .iter()
                .map(|x| x.to_string())
                .collect::<Vec<_>>()
                .join(",")
        ),
    );
    key(&mut page, "Escape", "Escape", 27, 0, None)?;
    thread::sleep(Duration::from_millis(150));
    let counts = page.evaluate("[document.querySelectorAll('body > .ed-hud').length,document.querySelectorAll('.ed-modhint').length]")?;
    check(
        &mut results,
        counts[0] == 1 && counts[1] == 1,
        format!("one transform pill and one modifier line after two switches ({counts})"),
    );

    println!("\n8. a read-only deck");
    let reader_doc = page.evaluate(&format!(
        "(()=>{{const d=JSON.parse(JSON.stringify(window.bento.doc));d.slides=[{{id:'s1',background:'#ffffff',transition:'none',notes:'',elements:{}}}];d.collab={{role:'reader',on:false}};return JSON.stringify(d)}})()",
        ELS
    ))?;
    let doc = reader_doc.as_str().unwrap_or("{}").replace('<', "\\u003c");
    let shell_html = fs::read_to_string(root.join(SHELL))?;
    let at = shell_html
        .find(OPEN)
        .ok_or_else(|| invalid("missing #bento-doc in shell"))?
        + OPEN.len();
    let end = shell_html[at..]
        .find(CLOSE)
        .ok_or_else(|| invalid("missing closing bento-doc script tag"))?
        + at;
    let spliced = format!(
        "{}\n{}\n{}{}",
        &shell_html[..at],
        doc,
        CLOSE,
        &shell_html[end + CLOSE.len()..]
    );
    let dir: PathBuf = std::env::temp_dir().join(format!("bento-ui-fixes-{}", std::process::id()));
    fs::create_dir_all(&dir)?;
    let reader_path = dir.join("reader.bento.html");
    fs::write(&reader_path, spliced)?;
    let reader_url = reqwest::Url::from_file_path(&reader_path)
        .map_err(|_| invalid("invalid reader path"))?
        .to_string();
    let mut reader = browser.page()?;
    reader.command("Page.enable", json!({}))?;
    reader.command("Page.bringToFront", json!({}))?;
    reader.command("Runtime.enable", json!({}))?;
    reader.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1440,"height":1000,"deviceScaleFactor":1,"mobile":false}),
    )?;
    reader.command(
        "Fetch.enable",
        json!({"patterns":[
            {"urlPattern":"http://*","requestStage":"Request"},
            {"urlPattern":"https://*","requestStage":"Request"}
        ]}),
    )?;
    reader.command("Page.navigate", json!({"url":reader_url}))?;
    reader.wait(READER_BOOT)?;
    let is_reader = reader.evaluate("document.body.classList.contains('ed-reader')")? == true;
    check(&mut results, is_reader, "the reader copy is in reader mode");
    reader.evaluate("document.activeElement?.blur();true")?;
    key(&mut reader, "k", "KeyK", 75, 2, Some("k"))?;
    thread::sleep(Duration::from_millis(150));
    let offered = reader.evaluate(
        "[...document.querySelectorAll('.ed-cmdk-list li')].map((x)=>x.dataset.cmd??'')",
    )?;
    let offered = offered
        .as_array()
        .map(|a| a.iter().filter_map(|v| v.as_str()).collect::<Vec<_>>())
        .unwrap_or_default();
    let edit = offered.iter().any(|c| {
        c.starts_with("insert-")
            || [
                "tool-frame",
                "tool-rect",
                "tool-ellipse",
                "tool-line",
                "tool-pen",
                "duplicate",
                "delete",
                "auto-layout",
                "group",
                "ghost-cut",
            ]
            .contains(c)
    });
    check(
        &mut results,
        is_reader && !offered.is_empty() && !edit && offered.contains(&"present"),
        format!(
            "a read-only deck offers no insert or edit, still Present ({})",
            offered.join(" ")
        ),
    );
    errors.extend(exceptions(&mut reader));
    reader.command("Page.close", json!({}))?;
    let _ = fs::remove_dir_all(&dir);

    errors.extend(exceptions(&mut page));
    let note = if errors.is_empty() {
        String::new()
    } else {
        format!(": {}", errors.join(" | "))
    };
    check(
        &mut results,
        errors.is_empty(),
        format!("no page errors{note}"),
    );

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let total = results.len();
    if machine {
        println!(
            "{}",
            json!({"command":"test-slides-ui-fixes-browser","passed":passed,"checks":total,"failures":total-passed})
        );
    }
    println!("\n{passed}/{total} checks passed");
    if passed != total {
        return Err(invalid(format!("{} checks failed", total - passed)));
    }
    Ok(())
}
