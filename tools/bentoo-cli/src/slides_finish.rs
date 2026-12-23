// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides inspector-finish rig.
//! The original wrapper is pinned; OKLCH, tokens, padlock, accessibility and
//! morph linking are exercised with real CDP input in Chrome.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path, thread, time::Duration};

const SOURCE: &str = "scripts/test-slides-finish-browser.mjs";
const PIN: &str = "9fc850d0179fa11ec6e0bcf8566f500e69ede05960aa08fc4ad9b167b29e5d30";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
const BOOT: &str =
    "!!window.bento?.doc && !!document.querySelector('.ed-stage-scale [data-el-id]')";
const INIT: &str = "try{localStorage.setItem('bento-panel-open',JSON.stringify({Export:true,Shadow:true}))}catch{}";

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
        return Err(invalid("slides finish original source changed; review its complete body before updating the pin"));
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

fn click_xy(page: &mut Page, x: f64, y: f64) -> io::Result<()> {
    for kind in ["mouseMoved", "mousePressed", "mouseReleased"] {
        mouse(page, kind, x, y, if kind == "mousePressed" { 1 } else { 0 })?;
    }
    thread::sleep(Duration::from_millis(150));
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
    click_xy(page, x, y)
}

fn click_text(page: &mut Page, selector: &str, text: &str) -> io::Result<()> {
    let point = page.evaluate(&format!(
        "(()=>{{const e=[...document.querySelectorAll({})].find((x)=>x.textContent.includes({}));if(!e)return null;e.scrollIntoView({{block:'center',inline:'nearest'}});const r=e.getBoundingClientRect();return {{x:r.x+r.width/2,y:r.y+r.height/2}}}})()",
        json!(selector),
        json!(text)
    ))?;
    let (Some(x), Some(y)) = (point["x"].as_f64(), point["y"].as_f64()) else {
        return Err(invalid(format!("missing text {text} in {selector}")));
    };
    click_xy(page, x, y)
}

fn js_click(page: &mut Page, selector: &str) -> io::Result<()> {
    if page.evaluate(&format!(
        "(()=>{{const e=document.querySelector({});if(!e)return false;e.click();return true}})()",
        json!(selector)
    ))? != true
    {
        return Err(invalid(format!("missing element {selector}")));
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

fn fill(page: &mut Page, selector: &str, value: &str) -> io::Result<()> {
    let expr = format!(
        "(()=>{{const e=document.querySelector({});if(!e)return false;e.focus();e.value={};e.dispatchEvent(new Event('input',{{bubbles:true}}));e.dispatchEvent(new Event('change',{{bubbles:true}}));return true}})()",
        json!(selector),
        json!(value)
    );
    if page.evaluate(&expr)? != true {
        return Err(invalid(format!("missing field {selector}")));
    }
    thread::sleep(Duration::from_millis(150));
    Ok(())
}

fn el(page: &mut Page, id: &str) -> io::Result<Value> {
    let v = page.evaluate(&format!(
        "JSON.stringify(window.bento.doc.slides.flatMap((s)=>s.elements).find((e)=>e.id==={})??null)",
        json!(id)
    ))?;
    let s = v.as_str().unwrap_or("null");
    serde_json::from_str(s).map_err(invalid)
}

fn select(page: &mut Page, id: &str) -> io::Result<()> {
    click_selector(page, ".ed-side-tabs [data-view=\"layers\"]")?;
    click_selector(
        page,
        &format!(".ed-side-layers .ed-layer[data-id=\"{id}\"]"),
    )?;
    thread::sleep(Duration::from_millis(120));
    Ok(())
}

fn body(key: &str) -> String {
    format!(".ed-props .ed-section[data-key=\"{key}\"] + .ed-section-body")
}

fn oklch_of(hex: &str) -> (f64, f64, f64) {
    let lin = |v: f64| {
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    let channel =
        |at: usize| lin(u8::from_str_radix(&hex[at..at + 2], 16).unwrap_or(0) as f64 / 255.0);
    let (r, g, b) = (channel(1), channel(3), channel(5));
    let l = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b).cbrt();
    let m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b).cbrt();
    let q = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b).cbrt();
    let a = 1.9779984951 * l - 2.428592205 * m + 0.4505937099 * q;
    let bb = 0.0259040371 * l + 0.7827717662 * m - 0.808675766 * q;
    let h = ((bb.atan2(a) * 180.0 / std::f64::consts::PI) + 360.0) % 360.0;
    (
        0.2104542553 * l + 0.793617785 * m - 0.0040720468 * q,
        a.hypot(bb),
        h,
    )
}

pub fn handles(command: &str) -> bool {
    command == "test-slides-finish-browser"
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
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Page.bringToFront", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1600,"height":1000,"deviceScaleFactor":1,"mobile":false}),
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

    let rect = |id: &str, x: i64, y: i64, w: i64, h: i64, extra: Value| -> Value {
        let mut obj = json!({"id":id,"type":"shape","shape":"rect","x":x,"y":y,"w":w,"h":h,"rotation":0,"opacity":1,"fill":"#ff0000","stroke":"transparent","strokeWidth":0,"radius":0});
        if let (Some(map), Some(ext)) = (obj.as_object_mut(), extra.as_object()) {
            for (k, v) in ext {
                map.insert(k.clone(), v.clone());
            }
        }
        obj
    };
    let text = |id: &str, x: i64, y: i64, extra: Value| -> Value {
        let mut obj = json!({"id":id,"type":"text","x":x,"y":y,"w":400,"h":80,"rotation":0,"opacity":1,"html":"Hello","fontSize":20,"fontFamily":"Georgia, serif","fontWeight":400,"color":"#777777","align":"left","valign":"top","lineHeight":1.2});
        if let (Some(map), Some(ext)) = (obj.as_object_mut(), extra.as_object()) {
            for (k, v) in ext {
                map.insert(k.clone(), v.clone());
            }
        }
        obj
    };
    let s1 = json!([
        rect("card", 80, 80, 300, 200, json!({"fill":"#000000"})),
        text("t", 100, 120, json!({"color":"#ffffff"}))
    ]);
    let s2 = json!([
        rect("card2",120,90,300,200,json!({"fill":"#000000"})),
        text("t2",400,400,json!({})),
        {"id":"pic","type":"image","x":800,"y":100,"w":200,"h":150,"rotation":0,"opacity":1,"src":"data:image/gif;base64,R0lGODlhAQABAAAAACw=","fit":"cover"}
    ]);
    let load = format!(
        "(()=>{{const d=JSON.parse(JSON.stringify(window.bento.doc));d.slides=[{{id:'s1',background:'#ffffff',notes:'',transition:'none',elements:{}}},{{id:'s2',background:'#ffffff',notes:'',transition:'morph',elements:{}}}];d.theme.tokens={{set:{{'font.body':{{type:'fontFamily',values:{{default:'Courier New, monospace'}}}},'shadow.card':{{type:'shadow',values:{{default:{{x:0,y:6,blur:18,color:'rgba(0, 0, 0, 0.3)'}}}}}},'opacity.muted':{{type:'opacity',values:{{default:0.5}}}}}}}};return !!window.bento.loadDoc(JSON.stringify(d))}})()",
        json!(s1),
        json!(s2)
    );
    if page.evaluate(&load)? != true {
        return Err(invalid("fixture deck did not load"));
    }
    thread::sleep(Duration::from_millis(400));

    println!("\nOKLCH");
    select(&mut page, "card")?;
    let fill_color = format!("{} input[type=color]", body("Fill"));
    click_selector(&mut page, &fill_color)?;
    check(
        &mut results,
        page.evaluate("!!document.querySelector('.ed-cpop')")? == true,
        "the colour popover is open",
    );
    let anim = page
        .evaluate("getComputedStyle(document.querySelector('.ed-cpop')).animationName")?
        .as_str()
        .unwrap_or("")
        .to_string();
    check(
        &mut results,
        anim == "ed-cpop-in",
        "it arrives with the shared entry animation",
    );
    let _ = page.evaluate("(()=>{const e=document.querySelector('.ed-cpop select');e.value='oklch';e.dispatchEvent(new Event('change',{bubbles:true}));return true})()")?;
    thread::sleep(Duration::from_millis(150));
    let shown = page
        .evaluate("document.querySelector('.ed-cpop-text')?.value??''")?
        .as_str()
        .unwrap_or("")
        .to_string();
    check(
        &mut results,
        shown == "0%, 0, 0",
        format!("black reads as OKLCH \"0%, 0, 0\" ({shown})"),
    );
    fill(&mut page, ".ed-cpop-text", "62.8%, 0.2577, 29.23")?;
    check(
        &mut results,
        page.evaluate("document.querySelector('.ed-cpop-text').classList.contains('is-clamped')")?
            != true,
        "an in-gamut OKLCH is not flagged",
    );
    fill(&mut page, ".ed-cpop-text", "70%, 0.4, 150")?;
    check(
        &mut results,
        page.evaluate("document.querySelector('.ed-cpop-text').classList.contains('is-clamped')")?
            == true,
        "an out-of-gamut OKLCH is clamped and flagged",
    );
    let mapped = page
        .evaluate(&format!(
            "document.querySelector({})?.value??''",
            json!(fill_color)
        ))?
        .as_str()
        .unwrap_or("")
        .to_string();
    let (l, _, h) = oklch_of(&mapped);
    check(&mut results, (l - 0.7).abs() < 0.02 && (h - 150.0).abs() < 4.0 && mapped != "#00d600", format!("oklch(70% 0.4 150) maps to the same lightness and hue in sRGB ({mapped}: L {:.1}%, H {:.1}°)", l * 100.0, h));
    key(&mut page, "Escape", "Escape", 27, 0, None)?;
    thread::sleep(Duration::from_millis(150));
    click_selector(&mut page, &fill_color)?;
    fill(&mut page, ".ed-cpop-text", "62.8%, 0.2577, 29.23")?;
    key(&mut page, "Enter", "Enter", 13, 0, Some("\r"))?;
    thread::sleep(Duration::from_millis(150));
    click_xy(&mut page, 5.0, 5.0)?;
    let fill_val = el(&mut page, "card")?["fill"]
        .as_str()
        .unwrap_or("")
        .to_lowercase();
    check(
        &mut results,
        ["#ff0000", "#fe0000", "#ff0100"].contains(&fill_val.as_str()),
        format!("oklch(62.8% 0.2577 29.23) is sRGB red ({fill_val})"),
    );

    println!("\ntokens of every type");
    click_selector(&mut page, ".ed-side-tabs [data-view=\"tokens\"]")?;
    let groups = page
        .evaluate("[...document.querySelectorAll('.ed-tokens-group')].map((g)=>g.dataset.type)")?;
    let groups = groups
        .as_array()
        .map(|a| a.iter().filter_map(|v| v.as_str()).collect::<Vec<_>>())
        .unwrap_or_default();
    let offered = page
        .evaluate("document.querySelectorAll('.ed-tokens-addrow .ed-tokens-addkind').length")?
        .as_u64()
        .unwrap_or(0);
    check(
        &mut results,
        ["color", "opacity", "fontFamily", "shadow"]
            .iter()
            .all(|t| groups.contains(t))
            && groups.len() as u64 + offered == 6,
        format!(
            "the view groups every type it has, and offers the rest in one row ({}+{})",
            groups.join(", "),
            offered
        ),
    );
    let preview_font = page.evaluate("document.querySelector('.ed-tokens-group[data-type=\"fontFamily\"] .ed-token-preview')?.style.fontFamily??''")?.as_str().unwrap_or("").to_string();
    check(
        &mut results,
        preview_font.contains("Courier"),
        "a font token previews in its face",
    );
    let preview_shadow = page.evaluate("document.querySelector('.ed-tokens-group[data-type=\"shadow\"] .ed-token-preview')?.style.boxShadow??''")?.as_str().unwrap_or("").to_string();
    check(
        &mut results,
        preview_shadow.contains("18px"),
        "a shadow token previews its shadow",
    );
    let opacity_val = page.evaluate("document.querySelector('.ed-tokens-group[data-type=\"opacity\"] .ed-token-value')?.textContent??''")?.as_str().unwrap_or("").to_string();
    check(
        &mut results,
        opacity_val == "50%",
        "an opacity token shows as a percentage",
    );
    select(&mut page, "t")?;
    js_click(
        &mut page,
        ".ed-props .ed-token-wrap:has(select) .ed-token-dot",
    )?;
    click_selector(&mut page, ".ed-tokpick-opt[data-key=\"font.body\"]")?;
    let te = el(&mut page, "t")?;
    check(
        &mut results,
        te["fontFamily"] == "Courier New, monospace"
            && te["themeRefs"]["fontFamily"] == "$font.body",
        "the font select binds a font token",
    );
    click_selector(&mut page, ".ed-side-tabs [data-view=\"tokens\"]")?;
    click_selector(
        &mut page,
        ".ed-tokens-group[data-type=\"fontFamily\"] .ed-token-value",
    )?;
    fill(
        &mut page,
        ".ed-tokens-group[data-type=\"fontFamily\"] input.ed-edit-field",
        "Arial, sans-serif",
    )?;
    key(&mut page, "Enter", "Enter", 13, 0, Some("\r"))?;
    thread::sleep(Duration::from_millis(250));
    check(
        &mut results,
        el(&mut page, "t")?["fontFamily"] == "Arial, sans-serif",
        "editing the token moves the text with it",
    );
    select(&mut page, "card")?;
    if el(&mut page, "card")?["shadow"].is_null() {
        click_selector(
            &mut page,
            ".ed-props .ed-section[data-key=\"Shadow\"] .ed-sec-act:not(.ed-sec-cat)",
        )?;
    }
    check(
        &mut results,
        !el(&mut page, "card")?["shadow"].is_null(),
        "the card has a shadow to bind",
    );
    click_selector(
        &mut page,
        ".ed-props .ed-section[data-key=\"Shadow\"] .ed-sec-cat",
    )?;
    click_selector(&mut page, ".ed-tokpick-opt[data-key=\"shadow.card\"]")?;
    let card = el(&mut page, "card")?;
    check(
        &mut results,
        card["shadow"]["blur"] == 18 && card["themeRefs"]["shadow"] == "$shadow.card",
        format!(
            "the Shadow section binds a shadow token ({})",
            card["shadow"]
        ),
    );
    let op_dot = page
        .evaluate(
            "document.querySelectorAll('.ed-props .ed-grid2 .ed-has-token .ed-token-dot').length",
        )?
        .as_u64()
        .unwrap_or(0);
    if op_dot > 0 {
        js_click(&mut page, ".ed-props .ed-grid2 .ed-has-token .ed-token-dot")?;
        let offer = page.evaluate("[...document.querySelectorAll('.ed-tokpick-opt[data-key=\"opacity.muted\"]')].filter((e)=>e.textContent.includes('50%')).length")?.as_u64().unwrap_or(0);
        check(
            &mut results,
            offer == 1,
            "the opacity field offers the opacity token, shown as 50%",
        );
        key(&mut page, "Escape", "Escape", 27, 0, None)?;
    } else {
        check(&mut results, false, "the opacity field has a token dot");
    }

    println!("\nthe padlock");
    let lock = ".ed-props .ed-ratio-lock";
    let pressed = page
        .evaluate(&format!(
            "document.querySelector({})?.getAttribute('aria-pressed')??''",
            json!(lock)
        ))?
        .as_str()
        .unwrap_or("")
        .to_string();
    check(&mut results, pressed == "false", "a shape starts unlocked");
    click_selector(&mut page, lock)?;
    check(
        &mut results,
        el(&mut page, "card")?["keepAspectRatio"] == true,
        "the padlock writes keepAspectRatio: true",
    );
    let w_field = ".ed-props .ed-mini input[aria-label=\"W\"]";
    fill(&mut page, w_field, "600")?;
    key(&mut page, "Enter", "Enter", 13, 0, Some("\r"))?;
    thread::sleep(Duration::from_millis(200));
    let c = el(&mut page, "card")?;
    check(
        &mut results,
        c["w"] == 600 && c["h"] == 400,
        format!("a typed W carries H along ({}×{})", c["w"], c["h"]),
    );
    page.evaluate("window.bento.undo();true")?;
    thread::sleep(Duration::from_millis(200));
    let c = el(&mut page, "card")?;
    check(
        &mut results,
        c["w"] == 300 && c["h"] == 200,
        format!("one undo puts both back ({}×{})", c["w"], c["h"]),
    );

    println!("\naccessibility");
    select(&mut page, "t")?;
    let a11y = page
        .evaluate("document.querySelector('.ed-props .ed-a11y')?.textContent??''")?
        .as_str()
        .unwrap_or("")
        .to_string();
    check(
        &mut results,
        a11y.contains("4.00:1") && a11y.contains("Fails"),
        format!(
            "white 20px text on the red card: 4.00:1, fails AA ({})",
            a11y.trim()
        ),
    );
    key(&mut page, "Escape", "Escape", 27, 0, None)?;
    click_xy(&mut page, 5.0, 300.0)?;
    key(&mut page, "ArrowRight", "ArrowRight", 39, 0, None)?;
    thread::sleep(Duration::from_millis(350));
    if page
        .evaluate("document.querySelectorAll('.ed-stage-scale [data-el-id=\"t2\"]').length")?
        .as_u64()
        .unwrap_or(0)
        > 0
    {
        select(&mut page, "t2")?;
        let grey = page
            .evaluate("document.querySelector('.ed-props .ed-a11y')?.textContent??''")?
            .as_str()
            .unwrap_or("")
            .to_string();
        check(
            &mut results,
            grey.contains("4.48:1") && grey.contains("Fails"),
            format!(
                "#777 on white is 4.48:1 — fails AA for body text ({})",
                grey.trim()
            ),
        );
        select(&mut page, "pic")?;
        fill(
            &mut page,
            ".ed-props .ed-a11y-alt",
            "A one-pixel test picture",
        )?;
        key(&mut page, "Enter", "Enter", 13, 0, Some("\r"))?;
        thread::sleep(Duration::from_millis(250));
        check(
            &mut results,
            el(&mut page, "pic")?["alt"] == "A one-pixel test picture",
            "the alt text is written to the element",
        );
        let role = page.evaluate("(()=>{const n=document.querySelector('.ed-stage-scale [data-el-id=\"pic\"]');return n?.getAttribute('role')==='img'&&n?.getAttribute('aria-label')==='A one-pixel test picture'})()")? == true;
        check(
            &mut results,
            role,
            "and rendered as role=img with that label",
        );

        println!("\nthe morph link toggle");
        select(&mut page, "card2")?;
        click_text(&mut page, ".ed-props .ed-tabs [role=\"tab\"]", "Animate")?;
        let label_input = "(()=>{const l=[...document.querySelectorAll('.ed-props label.ed-row')].find((x)=>x.textContent.includes('Morph from the slide before'));return l?.querySelector('input')?.checked??null})()";
        check(
            &mut results,
            page.evaluate(label_input)? == false,
            "card2 does not morph from the slide before yet",
        );
        page.evaluate("(()=>{const l=[...document.querySelectorAll('.ed-props label.ed-row')].find((x)=>x.textContent.includes('Morph from the slide before'));const i=l?.querySelector('input');if(i){i.focus();i.checked=true;i.dispatchEvent(new Event('change',{bubbles:true}))}return true})()")?;
        thread::sleep(Duration::from_millis(250));
        check(
            &mut results,
            el(&mut page, "card2")?["morphId"] == "card",
            "the toggle pairs it with its look-alike, card",
        );
        page.evaluate("(()=>{const l=[...document.querySelectorAll('.ed-props label.ed-row')].find((x)=>x.textContent.includes('Morph from the slide before'));const i=l?.querySelector('input');if(i){i.focus();i.checked=false;i.dispatchEvent(new Event('change',{bubbles:true}))}return true})()")?;
        thread::sleep(Duration::from_millis(250));
        check(
            &mut results,
            el(&mut page, "card2")?["morphId"].is_null(),
            "unchecking unpairs it",
        );
    } else {
        check(&mut results, false, "the second slide could be reached");
    }

    println!("\nreduced motion");
    page.command(
        "Emulation.setEmulatedMedia",
        json!({"features":[{"name":"prefers-reduced-motion","value":"reduce"}]}),
    )?;
    let _ = select(&mut page, "card2");
    let _ = click_text(&mut page, ".ed-props .ed-tabs [role=\"tab\"]", "Format");
    let _ = click_selector(&mut page, &fill_color);
    thread::sleep(Duration::from_millis(150));
    let anim = page.evaluate("(()=>{const c=document.querySelector('.ed-cpop');return c?getComputedStyle(c).animationName:'missing'})()")?.as_str().unwrap_or("").to_string();
    check(
        &mut results,
        anim == "none",
        "under reduced motion the popover just appears",
    );
    key(&mut page, "Escape", "Escape", 27, 0, None)?;

    let errors = exceptions(&mut page);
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
            json!({"command":"test-slides-finish-browser","passed":passed,"checks":total,"failures":total-passed})
        );
    }
    println!("\n{passed}/{total} checks passed");
    if passed != total {
        return Err(invalid(format!("{} checks failed", total - passed)));
    }
    Ok(())
}
