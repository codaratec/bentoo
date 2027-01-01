// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native counterpart of the packaged dash first-run browser rig.
//! The original wrapper is pinned; the stored-language boot, the pixel-audit
//! locale sweep, the formula dialog, new sheet names, keyboard traversal and
//! the sheet-tab caption are measured in Chrome over CDP.
use crate::browser::{Browser, Page};
use regex::Regex;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const SOURCE: &str = "scripts/test-dash-firstrun-browser.mjs";
const PIN: &str = "d06ccda75e624f076778f7544a3faa74563811975ffb4a782ba9ea726936b3b3";
const SHELL: &str = "dash/dist-single/Bento_Dash.bento.html";
const CLEAR: &str = "try{localStorage.clear();sessionStorage.clear()}catch{}";

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}

fn approve(root: &Path) -> io::Result<String> {
    let source = fs::read_to_string(root.join(SOURCE))?;
    let pin = format!(
        "{:x}",
        Sha256::digest(source.replace("\r\n", "\n").as_bytes())
    );
    if pin != PIN {
        return Err(invalid(
            "dash first-run original source changed; review its complete body before updating the pin",
        ));
    }
    let shell = root.join(SHELL).canonicalize().map_err(|_| {
        invalid("dash packaged shell is missing; build it with bentoo build --app dash")
    })?;
    Ok(reqwest::Url::from_file_path(&shell)
        .map_err(|_| invalid("invalid packaged shell path"))?
        .to_string())
}

fn check(results: &mut Vec<(bool, String)>, condition: bool, message: impl Into<String>) {
    let message = message.into();
    println!(
        "  {}    {}",
        if condition { "ok" } else { "FAIL" },
        message
    );
    results.push((condition, message));
}

fn sleep(ms: u64) {
    thread::sleep(Duration::from_millis(ms));
}

fn exceptions(page: &mut Page) -> Vec<String> {
    page.take_events()
        .into_iter()
        .filter(|event| event["method"] == "Runtime.exceptionThrown")
        .map(|event| {
            let details = &event["params"]["exceptionDetails"];
            details["exception"]["description"]
                .as_str()
                .or_else(|| details["text"].as_str())
                .unwrap_or("exception")
                .to_string()
        })
        .collect()
}

fn modifier(name: &str) -> Option<(&'static str, &'static str, u32, u32)> {
    match name {
        "Shift" => Some(("Shift", "ShiftLeft", 16, 8)),
        "Control" => Some(("Control", "ControlLeft", 17, 2)),
        "Meta" => Some(("Meta", "MetaLeft", 91, 4)),
        "Alt" => Some(("Alt", "AltLeft", 18, 1)),
        _ => None,
    }
}

fn key_event(
    page: &mut Page,
    kind: &str,
    key: &str,
    code: &str,
    vk: u32,
    modifiers: u32,
) -> io::Result<()> {
    page.command(
        "Input.dispatchKeyEvent",
        json!({"type":kind,"key":key,"code":code,"windowsVirtualKeyCode":vk,"nativeVirtualKeyCode":vk,"modifiers":modifiers}),
    )?;
    Ok(())
}

fn hold_modifiers(page: &mut Page, names: &[&str]) -> io::Result<u32> {
    let mut mask = 0u32;
    for name in names {
        let (key, code, vk, bit) =
            modifier(name).ok_or_else(|| invalid(format!("unknown modifier {name}")))?;
        mask |= bit;
        key_event(page, "rawKeyDown", key, code, vk, mask)?;
    }
    Ok(mask)
}

fn release_modifiers(page: &mut Page, names: &[&str], mut mask: u32) {
    for name in names.iter().rev() {
        if let Some((key, code, vk, bit)) = modifier(name) {
            mask &= !bit;
            let _ = key_event(page, "keyUp", key, code, vk, mask);
        }
    }
}

fn named_key(key: &str) -> io::Result<(&'static str, &'static str, u32)> {
    match key {
        "Tab" => Ok(("Tab", "Tab", 9)),
        "Enter" => Ok(("Enter", "Enter", 13)),
        "Escape" => Ok(("Escape", "Escape", 27)),
        "ArrowDown" => Ok(("ArrowDown", "ArrowDown", 40)),
        "End" => Ok(("End", "End", 35)),
        "F2" => Ok(("F2", "F2", 113)),
        "F6" => Ok(("F6", "F6", 117)),
        other => Err(invalid(format!("unsupported key {other}"))),
    }
}

fn press(page: &mut Page, combo: &str) -> io::Result<()> {
    if let Some((rest, main)) = combo.rsplit_once('+') {
        let mods: Vec<&str> = rest.split('+').collect();
        let mask = hold_modifiers(page, &mods)?;
        let (name, code, vk) = named_key(main)?;
        key_event(page, "rawKeyDown", name, code, vk, mask)?;
        key_event(page, "keyUp", name, code, vk, mask)?;
        release_modifiers(page, &mods, mask);
        return Ok(());
    }
    let (name, code, vk) = named_key(combo)?;
    if combo == "Enter" {
        page.command(
            "Input.dispatchKeyEvent",
            json!({"type":"keyDown","key":"Enter","code":"Enter","windowsVirtualKeyCode":13,"nativeVirtualKeyCode":13,"text":"\r","unmodifiedText":"\r","modifiers":0}),
        )?;
    } else {
        key_event(page, "rawKeyDown", name, code, vk, 0)?;
    }
    key_event(page, "keyUp", name, code, vk, 0)?;
    Ok(())
}

fn mouse_event(page: &mut Page, kind: &str, x: f64, y: f64) -> io::Result<()> {
    let (button, buttons, clicks) = match kind {
        "mousePressed" | "mouseReleased" => ("left", if kind == "mousePressed" { 1 } else { 0 }, 1),
        _ => ("none", 0, 0),
    };
    page.command(
        "Input.dispatchMouseEvent",
        json!({"type":kind,"x":x,"y":y,"button":button,"buttons":buttons,"clickCount":clicks,"modifiers":0,"pointerType":"mouse"}),
    )?;
    Ok(())
}

fn click_expr(page: &mut Page, expression: &str) -> io::Result<()> {
    let until = Instant::now() + Duration::from_secs(8);
    let point = loop {
        let value = page.evaluate(&format!(
            "(()=>{{const e={expression};if(!e)return null;const r=e.getBoundingClientRect();if(!r.width||!r.height||getComputedStyle(e).display==='none'||getComputedStyle(e).visibility==='hidden')return null;e.scrollIntoView({{block:'center',inline:'center'}});const q=e.getBoundingClientRect();return {{x:q.x+q.width/2,y:q.y+q.height/2}}}})()"
        ))?;
        if let (Some(x), Some(y)) = (value["x"].as_f64(), value["y"].as_f64()) {
            break (x, y);
        }
        if Instant::now() >= until {
            return Err(invalid(format!("missing visible element {expression}")));
        }
        sleep(50);
    };
    mouse_event(page, "mouseMoved", point.0, point.1)?;
    mouse_event(page, "mousePressed", point.0, point.1)?;
    mouse_event(page, "mouseReleased", point.0, point.1)?;
    sleep(40);
    Ok(())
}

fn click_sel(page: &mut Page, selector: &str) -> io::Result<()> {
    click_expr(page, &format!("document.querySelector({})", json!(selector)))
}

fn click_nth(page: &mut Page, selector: &str, index: usize) -> io::Result<()> {
    click_expr(
        page,
        &format!(
            "document.querySelectorAll({})[{index}]",
            json!(selector)
        ),
    )
}

fn fill_sel(page: &mut Page, selector: &str, value: &str) -> io::Result<()> {
    page.evaluate(&format!(
        r#"(()=>{{const el=document.querySelector({sel});if(!el)throw new Error('missing '+{sel});el.focus();const p=el.tagName==='TEXTAREA'?HTMLTextAreaElement.prototype:HTMLInputElement.prototype;Object.getOwnPropertyDescriptor(p,'value').set.call(el,{val});el.dispatchEvent(new Event('input',{{bubbles:true}}));return true}})()"#,
        sel = json!(selector),
        val = json!(value)
    ))?;
    Ok(())
}

fn type_sequentially(page: &mut Page, selector: &str, text: &str) -> io::Result<()> {
    for ch in text.chars() {
        page.evaluate(&format!(
            r#"(()=>{{const el=document.querySelector({sel});if(!el)throw new Error('missing '+{sel});el.focus();const p=el.tagName==='TEXTAREA'?HTMLTextAreaElement.prototype:HTMLInputElement.prototype;const set=Object.getOwnPropertyDescriptor(p,'value').set;set.call(el,el.value+{piece});el.dispatchEvent(new Event('input',{{bubbles:true}}));return true}})()"#,
            sel = json!(selector),
            piece = json!(ch.to_string())
        ))?;
    }
    Ok(())
}

fn text_content(page: &mut Page, selector: &str) -> io::Result<String> {
    Ok(page
        .evaluate(&format!(
            "(()=>{{const e=document.querySelector({s});return e?e.textContent:''}})()",
            s = json!(selector)
        ))?
        .as_str()
        .unwrap_or("")
        .to_string())
}

fn input_value(page: &mut Page, selector: &str) -> io::Result<String> {
    Ok(page
        .evaluate(&format!(
            "(()=>{{const e=document.querySelector({s});return e?e.value:''}})()",
            s = json!(selector)
        ))?
        .as_str()
        .unwrap_or("")
        .to_string())
}

fn all_texts(page: &mut Page, selector: &str) -> io::Result<Vec<String>> {
    let value = page.evaluate(&format!(
        "[...document.querySelectorAll({s})].map(e=>e.textContent)",
        s = json!(selector)
    ))?;
    Ok(value
        .as_array()
        .into_iter()
        .flatten()
        .map(|v| v.as_str().unwrap_or("").to_string())
        .collect())
}

fn is_visible(page: &mut Page, selector: &str) -> io::Result<bool> {
    Ok(page.evaluate(&format!(
        "(()=>{{const e=document.querySelector({s});if(!e)return false;const r=e.getBoundingClientRect();const c=getComputedStyle(e);return r.width>0&&r.height>0&&c.display!=='none'&&c.visibility!=='hidden'}})()",
        s = json!(selector)
    ))? == true)
}

fn is_disabled(page: &mut Page, selector: &str) -> io::Result<bool> {
    Ok(page.evaluate(&format!(
        "(()=>{{const e=document.querySelector({s});return !!e&&(e.disabled===true||e.getAttribute('aria-disabled')==='true')}})()",
        s = json!(selector)
    ))? == true)
}

fn wait_for(page: &mut Page, expression: &str, secs: u64) -> io::Result<bool> {
    let until = Instant::now() + Duration::from_secs(secs);
    loop {
        if page.evaluate(expression)? == true {
            return Ok(true);
        }
        if Instant::now() >= until {
            return Ok(false);
        }
        sleep(50);
    }
}

fn ps(source: &str) -> String {
    let mut out = String::from("⟦");
    for ch in source.chars() {
        let mapped = match ch {
            'a' => 'à',
            'e' => 'ē',
            'i' => 'ï',
            'o' => 'ő',
            'u' => 'ū',
            'c' => 'ĉ',
            'n' => 'ñ',
            's' => 'š',
            'y' => 'ý',
            'A' => 'Å',
            'E' => 'Ê',
            'I' => 'Ì',
            'O' => 'Ø',
            'U' => 'Ü',
            'C' => 'Ç',
            'N' => 'Ñ',
            'S' => 'Š',
            'Y' => 'Ÿ',
            other => other,
        };
        out.push(mapped);
    }
    out.push('⟧');
    out
}

fn swept(value: &str) -> bool {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return false;
    }
    let mut outside = String::new();
    let mut inside = false;
    for ch in trimmed.chars() {
        if ch == '⟦' {
            inside = true;
            continue;
        }
        if ch == '⟧' {
            inside = false;
            continue;
        }
        if !inside {
            outside.push(ch);
        }
    }
    outside.chars().all(|ch| {
        ch.is_whitespace()
            || matches!(
                ch,
                '·' | '.' | ',' | ':' | ';' | '(' | ')' | '0'..='9' | '£' | '$' | '%' | '-'
            )
    })
}

struct Scratch(PathBuf);
impl Scratch {
    fn new(prefix: &str) -> io::Result<Self> {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(invalid)?
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "bentoo-native-{prefix}-{}-{nonce}",
            std::process::id()
        ));
        fs::create_dir(&path)?;
        Ok(Self(path))
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        if self.0.parent() == Some(std::env::temp_dir().as_path())
            && self
                .0
                .file_name()
                .is_some_and(|s| s.to_string_lossy().starts_with("bentoo-native-dash-firstrun-"))
        {
            for _ in 0..10 {
                if fs::remove_dir_all(&self.0).is_ok() {
                    break;
                }
                thread::sleep(Duration::from_millis(30));
            }
        }
    }
}

fn fresh_dir(base: &Path, name: &str) -> io::Result<PathBuf> {
    let dir = base.join(name);
    if dir.exists() {
        fs::remove_dir_all(&dir)?;
    }
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

fn download_after(page: &mut Page, dir: &Path, action: &str) -> io::Result<Option<PathBuf>> {
    page.command(
        "Browser.setDownloadBehavior",
        json!({"behavior":"allow","downloadPath":dir}),
    )?;
    page.evaluate(action)?;
    let until = Instant::now() + Duration::from_secs(15);
    let mut last_size = 0u64;
    loop {
        if let Ok(entries) = fs::read_dir(dir) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                if name.ends_with(".crdownload") {
                    continue;
                }
                if let Ok(meta) = entry.metadata() {
                    let size = meta.len();
                    if meta.is_file()
                        && size > 0
                        && size == last_size
                        && !dir.join(format!("{name}.crdownload")).exists()
                    {
                        return Ok(Some(entry.path()));
                    }
                    last_size = size;
                }
            }
        }
        if Instant::now() >= until {
            return Ok(None);
        }
        sleep(40);
    }
}

fn choose_file(page: &mut Page, selector: &str, path: &Path) -> io::Result<()> {
    page.command(
        "Page.setInterceptFileChooserDialog",
        json!({"enabled":true}),
    )?;
    page.clear_file_chooser();
    let result = page.command(
        "Runtime.evaluate",
        json!({"expression":format!("(()=>{{const e=document.querySelector({});if(!e)throw new Error('missing');e.click();return true}})()", json!(selector)), "userGesture":true, "returnByValue":true, "awaitPromise":true}),
    )?;
    if result.get("exceptionDetails").is_some() {
        return Err(invalid(format!(
            "file chooser action failed: {}",
            result["exceptionDetails"]
        )));
    }
    let until = Instant::now() + Duration::from_secs(8);
    loop {
        if page.take_file_chooser_event() {
            break;
        }
        if Instant::now() >= until {
            return Err(invalid("file chooser did not open"));
        }
        page.evaluate("new Promise(r=>setTimeout(r,20))")?;
    }
    let node = page
        .take_file_chooser()
        .ok_or_else(|| invalid("file chooser opened without a backend node"))?;
    page.command(
        "DOM.setFileInputFiles",
        json!({"backendNodeId":node,"files":[path.to_string_lossy()]}),
    )?;
    Ok(())
}

fn findings(page: &mut Page) -> io::Result<Vec<String>> {
    let value = page.evaluate(
        r#"(()=>[...document.querySelectorAll('.dx-findings li, .dx-findings p, .dx-findings > *')].map(e=>e.textContent.replace(/^●\s*/,'').trim()).filter(s=>s&&s!=='●'))()"#,
    )?;
    Ok(value
        .as_array()
        .into_iter()
        .flatten()
        .map(|v| v.as_str().unwrap_or("").to_string())
        .collect())
}

fn open(
    browser: &Browser,
    shell: &str,
    lang: Option<&str>,
    w: u32,
    h: u32,
    dev3d: bool,
) -> io::Result<(Page, bool)> {
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Page.bringToFront", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.set_mock_routes(vec![])?;
    page.command(
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source":CLEAR}),
    )?;
    if let Some(tag) = lang {
        page.command(
            "Page.addScriptToEvaluateOnNewDocument",
            json!({"source":format!("try{{localStorage.setItem('bento-lang',{})}}catch{{}}", json!(tag))}),
        )?;
    }
    if dev3d {
        page.command(
            "Page.addScriptToEvaluateOnNewDocument",
            json!({"source":"try{localStorage.setItem('bento-dash-dev-3d','on')}catch{}"}),
        )?;
    }
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":w,"height":h,"deviceScaleFactor":1,"mobile":false,"screenWidth":w,"screenHeight":h}),
    )?;
    page.set_auto_dismiss_dialogs(true);
    page.command("Page.navigate", json!({"url":shell}))?;
    let booted = wait_for(
        &mut page,
        "!!window.bento?.doc && !!document.querySelector('.dg-cell')",
        8,
    )?;
    sleep(200);
    Ok((page, booted))
}

fn close_page(page: &mut Page) {
    let _ = page.command("Page.close", json!({}));
}

fn where_now(page: &mut Page) -> io::Result<Value> {
    page.evaluate(
        r#"(()=>{const el=document.activeElement;const s=el?getComputedStyle(el):null;const probe=document.createElement('div');probe.style.color=getComputedStyle(document.documentElement).getPropertyValue('--accent-ink');document.body.append(probe);const ink=getComputedStyle(probe).color;probe.remove();const region=!el||el===document.body?'body':el.closest('.dx-bar')?'top':el.closest('.dx-formula')?'formula':el.closest('.dg-scroll')?'grid':el.closest('.dp-panel')?'panel':el.closest('.dx-tabs')?'tabs':'other';const ringed=!!s&&s.outlineStyle==='solid'&&s.outlineWidth==='2px'&&s.outlineColor===ink&&el.matches(':focus-visible');const cursor=!!el&&el.classList.contains('dg-cursor');const control=!!el&&el.matches('button, input, select, textarea, a[href], [tabindex]');return {region,ringed,cursor,control,tag:el?.tagName,cls:String(el?.className??'').split(' ')[0],text:(el?.textContent??'').trim().slice(0,20)}})()"#,
    )
}

fn total_options(page: &mut Page) -> io::Result<Option<Vec<String>>> {
    let value = page.evaluate(
        "(()=>{const sel=[...document.querySelectorAll('.dp-panel select')].find(s=>[...s.options].some(o=>o.value==='sum'));return sel?[...sel.options].map(o=>o.textContent):null})()",
    )?;
    if value.is_null() {
        return Ok(None);
    }
    Ok(Some(
        value
            .as_array()
            .into_iter()
            .flatten()
            .map(|v| v.as_str().unwrap_or("").to_string())
            .collect(),
    ))
}

fn section(
    results: &mut Vec<(bool, String)>,
    run: impl FnOnce(&mut Vec<(bool, String)>) -> io::Result<()>,
) {
    if let Err(error) = run(results) {
        let first = error.to_string().lines().next().unwrap_or("").to_string();
        check(results, false, format!("the block ran to the end ({first})"));
    }
}

pub fn handles(command: &str) -> bool {
    command == "test-dash-firstrun-browser"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(invalid(format!("unexpected argument: {other}"))),
        }
    }
    let shell = approve(root)?;
    let scratch = Scratch::new("dash-firstrun")?;
    let browser = Browser::launch()?;
    let mut results = vec![];

    // 1 - a stored language tag cannot stop boot
    println!("\n1. a stored language tag cannot stop boot\n");
    for tag in ["x-pseudo", "en_US!!", "not a tag"] {
        let (mut page, booted) = open(&browser, &shell, Some(tag), 1440, 900, false)?;
        let mut errors = vec![];
        let r = page.evaluate(&format!(
            r#"(()=>{{let threw=false;try{{new Intl.NumberFormat({tag})}}catch{{threw=true}}const money=[...document.querySelectorAll('.dg-cell')].map(c=>c.textContent).find(s=>/\d{{1,3}}[,.\s ]?\d{{3}}/.test(s??''))??'';return {{threw,stored:localStorage.getItem('bento-lang'),refused:/could not start/i.test(document.body.innerText),money}}}})()"#,
            tag = json!(tag)
        ))?;
        errors.extend(exceptions(&mut page));
        check(
            &mut results,
            r["threw"].as_bool() == Some(true),
            format!("control: Intl.NumberFormat({}) throws in this browser", json!(tag)),
        );
        check(
            &mut results,
            r["stored"].as_str() == Some(tag),
            format!("the tag really is stored ({})", r["stored"]),
        );
        let refused = r["refused"].as_bool() == Some(true);
        check(
            &mut results,
            booted && !refused && errors.is_empty(),
            format!(
                "with {} stored the workbook opens (booted={booted}, refused={refused}, errors={})",
                json!(tag),
                if errors.is_empty() {
                    "none".to_string()
                } else {
                    errors.join(" | ")
                }
            ),
        );
        let money = r["money"].as_str().unwrap_or("").to_string();
        check(
            &mut results,
            !money.is_empty(),
            format!(
                "and its numbers are formatted ({})",
                if money.is_empty() { "none found" } else { &money }
            ),
        );
        close_page(&mut page);
    }

    // 2 - the audit locale, and the strings it exposed
    println!("\n2. the audit locale, and the strings it exposed\n");
    section(&mut results, |results| {
        let (mut page, _) = open(&browser, &shell, Some("x-pseudo"), 1440, 900, true)?;
        let mut errors = vec![];
        let formula_label = text_content(&mut page, "[data-act=\"formula\"] span")?;
        check(
            results,
            formula_label == ps("Formula"),
            format!("control: the audit locale is active (top bar reads {formula_label})"),
        );

        click_nth(
            &mut page,
            ".dg-cell[role=\"gridcell\"][data-col=\"value\"]",
            0,
        )?;
        sleep(200);
        let total = total_options(&mut page)?;
        check(
            results,
            total
                .as_ref()
                .is_some_and(|t| t.len() >= 6 && t.iter().all(|s| swept(s))),
            format!(
                "every Total option is swept ({})",
                total
                    .as_ref()
                    .map(|t| t.join(" / "))
                    .unwrap_or_else(|| "null".to_string())
            ),
        );
        let foot = text_content(&mut page, ".dg-agg")?;
        check(
            results,
            swept(&foot),
            format!("the footer total's label is swept ({foot})"),
        );

        click_sel(&mut page, "[data-act=\"chart\"]")?;
        sleep(300);
        let kind2d = text_content(&mut page, ".dx-chart-kind")?;
        check(
            results,
            swept(&kind2d),
            format!("the chart kind button is swept ({kind2d})"),
        );
        click_sel(&mut page, "[data-act=\"viz3d\"]")?;
        sleep(400);
        let kind3d = text_content(&mut page, ".dx-chart-kind")?;
        let head3d = text_content(&mut page, ".dx-chart-title")?;
        check(
            results,
            swept(&kind3d),
            format!("the 3D kind button is swept ({kind3d})"),
        );
        check(
            results,
            head3d.starts_with('⟦'),
            format!("the 3D heading's kind is swept ({head3d})"),
        );

        let xlsx_dir = fresh_dir(&scratch.0, "xlsx")?;
        let xlsx = download_after(
            &mut page,
            &xlsx_dir,
            "document.querySelector('[data-act=\"export-xlsx\"]').click()",
        )?
        .ok_or_else(|| invalid("xlsx export download did not arrive"))?;
        choose_file(&mut page, "[data-act=\"import-xlsx\"]", &xlsx)?;
        sleep(800);
        let xl = findings(&mut page)?;
        check(
            results,
            !xl.is_empty(),
            format!(
                "control: the xlsx round trip produced notices to read ({})",
                xl.len()
            ),
        );
        check(
            results,
            !xl.is_empty() && xl.iter().all(|s| swept(s)),
            format!(
                "every xlsx notice is swept{}",
                xl.iter()
                    .filter(|s| !swept(s))
                    .map(|s| format!("\n          unswept: {s}"))
                    .collect::<String>()
            ),
        );

        let csv_dir = fresh_dir(&scratch.0, "csv")?;
        let csv_file: PathBuf = csv_dir.join("odd.csv");
        fs::write(&csv_file, "a,a,b\n1,2,3\n4,5\n6,7,8\n")?;
        choose_file(&mut page, "[data-act=\"import\"]", &csv_file)?;
        sleep(800);
        let csv = findings(&mut page)?;
        check(
            results,
            csv.len() >= 2,
            format!(
                "control: the CSV import produced notices to read ({})",
                csv.len()
            ),
        );
        check(
            results,
            csv.len() >= 2 && csv.iter().all(|s| swept(s)),
            format!(
                "every CSV notice is swept{}",
                csv.iter()
                    .filter(|s| !swept(s))
                    .map(|s| format!("\n          unswept: {s}"))
                    .collect::<String>()
            ),
        );

        errors.extend(exceptions(&mut page));
        check(
            results,
            errors.is_empty(),
            format!(
                "no page errors in the audit locale ({})",
                if errors.is_empty() {
                    "none".to_string()
                } else {
                    errors.join(" | ")
                }
            ),
        );
        close_page(&mut page);
        Ok(())
    });

    section(&mut results, |results| {
        let (mut page, _) = open(&browser, &shell, Some("x-pseudo"), 1440, 900, false)?;
        click_sel(&mut page, "[data-act=\"formula\"]")?;
        sleep(200);
        fill_sel(&mut page, ".dx-ask-in", "Value * 2 +")?;
        sleep(100);
        let err = text_content(&mut page, ".dx-ask-err")?;
        let heads = all_texts(&mut page, ".dx-fn-h")?;
        check(
            results,
            swept(&err),
            format!("the formula dialog's syntax error is swept ({err})"),
        );
        check(
            results,
            heads.len() >= 2 && heads.iter().all(|h| h.starts_with('⟦')),
            format!("the function list's headings are swept ({})", heads.join(" / ")),
        );
        close_page(&mut page);
        Ok(())
    });

    section(&mut results, |results| {
        let (mut page, _) = open(&browser, &shell, Some("en"), 1440, 900, false)?;
        click_nth(
            &mut page,
            ".dg-cell[role=\"gridcell\"][data-col=\"value\"]",
            0,
        )?;
        sleep(200);
        let total = total_options(&mut page)?;
        let joined = total
            .as_ref()
            .map(|t| t.join("/"))
            .unwrap_or_else(|| "null".to_string());
        check(
            results,
            joined == "None/Sum/Average/Count/Minimum/Maximum",
            format!("the Total picker reads None/Sum/Average/Count/Minimum/Maximum ({joined})"),
        );
        close_page(&mut page);
        Ok(())
    });

    // 3 - the formula dialog (en)
    println!("\n3. the formula dialog\n");
    section(&mut results, |results| {
        let (mut page, _) = open(&browser, &shell, Some("en"), 1440, 900, false)?;
        click_sel(&mut page, "[data-act=\"formula\"]")?;
        sleep(200);
        fill_sel(&mut page, ".dx-ask-in", "")?;
        type_sequentially(&mut page, ".dx-ask-in", "Value * 2 +")?;
        let err_text = text_content(&mut page, ".dx-ask-err")?;
        check(
            results,
            is_visible(&mut page, ".dx-ask-err")?
                && err_text == "Something has to follow “+”."
                && is_disabled(&mut page, ".dx-ask-go")?,
            format!(
                "\"Value * 2 +\" says what is wrong as it is typed, and Add is off ({err_text})"
            ),
        );
        type_sequentially(&mut page, ".dx-ask-in", " 1")?;
        check(
            results,
            !is_visible(&mut page, ".dx-ask-err")? && !is_disabled(&mut page, ".dx-ask-go")?,
            "finishing it (\"Value * 2 + 1\") clears the error and turns Add back on",
        );
        fill_sel(&mut page, ".dx-ask-in", "SUMM(Value)")?;
        let err_text = text_content(&mut page, ".dx-ask-err")?;
        let unknown = Regex::new("no function called SUMM").map_err(invalid)?;
        check(
            results,
            unknown.is_match(&err_text),
            format!("an unknown function is named ({err_text})"),
        );
        fill_sel(&mut page, ".dx-ask-in", "Value * 15%")?;
        let err_text = text_content(&mut page, ".dx-ask-err")?;
        let percent = Regex::new(r"15% is 0\.15").map_err(invalid)?;
        check(
            results,
            percent.is_match(&err_text),
            format!("a percent sign says how to write a percentage ({err_text})"),
        );

        let all = all_texts(&mut page, ".dx-fn-item")?.len();
        fill_sel(&mut page, ".dx-ask-in", "")?;
        type_sequentially(&mut page, ".dx-ask-in", "Value * SU")?;
        sleep(50);
        let items = all_texts(&mut page, ".dx-fn-item")?;
        check(
            results,
            all >= 100,
            format!("the list shows every function with nothing typed ({all})"),
        );
        let prefix = Regex::new("^[A-Z0-9]*SU").map_err(invalid)?;
        check(
            results,
            !items.is_empty()
                && items.len() < all
                && items.iter().all(|s| prefix.is_match(s) || s.contains("SU"))
                && items[0].starts_with("SUBSTITUTE("),
            format!(
                "typing \"SU\" narrows it to {}, with signatures ({} …)",
                items.len(),
                items.iter().take(3).cloned().collect::<Vec<_>>().join(" · ")
            ),
        );
        press(&mut page, "ArrowDown")?;
        press(&mut page, "Enter")?;
        sleep(60);
        let after_enter = input_value(&mut page, ".dx-ask-in")?;
        check(
            results,
            after_enter == "Value * SUBSTITUTE(",
            format!(
                "↓ then Enter writes the function at the caret, replacing the half-typed word ({after_enter})"
            ),
        );
        check(
            results,
            is_visible(&mut page, ".dx-ask")?,
            "and Enter on the list did not submit the dialog",
        );
        let chips = all_texts(&mut page, ".dx-fn-col")?;
        check(
            results,
            chips.iter().any(|c| c == "Value") && chips.iter().any(|c| c == "Probability"),
            format!("the sheet's columns are listed as chips ({})", chips.join(", ")),
        );
        press(&mut page, "Escape")?;
        sleep(100);

        click_sel(&mut page, ".dg-row[data-row=\"0\"] .dg-cell[data-col=\"weighted\"]")?;
        press(&mut page, "F2")?;
        sleep(300);
        let editing = is_visible(&mut page, ".dx-ask")?;
        check(
            results,
            editing,
            "F2 on the starter's Weighted cell opens its formula",
        );
        if editing {
            let value = input_value(&mut page, ".dx-ask-in")?;
            check(
                results,
                value == "value * prob" && !is_visible(&mut page, ".dx-ask-err")?,
                "and its id-written formula (\"value * prob\") is accepted, not refused as an unknown column",
            );
        }
        close_page(&mut page);
        Ok(())
    });

    // 4 - new sheet names
    println!("\n4. new sheet names\n");
    section(&mut results, |results| {
        let (mut page, _) = open(&browser, &shell, Some("en"), 1440, 900, false)?;
        let before = page.evaluate("window.bento.doc.sheets.map(s=>s.name)")?;
        let before: Vec<String> = before
            .as_array()
            .into_iter()
            .flatten()
            .map(|v| v.as_str().unwrap_or("").to_string())
            .collect();
        for (index, _kind) in [(1usize, "spreadsheet"), (0usize, "dataset")] {
            click_sel(&mut page, ".dx-tab-add")?;
            click_nth(&mut page, ".dx-tab-menu-row", index)?;
            sleep(200);
        }
        let after = page.evaluate("window.bento.doc.sheets.map(s=>s.name)")?;
        let after: Vec<String> = after
            .as_array()
            .into_iter()
            .flatten()
            .map(|v| v.as_str().unwrap_or("").to_string())
            .collect();
        let added: Vec<String> = after.iter().skip(before.len()).cloned().collect();
        let n = before.len();
        check(
            results,
            added.len() >= 2 && added[0] == format!("Sheet{}", n + 1) && added[1] == format!("Sheet{}", n + 2),
            format!(
                "a new spreadsheet then a new dataset on a workbook of {n} are \"Sheet{}\", \"Sheet{}\" (got {})",
                n + 1,
                n + 2,
                added.join(", ")
            ),
        );
        close_page(&mut page);
        Ok(())
    });

    // 5 - the keyboard reaches everything, with a visible ring
    println!("\n5. the keyboard reaches everything, with a visible ring\n");
    section(&mut results, |results| {
        let (mut page, _) = open(&browser, &shell, Some("en"), 1440, 900, false)?;
        let mut seen: Vec<String> = vec![];
        let mut unringed: Vec<String> = vec![];
        for _ in 0..80 {
            press(&mut page, "Tab")?;
            let w = where_now(&mut page)?;
            let region = w["region"].as_str().unwrap_or("").to_string();
            if seen.last().map(|last| last != &region).unwrap_or(true) {
                seen.push(region.clone());
            }
            let ringed = w["ringed"].as_bool() == Some(true);
            let cursor = w["cursor"].as_bool() == Some(true);
            let cls = w["cls"].as_str().unwrap_or("").to_string();
            if region != "body" && !ringed && !cursor && !cls.contains("dp-check") {
                unringed.push(format!(
                    "{region} {}.{} \"{}\"",
                    w["tag"].as_str().unwrap_or(""),
                    cls,
                    w["text"].as_str().unwrap_or("")
                ));
            }
            if region == "body" && seen.iter().any(|r| r == "tabs") {
                break;
            }
        }
        let order: Vec<&String> = seen
            .iter()
            .filter(|r| ["top", "grid", "panel", "tabs"].contains(&r.as_str()))
            .collect();
        let expected = ["top", "grid", "panel", "tabs"];
        let position = |name: &str| order.iter().position(|r| r.as_str() == name);
        let ordered = expected.iter().enumerate().all(|(i, name)| {
            let Some(index) = position(name) else {
                return false;
            };
            i == 0 || position(expected[i - 1]).is_some_and(|prev| index > prev)
        });
        check(
            results,
            ordered,
            format!(
                "Tab walks top bar → grid → panel → sheet tabs ({})",
                seen.join(" → ")
            ),
        );
        check(
            results,
            unringed.is_empty(),
            format!(
                "every stop shows the 2px --accent-ink ring (or the grid's cursor box){}",
                unringed
                    .iter()
                    .map(|u| format!("\n          no ring: {u}"))
                    .collect::<String>()
            ),
        );

        page.evaluate("(()=>{document.querySelector('[data-act=\"formula\"]').focus();return true})()")?;
        press(&mut page, "Enter")?;
        sleep(200);
        check(
            results,
            is_visible(&mut page, ".dx-ask")?,
            "Enter on the focused Formula button opens its dialog (it used to move the grid cursor)",
        );
        press(&mut page, "Escape")?;
        sleep(100);

        page.evaluate("(()=>{document.activeElement?.blur();return true})()")?;
        let mut f6 = vec![];
        for _ in 0..6 {
            press(&mut page, "F6")?;
            let w = where_now(&mut page)?;
            f6.push(w["region"].as_str().unwrap_or("").to_string());
        }
        check(
            results,
            f6.len() == 6
                && f6[..5].join(",") == "top,formula,grid,panel,tabs"
                && f6[5] == "top",
            format!("F6 walks the regions and wraps ({})", f6.join(" → ")),
        );
        press(&mut page, "Shift+F6")?;
        let w = where_now(&mut page)?;
        check(
            results,
            w["region"].as_str() == Some("tabs"),
            "Shift+F6 walks back",
        );

        let settle = |page: &mut Page| -> io::Result<()> {
            page.evaluate("new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>r(true))))")?;
            Ok(())
        };
        click_nth(&mut page, ".dg-row[data-row=\"1\"] .dg-cell[data-ci]", 0)?;
        settle(&mut page)?;
        let after_click = where_now(&mut page)?;
        check(
            results,
            after_click["region"].as_str() == Some("grid")
                && after_click["cursor"].as_bool() == Some(true),
            format!(
                "a clicked cell takes focus (focus on {} {}.{} \"{}\")",
                after_click["region"].as_str().unwrap_or(""),
                after_click["tag"].as_str().unwrap_or(""),
                after_click["cls"].as_str().unwrap_or(""),
                after_click["text"].as_str().unwrap_or("")
            ),
        );
        let ci_before = page
            .evaluate("document.querySelector('.dg-cursor')?.getAttribute('data-ci')")?;
        press(&mut page, "Tab")?;
        settle(&mut page)?;
        let in_grid = where_now(&mut page)?;
        let ci_after = page
            .evaluate("document.querySelector('.dg-cursor')?.getAttribute('data-ci')")?;
        let before_num = ci_before.as_str().and_then(|s| s.parse::<i64>().ok());
        let after_num = ci_after.as_str().and_then(|s| s.parse::<i64>().ok());
        check(
            results,
            in_grid["region"].as_str() == Some("grid")
                && in_grid["cursor"].as_bool() == Some(true)
                && before_num.zip(after_num).is_some_and(|(a, b)| b == a + 1),
            format!(
                "inside the grid, Tab moves to the next cell (the data-entry run) (column {} → {}, focus on {} {}.{})",
                ci_before.as_str().unwrap_or(""),
                ci_after.as_str().unwrap_or(""),
                in_grid["region"].as_str().unwrap_or(""),
                in_grid["tag"].as_str().unwrap_or(""),
                in_grid["cls"].as_str().unwrap_or("")
            ),
        );
        press(&mut page, "End")?;
        settle(&mut page)?;
        press(&mut page, "Tab")?;
        settle(&mut page)?;
        let out = where_now(&mut page)?;
        let out_region = out["region"].as_str().unwrap_or("").to_string();
        check(
            results,
            out_region != "grid" && out_region != "body",
            format!(
                "Tab at the last column leaves the grid (now on {out_region} {}.{})",
                out["tag"].as_str().unwrap_or(""),
                out["cls"].as_str().unwrap_or("")
            ),
        );
        close_page(&mut page);
        Ok(())
    });

    // 6 - the sheet tab caption
    println!("\n6. the sheet tab caption\n");
    section(&mut results, |results| {
        let (mut page, _) = open(&browser, &shell, Some("en"), 1440, 900, false)?;
        let sizes = page.evaluate(
            "[...document.querySelectorAll('.dx-tab-word, .dx-tab-kind')].map(e=>parseFloat(getComputedStyle(e).fontSize))",
        )?;
        let sizes: Vec<f64> = sizes
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|v| v.as_f64())
            .collect();
        check(
            results,
            !sizes.is_empty() && sizes.iter().all(|s| *s >= 11.0),
            format!(
                "the tab's kind caption is at least 11px ({})",
                sizes
                    .iter()
                    .map(|s| format!("{s}px"))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        );
        close_page(&mut page);
        Ok(())
    });

    drop(browser);
    let passed = results.iter().filter(|(ok, _)| *ok).count();
    println!();
    println!("{passed}/{} checks passed", results.len());
    if machine {
        println!(
            "{}",
            json!({"command":"test-dash-firstrun-browser","passed":passed,"checks":results.len(),"failures":results.len()-passed})
        );
    }
    if passed != results.len() {
        return Err(invalid("dash first-run checks failed"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_dash_firstrun_pins_the_complete_original() {
        let source = fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../scripts/test-dash-firstrun-browser.mjs"
        ))
        .unwrap();
        let normalized = source.replace("\r\n", "\n");
        assert_eq!(format!("{:x}", Sha256::digest(normalized.as_bytes())), PIN);
        assert!(handles("test-dash-firstrun-browser"));
        assert!(!handles("test-dash-firstrun-browser-extra"));
    }
}
