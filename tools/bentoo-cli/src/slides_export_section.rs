// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides inspector Export section rig.
//! The original wrapper is pinned; PNG/SVG exports, blend sanitization,
//! clipboard payload and panel geometry are checked in Chrome over CDP.
use crate::browser::{Browser, Page};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::Path,
    thread,
    time::{Duration, Instant},
};

const SOURCE: &str = "scripts/test-slides-export-section-browser.mjs";
const PIN: &str = "989096cfba72eb99cf370539268d18554a5fb7960f815f5d27a970bc81169fee";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
const BOOT: &str =
    "!!window.bento?.doc && !!document.querySelector('.ed-stage-scale [data-el-id]')";
const INIT: &str = "(()=>{try{localStorage.setItem('bento-panel-open',JSON.stringify({Export:true}))}catch{};window.__clips=[];const clip=navigator.clipboard??{};Object.defineProperty(navigator,'clipboard',{configurable:true,value:Object.assign(Object.create(Object.getPrototypeOf(clip)??Object.prototype),clip,{writeText:(t)=>{window.__clips.push(String(t));return Promise.resolve()},readText:()=>Promise.resolve(window.__clips.at(-1)??'')})});window.__blobs=new Map();const createObjectURL=URL.createObjectURL.bind(URL);URL.createObjectURL=(b)=>{const u=createObjectURL(b);window.__blobs.set(u,b);return u};window.__downloads=[];const anchorClick=HTMLAnchorElement.prototype.click;HTMLAnchorElement.prototype.click=function(){if(this.download&&window.__blobs.has(this.href))window.__downloads.push({name:this.download,url:this.href});return anchorClick.call(this)};return true})()";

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
        return Err(invalid(
            "slides export-section original source changed; review its complete body before updating the pin",
        ));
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

fn mouse(
    page: &mut Page,
    kind: &str,
    x: f64,
    y: f64,
    buttons: i32,
    modifiers: u32,
) -> io::Result<()> {
    page.command(
        "Input.dispatchMouseEvent",
        json!({
            "type":kind,"x":x,"y":y,"modifiers":modifiers,
            "button":if kind == "mouseMoved" { "none" } else { "left" },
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
        mouse(
            page,
            kind,
            x,
            y,
            if kind == "mousePressed" { 1 } else { 0 },
            0,
        )?;
    }
    thread::sleep(Duration::from_millis(150));
    Ok(())
}

fn click_text(page: &mut Page, selector: &str, text: &str) -> io::Result<()> {
    let point = page.evaluate(&format!(
        "(()=>{{const e=[...document.querySelectorAll({})].find((x)=>x.textContent.includes({}));if(!e)return null;const r=e.getBoundingClientRect();return {{x:r.x+r.width/2,y:r.y+r.height/2}}}})()",
        json!(selector),
        json!(text)
    ))?;
    let (Some(x), Some(y)) = (point["x"].as_f64(), point["y"].as_f64()) else {
        return Err(invalid(format!("missing text {text} in {selector}")));
    };
    for kind in ["mouseMoved", "mousePressed", "mouseReleased"] {
        mouse(
            page,
            kind,
            x,
            y,
            if kind == "mousePressed" { 1 } else { 0 },
            0,
        )?;
    }
    thread::sleep(Duration::from_millis(150));
    Ok(())
}

fn key(page: &mut Page, name: &str, code: &str, vk: u32, modifiers: u32) -> io::Result<()> {
    for kind in ["rawKeyDown", "keyUp"] {
        page.command(
            "Input.dispatchKeyEvent",
            json!({"type":kind,"key":name,"code":code,
                   "windowsVirtualKeyCode":vk,"nativeVirtualKeyCode":vk,
                   "modifiers":if kind == "rawKeyDown" { modifiers } else { 0 }}),
        )?;
    }
    Ok(())
}

fn select_option(page: &mut Page, selector: &str, value: &str) -> io::Result<()> {
    if page.evaluate(&format!(
        "(()=>{{const e=document.querySelector({});if(!e)return false;e.value={};e.dispatchEvent(new Event('change',{{bubbles:true}}));return true}})()",
        json!(selector),
        json!(value)
    ))? != true {
        return Err(invalid(format!("missing select {selector}")));
    }
    thread::sleep(Duration::from_millis(150));
    Ok(())
}

fn load(page: &mut Page, slides: Value) -> io::Result<()> {
    page.evaluate(&format!(
        "(()=>{{const d=JSON.parse(JSON.stringify(window.bento.doc));d.slides={};return !!window.bento.loadDoc(JSON.stringify(d))}})()",
        json!(slides)
    ))?;
    thread::sleep(Duration::from_millis(400));
    Ok(())
}

fn download(page: &mut Page, label: &str) -> io::Result<(String, Vec<u8>)> {
    let (fmt, scale) = match label {
        "SVG" => ("svg", "1"),
        "JPG" => ("jpeg", "1"),
        "PNG 2×" => ("png", "2"),
        _ => ("png", "1"),
    };
    let fmt_selector = ".ed-props .ed-export-row select[aria-label=\"Format\"]";
    let scale_selector = ".ed-props .ed-export-row select[aria-label=\"Scale\"]";
    select_option(page, fmt_selector, fmt)?;
    if fmt != "svg" {
        select_option(page, scale_selector, scale)?;
    }
    let before = page
        .evaluate("window.__downloads.length")?
        .as_u64()
        .unwrap_or(0);
    click_selector(page, ".ed-props .ed-export-rows .ed-export-btn")?;
    let until = Instant::now() + Duration::from_secs(15);
    loop {
        if page
            .evaluate("window.__downloads.length")?
            .as_u64()
            .unwrap_or(0)
            > before
        {
            let value = page.evaluate(
                "(async()=>{const d=window.__downloads.at(-1);const b=window.__blobs.get(d.url);const buf=new Uint8Array(await b.arrayBuffer());let s='';for(let i=0;i<buf.length;i++)s+=String.fromCharCode(buf[i]);return {name:d.name,b64:btoa(s)}})()",
            )?;
            if let (Some(name), Some(b64)) = (value["name"].as_str(), value["b64"].as_str()) {
                if let Ok(bytes) = STANDARD.decode(b64) {
                    if !bytes.is_empty() {
                        return Ok((name.to_string(), bytes));
                    }
                }
            }
        }
        if Instant::now() >= until {
            let errors = exceptions(page).join(" | ");
            return Err(invalid(format!(
                "no download produced for {label} ({errors})"
            )));
        }
        thread::sleep(Duration::from_millis(100));
    }
}

fn png_size(buf: &[u8]) -> (u32, u32) {
    let read = |at: usize| {
        buf.get(at..at + 4)
            .and_then(|s| <[u8; 4]>::try_from(s).ok())
            .map(u32::from_be_bytes)
            .unwrap_or(0)
    };
    (read(16), read(20))
}

fn pixel(page: &mut Page, b64: &str, x: u32, y: u32) -> io::Result<Vec<u8>> {
    let expr = format!(
        r#"(async()=>{{const img=new Image();img.src='data:image/png;base64,'+{b};await img.decode();const c=document.createElement('canvas');c.width=img.width;c.height=img.height;const g=c.getContext('2d');g.drawImage(img,0,0);return [...g.getImageData({x},{y},1,1).data]}})()"#,
        b = json!(b64)
    );
    Ok(page
        .evaluate(&expr)?
        .as_array()
        .map(|a| a.iter().map(|v| v.as_u64().unwrap_or(0) as u8).collect())
        .unwrap_or_default())
}

fn select_el(page: &mut Page, id: &str) -> io::Result<()> {
    let point = page.evaluate(&format!(
        "(()=>{{const e=document.querySelector({});if(!e)return null;e.scrollIntoView({{block:'center',inline:'nearest'}});const r=e.getBoundingClientRect();return {{x:r.x+r.width/2,y:r.y+r.height/2}}}})()",
        json!(format!(".ed-stage-scale [data-el-id=\"{id}\"]"))
    ))?;
    let (Some(x), Some(y)) = (point["x"].as_f64(), point["y"].as_f64()) else {
        return Err(invalid(format!("missing element {id}")));
    };
    for kind in ["mouseMoved", "mousePressed", "mouseReleased"] {
        mouse(
            page,
            kind,
            x,
            y,
            if kind == "mousePressed" { 1 } else { 0 },
            0,
        )?;
    }
    thread::sleep(Duration::from_millis(250));
    Ok(())
}

fn rect(id: &str, x: i64, y: i64, w: i64, h: i64, extra: Value) -> Value {
    let mut v = json!({
        "id":id,"type":"shape","shape":"rect","x":x,"y":y,"w":w,"h":h,
        "rotation":0,"opacity":1,"fill":"#ff0000","stroke":"transparent",
        "strokeWidth":0,"radius":0
    });
    if let (Some(obj), Some(ext)) = (v.as_object_mut(), extra.as_object()) {
        for (k, val) in ext {
            obj.insert(k.clone(), val.clone());
        }
    }
    v
}

fn words(id: &str, x: i64, y: i64, extra: Value) -> Value {
    let mut v = json!({
        "id":id,"type":"text","x":x,"y":y,"w":160,"h":40,"rotation":0,
        "opacity":1,"html":"Hello","fontSize":24,"fontFamily":"Inter",
        "fontWeight":400,"color":"#111111"
    });
    if let (Some(obj), Some(ext)) = (v.as_object_mut(), extra.as_object()) {
        for (k, val) in ext {
            obj.insert(k.clone(), val.clone());
        }
    }
    v
}

fn order(svg: &str) -> Vec<String> {
    use std::sync::OnceLock;
    static RE: OnceLock<regex::Regex> = OnceLock::new();
    let re = RE.get_or_init(|| regex::Regex::new(r#"data-el-id="([^"]+)""#).unwrap());
    re.captures_iter(svg).map(|c| c[1].to_string()).collect()
}

pub fn handles(command: &str) -> bool {
    command == "test-slides-export-section-browser"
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

    load(
        &mut page,
        json!([{"id":"s1","background":"#ffffff","notes":"","transition":"none",
                "elements":[rect("a",100,100,200,100,json!({})), rect("b",600,300,100,100,json!({"rotation":45,"fill":"#0000ff"}))]}]),
    )?;
    let size = page.evaluate("window.bento.doc.size")?;
    let format_tab = |p: &mut Page| -> io::Result<String> {
        Ok(p.evaluate("document.querySelector('.ed-props [role=tab][aria-selected=\"true\"]')?.textContent?.trim()??''")?
            .as_str().unwrap_or("").to_string())
    };
    let export_last = |p: &mut Page| -> io::Result<String> {
        Ok(p.evaluate("[...document.querySelectorAll('.ed-props .ed-section')].filter((h)=>h.offsetParent!==null).at(-1)?.dataset.key??''")?
            .as_str().unwrap_or("").to_string())
    };

    key(&mut page, "Escape", "Escape", 27, 0)?;
    thread::sleep(Duration::from_millis(150));
    check(
        &mut results,
        export_last(&mut page)? == "Export",
        format!(
            "Export is the last section on the {} tab",
            format_tab(&mut page)?
        ),
    );
    let (s2_name, s2) = download(&mut page, "PNG 2×")?;
    let (w2, h2) = png_size(&s2);
    check(
        &mut results,
        w2 as u64 == size["width"].as_u64().unwrap_or(0) * 2
            && h2 as u64 == size["height"].as_u64().unwrap_or(0) * 2,
        format!("PNG 2× is the slide at 2× ({w2}×{h2}, {s2_name})"),
    );

    select_el(&mut page, "a")?;
    check(
        &mut results,
        export_last(&mut page)? == "Export",
        "Export closes the element's Format tab too",
    );
    let (_, e1) = download(&mut page, "PNG 1×")?;
    let (ew, eh) = png_size(&e1);
    check(
        &mut results,
        format!("{ew}×{eh}") == "200×100",
        format!("PNG 1× is the element's box ({ew}×{eh})"),
    );
    let red = pixel(&mut page, &STANDARD.encode(&e1), 3, 3)?;
    check(
        &mut results,
        red.len() == 4 && red[0] > 200 && red[1] < 60 && red[2] < 60 && red[3] > 200,
        format!(
            "its corner is the element's red ({})",
            red.iter().map(u8::to_string).collect::<Vec<_>>().join(",")
        ),
    );
    let (svg_name, svg) = download(&mut page, "SVG")?;
    let text = String::from_utf8_lossy(&svg).to_string();
    let view_box = regex::Regex::new(r#"viewBox="[^"]+""#)
        .unwrap()
        .find(&text)
        .map(|m| m.as_str().to_string())
        .unwrap_or_else(|| "none".into());
    check(
        &mut results,
        svg_name.ends_with(".svg") && text.contains("viewBox=\"100 100 200 100\""),
        format!("SVG frames the same box ({view_box})"),
    );

    let blend_svg = |p: &mut Page, blend: &str| -> io::Result<String> {
        p.evaluate(&format!(
            "(()=>{{window.bento.doc.slides[0].elements.find((e)=>e.id==='a').blend={};return true}})()",
            json!(blend)
        ))?;
        Ok(String::from_utf8_lossy(&download(p, "SVG")?.1).to_string())
    };
    let kept = blend_svg(&mut page, "multiply")?;
    check(
        &mut results,
        kept.contains("style=\"mix-blend-mode:multiply\""),
        "a blend keyword is written into the SVG (the row can see the attribute)",
    );
    let hostile = blend_svg(
        &mut page,
        "multiply;mask-image:url(https://example.invalid/x.png)",
    )?;
    check(
        &mut results,
        !hostile.contains("mask-image")
            && !hostile.contains("example.invalid")
            && !hostile.contains("mix-blend-mode"),
        "a blend that is not a keyword writes nothing",
    );
    page.evaluate("delete window.bento.doc.slides[0].elements.find((e)=>e.id==='a').blend;true")?;

    select_el(&mut page, "b")?;
    let (_, r1) = download(&mut page, "PNG 1×")?;
    let (rw, rh) = png_size(&r1);
    check(
        &mut results,
        (rw as i64 - 142).abs() <= 2 && (rh as i64 - 142).abs() <= 2,
        format!("a 100px square at 45° exports its 142px cover box ({rw}×{rh})"),
    );

    select_el(&mut page, "a")?;
    click_selector(
        &mut page,
        ".ed-props .ed-export-row button[aria-haspopup=\"menu\"]",
    )?;
    click_text(&mut page, ".ed-ctxmenu-item", "Copy as JSON")?;
    thread::sleep(Duration::from_millis(250));
    let clip_text = page
        .evaluate("navigator.clipboard.readText()")?
        .as_str()
        .unwrap_or("")
        .to_string();
    let clip: Value = serde_json::from_str(&clip_text).unwrap_or(json!({}));
    check(
        &mut results,
        clip["__bento"] == "clip" && clip["kind"] == "elements" && clip["elements"][0]["id"] == "a",
        format!(
            "the clipboard holds ⌘C's payload for the selection ({}, {})",
            clip["kind"],
            clip["elements"].as_array().map(Vec::len).unwrap_or(0)
        ),
    );

    let fixed = page.evaluate(
        r#"(()=>{const head=document.querySelector('.ed-props .ed-section[data-key="Export"]');const rows=[...document.querySelectorAll('.ed-props .ed-export-row')];const r=rows[0];const go=document.querySelector('.ed-props .ed-export-rows .ed-export-btn');const [s1,s2]=r?.querySelectorAll('select')??[];return {act:!!head?.querySelector('.ed-sec-act'),rows:rows.length,kids:r?.children.length,minus:!!r?.querySelector('button[title*="Remove"], button[aria-label*="Remove"]'),eq:!!s1&&!!s2&&Math.abs(s1.getBoundingClientRect().width-s2.getBoundingClientRect().width)<1,full:!!go&&!!r&&Math.abs(go.getBoundingClientRect().width-r.getBoundingClientRect().width)<1,named:/Export/.test(go?.textContent??'')}})()"#,
    )?;
    check(
        &mut results,
        fixed["act"] == false,
        "the Export header has no + — only its fold",
    );
    check(
        &mut results,
        fixed["rows"] == 1 && fixed["kids"] == 3 && fixed["minus"] == false,
        format!(
            "one fixed row: scale · format · ⋯, no − ({} row, {} controls)",
            fixed["rows"], fixed["kids"]
        ),
    );
    check(
        &mut results,
        fixed["eq"] == true && fixed["full"] == true && fixed["named"] == true,
        "scale and format share the row; one full-width button, named for the selection, exports it",
    );
    select_option(
        &mut page,
        ".ed-props .ed-export-row select[aria-label=\"Format\"]",
        "svg",
    )?;
    check(
        &mut results,
        page.evaluate("document.querySelector('.ed-props .ed-export-row select[aria-label=\"Scale\"]').disabled")? == true,
        "an SVG has no scale to pick",
    );
    select_option(
        &mut page,
        ".ed-props .ed-export-row select[aria-label=\"Format\"]",
        "png",
    )?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1600,"height":560,"deviceScaleFactor":1,"mobile":false}),
    )?;
    thread::sleep(Duration::from_millis(200));
    page.evaluate("document.querySelector('.ed-props .ed-export-btn').scrollIntoView();true")?;
    thread::sleep(Duration::from_millis(150));
    let top0 = page
        .evaluate("document.querySelector('.ed-props').scrollTop")?
        .as_f64()
        .unwrap_or(0.0);
    select_option(
        &mut page,
        ".ed-props .ed-export-row select[aria-label=\"Scale\"]",
        "2",
    )?;
    select_option(
        &mut page,
        ".ed-props .ed-export-row select[aria-label=\"Format\"]",
        "jpeg",
    )?;
    let top1 = page
        .evaluate("document.querySelector('.ed-props').scrollTop")?
        .as_f64()
        .unwrap_or(0.0);
    check(
        &mut results,
        top0 > 100.0 && (top1 - top0).abs() < 2.0,
        format!("changing Scale and Format keeps the panel's scroll ({top0} → {top1})"),
    );
    select_option(
        &mut page,
        ".ed-props .ed-export-row select[aria-label=\"Format\"]",
        "png",
    )?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1600,"height":1000,"deviceScaleFactor":1,"mobile":false}),
    )?;
    thread::sleep(Duration::from_millis(200));

    load(
        &mut page,
        json!([{"id":"s1","background":"#ffffff","notes":"","transition":"none","elements":[
            rect("row",100,100,464,132,json!({"fill":"transparent","layout":{"dir":"row","gap":16,"pad":[16,16,16,16]}})),
            rect("c1",116,116,200,100,json!({"fill":"#00aa00","parentId":"row","layout":{"dir":"col","gap":8,"pad":[16,16,16,16]}})),
            words("t1",132,132,json!({"parentId":"c1"})),
            rect("c2",332,116,200,100,json!({"fill":"#00aa00","parentId":"row","layout":{"dir":"col","gap":8,"pad":[16,16,16,16]}})),
            words("t2",348,132,json!({"parentId":"c2"})),
            rect("z",700,400,300,120,json!({"fill":"#0000ff"})),
            words("a1",720,410,json!({})), words("a2",720,460,json!({})),
            words("e0",100,600,json!({"html":""}))
        ]}]),
    )?;
    let pick = |p: &mut Page, ids: &[&str]| -> io::Result<()> {
        key(p, "Escape", "Escape", 27, 0)?;
        thread::sleep(Duration::from_millis(100));
        let expr = format!(
            "(()=>{{[{}].forEach((id,i)=>document.querySelector(`.ed-layer[data-id=\"${{id}}\"]`)?.dispatchEvent(new MouseEvent('click',{{bubbles:true,shiftKey:i>0}})));return true}})()",
            ids.iter().map(|id| json!(id).to_string()).collect::<Vec<_>>().join(",")
        );
        p.evaluate(&expr)?;
        thread::sleep(Duration::from_millis(250));
        Ok(())
    };
    pick(&mut page, &["a2", "a1", "z"])?;
    let multi = order(&String::from_utf8_lossy(&download(&mut page, "SVG")?.1));
    check(
        &mut results,
        multi.join(",") == "z,a1,a2",
        format!(
            "a multi-selection exports in the slide's paint order, not the selection's ({})",
            multi.join(",")
        ),
    );
    pick(&mut page, &["row"])?;
    let row_ids = order(&String::from_utf8_lossy(&download(&mut page, "SVG")?.1));
    pick(&mut page, &["c1"])?;
    let card = String::from_utf8_lossy(&download(&mut page, "SVG")?.1).to_string();
    let (_, png) = download(&mut page, "PNG 1×")?;
    let b64 = STANDARD.encode(&png);
    let mid = pixel(&mut page, &b64, 4, png_size(&png).1.saturating_sub(4))?;
    check(
        &mut results,
        row_ids.join(",") == "row,c1,t1,c2,t2"
            && order(&card).join(",") == "c1,t1"
            && (card.contains("#00aa00") || card.to_lowercase().contains("rgb(0, 170, 0)"))
            && mid.len() == 4
            && mid[1] > 150
            && mid[3] > 200,
        format!(
            "a selected frame exports with everything inside it (Row: {}; card: {}, PNG corner {})",
            row_ids.join(","),
            order(&card).join(","),
            mid.iter().map(u8::to_string).collect::<Vec<_>>().join(",")
        ),
    );
    let mut graded = Vec::new();
    for id in ["row", "e0"] {
        pick(&mut page, &[id])?;
        let has_a11y = page.evaluate("document.querySelectorAll('.ed-props .ed-a11y').length")?;
        if has_a11y != 0 {
            graded.push(format!(
                "{id}: {}",
                page.evaluate("document.querySelector('.ed-props .ed-a11y').textContent")?
            ));
        }
    }
    pick(&mut page, &["c1"])?;
    let card1 = page.evaluate("document.querySelectorAll('.ed-props .ed-a11y').length")?;
    check(
        &mut results,
        graded.is_empty() && card1 == 1,
        format!("contrast says nothing where nothing is painted, and still grades a filled card ({}, card {card1})", if graded.is_empty() { "none".to_string() } else { graded.join("; ") }),
    );
    let errors = exceptions(&mut page);
    check(
        &mut results,
        errors.is_empty(),
        format!(
            "no page errors{}",
            errors.first().map(|e| format!(": {e}")).unwrap_or_default()
        ),
    );

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let total = results.len();
    if machine {
        println!(
            "{}",
            json!({"command":"test-slides-export-section-browser","passed":passed,"checks":total,"failures":total-passed})
        );
    }
    println!("\n{passed}/{total} checks passed");
    if passed != total {
        return Err(invalid(format!("{} checks failed", total - passed)));
    }
    Ok(())
}
