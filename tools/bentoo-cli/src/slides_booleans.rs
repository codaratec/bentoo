// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides vector-booleans browser rig.
//! The original wrapper is pinned; selection, contextual bar, undo/redo,
//! operation switch, Release, Flatten and keyboard shortcuts run over Rust/CDP.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path, thread, time::Duration};

const SOURCE: &str = "scripts/test-slides-booleans-browser.mjs";
const PIN: &str = "e3bcd1960122e3eb1394641da14b0d315322dbe09f0b03bd59315279ebc8ee2e";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
const BOOT: &str =
    "!!window.bento?.doc && !!document.querySelector('.ed-stage-scale [data-el-id]')";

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
            "slides booleans original source changed; review its complete body before updating the pin",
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

fn key(page: &mut Page, name: &str, code: &str, vk: u32, modifiers: u32) -> io::Result<()> {
    for kind in ["rawKeyDown", "keyUp"] {
        page.command(
            "Input.dispatchKeyEvent",
            json!({
                "type":kind,"key":name,"code":code,
                "windowsVirtualKeyCode":vk,"nativeVirtualKeyCode":vk,
                "modifiers":if kind == "keyUp" { 0 } else { modifiers }
            }),
        )?;
    }
    thread::sleep(Duration::from_millis(250));
    Ok(())
}

fn mouse(
    page: &mut Page,
    kind: &str,
    x: f64,
    y: f64,
    buttons: i32,
    click_count: i32,
    modifiers: u32,
) -> io::Result<()> {
    page.command(
        "Input.dispatchMouseEvent",
        json!({
            "type":kind,"x":x,"y":y,"modifiers":modifiers,
            "button":if kind == "mouseMoved" { "none" } else { "left" },
            "buttons":buttons,"clickCount":click_count,"pointerType":"mouse"
        }),
    )?;
    Ok(())
}

fn click_xy(page: &mut Page, x: f64, y: f64, modifiers: u32) -> io::Result<()> {
    mouse(page, "mouseMoved", x, y, 0, 1, modifiers)?;
    mouse(page, "mousePressed", x, y, 1, 1, modifiers)?;
    mouse(page, "mouseReleased", x, y, 0, 1, modifiers)?;
    thread::sleep(Duration::from_millis(150));
    Ok(())
}

fn dblclick_xy(page: &mut Page, x: f64, y: f64) -> io::Result<()> {
    mouse(page, "mouseMoved", x, y, 0, 1, 0)?;
    mouse(page, "mousePressed", x, y, 1, 2, 0)?;
    mouse(page, "mouseReleased", x, y, 0, 2, 0)?;
    thread::sleep(Duration::from_millis(250));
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

fn click(page: &mut Page, selector: &str) -> io::Result<()> {
    let (x, y, w, h) = box_of(page, selector)?;
    click_xy(page, x + w / 2.0, y + h / 2.0, 0)?;
    Ok(())
}

fn click_button_text(page: &mut Page, text: &str) -> io::Result<()> {
    let found = page.evaluate(&format!(
        "(()=>{{const b=[...document.querySelectorAll('.ed-props button')].find((x)=>x.textContent.includes({}));if(!b)return false;const r=b.getBoundingClientRect();return {{x:r.x+r.width/2,y:r.y+r.height/2}}}})()",
        json!(text)
    ))?;
    let (Some(x), Some(y)) = (found["x"].as_f64(), found["y"].as_f64()) else {
        return Err(invalid(format!(
            "missing inspector button containing {text}"
        )));
    };
    click_xy(page, x, y, 0)?;
    thread::sleep(Duration::from_millis(250));
    Ok(())
}

fn drag(page: &mut Page, from: (f64, f64), to: (f64, f64), steps: i32) -> io::Result<()> {
    mouse(page, "mouseMoved", from.0, from.1, 0, 1, 0)?;
    mouse(page, "mousePressed", from.0, from.1, 1, 1, 0)?;
    for i in 1..=steps {
        let t = f64::from(i) / f64::from(steps);
        mouse(
            page,
            "mouseMoved",
            from.0 + (to.0 - from.0) * t,
            from.1 + (to.1 - from.1) * t,
            1,
            1,
            0,
        )?;
    }
    mouse(page, "mouseReleased", to.0, to.1, 0, 1, 0)?;
    thread::sleep(Duration::from_millis(250));
    Ok(())
}

fn load(page: &mut Page, elements: Value) -> io::Result<()> {
    let expression = format!(
        "(()=>{{const d=JSON.parse(JSON.stringify(window.bento.doc));d.slides=[{{id:'s1',background:'#ffffff',notes:'',transition:'none',elements:{}}}];window.bento.loadDoc(JSON.stringify(d));return true}})()",
        json!(elements)
    );
    if page.evaluate(&expression)? != true {
        return Err(invalid("booleans rig could not load its deck"));
    }
    thread::sleep(Duration::from_millis(400));
    Ok(())
}

fn els(page: &mut Page) -> io::Result<Value> {
    page.evaluate("window.bento.doc.slides[0].elements")
}

fn ids(page: &mut Page) -> io::Result<String> {
    let list = els(page)?;
    Ok(list
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item["id"].as_str())
                .collect::<Vec<_>>()
                .join(" ")
        })
        .unwrap_or_default())
}

fn find<'a>(elements: &'a Value, id: &str) -> Option<&'a Value> {
    elements
        .as_array()?
        .iter()
        .find(|item| item["id"].as_str() == Some(id))
}

fn select(page: &mut Page, list: &[&str]) -> io::Result<()> {
    key(page, "Escape", "Escape", 27, 0)?;
    thread::sleep(Duration::from_millis(100));
    for (index, id) in list.iter().enumerate() {
        let point = page.evaluate(&format!(
            "(()=>{{const e=document.querySelector('.ed-stage-scale [data-el-id=\"{id}\"]');if(!e)return null;const r=e.getBoundingClientRect();const c={};return {{x:r.x+c[0],y:r.y+c[1]}}}})()",
            if *id == "hole" || *id == "tx" {
                "[r.width / 2, r.height / 2]"
            } else {
                "[Math.min(10, r.width / 4), Math.min(10, r.height / 4)]"
            }
        ))?;
        let (Some(x), Some(y)) = (point["x"].as_f64(), point["y"].as_f64()) else {
            return Err(invalid(format!("no bounding box for element {id}")));
        };
        let shift = if index > 0 { 8 } else { 0 };
        if index > 0 {
            page.command(
                "Input.dispatchKeyEvent",
                json!({"type":"rawKeyDown","key":"Shift","code":"ShiftLeft",
                       "windowsVirtualKeyCode":16,"nativeVirtualKeyCode":16,"modifiers":8}),
            )?;
        }
        mouse(page, "mouseMoved", x, y, 0, 1, shift)?;
        mouse(page, "mousePressed", x, y, 1, 1, shift)?;
        mouse(page, "mouseReleased", x, y, 0, 1, shift)?;
        if index > 0 {
            page.command(
                "Input.dispatchKeyEvent",
                json!({"type":"keyUp","key":"Shift","code":"ShiftLeft",
                       "windowsVirtualKeyCode":16,"nativeVirtualKeyCode":16,"modifiers":0}),
            )?;
        }
        thread::sleep(Duration::from_millis(150));
    }
    thread::sleep(Duration::from_millis(150));
    Ok(())
}

fn bar_shown(page: &mut Page) -> io::Result<bool> {
    Ok(page.evaluate(
        "(()=>{const b=document.querySelector('.ed-topbar .ed-bool');return !!b&&!b.hidden&&b.getBoundingClientRect().width>0})()",
    )? == true)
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
    command == "test-slides-booleans-browser"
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
    page.command(
        "Fetch.enable",
        json!({"patterns":[
            {"urlPattern":"http://*","requestStage":"Request"},
            {"urlPattern":"https://*","requestStage":"Request"}
        ]}),
    )?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1600,"height":1000,"deviceScaleFactor":1,"mobile":false}),
    )?;
    page.command("Page.navigate", json!({"url":shell_url}))?;
    page.wait(BOOT)?;
    let shape = |id: &str, x: i64, y: i64, w: i64, h: i64, extra: Value| {
        let mut element = json!({
            "id":id,"type":"shape","shape":"rect","x":x,"y":y,"w":w,"h":h,
            "rotation":0,"opacity":1,"fill":"#5E7699","stroke":"transparent",
            "strokeWidth":0,"radius":0
        });
        if let (Some(object), Some(extra)) = (element.as_object_mut(), extra.as_object()) {
            for (name, value) in extra {
                object.insert(name.clone(), value.clone());
            }
        }
        element
    };
    load(
        &mut page,
        json!([
            shape("under", 20, 20, 60, 60, json!({"fill":"#cccccc"})),
            shape("donut", 200, 200, 300, 300, json!({"fill":"#ff0000"})),
            shape("hole", 300, 300, 100, 100, json!({"shape":"ellipse","fill":"#00ff00"})),
            {
                "id":"tx","type":"text","html":"hi","x":600,"y":600,"w":100,"h":40,
                "rotation":0,"opacity":1,"fontSize":20,"fontFamily":"system-ui",
                "fontWeight":400,"color":"#000"
            }
        ]),
    )?;

    println!("\nthe contextual bar\n");
    select(&mut page, &["donut"])?;
    check(
        &mut results,
        !bar_shown(&mut page)?,
        "one shape: no boolean group",
    );
    select(&mut page, &["donut", "tx"])?;
    check(
        &mut results,
        !bar_shown(&mut page)?,
        "a shape and a text box: no boolean group",
    );
    select(&mut page, &["hole", "donut"])?;
    let both = page
        .evaluate("window.bento.selection.slice().sort().join()")?
        .as_str()
        .unwrap_or("")
        .to_string();
    check(
        &mut results,
        both == "donut,hole",
        format!("both shapes selected ({both})"),
    );
    check(
        &mut results,
        bar_shown(&mut page)?,
        "two closed shapes: the group is there",
    );

    println!("\nsubtract\n");
    click(&mut page, ".ed-topbar .ed-bool [data-bool=\"subtract\"]")?;
    thread::sleep(Duration::from_millis(300));
    let after = els(&mut page)?;
    let array = after.as_array().cloned().unwrap_or_default();
    let res = array.iter().find(|item| item["bool"].is_object()).cloned();
    let res_id = res
        .as_ref()
        .and_then(|item| item["id"].as_str())
        .unwrap_or("");
    check(
        &mut results,
        array.len() == 3 && res.is_some(),
        format!("the operands became one element ({})", ids(&mut page)?),
    );
    check(
        &mut results,
        array.get(1).and_then(|item| item["id"].as_str()) == Some(res_id),
        "it sits in the bottom operand's slot (above \"under\")",
    );
    check(
        &mut results,
        res.as_ref().is_some_and(|item| {
            item["shape"] == "path"
                && item["fill"] == "#ff0000"
                && item["bool"]["op"] == "subtract"
                && item["bool"]["shapes"].as_array().is_some_and(|shapes| {
                    shapes
                        .iter()
                        .filter_map(|s| s["id"].as_str())
                        .collect::<Vec<_>>()
                        .join(",")
                        == "donut,hole"
                })
        }),
        "a path, painted like the bottom operand, keeping both operands bottom first",
    );
    check(
        &mut results,
        res.as_ref().is_some_and(|item| {
            item["x"].as_f64().is_some_and(|x| x.round() == 200.0)
                && item["w"].as_f64().is_some_and(|w| w.round() == 300.0)
        }),
        format!(
            "framed on the bottom shape (x {}, w {})",
            res.as_ref().and_then(|i| i["x"].as_f64()).unwrap_or(-1.0),
            res.as_ref().and_then(|i| i["w"].as_f64()).unwrap_or(-1.0)
        ),
    );
    check(
        &mut results,
        page.evaluate("window.bento.selection.length")? == 1,
        "the result is selected",
    );
    check(
        &mut results,
        page.evaluate(&format!(
            "!!document.querySelector('.ed-stage-scale [data-el-id=\"{res_id}\"] path')"
        ))? == true,
        "the canvas draws it as a <path>",
    );
    let centre = page.evaluate(&format!(
        "(()=>{{const el=document.querySelector('.ed-stage-scale [data-el-id=\"{res_id}\"]');const r=el.getBoundingClientRect();const hit=document.elementsFromPoint(r.x+r.width/2,r.y+r.height/2);const corner=document.elementsFromPoint(r.x+8,r.y+8);return {{centre:hit.some((h)=>h.closest?.('[data-el-id=\"{res_id}\"]')&&h.tagName==='path'),corner:corner.some((h)=>h.tagName==='path'&&h.closest?.('[data-el-id=\"{res_id}\"]'))}}}})()"
    ))?;
    check(
        &mut results,
        centre["centre"] != true && centre["corner"] == true,
        "the hole is a hole: the centre misses the path, a corner hits it",
    );

    println!("\na compound path is a box, not an anchor editor\n");
    {
        let ui = page.evaluate(
            "(()=>({anchors:!!document.querySelector('.ed-lineedit, .ed-bezedit'),box:[...document.querySelectorAll('.moveable-control-box .moveable-control.moveable-direction')].filter((c)=>c.getBoundingClientRect().width>0).length}))()",
        )?;
        if let Ok((x, y, w, h)) = box_of(
            &mut page,
            ".moveable-control-box .moveable-control.moveable-se",
        ) {
            drag(
                &mut page,
                (x + w / 2.0, y + h / 2.0),
                (x + w / 2.0 + 60.0, y + h / 2.0 + 30.0),
                10,
            )?;
        }
        let big = find(&els(&mut page)?, res_id).cloned().unwrap_or_default();
        let (bx, by, _bw, bh) = box_of(
            &mut page,
            &format!(".ed-stage-scale [data-el-id=\"{res_id}\"]"),
        )?;
        dblclick_xy(&mut page, bx + 2.0, by + bh / 2.0)?;
        let after2 = find(&els(&mut page)?, res_id).cloned().unwrap_or_default();
        let res_w = res.as_ref().and_then(|i| i["w"].as_f64()).unwrap_or(0.0);
        let subpaths = after2["d"].as_str().unwrap_or("").matches('M').count();
        check(
            &mut results,
            ui["anchors"] != true
                && ui["box"].as_i64().unwrap_or(0) > 0
                && big["w"].as_f64().unwrap_or(0.0) > res_w + 20.0
                && big["d"] == res.as_ref().map(|i| i["d"].clone()).unwrap_or(Value::Null)
                && after2["d"] == res.as_ref().map(|i| i["d"].clone()).unwrap_or(Value::Null),
            format!(
                "no anchor handles ({}), Moveable's box ({} handles); a resize (w {} → {}) and a double-click on its edge keep d, both subpaths ({subpaths})",
                ui["anchors"] == true,
                ui["box"].as_i64().unwrap_or(0),
                res_w,
                big["w"].as_f64().unwrap_or(0.0)
            ),
        );
        key(&mut page, "z", "KeyZ", 90, 2)?;
    }

    println!("\na mouse drag moves it whole\n");
    {
        let (bx, by, _, _) = box_of(
            &mut page,
            &format!(".ed-stage-scale [data-el-id=\"{res_id}\"]"),
        )?;
        drag(
            &mut page,
            (bx + 20.0, by + 20.0),
            (bx + 80.0, by + 56.0),
            12,
        )?;
        let moved = find(&els(&mut page)?, res_id).cloned().unwrap_or_default();
        let res_x = res.as_ref().and_then(|i| i["x"].as_f64()).unwrap_or(0.0);
        let subpaths = moved["d"].as_str().unwrap_or("").matches('M').count();
        check(
            &mut results,
            moved["d"] == res.as_ref().map(|i| i["d"].clone()).unwrap_or(Value::Null)
                && moved["x"].as_f64().unwrap_or(0.0) > res_x + 20.0,
            format!(
                "the drag moves x ({res_x} → {}) and keeps d, hole and all ({subpaths} subpaths)",
                moved["x"].as_f64().unwrap_or(0.0)
            ),
        );
        key(&mut page, "z", "KeyZ", 90, 2)?;
    }

    println!("\nundo / redo\n");
    key(&mut page, "z", "KeyZ", 90, 2)?;
    check(
        &mut results,
        ids(&mut page)? == "under donut hole tx",
        format!("one ⌘Z gives both operands back ({})", ids(&mut page)?),
    );
    key(&mut page, "z", "KeyZ", 90, 10)?; // Ctrl+Shift+Z
    check(
        &mut results,
        els(&mut page)?
            .as_array()
            .is_some_and(|items| items.iter().any(|item| item["bool"].is_object())),
        "⇧⌘Z brings the result back",
    );

    println!("\nthe operation switch\n");
    let bool_id = els(&mut page)?
        .as_array()
        .and_then(|items| items.iter().find(|item| item["bool"].is_object()))
        .and_then(|item| item["id"].as_str())
        .unwrap_or("")
        .to_string();
    select(&mut page, &[&bool_id])?;
    let seg = page
        .evaluate("document.querySelectorAll('.ed-props .ed-bool-ops [role=radio]').length")?
        .as_i64()
        .unwrap_or(0);
    check(
        &mut results,
        seg == 4,
        "the inspector offers the four operations",
    );
    click(
        &mut page,
        ".ed-props .ed-bool-ops [role=radio]:nth-child(1)",
    )?;
    thread::sleep(Duration::from_millis(250));
    let u = find(&els(&mut page)?, &bool_id)
        .cloned()
        .unwrap_or_default();
    let one_contour = u["d"]
        .as_str()
        .map(|d| !d.contains("M") || d[1..].find('M').is_none())
        .unwrap_or(false);
    check(
        &mut results,
        u["bool"]["op"] == "union" && one_contour,
        "switching to union recomputes: one contour, the hole filled",
    );

    println!("\nrelease after a move\n");
    let x_selector = "(()=>{const b=[...document.querySelectorAll('.ed-props .ed-layer-block .ed-mini')].find((x)=>x.textContent.trim()==='X');return b?b.querySelector('input'):null})()";
    let x_field = page.evaluate(&format!(
        "(()=>{{const e={x_selector};if(!e)return false;e.focus();e.value='300';e.dispatchEvent(new Event('input',{{bubbles:true}}));e.dispatchEvent(new Event('change',{{bubbles:true}}));return true}})()"
    ))?;
    if x_field != true {
        return Err(invalid("missing X field in the inspector"));
    }
    key(&mut page, "Enter", "Enter", 13, 0)?;
    check(
        &mut results,
        find(&els(&mut page)?, &bool_id)
            .and_then(|item| item["x"].as_f64())
            .is_some_and(|x| x.round() == 300.0),
        "moved the result to x 300",
    );
    select(&mut page, &[&bool_id])?;
    click_button_text(&mut page, "Release shapes")?;
    let rel = els(&mut page)?;
    let rel_list = rel.as_array().cloned().unwrap_or_default();
    let rel_ids = ids(&mut page)?;
    check(
        &mut results,
        rel_ids == "under donut hole tx",
        format!("Release restores the operands in the slot ({rel_ids})"),
    );
    check(
        &mut results,
        find(&rel, "donut")
            .and_then(|item| item["x"].as_f64())
            .is_some_and(|x| x.round() == 300.0)
            && find(&rel, "hole")
                .and_then(|item| item["x"].as_f64())
                .is_some_and(|x| x.round() == 400.0),
        format!(
            "…moved with the result (donut x {}, hole x {})",
            find(&rel, "donut")
                .and_then(|i| i["x"].as_f64())
                .unwrap_or(-1.0),
            find(&rel, "hole")
                .and_then(|i| i["x"].as_f64())
                .unwrap_or(-1.0)
        ),
    );
    check(
        &mut results,
        rel_list
            .iter()
            .find(|item| item["id"] == "hole")
            .is_some_and(|item| item["shape"] == "ellipse" && item["fill"] == "#00ff00"),
        "each operand keeps its own kind and paint",
    );

    println!("\nkeyboard and flatten\n");
    select(&mut page, &["donut", "hole"])?;
    key(&mut page, "I", "KeyI", 73, 9)?; // Alt+Shift+I
    let inter = els(&mut page)?
        .as_array()
        .and_then(|items| items.iter().find(|item| item["bool"].is_object()))
        .cloned()
        .unwrap_or_default();
    let inter_id = inter["id"].as_str().unwrap_or("").to_string();
    check(
        &mut results,
        inter["bool"]["op"] == "intersect"
            && inter["w"].as_f64().is_some_and(|w| w.round() == 100.0),
        format!("⌥⇧I intersects (w {})", inter["w"].as_f64().unwrap_or(-1.0)),
    );
    select(&mut page, &[&inter_id])?;
    click_button_text(&mut page, "Flatten")?;
    let flat = find(&els(&mut page)?, &inter_id)
        .cloned()
        .unwrap_or_default();
    check(
        &mut results,
        flat["bool"].is_null() && flat["shape"] == "path" && flat["d"] == inter["d"],
        "Flatten keeps the outline and forgets the operands",
    );

    println!("\nthe format\n");
    key(&mut page, "z", "KeyZ", 90, 2)?;
    let json = page
        .evaluate("JSON.stringify(window.bento.doc)")?
        .as_str()
        .unwrap_or("")
        .to_string();
    page.evaluate(&format!(
        "(()=>{{window.bento.loadDoc({});return true}})()",
        json!(json)
    ))?;
    thread::sleep(Duration::from_millis(300));
    check(
        &mut results,
        els(&mut page)?
            .as_array()
            .and_then(|items| items.iter().find(|item| item["bool"].is_object()))
            .and_then(|item| item["bool"]["shapes"].as_array())
            .is_some_and(|shapes| shapes.len() == 2),
        "a reload keeps `bool` (the sanitizer knows it)",
    );

    println!("\na line in the selection is named, not silently refused\n");
    load(
        &mut page,
        json!([
            shape("r1", 100, 100, 200, 200, json!({})),
            shape(
                "ln",
                400,
                150,
                200,
                4,
                json!({"shape":"line","stroke":"#000000","strokeWidth":4})
            )
        ]),
    )?;
    select(&mut page, &["r1", "ln"])?;
    let bar = page.evaluate(
        "(()=>{const b=document.querySelector('.ed-topbar .ed-bool');return {hidden:b.hidden,title:b.title,disabled:[...b.querySelectorAll('button')].every((x)=>x.disabled)}})()",
    )?;
    let title = bar["title"].as_str().unwrap_or("");
    check(
        &mut results,
        bar["hidden"] != true && bar["disabled"] == true && title.contains("can’t be combined"),
        format!(
            "a shape and a line: the bar shows greyed, saying why (\"{}\")",
            title.chars().take(40).collect::<String>()
        ),
    );
    key(&mut page, "U", "KeyU", 85, 9)?; // Alt+Shift+U
    check(
        &mut results,
        ids(&mut page)? == "r1 ln",
        "⌥⇧U does nothing to it",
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
                "command":"test-slides-booleans-browser",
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
            "{failed} slides booleans browser checks failed"
        )));
    }
    println!("slides vector booleans: contextual bar, one undo step, operation switch, Release, Flatten and format");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_booleans_pins_the_complete_original() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(handles("test-slides-booleans-browser"));
        assert!(!handles("test-slides-color-popover-browser"));
        assert_eq!(normalized_hash(&root.join(SOURCE)).unwrap(), PIN);
        assert!(BOOT.contains("ed-stage-scale [data-el-id]"));
    }
}
