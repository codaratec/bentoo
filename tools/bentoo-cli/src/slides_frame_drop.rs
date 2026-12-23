// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides auto-layout frame-drop rig.
//! The original wrapper is pinned; Layers HTML5 drags and canvas pointer
//! drags come from Rust/CDP with no Playwright or JS host.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path, thread, time::Duration};

const SOURCE: &str = "scripts/test-slides-frame-drop-browser.mjs";
const PIN: &str = "905c2aaa231269a442a4c584a1c3dee48a6ba1c24d57b4ed809ca737148baa73";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
const INIT: &str = "(()=>{try{localStorage.setItem('bento-slideshow-started','1');localStorage.setItem('bento-side-view','layers')}catch{};return true})()";
const BOOT: &str = "!!window.bento?.doc && !!document.querySelector('.ed-props .ed-tabs')";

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
            "slides frame-drop original source changed; review its complete body before updating the pin",
        ));
    }
    let shell = root.join(SHELL).canonicalize().map_err(|_| {
        invalid("slides packaged shell is missing; build it with bentoo build --app slides")
    })?;
    Ok(reqwest::Url::from_file_path(&shell)
        .map_err(|_| invalid("invalid packaged shell path"))?
        .to_string())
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

fn hold_ctrl(page: &mut Page, down: bool) -> io::Result<()> {
    page.command(
        "Input.dispatchKeyEvent",
        json!({
            "type":if down { "rawKeyDown" } else { "keyUp" },
            "key":"Control","code":"ControlLeft","windowsVirtualKeyCode":17,
            "nativeVirtualKeyCode":17,"modifiers":if down { 2 } else { 0 }
        }),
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

fn load(page: &mut Page) -> io::Result<()> {
    if page.evaluate(
        r##"(()=>{
            const rect=(id,x,y,w,h,extra={})=>({id,type:'shape',shape:'rect',x,y,w,h,rotation:0,opacity:1,fill:'#dddddd',stroke:'transparent',strokeWidth:0,radius:0,...extra});
            const d=JSON.parse(JSON.stringify(window.bento.doc));
            d.slides=[{id:'s1',background:'#ffffff',transition:'none',notes:'',elements:[
                rect('row',100,120,700,190,{fill:'#f4f4f4',layout:{dir:'row',gap:20,pad:[20,20,20,20]}}),
                rect('a',120,140,200,150,{parentId:'row'}),
                rect('b',340,140,200,150,{parentId:'row'}),
                rect('x',120,520,120,100,{fill:'#ff6666'}),
                rect('lk',900,120,300,190,{fill:'#eeeeff',locked:true,layout:{dir:'row',gap:10,pad:[10,10,10,10]}})
            ]}];
            return !!window.bento.loadDoc(JSON.stringify(d));
        })()"##,
    )? != true {
        return Err(invalid("could not load the auto-layout frame deck"));
    }
    thread::sleep(Duration::from_millis(400));
    Ok(())
}

fn els(page: &mut Page) -> io::Result<Vec<Value>> {
    Ok(page
        .evaluate("JSON.parse(JSON.stringify(window.bento.doc.slides[0].elements))")?
        .as_array()
        .cloned()
        .unwrap_or_default())
}

fn el(page: &mut Page, id: &str) -> io::Result<Value> {
    let found = els(page)?
        .into_iter()
        .find(|e| e["id"] == id)
        .unwrap_or(Value::Null);
    Ok(found)
}

fn kids(page: &mut Page, frame: &str) -> io::Result<String> {
    let mut items: Vec<(f64, String)> = els(page)?
        .into_iter()
        .filter(|e| e["parentId"] == frame)
        .map(|e| {
            (
                e["x"].as_f64().unwrap_or(0.0),
                e["id"].as_str().unwrap_or("").to_string(),
            )
        })
        .collect();
    items.sort_by(|a, b| a.0.total_cmp(&b.0));
    Ok(items.into_iter().map(|(_, id)| id).collect())
}

fn undo(page: &mut Page) -> io::Result<()> {
    page.evaluate("window.bento.undo()")?;
    thread::sleep(Duration::from_millis(250));
    Ok(())
}

fn pick(page: &mut Page, id: &str) -> io::Result<()> {
    page.evaluate(&format!(
        "(()=>{{document.querySelector('.ed-layer[data-id={}]')?.dispatchEvent(new MouseEvent('click',{{bubbles:true}}));return true}})()",
        json!(id)
    ))?;
    thread::sleep(Duration::from_millis(250));
    Ok(())
}

fn layer_drop(page: &mut Page, from: &str, to: &str, at: f64) -> io::Result<()> {
    // Chromium does not start a native HTML5 drag from CDP mouse events in this
    // headless build; replay the source row's dragstart and the target row's
    // dragover/drop with one shared DataTransfer and the exact pointer fraction.
    const SCRIPT: &str = r#"(([from,to,at])=>{
        const dt=new DataTransfer();
        const src=document.querySelector(`.ed-layer[data-id="${from}"]`);
        src.dispatchEvent(new DragEvent('dragstart',{bubbles:true,cancelable:true,dataTransfer:dt}));
        const t=document.querySelector(`.ed-layer[data-id="${to}"]`);
        if(!t)throw Error('Missing layer row');
        const r=t.getBoundingClientRect();
        const xy={clientX:r.left+r.width/2,clientY:r.top+r.height*at};
        t.dispatchEvent(new DragEvent('dragover',{bubbles:true,cancelable:true,dataTransfer:dt,...xy}));
        t.dispatchEvent(new DragEvent('drop',{bubbles:true,cancelable:true,dataTransfer:dt,...xy}));
        src.dispatchEvent(new DragEvent('dragend',{bubbles:true,dataTransfer:dt}));
        return true
    })(@@ARGS@@)"#;
    let expr = SCRIPT.replace("@@ARGS@@", &json!([from, to, at]).to_string());
    page.evaluate(&expr)?;
    thread::sleep(Duration::from_millis(300));
    Ok(())
}

fn canvas_drag(page: &mut Page, id: &str, sx: f64, sy: f64, hold: bool) -> io::Result<Value> {
    let (ax, ay, aw, ah) = box_of(page, &format!(".ed-stage-scale [data-el-id=\"{id}\"]"))?;
    let (hx, hy, hw, _) = box_of(page, ".ed-stage-scale")?;
    let k = hw
        / page
            .evaluate("window.bento.doc.size.width")?
            .as_f64()
            .unwrap_or(1280.0);
    let x0 = ax + aw / 2.0;
    let y0 = ay + ah / 2.0;
    let x1 = hx + sx * k;
    let y1 = hy + sy * k;
    mouse(page, "mouseMoved", x0, y0, 0, 0)?;
    mouse(page, "mousePressed", x0, y0, 1, 0)?;
    thread::sleep(Duration::from_millis(80));
    if hold {
        hold_ctrl(page, true)?;
    }
    let mods = u32::from(hold) * 2;
    let mut mid = Value::Null;
    for i in 1..=14 {
        let t = f64::from(i) / 14.0;
        let x = x0 + (x1 - x0) * t;
        let y = y0 + (y1 - y0) * t;
        mouse(page, "mouseMoved", x, y, 1, mods)?;
        thread::sleep(Duration::from_millis(16));
        if i == 14 {
            mid = page.evaluate("({frame:document.querySelector('.ed-stage-scale .ed-drop-frame')?.dataset.frame??null,bar:document.querySelector('.ed-stage-scale .ed-slot-bar')?.dataset.slot??null})")?;
        }
    }
    mouse(page, "mouseReleased", x1, y1, 0, mods)?;
    if hold {
        hold_ctrl(page, false)?;
    }
    thread::sleep(Duration::from_millis(350));
    Ok(mid)
}

pub fn handles(command: &str) -> bool {
    command == "test-slides-frame-drop-browser"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(io::Error::other(format!("unexpected argument: {other}"))),
        }
    }
    let shell = approve(root)?;
    let browser = Browser::launch()?;
    let mut results = Vec::new();
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Page.bringToFront", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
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
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1440,"height":900,"deviceScaleFactor":1,"mobile":false}),
    )?;
    page.command("Page.navigate", json!({"url":shell}))?;
    page.wait(BOOT)?;
    page.take_events();

    println!("\nLayers\n");
    load(&mut page)?;
    layer_drop(&mut page, "x", "row", 0.5)?;
    check(
        &mut results,
        el(&mut page, "x")?["parentId"] == "row",
        "a row dropped on the middle of a frame row goes inside the frame",
    );
    check(
        &mut results,
        page.evaluate("parseFloat(getComputedStyle(document.querySelector('.ed-layer[data-id=\"x\"]')).paddingInlineStart) > 8")? == true,
        "…and lists indented under it",
    );
    let (kids_row, y_x) = (
        kids(&mut page, "row")?,
        el(&mut page, "x")?["y"].as_i64().unwrap_or(-1),
    );
    check(
        &mut results,
        kids_row == "abx" && y_x == 140,
        format!("…and the frame lays it out at the end of the row ({kids_row}, y {y_x})"),
    );
    undo(&mut page)?;
    let x_after = el(&mut page, "x")?;
    check(
        &mut results,
        x_after["parentId"].is_null() && x_after["y"] == 520,
        "one undo puts it back out where it was",
    );

    load(&mut page)?;
    let before = els(&mut page)?
        .iter()
        .map(|e| e["id"].as_str().unwrap_or("").to_string())
        .collect::<Vec<_>>()
        .join(",");
    layer_drop(&mut page, "x", "lk", 0.1)?;
    let after = els(&mut page)?
        .iter()
        .map(|e| e["id"].as_str().unwrap_or("").to_string())
        .collect::<Vec<_>>()
        .join(",");
    check(
        &mut results,
        el(&mut page, "x")?["parentId"].is_null() && after != before,
        format!("the top of a row still means above it — a reorder, not inside ({after})"),
    );

    load(&mut page)?;
    layer_drop(&mut page, "row", "a", 0.5)?;
    check(
        &mut results,
        el(&mut page, "row")?["parentId"].is_null(),
        "a frame never goes inside its own child",
    );

    load(&mut page)?;
    layer_drop(&mut page, "a", "x", 0.1)?;
    let k = kids(&mut page, "row")?;
    check(
        &mut results,
        el(&mut page, "a")?["parentId"].is_null() && k == "b",
        format!("a child dropped beside a top-level row comes out of its frame ({k})"),
    );

    load(&mut page)?;
    layer_drop(&mut page, "x", "lk", 0.5)?;
    check(
        &mut results,
        el(&mut page, "x")?["parentId"].is_null(),
        "a locked frame takes nothing",
    );

    println!("\ncanvas\n");
    load(&mut page)?;
    pick(&mut page, "x")?;
    let mid = canvas_drag(&mut page, "x", 330.0, 215.0, false)?;
    check(
        &mut results,
        mid["frame"] == "row" && mid["bar"] == "1",
        format!("mid-drag the frame is outlined as the target and the bar shows slot 1 ({mid})"),
    );
    let k = kids(&mut page, "row")?;
    check(
        &mut results,
        el(&mut page, "x")?["parentId"] == "row" && k == "axb",
        format!("the drop puts it inside, at that slot ({k})"),
    );
    check(
        &mut results,
        page.evaluate("!document.querySelector('.ed-drop-frame, .ed-slot-bar')")? == true,
        "…and the outline and bar go",
    );
    undo(&mut page)?;
    let k = kids(&mut page, "row")?;
    check(
        &mut results,
        el(&mut page, "x")?["parentId"].is_null() && k == "ab",
        "one undo takes it back out",
    );

    load(&mut page)?;
    pick(&mut page, "x")?;
    let mid = canvas_drag(&mut page, "x", 330.0, 215.0, true)?;
    let x = el(&mut page, "x")?;
    check(
        &mut results,
        mid["frame"].is_null() && x["parentId"].is_null() && x["y"].as_f64().unwrap_or(0.0) < 400.0,
        format!(
            "Ctrl held while dragging moves it over the frame without dropping it in (y {})",
            x["y"]
        ),
    );

    load(&mut page)?;
    pick(&mut page, "x")?;
    let mid = canvas_drag(&mut page, "x", 1050.0, 215.0, false)?;
    let x = el(&mut page, "x")?;
    check(
        &mut results,
        mid["frame"].is_null() && x["parentId"].is_null() && x["x"].as_f64().unwrap_or(0.0) > 800.0,
        format!(
            "a locked frame takes nothing on the canvas either — it just moves over it (x {})",
            x["x"]
        ),
    );

    load(&mut page)?;
    pick(&mut page, "a")?;
    canvas_drag(&mut page, "a", 300.0, 700.0, false)?;
    let k = kids(&mut page, "row")?;
    check(
        &mut results,
        el(&mut page, "a")?["parentId"].is_null() && k == "b",
        "a child dragged past its frame's edge still comes out",
    );
    let errs = exceptions(&mut page);
    check(
        &mut results,
        errs.is_empty(),
        format!(
            "no page errors{}",
            if errs.is_empty() {
                String::new()
            } else {
                format!(": {}", errs.join(" | "))
            }
        ),
    );

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let total = results.len();
    if machine {
        println!(
            "{}",
            json!({"command":"test-slides-frame-drop-browser","passed":passed,"checks":total,"failures":total-passed})
        );
    } else {
        println!("\n{passed}/{total} checks passed");
    }
    if passed != total {
        let failed = total - passed;
        return Err(invalid(format!("{failed} checks failed")));
    }
    Ok(())
}
