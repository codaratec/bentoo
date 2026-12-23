// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides Alt-hover measuring browser rig.
//! The original wrapper is pinned; Alt key holds, mouse moves, drags and
//! layer-row drag-and-drop come from Rust/CDP.
use crate::browser::{Browser, Page};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path, thread, time::Duration};

const SOURCE: &str = "scripts/test-slides-measure-browser.mjs";
const PIN: &str = "fd0cec8b3f85463675550316f673d3a1feb4e831f1ac7232a2d7eff1d9ba59b9";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
const BOOT: &str =
    "!!window.bento?.doc && !!document.querySelector('.ed-stage-scale [data-el-id]')";
const LABELS: &str =
    "[...document.querySelectorAll('.ed-measure-label')].map((l)=>l.textContent).sort((x,y)=>x-y).join(' ')";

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
            "slides measure original source changed; review its complete body before updating the pin",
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

fn key(
    page: &mut Page,
    kind: &str,
    name: &str,
    code: &str,
    vk: u32,
    modifiers: u32,
    text: Option<&str>,
) -> io::Result<()> {
    let mut params = json!({
        "type":kind,"key":name,"code":code,
        "windowsVirtualKeyCode":vk,"nativeVirtualKeyCode":vk,"modifiers":modifiers
    });
    if kind == "rawKeyDown" {
        if let Some(value) = text {
            params["text"] = json!(value);
            params["unmodifiedText"] = json!(value);
        }
    }
    page.command("Input.dispatchKeyEvent", params)?;
    Ok(())
}

fn press(page: &mut Page, name: &str, code: &str, vk: u32, modifiers: u32) -> io::Result<()> {
    key(page, "rawKeyDown", name, code, vk, modifiers, None)?;
    key(page, "keyUp", name, code, vk, 0, None)?;
    Ok(())
}

fn alt_down(page: &mut Page) -> io::Result<()> {
    key(page, "rawKeyDown", "Alt", "AltLeft", 18, 1, None)
}

fn alt_up(page: &mut Page) -> io::Result<()> {
    key(page, "keyUp", "Alt", "AltLeft", 18, 0, None)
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
    thread::sleep(Duration::from_millis(200));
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

fn centre(page: &mut Page, id: &str) -> io::Result<(f64, f64)> {
    let (x, y, w, h) = box_of(page, &format!(".ed-stage-scale [data-el-id=\"{id}\"]"))?;
    Ok((x + w / 2.0, y + h / 2.0))
}

fn hover(page: &mut Page, x: f64, y: f64, alt: bool) -> io::Result<()> {
    let modifiers = u32::from(alt);
    for _ in 0..3 {
        mouse(page, "mouseMoved", x, y, 0, modifiers)?;
    }
    thread::sleep(Duration::from_millis(80));
    Ok(())
}

fn labels(page: &mut Page) -> io::Result<String> {
    Ok(page.evaluate(LABELS)?.as_str().unwrap_or("").to_string())
}

fn shown(page: &mut Page) -> io::Result<bool> {
    Ok(page.evaluate("!!document.querySelector('.ed-measure-layer')")? == true)
}

fn selected(page: &mut Page) -> io::Result<String> {
    Ok(page
        .evaluate("window.bento.selection.slice().sort().join(',')")?
        .as_str()
        .unwrap_or("")
        .to_string())
}

fn click_text(page: &mut Page, selector: &str, text: &str) -> io::Result<()> {
    let point = page.evaluate(&format!(
        "(()=>{{const e=[...document.querySelectorAll({})].find((x)=>x.textContent.includes({}));if(!e)return null;const r=e.getBoundingClientRect();return {{x:r.x+r.width/2,y:r.y+r.height/2}}}})()",
        json!(selector),
        json!(text)
    ))?;
    let (Some(x), Some(y)) = (point["x"].as_f64(), point["y"].as_f64()) else {
        return Err(invalid(format!(
            "missing button {selector} with text {text}"
        )));
    };
    click_xy(page, x, y, 0)
}

fn click_selector(page: &mut Page, selector: &str) -> io::Result<()> {
    let (x, y, w, h) = box_of(page, selector)?;
    click_xy(page, x + w / 2.0, y + h / 2.0, 0)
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
    command == "test-slides-measure-browser"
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
        json!({"width":1440,"height":1000,"deviceScaleFactor":1,"mobile":false}),
    )?;
    page.command("Page.navigate", json!({"url":shell_url}))?;
    page.wait(BOOT)?;
    let before = page
        .evaluate("JSON.stringify(window.bento.doc)")?
        .as_str()
        .unwrap_or("")
        .to_string();
    let loaded = page.evaluate(
        "(()=>{const d=JSON.parse(JSON.stringify(window.bento.doc));const r=(id,x,y,w,h,fill)=>({id,type:'shape',shape:'rect',x,y,w,h,rotation:0,opacity:1,fill});d.slides=[{id:'s1',background:'#ffffff',elements:[r('a',100,100,200,100,'#5E7699'),r('b',400,130,100,50,'#E8A87C'),r('c',130,320,100,80,'#C9D4E3'),r('d',700,400,100,100,'#8FB996')]}];window.bento.loadDoc(JSON.stringify(d));return true})()",
    )?;
    if loaded != true {
        return Err(invalid("measure rig could not load its deck"));
    }
    thread::sleep(Duration::from_millis(400));
    let loaded_json = page
        .evaluate("JSON.stringify(window.bento.doc)")?
        .as_str()
        .unwrap_or("")
        .to_string();

    press(&mut page, "Escape", "Escape", 27, 0)?;
    thread::sleep(Duration::from_millis(100));
    let pa = centre(&mut page, "a")?;
    click_xy(&mut page, pa.0, pa.1, 0)?;
    check(
        &mut results,
        selected(&mut page)? == "a",
        "precondition: a is selected",
    );

    let pb = centre(&mut page, "b")?;
    let pc = centre(&mut page, "c")?;
    let pd = centre(&mut page, "d")?;
    hover(&mut page, pb.0, pb.1, false)?;
    check(
        &mut results,
        !shown(&mut page)?,
        "hovering without Alt draws nothing",
    );

    alt_down(&mut page)?;
    hover(&mut page, pb.0, pb.1, true)?;
    check(
        &mut results,
        labels(&mut page)? == "20 30 100",
        format!(
            "side by side: gap 100, top-top 30, bottom-bottom 20 ({})",
            labels(&mut page)?
        ),
    );
    hover(&mut page, pc.0, pc.1, true)?;
    check(
        &mut results,
        labels(&mut page)? == "30 70 120",
        format!(
            "stacked: gap 120, left-left 30, right-right 70 ({})",
            labels(&mut page)?
        ),
    );
    hover(&mut page, pd.0, pd.1, true)?;
    check(
        &mut results,
        labels(&mut page)? == "200 400",
        format!("diagonal: 400 across, 200 down ({})", labels(&mut page)?),
    );
    check(
        &mut results,
        selected(&mut page)? == "a",
        "moving between targets leaves the selection alone",
    );
    let (sx, sy, sw, sh) = box_of(&mut page, ".ed-stage-scale")?;
    hover(&mut page, sx + sw * 0.6, sy + sh * 0.15, true)?;
    check(
        &mut results,
        labels(&mut page)? == "100 100 520 980",
        format!(
            "empty slide: insets to the slide edges ({})",
            labels(&mut page)?
        ),
    );
    check(
        &mut results,
        page.evaluate(
            "getComputedStyle(document.querySelector('.ed-measure-layer')).pointerEvents",
        )? == "none",
        "the overlay takes no pointer events",
    );
    hover(&mut page, pa.0, pa.1, true)?;
    check(
        &mut results,
        !shown(&mut page)?,
        "hovering the reference itself draws nothing",
    );

    hover(&mut page, pb.0, pb.1, true)?;
    check(&mut results, shown(&mut page)?, "back on b, shown again");
    alt_up(&mut page)?;
    thread::sleep(Duration::from_millis(80));
    check(&mut results, !shown(&mut page)?, "releasing Alt clears it");
    alt_down(&mut page)?;
    thread::sleep(Duration::from_millis(80));
    check(
        &mut results,
        shown(&mut page)?,
        "pressing Alt again over b brings it back without a move",
    );
    let (tx, ty, tw, th) = box_of(&mut page, ".ed-topbar")?;
    hover(&mut page, tx + tw / 2.0, ty + th / 2.0, true)?;
    check(
        &mut results,
        !shown(&mut page)?,
        "leaving the canvas clears it",
    );
    hover(&mut page, pb.0, pb.1, true)?;
    press(&mut page, "Escape", "Escape", 27, 1)?;
    thread::sleep(Duration::from_millis(80));
    check(
        &mut results,
        selected(&mut page)?.is_empty() && !shown(&mut page)?,
        "Escape clears the selection and the overlay",
    );
    alt_up(&mut page)?;

    click_xy(&mut page, pa.0, pa.1, 0)?;
    for zoom_in in [false, true] {
        if zoom_in {
            click_text(&mut page, ".ed-zoombtn", "+")?;
            click_text(&mut page, ".ed-zoombtn", "+")?;
            thread::sleep(Duration::from_millis(300));
        }
        let zl = page
            .evaluate("document.querySelector('.ed-zoomlabel')?.textContent")?
            .as_str()
            .unwrap_or("")
            .to_string();
        let pb_zoom = centre(&mut page, "b")?;
        alt_down(&mut page)?;
        hover(&mut page, pb_zoom.0, pb_zoom.1, true)?;
        check(
            &mut results,
            labels(&mut page)? == "20 30 100",
            format!(
                "at {zl}: side by side still 100 / 30 / 20 ({})",
                labels(&mut page)?
            ),
        );
        let fs = page
            .evaluate(
                "document.querySelector('.ed-measure-label')?.getBoundingClientRect().height",
            )?
            .as_f64()
            .unwrap_or(0.0);
        check(
            &mut results,
            fs > 12.0 && fs < 22.0,
            format!("at {zl}: the label stays screen-sized ({fs:.1}px tall)"),
        );
        alt_up(&mut page)?;
        thread::sleep(Duration::from_millis(80));
    }
    click_selector(&mut page, ".ed-zoomlabel")?;
    thread::sleep(Duration::from_millis(300));

    check(
        &mut results,
        page.evaluate("JSON.stringify(window.bento.doc)")?
            .as_str()
            .unwrap_or("")
            == loaded_json,
        "the doc JSON is identical after all that measuring",
    );
    page.evaluate("window.bento.undo()")?;
    thread::sleep(Duration::from_millis(200));
    check(
        &mut results,
        page.evaluate("JSON.stringify(window.bento.doc)")?
            .as_str()
            .unwrap_or("")
            == before,
        "one undo takes back the load — measuring pushed nothing",
    );
    page.evaluate("window.bento.redo()")?;
    thread::sleep(Duration::from_millis(300));
    check(
        &mut results,
        page.evaluate("JSON.stringify(window.bento.doc)")?
            .as_str()
            .unwrap_or("")
            == loaded_json,
        "...and redo restores it",
    );

    press(&mut page, "Escape", "Escape", 27, 0)?;
    let pa2 = centre(&mut page, "a")?;
    click_xy(&mut page, pa2.0, pa2.1, 0)?;
    let pb2 = centre(&mut page, "b")?;
    alt_down(&mut page)?;
    hover(&mut page, pb2.0, pb2.1, true)?;
    check(&mut results, shown(&mut page)?, "Alt over b measures");
    mouse(&mut page, "mousePressed", pb2.0, pb2.1, 1, 1)?;
    thread::sleep(Duration::from_millis(80));
    check(&mut results, !shown(&mut page)?, "a press clears it");
    mouse(&mut page, "mouseReleased", pb2.0, pb2.1, 0, 1)?;
    alt_up(&mut page)?;
    thread::sleep(Duration::from_millis(200));
    check(
        &mut results,
        selected(&mut page)? == "b",
        "Alt-click still selects the element under the pointer",
    );
    let x0 = page
        .evaluate("window.bento.doc.slides[0].elements.find((e)=>e.id==='b').x")?
        .as_f64()
        .unwrap_or(0.0);
    mouse(&mut page, "mouseMoved", pb2.0, pb2.1, 0, 0)?;
    mouse(&mut page, "mousePressed", pb2.0, pb2.1, 1, 0)?;
    for i in 1..=8 {
        let t = f64::from(i) / 8.0;
        mouse(
            &mut page,
            "mouseMoved",
            pb2.0 + 60.0 * t,
            pb2.1 + 3.0 * t,
            1,
            0,
        )?;
    }
    alt_down(&mut page)?;
    for i in 1..=3 {
        let t = f64::from(i) / 3.0;
        mouse(
            &mut page,
            "mouseMoved",
            pb2.0 + 60.0 + 20.0 * t,
            pb2.1 + 3.0,
            1,
            1,
        )?;
    }
    thread::sleep(Duration::from_millis(80));
    check(
        &mut results,
        !shown(&mut page)?,
        "Alt pressed mid-drag shows nothing",
    );
    mouse(&mut page, "mouseReleased", pb2.0 + 80.0, pb2.1 + 3.0, 0, 1)?;
    alt_up(&mut page)?;
    thread::sleep(Duration::from_millis(250));
    let x1 = page
        .evaluate("window.bento.doc.slides[0].elements.find((e)=>e.id==='b').x")?
        .as_f64()
        .unwrap_or(0.0);
    check(
        &mut results,
        x1 > x0 + 30.0,
        format!("a plain drag still moves the element ({x0} → {x1})"),
    );

    let bleed_loaded = page.evaluate(
        "(()=>{const d=JSON.parse(JSON.stringify(window.bento.doc));const {width,height}=d.size;const r=(id,x,y,w,h,fill)=>({id,type:'shape',shape:'rect',x,y,w,h,rotation:0,opacity:1,fill});d.slides=[{id:'s1',background:'#ffffff',elements:[r('bleed',0,0,width,height,'#eeeeee'),r('a',100,100,200,100,'#5E7699'),r('b',400,130,100,50,'#E8A87C')]}];window.bento.loadDoc(JSON.stringify(d));return true})()",
    )?;
    if bleed_loaded != true {
        return Err(invalid("could not load the full-bleed deck"));
    }
    thread::sleep(Duration::from_millis(400));
    press(&mut page, "Escape", "Escape", 27, 0)?;
    let pa3 = centre(&mut page, "a")?;
    click_xy(&mut page, pa3.0, pa3.1, 0)?;
    alt_down(&mut page)?;
    hover(&mut page, sx + sw * 0.6, sy + sh * 0.6, true)?;
    check(
        &mut results,
        shown(&mut page)?
            && page.evaluate("document.querySelectorAll('.ed-measure-target').length")? == 1,
        "a full-bleed element is outlined as the target, not taken for the slide",
    );
    alt_up(&mut page)?;
    thread::sleep(Duration::from_millis(80));

    click_selector(&mut page, ".ed-side-tabs [data-view=\"layers\"]")?;
    thread::sleep(Duration::from_millis(200));
    let pa4 = centre(&mut page, "a")?;
    click_xy(&mut page, pa4.0, pa4.1, 0)?;
    let rows = page.evaluate(
        "(()=>{const r=[...document.querySelectorAll('.ed-side-layers .ed-layer')].slice(1,3);if(r.length<2)return null;const b=r.map((x)=>{const q=x.getBoundingClientRect();return {x:q.x+q.width/2,y:q.y+q.height/2,token:x.getAttribute('data-layer')}});return b})()",
    )?;
    let (Some(from), Some(to)) = (rows[0].as_object(), rows[1].as_object()) else {
        return Err(invalid("missing layer rows for the drag-and-drop check"));
    };
    let fx = from["x"].as_f64().unwrap_or(0.0);
    let fy = from["y"].as_f64().unwrap_or(0.0);
    let tx2 = to["x"].as_f64().unwrap_or(0.0);
    let ty2 = to["y"].as_f64().unwrap_or(0.0);
    let payload = from["token"].as_str().unwrap_or("").to_string();
    let data = json!({
        "items":[{"mimeType":"application/x-bento-layer","data":payload}],
        "files":[],"dragOperationsMask":7
    });
    page.command("Input.setInterceptDrags", json!({"enabled":true}))?;
    mouse(&mut page, "mouseMoved", fx, fy, 0, 0)?;
    mouse(&mut page, "mousePressed", fx, fy, 1, 0)?;
    for kind in ["dragEnter", "dragOver"] {
        page.command(
            "Input.dispatchDragEvent",
            json!({"type":kind,"x":tx2,"y":ty2,"data":data,"modifiers":0}),
        )?;
    }
    thread::sleep(Duration::from_millis(50));
    page.command(
        "Input.dispatchDragEvent",
        json!({"type":"drop","x":tx2,"y":ty2,"data":data,"modifiers":0}),
    )?;
    page.command("Input.setInterceptDrags", json!({"enabled":false}))?;
    thread::sleep(Duration::from_millis(250));
    check(
        &mut results,
        selected(&mut page)? == "a",
        "precondition: a layer row was dragged, a still selected",
    );
    let pb3 = centre(&mut page, "b")?;
    hover(&mut page, pb3.0, pb3.1, false)?;
    alt_down(&mut page)?;
    mouse(&mut page, "mouseMoved", pb3.0 + 2.0, pb3.1, 0, 1)?;
    thread::sleep(Duration::from_millis(80));
    check(
        &mut results,
        shown(&mut page)?,
        "Alt-hover still measures after a native drag-and-drop",
    );

    page.evaluate("(()=>{window.__altUp=[];window.addEventListener('keyup',(e)=>{if(e.key==='Alt')window.__altUp.push(e.defaultPrevented)});return true})()")?;
    alt_up(&mut page)?;
    thread::sleep(Duration::from_millis(80));
    hover(&mut page, tx + tw / 2.0, ty + th / 2.0, false)?;
    alt_down(&mut page)?;
    alt_up(&mut page)?;
    thread::sleep(Duration::from_millis(80));
    let alt_up_flags = page
        .evaluate("JSON.stringify(window.__altUp)")?
        .as_str()
        .unwrap_or("")
        .to_string();
    check(
        &mut results,
        alt_up_flags == "[true,false]",
        format!(
            "Alt released over the canvas is swallowed, over the topbar it is not ({alt_up_flags})"
        ),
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
                "command":"test-slides-measure-browser",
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
            "{failed} slides measure browser checks failed"
        )));
    }
    println!("slides Alt-hover measuring: gaps, zoom units, inspection only, clears and native drag survival");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_measure_pins_the_complete_original() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(handles("test-slides-measure-browser"));
        assert!(!handles("test-slides-math-morph-browser"));
        assert_eq!(normalized_hash(&root.join(SOURCE)).unwrap(), PIN);
        assert!(LABELS.contains("ed-measure-label"));
    }
}
