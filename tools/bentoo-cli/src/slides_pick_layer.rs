// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides stacked-element picking rig.
//! Alt-click digging, Alt-drag resize, modifier-click group members, context
//! stack menus, dead zones and motion-path stand-down use real CDP input.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path, thread, time::Duration};

const SOURCE: &str = "scripts/test-slides-pick-layer-browser.mjs";
const PIN: &str = "1d69208a3176dbd6c13be9cb90f6dd18f49550f139dd8c233e01ba80becac3a9";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
const BOOT: &str =
    "!!window.bento?.doc && !!document.querySelector('.ed-stage-scale [data-el-id]')";
const STACK: &str = r#"(()=>{
  const d=JSON.parse(JSON.stringify(window.bento.doc));
  d.slides=[{id:'s1',background:'#ffffff',elements:[
    {id:'back',type:'shape',shape:'rect',x:300,y:200,w:600,h:400,rotation:0,opacity:1,fill:'#C9D4E3'},
    {id:'mid',type:'shape',shape:'ellipse',x:450,y:300,w:300,h:200,rotation:0,opacity:1,fill:'#5E7699'},
    {id:'tiny',type:'text',x:575,y:393,w:50,h:14,rotation:0,opacity:1,html:'tiny',fontSize:10,color:'#1E2A3A'},
    {id:'apart',type:'shape',shape:'rect',x:950,y:200,w:250,h:150,rotation:0,opacity:1,fill:'#E8A87C'}
  ]}];
  window.bento.loadDoc(JSON.stringify(d));return true
})()"#;
const ROW: &str = r#"((bg)=>{
  const d=JSON.parse(JSON.stringify(window.bento.doc));
  const box=(id,x,y,extra={})=>({id,type:'shape',shape:'rect',x,y,w:160,h:100,rotation:0,opacity:1,fill:'#5E7699',...extra});
  d.slides=[{id:'s1',background:bg,elements:[
    box('a',100,120),box('b',560,120),box('c',1020,120),
    box('g1',470,440,{groupId:'g'}),box('g2',650,440,{groupId:'g'}),box('g3',830,440,{groupId:'g'})
  ]}];
  window.bento.loadDoc(JSON.stringify(d));return true
})"#;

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
            "slides pick layer original source changed; review its complete body before updating the pin",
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

fn eq(results: &mut Vec<(bool, String)>, got: Value, want: Value, message: impl Into<String>) {
    let message = message.into();
    let ok = got == want;
    let note = if ok {
        message
    } else {
        format!("{message} (got {got}, want {want})")
    };
    check(results, ok, note);
}

fn exceptions(page: &mut Page) -> Vec<String> {
    page.take_events()
        .into_iter()
        .filter(|event| event["method"] == "Runtime.exceptionThrown")
        .map(|event| event["params"]["exceptionDetails"].to_string())
        .collect()
}

fn key(page: &mut Page, name: &str, code: &str, number: u32, modifiers: i32) -> io::Result<()> {
    for kind in ["keyDown", "keyUp"] {
        page.command(
            "Input.dispatchKeyEvent",
            json!({
                "type":kind,"key":name,"code":code,"windowsVirtualKeyCode":number,
                "nativeVirtualKeyCode":number,"modifiers":modifiers
            }),
        )?;
    }
    Ok(())
}

fn mod_down(page: &mut Page, name: &str) -> io::Result<()> {
    let (code, number) = match name {
        "Alt" => ("AltLeft", 18),
        "Control" => ("ControlLeft", 17),
        "Meta" => ("MetaLeft", 91),
        "Shift" => ("ShiftLeft", 16),
        other => return Err(invalid(format!("unknown modifier {other}"))),
    };
    page.command(
        "Input.dispatchKeyEvent",
        json!({"type":"keyDown","key":name,"code":code,"windowsVirtualKeyCode":number,"nativeVirtualKeyCode":number,"modifiers":0}),
    )?;
    Ok(())
}

fn mod_up(page: &mut Page, name: &str) -> io::Result<()> {
    let (code, number) = match name {
        "Alt" => ("AltLeft", 18),
        "Control" => ("ControlLeft", 17),
        "Meta" => ("MetaLeft", 91),
        "Shift" => ("ShiftLeft", 16),
        other => return Err(invalid(format!("unknown modifier {other}"))),
    };
    page.command(
        "Input.dispatchKeyEvent",
        json!({"type":"keyUp","key":name,"code":code,"windowsVirtualKeyCode":number,"nativeVirtualKeyCode":number,"modifiers":0}),
    )?;
    Ok(())
}

fn mask(mods: &[&str]) -> i32 {
    mods.iter()
        .map(|m| match *m {
            "Alt" => 1,
            "Control" => 2,
            "Meta" => 4,
            "Shift" => 8,
            _ => 0,
        })
        .sum()
}

#[allow(clippy::too_many_arguments)]
fn mouse(
    page: &mut Page,
    kind: &str,
    x: f64,
    y: f64,
    button: &str,
    buttons: i32,
    clicks: i32,
    modifiers: i32,
) -> io::Result<()> {
    page.command(
        "Input.dispatchMouseEvent",
        json!({
            "type":kind,"x":x,"y":y,"modifiers":modifiers,"button":button,"buttons":buttons,
            "clickCount":clicks,"pointerType":"mouse"
        }),
    )?;
    Ok(())
}

fn click_at(page: &mut Page, x: f64, y: f64, button: &str, mods: &[&str]) -> io::Result<()> {
    let m = mask(mods);
    for name in mods {
        mod_down(page, name)?;
    }
    mouse(page, "mouseMoved", x, y, "none", 0, 1, m)?;
    mouse(
        page,
        "mousePressed",
        x,
        y,
        button,
        if button == "right" { 2 } else { 1 },
        1,
        m,
    )?;
    mouse(page, "mouseReleased", x, y, button, 0, 1, m)?;
    for name in mods {
        mod_up(page, name)?;
    }
    thread::sleep(Duration::from_millis(200));
    Ok(())
}

fn drag(
    page: &mut Page,
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
    steps: i32,
    mods: &[&str],
) -> io::Result<()> {
    let m = mask(mods);
    for name in mods {
        mod_down(page, name)?;
    }
    mouse(page, "mouseMoved", x0, y0, "none", 0, 1, m)?;
    mouse(page, "mousePressed", x0, y0, "left", 1, 1, m)?;
    for i in 1..=steps {
        let f = i as f64 / steps as f64;
        mouse(
            page,
            "mouseMoved",
            x0 + (x1 - x0) * f,
            y0 + (y1 - y0) * f,
            "none",
            1,
            1,
            m,
        )?;
    }
    mouse(page, "mouseReleased", x1, y1, "left", 0, 1, m)?;
    for name in mods {
        mod_up(page, name)?;
    }
    thread::sleep(Duration::from_millis(250));
    Ok(())
}

fn centre(page: &mut Page, id: &str) -> io::Result<(f64, f64)> {
    let point = page.evaluate(&format!(
        "(()=>{{const e=document.querySelector('.ed-stage-scale [data-el-id=\"{id}\"]');if(!e)return null;const b=e.getBoundingClientRect();return {{x:b.x+b.width/2,y:b.y+b.height/2}}}})()"
    ))?;
    let (Some(x), Some(y)) = (point["x"].as_f64(), point["y"].as_f64()) else {
        return Err(invalid(format!("missing element {id}")));
    };
    Ok((x, y))
}

fn selected(page: &mut Page) -> io::Result<String> {
    let value = page.evaluate("window.bento.selection.slice().sort().join(',')")?;
    Ok(value.as_str().unwrap_or("").to_string())
}

fn frame(page: &mut Page, id: &str) -> io::Result<String> {
    let value = page.evaluate(&format!(
        "(()=>{{const e=window.bento.doc.slides[0].elements.find(e=>e.id==={});return e&&`${{e.x}},${{e.y}},${{e.w}},${{e.h}}`}})()",
        json!(id)
    ))?;
    Ok(value.as_str().unwrap_or("").to_string())
}

fn count(page: &mut Page) -> io::Result<u64> {
    Ok(page
        .evaluate("window.bento.doc.slides[0].elements.length")?
        .as_u64()
        .unwrap_or(0))
}

fn doc(page: &mut Page) -> io::Result<String> {
    let value = page.evaluate("JSON.stringify(window.bento.doc)")?;
    Ok(value.as_str().unwrap_or("").to_string())
}

fn deselect(page: &mut Page) -> io::Result<()> {
    key(page, "Escape", "Escape", 27, 0)?;
    thread::sleep(Duration::from_millis(150));
    Ok(())
}

pub fn handles(command: &str) -> bool {
    command == "test-slides-pick-layer-browser"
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
    page.set_mock_routes(vec![
        ("http://".into(), 200, "image/png".into(), Vec::new()),
        ("https://".into(), 200, "image/png".into(), Vec::new()),
    ])?;
    page.command("Page.navigate", json!({"url":url}))?;
    page.wait(BOOT)?;
    let mac = page.evaluate("/Mac|iPhone|iPad/.test(navigator.platform)")? == true;
    let mod_key = if mac { "Meta" } else { "Control" };
    let undo = |page: &mut Page| -> io::Result<()> {
        mod_down(page, mod_key)?;
        key(page, "z", "KeyZ", 90, if mac { 4 } else { 2 })?;
        mod_up(page, mod_key)?;
        thread::sleep(Duration::from_millis(250));
        Ok(())
    };
    page.evaluate(STACK)?;
    thread::sleep(Duration::from_millis(400));
    let pt = centre(&mut page, "tiny")?;

    // 1. Alt-click digs, wraps, and a press on a handle does not resize.
    deselect(&mut page)?;
    click_at(&mut page, pt.0, pt.1, "left", &[])?;
    check(
        &mut results,
        selected(&mut page)? == "tiny",
        "a plain click takes the top element",
    );
    let on_handle = page.evaluate(&format!(
        "!!document.elementFromPoint({},{})?.closest('.moveable-control-box')",
        pt.0, pt.1
    ))?;
    check(
        &mut results,
        on_handle == false,
        "with the small label selected, no handle covers its middle",
    );
    let tiny_frame = frame(&mut page, "tiny")?;
    let mut dug = Vec::new();
    for _ in 0..3 {
        click_at(&mut page, pt.0, pt.1, "left", &["Alt"])?;
        dug.push(selected(&mut page)?);
    }
    check(
        &mut results,
        dug.join(" > ") == "mid > back > tiny",
        format!(
            "Alt-click digs one deeper per click and wraps ({})",
            dug.join(" > ")
        ),
    );
    check(
        &mut results,
        frame(&mut page, "tiny")? == tiny_frame,
        "a still Alt-press on a handle resizes nothing",
    );

    // 2. Alt-drag on a handle is still centre-resize.
    click_at(&mut page, pt.0, pt.1, "left", &["Alt"])?;
    check(
        &mut results,
        selected(&mut page)? == "mid",
        "Alt-click reaches mid",
    );
    let mid_frame = frame(&mut page, "mid")?;
    let handle = page.evaluate("(()=>{const c=document.querySelector('.moveable-control-box .moveable-direction.moveable-se');const b=c?.getBoundingClientRect();return b&&b.width?{x:b.left+b.width/2,y:b.top+b.height/2}:null})()")?;
    check(
        &mut results,
        handle["x"].is_number(),
        "mid carries its corner handle",
    );
    if handle["x"].is_number() {
        let (hx, hy) = (handle["x"].as_f64().unwrap(), handle["y"].as_f64().unwrap());
        drag(&mut page, hx, hy, hx + 30.0, hy + 30.0, 6, &["Alt"])?;
        check(
            &mut results,
            frame(&mut page, "mid")? != mid_frame,
            "Alt-drag on the handle still resizes",
        );
        check(
            &mut results,
            selected(&mut page)? == "mid",
            "...and keeps the selection",
        );
        undo(&mut page)?;
        check(
            &mut results,
            frame(&mut page, "tiny")? == tiny_frame,
            "one undo puts it back",
        );
    }

    // 3. ⌘-click reaches a group member; a plain click takes the group.
    page.evaluate("(()=>{const d=JSON.parse(JSON.stringify(window.bento.doc));for(const e of d.slides[0].elements)if(e.id==='mid'||e.id==='tiny')e.groupId='g1';window.bento.loadDoc(JSON.stringify(d));return true})()")?;
    thread::sleep(Duration::from_millis(400));
    deselect(&mut page)?;
    click_at(&mut page, pt.0, pt.1, "left", &[])?;
    check(
        &mut results,
        selected(&mut page)? == "mid,tiny",
        "a plain click on a grouped label selects the whole group",
    );
    click_at(&mut page, pt.0, pt.1, "left", &[mod_key])?;
    check(
        &mut results,
        selected(&mut page)? == "tiny",
        "⌘-click inside the selected group selects just the member under the pointer",
    );
    deselect(&mut page)?;
    click_at(&mut page, pt.0, pt.1, "left", &[mod_key])?;
    check(
        &mut results,
        selected(&mut page)? == "tiny",
        "⌘-click with nothing selected selects just the member too",
    );
    let before = count(&mut page)?;
    deselect(&mut page)?;
    let ap = centre(&mut page, "apart")?;
    click_at(&mut page, ap.0, ap.1, "left", &[])?;
    drag(&mut page, ap.0, ap.1, ap.0 + 80.0, ap.1, 8, &[mod_key])?;
    check(
        &mut results,
        count(&mut page)? == before + 1,
        "⌘-drag still leaves a duplicate behind",
    );
    undo(&mut page)?;

    // 4. Right-click lists the stack, top first, and picks.
    deselect(&mut page)?;
    click_at(&mut page, pt.0, pt.1, "right", &[])?;
    thread::sleep(Duration::from_millis(50));
    let rows = page.evaluate("[...document.querySelectorAll('.ed-ctxmenu .ed-ctxmenu-item')].map(b=>b.querySelector('span')?.textContent??'')")?;
    let first3 = rows
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str())
                .take(3)
                .collect::<Vec<_>>()
                .join(" | ")
        })
        .unwrap_or_default();
    let re = regex::Regex::new(r"^Select tiny \| Select Ellipse \| Select Rectangle( \d+)?$")
        .map_err(invalid)?;
    check(
        &mut results,
        re.is_match(&first3),
        format!("the menu opens with the stack, top first ({first3})"),
    );
    let picked = page.evaluate("(()=>{const b=[...document.querySelectorAll('.ed-ctxmenu .ed-ctxmenu-item')].find(b=>b.textContent.includes('Select Rectangle'));if(!b)return false;b.click();return true})()")?;
    if picked != true {
        key(&mut page, "Escape", "Escape", 27, 0)?;
    }
    thread::sleep(Duration::from_millis(200));
    check(
        &mut results,
        selected(&mut page)? == "back",
        "picking a row selects that element",
    );
    click_at(&mut page, ap.0, ap.1, "right", &[])?;
    let lone = page.evaluate("[...document.querySelectorAll('.ed-ctxmenu .ed-ctxmenu-item')].some(b=>b.textContent.startsWith('Select '))")?;
    check(
        &mut results,
        lone == false,
        "over a single element the menu has no pick rows",
    );
    key(&mut page, "Escape", "Escape", 27, 0)?;

    // 5. ⌘ dead zone, and ⌘-drag copies get their own group.
    let load_row = |page: &mut Page, bg: &str| -> io::Result<()> {
        page.evaluate(&format!("({ROW})({})", json!(bg)))?;
        thread::sleep(Duration::from_millis(400));
        Ok(())
    };
    load_row(&mut page, "#ffffff")?;
    let loaded = doc(&mut page)?;
    let g2 = centre(&mut page, "g2")?;
    drag(&mut page, g2.0, g2.1, g2.0 + 2.0, g2.1, 2, &[mod_key])?;
    check(
        &mut results,
        doc(&mut page)? == loaded,
        "⌘-press with 2px of wobble on an unselected group member copies and moves nothing",
    );
    check(
        &mut results,
        selected(&mut page)? == "g2",
        format!("...and selects just that member ({})", selected(&mut page)?),
    );
    deselect(&mut page)?;
    let g1 = centre(&mut page, "g1")?;
    click_at(&mut page, g1.0, g1.1, "left", &[])?;
    check(
        &mut results,
        selected(&mut page)? == "g1,g2,g3",
        "precondition: a plain click selects the whole group",
    );
    drag(&mut page, g2.0, g2.1, g2.0 + 2.0, g2.1, 2, &[mod_key])?;
    check(
        &mut results,
        doc(&mut page)? == loaded,
        "⌘-press with 2px of wobble inside the selected group copies and moves nothing",
    );
    check(
        &mut results,
        selected(&mut page)? == "g2",
        format!(
            "...and narrows to the member under the pointer ({})",
            selected(&mut page)?
        ),
    );
    deselect(&mut page)?;
    click_at(&mut page, g1.0, g1.1, "left", &[])?;
    drag(&mut page, g2.0, g2.1, g2.0 + 80.0, g2.1, 2, &[mod_key])?;
    let groups = page.evaluate(
        "window.bento.doc.slides[0].elements.filter(e=>e.groupId).map(e=>`${e.id}:${e.groupId}`)",
    )?;
    let items = groups
        .as_array()
        .map(|a| a.iter().filter_map(|v| v.as_str()).collect::<Vec<_>>())
        .unwrap_or_default();
    let copies: Vec<String> = items
        .iter()
        .filter(|s| {
            let prefix = s.split(':').next().unwrap_or("");
            !(prefix == "g1" || prefix == "g2" || prefix == "g3")
        })
        .filter_map(|s| s.split(':').nth(1).map(str::to_string))
        .collect();
    let unique: std::collections::BTreeSet<String> = copies.iter().cloned().collect();
    check(
        &mut results,
        copies.len() == 3,
        format!(
            "a real ⌘-drag of the group leaves three copies ({})",
            items.join(" ")
        ),
    );
    check(
        &mut results,
        unique.len() == 1 && unique.iter().next().is_some_and(|g| g != "g"),
        format!(
            "...which form one group of their own ({})",
            copies.join(",")
        ),
    );
    check(
        &mut results,
        items.iter().filter(|s| s.ends_with(":g")).count() == 3,
        "...and the original group keeps its three members",
    );
    undo(&mut page)?;

    // 6. Alt wobble on the selection's box digs, with no empty undo step.
    let before_load = doc(&mut page)?;
    load_row(&mut page, "#fafafa")?;
    let loaded = doc(&mut page)?;
    let a = centre(&mut page, "a")?;
    let b = centre(&mut page, "b")?;
    let c = centre(&mut page, "c")?;
    click_at(&mut page, a.0, a.1, "left", &[])?;
    click_at(&mut page, c.0, c.1, "left", &["Shift"])?;
    check(
        &mut results,
        selected(&mut page)? == "a,c",
        "precondition: a and c are selected, b sits under their box",
    );
    drag(&mut page, b.0, b.1, b.0 + 2.0, b.1, 2, &["Alt"])?;
    check(
        &mut results,
        selected(&mut page)? == "b",
        format!(
            "an Alt-press with 2px of wobble on the box digs to b ({})",
            selected(&mut page)?
        ),
    );
    check(
        &mut results,
        doc(&mut page)? == loaded,
        "...and changes nothing",
    );
    page.evaluate("window.bento.undo();true")?;
    thread::sleep(Duration::from_millis(250));
    check(
        &mut results,
        doc(&mut page)? == before_load,
        "...and records no undo step: one undo takes back the load itself",
    );
    page.evaluate("window.bento.redo();true")?;
    thread::sleep(Duration::from_millis(250));

    // 7. ⌘-click stands down while the motion-path editor is open.
    page.evaluate("(()=>{const d=JSON.parse(JSON.stringify(window.bento.doc));d.slides[0].elements.find(e=>e.id==='a').fx={loop:{type:'motion-path',path:'M0,0 L300,0',duration:6}};window.bento.loadDoc(JSON.stringify(d));return true})()")?;
    thread::sleep(Duration::from_millis(400));
    click_at(&mut page, a.0, a.1, "left", &[])?;
    let tabs = page
        .evaluate("document.querySelectorAll('.ed-props .ed-tabs button').length")?
        .as_u64()
        .unwrap_or(0);
    for i in 0..tabs {
        let visible = page.evaluate("[...document.querySelectorAll('button')].some(b=>b.textContent.includes('Edit path on canvas')&&b.getBoundingClientRect().width)")?;
        if visible == true {
            break;
        }
        page.evaluate(&format!(
            "document.querySelectorAll('.ed-props .ed-tabs button')[{i}]?.click();true"
        ))?;
        thread::sleep(Duration::from_millis(150));
    }
    let edit_path = page.evaluate("(()=>{const b=[...document.querySelectorAll('button')].find(b=>b.textContent.includes('Edit path on canvas'));if(!b)return false;b.click();return true})()")?;
    check(
        &mut results,
        edit_path == true,
        "Edit path on canvas button exists",
    );
    thread::sleep(Duration::from_millis(250));
    check(
        &mut results,
        page.evaluate("document.querySelectorAll('.ed-pathedit').length")? == 1,
        "precondition: the motion-path editor is open",
    );
    click_at(&mut page, b.0, b.1, "left", &[mod_key])?;
    check(
        &mut results,
        selected(&mut page)? == "a",
        format!(
            "⌘-click on another element leaves the selection alone while editing the path ({})",
            selected(&mut page)?
        ),
    );

    let errs = exceptions(&mut page);
    eq(&mut results, json!(errs), json!([]), "no page errors");
    page.command("Page.close", json!({}))?;

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let total = results.len();
    if machine {
        println!(
            "{}",
            json!({"command":"test-slides-pick-layer-browser","passed":passed,"checks":total,"failures":total-passed})
        );
    }
    println!("\n{passed}/{total} checks passed");
    if passed != total {
        return Err(invalid(format!("{} checks failed", total - passed)));
    }
    Ok(())
}
