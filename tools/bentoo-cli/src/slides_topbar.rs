// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides top-bar browser rig.
//! The original wrapper is pinned; layout, contrast, real hovers, keyboard
//! activation and CDP listener/observer leak accounting come from Rust/CDP.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path, thread, time::Duration};

const SOURCE: &str = "scripts/test-slides-topbar-browser.mjs";
const PIN: &str = "b4e05837157f07375ffdcefd49c7f23c4bc0b08930ae9dd3ef211a1aab0fb1f3";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
const BOOT: &str = "!!window.bento?.doc && !!document.querySelector('.ed-topbar .ed-btn-help')";
const INIT: &str = "(()=>{const live=new Set();const RO=window.ResizeObserver;window.ResizeObserver=class extends RO{constructor(cb){super(cb);this.__targets=[]}observe(t,o){super.observe(t,o);this.__targets.push(t);live.add(this)}disconnect(){super.disconnect();live.delete(this)}};window.__barObservers=()=>[...live].filter((o)=>o.__targets.some((t)=>t.classList?.contains('ed-topbar'))).length})()";
const VISIBLE: &str =
    "(()=>{const e=document.querySelector('.ed-file-menu');if(!e)return false;const r=e.getBoundingClientRect();return !!(r.width&&r.height)&&getComputedStyle(e).visibility!=='hidden'})()";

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
            "slides topbar original source changed; review its complete body before updating the pin",
        ));
    }
    let shell = root.join(SHELL).canonicalize().map_err(|_| {
        invalid(
            "slides packaged shell is missing; build it with bentoo build --app slides before running this rig",
        )
    })?;
    let shell_hash = format!("{:x}", Sha256::digest(fs::read(&shell)?));
    let url = reqwest::Url::from_file_path(&shell)
        .map(|url| url.to_string())
        .map_err(|_| invalid("invalid packaged shell path"))?;
    Ok((url, shell_hash))
}

fn rgb(color: &str) -> Option<[f64; 3]> {
    let numbers: Vec<f64> = color
        .split(|c: char| !c.is_ascii_digit() && c != '.')
        .filter(|part| !part.is_empty())
        .filter_map(|part| part.parse().ok())
        .collect();
    if numbers.len() < 3 {
        return None;
    }
    Some([numbers[0], numbers[1], numbers[2]])
}

fn luminance([r, g, b]: [f64; 3]) -> f64 {
    let channel = |v: f64| {
        let x = v / 255.0;
        if x <= 0.03928 {
            x / 12.92
        } else {
            ((x + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(r) + 0.7152 * channel(g) + 0.0722 * channel(b)
}

fn contrast(a: &str, b: &str) -> Option<f64> {
    let (Some(first), Some(second)) = (rgb(a), rgb(b)) else {
        return None;
    };
    let mut values = [luminance(first), luminance(second)];
    values.sort_by(|x, y| y.total_cmp(x));
    Some((values[0] + 0.05) / (values[1] + 0.05))
}

fn key(page: &mut Page, name: &str, code: &str, vk: u32, text: Option<&str>) -> io::Result<()> {
    for kind in ["keyDown", "keyUp"] {
        let mut params = json!({
            "type":kind,"key":name,"code":code,
            "windowsVirtualKeyCode":vk,"nativeVirtualKeyCode":vk,"modifiers":0
        });
        if kind == "keyDown" {
            if let Some(value) = text {
                params["text"] = json!(value);
                params["unmodifiedText"] = json!(value);
            }
        }
        page.command("Input.dispatchKeyEvent", params)?;
    }
    Ok(())
}

fn viewport(page: &mut Page, width: i32, height: i32) -> io::Result<()> {
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":width,"height":height,"deviceScaleFactor":1,"mobile":false}),
    )?;
    Ok(())
}

fn box_of(page: &mut Page, selector: &str) -> io::Result<(f64, f64, f64, f64)> {
    let point = page.evaluate(&format!(
        "(()=>{{const e=document.querySelector({});if(!e)return null;const r=e.getBoundingClientRect();return {{x:r.x,y:r.y,w:r.width,h:r.height}}}})()",
        json!(selector)
    ))?;
    let (Some(x), Some(y), Some(w), Some(h)) = (
        point["x"].as_f64(),
        point["y"].as_f64(),
        point["w"].as_f64(),
        point["h"].as_f64(),
    ) else {
        return Err(invalid(format!("no bounding box for {selector}")));
    };
    Ok((x, y, w, h))
}

fn click_selector(page: &mut Page, selector: &str) -> io::Result<()> {
    let (x, y, w, h) = box_of(page, selector)?;
    for kind in ["mouseMoved", "mousePressed", "mouseReleased"] {
        page.command(
            "Input.dispatchMouseEvent",
            json!({
                "type":kind,"x":x+w/2.0,"y":y+h/2.0,"modifiers":0,
                "button":if kind == "mouseMoved" { "none" } else { "left" },
                "buttons":if kind == "mousePressed" { 1 } else { 0 },
                "clickCount":1,"pointerType":"mouse"
            }),
        )?;
    }
    thread::sleep(Duration::from_millis(150));
    Ok(())
}

fn hover(page: &mut Page, selector: &str) -> io::Result<()> {
    let (x, y, w, h) = box_of(page, selector)?;
    page.command(
        "Input.dispatchMouseEvent",
        json!({"type":"mouseMoved","x":x+w/2.0,"y":y+h/2.0,"modifiers":0,
               "button":"none","buttons":0,"clickCount":1,"pointerType":"mouse"}),
    )?;
    thread::sleep(Duration::from_millis(120));
    Ok(())
}

fn boxes(page: &mut Page) -> io::Result<Value> {
    page.evaluate(
        "(()=>{const out=[];for(const el of document.querySelectorAll('.ed-topbar .ed-btn, .ed-topbar .ed-logo')){if(el.closest('.ed-menu'))continue;const r=el.getBoundingClientRect();if(!r.width||getComputedStyle(el).display==='none')continue;out.push({name:el.title||el.textContent.trim()||el.className,w:+r.width.toFixed(1),h:+r.height.toFixed(1),help:el.classList.contains('ed-btn-help'),logo:el.classList.contains('ed-logo')})}return out})()",
    )
}

fn probe_var(page: &mut Page, name: &str) -> io::Result<String> {
    Ok(page
        .evaluate(&format!(
            "(()=>{{const d=document.createElement('div');d.style.color='var({name})';document.body.appendChild(d);const c=getComputedStyle(d).color;d.remove();return c}})()"
        ))?
        .as_str()
        .unwrap_or("")
        .to_string())
}

fn row_look(page: &mut Page, selector: &str, menu: &str) -> io::Result<Value> {
    page.evaluate(&format!(
        "(()=>{{const r=document.querySelector({});const cs=getComputedStyle(r);const bg=cs.backgroundColor!=='rgba(0, 0, 0, 0)'?cs.backgroundColor:getComputedStyle(document.querySelector({})).backgroundColor;return {{hovered:r.matches(':hover'),bg,fg:cs.color,name:r.getAttribute('aria-label')??r.textContent.trim()}}}})()",
        json!(selector),
        json!(menu)
    ))
}

fn shown(color: &str) -> bool {
    !color.is_empty() && color != "rgba(0, 0, 0, 0)" && color != "transparent"
}

fn theme(page: &mut Page, value: Option<&str>) -> io::Result<()> {
    match value {
        Some(name) => page.evaluate(&format!(
            "(()=>{{document.documentElement.dataset.theme={};return true}})()",
            json!(name)
        ))?,
        None => {
            page.evaluate("(()=>{delete document.documentElement.dataset.theme;return true})()")?
        }
    };
    Ok(())
}

fn listeners(page: &mut Page, expression: &str, kind: &str) -> io::Result<i64> {
    let evaluated = page.command(
        "Runtime.evaluate",
        json!({"expression":expression,"returnByValue":false}),
    )?;
    let object_id = evaluated["result"]["objectId"].as_str().unwrap_or("");
    let found = page.command(
        "DOMDebugger.getEventListeners",
        json!({"objectId":object_id}),
    )?;
    Ok(found["listeners"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter(|item| item["type"].as_str() == Some(kind))
                .count() as i64
        })
        .unwrap_or(0))
}

fn switch_to(page: &mut Page, label: &str) -> io::Result<()> {
    let expression = format!(
        "(()=>{{document.querySelector('.ed-topbar [data-cmd=\"preferences\"]').click();const sel=document.querySelector('.ed-prefs select');const o=[...sel.options].find((x)=>x.textContent.trim()==={});if(!o)throw new Error('no language ' + {});sel.value=o.value;sel.dispatchEvent(new Event('change'));document.querySelectorAll('.ed-about-overlay').forEach((x)=>x.remove());return true}})()",
        json!(label),
        json!(label)
    );
    if page.evaluate(&expression)? != true {
        return Err(invalid(format!("could not switch language to {label}")));
    }
    thread::sleep(Duration::from_millis(80));
    Ok(())
}

fn exceptions(page: &mut Page) -> Vec<String> {
    page.take_events()
        .into_iter()
        .filter(|event| event["method"] == "Runtime.exceptionThrown")
        .map(|event| event["params"]["exceptionDetails"].to_string())
        .collect()
}

fn check(results: &mut Vec<(bool, String)>, condition: bool, message: impl Into<String>) {
    let message = message.into();
    println!("  {}    {}", if condition { "ok" } else { "FAIL" }, message);
    results.push((condition, message));
}

pub fn handles(command: &str) -> bool {
    command == "test-slides-topbar-browser"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(io::Error::other(format!("unexpected argument: {other}"))),
        }
    }
    let (shell_url, shell_hash) = approve(root)?;
    let browser = Browser::launch()?;
    let mut results = Vec::new();
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Page.bringToFront", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command("DOM.enable", json!({}))?;
    page.set_accept_dialogs(true);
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
    viewport(&mut page, 1440, 900)?;
    page.command("Page.navigate", json!({"url":shell_url}))?;
    page.wait(BOOT)?;
    page.evaluate(
        "(()=>{try{localStorage.setItem('bento-slideshow-started','1')}catch{};return true})()",
    )?;

    println!("grid: every bar control on the 30px row (1440)\n");
    let wide = boxes(&mut page)?;
    let wide_items = wide.as_array().cloned().unwrap_or_default();
    let btns: Vec<&Value> = wide_items.iter().filter(|b| b["logo"] != true).collect();
    let off: Vec<&Value> = btns
        .iter()
        .copied()
        .filter(|b| (b["h"].as_f64().unwrap_or(0.0) - 30.0).abs() > 0.5)
        .collect();
    check(
        &mut results,
        btns.len() >= 12 && off.is_empty(),
        format!(
            "{} buttons, all 30px tall{}",
            btns.len(),
            if off.is_empty() {
                String::new()
            } else {
                format!(
                    " — off: {}",
                    off.iter()
                        .map(|b| format!(
                            "{} {}×{}",
                            b["name"].as_str().unwrap_or(""),
                            b["w"],
                            b["h"]
                        ))
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            }
        ),
    );
    let help = wide_items.iter().find(|b| b["help"] == true);
    check(
        &mut results,
        help.is_some_and(|b| {
            (b["w"].as_f64().unwrap_or(-1.0) - 30.0).abs() <= 0.5
                && (b["h"].as_f64().unwrap_or(-1.0) - 30.0).abs() <= 0.5
        }),
        format!(
            "the shortcuts button is 30×30 like its app-group neighbours ({}×{})",
            help.map(|b| b["w"].to_string()).unwrap_or_default(),
            help.map(|b| b["h"].to_string()).unwrap_or_default()
        ),
    );

    println!("\ngrid: 44px touch targets (390)\n");
    viewport(&mut page, 390, 844)?;
    page.wait("document.querySelector('.ed-topbar')?.classList.contains('ed-bar-fold') == true")?;
    let phone = boxes(&mut page)?;
    let phone_items = phone.as_array().cloned().unwrap_or_default();
    let small: Vec<&Value> = phone_items
        .iter()
        .filter(|b| b["w"].as_f64().unwrap_or(0.0) < 43.5 || b["h"].as_f64().unwrap_or(0.0) < 43.5)
        .collect();
    check(
        &mut results,
        phone_items.len() >= 6 && small.is_empty(),
        format!(
            "{} visible controls incl. the mark, all ≥44×44{}",
            phone_items.len(),
            if small.is_empty() {
                String::new()
            } else {
                format!(
                    " — small: {}",
                    small
                        .iter()
                        .map(|b| format!(
                            "{} {}×{}",
                            b["name"].as_str().unwrap_or(""),
                            b["w"],
                            b["h"]
                        ))
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            }
        ),
    );
    let logo_box = phone_items.iter().find(|b| b["logo"] == true);
    check(
        &mut results,
        logo_box.is_some(),
        format!(
            "the mark is on the phone bar ({}×{})",
            logo_box.map(|b| b["w"].to_string()).unwrap_or_default(),
            logo_box.map(|b| b["h"].to_string()).unwrap_or_default()
        ),
    );

    println!("\nwordmark: a named, keyboard-reachable button\n");
    let named = page.evaluate(
        "(()=>{const b=[...document.querySelectorAll('button')].filter((x)=> /^File —/.test(x.getAttribute('aria-label')||x.textContent.trim()));return b.length===1})()",
    )? == true;
    check(&mut results, named, "exactly one button named \"File — …\"");
    check(
        &mut results,
        page.evaluate("document.querySelector('.ed-logo')?.tagName")? == "BUTTON",
        "it is a <button>, not a div with a click handler",
    );
    page.evaluate("document.querySelector('.ed-logo')?.focus()")?;
    check(
        &mut results,
        page.evaluate("document.activeElement?.classList.contains('ed-logo')")? == true,
        "it takes focus",
    );
    key(&mut page, "Enter", "Enter", 13, Some("\r"))?;
    thread::sleep(Duration::from_millis(150));
    check(
        &mut results,
        page.evaluate(VISIBLE)? == true,
        "Enter opens the File menu",
    );
    click_selector(&mut page, ".ed-file-menu [data-cmd=\"about\"]")?;
    check(
        &mut results,
        page.evaluate("document.querySelectorAll('.ed-about-overlay').length")?
            .as_i64()
            .unwrap_or(0)
            > 0,
        "…whose About row opens About",
    );
    key(&mut page, "Escape", "Escape", 27, None)?;
    page.evaluate("document.querySelectorAll('.ed-about-overlay').forEach((o)=>o.remove())")?;
    viewport(&mut page, 1440, 900)?;
    page.wait("document.querySelector('.ed-topbar')?.classList.contains('ed-bar-fold') != true")?;

    println!("\nSave: primary (D1) in both themes\n");
    page.evaluate(
        "(()=>{const e=document.querySelector('.ed-title');e.focus();e.value='Topbar rig';e.dispatchEvent(new Event('input',{bubbles:true}));e.dispatchEvent(new Event('change',{bubbles:true}));return true})()",
    )?;
    key(&mut page, "Tab", "Tab", 9, None)?;
    for name in ["light", "dark"] {
        theme(&mut page, Some(name))?;
        let m = page.evaluate(
            "(()=>{const probe=(v)=>{const d=document.createElement('div');d.style.color='var('+v+')';document.body.appendChild(d);const c=getComputedStyle(d).color;d.remove();return c};const save=document.querySelector('.ed-split > .ed-btn:first-child');const caret=document.querySelector('.ed-split-caret');const dot=document.querySelector('.ed-dirty');const cs=getComputedStyle(save);const ring=getComputedStyle(dot).boxShadow.match(/rgba?\\([^)]*\\)/)?.[0]??'';return {ink:probe('--ink'),surface:probe('--surface'),bg:cs.backgroundColor,fg:cs.color,caretBg:getComputedStyle(caret).backgroundColor,dotOn:dot.classList.contains('on'),dot:getComputedStyle(dot).backgroundColor,ring}})()",
        )?;
        let ink = m["ink"].as_str().unwrap_or("");
        let surface = m["surface"].as_str().unwrap_or("");
        let bg = m["bg"].as_str().unwrap_or("");
        let fg = m["fg"].as_str().unwrap_or("");
        let caret_bg = m["caretBg"].as_str().unwrap_or("");
        check(
            &mut results,
            bg == ink && caret_bg == ink,
            format!("{name}: Save and its caret are filled with --ink ({bg})"),
        );
        check(
            &mut results,
            fg == surface,
            format!("{name}: Save's text is --surface ({fg})"),
        );
        let c = contrast(fg, bg).unwrap_or(0.0);
        check(
            &mut results,
            c >= 4.5,
            format!("{name}: Save label {c:.2}:1 ≥ 4.5"),
        );
        check(
            &mut results,
            m["dotOn"] == true,
            format!("{name}: the unsaved dot is on after an edit"),
        );
        let ring = m["ring"].as_str().unwrap_or("");
        let dr = if ring.is_empty() {
            0.0
        } else {
            contrast(m["dot"].as_str().unwrap_or(""), ring).unwrap_or(0.0)
        };
        check(
            &mut results,
            dr >= 3.0,
            format!(
                "{name}: unsaved dot {dr:.2}:1 against its ring ≥ 3 (bare on the fill it would be {:.2}:1)",
                contrast(m["dot"].as_str().unwrap_or(""), bg).unwrap_or(0.0)
            ),
        );
    }
    theme(&mut page, None)?;

    println!("\nhover: Save and its caret darken; Save-as rows stay readable\n");
    for name in ["light", "dark"] {
        theme(&mut page, Some(name))?;
        let ink = probe_var(&mut page, "--ink")?;
        let ink2 = probe_var(&mut page, "--ink-2")?;
        hover(&mut page, ".ed-split > .ed-btn:first-child")?;
        let save_bg = page
            .evaluate("getComputedStyle(document.querySelector('.ed-split > .ed-btn:first-child')).backgroundColor")?
            .as_str()
            .unwrap_or("")
            .to_string();
        check(
            &mut results,
            save_bg == ink2,
            format!("{name}: hovered Save is --ink-2 ({save_bg})"),
        );
        hover(&mut page, ".ed-split-caret")?;
        let caret_bg = page
            .evaluate(
                "getComputedStyle(document.querySelector('.ed-split-caret')).backgroundColor",
            )?
            .as_str()
            .unwrap_or("")
            .to_string();
        check(
            &mut results,
            caret_bg == ink2,
            format!("{name}: hovered caret is --ink-2 ({caret_bg})"),
        );
        page.evaluate("document.querySelector('.ed-split-caret').click()")?;
        thread::sleep(Duration::from_millis(150));
        hover(&mut page, ".ed-save-menu > .ed-btn")?;
        let row = row_look(&mut page, ".ed-save-menu > .ed-btn", ".ed-save-menu")?;
        let bg = row["bg"].as_str().unwrap_or("");
        let fg = row["fg"].as_str().unwrap_or("");
        let c = contrast(fg, bg).unwrap_or(0.0);
        check(
            &mut results,
            row["hovered"] == true && shown(bg) && bg != ink && bg != ink2,
            format!(
                "{name}: a hovered Save-as row is not an ink bar (\"{}\" on {bg})",
                row["name"].as_str().unwrap_or("")
            ),
        );
        check(
            &mut results,
            c >= 4.5,
            format!("{name}: and its text reads, {c:.2}:1 ≥ 4.5"),
        );
        key(&mut page, "Escape", "Escape", 27, None)?;
        page.evaluate("document.querySelectorAll('.ed-dropdown.open').forEach((d)=>d.classList.remove('open'))")?;
    }
    viewport(&mut page, 390, 844)?;
    page.wait("document.querySelector('.ed-topbar')?.classList.contains('ed-bar-fold') == true")?;
    for name in ["light", "dark"] {
        theme(&mut page, Some(name))?;
        let ink = probe_var(&mut page, "--ink")?;
        page.evaluate(
            "(()=>{const m=[...document.querySelectorAll('.ed-topbar .ed-phone-only > .ed-btn')].find((b)=>b.textContent.includes('⋯'));if(!m.closest('.ed-dropdown').classList.contains('open'))m.click();return true})()",
        )?;
        thread::sleep(Duration::from_millis(200));
        hover(
            &mut page,
            ".ed-dropdown.open > .ed-menu > [data-phone-saveas].ed-btn",
        )?;
        let row = row_look(
            &mut page,
            ".ed-dropdown.open > .ed-menu > [data-phone-saveas].ed-btn",
            ".ed-dropdown.open > .ed-menu",
        )?;
        let bg = row["bg"].as_str().unwrap_or("");
        let c = contrast(row["fg"].as_str().unwrap_or(""), bg).unwrap_or(0.0);
        check(
            &mut results,
            row["hovered"] == true && bg != ink && c >= 4.5,
            format!(
                "phone ⋯, {name}: a hovered Save-as row reads, {c:.2}:1 (\"{}\")",
                row["name"].as_str().unwrap_or("")
            ),
        );
        page.evaluate("document.querySelectorAll('.ed-dropdown.open').forEach((d)=>d.classList.remove('open'))")?;
    }
    viewport(&mut page, 1440, 900)?;
    page.wait("document.querySelector('.ed-topbar')?.classList.contains('ed-bar-fold') != true")?;
    theme(&mut page, None)?;

    println!("\nrebuild: N language switches leave one set of listeners\n");
    let other = page
        .evaluate(
            "(()=>{document.querySelector('.ed-topbar [data-cmd=\"preferences\"]').click();const l=[...document.querySelectorAll('.ed-prefs select option')].map((x)=>x.textContent.trim()).find((x)=>x&&x!=='English');document.querySelectorAll('.ed-about-overlay').forEach((x)=>x.remove());return l??null})()",
        )?
        .as_str()
        .unwrap_or("")
        .to_string();
    if other.is_empty() {
        return Err(invalid("no alternate language in Preferences"));
    }
    switch_to(&mut page, "English")?;
    let snapshot = |page: &mut Page| -> io::Result<(i64, i64, i64)> {
        Ok((
            listeners(page, "window", "resize")?,
            listeners(page, "document", "pointerdown")?,
            page.evaluate("window.__barObservers()")?
                .as_i64()
                .unwrap_or(-1),
        ))
    };
    let one = snapshot(&mut page)?;
    let n = 6;
    for i in 0..n {
        switch_to(&mut page, if i % 2 != 0 { "English" } else { &other })?;
    }
    switch_to(&mut page, "English")?;
    let many = snapshot(&mut page)?;
    check(
        &mut results,
        one.0 == many.0,
        format!(
            "window resize listeners: {} after one build, {} after {} more",
            one.0,
            many.0,
            n + 1
        ),
    );
    check(
        &mut results,
        one.1 == many.1,
        format!("document pointerdown listeners: {} → {}", one.1, many.1),
    );
    check(
        &mut results,
        one.2 == 2 && many.2 == 2,
        format!(
            "ResizeObservers on a top bar: {} → {} (fit + bar-bottom)",
            one.2, many.2
        ),
    );
    check(
        &mut results,
        page.evaluate("document.querySelectorAll('.ed-topbar').length")? == 1,
        "one top bar in the document",
    );
    let found = exceptions(&mut page);
    check(
        &mut results,
        found.is_empty(),
        if found.is_empty() {
            "no page errors".to_string()
        } else {
            format!("no page errors: {}", found.join(" | "))
        },
    );
    page.command("Page.close", json!({}))?;

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let failed = results.len() - passed;
    if machine {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "command":"test-slides-topbar-browser",
                "shell":shell_url,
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
            "{failed} slides topbar browser checks failed"
        )));
    }
    println!("slides top bar: 30px/44px grid, named wordmark, Save primary, hover contrast and no listener leaks");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_topbar_pins_the_complete_original() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(handles("test-slides-topbar-browser"));
        assert!(!handles("test-slides-booleans-browser"));
        assert_eq!(normalized_hash(&root.join(SOURCE)).unwrap(), PIN);
        assert!(contrast("rgb(255, 255, 255)", "rgb(0, 0, 0)") == Some(21.0));
    }
}
