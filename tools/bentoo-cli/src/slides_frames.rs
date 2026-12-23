// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides auto-layout frames rig.
//! The original wrapper is pinned; frame wrapping, layout, clipping, live drag
//! and loose-shape card grouping run in real Chrome via CDP.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path, thread, time::Duration};

const SOURCE: &str = "scripts/test-slides-frames-browser.mjs";
const PIN: &str = "e77830cf53bbd0850c6a30139894aba1b8f1963fcd1eeffb01481d960e0cbc3b";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
const BOOT: &str =
    "!!window.bento?.doc && !!document.querySelector('.ed-stage-scale [data-el-id]')";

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
            "slides frames original source changed; review its complete body before updating the pin",
        ));
    }
    let shell = root.join(SHELL).canonicalize().map_err(|_| {
        invalid("slides packaged shell is missing; build it with bentoo build --app slides")
    })?;
    let _ = shell
        .canonicalize()
        .map_err(|_| invalid("invalid packaged shell path"))?;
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

fn click_xy(page: &mut Page, x: f64, y: f64, modifiers: u32) -> io::Result<()> {
    mouse(page, "mouseMoved", x, y, 0, modifiers)?;
    mouse(page, "mousePressed", x, y, 1, modifiers)?;
    mouse(page, "mouseReleased", x, y, 0, modifiers)?;
    Ok(())
}

fn key(page: &mut Page, name: &str, code: &str, vk: u32, text: Option<&str>) -> io::Result<()> {
    for kind in ["keyDown", "keyUp"] {
        let mut params = json!({
            "type":kind,"key":name,"code":code,
            "windowsVirtualKeyCode":vk,"nativeVirtualKeyCode":vk
        });
        if let Some(value) = text {
            if kind == "keyDown" {
                params["text"] = json!(value);
                params["unmodifiedText"] = json!(value);
            }
        }
        page.command("Input.dispatchKeyEvent", params)?;
    }
    Ok(())
}

fn shift_key(
    page: &mut Page,
    name: &str,
    code: &str,
    vk: u32,
    text: Option<&str>,
) -> io::Result<()> {
    page.command(
        "Input.dispatchKeyEvent",
        json!({"type":"rawKeyDown","key":"Shift","code":"ShiftLeft",
               "windowsVirtualKeyCode":16,"nativeVirtualKeyCode":16,"modifiers":8}),
    )?;
    for kind in ["keyDown", "keyUp"] {
        let mut params = json!({
            "type":kind,"key":name,"code":code,
            "windowsVirtualKeyCode":vk,"nativeVirtualKeyCode":vk,
            "modifiers":if kind == "keyDown" { 8 } else { 0 }
        });
        if let Some(value) = text {
            if kind == "keyDown" {
                params["text"] = json!(value);
                params["unmodifiedText"] = json!(value);
            }
        }
        page.command("Input.dispatchKeyEvent", params)?;
    }
    page.command(
        "Input.dispatchKeyEvent",
        json!({"type":"keyUp","key":"Shift","code":"ShiftLeft",
               "windowsVirtualKeyCode":16,"nativeVirtualKeyCode":16,"modifiers":0}),
    )?;
    Ok(())
}

fn box_of(page: &mut Page, selector: &str) -> io::Result<(f64, f64, f64, f64)> {
    let v = page.evaluate(&format!(
        "(()=>{{const e=document.querySelector({});if(!e)return null;const r=e.getBoundingClientRect();return [r.x,r.y,r.width,r.height]}})()",
        json!(selector)
    ))?;
    let arr = v
        .as_array()
        .ok_or_else(|| invalid(format!("missing {selector}")))?;
    Ok((
        arr[0].as_f64().unwrap_or(0.0),
        arr[1].as_f64().unwrap_or(0.0),
        arr[2].as_f64().unwrap_or(0.0),
        arr[3].as_f64().unwrap_or(0.0),
    ))
}

fn at(page: &mut Page, sx: f64, sy: f64) -> io::Result<(f64, f64)> {
    let v = page.evaluate(&format!(
        "(()=>{{const r=document.querySelector('.ed-stage-scale').getBoundingClientRect();const k=r.width/window.bento.doc.size.width;return [r.left+{}*k,r.top+{}*k]}})()",
        sx, sy
    ))?;
    let arr = v.as_array().ok_or_else(|| invalid("missing stage"))?;
    Ok((
        arr[0].as_f64().unwrap_or(0.0),
        arr[1].as_f64().unwrap_or(0.0),
    ))
}

fn load(page: &mut Page, slides: Value) -> io::Result<()> {
    page.evaluate(&format!(
        "(()=>{{const d=JSON.parse(JSON.stringify(window.bento.doc));d.slides={};return !!window.bento.loadDoc(JSON.stringify(d))}})()",
        json!(slides)
    ))?;
    thread::sleep(Duration::from_millis(400));
    Ok(())
}

fn els(page: &mut Page) -> io::Result<Value> {
    page.evaluate("JSON.parse(JSON.stringify(window.bento.doc.slides[0].elements))")
}

fn at_id<'a>(list: &'a Value, id: &str) -> Option<&'a Value> {
    list.as_array()
        .and_then(|items| items.iter().find(|e| e["id"] == id))
}

fn pick(page: &mut Page, id: &str, shift: bool) -> io::Result<()> {
    let (x, y, w, h) = box_of(page, &format!(".ed-stage-scale [data-el-id=\"{id}\"]"))?;
    if shift {
        page.command(
            "Input.dispatchKeyEvent",
            json!({"type":"rawKeyDown","key":"Shift","code":"ShiftLeft",
                   "windowsVirtualKeyCode":16,"nativeVirtualKeyCode":16,"modifiers":8}),
        )?;
    }
    click_xy(page, x + w / 2.0, y + h / 2.0, if shift { 8 } else { 0 })?;
    if shift {
        page.command(
            "Input.dispatchKeyEvent",
            json!({"type":"keyUp","key":"Shift","code":"ShiftLeft",
                   "windowsVirtualKeyCode":16,"nativeVirtualKeyCode":16,"modifiers":0}),
        )?;
    }
    thread::sleep(Duration::from_millis(150));
    Ok(())
}

fn box_el(id: &str, x: i64, y: i64, extra: Value) -> Value {
    let mut v = json!({
        "id": id, "type": "shape", "shape": "rect", "x": x, "y": y, "w": 160, "h": 100,
        "rotation": 0, "opacity": 1, "fill": "#5E7699", "stroke": "none",
        "strokeWidth": 0, "radius": 0
    });
    if let (Some(obj), Some(ext)) = (v.as_object_mut(), extra.as_object()) {
        for (k, val) in ext {
            obj.insert(k.clone(), val.clone());
        }
    }
    v
}

fn slide(elements: Value) -> Value {
    json!([{"id":"s1","background":"#ffffff","transition":"none","notes":"","elements":elements}])
}

fn fill_gap(page: &mut Page, gap: &str) -> io::Result<()> {
    let expr = format!(
        r#"(()=>{{const i=document.querySelector('.ed-props .ed-mini input[aria-label="Gap"]');if(!i)return false;i.focus();i.value={g};i.dispatchEvent(new Event('input',{{bubbles:true}}));i.dispatchEvent(new Event('change',{{bubbles:true}}));return true}})()"#,
        g = json!(gap)
    );
    page.evaluate(&expr)?;
    key(page, "Enter", "Enter", 13, None)?;
    thread::sleep(Duration::from_millis(200));
    Ok(())
}

pub fn handles(command: &str) -> bool {
    command == "test-slides-frames-browser"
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
        json!({"width":1440,"height":1000,"deviceScaleFactor":1,"mobile":false}),
    )?;
    page.command(
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source":"(()=>{try{localStorage.setItem('bento-side-view','layers')}catch{};return true})()"}),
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
        slide(json!([
            box_el("a", 100, 100, json!({})),
            box_el("b", 400, 130, json!({})),
            box_el("c", 700, 90, json!({}))
        ])),
    )?;
    let before = els(&mut page)?;
    pick(&mut page, "a", false)?;
    pick(&mut page, "b", true)?;
    pick(&mut page, "c", true)?;
    shift_key(&mut page, "A", "KeyA", 65, Some("A"))?;
    thread::sleep(Duration::from_millis(300));
    let mut list = els(&mut page)?;
    let f = list
        .as_array()
        .and_then(|items| items.iter().find(|e| e.get("layout").is_some()))
        .cloned()
        .unwrap_or(json!({}));
    let fid = f["id"].as_str().unwrap_or("");
    check(
        &mut results,
        !fid.is_empty()
            && f["shape"] == "rect"
            && list.as_array().is_some_and(|a| a.first() == Some(&f)),
        "a frame (a rect with layout) is inserted behind the selection",
    );
    check(
        &mut results,
        !fid.is_empty()
            && ["a", "b", "c"]
                .iter()
                .all(|id| at_id(&list, id).and_then(|e| e["parentId"].as_str()) == Some(fid)),
        "the selection becomes its children",
    );
    check(
        &mut results,
        f["layout"]["dir"] == "row",
        "children spread across become a row",
    );
    check(
        &mut results,
        f["layout"]["gap"] == 140,
        format!("the gap is the spacing they had ({})", f["layout"]["gap"]),
    );
    let fx = f["x"].as_f64().unwrap_or(0.0);
    let fy = f["y"].as_f64().unwrap_or(0.0);
    let ax = at_id(&list, "a")
        .and_then(|e| e["x"].as_f64())
        .unwrap_or(0.0);
    let bx = at_id(&list, "b")
        .and_then(|e| e["x"].as_f64())
        .unwrap_or(0.0);
    let ay = at_id(&list, "a")
        .and_then(|e| e["y"].as_f64())
        .unwrap_or(0.0);
    check(
        &mut results,
        (ax - fx - 16.0).abs() < 0.01
            && (bx - ax - 160.0 - 140.0).abs() < 0.01
            && (ay - fy - 16.0).abs() < 0.01,
        "the children are laid out: padding then gap",
    );
    check(
        &mut results,
        f["w"] == 16 * 2 + 160 * 3 + 140 * 2,
        "the frame hugs them",
    );
    check(
        &mut results,
        page.evaluate("window.bento.selection.join()")?.as_str() == Some(fid),
        "the frame is selected",
    );
    check(
        &mut results,
        page.evaluate("[...document.querySelectorAll('.ed-props .ed-section')].filter((s)=>/^Auto layout/.test(s.textContent.trim())).length")? == 1,
        "the inspector shows the Auto layout section",
    );
    check(
        &mut results,
        page.evaluate("document.querySelectorAll('.ed-stage-scale .ed-frame-band').length")? == 6,
        "the canvas shows four padding bands and two gap bands",
    );
    let row_ids = page.evaluate("[...document.querySelectorAll('.ed-side-layers .ed-layers > .ed-layer')].map((r)=>r.dataset.id)")?;
    let row_vec: Vec<String> = row_ids
        .as_array()
        .map(|a| {
            a.iter()
                .map(|v| v.as_str().unwrap_or("").to_string())
                .collect()
        })
        .unwrap_or_default();
    let mut kids = row_vec.iter().skip(1).cloned().collect::<Vec<_>>();
    kids.sort();
    check(
        &mut results,
        row_vec.first().map(String::as_str) == Some(fid) && kids.join(",") == "a,b,c",
        "the layer list shows the children under the frame",
    );

    key(&mut page, "ArrowRight", "ArrowRight", 39, None)?;
    thread::sleep(Duration::from_millis(200));
    list = els(&mut page)?;
    let moved = at_id(&list, fid).cloned().unwrap_or(json!({}));
    let mx = moved["x"].as_f64().unwrap_or(0.0);
    let my = moved["y"].as_f64().unwrap_or(0.0);
    check(
        &mut results,
        (mx - fx).abs() > 0.01
            && (at_id(&list, "a")
                .and_then(|e| e["x"].as_f64())
                .unwrap_or(0.0)
                - mx
                - 16.0)
                .abs()
                < 0.01
            && (at_id(&list, "a")
                .and_then(|e| e["y"].as_f64())
                .unwrap_or(0.0)
                - my
                - 16.0)
                .abs()
                < 0.01,
        format!("moving the frame moves its children (frame {fx}→{mx})"),
    );
    fill_gap(&mut page, "40")?;
    list = els(&mut page)?;
    let gap_delta = at_id(&list, "b")
        .and_then(|e| e["x"].as_f64())
        .unwrap_or(0.0)
        - at_id(&list, "a")
            .and_then(|e| e["x"].as_f64())
            .unwrap_or(0.0);
    check(
        &mut results,
        (gap_delta - 200.0).abs() < 0.01,
        "the inspector gap re-lays the row",
    );
    page.evaluate("document.activeElement?.blur();true")?;
    key(&mut page, "Delete", "Delete", 46, None)?;
    thread::sleep(Duration::from_millis(200));
    list = els(&mut page)?;
    check(
        &mut results,
        at_id(&list, fid).is_none()
            && at_id(&list, "b").is_none()
            && list.as_array().is_some_and(Vec::is_empty),
        "deleting the frame deletes what is in it (Figma); Remove auto layout is how to unwrap",
    );
    for _ in 0..4 {
        page.evaluate("window.bento.undo();true")?;
        thread::sleep(Duration::from_millis(100));
    }
    check(
        &mut results,
        els(&mut page)? == before,
        "undoing back past ⇧A restores the slide exactly",
    );

    // clip frame
    load(
        &mut page,
        slide(json!([
            box_el(
                "f",
                100,
                100,
                json!({"w":200,"layout":{"dir":"row","gap":0,"pad":[0,0,0,0],"clip":true}})
            ),
            box_el("wide", 0, 0, json!({"w":400,"parentId":"f"}))
        ])),
    )?;
    check(
        &mut results,
        page.evaluate(
            "document.querySelector('.ed-stage-scale [data-el-id=\"wide\"]').style.clipPath",
        )? == "inset(0px 200px 0px 0px)",
        "a clip frame clips its overflowing child on the canvas",
    );

    // children follow a dragged frame live
    load(
        &mut page,
        slide(json!([
            box_el(
                "g",
                100,
                100,
                json!({"w":900,"h":300,"layout":{"dir":"row","gap":0,"pad":[20,0,0,0]}})
            ),
            box_el("k", 100, 120, json!({"parentId":"g"}))
        ])),
    )?;
    let (x0, y0) = {
        let (gx, gy, gw, gh) = box_of(&mut page, ".ed-stage-scale [data-el-id=\"g\"]")?;
        (gx + gw * 0.7, gy + gh * 0.6)
    };
    click_xy(&mut page, x0, y0, 0)?;
    thread::sleep(Duration::from_millis(200));
    mouse(&mut page, "mouseMoved", x0, y0, 0, 0)?;
    mouse(&mut page, "mousePressed", x0, y0, 1, 0)?;
    for i in 1..=8 {
        mouse(
            &mut page,
            "mouseMoved",
            x0 + i as f64 * 10.0,
            y0 + i as f64 * 5.0,
            1,
            0,
        )?;
    }
    let mid = page.evaluate(
        r#"(()=>{const q=(id)=>document.querySelector(`.ed-stage-scale [data-el-id="${id}"]`);const band=document.querySelector('.ed-stage-scale .ed-frame-band[data-axis="y"]');return {gx:parseFloat(q('g').style.left),gy:parseFloat(q('g').style.top),kx:parseFloat(q('k').style.left),ky:parseFloat(q('k').style.top),bx:band?parseFloat(band.style.left):NaN,by:band?parseFloat(band.style.top):NaN}})()"#,
    )?;
    let (gx, gy) = (
        mid["gx"].as_f64().unwrap_or(0.0),
        mid["gy"].as_f64().unwrap_or(0.0),
    );
    let (kx, ky) = (
        mid["kx"].as_f64().unwrap_or(0.0),
        mid["ky"].as_f64().unwrap_or(0.0),
    );
    let (bx, by) = (
        mid["bx"].as_f64().unwrap_or(-999.0),
        mid["by"].as_f64().unwrap_or(-999.0),
    );
    check(
        &mut results,
        (bx - gx).abs() < 0.01 && (by - gy).abs() < 0.01,
        format!("mid-drag, the padding band moves with the frame (band {bx},{by})"),
    );
    check(
        &mut results,
        (gx - 100.0).abs() > 0.01 && (kx - gx).abs() < 0.01 && (ky - gy - 20.0).abs() < 0.01,
        format!("mid-drag, the child is already where the frame will put it (frame {gx},{gy}; child {kx},{ky})"),
    );
    mouse(&mut page, "mouseReleased", x0 + 80.0, y0 + 40.0, 0, 0)?;
    thread::sleep(Duration::from_millis(200));
    let after = els(&mut page)?;
    check(
        &mut results,
        at_id(&after, "k").and_then(|e| e["x"].as_f64())
            == at_id(&after, "g").and_then(|e| e["x"].as_f64())
            && at_id(&after, "g")
                .and_then(|e| e["x"].as_f64())
                .unwrap_or(100.0)
                != 100.0,
        "on release the layout lands it there in the model",
    );

    // marquee + ⇧A keeps loose-shape cards whole
    let txt = |id: &str, x: i64, y: i64, w: i64, h: i64, html: &str| {
        json!({"id":id,"type":"text","x":x,"y":y,"w":w,"h":h,"rotation":0,"opacity":1,
               "html":html,"fontSize":18,"fontFamily":"system-ui","fontWeight":400,
               "color":"#111111","align":"left","valign":"top","lineHeight":1.2})
    };
    let loose_card = |n: i64, x: i64| {
        vec![
            box_el(
                &format!("c{n}"),
                x,
                200,
                json!({"w":200,"h":240,"radius":16,"fill":"#E8EEF6"}),
            ),
            txt(
                &format!("t{n}"),
                x + 20,
                220,
                160,
                40,
                &format!("Title {n}"),
            ),
            txt(
                &format!("b{n}"),
                x + 20,
                280,
                160,
                100,
                &format!("Body {n}"),
            ),
        ]
    };
    let mut loose = Vec::new();
    for (n, x) in [(1, 100), (2, 400), (3, 700)] {
        loose.extend(loose_card(n, x));
    }
    load(&mut page, slide(json!(loose)))?;
    let start = els(&mut page)?;
    key(&mut page, "Escape", "Escape", 27, None)?;
    thread::sleep(Duration::from_millis(100));
    let (ax, ay) = at(&mut page, 60.0, 150.0)?;
    let (bx, by) = at(&mut page, 960.0, 500.0)?;
    mouse(&mut page, "mouseMoved", ax, ay, 0, 0)?;
    mouse(&mut page, "mousePressed", ax, ay, 1, 0)?;
    for i in 1..=12 {
        let t = f64::from(i) / 12.0;
        mouse(
            &mut page,
            "mouseMoved",
            ax + (bx - ax) * t,
            ay + (by - ay) * t,
            1,
            0,
        )?;
    }
    mouse(&mut page, "mouseReleased", bx, by, 0, 0)?;
    thread::sleep(Duration::from_millis(250));
    let sel_len = page.evaluate("window.bento.selection.length")?;
    check(
        &mut results,
        sel_len == 9,
        format!("the marquee takes all nine loose elements ({sel_len})"),
    );
    shift_key(&mut page, "A", "KeyA", 65, Some("A"))?;
    thread::sleep(Duration::from_millis(300));
    list = els(&mut page)?;
    let row = list
        .as_array()
        .and_then(|items| {
            items.iter().find(|e| {
                e.get("layout").is_some() && !e["id"].as_str().unwrap_or("").starts_with('c')
            })
        })
        .cloned()
        .unwrap_or(json!({}));
    let row_id = row["id"].as_str().unwrap_or("");
    check(
        &mut results,
        !row_id.is_empty() && row["layout"]["dir"] == "row",
        "one new frame, a row",
    );
    let row_kids: Vec<String> = list
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter(|e| e["parentId"] == row_id)
                .map(|e| e["id"].as_str().unwrap_or("").to_string())
                .collect()
        })
        .unwrap_or_default();
    check(
        &mut results,
        ["c1", "c2", "c3"]
            .iter()
            .all(|id| at_id(&list, id).and_then(|e| e["parentId"].as_str()) == Some(row_id))
            && row_kids.len() == 3,
        format!(
            "the row holds the three cards, not nine elements ({})",
            row_kids.join(",")
        ),
    );
    check(
        &mut results,
        ["c1", "c2", "c3"]
            .iter()
            .all(|id| at_id(&list, id).and_then(|e| e["layout"]["dir"].as_str()) == Some("col")),
        "each rect became its card's column frame (its paint kept)",
    );
    check(
        &mut results,
        [1, 2, 3].iter().all(|n| {
            at_id(&list, &format!("t{n}")).and_then(|e| e["parentId"].as_str())
                == Some(&format!("c{n}"))
                && at_id(&list, &format!("b{n}")).and_then(|e| e["parentId"].as_str())
                    == Some(&format!("c{n}"))
        }),
        "each card holds its own title and body",
    );
    let c1x = at_id(&list, "c1")
        .and_then(|e| e["x"].as_f64())
        .unwrap_or(0.0);
    let c1w = at_id(&list, "c1")
        .and_then(|e| e["w"].as_f64())
        .unwrap_or(0.0);
    let c2x = at_id(&list, "c2")
        .and_then(|e| e["x"].as_f64())
        .unwrap_or(0.0);
    check(
        &mut results,
        row["layout"]["gap"] == 100 && (c2x - (c1x + c1w) - 100.0).abs() < 0.01,
        format!(
            "the cards keep the spacing they had (gap {})",
            row["layout"]["gap"]
        ),
    );
    let c1 = at_id(&list, "c1").cloned().unwrap_or(json!({}));
    let t1 = at_id(&list, "t1").cloned().unwrap_or(json!({}));
    let b1 = at_id(&list, "b1").cloned().unwrap_or(json!({}));
    let (c1x, c1y, c1w, c1h) = (
        c1["x"].as_f64().unwrap_or(0.0),
        c1["y"].as_f64().unwrap_or(0.0),
        c1["w"].as_f64().unwrap_or(0.0),
        c1["h"].as_f64().unwrap_or(0.0),
    );
    let (t1x, t1y, t1h) = (
        t1["x"].as_f64().unwrap_or(0.0),
        t1["y"].as_f64().unwrap_or(0.0),
        t1["h"].as_f64().unwrap_or(0.0),
    );
    let b1y = b1["y"].as_f64().unwrap_or(0.0);
    check(
        &mut results,
        (t1x - c1x - 20.0).abs() < 0.01
            && (t1y - c1y - 20.0).abs() < 0.01
            && (b1y - (t1y + t1h) - 20.0).abs() < 0.01
            && (c1w - 200.0).abs() < 1.0
            && (c1h - 240.0).abs() < 2.0,
        format!("a card keeps its look: title and body where they sat on it (card {c1w}×{c1h}, title +{},{})", t1x - c1x, t1y - c1y),
    );
    check(
        &mut results,
        page.evaluate("window.bento.selection.join()")?.as_str() == Some(row_id),
        "the row is selected",
    );
    page.evaluate("window.bento.undo();true")?;
    thread::sleep(Duration::from_millis(200));
    check(
        &mut results,
        els(&mut page)? == start,
        "one ⌘Z gives the nine loose elements back exactly",
    );

    // one card alone: rect is the frame
    let row_pick = |page: &mut Page, id: &str, add: bool| -> io::Result<()> {
        page.evaluate(&format!(
            "document.querySelector('.ed-layer[data-id=\"{id}\"]')?.dispatchEvent(new MouseEvent('click',{{bubbles:true,shiftKey:{add}}}));true"
        ))?;
        thread::sleep(Duration::from_millis(150));
        Ok(())
    };
    row_pick(&mut page, "c1", false)?;
    row_pick(&mut page, "t1", true)?;
    row_pick(&mut page, "b1", true)?;
    let picked = page
        .evaluate("window.bento.selection.slice().sort().join()")?
        .as_str()
        .unwrap_or("")
        .to_string();
    check(
        &mut results,
        picked == "b1,c1,t1",
        "one card picked from Layers",
    );
    shift_key(&mut page, "A", "KeyA", 65, Some("A"))?;
    thread::sleep(Duration::from_millis(300));
    list = els(&mut page)?;
    let framed: Vec<String> = list
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter(|e| e.get("layout").is_some())
                .map(|e| e["id"].as_str().unwrap_or("").to_string())
                .collect()
        })
        .unwrap_or_default();
    check(
        &mut results,
        framed.join(",") == "c1"
            && at_id(&list, "t1").and_then(|e| e["parentId"].as_str()) == Some("c1")
            && at_id(&list, "b1").and_then(|e| e["parentId"].as_str()) == Some("c1"),
        format!(
            "⇧A on one loose card makes its rect the card frame ({})",
            framed.join(",")
        ),
    );
    check(
        &mut results,
        page.evaluate("window.bento.selection.join()")?.as_str() == Some("c1"),
        "and selects it",
    );
    let errors = exceptions(&mut page);
    check(
        &mut results,
        errors.is_empty(),
        format!(
            "no page error{}",
            errors.first().map(|e| format!(": {e}")).unwrap_or_default()
        ),
    );

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let total = results.len();
    if machine {
        println!(
            "{}",
            json!({"command":"test-slides-frames-browser","passed":passed,"checks":total,"failures":total-passed})
        );
    }
    println!("\n{passed}/{total} checks passed");
    if passed != total {
        return Err(invalid(format!("{} checks failed", total - passed)));
    }
    Ok(())
}
