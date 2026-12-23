// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides inspector colour/section/scrub rig.
//! Theme-linked alpha, optional sections, paint rows, arrows/lines/paths,
//! accessible names and CSS rulings are driven over CDP with real input.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path, thread, time::Duration};

const SOURCE: &str = "scripts/test-slides-inspector-fixes-browser.mjs";
const PIN: &str = "6a68982ea1700fb4a6d5876b89649661a2f29941bd71289bfff0c5e95b003ecb";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
const BOOT: &str = "!!window.bento?.doc && !!document.querySelector('.ed-props .ed-tabs')";
const INIT: &str = "try{localStorage.setItem('bento-slideshow-started','1')}catch{};Element.prototype.requestPointerLock=function(){return Promise.reject(new Error('rig: pointer lock refused'))}";
const PNG: &str = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";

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
            "slides inspector fixes original source changed; review its complete body before updating the pin",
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

fn eq(
    results: &mut Vec<(bool, String)>,
    got: impl Into<Value>,
    want: impl Into<Value>,
    message: impl Into<String>,
) {
    let got = got.into();
    let want = want.into();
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

#[allow(clippy::too_many_arguments)]
fn mouse(
    page: &mut Page,
    kind: &str,
    x: f64,
    y: f64,
    button: &str,
    buttons: i32,
    clicks: i32,
) -> io::Result<()> {
    page.command(
        "Input.dispatchMouseEvent",
        json!({
            "type":kind,"x":x,"y":y,"modifiers":0,"button":button,"buttons":buttons,
            "clickCount":clicks,"pointerType":"mouse"
        }),
    )?;
    Ok(())
}

fn key(page: &mut Page, name: &str, code: &str, number: u32) -> io::Result<()> {
    for kind in ["keyDown", "keyUp"] {
        let mut params = json!({
            "type":kind,"key":name,"code":code,"windowsVirtualKeyCode":number,
            "nativeVirtualKeyCode":number,"modifiers":0
        });
        if kind == "keyDown" && name == "Enter" {
            params["text"] = json!("\r");
            params["unmodifiedText"] = json!("\r");
        }
        page.command("Input.dispatchKeyEvent", params)?;
    }
    thread::sleep(Duration::from_millis(100));
    Ok(())
}

fn click_expr(page: &mut Page, expression: &str) -> io::Result<()> {
    let point = page.evaluate(&format!(
        "(()=>{{const e={};if(!e)return null;e.scrollIntoView({{block:'center',inline:'nearest'}});const r=e.getBoundingClientRect();if(!r.width||!r.height)return null;return {{x:r.x+r.width/2,y:r.y+r.height/2}}}})()",
        expression
    ))?;
    let (Some(x), Some(y)) = (point["x"].as_f64(), point["y"].as_f64()) else {
        return Err(invalid(format!("missing element {expression}")));
    };
    mouse(page, "mouseMoved", x, y, "none", 0, 1)?;
    mouse(page, "mousePressed", x, y, "left", 1, 1)?;
    mouse(page, "mouseReleased", x, y, "left", 0, 1)?;
    thread::sleep(Duration::from_millis(150));
    Ok(())
}

fn click(page: &mut Page, selector: &str) -> io::Result<()> {
    click_expr(
        page,
        &format!("document.querySelector({})", json!(selector)),
    )
}

fn count(page: &mut Page, selector: &str) -> io::Result<u64> {
    Ok(page
        .evaluate(&format!(
            "document.querySelectorAll({}).length",
            json!(selector)
        ))?
        .as_u64()
        .unwrap_or(0))
}

fn el(page: &mut Page, id: &str) -> io::Result<Value> {
    page.evaluate(&format!(
        "(()=>{{const e=window.bento.doc.slides[0].elements.find(e=>e.id==={});return e?JSON.parse(JSON.stringify(e)):null}})()",
        json!(id)
    ))
}

fn select(page: &mut Page, id: &str) -> io::Result<()> {
    page.evaluate(&format!(
        "document.querySelector('.ed-layer[data-id={}]')?.click();true",
        json!(id)
    ))?;
    thread::sleep(Duration::from_millis(200));
    Ok(())
}

fn body(key: &str) -> String {
    format!(
        ".ed-props .ed-section[data-key={}] + .ed-section-body",
        json!(key)
    )
}

fn undo(page: &mut Page) -> io::Result<()> {
    page.evaluate("window.bento.undo();true")?;
    thread::sleep(Duration::from_millis(180));
    Ok(())
}

fn fill_expr(page: &mut Page, expression: &str, text: &str, enter: bool) -> io::Result<()> {
    let focused = page.evaluate(&format!(
        "(()=>{{const e={};if(!e)return false;e.scrollIntoView({{block:'center',inline:'nearest'}});e.focus();e.select?.();return true}})()",
        expression
    ))? == true;
    if !focused {
        return Err(invalid(format!("missing input {expression}")));
    }
    page.command(
        "Input.dispatchKeyEvent",
        json!({
            "type":"rawKeyDown","key":"a","code":"KeyA","windowsVirtualKeyCode":65,
            "nativeVirtualKeyCode":65,"modifiers":2
        }),
    )?;
    page.command(
        "Input.dispatchKeyEvent",
        json!({
            "type":"keyUp","key":"a","code":"KeyA","windowsVirtualKeyCode":65,
            "nativeVirtualKeyCode":65,"modifiers":0
        }),
    )?;
    page.command("Input.insertText", json!({"text":text}))?;
    if enter {
        key(page, "Enter", "Enter", 13)?;
    }
    page.evaluate("document.activeElement?.blur();true")?;
    thread::sleep(Duration::from_millis(200));
    Ok(())
}

fn type_hex(page: &mut Page, scope: &str, hex: &str) -> io::Result<()> {
    fill_expr(
        page,
        &format!(
            "document.querySelector({} + ' .ed-color-hex')",
            json!(scope)
        ),
        hex,
        true,
    )
}

fn pick_theme(page: &mut Page, scope: &str, name: &str) -> io::Result<()> {
    let opened = page.evaluate(&format!(
        "(()=>{{const b=document.querySelector({});if(!b)return false;const head=b.previousElementSibling;const cat=head?.classList.contains('ed-section')?head.querySelector('.ed-sec-cat'):null;(cat??b.querySelector('button[aria-label=\"Colors & tokens\"]'))?.click();return true}})()",
        json!(scope)
    ))? == true;
    if !opened {
        return Err(invalid(format!("missing paint scope {scope}")));
    }
    click_expr(
        page,
        &format!(
            "[...document.querySelectorAll('.ed-tokpick-opt')].find(e=>e.textContent.includes({}))",
            json!(name)
        ),
    )?;
    thread::sleep(Duration::from_millis(120));
    Ok(())
}

fn label_box(page: &mut Page, expression: &str) -> io::Result<(f64, f64, f64)> {
    let point = page.evaluate(&format!(
        "(()=>{{const e={};if(!e)return null;e.scrollIntoView({{block:'center',inline:'nearest'}});const r=e.getBoundingClientRect();return {{x:r.x,y:r.y,w:r.width}}}})()",
        expression
    ))?;
    let (Some(x), Some(y), Some(w)) = (
        point["x"].as_f64(),
        point["y"].as_f64(),
        point["w"].as_f64(),
    ) else {
        return Err(invalid(format!("missing label {expression}")));
    };
    Ok((x, y, w))
}

fn drag_x(page: &mut Page, x0: f64, y: f64, x1: f64, steps: i32, release: bool) -> io::Result<()> {
    mouse(page, "mouseMoved", x0, y, "none", 0, 1)?;
    mouse(page, "mousePressed", x0, y, "left", 1, 1)?;
    for i in 1..=steps {
        let x = x0 + (x1 - x0) * (i as f64) / (steps as f64);
        mouse(page, "mouseMoved", x, y, "none", 1, 1)?;
    }
    if release {
        mouse(page, "mouseReleased", x1, y, "left", 0, 1)?;
    }
    thread::sleep(Duration::from_millis(200));
    Ok(())
}

pub fn handles(command: &str) -> bool {
    command == "test-slides-inspector-fixes-browser"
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
        json!({"source":INIT}),
    )?;
    page.set_mock_routes(vec![
        ("http://".into(), 200, "image/png".into(), Vec::new()),
        ("https://".into(), 200, "image/png".into(), Vec::new()),
    ])?;
    page.command("Page.navigate", json!({"url":url}))?;
    page.wait(BOOT)?;
    let mut results = Vec::new();
    let load = format!(
        "(()=>{{const d=JSON.parse(JSON.stringify(window.bento.doc));d.theme.accent='#F7A600';d.slides=[{{id:'s1',background:'#ffffff',elements:[
          {{id:'t',type:'text',x:40,y:40,w:300,h:80,html:'Hello',fontSize:32,color:'#1E2A3A'}},
          {{id:'r',type:'shape',shape:'rect',x:400,y:40,w:120,h:80,fill:'rgba(255, 0, 0, 0.5)',stroke:'transparent',strokeWidth:0}},
          {{id:'z',type:'shape',shape:'rect',x:560,y:40,w:120,h:80,fill:'rgba(255, 0, 0, 0)',stroke:'#000000',strokeWidth:2}},
          {{id:'ar',type:'shape',shape:'arrow',x:40,y:200,w:200,h:80,fill:'#ff0000',stroke:'#000000',strokeWidth:3}},
          {{id:'ln',type:'shape',shape:'line',x:300,y:200,w:200,h:4,fill:'#333333',stroke:'transparent',strokeWidth:2}},
          {{id:'pa',type:'shape',shape:'path',x:560,y:200,w:200,h:100,d:'M0 0 C50 100 150 0 200 100',pathBox:[0,0,200,100],fill:'none',stroke:'#0000ff',strokeWidth:3}},
          {{id:'im',type:'image',x:800,y:40,w:100,h:100,src:{},fit:'contain',radius:0}}
        ].map(e=>({{rotation:0,opacity:1,...e}}))}}];window.bento.loadDoc(JSON.stringify(d));return true}})()",
        json!(PNG)
    );
    page.evaluate(&load)?;
    thread::sleep(Duration::from_millis(300));

    // 1a. alpha on a linked colour survives a theme edit
    select(&mut page, "t")?;
    pick_theme(&mut page, &body("Fill"), "Accent 1")?;
    let t = el(&mut page, "t")?;
    eq(
        &mut results,
        t["themeRefs"]["color"].clone(),
        json!("accent1"),
        format!("the text colour is linked to Accent 1 ({})", t["themeRefs"]),
    );
    fill_expr(
        &mut page,
        &format!(
            "document.querySelector({} + ' .ed-color-alpha input')",
            json!(body("Fill"))
        ),
        "50",
        true,
    )?;
    let t = el(&mut page, "t")?;
    eq(
        &mut results,
        t["color"].clone(),
        json!("rgba(247, 166, 0, 0.5)"),
        "50% keeps the link's derived colour",
    );
    eq(
        &mut results,
        t["themeRefs"]["color"].clone(),
        json!("accent1 /a"),
        "50% keeps the link's /a mark",
    );
    key(&mut page, "Escape", "Escape", 27)?;
    page.evaluate("document.activeElement?.blur();true")?;
    click(&mut page, ".ed-side-tabs [data-view=\"tokens\"]")?;
    eq(
        &mut results,
        count(
            &mut page,
            ".ed-side-tokens .ed-token-builtin[data-slot=\"accent1\"]",
        )?,
        1,
        "the Tokens view has its Accent 1 row",
    );
    click(
        &mut page,
        ".ed-side-tokens .ed-token-builtin[data-slot=\"accent1\"] .ed-token-value",
    )?;
    fill_expr(&mut page, "document.querySelector('.ed-side-tokens .ed-token-builtin[data-slot=\"accent1\"] input.ed-edit-field')", "123456", true)?;
    click(&mut page, ".ed-side-tabs [data-view=\"layers\"]")?;
    let accent = page.evaluate("window.bento.doc.theme.accent.toLowerCase()")?;
    eq(
        &mut results,
        accent,
        json!("#123456"),
        "editing it changed Accent 1",
    );
    let t = el(&mut page, "t")?;
    eq(
        &mut results,
        t["color"].clone(),
        json!("rgba(18, 52, 86, 0.5)"),
        "the linked text colour re-derives with its 50% kept",
    );

    // 1b. a theme pick onto a 50% fill keeps the 50%
    select(&mut page, "r")?;
    pick_theme(&mut page, &body("Fill"), "Accent 1")?;
    let r = el(&mut page, "r")?;
    eq(
        &mut results,
        r["fill"].clone(),
        json!("rgba(18, 52, 86, 0.5)"),
        "picking a theme colour keeps the field's 50%",
    );
    eq(
        &mut results,
        r["themeRefs"]["fill"].clone(),
        json!("accent1 /a"),
        "and keeps its theme link",
    );

    // 5. one undo step per typed colour, linked or not; 0% stays 0%
    let picked = page.evaluate(&format!(
        "(()=>{{const c=document.querySelector({} + ' input[type=color]');if(!c)return false;c.focus();c.value='#00ff00';c.dispatchEvent(new Event('input'));c.dispatchEvent(new Event('change'));c.blur();return true}})()",
        json!(body("Fill"))
    ))? == true;
    let r = el(&mut page, "r")?;
    check(
        &mut results,
        picked && r["fill"] == "rgba(0, 255, 0, 0.5)" && r["themeRefs"].is_null(),
        "picking a colour on a linked fill writes it and detaches",
    );
    undo(&mut page)?;
    let r = el(&mut page, "r")?;
    eq(
        &mut results,
        r["fill"].clone(),
        json!("rgba(18, 52, 86, 0.5)"),
        "ONE undo restores colour and link together",
    );
    eq(
        &mut results,
        r["themeRefs"]["fill"].clone(),
        json!("accent1 /a"),
        "...including the theme link",
    );
    select(&mut page, "z")?;
    type_hex(&mut page, &body("Fill"), "00ff00")?;
    let z = el(&mut page, "z")?;
    eq(
        &mut results,
        z["fill"].clone(),
        json!("rgba(0, 255, 0, 0)"),
        "a 0% fill stays 0% when its hue is typed",
    );
    undo(&mut page)?;
    let z = el(&mut page, "z")?;
    eq(
        &mut results,
        z["fill"].clone(),
        json!("rgba(255, 0, 0, 0)"),
        "and one undo puts it back",
    );

    // 3. an optional section with nothing in it reads as open and cannot be folded
    select(&mut page, "r")?;
    click(&mut page, ".ed-props .ed-section[data-key=\"Shadow\"]")?;
    let flat = page.evaluate("(()=>{const h=document.querySelector('.ed-props .ed-section[data-key=\"Shadow\"]');return !h.classList.contains('closed')&&h.classList.contains('ed-sec-flat')})()")? == true;
    check(
        &mut results,
        flat,
        "the empty Shadow section stays open when clicked",
    );
    click(
        &mut page,
        ".ed-props .ed-section[data-key=\"Shadow\"] .ed-sec-act:not(.ed-sec-cat)",
    )?;
    check(
        &mut results,
        !el(&mut page, "r")?["shadow"].is_null(),
        "the + added a shadow",
    );
    check(
        &mut results,
        count(&mut page, &format!("{} .ed-shadow-tiles", body("Shadow")))? > 0,
        "and its section opened to show it",
    );

    // 8a. a scrub held at a limit is no undo step
    let op_expr = "document.querySelector('.ed-props .ed-layer-block .ed-mini:has(input[aria-label=\"Opacity\"]) span')";
    let (x, y, _) = label_box(&mut page, op_expr)?;
    drag_x(&mut page, x + 3.0, y + 5.0, x + 80.0, 5, true)?;
    eq(
        &mut results,
        el(&mut page, "r")?["opacity"].clone(),
        json!(1),
        "opacity held at 100%",
    );
    undo(&mut page)?;
    check(
        &mut results,
        el(&mut page, "r")?["shadow"].is_null(),
        "a scrub that changed nothing left no undo step (one undo removes the shadow)",
    );

    // 8b. pointercancel ends the scrub like a release
    select(&mut page, "r")?;
    let (x2, y2, _) = label_box(&mut page, op_expr)?;
    drag_x(&mut page, x2 + 3.0, y2 + 5.0, x2 - 40.0, 5, false)?;
    page.evaluate("window.dispatchEvent(new PointerEvent('pointercancel',{bubbles:true}));true")?;
    thread::sleep(Duration::from_millis(200));
    check(
        &mut results,
        page.evaluate("!document.body.classList.contains('ed-scrubbing')")? == true,
        "pointercancel takes the scrub cursor off",
    );
    let scrubbed = el(&mut page, "r")?["opacity"].clone();
    check(
        &mut results,
        scrubbed.as_f64().unwrap_or(1.0) < 1.0,
        format!("the cancelled drag moved the value ({scrubbed})"),
    );
    fill_expr(&mut page, "(()=>{const m=[...document.querySelectorAll('.ed-props .ed-mini')].find(m=>m.firstElementChild?.textContent==='X');return m?.querySelector('input')})()", "77", true)?;
    undo(&mut page)?;
    mouse(
        &mut page,
        "mouseReleased",
        x2 - 40.0,
        y2 + 5.0,
        "left",
        0,
        1,
    )?;
    let after = el(&mut page, "r")?;
    check(
        &mut results,
        after["x"] == 400 && after["opacity"] == scrubbed,
        format!(
            "the next edit is its own undo step — the burst closed on cancel (x {}, opacity {})",
            after["x"], after["opacity"]
        ),
    );

    // 4. arrows, lines, open paths
    select(&mut page, "ar")?;
    eq(
        &mut results,
        count(&mut page, &format!("{} .ed-paint-remove", body("Stroke")))?,
        1,
        "an arrow's stroke row has its − (it is a closed polygon)",
    );
    eq(
        &mut results,
        count(&mut page, ".ed-props .ed-section[data-key=\"Fill\"]")?,
        1,
        "an arrow keeps its Fill",
    );
    select(&mut page, "ln")?;
    eq(
        &mut results,
        count(&mut page, ".ed-props .ed-section[data-key=\"Fill\"]")?,
        0,
        "a line shows no Fill section",
    );
    eq(
        &mut results,
        count(&mut page, &format!("{} .ed-paint-remove", body("Stroke")))?,
        0,
        "a line's stroke cannot be removed (no − on its row)",
    );
    type_hex(&mut page, &body("Stroke"), "ff00ff")?;
    let ln = el(&mut page, "ln")?;
    eq(
        &mut results,
        ln["fill"].clone(),
        json!("#ff00ff"),
        "a line's Stroke colour is the fill it is drawn with",
    );
    eq(
        &mut results,
        ln["stroke"].clone(),
        json!("transparent"),
        "and its stroke stays transparent",
    );
    let drawn = page.evaluate("document.querySelector('.ed-stage-scale [data-el-id=\"ln\"] line')?.getAttribute('stroke')")?;
    eq(
        &mut results,
        drawn,
        json!("#ff00ff"),
        "and the canvas draws the line in it",
    );
    select(&mut page, "pa")?;
    eq(
        &mut results,
        count(&mut page, &format!("{} .ed-paint-remove", body("Stroke")))?,
        0,
        "an open path's stroke cannot be removed (no − on its row)",
    );
    type_hex(&mut page, &body("Stroke"), "00ffff")?;
    let pa = el(&mut page, "pa")?;
    eq(
        &mut results,
        pa["stroke"].clone(),
        json!("#00ffff"),
        "an open path's Stroke colour is its stroke",
    );

    // 2. a state line is not folded behind '?'
    select(&mut page, "im")?;
    let st = page.evaluate("[...document.querySelectorAll('.ed-props p.ed-hint')].filter(x=>/Embedded/.test(x.textContent)).map(x=>getComputedStyle(x).display)")?;
    check(
        &mut results,
        st.as_array()
            .is_some_and(|a| a.len() == 1 && a[0] != "none"),
        format!("the image's \"Embedded\" state shows without opening help ({st})"),
    );

    // 6. caption click on a colour row
    key(&mut page, "Escape", "Escape", 27)?;
    page.evaluate("window.__clk=0;document.querySelectorAll('.ed-props input[type=color]').forEach(i=>i.addEventListener('click',()=>window.__clk++));true")?;
    click_expr(&mut page, "[...document.querySelectorAll('.ed-props .ed-row > span')].find(x=>x.textContent==='Background')")?;
    eq(
        &mut results,
        page.evaluate("window.__clk")?,
        json!(0),
        "a click on \"Background\" does not open the colour picker",
    );
    let group = page.evaluate("(()=>{const s=[...document.querySelectorAll('.ed-props .ed-row > span')].find(x=>x.textContent==='Background');const r=s?.parentElement;return r?.tagName==='DIV'&&r.getAttribute('aria-labelledby')===s.id})()")? == true;
    check(
        &mut results,
        group,
        "the colour row is a group named by its caption",
    );

    // 7. names and keyboard
    select(&mut page, "t")?;
    let names = page.evaluate("({op:document.querySelector('.ed-props .ed-mini[title=\"Opacity\"] input')?.getAttribute('aria-label'),size:document.querySelector('.ed-props .ed-mini[title=\"Size (pt)\"] input')?.getAttribute('aria-label'),x:[...document.querySelectorAll('.ed-props .ed-mini')].find(m=>m.firstElementChild?.textContent==='X')?.querySelector('input')?.getAttribute('aria-label')})")?;
    check(
        &mut results,
        names["op"] == "Opacity" && names["size"] == "Size (pt)" && names["x"] == "X",
        format!("numeric fields are named by what they set ({names})"),
    );
    eq(
        &mut results,
        count(
            &mut page,
            ".ed-props .ed-seg[aria-label=\"Align\"] [tabindex=\"0\"]",
        )?,
        1,
        "a segmented control is one tab stop",
    );
    let before = el(&mut page, "t")?["align"].clone();
    page.evaluate("document.querySelector('.ed-props .ed-seg[aria-label=\"Align\"] [tabindex=\"0\"]').focus();true")?;
    key(&mut page, "ArrowRight", "ArrowRight", 39)?;
    let t = el(&mut page, "t")?;
    check(
        &mut results,
        t["align"] != before && t["x"] == 40,
        format!(
            "ArrowRight chooses the next option, and does not nudge the element ({before} → {})",
            t["align"]
        ),
    );
    check(&mut results, page.evaluate("document.activeElement?.getAttribute('role')==='radio'&&document.activeElement.getAttribute('aria-checked')==='true'")? == true, "focus stays on the chosen option across the rebuild");
    page.evaluate("document.querySelector('.ed-props .ed-tabs [role=tab]').focus();true")?;
    key(&mut page, "ArrowRight", "ArrowRight", 39)?;
    eq(
        &mut results,
        page.evaluate("document.querySelector('.ed-props').dataset.tab")?,
        json!("animate"),
        "ArrowRight on the tabs moves to Animate",
    );
    key(&mut page, "ArrowLeft", "ArrowLeft", 37)?;
    eq(
        &mut results,
        page.evaluate("document.querySelector('.ed-props').dataset.tab")?,
        json!("format"),
        "ArrowLeft moves back to Format",
    );

    // CSS rulings
    select(&mut page, "r")?;
    if el(&mut page, "r")?["shadow"].is_null() {
        click(
            &mut page,
            ".ed-props .ed-section[data-key=\"Shadow\"] .ed-sec-act:not(.ed-sec-cat)",
        )?;
    }
    let tile = "document.querySelectorAll('.ed-props .ed-shadow-tile')[1]";
    let point = page.evaluate(&format!("(()=>{{const e={};if(!e)return null;e.scrollIntoView({{block:'center',inline:'nearest'}});const r=e.getBoundingClientRect();return {{x:r.x+r.width/2,y:r.y+r.height/2}}}})()", tile))?;
    if let (Some(x), Some(y)) = (point["x"].as_f64(), point["y"].as_f64()) {
        mouse(&mut page, "mouseMoved", x, y, "none", 0, 1)?;
        thread::sleep(Duration::from_millis(120));
    }
    let tile_bg = page.evaluate(&format!("getComputedStyle({}).backgroundImage", tile))?;
    check(
        &mut results,
        tile_bg.as_str().unwrap_or("").contains("gradient"),
        "a hovered shadow tile keeps its grey preview patch",
    );
    let rtl = page.evaluate("(()=>{document.documentElement.dir='rtl';const m=[...document.querySelectorAll('.ed-props .ed-mini')].find(x=>x.firstElementChild?.textContent==='X');const s=m.querySelector('span').getBoundingClientRect(),i=m.querySelector('input'),r=i.getBoundingClientRect(),cs=getComputedStyle(i);const out={labelRight:Math.round(r.right-s.right),padR:parseFloat(cs.paddingRight),padL:parseFloat(cs.paddingLeft),labelW:s.width};document.documentElement.dir='ltr';return out})()")?;
    check(&mut results, rtl["labelRight"].as_f64().unwrap_or(99.0) < 12.0
        && rtl["padR"].as_f64().unwrap_or(0.0) > rtl["labelW"].as_f64().unwrap_or(0.0) + rtl["labelRight"].as_f64().unwrap_or(0.0)
        && rtl["padL"].as_f64().unwrap_or(99.0) < 8.0,
        format!("RTL: the in-field label sits right and the value is padded past it on the right ({rtl})"));
    let tok = page.evaluate("(()=>{const read=th=>{document.documentElement.dataset.theme=th;const c=getComputedStyle(document.documentElement);return{edge:c.getPropertyValue('--tip-edge').trim(),label:c.getPropertyValue('--blue-label').trim(),surface:c.getPropertyValue('--surface').trim()}};const was=document.documentElement.dataset.theme;const r={light:read('light'),dark:read('dark')};document.documentElement.dataset.theme=was;return r})()")?;
    check(
        &mut results,
        tok["dark"]["edge"] != "transparent" && tok["dark"]["edge"] != "",
        format!(
            "the tooltip has an edge on the dark chrome ({})",
            tok["dark"]["edge"]
        ),
    );
    let lum = |hex: &str| -> f64 {
        let vals: Vec<f64> = [1, 3, 5]
            .iter()
            .filter_map(|&i| {
                hex.get(i..i + 2)
                    .and_then(|s| u8::from_str_radix(s, 16).ok())
            })
            .map(|v| {
                let c = v as f64 / 255.0;
                if c <= 0.03928 {
                    c / 12.92
                } else {
                    ((c + 0.055) / 1.055).powf(2.4)
                }
            })
            .collect();
        if vals.len() != 3 {
            return 0.0;
        }
        0.2126 * vals[0] + 0.7152 * vals[1] + 0.0722 * vals[2]
    };
    let ratio = |a: &str, b: &str| -> f64 {
        let mut v = [lum(a), lum(b)];
        v.sort_by(|x, y| y.partial_cmp(x).unwrap_or(std::cmp::Ordering::Equal));
        (v[0] + 0.05) / (v[1] + 0.05)
    };
    let lr = ratio(
        tok["light"]["label"].as_str().unwrap_or(""),
        tok["light"]["surface"].as_str().unwrap_or(""),
    );
    check(
        &mut results,
        lr >= 4.5,
        format!(
            "light measure labels: white on {} is {lr:.2}:1 (≥ 4.5)",
            tok["light"]["label"]
        ),
    );

    let errs = exceptions(&mut page);
    let note = if errs.is_empty() {
        String::new()
    } else {
        format!(": {}", errs.join(" | "))
    };
    check(
        &mut results,
        errs.is_empty(),
        format!("no page errors{note}"),
    );
    page.command("Page.close", json!({}))?;

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let total = results.len();
    if machine {
        println!(
            "{}",
            json!({"command":"test-slides-inspector-fixes-browser","passed":passed,"checks":total,"failures":total-passed})
        );
    }
    println!("\n{passed}/{total} checks passed");
    if passed != total {
        return Err(invalid(format!("{} checks failed", total - passed)));
    }
    Ok(())
}
