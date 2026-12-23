// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides paint-layer and morph rig.
//! SVG rendering, manual-clock show tweens, editor preview scrubbing and
//! paint-layer editing are exercised over Chrome DevTools Protocol.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path, thread, time::Duration};

const SOURCE: &str = "scripts/test-slides-morph-render-browser.mjs";
const PIN: &str = "177b52831f3236685e1f2b8d1671b0ca5784f2c870182854cedd65e6c01ee34b";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
const BOOT: &str =
    "!!window.bento?.doc && !!document.querySelector('.ed-stage-scale [data-el-id]')";
const INIT: &str = "try{localStorage.setItem('bento-slideshow-started','1');localStorage.setItem('bento-reduce-motion','off');localStorage.setItem('bento-side-view','layers')}catch{}";
const SLIDES: &str = r#"(()=>{
  const shape=(id,x,y,w,h,extra={})=>({id,type:'shape',shape:'rect',x,y,w,h,rotation:0,opacity:1,fill:'#5E7699',stroke:'transparent',strokeWidth:0,radius:0,...extra});
  const grad=(a,b,angle=90)=>({angle,stops:[{at:0,color:a},{at:1,color:b}]});
  const frame=w=>shape('F',100,100,w,200,{fill:'#eeeeee',layout:{dir:'row',gap:0,pad:[0,0,0,0],clip:true}});
  const child=()=>shape('C',100,100,600,200,{fill:'#cc3333',parentId:'F'});
  return [
    {id:'s1',background:'#ffffff',notes:'',transition:'none',elements:[
      frame(300),child(),
      shape('S',800,100,200,100,{fill:'#ffffff',strokes:[{color:'#ff0000',width:4},{color:'#0000ff',width:8}]}),
      shape('G',800,300,200,100,{fill:'#000000',fillGradient:grad('#ff0000','#0000ff')}),
    ]},
    {id:'s2',background:'#ffffff',notes:'',transition:'morph',elements:[
      frame(700),child(),
      shape('S',800,100,200,100,{fill:'#ffffff',strokes:[{color:'#00ff00',width:8},{color:'#ffff00',width:16}]}),
      shape('G',800,300,200,100,{fill:'#000000',fillGradient:grad('#00ff00','#ffff00')}),
    ]},
    {id:'s3',background:'#ffffff',notes:'',transition:'none',elements:[
      shape('R',100,100,200,100,{stroke:'#000000',strokeWidth:6,strokeGradient:grad('#ff0000','#0000ff')}),
      shape('LN',100,300,300,20,{shape:'line',fill:'#000000',strokeWidth:4,strokeGradient:grad('#ff0000','#0000ff')}),
      shape('LS',100,400,300,20,{shape:'line',fill:'#00aa00',strokeWidth:3,lineEnd:'arrow',strokes:[{color:'#000000',width:9},{color:'#00aa00',width:3}]}),
      shape('O',600,100,200,100,{
        fills:[{color:'#ff0000'},{color:'#0000ff',blend:'multiply'}],
        strokes:[{color:'#000000',width:10,align:'outside'},{color:'#ffaa00',width:2}],
        fill:'#0000ff',stroke:'#ffaa00',strokeWidth:2,
      }),
    ]},
  ]
})()"#;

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
            "slides morph render original source changed; review its complete body before updating the pin",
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
        page.command(
            "Input.dispatchKeyEvent",
            json!({
                "type":kind,"key":name,"code":code,"windowsVirtualKeyCode":number,
                "nativeVirtualKeyCode":number,"modifiers":0
            }),
        )?;
    }
    thread::sleep(Duration::from_millis(100));
    Ok(())
}

fn click_expr(page: &mut Page, expression: &str, button: &str, clicks: i32) -> io::Result<()> {
    let point = page.evaluate(&format!(
        "(()=>{{const e={};if(!e)return null;e.scrollIntoView({{block:'center',inline:'nearest'}});const r=e.getBoundingClientRect();if(!r.width||!r.height)return null;return {{x:r.x+r.width/2,y:r.y+r.height/2}}}})()",
        expression
    ))?;
    let (Some(x), Some(y)) = (point["x"].as_f64(), point["y"].as_f64()) else {
        return Err(invalid(format!("missing element {expression}")));
    };
    mouse(page, "mouseMoved", x, y, "none", 0, 1)?;
    mouse(
        page,
        "mousePressed",
        x,
        y,
        button,
        if button == "right" { 2 } else { 1 },
        clicks,
    )?;
    mouse(page, "mouseReleased", x, y, button, 0, clicks)?;
    thread::sleep(Duration::from_millis(180));
    Ok(())
}

fn click(page: &mut Page, selector: &str) -> io::Result<()> {
    click_expr(
        page,
        &format!("document.querySelector({})", json!(selector)),
        "left",
        1,
    )
}

fn click_text(page: &mut Page, selector: &str, text: &str) -> io::Result<()> {
    click_expr(
        page,
        &format!(
            "[...document.querySelectorAll({})].find(e=>{} .test(e.textContent.trim()))",
            json!(selector),
            regex_literal(text)
        ),
        "left",
        1,
    )
}

fn regex_literal(text: &str) -> String {
    format!("/^{}/i", regex::escape(text))
}

fn thumb(page: &mut Page, i: usize) -> io::Result<()> {
    page.evaluate(&format!(
        "(window.bento.store?.goTo?window.bento.store.goTo({i}):document.querySelectorAll('.ed-sidebar .ed-thumb')[{i}]?.click());true"
    ))?;
    thread::sleep(Duration::from_millis(300));
    Ok(())
}

fn undo_mod(page: &mut Page, mac: bool) -> io::Result<()> {
    let mod_key = if mac { "Meta" } else { "Control" };
    let (code, number, mask) = if mac {
        ("MetaLeft", 91, 4)
    } else {
        ("ControlLeft", 17, 2)
    };
    for kind in ["keyDown", "keyUp"] {
        page.command(
            "Input.dispatchKeyEvent",
            json!({
                "type":kind,"key":mod_key,"code":code,"windowsVirtualKeyCode":number,
                "nativeVirtualKeyCode":number,"modifiers":0
            }),
        )?;
    }
    for kind in ["keyDown", "keyUp"] {
        page.command(
            "Input.dispatchKeyEvent",
            json!({
                "type":kind,"key":"z","code":"KeyZ","windowsVirtualKeyCode":90,
                "nativeVirtualKeyCode":90,"modifiers":mask
            }),
        )?;
    }
    for kind in ["keyDown", "keyUp"] {
        page.command(
            "Input.dispatchKeyEvent",
            json!({
                "type":kind,"key":mod_key,"code":code,"windowsVirtualKeyCode":number,
                "nativeVirtualKeyCode":number,"modifiers":0
            }),
        )?;
    }
    thread::sleep(Duration::from_millis(250));
    Ok(())
}

fn model(page: &mut Page, si: usize, id: &str) -> io::Result<Value> {
    page.evaluate(&format!(
        "window.bento.doc.slides[{si}].elements.find(e=>e.id==={})",
        json!(id)
    ))
}

fn rgb(s: &str) -> Vec<f64> {
    let re = regex::Regex::new(r"rgba?\(([^)]+)\)").unwrap();
    let caps = re.captures(s);
    caps.and_then(|c| c.get(1))
        .map(|m| {
            m.as_str()
                .split(|ch: char| ch == ',' || ch.is_whitespace())
                .filter(|p| !p.is_empty())
                .filter_map(|p| p.parse::<f64>().ok())
                .take(3)
                .collect()
        })
        .unwrap_or_default()
}

fn between(v: f64, a: f64, b: f64) -> bool {
    v > a.min(b) + 0.5 && v < a.max(b) - 0.5
}

fn clip_right(cp: &str) -> Option<f64> {
    let re = regex::Regex::new(r"polygon\([^,]+,\s*([-\d.]+)px").unwrap();
    re.captures(cp)
        .and_then(|c| c.get(1))
        .and_then(|m| m.as_str().parse().ok())
}

fn show(page: &mut Page, selector: &str) -> io::Result<Value> {
    page.evaluate(&format!(
        "(()=>{{const here=[...document.querySelectorAll(`.bento-present-overlay {selector}`)];const n=here.find(x=>x.closest('section.present'))??here[0];return n?{{clip:n.style?.clipPath??'',stroke:n.getAttribute?.('stroke'),width:+(n.getAttribute?.('stroke-width')??NaN),stops:[...(n.ownerSVGElement??n).querySelectorAll?.('stop')??[]].map(s=>s.getAttribute('stop-color'))}}:null}})()"
    ))
}

fn point(page: &mut Page, selector: &str, offset_x: f64, offset_y: f64) -> io::Result<(f64, f64)> {
    let p = page.evaluate(&format!(
        "(()=>{{const e=document.querySelector({});if(!e)return null;e.scrollIntoView({{block:'center',inline:'nearest'}});const r=e.getBoundingClientRect();if(!r.width||!r.height)return null;return {{x:r.x,y:r.y,w:r.width,h:r.height}}}})()",
        json!(selector)
    ))?;
    let (Some(x), Some(y), Some(w), Some(h)) = (
        p["x"].as_f64(),
        p["y"].as_f64(),
        p["w"].as_f64(),
        p["h"].as_f64(),
    ) else {
        return Err(invalid(format!("missing element {selector}")));
    };
    Ok((x + w * offset_x, y + h * offset_y))
}

fn drag_layer(page: &mut Page, from: &str, to: &str) -> io::Result<()> {
    let (gx, gy) = point(page, from, 0.5, 0.5)?;
    let (tx, ty) = point(page, to, 0.5, 0.5)?;
    mouse(page, "mouseMoved", gx, gy, "none", 0, 1)?;
    mouse(page, "mousePressed", gx, gy, "left", 1, 1)?;
    for i in 1..=8 {
        let f = i as f64 / 8.0;
        mouse(
            page,
            "mouseMoved",
            gx + (tx - gx) * f,
            gy + (ty - gy) * f,
            "none",
            1,
            1,
        )?;
    }
    let data = json!({
        "items":[{"mimeType":"application/x-bento-layer","data":"fill:0","title":""}],
        "files":[],"dragOperationsMask":2
    });
    for kind in ["dragEnter", "dragOver", "drop"] {
        page.command(
            "Input.dispatchDragEvent",
            json!({"type":kind,"x":tx,"y":ty,"modifiers":0,"data":data}),
        )?;
    }
    mouse(page, "mouseReleased", tx, ty, "left", 0, 1)?;
    thread::sleep(Duration::from_millis(300));
    Ok(())
}

pub fn handles(command: &str) -> bool {
    command == "test-slides-morph-render-browser"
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
        json!({"width":1600,"height":1000,"deviceScaleFactor":1,"mobile":false}),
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
    let mac = page.evaluate("/Mac|iPhone|iPad/.test(navigator.platform)")? == true;
    let mut results = Vec::new();
    page.evaluate(&format!("(()=>{{const d=JSON.parse(JSON.stringify(window.bento.doc));d.slides={SLIDES};window.bento.loadDoc(JSON.stringify(d));return true}})()"))?;
    thread::sleep(Duration::from_millis(500));

    // rendering
    thumb(&mut page, 2)?;
    let r = page.evaluate(r#"(()=>{
      const q=id=>document.querySelector(`.ed-stage-scale [data-el-id="${id}"] svg`);
      const R=q('R'),LN=q('LN'),LS=q('LS'),O=q('O');
      const gradOf=(svg,node)=>{const id=/url\(#([^)]+)\)/.exec(node?.getAttribute('stroke')??'')?.[1];return id?svg.querySelector(`[id="${id}"]`):null};
      const rNode=R.querySelector(':scope > [stroke-width]'),lnNode=LN.querySelector('line');
      const lines=[...LS.querySelectorAll(':scope > line')];
      const oFill=O.querySelector('[data-layer="fill0"]'),oTop=O.querySelector('[data-layer="fill1"]');
      return {
        rUnits:gradOf(R,rNode)?.getAttribute('gradientUnits'),
        lnUnits:gradOf(LN,lnNode)?.getAttribute('gradientUnits'),
        lineLayers:lines.map(l=>l.getAttribute('data-layer')),
        tips:lines.map(l=>!!l.getAttribute('marker-end')),
        fillBox:oFill?[+oFill.getAttribute('x'),+oFill.getAttribute('width')]:null,
        blend:oTop?.style.mixBlendMode,
      }
    })()"#)?;
    eq(
        &mut results,
        r["rUnits"].clone(),
        json!("userSpaceOnUse"),
        format!(
            "a rect's stroke gradient paints across the box ({})",
            r["rUnits"]
        ),
    );
    eq(
        &mut results,
        r["lnUnits"].clone(),
        json!("userSpaceOnUse"),
        format!(
            "a flat line's stroke gradient is drawn — not lost to a zero-height bounding box ({})",
            r["lnUnits"]
        ),
    );
    eq(
        &mut results,
        r["lineLayers"].clone(),
        json!(["stroke0", "stroke1"]),
        format!(
            "a line's stroke stack draws one <line> per layer ({})",
            r["lineLayers"]
        ),
    );
    eq(
        &mut results,
        r["tips"].clone(),
        json!([false, true]),
        format!("the arrow tip rides the top stroke only ({})", r["tips"]),
    );
    let fill_box = r["fillBox"]
        .as_array()
        .map(|a| a.iter().filter_map(|v| v.as_i64()).collect::<Vec<_>>())
        .unwrap_or_default();
    check(
        &mut results,
        fill_box == vec![0, 200],
        format!("a fill layer covers the box under an outside stroke — no inset ({fill_box:?})"),
    );
    eq(
        &mut results,
        r["blend"].clone(),
        json!("multiply"),
        format!("a layer's blend reaches its node ({})", r["blend"]),
    );

    // the show
    thumb(&mut page, 0)?;
    page.evaluate("window.bento.anim.setManual(true);true")?;
    key(&mut page, "F5", "F5", 116)?;
    page.wait("!!document.querySelector('.bento-present-overlay .reveal .slides > section')")?;
    thread::sleep(Duration::from_millis(400));
    let rest_clip = show(&mut page, "[data-el-id=\"C\"]")?["clip"]
        .as_str()
        .unwrap_or("")
        .to_string();
    check(
        &mut results,
        rest_clip.contains("inset"),
        format!(
            "at rest on the first slide the child is clipped by its narrow frame ({rest_clip})"
        ),
    );
    key(&mut page, "ArrowRight", "ArrowRight", 39)?;
    thread::sleep(Duration::from_millis(120));
    page.evaluate("for(let t=0;t<0.3;t+=0.02)window.bento.anim.tick(0.02);true")?;
    let mid = show(&mut page, "[data-el-id=\"C\"]")?;
    let edge = clip_right(mid["clip"].as_str().unwrap_or(""));
    check(
        &mut results,
        mid["clip"].as_str().unwrap_or("").starts_with("polygon")
            && edge.is_some_and(|v| v > 300.5 && v < 699.5),
        format!(
            "mid-morph the clip follows the frame as it widens — right edge {} between 300 and 700",
            edge.unwrap_or(f64::NAN)
        ),
    );
    let s1 = show(&mut page, "[data-el-id=\"S\"] [data-layer=\"stroke1\"]")?;
    let c1 = rgb(s1["stroke"].as_str().unwrap_or(""));
    check(
        &mut results,
        c1.len() == 3 && between(c1[2], 255.0, 0.0) && between(c1[0], 0.0, 255.0),
        format!("a stroke layer's colour is mid-tween ({})", s1["stroke"]),
    );
    check(
        &mut results,
        between(s1["width"].as_f64().unwrap_or(0.0), 8.0, 16.0),
        format!("…and its width too ({})", s1["width"]),
    );
    let gm = show(&mut page, "[data-el-id=\"G\"] svg > :not(defs)")?;
    let g0 = rgb(gm["stops"][0].as_str().unwrap_or(""));
    check(
        &mut results,
        g0.len() == 3 && between(g0[0], 255.0, 0.0),
        format!("a gradient fill's stops tween ({})", gm["stops"][0]),
    );
    page.evaluate("for(let t=0;t<2;t+=0.02)window.bento.anim.tick(0.02);true")?;
    let end = show(&mut page, "[data-el-id=\"C\"]")?;
    check(
        &mut results,
        !end["clip"].as_str().unwrap_or("").contains("polygon"),
        format!(
            "at rest the travelling clip hands back to the resting one ('{}')",
            end["clip"]
        ),
    );
    let s2 = show(&mut page, "[data-el-id=\"S\"] [data-layer=\"stroke1\"]")?;
    check(
        &mut results,
        s2["stroke"] == "#ffff00" && s2["width"] == 16,
        format!(
            "the stroke layer lands on its own paint ({}, {})",
            s2["stroke"], s2["width"]
        ),
    );
    key(&mut page, "Escape", "Escape", 27)?;
    thread::sleep(Duration::from_millis(300));
    page.evaluate("window.bento.anim.setManual(false);true")?;

    // the editor Preview
    thumb(&mut page, 1)?;
    click(&mut page, ".ed-side-layers .ed-layer[data-id=\"G\"]")?;
    click_text(&mut page, ".ed-props .ed-tabs [role=\"tab\"]", "Animate")?;
    eq(
        &mut results,
        count(&mut page, ".ed-props .ed-morph-preview")?,
        1,
        "the Morph section offers its Preview",
    );
    page.evaluate("(()=>{const r=document.querySelector('.ed-props .ed-morph-preview');r.value='50';r.dispatchEvent(new Event('input'));return true})()")?;
    let pv = page.evaluate("(()=>{const c=document.querySelector('.ed-stage-scale [data-el-id=\"C\"]'),stop=document.querySelector('.ed-stage-scale [data-el-id=\"G\"] stop');return{clip:c?.style.clipPath,stop:stop?.getAttribute('stop-color')}})()")?;
    let pe = clip_right(pv["clip"].as_str().unwrap_or(""));
    check(
        &mut results,
        pv["clip"].as_str().unwrap_or("").starts_with("polygon")
            && pe.is_some_and(|v| v > 300.5 && v < 699.5),
        format!(
            "at 50% the child is clipped by the frame halfway ({})",
            pe.unwrap_or(f64::NAN)
        ),
    );
    let ps = rgb(pv["stop"].as_str().unwrap_or(""));
    check(
        &mut results,
        ps.len() == 3 && between(ps[0], 255.0, 0.0) && between(ps[1], 0.0, 255.0),
        format!(
            "the gradient's stops are mixed in the preview, as in the show ({})",
            pv["stop"]
        ),
    );
    page.evaluate("document.querySelector('.ed-props .ed-morph-preview')?.dispatchEvent(new Event('pointerup'));true")?;
    thread::sleep(Duration::from_millis(200));

    // editing layers
    thumb(&mut page, 2)?;
    click(&mut page, ".ed-side-layers .ed-layer[data-id=\"O\"]")?;
    click_text(&mut page, ".ed-props .ed-tabs [role=\"tab\"]", "Format")?;
    let row = |k: &str| format!(".ed-props .ed-paintlayer[data-layer={}]", json!(k));
    let (sx, sy) = point(&mut page, &row("stroke1"), 0.03, 0.18)?;
    mouse(&mut page, "mousePressed", sx, sy, "right", 2, 1)?;
    mouse(&mut page, "mouseReleased", sx, sy, "right", 0, 1)?;
    let (fx, fy) = point(&mut page, &row("fill1"), 0.03, 0.18)?;
    mouse(&mut page, "mousePressed", fx, fy, "right", 2, 1)?;
    mouse(&mut page, "mouseReleased", fx, fy, "right", 0, 1)?;
    thread::sleep(Duration::from_millis(150));
    let blends = page.evaluate("(()=>{const f=k=>document.querySelector(`.ed-props .ed-paintlayer[data-layer=\"${k}\"] ~ .ed-paintlayer-extras .ed-layer-blend`);return !!(f('stroke1')&&f('fill1'))})()")? == true;
    check(&mut results, blends, "every layer row offers a blend mode");
    let dash = page.evaluate("(()=>{const e=document.querySelector('.ed-props .ed-paintlayer[data-layer=\"stroke1\"] ~ .ed-paintlayer-extras');return !!(e&&e.querySelector('input[aria-label=\"Dash\"], .ed-mini'))})()")? == true;
    check(&mut results, dash, "a stroke layer row offers dash and gap");
    page.evaluate("(()=>{const s=document.querySelector('.ed-props .ed-paintlayer[data-layer=\"fill1\"] ~ .ed-paintlayer-extras .ed-layer-blend');s.value='screen';s.dispatchEvent(new Event('change',{bubbles:true}));return true})()")?;
    thread::sleep(Duration::from_millis(200));
    eq(
        &mut results,
        model(&mut page, 2, "O")?["fills"][1]["blend"].clone(),
        json!("screen"),
        "choosing a blend writes the layer",
    );
    undo_mod(&mut page, mac)?;
    eq(
        &mut results,
        model(&mut page, 2, "O")?["fills"][1]["blend"].clone(),
        json!("multiply"),
        "one undo puts it back",
    );
    let before = model(&mut page, 2, "O")?["fills"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|v| v["color"].as_str().map(str::to_string))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    drag_layer(
        &mut page,
        &format!("{} .ed-paintlayer-grip", row("fill0")),
        &row("fill1"),
    )?;
    let after = model(&mut page, 2, "O")?["fills"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|v| v["color"].as_str().map(str::to_string))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let mut reversed = before.clone();
    reversed.reverse();
    eq(
        &mut results,
        json!(after),
        json!(reversed),
        format!("dragging a fill row onto another reorders the stack ({before:?} → {after:?})"),
    );
    undo_mod(&mut page, mac)?;
    eq(
        &mut results,
        json!(model(&mut page, 2, "O")?["fills"]
            .as_array()
            .map(|a| a
                .iter()
                .filter_map(|v| v["color"].as_str().map(str::to_string))
                .collect::<Vec<_>>())
            .unwrap_or_default()),
        json!(before),
        "one undo restores the order",
    );
    click(&mut page, &format!("{} input[type=color]", row("stroke1")))?;
    click(&mut page, ".ed-cpop .ed-cpop-kinds [data-kind=\"linear\"]")?;
    eq(
        &mut results,
        count(&mut page, ".ed-grad-layer")?,
        1,
        "the canvas shows the gradient handle while the popover edits it",
    );
    key(&mut page, "Enter", "Enter", 13)?;
    let sg = model(&mut page, 2, "O")?["strokes"][1].clone();
    check(
        &mut results,
        sg["gradient"]["stops"]
            .as_array()
            .is_some_and(|a| a.len() >= 2),
        "the stroke layer now carries a gradient",
    );
    let drawn = page.evaluate("document.querySelector('.ed-stage-scale [data-el-id=\"O\"] [data-layer=\"stroke1\"]')?.getAttribute('stroke')")?;
    check(
        &mut results,
        drawn.as_str().unwrap_or("").starts_with("url(#"),
        format!("…and draws with it ({drawn})"),
    );
    undo_mod(&mut page, mac)?;
    check(
        &mut results,
        model(&mut page, 2, "O")?["strokes"][1]["gradient"].is_null(),
        "one undo makes it solid again",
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
            json!({"command":"test-slides-morph-render-browser","passed":passed,"checks":total,"failures":total-passed})
        );
    }
    println!("\n{passed}/{total} checks passed");
    if passed != total {
        return Err(invalid(format!("{} checks failed", total - passed)));
    }
    Ok(())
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
