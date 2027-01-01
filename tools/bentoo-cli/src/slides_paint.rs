// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The Bento authors
//! Native counterpart of the paint end-to-end packaged editor rig.
//! The original wrapper is pinned; the packaged slides editor is driven over
//! CDP with real pointer, keyboard and canvas sampling, without Playwright,
//! Node or a JavaScript host process.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::Path,
    thread,
    time::{Duration, Instant},
};

const SOURCE: &str = "scripts/test-slides-paint-browser.mjs";
const PIN: &str = "ae59a77797395d05cc5a061e741560dd3d5065ee75ad043402cec5424a367488";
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

fn approve(root: &Path) -> io::Result<String> {
    if normalized_hash(&root.join(SOURCE))? != PIN {
        return Err(invalid(
            "slides paint original source changed; review its complete body before updating the pin",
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

fn js(template: &str, args: &[(&str, Value)]) -> String {
    let mut out = template.to_string();
    for (name, value) in args {
        out = out.replace(&format!("@@{name}@@"), &value.to_string());
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn mouse(
    page: &mut Page,
    kind: &str,
    x: f64,
    y: f64,
    button: &str,
    buttons: i32,
    modifiers: u32,
    click_count: i32,
) -> io::Result<()> {
    page.command(
        "Input.dispatchMouseEvent",
        json!({
            "type":kind,"x":x,"y":y,"button":button,"buttons":buttons,
            "clickCount":click_count,"pointerType":"mouse","modifiers":modifiers
        }),
    )?;
    Ok(())
}

fn click_at(page: &mut Page, x: f64, y: f64) -> io::Result<()> {
    click_at_mods(page, x, y, 0)
}

fn click_at_mods(page: &mut Page, x: f64, y: f64, modifiers: u32) -> io::Result<()> {
    mouse(page, "mouseMoved", x, y, "none", 0, modifiers, 1)?;
    mouse(page, "mousePressed", x, y, "left", 1, modifiers, 1)?;
    mouse(page, "mouseReleased", x, y, "left", 0, modifiers, 1)?;
    Ok(())
}

fn drag(page: &mut Page, from: (f64, f64), to: (f64, f64), steps: u32) -> io::Result<()> {
    mouse(page, "mouseMoved", from.0, from.1, "none", 0, 0, 1)?;
    mouse(page, "mousePressed", from.0, from.1, "left", 1, 0, 1)?;
    for step in 1..=steps {
        let t = f64::from(step) / f64::from(steps);
        mouse(
            page,
            "mouseMoved",
            from.0 + (to.0 - from.0) * t,
            from.1 + (to.1 - from.1) * t,
            "none",
            1,
            0,
            1,
        )?;
    }
    mouse(page, "mouseReleased", to.0, to.1, "left", 0, 0, 1)?;
    Ok(())
}

fn center(page: &mut Page, expression: &str) -> io::Result<Option<(f64, f64)>> {
    let value = page.evaluate(&format!(
        "(()=>{{const e={expression};if(!e)return null;e.scrollIntoView({{block:'center',inline:'nearest'}});const r=e.getBoundingClientRect();if(!r.width||!r.height)return null;return {{x:r.x+r.width/2,y:r.y+r.height/2}}}})()"
    ))?;
    Ok(match (value["x"].as_f64(), value["y"].as_f64()) {
        (Some(x), Some(y)) => Some((x, y)),
        _ => None,
    })
}

fn click_expr(page: &mut Page, expression: &str, millis: u64) -> io::Result<()> {
    let until = Instant::now() + Duration::from_millis(millis);
    loop {
        if let Some((x, y)) = center(page, expression)? {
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

fn hover_expr(page: &mut Page, expression: &str, millis: u64) -> io::Result<()> {
    let until = Instant::now() + Duration::from_millis(millis);
    loop {
        if let Some((x, y)) = center(page, expression)? {
            mouse(page, "mouseMoved", x, y, "none", 0, 0, 1)?;
            return Ok(());
        }
        if Instant::now() >= until {
            return Err(invalid(format!("missing element {expression}")));
        }
        sleep(50);
    }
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

fn key_event(
    page: &mut Page,
    kind: &str,
    name: &str,
    code: &str,
    vk: u32,
    modifiers: u32,
) -> io::Result<()> {
    page.command(
        "Input.dispatchKeyEvent",
        json!({
            "type":kind,"key":name,"code":code,
            "windowsVirtualKeyCode":vk,"nativeVirtualKeyCode":vk,"modifiers":modifiers
        }),
    )?;
    Ok(())
}

fn enter(page: &mut Page) -> io::Result<()> {
    page.command(
        "Input.dispatchKeyEvent",
        json!({
            "type":"keyDown","key":"Enter","code":"Enter",
            "windowsVirtualKeyCode":13,"nativeVirtualKeyCode":13,"modifiers":0,
            "text":"\r","unmodifiedText":"\r"
        }),
    )?;
    page.command(
        "Input.dispatchKeyEvent",
        json!({
            "type":"keyUp","key":"Enter","code":"Enter",
            "windowsVirtualKeyCode":13,"nativeVirtualKeyCode":13,"modifiers":0
        }),
    )?;
    Ok(())
}

fn escape(page: &mut Page) -> io::Result<()> {
    raw_key(page, "Escape", "Escape", 27, 0)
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

#[allow(clippy::too_many_arguments)]
fn shape(id: &str, x: f64, y: f64, w: f64, h: f64, extra: Value) -> Value {
    let mut value = json!({
        "id":id,"type":"shape","shape":"rect","x":x,"y":y,"w":w,"h":h,
        "rotation":0,"opacity":1,"fill":"#5E7699","stroke":"transparent",
        "strokeWidth":0,"radius":0
    });
    if let (Some(object), Some(extra)) = (value.as_object_mut(), extra.as_object()) {
        for (key, item) in extra {
            object.insert(key.clone(), item.clone());
        }
    }
    value
}

fn node(id: &str) -> String {
    format!(".ed-stage-scale [data-el-id=\"{id}\"]")
}

fn box_of(page: &mut Page, expression: &str) -> io::Result<Option<(f64, f64, f64, f64)>> {
    let value = page.evaluate(&format!(
        "(()=>{{const e={expression};if(!e)return null;const r=e.getBoundingClientRect();return {{x:r.x,y:r.y,w:r.width,h:r.height}}}})()"
    ))?;
    Ok(
        match (
            value["x"].as_f64(),
            value["y"].as_f64(),
            value["w"].as_f64(),
            value["h"].as_f64(),
        ) {
            (Some(x), Some(y), Some(w), Some(h)) => Some((x, y, w, h)),
            _ => None,
        },
    )
}

fn node_box(page: &mut Page, id: &str) -> io::Result<(f64, f64, f64, f64)> {
    box_of(
        page,
        &format!("document.querySelector({})", json!(node(id))),
    )?
    .ok_or_else(|| invalid(format!("missing stage node {id}")))
}

fn el(page: &mut Page, id: &str) -> io::Result<Value> {
    page.evaluate(&js(
        "JSON.parse(JSON.stringify(window.bento.doc.slides[0].elements.find((e)=>e.id===@@id@@) ?? null))",
        &[("id", json!(id))],
    ))
}

fn select(page: &mut Page, id: &str) -> io::Result<()> {
    escape(page)?;
    sleep(80);
    let (x, y, _w, h) = node_box(page, id)?;
    click_at(page, x + 12.0, y + h / 2.0)?;
    sleep(250);
    Ok(())
}

fn undo(page: &mut Page) -> io::Result<()> {
    raw_key(page, "z", "KeyZ", 90, 2)?;
    sleep(250);
    Ok(())
}

fn visible_selector(page: &mut Page, selector: &str) -> io::Result<bool> {
    let value = page.evaluate(&format!(
        "(()=>{{const e=document.querySelector({});if(!e)return false;const r=e.getBoundingClientRect();const s=getComputedStyle(e);return r.width>0&&r.height>0&&s.visibility!=='hidden'&&s.display!=='none'}})()",
        json!(selector)
    ))?;
    Ok(value == json!(true))
}

fn truthy(value: Option<&Value>) -> bool {
    match value {
        None => false,
        Some(Value::Null) => false,
        Some(Value::Bool(flag)) => *flag,
        Some(Value::String(text)) => !text.is_empty(),
        Some(Value::Number(number)) => number.as_f64().is_some_and(|n| n != 0.0),
        Some(_) => true,
    }
}

fn number(value: &Value) -> f64 {
    value.as_f64().unwrap_or(f64::NAN)
}

fn kind_via(page: &mut Page, kind: &str) -> io::Result<()> {
    click_selector(
        page,
        r#".ed-props .ed-section[data-key="Fill"] + .ed-section-body .ed-gradchip"#,
    )?;
    sleep(200);
    click_selector(page, &format!(".ed-cpop .ed-cpop-kinds [data-kind=\"{kind}\"]"))?;
    sleep(150);
    enter(page)?;
    sleep(250);
    Ok(())
}

fn classify(value: &Value) -> String {
    let r = value[0].as_i64().unwrap_or(0);
    let g = value[1].as_i64().unwrap_or(0);
    let b = value[2].as_i64().unwrap_or(0);
    if r < 70 && g < 70 && b < 70 {
        "stroke".to_string()
    } else if r > 190 && g < 70 && b < 70 {
        "fill".to_string()
    } else if r > 190 && g > 190 && b > 190 {
        "none".to_string()
    } else {
        format!("rgb({r},{g},{b})")
    }
}

const PX_JS: &str = r#"((async ([id, pts, w, h]) => {
  const svg = document.querySelector(`.ed-stage-scale [data-el-id="${id}"] svg`).cloneNode(true)
  const [vx, vy, vw, vh] = svg.getAttribute('viewBox').split(' ').map(Number)
  const m = 40, sx = vw / w, sy = vh / h
  svg.setAttribute('viewBox', `${vx - m * sx} ${vy - m * sy} ${vw + 2 * m * sx} ${vh + 2 * m * sy}`)
  svg.setAttribute('width', String(w + 2 * m)); svg.setAttribute('height', String(h + 2 * m))
  svg.removeAttribute('style')
  svg.setAttribute('xmlns', 'http://www.w3.org/2000/svg')
  const img = new Image()
  img.src = 'data:image/svg+xml;charset=utf-8,' + encodeURIComponent(new XMLSerializer().serializeToString(svg))
  await img.decode()
  const c = document.createElement('canvas'); c.width = w + 2 * m; c.height = h + 2 * m
  const g = c.getContext('2d'); g.fillStyle = '#fff'; g.fillRect(0, 0, c.width, c.height); g.drawImage(img, 0, 0)
  return pts.map(([x, y]) => [...g.getImageData(Math.round(x + m), Math.round(y + m), 1, 1).data.slice(0, 3)])
})(@@args@@))"#;

pub fn handles(command: &str) -> bool {
    command == "test-slides-paint-browser"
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

    let browser = Browser::launch()?;
    let outcome = (|| -> io::Result<()> {
        let mut page = browser.page()?;
        page.command("Page.enable", json!({}))?;
        page.command("Runtime.enable", json!({}))?;
        page.command("Page.bringToFront", json!({}))?;
        page.command(
            "Emulation.setDeviceMetricsOverride",
            json!({"width":1600,"height":1000,"deviceScaleFactor":1,"mobile":false}),
        )?;
        page.set_mock_routes(vec![])?;
        let nav = page.command("Page.navigate", json!({"url": shell_url}))?;
        if !nav["errorText"].is_null() {
            return Err(invalid(format!("navigation failed: {}", nav["errorText"])));
        }
        page.wait("!!window.bento?.doc && !!document.querySelector('.ed-stage-scale [data-el-id]')")?;
        let stops = json!([{"at":0,"color":"#ff0000"},{"at":1,"color":"#0000ff"}]);
        page.evaluate(&js(
            r#"((els)=>{const d=JSON.parse(JSON.stringify(window.bento.doc));d.slides=[{id:'s1',background:'#ffffff',notes:'',transition:'none',elements:els}];window.bento.loadDoc(JSON.stringify(d));return true})(@@els@@)"#,
            &[(
                "els",
                json!([
                    shape("rad", 100.0, 100.0, 300.0, 200.0, json!({"fillGradient":{"angle":180,"kind":"radial","cx":0.3,"cy":0.4,"r":0.6,"stops":stops}})),
                    shape("tri", 500.0, 100.0, 200.0, 200.0, json!({"shape":"triangle","stroke":"#000000","strokeWidth":8,"strokeAlign":"outside"})),
                    shape("corn", 100.0, 400.0, 200.0, 150.0, json!({"radii":[0,10,20,40],"radius":40})),
                    shape("flip", 500.0, 400.0, 200.0, 100.0, json!({"shape":"arrow","flipX":true})),
                    json!({"id":"tx","type":"text","html":"Hello","x":800,"y":100,"w":300,"h":80,"rotation":0,"opacity":1,"fontSize":40,"fontFamily":"system-ui","fontWeight":700,"color":"#000","align":"left","valign":"top","lineHeight":1.2,"colorGradient":{"angle":90,"kind":"radial","stops":stops}})
                ]),
            )],
        ))?;
        sleep(500);

        println!("\nthe renderer\n");
        let r = page.evaluate(
            r#"(()=>{const sel=(id)=>`.ed-stage-scale [data-el-id="${id}"]`;
const g=document.querySelector(`${sel('rad')} radialGradient`);
const tx=document.querySelector(`${sel('tx')} .bento-text-inner`);
const corn=document.querySelector(`${sel('corn')} svg path`);
const tri=document.querySelector(`${sel('tri')} svg`);
const flip=document.querySelector(`${sel('flip')} svg`);
return {g:g&&[g.getAttribute('cx'),g.getAttribute('cy'),g.getAttribute('r')].join(),tx:tx?.style.backgroundImage??'',corn:corn?.getAttribute('d')??'',mask:!!tri?.querySelector('mask')&&!!tri?.querySelector('[mask]')&&tri.querySelector('[mask]').getAttribute('stroke-width')==='16',flip:flip?.style.transform??''}})()"#,
        )?;
        let g_value = r["g"].as_str().unwrap_or("null").to_string();
        check(
            &mut results,
            g_value == "0.3,0.4,0.6",
            format!("a radial fill is a radialGradient at its centre and radius ({g_value})"),
        );
        let tx = r["tx"].as_str().unwrap_or("").to_string();
        check(
            &mut results,
            tx.starts_with("radial-gradient("),
            format!("a radial text fill is a CSS radial gradient ({}…)", tx.chars().take(40).collect::<String>()),
        );
        let corn_d = r["corn"].as_str().unwrap_or("").to_string();
        let arcs = corn_d.matches('A').count();
        check(
            &mut results,
            arcs == 4,
            "per-corner radii draw a path with one arc per corner",
        );
        check(
            &mut results,
            r["mask"] == json!(true),
            "an outside stroke on a triangle is a doubled stroke, masked off the fill",
        );
        let flip = r["flip"].as_str().unwrap_or("").to_string();
        check(
            &mut results,
            flip.contains("scale(-1, 1)"),
            format!("a flipped element draws its content mirrored ({flip})"),
        );

        println!("\nfill kind (in the popover: one Solid | Linear | Radial) and the stop bar\n");
        select(&mut page, "rad")?;
        let segs = page.evaluate(
            r#"document.querySelectorAll('.ed-props .ed-seg[aria-label="Fill style"]').length"#,
        )?;
        check(
            &mut results,
            segs == json!(0),
            "the fill row has no second Solid | Linear | Radial — the popover holds it",
        );
        kind_via(&mut page, "linear")?;
        let e = el(&mut page, "rad")?;
        let gradient = &e["fillGradient"];
        let linear_kind = gradient.get("kind").and_then(Value::as_str).unwrap_or("");
        let linear_stops = gradient["stops"].as_array().map(Vec::len).unwrap_or(0);
        check(
            &mut results,
            gradient.is_object() && linear_kind.is_empty() && linear_stops == 2,
            "Linear: the same stops, no kind",
        );
        kind_via(&mut page, "radial")?;
        let e = el(&mut page, "rad")?;
        check(
            &mut results,
            e["fillGradient"]["kind"] == json!("radial"),
            "Radial: kind radial",
        );
        let (bar_x, bar_y, bar_w, _bar_h) = box_of(
            &mut page,
            "document.querySelector('.ed-props .ed-gradbar')",
        )?
        .ok_or_else(|| invalid("missing gradient bar"))?;
        click_at(&mut page, bar_x + bar_w / 2.0, bar_y + 2.0)?;
        sleep(250);
        let e = el(&mut page, "rad")?;
        let stops_after = e["fillGradient"]["stops"].as_array().cloned().unwrap_or_default();
        let ats: Vec<String> = stops_after
            .iter()
            .map(|stop| stop["at"].to_string())
            .collect();
        check(
            &mut results,
            stops_after.len() == 3 && (number(&stops_after[1]["at"]) - 0.5).abs() < 0.05,
            format!("a click on the bar adds a stop there ({})", ats.join(" ")),
        );
        let added = stops_after
            .get(1)
            .and_then(|stop| stop["color"].as_str())
            .unwrap_or("")
            .to_string();
        check(
            &mut results,
            (added.starts_with('#') || added.starts_with("rgb")) && added != "#ff0000",
            format!("…in the colour already there ({added})"),
        );
        page.evaluate(
            r#"(()=>{document.querySelectorAll('.ed-props .ed-gradbar-stop')[1]?.focus();return true})()"#,
        )?;
        raw_key(&mut page, "Backspace", "Backspace", 8, 0)?;
        sleep(250);
        let e = el(&mut page, "rad")?;
        check(
            &mut results,
            e["fillGradient"]["stops"].as_array().map(Vec::len) == Some(2),
            "Backspace on a stop removes it",
        );
        check(
            &mut results,
            !el(&mut page, "rad")?.is_null(),
            "Backspace on a stop does not delete the element",
        );
        undo(&mut page)?;
        let e = el(&mut page, "rad")?;
        check(
            &mut results,
            e["fillGradient"]["stops"].as_array().map(Vec::len) == Some(3),
            "one undo brings the stop back",
        );
        undo(&mut page)?;
        let e = el(&mut page, "rad")?;
        check(
            &mut results,
            e["fillGradient"]["stops"].as_array().map(Vec::len) == Some(2),
            "one more undo takes the added one away",
        );

        println!("\nthe popover\n");
        click_selector(&mut page, ".ed-props .ed-gradchip")?;
        sleep(250);
        let kinds = page.evaluate("document.querySelectorAll('.ed-cpop .ed-cpop-kinds button').length")?;
        check(
            &mut results,
            kinds == json!(4),
            "the popover offers Solid | Linear | Radial | Tokens",
        );
        let bars =
            page.evaluate("document.querySelectorAll('.ed-cpop .ed-gradbar').length")?;
        check(
            &mut results,
            bars == json!(1),
            "a gradient shows its stop bar in the popover",
        );
        click_selector(&mut page, ".ed-cpop .ed-cpop-kinds [data-kind=\"linear\"]")?;
        sleep(250);
        let e = el(&mut page, "rad")?;
        let preview_kind = e["fillGradient"].get("kind").and_then(Value::as_str).unwrap_or("");
        check(
            &mut results,
            preview_kind.is_empty(),
            "Linear previews at once",
        );
        escape(&mut page)?;
        sleep(300);
        let e = el(&mut page, "rad")?;
        let kind_after = e["fillGradient"].get("kind").and_then(Value::as_str).unwrap_or("");
        let popovers = page.evaluate("document.querySelectorAll('.ed-cpop').length")?;
        check(
            &mut results,
            kind_after.is_empty() && popovers == json!(0),
            "Esc closes the popover and keeps Linear",
        );
        undo(&mut page)?;
        let e = el(&mut page, "rad")?;
        check(
            &mut results,
            e["fillGradient"]["kind"] == json!("radial"),
            "one undo puts the radial back",
        );

        println!("\nthe canvas handle\n");
        select(&mut page, "rad")?;
        let layers = page.evaluate("document.querySelectorAll('.ed-grad-layer').length")?;
        check(
            &mut results,
            layers == json!(0),
            "selecting a gradient-filled shape alone shows no handle",
        );
        page.evaluate(
            "(()=>{document.querySelector('.ed-props .ed-gradchip')?.focus();return true})()",
        )?;
        sleep(150);
        let knobs = page.evaluate(
            "document.querySelectorAll('.ed-grad-layer .ed-grad-knob:not(.ed-grad-stop)').length",
        )?;
        check(
            &mut results,
            knobs == json!(2),
            "editing it (its chip focused) shows a centre and a radius knob",
        );
        let dots = page.evaluate("document.querySelectorAll('.ed-grad-layer .ed-grad-stop').length")?;
        check(
            &mut results,
            dots == json!(2),
            "…and a dot for each stop",
        );
        let knob_box = box_of(
            &mut page,
            "document.querySelectorAll('.ed-grad-layer .ed-grad-knob:not(.ed-grad-stop)')[0]",
        )?
        .ok_or_else(|| invalid("missing centre knob"))?;
        let before = el(&mut page, "rad")?["fillGradient"].clone();
        drag(
            &mut page,
            (knob_box.0 + knob_box.2 / 2.0, knob_box.1 + knob_box.3 / 2.0),
            (knob_box.0 + 40.0, knob_box.1 + 20.0),
            5,
        )?;
        sleep(250);
        let moved = el(&mut page, "rad")?["fillGradient"].clone();
        let (bx, by) = (number(&before["cx"]), number(&before["cy"]));
        let (mx, my) = (number(&moved["cx"]), number(&moved["cy"]));
        check(
            &mut results,
            mx > bx && my > by,
            format!("dragging the centre knob moves the centre ({bx},{by} → {mx},{my})"),
        );
        undo(&mut page)?;
        let restored = el(&mut page, "rad")?["fillGradient"].clone();
        check(
            &mut results,
            number(&restored["cx"]) == bx,
            "one undo puts the centre back",
        );
        let dot_box = box_of(
            &mut page,
            "document.querySelectorAll('.ed-grad-layer .ed-grad-stop')[1]",
        )?
        .ok_or_else(|| invalid("missing stop dot"))?;
        let at0 = number(&el(&mut page, "rad")?["fillGradient"]["stops"][1]["at"]);
        let ctr_box = box_of(
            &mut page,
            "document.querySelectorAll('.ed-grad-layer .ed-grad-knob:not(.ed-grad-stop)')[0]",
        )?
        .ok_or_else(|| invalid("missing centre knob"))?;
        let mx2 = (dot_box.0 + ctr_box.0) / 2.0 + dot_box.2 / 2.0;
        let my2 = (dot_box.1 + ctr_box.1) / 2.0 + dot_box.3 / 2.0;
        drag(
            &mut page,
            (dot_box.0 + dot_box.2 / 2.0, dot_box.1 + dot_box.3 / 2.0),
            (mx2, my2),
            5,
        )?;
        sleep(250);
        let at1 = number(&el(&mut page, "rad")?["fillGradient"]["stops"][1]["at"]);
        check(
            &mut results,
            at1 < at0,
            format!("dragging a stop dot toward the centre moves the stop in ({at0} → {at1})"),
        );
        undo(&mut page)?;
        let restored_at = number(&el(&mut page, "rad")?["fillGradient"]["stops"][1]["at"]);
        check(
            &mut results,
            restored_at == at0,
            "one undo puts the stop back",
        );
        let layers = page.evaluate("document.querySelectorAll('.ed-grad-layer').length")?;
        check(
            &mut results,
            layers == json!(1),
            "the handle stays up through the edits",
        );
        page.evaluate("(()=>{document.querySelector('.ed-props .ed-num')?.focus();return true})()")?;
        sleep(150);
        let layers = page.evaluate("document.querySelectorAll('.ed-grad-layer').length")?;
        check(
            &mut results,
            layers == json!(0),
            "focus on another field puts the handle away",
        );

        println!("\nstroke, corners, flip\n");
        select(&mut page, "tri")?;
        click_selector(
            &mut page,
            r#".ed-props .ed-seg[aria-label="Stroke position"] button[aria-label="Center"]"#,
        )?;
        sleep(250);
        check(
            &mut results,
            el(&mut page, "tri")?["strokeAlign"] == json!("center"),
            "Stroke position writes strokeAlign",
        );
        if !visible_selector(&mut page, r#".ed-props .ed-seg[aria-label="Line style"]"#)? {
            click_selector(&mut page, ".ed-props .ed-stroke-sliders")?;
            sleep(150);
        }
        click_selector(
            &mut page,
            r#".ed-props .ed-seg[aria-label="Line style"] button[aria-label="Custom dashes"]"#,
        )?;
        sleep(250);
        let e = el(&mut page, "tri")?;
        check(
            &mut results,
            e["strokeDashes"].as_array().map(Vec::len) == Some(2)
                && e["strokeStyle"] == json!("dashed"),
            format!(
                "Custom dashes writes a pair, with dashed underneath for an older shell ({})",
                e["strokeDashes"]
            ),
        );
        select(&mut page, "corn")?;
        let corners =
            page.evaluate("document.querySelectorAll('.ed-props .ed-corners .ed-mini').length")?;
        check(
            &mut results,
            corners == json!(4),
            "split corners show four fields",
        );
        click_selector(&mut page, ".ed-props .ed-corners-btn")?;
        sleep(250);
        let e = el(&mut page, "corn")?;
        let radii_absent = e
            .get("radii")
            .is_none_or(|value| value.is_null() || value == &json!(false));
        check(
            &mut results,
            radii_absent && e["radius"] == json!(40),
            "the corners button joins them again (radius keeps the largest)",
        );
        click_selector(&mut page, ".ed-props .ed-corners-btn")?;
        sleep(250);
        let e = el(&mut page, "corn")?;
        check(
            &mut results,
            e["radii"] == json!([40, 40, 40, 40]),
            "and splits them from the one radius",
        );
        click_selector(&mut page, r#".ed-props .ed-tool[aria-label="Flip vertical"]"#)?;
        sleep(250);
        check(
            &mut results,
            el(&mut page, "corn")?["flipY"] == json!(true),
            "Flip vertical writes flipY",
        );
        select(&mut page, "corn")?;
        let (fx, fy, fw, fh) = node_box(&mut page, "flip")?;
        key_event(&mut page, "rawKeyDown", "Shift", "ShiftLeft", 16, 8)?;
        click_at_mods(&mut page, fx + fw / 2.0, fy + fh / 2.0, 8)?;
        key_event(&mut page, "keyUp", "Shift", "ShiftLeft", 16, 0)?;
        sleep(250);
        click_selector(&mut page, r#".ed-props .ed-tool[aria-label="Flip horizontal"]"#)?;
        sleep(250);
        let c2 = el(&mut page, "corn")?;
        let f2 = el(&mut page, "flip")?;
        check(
            &mut results,
            c2["x"] == json!(500) && f2["x"] == json!(100),
            format!(
                "Flip horizontal on two elements swaps their places across the selection's box (corn {}, flip {})",
                c2["x"], f2["x"]
            ),
        );
        check(
            &mut results,
            c2["flipX"] == json!(true) && !truthy(f2.get("flipX")),
            "and each one's own content flips (the already-flipped arrow unflips)",
        );
        undo(&mut page)?;
        let c3 = el(&mut page, "corn")?;
        let f3 = el(&mut page, "flip")?;
        check(
            &mut results,
            c3["x"] == json!(100) && f3["x"] == json!(500) && f3["flipX"] == json!(true),
            "one undo puts both back",
        );

        println!("\nhover previews\n");
        select(&mut page, "corn")?;
        page.evaluate(
            r#"(()=>{const b=[...document.querySelectorAll('.ed-props .ed-sec-act')].find((x)=>x.title==='Add shadow');b?.click();return true})()"#,
        )?;
        sleep(300);
        let filter_selector = node("corn");
        let filter0 = page.evaluate(&format!(
            "document.querySelector({})?.style.filter ?? ''",
            json!(filter_selector)
        ))?;
        let shadow0 = el(&mut page, "corn")?["shadow"].clone();
        hover_expr(
            &mut page,
            "document.querySelectorAll('.ed-props .ed-shadow-tile')[2]",
            4000,
        )?;
        sleep(150);
        let filter1 = page.evaluate(&format!(
            "document.querySelector({})?.style.filter ?? ''",
            json!(filter_selector)
        ))?;
        let f1 = filter1.as_str().unwrap_or("").to_string();
        check(
            &mut results,
            filter1 != filter0 && f1.contains("drop-shadow"),
            "pointing at a shadow preset shows it on the element",
        );
        check(
            &mut results,
            el(&mut page, "corn")?["shadow"] == shadow0,
            "…and writes nothing",
        );
        mouse(&mut page, "mouseMoved", 5.0, 5.0, "none", 0, 0, 1)?;
        sleep(150);
        let filter2 = page.evaluate(&format!(
            "document.querySelector({})?.style.filter ?? ''",
            json!(filter_selector)
        ))?;
        check(
            &mut results,
            filter2 == filter0,
            "leaving restores it",
        );
        click_expr(
            &mut page,
            "document.querySelectorAll('.ed-props .ed-tabs [role=tab]')[1]",
            4000,
        )?;
        sleep(200);
        hover_expr(
            &mut page,
            r#"document.querySelector('.ed-props .ed-seg button[aria-label="Fly in"]')"#,
            4000,
        )?;
        sleep(100);
        let anims = page.evaluate(&format!(
            "document.querySelector({})?.getAnimations().length ?? 0",
            json!(filter_selector)
        ))?;
        check(
            &mut results,
            anims.as_u64().is_some_and(|count| count > 0),
            "pointing at an entrance plays it on the element",
        );
        check(
            &mut results,
            !truthy(el(&mut page, "corn")?.get("fx")),
            "…and writes nothing",
        );
        click_selector(
            &mut page,
            r#".ed-props .ed-seg button[aria-label="Fly in"]"#,
        )?;
        sleep(250);
        let e = el(&mut page, "corn")?;
        check(
            &mut results,
            e.pointer("/fx/enter") == Some(&json!("slide-up")),
            "a click on an entrance pill chooses it",
        );

        let sw = 20.0;
        let w = 160.0;
        let kinds = [
            ("rect", json!({})),
            ("ellipse", json!({})),
            ("triangle", json!({})),
            (
                "path",
                json!({"d":"M0 0 L100 0 L100 100 L0 100 Z","pathBox":[0,0,100,100]}),
            ),
        ];
        let mut aligned: Vec<Value> = Vec::new();
        let mut n = 0usize;
        for (kind, extra) in &kinds {
            for align in ["inside", "center", "outside"] {
                let x = 60.0 + (n % 6) as f64 * 250.0;
                let y = 60.0 + (n / 6) as f64 * 260.0;
                let mut props = extra.as_object().cloned().unwrap_or_default();
                props.insert("shape".into(), json!(kind));
                props.insert("fill".into(), json!("#ff0000"));
                props.insert("stroke".into(), json!("#000000"));
                props.insert("strokeWidth".into(), json!(sw));
                props.insert("strokeAlign".into(), json!(align));
                aligned.push(shape(
                    &format!("al-{kind}-{align}"),
                    x,
                    y,
                    w,
                    w,
                    Value::Object(props),
                ));
                n += 1;
            }
        }
        for kind in ["rect", "ellipse"] {
            let x = 60.0 + (n % 6) as f64 * 250.0;
            n += 1;
            aligned.push(shape(
                &format!("tl-{kind}"),
                x,
                600.0,
                w,
                w,
                json!({"shape":kind,"fill":"#ff0000","stroke":"rgba(0,0,0,0.5)","strokeWidth":sw,"strokeAlign":"outside"}),
            ));
        }
        page.evaluate(&js(
            r#"((els)=>{const d=JSON.parse(JSON.stringify(window.bento.doc));d.slides=[{id:'s1',background:'#ffffff',notes:'',transition:'none',elements:els}];window.bento.loadDoc(JSON.stringify(d));return true})(@@els@@)"#,
            &[("els", Value::Array(aligned))],
        ))?;
        sleep(500);

        let across = |kind: &str| -> Vec<[f64; 2]> {
            if kind == "triangle" {
                vec![
                    [w / 2.0, w + 15.0],
                    [w / 2.0, w - 5.0],
                    [w / 2.0, w - 15.0],
                    [w / 2.0, w * 0.6],
                ]
            } else {
                vec![
                    [-15.0, w / 2.0],
                    [5.0, w / 2.0],
                    [15.0, w / 2.0],
                    [w / 2.0, w / 2.0],
                ]
            }
        };
        let sample = |page: &mut Page, id: &str, pts: Vec<[f64; 2]>| -> io::Result<Value> {
            page.evaluate(&js(
                PX_JS,
                &[("args", json!([id, pts, w, w]))],
            ))
        };
        for (kind, _) in &kinds {
            for align in ["inside", "center", "outside"] {
                let id = format!("al-{kind}-{align}");
                let rgb = sample(&mut page, &id, across(kind))?;
                let got: Vec<String> = rgb
                    .as_array()
                    .map(|items| items.iter().map(classify).collect())
                    .unwrap_or_default();
                let want = match align {
                    "inside" => ["none", "stroke", "stroke", "fill"],
                    "center" => ["none", "stroke", "fill", "fill"],
                    _ => ["stroke", "fill", "fill", "fill"],
                };
                let matches = got.len() == 4
                    && got
                        .iter()
                        .zip(want.iter())
                        .all(|(actual, expected)| actual == expected);
                check(
                    &mut results,
                    matches,
                    format!(
                        "{kind} {align} stroke: outside band · just inside · deeper · centre = {}",
                        got.join(" · ")
                    ),
                );
            }
        }
        for kind in ["rect", "ellipse"] {
            let rgb = sample(&mut page, &format!("tl-{kind}"), vec![[-5.0, w / 2.0]])?;
            let r = rgb[0][0].as_i64().unwrap_or(0);
            let g = rgb[0][1].as_i64().unwrap_or(0);
            let b = rgb[0][2].as_i64().unwrap_or(0);
            check(
                &mut results,
                (r - g).abs() < 12 && (g - b).abs() < 12,
                format!("a translucent outside stroke on a {kind} shows no fill beyond the box (rgb {r},{g},{b})"),
            );
        }

        let errors = exceptions(&mut page);
        check(
            &mut results,
            errors.is_empty(),
            if errors.is_empty() {
                "no page errors".to_string()
            } else {
                format!("no page errors: {}", errors.join(" | "))
            },
        );
        let _ = page.command("Page.close", json!({}));
        Ok(())
    })();
    drop(browser);
    outcome?;

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let total = results.len();
    let failed = total - passed;
    if machine {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "command":"test-slides-paint-browser",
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
            "{failed} slides paint browser checks failed"
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_slides_paint_pins_the_complete_original() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(handles("test-slides-paint-browser"));
        assert!(!handles("test-slides-ux-inspector-browser"));
        assert_eq!(normalized_hash(&root.join(SOURCE)).unwrap(), PIN);
    }
}
