// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides render-review fixes rig.
//! The original wrapper is pinned; morph paint, mirrors, exports and alt
//! roles are checked in Chrome over CDP with no Playwright or Node.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

const SOURCE: &str = "scripts/test-slides-render-fixes-browser.mjs";
const PIN: &str = "e93d2ca16e854106145b0f55a347d5969b3376da296aa5646203d9e738afd30c";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
const PNG: &str = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAIAAAABCAYAAAD0In+KAAAAEUlEQVR4nGP4z8DwnwEIGBgAHu8D/YQm3LAAAAAASUVORK5CYII=";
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
            "slides render-fixes original source changed; review its complete body before updating the pin",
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

fn key(page: &mut Page, name: &str, code: &str, vk: u32) -> io::Result<()> {
    for kind in ["rawKeyDown", "keyUp"] {
        page.command(
            "Input.dispatchKeyEvent",
            json!({"type":kind,"key":name,"code":code,
                   "windowsVirtualKeyCode":vk,"nativeVirtualKeyCode":vk,"modifiers":0}),
        )?;
    }
    Ok(())
}

fn click_selector(page: &mut Page, selector: &str) -> io::Result<()> {
    let point = page.evaluate(&format!(
        "(()=>{{const e=document.querySelector({});if(!e)return null;const r=e.getBoundingClientRect();return {{x:r.x+r.width/2,y:r.y+r.height/2}}}})()",
        json!(selector)
    ))?;
    let (Some(x), Some(y)) = (point["x"].as_f64(), point["y"].as_f64()) else {
        return Err(invalid(format!("missing element {selector}")));
    };
    for kind in ["mouseMoved", "mousePressed", "mouseReleased"] {
        page.command(
            "Input.dispatchMouseEvent",
            json!({"type":kind,"x":x,"y":y,"modifiers":0,
                   "button":if kind == "mouseMoved" { "none" } else { "left" },
                   "buttons":if kind == "mousePressed" { 1 } else { 0 },
                   "clickCount":1,"pointerType":"mouse"}),
        )?;
    }
    thread::sleep(Duration::from_millis(150));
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

fn in_show(page: &mut Page, src: &str) -> io::Result<Value> {
    page.evaluate(&format!(
        "new Function('sec',{}) (document.querySelector('.bento-present-overlay section.present'))",
        json!(src)
    ))
}

fn rgb(s: &str) -> Vec<f64> {
    let mut nums = Vec::new();
    let mut cur = String::new();
    for ch in s.chars() {
        if ch.is_ascii_digit() || ch == '.' {
            cur.push(ch);
        } else if !cur.is_empty() {
            if let Ok(v) = cur.parse::<f64>() {
                nums.push(v);
            }
            cur.clear();
            if nums.len() == 3 {
                break;
            }
        }
    }
    if !cur.is_empty() && nums.len() < 3 {
        if let Ok(v) = cur.parse::<f64>() {
            nums.push(v);
        }
    }
    nums.truncate(3);
    nums
}

fn between(v: f64, a: f64, b: f64) -> bool {
    v > a.min(b) + 0.5 && v < a.max(b) - 0.5
}

fn sh(id: &str, shape: &str, x: i64, y: i64, extra: Value) -> Value {
    let mut v = json!({
        "id":id,"type":"shape","shape":shape,"x":x,"y":y,"w":200,"h":200,
        "rotation":0,"opacity":1,"stroke":"transparent","strokeWidth":0,
        "radius":0,"fill":"#ff0000"
    });
    if let (Some(obj), Some(ext)) = (v.as_object_mut(), extra.as_object()) {
        for (k, val) in ext {
            obj.insert(k.clone(), val.clone());
        }
    }
    v
}

fn stops(a: &str, b: &str) -> Value {
    json!([{"at":0,"color":a},{"at":1,"color":b}])
}

fn snapshot_svg(dir: &Path) -> io::Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if path.is_file() && !name.ends_with(".crdownload") && name.ends_with(".svg") {
            files.push(path);
        }
    }
    files.sort_by_key(|p| fs::metadata(p).and_then(|m| m.modified()).ok());
    Ok(files)
}

fn svg_download(page: &mut Page, dir: &Path) -> io::Result<Vec<u8>> {
    select_option(
        page,
        ".ed-props .ed-export-row select[aria-label=\"Format\"]",
        "svg",
    )?;
    let before = snapshot_svg(dir)?.len();
    click_selector(page, ".ed-props .ed-export-rows .ed-export-btn")?;
    let until = Instant::now() + Duration::from_secs(15);
    loop {
        let files = snapshot_svg(dir)?;
        if files.len() > before {
            let last = &files[files.len() - 1];
            if let Ok(bytes) = fs::read(last) {
                if !bytes.is_empty() {
                    return Ok(bytes);
                }
            }
        }
        if Instant::now() >= until {
            return Err(invalid("no SVG export download produced"));
        }
        thread::sleep(Duration::from_millis(100));
    }
}

pub fn handles(command: &str) -> bool {
    command == "test-slides-render-fixes-browser"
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
    let dir: PathBuf =
        std::env::temp_dir().join(format!("bentoo-render-fixes-{}", std::process::id()));
    fs::create_dir_all(&dir)?;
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
        "Browser.setDownloadBehavior",
        json!({"behavior":"allow","downloadPath":dir}),
    )?;
    page.command(
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source":"(()=>{try{localStorage.setItem('bento-panel-open',JSON.stringify({Export:true}));localStorage.setItem('bento-side-view','layers')}catch{};return true})()"}),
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

    let chart = json!({
        "id":"ch","type":"chart","x":1000,"y":400,"w":300,"h":200,"rotation":0,
        "opacity":1,"flipX":true,
        "option":{"xAxis":{"type":"category","data":["a","b"]},"yAxis":{"type":"value"},
                  "series":[{"type":"bar","data":[1,3]}]}
    });
    let img = |crop: Value| {
        json!({"id":"im","type":"image","x":1000,"y":50,"w":200,"h":100,"rotation":0,
               "opacity":1,"src":PNG,"fit":"cover","radius":0,"flipX":true,"crop":crop})
    };
    let s1 = vec![
        sh(
            "m",
            "triangle",
            50,
            50,
            json!({"stroke":"#000000","strokeWidth":12,"strokeAlign":"outside",
            "fill":"#ff0000","strokeDashes":[10,5],"fx":{"loop":{"type":"dash-march"}}}),
        ),
        sh(
            "st",
            "rect",
            300,
            50,
            json!({"fills":[{"color":"#ff0000"},{"color":"rgba(0,255,0,0.5)"}]}),
        ),
        sh(
            "rr",
            "rect",
            550,
            50,
            json!({"fillGradient":{"angle":90,"kind":"radial","cx":0.2,"cy":0.5,"r":0.5,
            "stops":stops("#ff0000","#0000ff")}}),
        ),
        sh(
            "rl",
            "rect",
            50,
            400,
            json!({"fillGradient":{"angle":90,"kind":"radial","cx":0.5,"cy":0.5,"r":0.5,
            "stops":stops("#ff0000","#0000ff")}}),
        ),
        chart.clone(),
        img(json!({"x":0.1,"y":0.1,"scale":2})),
    ];
    let s2: Vec<Value> = s1
        .iter()
        .map(|e| match e["id"].as_str() {
            Some("m") => {
                let mut n = e.clone();
                n["fill"] = json!("#0000ff");
                n["strokeWidth"] = json!(24);
                n
            }
            Some("st") => {
                let mut n = e.clone();
                n["fills"] = json!([{"color":"#0000ff"},{"color":"rgba(255,255,0,0.5)"}]);
                n
            }
            Some("rr") => {
                let mut n = e.clone();
                n["fillGradient"]["cx"] = json!(0.8);
                n
            }
            Some("rl") => {
                let mut n = e.clone();
                n["fillGradient"] = json!({"angle":90,"stops":stops("#00ff00","#ffff00")});
                n
            }
            Some("im") => img(json!({"x":0.8,"y":0.8,"scale":3})),
            _ => e.clone(),
        })
        .collect();
    load(
        &mut page,
        json!([
            {"id":"s1","background":"#ffffff","notes":"","transition":"none","elements":s1},
            {"id":"s2","background":"#ffffff","notes":"","transition":"morph","elements":s2}
        ]),
    )?;
    page.evaluate("window.bento.anim.setManual(true);true")?;
    key(&mut page, "F5", "F5", 116)?;
    page.wait("!!document.querySelector('.bento-present-overlay .reveal .slides > section')")?;
    thread::sleep(Duration::from_millis(400));

    let ants = in_show(
        &mut page,
        r##"
        const svg=sec.querySelector('[data-el-id="m"] > svg');
        const tw=(n)=>n?window.bento.anim.getTweensOf(n).length:-1;
        return {stroke:tw([...svg.querySelectorAll(':scope > [stroke-width]')].pop()),mask:tw(svg.querySelector('mask rect'))}
    "##,
    )?;
    check(
        &mut results,
        ants["stroke"].as_i64().unwrap_or(0) > 0 && ants["mask"] == 0,
        format!(
            "dash-march animates the drawn stroke, not the mask's rect (stroke {}, mask {})",
            ants["stroke"], ants["mask"]
        ),
    );
    let flips1 = in_show(
        &mut page,
        r##"
        const ch=sec.querySelector('[data-el-id="ch"]');
        return {chart:[...ch.children].map((c)=>c.style.transform).join('|')}
    "##,
    )?;
    let chart_flip = flips1["chart"].as_str().unwrap_or("");
    check(
        &mut results,
        chart_flip.contains("scale(-1, 1)"),
        format!("a mirrored live chart is mirrored in the show ({chart_flip})"),
    );

    key(&mut page, "ArrowRight", "ArrowRight", 39)?;
    thread::sleep(Duration::from_millis(100));
    page.evaluate("for(let i=0;i<9;i++)window.bento.anim.tick(0.05);true")?;
    let mid = in_show(
        &mut page,
        r##"
        const q=(id)=>sec.querySelector('[data-el-id="'+id+'"] > svg');
        const m=q('m'),st=q('st'),rr=q('rr'),rl=q('rl');
        const grad=(svg)=>{const id=/url\(#([^)]+)\)/.exec(svg.querySelector(':scope > rect').getAttribute('fill')??'')?.[1];return id&&svg.querySelector('[id="'+id+'"]')};
        const fade=rl.querySelector('[data-morph-fade]');
        return {
            polyFill:m.querySelector(':scope > polygon').getAttribute('fill'),
            maskRect:m.querySelector('mask rect')?.getAttribute('fill'),
            strokeW:parseFloat([...m.querySelectorAll(':scope > [stroke-width]')].pop().getAttribute('stroke-width')),
            layer0:st.querySelector('[data-layer="fill0"]').getAttribute('fill'),
            layer1:st.querySelector('[data-layer="fill1"]').getAttribute('fill'),
            rrCx:parseFloat(grad(rr)?.getAttribute('cx')),
            fadeTag:fade&&(()=>{const id=/url\(#([^)]+)\)/.exec(fade.getAttribute('fill'))?.[1];return rl.querySelector('[id="'+id+'"]')?.tagName})(),
            destOpacity:parseFloat(rl.querySelector(':scope > rect:not([data-morph-fade])').getAttribute('fill-opacity')),
        }
    "##,
    )?;
    let pf = rgb(mid["polyFill"].as_str().unwrap_or(""));
    check(
        &mut results,
        pf.len() == 3 && between(pf[0], 255.0, 0.0) && between(pf[2], 0.0, 255.0),
        format!(
            "the drawn polygon's fill is mid-tween ({})",
            mid["polyFill"]
        ),
    );
    check(
        &mut results,
        mid["maskRect"] == "white",
        format!(
            "the outside stroke's mask rect is untouched ({})",
            mid["maskRect"]
        ),
    );
    let sw = mid["strokeW"].as_f64().unwrap_or(0.0);
    check(
        &mut results,
        sw > 24.0 && sw < 48.0,
        format!("the masked stroke's drawn width tweens ({sw}, doubled 24→48)"),
    );
    let l0 = rgb(mid["layer0"].as_str().unwrap_or(""));
    let l1 = rgb(mid["layer1"].as_str().unwrap_or(""));
    check(
        &mut results,
        l0.len() == 3
            && between(l0[0], 255.0, 0.0)
            && between(l0[2], 0.0, 255.0)
            && l1.len() == 3
            && between(l1[0], 0.0, 255.0),
        format!(
            "each fill layer is mid-tween ({} · {})",
            mid["layer0"], mid["layer1"]
        ),
    );
    page.evaluate("for(let i=0;i<80;i++)window.bento.anim.tick(0.05);true")?;
    let end = in_show(
        &mut page,
        r##"
        const rr=sec.querySelector('[data-el-id="rr"] > svg'),rl=sec.querySelector('[data-el-id="rl"] > svg');
        const id=/url\(#([^)]+)\)/.exec(rr.querySelector(':scope > rect').getAttribute('fill')??'')?.[1];
        return {rrCx:parseFloat(rr.querySelector('[id="'+id+'"]')?.getAttribute('cx')),
                fades:rl.querySelectorAll('[data-morph-fade]').length,
                op:rl.querySelector(':scope > rect').getAttribute('fill-opacity')}
    "##,
    )?;
    let mid_cx = mid["rrCx"].as_f64().unwrap_or(0.0);
    let end_cx = end["rrCx"].as_f64().unwrap_or(0.0);
    check(
        &mut results,
        mid_cx > 0.21 && mid_cx < end_cx - 0.01,
        format!("radial → radial: the centre is on its way at the middle ({mid_cx} → {end_cx})"),
    );
    let dest_op = mid["destOpacity"].as_f64().unwrap_or(0.0);
    check(
        &mut results,
        mid["fadeTag"] == "radialGradient" && dest_op > 0.0 && dest_op < 1.0,
        format!(
            "radial → linear crossfades from a radial copy ({}, destination at {dest_op})",
            mid["fadeTag"]
        ),
    );
    check(
        &mut results,
        end["fades"] == 0 && end["op"].is_null(),
        format!(
            "at rest the copy is gone and the destination is opaque ({}, {})",
            end["fades"], end["op"]
        ),
    );
    let flips2 = in_show(
        &mut page,
        r##"
        const ch=sec.querySelector('[data-el-id="ch"]');
        return {chart:[...ch.children].map((c)=>c.style.transform).join('|'),
                img:sec.querySelector('[data-el-id="im"] img')?.style.transform}
    "##,
    )?;
    let img_flip = flips2["img"].as_str().unwrap_or("");
    check(
        &mut results,
        img_flip.contains("scale(-1, 1)"),
        format!("a mirrored picture stays mirrored through a crop morph ({img_flip})"),
    );
    let chart2 = flips2["chart"].as_str().unwrap_or("");
    check(
        &mut results,
        chart2.contains("scale(-1, 1)"),
        format!("the chart on the next slide is mirrored too ({chart2})"),
    );
    key(&mut page, "ArrowLeft", "ArrowLeft", 37)?;
    thread::sleep(Duration::from_millis(200));
    page.evaluate("for(let i=0;i<40;i++)window.bento.anim.tick(0.05);true")?;
    key(&mut page, "ArrowRight", "ArrowRight", 39)?;
    thread::sleep(Duration::from_millis(200));
    let restored = page.evaluate(
        "(()=>{const ch=[...document.querySelectorAll('.bento-present-overlay section [data-el-id=\"ch\"]')].find((n)=>!n.closest('section.present'));return ch?[...ch.children].map((c)=>c.style.transform).join('|'):'none'})()",
    )?.as_str().unwrap_or("").to_string();
    check(
        &mut results,
        restored.contains("scale(-1, 1)"),
        format!("the snapshot a chart leaves behind is mirrored ({restored})"),
    );
    page.evaluate("window.bento.anim.setManual(false);true")?;
    key(&mut page, "Escape", "Escape", 27)?;
    thread::sleep(Duration::from_millis(400));

    // --- editor: export and alt ---------------------------------------------
    load(
        &mut page,
        json!([{"id":"s1","background":"#ffffff","notes":"","transition":"none","elements":[
            sh("F", "rect", 100, 100, json!({"w":300,"h":200,"fill":"#eeeeee",
                "layout":{"dir":"row","gap":0,"pad":[0,0,0,0],"clip":true}})),
            sh("kid", "rect", 100, 100, json!({"w":500,"h":100,"parentId":"F","sizing":{}})),
            sh("gone", "ellipse", 600, 100, json!({"hidden":true})),
            sh("pic", "rect", 900, 100, json!({"alt":"A red square"})),
            {"id":"tb","type":"table","x":100,"y":500,"w":300,"h":100,"rotation":0,"opacity":1,
             "columns":[{"w":1},{"w":1}],"header":false,
             "rows":[{"cells":[{"html":"a"},{"html":"b"}]}],"style":{},"alt":"should not apply"}
        ]}]),
    )?;
    click_selector(&mut page, ".ed-side-layers .ed-layer[data-id=\"kid\"]")?;
    thread::sleep(Duration::from_millis(300));
    let svg = String::from_utf8_lossy(&svg_download(&mut page, &dir)?).to_string();
    check(
        &mut results,
        svg.contains("clip-path=\"url(#"),
        "a clipped frame child exports clipped",
    );
    click_selector(&mut page, ".ed-side-layers .ed-layer[data-id=\"gone\"]")?;
    thread::sleep(Duration::from_millis(300));
    let go = page.evaluate(
        "(()=>{const b=document.querySelector('.ed-props .ed-export-rows .ed-export-btn');return [b.textContent,b.disabled,b.title]})()",
    )?;
    check(
        &mut results,
        go[1] == true && go[2].as_str().is_some_and(|t| !t.is_empty()),
        format!(
            "a hidden selection cannot be drawn to an image, and says why ({}: {})",
            go[0], go[1]
        ),
    );
    check(
        &mut results,
        page.evaluate("!document.querySelector('.ed-props .ed-export-row button[aria-haspopup=\"menu\"]').disabled")? == true,
        "…while Copy as JSON (in ⋯) still works",
    );
    let roles = page.evaluate(
        "['pic','tb'].map((id)=>{const n=document.querySelector(`.ed-stage-scale [data-el-id=\"${id}\"]`);return n?n.getAttribute('role')??'none':'missing'})",
    )?;
    check(
        &mut results,
        roles[0] == "img" && roles[1] == "none",
        format!("alt makes a shape an image to screen readers, never a table ({roles})"),
    );
    click_selector(&mut page, ".ed-side-layers .ed-layer[data-id=\"tb\"]")?;
    thread::sleep(Duration::from_millis(300));
    check(
        &mut results,
        page.evaluate("document.querySelectorAll('.ed-props .ed-a11y-alt').length")? == 0,
        "the inspector offers no alt text for a table",
    );
    click_selector(&mut page, ".ed-side-layers .ed-layer[data-id=\"pic\"]")?;
    thread::sleep(Duration::from_millis(300));
    check(
        &mut results,
        page.evaluate("document.querySelectorAll('.ed-props .ed-a11y-alt').length")? == 1,
        "…and does for a shape",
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

    let _ = fs::remove_dir_all(&dir);
    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let total = results.len();
    if machine {
        println!(
            "{}",
            json!({"command":"test-slides-render-fixes-browser","passed":passed,"checks":total,"failures":total-passed})
        );
    }
    println!("\n{passed}/{total} checks passed");
    if passed != total {
        return Err(invalid(format!("{} checks failed", total - passed)));
    }
    Ok(())
}
