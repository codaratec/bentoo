// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides numeric-inspector scrub rig.
//! Spinbutton arithmetic, arrow stepping, pointer-lock scrub, limits and
//! Mixed multi-selection edits are driven over CDP using real pointer input.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path, thread, time::Duration};

const SOURCE: &str = "scripts/test-slides-inspector-scrub-browser.mjs";
const PIN: &str = "deef4030d21a922ccca317c1e55314ee9378427f206331079af2aa190c27bfdd";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
const BOOT: &str = "!!window.bento?.doc && !!document.querySelector('.ed-props .ed-tabs')";
const REFUSE_LOCK: &str = "Element.prototype.requestPointerLock=function(){return Promise.reject(new Error('rig: pointer lock refused'))}";
const ELS: &str = r#"[
  {id:'a',type:'shape',shape:'rect',x:100,y:100,w:200,h:100,fill:'#ff0000',stroke:'transparent',strokeWidth:0,radius:0,rotation:0,opacity:1},
  {id:'b',type:'shape',shape:'rect',x:400,y:100,w:200,h:100,fill:'#00ff00',stroke:'transparent',strokeWidth:0,radius:0,rotation:0,opacity:1}
]"#;
const FIELD: &str = r#"(label)=>[...document.querySelectorAll('.ed-props .ed-layer-block .ed-mini')].find(m=>m.querySelector(':scope > span')?.textContent===label)"#;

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
            "slides inspector scrub original source changed; review its complete body before updating the pin",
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

fn errors(page: &mut Page) -> Vec<String> {
    page.take_events()
        .into_iter()
        .filter(|event| event["method"] == "Runtime.exceptionThrown")
        .map(|event| event["params"]["exceptionDetails"].to_string())
        .collect()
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

fn drag(page: &mut Page, x0: f64, y: f64, x1: f64, steps: i32) -> io::Result<()> {
    mouse(page, "mouseMoved", x0, y, "none", 0, 1, 0)?;
    mouse(page, "mousePressed", x0, y, "left", 1, 1, 0)?;
    for i in 1..=steps {
        let x = x0 + (x1 - x0) * (i as f64) / (steps as f64);
        mouse(page, "mouseMoved", x, y, "none", 1, 1, 0)?;
    }
    thread::sleep(Duration::from_millis(60));
    mouse(page, "mouseReleased", x1, y, "left", 0, 1, 0)?;
    thread::sleep(Duration::from_millis(200));
    Ok(())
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

fn select(page: &mut Page, id: &str, add: bool) -> io::Result<()> {
    page.evaluate(&format!(
        "document.querySelector('.ed-layer[data-id=\"{id}\"]')?.dispatchEvent(new MouseEvent('click',{{bubbles:true,shiftKey:{add}}}));true"
    ))?;
    thread::sleep(Duration::from_millis(200));
    Ok(())
}

fn field_point(page: &mut Page, label: &str, child: &str) -> io::Result<(f64, f64)> {
    let point = page.evaluate(&format!(
        "(()=>{{const m=({FIELD})({label});const e=m?.querySelector({child});if(!e)return null;e.scrollIntoView({{block:'center',inline:'nearest'}});const r=e.getBoundingClientRect();return {{x:r.x,y:r.y,w:r.width,h:r.height}}}})()",
        label = json!(label),
        child = json!(child)
    ))?;
    let (Some(x), Some(y)) = (point["x"].as_f64(), point["y"].as_f64()) else {
        return Err(invalid(format!("missing field {label} {child}")));
    };
    Ok((x, y))
}

fn field_input(page: &mut Page, label: &str) -> io::Result<Value> {
    page.evaluate(&format!(
        "(()=>{{const m=({FIELD})({label});const i=m?.querySelector('input');if(!i)return null;return {{type:i.type,mode:i.inputMode,role:i.getAttribute('role'),num:i.classList.contains('ed-num'),value:i.value,placeholder:i.placeholder,aria:i.getAttribute('aria-valuenow')}}}})()",
        label = json!(label)
    ))
}

fn type_field(page: &mut Page, label: &str, text: &str) -> io::Result<()> {
    let escaped = serde_json::to_string(text)?;
    page.evaluate(&format!(
        "(()=>{{const i=({FIELD})({label})?.querySelector('input');if(!i)return false;i.focus();i.value={text};i.dispatchEvent(new Event('input',{{bubbles:true}}));i.dispatchEvent(new Event('change',{{bubbles:true}}));i.blur();return true}})()",
        label = json!(label),
        text = escaped
    ))?;
    thread::sleep(Duration::from_millis(200));
    Ok(())
}

fn undo(page: &mut Page) -> io::Result<()> {
    page.evaluate("window.bento.undo();true")?;
    thread::sleep(Duration::from_millis(200));
    Ok(())
}

fn el(page: &mut Page, id: &str) -> io::Result<Value> {
    page.evaluate(&format!(
        "JSON.parse(JSON.stringify(window.bento.doc.slides[0].elements.find(e=>e.id==={})))",
        json!(id)
    ))
}

fn install_lock_stub(page: &mut Page) -> io::Result<()> {
    page.evaluate(
        r#"(()=>{
          window.__lock={asked:0,held:false};
          const orig=Element.prototype.requestPointerLock;
          Element.prototype.requestPointerLock=function(...a){window.__lock.asked++;return orig.apply(this,a)};
          document.addEventListener('pointerlockchange',()=>{if(document.pointerLockElement)window.__lock.held=true});
          return true
        })()"#,
    )?;
    Ok(())
}

fn locked_drag(page: &mut Page, end: &str) -> io::Result<Value> {
    page.evaluate(&format!(
        r#"(()=>{{
          const end={end};
          const handle=({FIELD})('X').querySelector(':scope > span');
          const r=handle.getBoundingClientRect(),x0=r.left+3,y=r.top+5;
          const ev=(type,init)=>new PointerEvent(type,{{bubbles:true,button:0,pointerId:1,isPrimary:true,clientY:y,...init}});
          handle.dispatchEvent(ev('pointerdown',{{clientX:x0}}));
          window.dispatchEvent(ev('pointermove',{{clientX:x0+7,movementX:7}}));
          const heldAfterAsk=document.pointerLockElement===handle;
          const edge=innerWidth-1;
          for(let i=0;i<40;i++)window.dispatchEvent(ev('pointermove',{{clientX:i?edge:x0+7,movementX:10}}));
          const during=handle.parentElement.querySelector('input').value;
          window.dispatchEvent(ev(end,{{clientX:edge}}));
          return {{heldAfterAsk,during,after:document.pointerLockElement,exits:window.__stub.exits}}
        }})()"#,
        end = json!(end)
    ))
}

pub fn handles(command: &str) -> bool {
    command == "test-slides-inspector-scrub-browser"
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
        json!({"source":format!("try{{localStorage.setItem('bento-slideshow-started','1')}}catch{{}};{REFUSE_LOCK}")}),
    )?;
    page.set_mock_routes(vec![
        ("http://".into(), 200, "image/png".into(), Vec::new()),
        ("https://".into(), 200, "image/png".into(), Vec::new()),
    ])?;
    page.command("Page.navigate", json!({"url":url}))?;
    page.wait(BOOT)?;
    page.evaluate(&format!(
        "(()=>{{const d=JSON.parse(JSON.stringify(window.bento.doc));d.slides=[{{id:'s1',background:'#ffffff',elements:{ELS}}}];window.bento.loadDoc(JSON.stringify(d));return true}})()"
    ))?;
    thread::sleep(Duration::from_millis(300));

    println!("\n1. arithmetic and arrows");
    select(&mut page, "a", false)?;
    let xi = field_input(&mut page, "X")?;
    check(
        &mut results,
        xi["type"] == "text"
            && xi["mode"] == "decimal"
            && xi["role"] == "spinbutton"
            && xi["num"] == true,
        "X is a spinbutton text field (it takes arithmetic)",
    );
    check(
        &mut results,
        xi["aria"] == "100",
        "it carries aria-valuenow",
    );
    type_field(&mut page, "X", "360/2")?;
    check(
        &mut results,
        el(&mut page, "a")?["x"] == 180,
        "360/2 sets 180",
    );
    type_field(&mut page, "X", "+24")?;
    check(&mut results, el(&mut page, "a")?["x"] == 204, "+24 adds");
    type_field(&mut page, "W", "*2")?;
    check(
        &mut results,
        el(&mut page, "a")?["w"] == 400,
        "*2 doubles W",
    );
    type_field(&mut page, "X", "alert(1)")?;
    check(
        &mut results,
        el(&mut page, "a")?["x"] == 204 && field_input(&mut page, "X")?["value"] == "204",
        "junk restores the value and edits nothing",
    );
    undo(&mut page)?;
    let a = el(&mut page, "a")?;
    check(
        &mut results,
        a["w"] == 200 && a["x"] == 204,
        "one undo takes back only the *2",
    );
    let (ix, iy) = field_point(&mut page, "X", "input")?;
    mouse(
        &mut page,
        "mousePressed",
        ix + 4.0,
        iy + 6.0,
        "left",
        1,
        1,
        0,
    )?;
    mouse(
        &mut page,
        "mouseReleased",
        ix + 4.0,
        iy + 6.0,
        "left",
        0,
        1,
        0,
    )?;
    key(&mut page, "ArrowUp", "ArrowUp", 38, 0)?;
    key(&mut page, "ArrowUp", "ArrowUp", 38, 8)?;
    thread::sleep(Duration::from_millis(150));
    page.evaluate("document.activeElement?.blur();true")?;
    thread::sleep(Duration::from_millis(150));
    check(
        &mut results,
        el(&mut page, "a")?["x"] == 215,
        "↑ steps 1, Shift+↑ steps 10",
    );
    check(
        &mut results,
        el(&mut page, "b")?["x"] == 400,
        "the arrows nudged the field, not the selection on the canvas",
    );
    for _ in 0..4 {
        undo(&mut page)?;
    }
    check(
        &mut results,
        el(&mut page, "a")?["x"] == 100,
        "four undos are the four edits",
    );

    println!("\n2. the locked scrub");
    select(&mut page, "a", false)?;
    install_lock_stub(&mut page)?;
    let (sx, sy) = field_point(&mut page, "X", "span")?;
    drag(&mut page, sx + 3.0, sy + 5.0, sx + 63.0, 6)?;
    let mid = page.evaluate("({...window.__lock,now:!!document.pointerLockElement})")?;
    check(
        &mut results,
        mid["asked"] == 1,
        format!(
            "past the dead zone the scrub asks once for the pointer lock ({})",
            mid["asked"]
        ),
    );
    println!(
        "  info  this browser {}",
        if mid["held"] == true {
            "GRANTED the lock: the drag ran on movementX"
        } else {
            "refused the lock: the drag ran on the visible pointer"
        }
    );
    check(
        &mut results,
        page.evaluate("!document.pointerLockElement")? == true,
        "the release lets the pointer go",
    );
    let scrubbed = el(&mut page, "a")?["x"].as_i64().unwrap_or(100);
    check(
        &mut results,
        mid["held"] == true || scrubbed > 100,
        format!("the drag moved X ({scrubbed})"),
    );
    if scrubbed != 100 {
        undo(&mut page)?;
        check(
            &mut results,
            el(&mut page, "a")?["x"] == 100,
            "the whole drag is one undo step",
        );
    }

    select(&mut page, "a", false)?;
    let (ox, oy) = field_point(&mut page, "%", "span")?;
    mouse(&mut page, "mouseMoved", ox + 3.0, oy + 5.0, "none", 0, 1, 0)?;
    mouse(
        &mut page,
        "mousePressed",
        ox + 3.0,
        oy + 5.0,
        "left",
        1,
        1,
        0,
    )?;
    for i in 1..=20 {
        let x = ox + 3.0 - 403.0 * (i as f64) / 20.0;
        mouse(&mut page, "mouseMoved", x, oy + 5.0, "none", 1, 1, 0)?;
    }
    thread::sleep(Duration::from_millis(50));
    let held = el(&mut page, "a")?["opacity"].as_f64().unwrap_or(-1.0);
    for i in 1..=2 {
        let x = ox - 400.0 + 5.0 * (i as f64);
        mouse(&mut page, "mouseMoved", x, oy + 5.0, "none", 1, 1, 0)?;
    }
    mouse(
        &mut page,
        "mouseReleased",
        ox - 390.0,
        oy + 5.0,
        "left",
        0,
        1,
        0,
    )?;
    thread::sleep(Duration::from_millis(250));
    check(
        &mut results,
        held == 0.0,
        format!("a scrub past the limit is held at 0% ({held})"),
    );
    let back = el(&mut page, "a")?["opacity"].as_f64().unwrap_or(-1.0);
    check(
        &mut results,
        back > 0.0 && back <= 0.06,
        format!("turning back moves it at once ({back})"),
    );
    undo(&mut page)?;

    println!("\n2b. the locked path, with the lock granted (stubbed)");
    page.evaluate(
        r#"(()=>{
          window.__stub={locked:null,exits:0};
          Element.prototype.requestPointerLock=function(){window.__stub.locked=this;return Promise.resolve()};
          Object.defineProperty(document,'pointerLockElement',{configurable:true,get:()=>window.__stub.locked});
          document.exitPointerLock=()=>{window.__stub.locked=null;window.__stub.exits++};
          return true
        })()"#,
    )?;
    select(&mut page, "a", false)?;
    let r1 = locked_drag(&mut page, "pointerup")?;
    thread::sleep(Duration::from_millis(250));
    check(
        &mut results,
        r1["heldAfterAsk"] == true,
        "past the dead zone the scrub holds the lock",
    );
    check(
        &mut results,
        el(&mut page, "a")?["x"] == 303,
        format!(
            "the value kept changing past the screen edge, on movementX alone ({}; {} mid-drag)",
            el(&mut page, "a")?["x"],
            r1["during"]
        ),
    );
    check(
        &mut results,
        r1["after"].is_null() && r1["exits"] == 1,
        "the release gives the lock back",
    );
    undo(&mut page)?;
    check(
        &mut results,
        el(&mut page, "a")?["x"] == 100,
        "the locked drag is one undo step",
    );
    select(&mut page, "a", false)?;
    let r2 = locked_drag(&mut page, "pointercancel")?;
    thread::sleep(Duration::from_millis(250));
    check(
        &mut results,
        r2["after"].is_null() && r2["exits"] == 2,
        "a pointercancel gives the lock back too",
    );
    check(
        &mut results,
        page.evaluate("!document.body.classList.contains('ed-scrubbing')")? == true,
        "and takes the scrub cursor off",
    );
    undo(&mut page)?;
    check(
        &mut results,
        el(&mut page, "a")?["x"] == 100,
        "the cancelled locked drag was one undo step as well",
    );

    println!("\n3. Mixed on a multi-selection");
    select(&mut page, "a", false)?;
    select(&mut page, "b", true)?;
    check(
        &mut results,
        page.evaluate("window.bento.selection.length")? == 2,
        "two elements selected",
    );
    let mx = field_input(&mut page, "X")?;
    check(
        &mut results,
        mx["value"] == "" && mx["placeholder"] == "Mixed",
        "different X values show Mixed",
    );
    check(
        &mut results,
        field_input(&mut page, "W")?["value"] == "200",
        "equal W values show the value",
    );
    let (msx, msy) = field_point(&mut page, "X", "span")?;
    drag(&mut page, msx + 3.0, msy + 5.0, msx + 23.0, 4)?;
    let a = el(&mut page, "a")?;
    let b = el(&mut page, "b")?;
    let delta = a["x"].as_i64().unwrap_or(100) - 100;
    check(
        &mut results,
        delta != 0 && b["x"].as_i64().unwrap_or(400) - 400 == delta,
        format!(
            "a scrub moves each by the same delta from its own X (a {}, b {})",
            a["x"], b["x"]
        ),
    );
    undo(&mut page)?;
    let a = el(&mut page, "a")?;
    let b = el(&mut page, "b")?;
    check(
        &mut results,
        a["x"] == 100 && b["x"] == 400,
        "one undo takes the whole scrub back from both",
    );
    select(&mut page, "a", false)?;
    select(&mut page, "b", true)?;
    type_field(&mut page, "X", "+10")?;
    let a = el(&mut page, "a")?;
    let b = el(&mut page, "b")?;
    check(
        &mut results,
        a["x"] == 110 && b["x"] == 410,
        format!("typed +10 adds to each ({}, {})", a["x"], b["x"]),
    );
    select(&mut page, "a", false)?;
    select(&mut page, "b", true)?;
    type_field(&mut page, "Y", "300")?;
    let a = el(&mut page, "a")?;
    let b = el(&mut page, "b")?;
    check(
        &mut results,
        a["y"] == 300 && b["y"] == 300,
        "a plain value sets them all",
    );
    undo(&mut page)?;
    let a = el(&mut page, "a")?;
    let b = el(&mut page, "b")?;
    check(
        &mut results,
        a["y"] == 100 && b["y"] == 100 && a["x"] == 110,
        "one undo step for the whole selection",
    );
    select(&mut page, "a", false)?;
    select(&mut page, "b", true)?;
    type_field(&mut page, "W", "+50")?;
    check(
        &mut results,
        el(&mut page, "a")?["w"] == 250 && el(&mut page, "b")?["w"] == 250,
        "equal values take a relative entry as an ordinary one",
    );
    let errs = errors(&mut page);
    eq(&mut results, json!(errs), json!([]), "no page error");
    page.command("Page.close", json!({}))?;

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let total = results.len();
    if machine {
        println!(
            "{}",
            json!({"command":"test-slides-inspector-scrub-browser","passed":passed,"checks":total,"failures":total-passed})
        );
    }
    println!("\n{passed}/{total} checks passed");
    if passed != total {
        return Err(invalid(format!("{} checks failed", total - passed)));
    }
    Ok(())
}
