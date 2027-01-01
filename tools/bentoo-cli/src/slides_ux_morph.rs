// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The Bento authors
//! Native counterpart of the morph-construction browser rig.
//! The original wrapper is pinned; the packaged slides editor is driven over
//! CDP, without Playwright, Node or a JavaScript host process.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::Path,
    thread,
    time::{Duration, Instant},
};

const SOURCE: &str = "scripts/test-slides-ux-morph-browser.mjs";
const PIN: &str = "d2e1d45595eb44cd3ee9033e24977f7d95aa4035ed8cff9984a74e130a7ebd6e";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";

const CARD: &str = "s-mvut1a-9rdmmd";
const TITLE: &str = "s-mvut2b-4kq1zz";
const GONE: &str = "s-mvut3c-77xa0p";
const NEW: &str = "s-mvut4d-p0p0p0";
const BOX: &str = "s-mvut5e-q1q1q1";
const NUM: &str = "t-mvut6f-r2r2r2";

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

fn approve(root: &Path) -> io::Result<String> {
    if normalized_hash(&root.join(SOURCE))? != PIN {
        return Err(invalid(
            "slides ux morph original source changed; review its complete body before updating the pin",
        ));
    }
    let shell = root.join(SHELL).canonicalize().map_err(|_| {
        invalid("slides packaged shell is missing; build it with bentoo build --app slides")
    })?;
    reqwest::Url::from_file_path(&shell)
        .map(|url| url.to_string())
        .map_err(|_| invalid("cannot form local shell URL"))
}

fn check(results: &mut Vec<(bool, String)>, condition: bool, message: impl Into<String>) {
    let message = message.into();
    println!("  {}    {}", if condition { "ok" } else { "FAIL" }, message);
    results.push((condition, message));
}

fn sleep(millis: u64) {
    thread::sleep(Duration::from_millis(millis));
}

fn mouse(
    page: &mut Page,
    kind: &str,
    x: f64,
    y: f64,
    button: &str,
    buttons: i32,
) -> io::Result<()> {
    page.command(
        "Input.dispatchMouseEvent",
        json!({
            "type":kind,"x":x,"y":y,"button":button,"buttons":buttons,
            "clickCount":1,"pointerType":"mouse"
        }),
    )?;
    Ok(())
}

fn click_at(page: &mut Page, x: f64, y: f64) -> io::Result<()> {
    mouse(page, "mouseMoved", x, y, "none", 0)?;
    mouse(page, "mousePressed", x, y, "left", 1)?;
    mouse(page, "mouseReleased", x, y, "left", 1)?;
    Ok(())
}

fn click_expr(page: &mut Page, expression: &str, millis: u64) -> io::Result<()> {
    let until = Instant::now() + Duration::from_millis(millis);
    loop {
        let value = page.evaluate(&format!(
            "(()=>{{const e={expression};if(!e)return null;e.scrollIntoView({{block:'center',inline:'nearest'}});const r=e.getBoundingClientRect();if(!r.width||!r.height)return null;return {{x:r.x+r.width/2,y:r.y+r.height/2}}}})()"
        ))?;
        if let (Some(x), Some(y)) = (value["x"].as_f64(), value["y"].as_f64()) {
            return click_at(page, x, y);
        }
        if Instant::now() >= until {
            return Err(invalid(format!("missing element {expression}")));
        }
        sleep(50);
    }
}

fn click_selector(page: &mut Page, selector: &str) -> io::Result<()> {
    click_expr(
        page,
        &format!("document.querySelector({})", json!(selector)),
        4000,
    )
}

fn raw_key(page: &mut Page, name: &str, code: &str, vk: u32, modifiers: u32) -> io::Result<()> {
    page.command(
        "Input.dispatchKeyEvent",
        json!({
            "type":"rawKeyDown","key":name,"code":code,
            "windowsVirtualKeyCode":vk,"nativeVirtualKeyCode":vk,"modifiers":modifiers
        }),
    )?;
    page.command(
        "Input.dispatchKeyEvent",
        json!({
            "type":"keyUp","key":name,"code":code,
            "windowsVirtualKeyCode":vk,"nativeVirtualKeyCode":vk,"modifiers":0
        }),
    )?;
    Ok(())
}

fn char_key(
    page: &mut Page,
    name: &str,
    code: &str,
    vk: u32,
    modifiers: u32,
    text: &str,
) -> io::Result<()> {
    page.command(
        "Input.dispatchKeyEvent",
        json!({
            "type":"keyDown","key":name,"code":code,
            "windowsVirtualKeyCode":vk,"nativeVirtualKeyCode":vk,"modifiers":modifiers,
            "text":text,"unmodifiedText":text
        }),
    )?;
    page.command(
        "Input.dispatchKeyEvent",
        json!({
            "type":"keyUp","key":name,"code":code,
            "windowsVirtualKeyCode":vk,"nativeVirtualKeyCode":vk,"modifiers":0
        }),
    )?;
    Ok(())
}

fn enter(page: &mut Page) -> io::Result<()> {
    char_key(page, "Enter", "Enter", 13, 0, "\r")
}

fn escape(page: &mut Page) -> io::Result<()> {
    raw_key(page, "Escape", "Escape", 27, 0)
}

fn type_text(page: &mut Page, text: &str) -> io::Result<()> {
    page.command("Input.insertText", json!({"text": text}))?;
    Ok(())
}

fn fill_expr(page: &mut Page, expression: &str, text: &str) -> io::Result<()> {
    let focused = page.evaluate(&format!(
        "(()=>{{const e={expression};if(!e)return false;e.scrollIntoView({{block:'center',inline:'nearest'}});e.focus();e.select?.();return true}})()"
    ))? == true;
    if !focused {
        return Err(invalid(format!("missing input {expression}")));
    }
    type_text(page, text)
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
                .unwrap_or("page error")
                .split('\n')
                .next()
                .unwrap_or("page error")
                .to_string()
        })
        .collect()
}

fn rect(id: &str, x: f64, y: f64, w: f64, h: f64, extra: Value) -> Value {
    let mut value = json!({
        "id":id,"type":"shape","shape":"rect","x":x,"y":y,"w":w,"h":h,
        "rotation":0,"opacity":1,"fill":"#ff0000","stroke":"transparent",
        "strokeWidth":0,"radius":0
    });
    if let (Some(object), Some(extra)) = (value.as_object_mut(), extra.as_object()) {
        for (key, item) in extra {
            object.insert(key.clone(), item.clone());
        }
    }
    value
}

fn text(id: &str, html: &str, extra: Value) -> Value {
    let mut value = json!({
        "id":id,"type":"text","html":html,"x":100,"y":20,"w":600,"h":60,
        "rotation":0,"opacity":1,"fontSize":32,"fontFamily":"Inter",
        "fontWeight":600,"color":"#111111","align":"left","valign":"top","lineHeight":1.2
    });
    if let (Some(object), Some(extra)) = (value.as_object_mut(), extra.as_object()) {
        for (key, item) in extra {
            object.insert(key.clone(), item.clone());
        }
    }
    value
}

fn slides_fixture() -> Value {
    json!([
        {"id":"sa","background":"#ffffff","transition":"none","notes":"","elements":[
            rect(CARD, 100.0, 100.0, 200.0, 100.0, json!({})),
            text(TITLE, "Revenue", json!({})),
            rect(GONE, 900.0, 500.0, 120.0, 80.0, json!({"fill":"#00aa00"})),
            rect(BOX, 400.0, 450.0, 200.0, 120.0, json!({"fill":"#eeeeee","layout":{"dir":"col","gap":10,"pad":[10,10,10,10],"hug":true}})),
            text(NUM, "62", json!({"x":410.0,"y":460.0,"w":100.0,"parentId":BOX}))
        ]},
        {"id":"sb","background":"#ffffff","transition":"fade","notes":"","elements":[
            rect(CARD, 600.0, 300.0, 400.0, 200.0, json!({})),
            text(TITLE, "Enterprise", json!({})),
            rect(NEW, 100.0, 500.0, 100.0, 100.0, json!({"shape":"ellipse","fill":"#0000ff"}))
        ]},
        {"id":"sc","background":"#ffffff","transition":"morph","notes":"","elements":[
            rect(CARD, 700.0, 320.0, 300.0, 150.0, json!({}))
        ]}
    ])
}

fn doc(page: &mut Page) -> io::Result<Value> {
    page.evaluate("JSON.parse(JSON.stringify(window.bento.doc))")
}

fn thumb(page: &mut Page, index: usize) -> io::Result<()> {
    page.evaluate(&format!(
        "(()=>{{document.querySelectorAll('.ed-sidebar .ed-thumb')[{index}]?.click();return true}})()"
    ))?;
    sleep(200);
    Ok(())
}

fn select(page: &mut Page, id: &str) -> io::Result<()> {
    page.evaluate(&format!(
        "(()=>{{document.querySelector({})?.click();return true}})()",
        json!(format!(".ed-layer[data-id=\"{id}\"]"))
    ))?;
    sleep(200);
    Ok(())
}

fn animate(page: &mut Page) -> io::Result<()> {
    click_expr(
        page,
        "([...document.querySelectorAll('.ed-props .ed-tabs [role=\"tab\"]')].find((t)=>/^Animate$/i.test(t.textContent.trim())))",
        4000,
    )?;
    sleep(200);
    Ok(())
}

fn format(page: &mut Page) -> io::Result<()> {
    click_expr(
        page,
        "([...document.querySelectorAll('.ed-props .ed-tabs [role=\"tab\"]')].find((t)=>/^Format$/i.test(t.textContent.trim())))",
        4000,
    )?;
    sleep(200);
    Ok(())
}

fn morph_link(page: &mut Page) -> io::Result<Value> {
    page.evaluate(
        "(()=>{const l=[...document.querySelectorAll('.ed-props label.ed-row')].find((r)=>r.textContent.includes('Morph from the slide before'));const i=l?.querySelector('input');return i?{count:1,checked:i.checked}:{count:0,checked:false}})()",
    )
}

fn section_text(page: &mut Page) -> io::Result<String> {
    let value = page.evaluate(
        "(()=>{return (document.querySelector('.ed-props')?.innerText ?? '')+' '+[...document.querySelectorAll('.ed-props input')].map((i)=>i.value).join(' ')})()",
    )?;
    Ok(value.as_str().unwrap_or("").to_string())
}

fn undo(page: &mut Page) -> io::Result<()> {
    page.evaluate("window.bento.undo()")?;
    sleep(250);
    Ok(())
}

fn name_input_expr() -> &'static str {
    "(()=>{const l=[...document.querySelectorAll('.ed-props label.ed-row')].find((r)=>r.textContent.includes('Morph name'));return l?.querySelector('input')})()"
}

fn name_value(page: &mut Page) -> io::Result<String> {
    let value = page.evaluate(&format!("({})?.value ?? ''", name_input_expr()))?;
    Ok(value.as_str().unwrap_or("").to_string())
}

fn morph_key(doc: &Value, slide: usize, id: &str) -> Value {
    doc["slides"][slide]["elements"]
        .as_array()
        .and_then(|items| items.iter().find(|item| item["id"] == json!(id)))
        .map(|item| item.get("morphId").cloned().unwrap_or(Value::Null))
        .unwrap_or(Value::Null)
}

fn boot(shell_url: &str) -> io::Result<(Browser, Page)> {
    let browser = Browser::launch()?;
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command("Page.bringToFront", json!({}))?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1440,"height":1000,"deviceScaleFactor":1,"mobile":false}),
    )?;
    page.command(
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source":"try{localStorage.setItem('bento-slideshow-started','1')}catch(e){}"}),
    )?;
    page.set_mock_routes(vec![])?;
    let nav = page.command("Page.navigate", json!({"url": shell_url}))?;
    if !nav["errorText"].is_null() {
        return Err(invalid(format!("navigation failed: {}", nav["errorText"])));
    }
    page.wait("!!window.bento?.doc && !!document.querySelector('.ed-props .ed-tabs')")?;
    page.evaluate(&format!(
        "((slides)=>{{const d=JSON.parse(JSON.stringify(window.bento.doc));d.slides=slides;window.bento.loadDoc(JSON.stringify(d));return true}})({})",
        slides_fixture()
    ))?;
    sleep(300);
    Ok((browser, page))
}

fn wait_until(page: &mut Page, expression: &str, millis: u64) -> io::Result<bool> {
    let until = Instant::now() + Duration::from_millis(millis);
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

pub fn handles(command: &str) -> bool {
    command == "test-slides-ux-morph-browser"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(io::Error::other(format!("unexpected argument: {other}"))),
        }
    }
    let shell_url = approve(root)?;
    let mut results: Vec<(bool, String)> = Vec::new();
    let (browser, mut page) = boot(&shell_url)?;

    println!("\n1. one truth for \"will this morph\"\n");
    thumb(&mut page, 1)?;
    select(&mut page, CARD)?;
    animate(&mut page)?;
    let link = morph_link(&mut page)?;
    check(
        &mut results,
        link["count"] == json!(1) && link["checked"] == json!(false),
        "on a Fade slide the paired card is not shown as morphing",
    );
    let mut txt = section_text(&mut page)?;
    check(
        &mut results,
        txt.contains("uses Fade"),
        "the section says the slide uses Fade",
    );
    let use_count = page.evaluate("document.querySelectorAll('.ed-props .ed-morph-use').length")?;
    check(
        &mut results,
        use_count == json!(1),
        "and offers Use Morph",
    );
    if use_count == json!(1) {
        click_selector(&mut page, ".ed-props .ed-morph-use")?;
        sleep(300);
        let transition = doc(&mut page)?.pointer("/slides/1/transition").cloned();
        check(
            &mut results,
            transition == Some(json!("morph")),
            "Use Morph switches the slide to Morph",
        );
        undo(&mut page)?;
        let transition = doc(&mut page)?.pointer("/slides/1/transition").cloned();
        check(
            &mut results,
            transition == Some(json!("fade")),
            "one undo puts Fade back",
        );
        select(&mut page, CARD)?;
        animate(&mut page)?;
        click_selector(&mut page, ".ed-props .ed-morph-use")?;
        sleep(300);
    } else {
        page.evaluate("(()=>{window.bento.doc.slides[1].transition='morph';return true})()")?;
    }
    select(&mut page, CARD)?;
    animate(&mut page)?;
    let link = morph_link(&mut page)?;
    check(
        &mut results,
        link["checked"] == json!(true),
        "once the slide morphs, the checkbox says so",
    );
    let badge = page.evaluate(&format!(
        "document.querySelectorAll('.ed-layer[data-id=\"{CARD}\"] .ed-layer-morph').length"
    ))?;
    check(
        &mut results,
        badge.as_u64().is_some_and(|count| count >= 1),
        "…and so does the layer badge",
    );
    let ghosts = page.evaluate("document.querySelectorAll('.ed-stage-scale .ed-morph-ghost').length")?;
    check(
        &mut results,
        ghosts == json!(1),
        "…and the ghost",
    );
    txt = section_text(&mut page)?;
    check(
        &mut results,
        txt.contains("Pairs with: Slide 1 · Rectangle"),
        "…and the status names the partner by page and Layers name",
    );
    let ids = [CARD, TITLE, GONE, NEW, BOX, NUM];
    check(
        &mut results,
        !ids.iter().any(|id| txt.contains(id)),
        "no machine id anywhere in the inspector",
    );

    println!("\n2. renaming keeps the pair\n");
    fill_expr(&mut page, name_input_expr(), "revenue card")?;
    enter(&mut page)?;
    sleep(300);
    let mut d = doc(&mut page)?;
    let keys = [
        morph_key(&d, 0, CARD),
        morph_key(&d, 1, CARD),
        morph_key(&d, 2, CARD),
    ];
    check(
        &mut results,
        keys.iter().all(|key| key == &json!("revenue-card")),
        format!(
            "the card and its partners on both neighbouring slides take the name ({}, {}, {})",
            keys[0], keys[1], keys[2]
        ),
    );
    check(
        &mut results,
        name_value(&mut page)? == "revenue-card",
        "the field shows what was stored",
    );
    select(&mut page, CARD)?;
    animate(&mut page)?;
    let link = morph_link(&mut page)?;
    check(
        &mut results,
        link["checked"] == json!(true),
        "the pair survived the rename",
    );
    undo(&mut page)?;
    d = doc(&mut page)?;
    let empty = [0usize, 1, 2]
        .iter()
        .all(|slide| morph_key(&d, *slide, CARD) == Value::Null);
    check(
        &mut results,
        empty,
        "one undo takes the name off all three",
    );
    select(&mut page, NEW)?;
    animate(&mut page)?;
    fill_expr(&mut page, name_input_expr(), CARD)?;
    enter(&mut page)?;
    sleep(300);
    let warn = page.evaluate("document.querySelector('.ed-props .ed-morph-warn')?.textContent ?? ''")?;
    let warn = warn.as_str().unwrap_or("").to_string();
    check(
        &mut results,
        warn.contains("Rectangle"),
        format!("a clash names the element that holds the name (\"{warn}\")"),
    );

    println!("\n3. the pairing picker\n");
    select(&mut page, NEW)?;
    animate(&mut page)?;
    let pick_count = page.evaluate("document.querySelectorAll('.ed-props .ed-morph-pick-btn').length")?;
    check(
        &mut results,
        pick_count == json!(1),
        "Morph with is a picker button, not a select of every element in the deck",
    );
    if pick_count == json!(1) {
        click_selector(&mut page, ".ed-props .ed-morph-pick-btn")?;
        sleep(200);
        let labels_value = page.evaluate(
            "[...document.querySelectorAll('.ed-morph-pick [role=option]')].map((x)=>x.innerText)",
        )?;
        let labels: Vec<String> = labels_value
            .as_array()
            .map(|items| {
                items
                    .iter()
                    .map(|item| item.as_str().unwrap_or("").to_string())
                    .collect()
            })
            .unwrap_or_default();
        let head = page.evaluate(
            "document.querySelector('.ed-morph-pick .ed-morph-pick-h')?.innerText ?? ''",
        )?;
        let head = head.as_str().unwrap_or("").to_string();
        check(
            &mut results,
            head.contains("Slide 1"),
            format!("the slide before comes first (\"{head}\")"),
        );
        check(
            &mut results,
            !labels.is_empty()
                && !labels
                    .iter()
                    .any(|label| ids.iter().any(|id| label.contains(id))),
            format!("options are named, not ids ({})", labels.join(" | ")),
        );
        type_text(&mut page, "rect")?;
        sleep(100);
        let shown_value = page.evaluate(
            "[...document.querySelectorAll('.ed-morph-pick [role=option]:not([hidden])')].map((x)=>x.innerText)",
        )?;
        let shown: Vec<String> = shown_value
            .as_array()
            .map(|items| {
                items
                    .iter()
                    .map(|item| item.as_str().unwrap_or("").to_string())
                    .collect()
            })
            .unwrap_or_default();
        check(
            &mut results,
            !shown.is_empty() && shown.iter().all(|label| label.to_lowercase().contains("rect")),
            format!("typing filters ({})", shown.join(" | ")),
        );
        raw_key(&mut page, "ArrowDown", "ArrowDown", 40, 0)?;
        enter(&mut page)?;
        sleep(300);
        d = doc(&mut page)?;
        let picked = morph_key(&d, 1, NEW);
        check(
            &mut results,
            picked == json!(GONE),
            format!("arrows and Enter choose it ({picked})"),
        );
        let focused = page.evaluate(
            "document.activeElement?.classList.contains('ed-morph-pick-btn') === true",
        )?;
        check(
            &mut results,
            focused == true,
            "focus returns to the picker button",
        );
        undo(&mut page)?;
        select(&mut page, NEW)?;
        animate(&mut page)?;
        click_selector(&mut page, ".ed-props .ed-morph-pick-btn")?;
        sleep(200);
        type_text(&mut page, "62")?;
        sleep(100);
        let opt = page.evaluate(
            "document.querySelector('.ed-morph-pick [role=option]:not([hidden])')?.innerText ?? ''",
        )?;
        let opt = opt.as_str().unwrap_or("").to_string();
        enter(&mut page)?;
        sleep(300);
        d = doc(&mut page)?;
        let picked = morph_key(&d, 1, NEW);
        check(
            &mut results,
            picked == json!(BOX) && opt.starts_with("Card · 62"),
            format!("the frame is offered by its Layers name (\"{opt}\")"),
        );
        let stat = page.evaluate("document.querySelector('.ed-props .ed-morph-status')?.innerText ?? ''")?;
        let stat = stat.as_str().unwrap_or("").to_string();
        let chip = page.evaluate("document.querySelector('.ed-props .ed-morph-pick-btn')?.innerText ?? ''")?;
        let chip = chip.as_str().unwrap_or("").to_string();
        let expected = format!("Slide 1 · {opt}");
        check(
            &mut results,
            stat.contains(&expected) && chip.contains(&expected),
            format!("the status and the button use the picker's name (status \"{stat}\", button \"{chip}\")"),
        );
        let after3 = section_text(&mut page)?;
        check(
            &mut results,
            !ids.iter().any(|id| after3.contains(id)),
            format!(
                "after the pick, no machine id anywhere in the inspector, the Morph name field included ({})",
                name_value(&mut page)?
            ),
        );
        undo(&mut page)?;
    }

    println!("\n4. the whole-slide preview\n");
    select(&mut page, TITLE)?;
    animate(&mut page)?;
    check(
        &mut results,
        section_text(&mut page)?.contains("Text changes at once"),
        "a text pair whose words differ says they swap at once",
    );
    select(&mut page, CARD)?;
    animate(&mut page)?;
    page.evaluate(
        "(()=>{const r=document.querySelector('.ed-props .ed-morph-preview');r.focus();r.value='0';r.dispatchEvent(new Event('input',{bubbles:true}));return true})()",
    )?;
    sleep(100);
    let at0 = page.evaluate(&format!(
        "(()=>{{const gone=Number(document.querySelector('.ed-stage-scale [data-morph-leaving=\"{GONE}\"]')?.style.opacity ?? -1);const enter=Number(document.querySelector('.ed-stage-scale [data-el-id=\"{NEW}\"]')?.style.opacity ?? -1);return {{leaving:gone,entering:enter,chrome:getComputedStyle(document.querySelector('.moveable-control-box') ?? document.body).visibility}}}})()"
    ))?;
    let leaving = at0["leaving"].as_f64().unwrap_or(-1.0);
    let entering = at0["entering"].as_f64().unwrap_or(-1.0);
    check(
        &mut results,
        leaving > 0.9,
        format!("at 0% what leaves is still there ({leaving})"),
    );
    check(
        &mut results,
        (0.0..0.1).contains(&entering),
        format!("at 0% what enters is not yet ({entering})"),
    );
    check(
        &mut results,
        at0["chrome"] == json!("hidden"),
        "the selection box steps aside while previewing",
    );
    page.evaluate(
        "(()=>{const r=document.querySelector('.ed-props .ed-morph-preview');r.value='40';r.dispatchEvent(new Event('input',{bubbles:true}));r.dispatchEvent(new Event('pointerup',{bubbles:true}));return true})()",
    )?;
    sleep(150);
    let range_value = page.evaluate("document.querySelector('.ed-props .ed-morph-preview')?.value ?? ''")?;
    check(
        &mut results,
        range_value == json!("40"),
        "releasing keeps the value where it was let go",
    );
    raw_key(&mut page, "Tab", "Tab", 9, 0)?;
    sleep(250);
    let after = page.evaluate(&format!(
        "(()=>{{return {{tag:document.activeElement?.tagName,leaving:!!document.querySelector('[data-morph-leaving=\"{GONE}\"]')}}}})()"
    ))?;
    check(
        &mut results,
        after["tag"]
            .as_str()
            .is_some_and(|tag| !tag.is_empty() && tag != "BODY"),
        format!(
            "Tab moves on to the next control ({})",
            after["tag"].as_str().unwrap_or("none")
        ),
    );
    check(
        &mut results,
        after["leaving"] == json!(false),
        "moving on puts the slide back",
    );

    println!("\n5. duplicate, move, morph; play the transition\n");
    thumb(&mut page, 0)?;
    page.evaluate(
        "(()=>{const n=document.querySelectorAll('.ed-sidebar .ed-thumb')[0];[...n.querySelectorAll('button')].find((b)=>/Duplicate slide/.test(b.title+(b.getAttribute('aria-label')??'')))?.click();return true})()",
    )?;
    sleep(300);
    select(&mut page, CARD)?;
    format(&mut page)?;
    fill_expr(
        &mut page,
        "(()=>{const m=[...document.querySelectorAll('.ed-props .ed-layer-block .ed-mini')].find((e)=>[...e.children].some((c)=>c.tagName==='SPAN'&&/^X$/.test(c.textContent.trim())));return m?.querySelector('input')})()",
        "+150",
    )?;
    enter(&mut page)?;
    sleep(400);
    let toast_count = page.evaluate("document.querySelectorAll('.ed-toast .ed-toast-act').length")?;
    check(
        &mut results,
        toast_count == json!(1),
        "moving something on a duplicated slide offers Morph",
    );
    if toast_count == json!(1) {
        click_selector(&mut page, ".ed-toast .ed-toast-act")?;
        sleep(200);
        let transition = doc(&mut page)?.pointer("/slides/1/transition").cloned();
        check(
            &mut results,
            transition == Some(json!("morph")),
            "the offer switches the duplicate to Morph",
        );
    }
    thumb(&mut page, 2)?;
    escape(&mut page)?;
    raw_key(&mut page, "k", "KeyK", 75, 4)?;
    sleep(200);
    type_text(&mut page, "play transition")?;
    sleep(150);
    let offered = page.evaluate("document.querySelector('.ed-cmdk')?.innerText ?? ''")?;
    check(
        &mut results,
        offered.as_str().unwrap_or("").contains("Play transition"),
        "Play transition is a command",
    );
    page.evaluate(
        "(()=>{const drawn=window.__drawn=[];const t0=performance.now();const tick=()=>{const deck=document.querySelector('.bento-present-overlay .reveal');let shown=!!deck;for(let n=deck;shown&&n&&n!==document.documentElement;n=n.parentElement)shown=Number(getComputedStyle(n).opacity)>0;if(shown){const i=[...deck.querySelectorAll('.slides > section')].findIndex((s)=>s.classList.contains('present'));if(i>=0&&drawn[drawn.length-1]?.i!==i)drawn.push({i,ms:Math.round(performance.now()-t0)})}if(performance.now()-t0<2500)requestAnimationFrame(tick)};requestAnimationFrame(tick);return true})()",
    )?;
    enter(&mut page)?;
    let _ = wait_until(&mut page, "window.__drawn.some((e)=>e.i===2)", 2400)?;
    sleep(800);
    let drawn = page.evaluate("window.__drawn")?;
    let entries = drawn.as_array().cloned().unwrap_or_default();
    let sequence = entries
        .iter()
        .map(|entry| {
            format!(
                "{}@{}ms",
                entry["i"].as_i64().unwrap_or(-1),
                entry["ms"].as_i64().unwrap_or(-1)
            )
        })
        .collect::<Vec<_>>()
        .join(" ");
    let indices = entries
        .iter()
        .map(|entry| entry["i"].as_i64().unwrap_or(-1).to_string())
        .collect::<Vec<_>>()
        .join(",");
    let first_ms = entries
        .first()
        .and_then(|entry| entry["ms"].as_i64())
        .unwrap_or(i64::MAX);
    check(
        &mut results,
        indices == "1,2" && first_ms < 600,
        format!(
            "it presents from the slide before and steps into this one, drawing nothing else ({})",
            if sequence.is_empty() {
                "nothing".to_string()
            } else {
                sequence
            }
        ),
    );
    escape(&mut page)?;
    sleep(400);

    println!("\n6. New slide at the bottom adds at the end\n");
    thumb(&mut page, 0)?;
    let before = doc(&mut page)?["slides"]
        .as_array()
        .map(|items| items.len())
        .unwrap_or(0);
    page.evaluate("(()=>{document.querySelector('.ed-sidebar .ed-add-slide')?.click();return true})()")?;
    sleep(200);
    click_selector(&mut page, ".ed-layoutpick-item")?;
    sleep(300);
    let after2 = doc(&mut page)?;
    let after_len = after2["slides"]
        .as_array()
        .map(|items| items.len())
        .unwrap_or(0);
    let current = page.evaluate("window.bento.store?.currentIndex ?? null")?;
    let last_id = after2["slides"]
        .as_array()
        .and_then(|items| items.last())
        .map(|slide| slide["id"].clone())
        .unwrap_or(Value::Null);
    let fixture_ids = slides_fixture();
    let repeated = fixture_ids
        .as_array()
        .map(|items| items.iter().any(|slide| slide["id"] == last_id))
        .unwrap_or(false);
    check(
        &mut results,
        after_len == before + 1 && current != json!(1) && !repeated,
        "the new slide is the last one",
    );

    let errors = exceptions(&mut page);
    check(
        &mut results,
        errors.is_empty(),
        if errors.is_empty() {
            "no page error".to_string()
        } else {
            format!("no page error: {}", errors.join(" | "))
        },
    );
    page.command("Page.close", json!({}))?;
    drop(browser);

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let total = results.len();
    let failed = total - passed;
    if machine {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "command":"test-slides-ux-morph-browser",
                "original_source_sha256":PIN,
                "checks":total,
                "passed":passed,
                "failed":failed
            }))
            .map_err(invalid)?
        );
    }
    println!("\n{passed}/{total} checks passed");
    if failed > 0 {
        return Err(invalid(format!(
            "{failed} slides ux morph browser checks failed"
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_ux_morph_pins_the_complete_original() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(handles("test-slides-ux-morph-browser"));
        assert!(!handles("test-slides-polish3-browser"));
        assert_eq!(normalized_hash(&root.join(SOURCE)).unwrap(), PIN);
    }
}
