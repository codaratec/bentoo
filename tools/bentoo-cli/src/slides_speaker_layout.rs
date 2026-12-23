// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides speaker-layout rig.
//! The original wrapper is pinned; real mouse/keyboard input against the
//! speaker popup, splitter drags, view toggles and viewport bounds run in Chrome.
use crate::browser::{Browser, Page};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::Path,
    thread,
    time::{Duration, Instant},
};

const SOURCE: &str = "scripts/test-slides-speaker-layout-browser.mjs";
const PIN: &str = "f0838ce0ba7ae12132d18251336e4943569608a4aa38e928aa6594f299166dc7";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
const BOOT: &str = "!!window.bento?.doc && !!document.querySelector('.ed-stage-scale')";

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
            "slides speaker-layout original source changed; review its complete body before updating the pin",
        ));
    }
    let shell = root.join(SHELL);
    if !shell.is_file() {
        return Err(invalid(
            "slides packaged shell is missing; build it with bentoo build --app slides",
        ));
    }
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

fn mouse(page: &mut Page, kind: &str, x: f64, y: f64, buttons: i32) -> io::Result<()> {
    page.command(
        "Input.dispatchMouseEvent",
        json!({
            "type":kind,"x":x,"y":y,"modifiers":0,
            "button":if buttons > 0 || kind == "mouseReleased" { "left" } else { "none" },
            "buttons":buttons,"clickCount":1,"pointerType":"mouse"
        }),
    )?;
    Ok(())
}

fn click_selector(page: &mut Page, selector: &str) -> io::Result<bool> {
    let point = page.evaluate(&format!(
        "(()=>{{const e=document.querySelector({});if(!e)return null;const r=e.getBoundingClientRect();return {{x:r.x+r.width/2,y:r.y+r.height/2}}}})()",
        json!(selector)
    ))?;
    let (Some(x), Some(y)) = (point["x"].as_f64(), point["y"].as_f64()) else {
        return Ok(false);
    };
    for kind in ["mouseMoved", "mousePressed", "mouseReleased"] {
        mouse(page, kind, x, y, if kind == "mousePressed" { 1 } else { 0 })?;
    }
    thread::sleep(Duration::from_millis(150));
    Ok(true)
}

fn click_text(page: &mut Page, selector: &str, text: &str) -> io::Result<bool> {
    let point = page.evaluate(&format!(
        "(()=>{{const e=[...document.querySelectorAll({})].find((x)=>x.textContent.trim()==={});if(!e)return null;const r=e.getBoundingClientRect();return {{x:r.x+r.width/2,y:r.y+r.height/2}}}})()",
        json!(selector),
        json!(text)
    ))?;
    let (Some(x), Some(y)) = (point["x"].as_f64(), point["y"].as_f64()) else {
        return Ok(false);
    };
    for kind in ["mouseMoved", "mousePressed", "mouseReleased"] {
        mouse(page, kind, x, y, if kind == "mousePressed" { 1 } else { 0 })?;
    }
    thread::sleep(Duration::from_millis(150));
    Ok(true)
}

fn key(page: &mut Page, name: &str, code: &str, vk: u32, text: Option<&str>) -> io::Result<()> {
    let down = if text.is_some() {
        "keyDown"
    } else {
        "rawKeyDown"
    };
    for kind in [down, "keyUp"] {
        let mut params = json!({
            "type":kind,"key":name,"code":code,
            "windowsVirtualKeyCode":vk,"nativeVirtualKeyCode":vk,"modifiers":0
        });
        if kind == down {
            if let Some(value) = text {
                params["text"] = json!(value);
                params["unmodifiedText"] = json!(value);
            }
        }
        page.command("Input.dispatchKeyEvent", params)?;
    }
    Ok(())
}

fn focus(page: &mut Page, selector: &str) -> io::Result<()> {
    page.evaluate(&format!(
        "document.querySelector({})?.focus();true",
        json!(selector)
    ))?;
    Ok(())
}

fn block_http(page: &mut Page) -> io::Result<()> {
    page.command(
        "Fetch.enable",
        json!({"patterns":[
            {"urlPattern":"http://*","requestStage":"Request"},
            {"urlPattern":"https://*","requestStage":"Request"}
        ]}),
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

fn metrics(page: &mut Page) -> io::Result<(f64, f64, f64)> {
    let v = page.evaluate("(()=>{const e=document.querySelector('.sv-notes');return [e.clientWidth,e.clientHeight,e.scrollHeight]})()")?;
    let a = v.as_array().ok_or_else(|| invalid("missing .sv-notes"))?;
    Ok((
        a[0].as_f64().unwrap_or(0.0),
        a[1].as_f64().unwrap_or(0.0),
        a[2].as_f64().unwrap_or(0.0),
    ))
}

fn drag(page: &mut Page, selector: &str, dx: f64, dy: f64) -> io::Result<()> {
    let (x, y, w, h) = box_of(page, selector)?;
    let (sx, sy) = (x + w / 2.0, y + h / 2.0);
    mouse(page, "mouseMoved", sx, sy, 0)?;
    mouse(page, "mousePressed", sx, sy, 1)?;
    let down = page.evaluate("document.body.classList.contains('sv-resizing')")?;
    if down != true {
        return Err(invalid(format!("pointerdown did not start splitter drag on {selector} at ({sx:.0},{sy:.0}) in rect ({x:.0},{y:.0},{w:.0},{h:.0})")));
    }
    for i in 1..=8 {
        let t = f64::from(i) / 8.0;
        mouse(page, "mouseMoved", sx + dx * t, sy + dy * t, 1)?;
    }
    mouse(page, "mouseReleased", sx + dx, sy + dy, 0)?;
    thread::sleep(Duration::from_millis(150));
    Ok(())
}

fn visible(page: &mut Page, selector: &str) -> io::Result<bool> {
    Ok(page.evaluate(&format!(
        "(()=>{{const e=document.querySelector({});return !!(e&&e.offsetParent&&getComputedStyle(e).visibility!=='hidden')}})()",
        json!(selector)
    ))? == true)
}

fn view_open(page: &mut Page) -> io::Result<bool> {
    Ok(page.evaluate("!!document.querySelector('.sv-view')?.open")? == true)
}

fn toggle(page: &mut Page, name: &str, on: bool) -> io::Result<()> {
    if !view_open(page)? {
        let _ = click_selector(page, ".sv-view summary")?;
    }
    let selector = format!(".sv-view input[value=\"{name}\"]");
    let checked = page.evaluate(&format!(
        "document.querySelector({})?.checked??false",
        json!(selector)
    ))? == true;
    if checked != on {
        let _ = click_selector(page, &selector)?;
    }
    Ok(())
}

fn counter(page: &mut Page) -> io::Result<String> {
    Ok(page
        .evaluate("document.querySelector('.sv-count')?.textContent??''")?
        .as_str()
        .unwrap_or("")
        .to_string())
}

fn is_black(page: &mut Page) -> io::Result<bool> {
    Ok(page.evaluate(
        "document.querySelector('.sv-btn[data-nav=\"black\"]')?.classList.contains('active')",
    )? == true)
}

fn viewport(page: &mut Page, width: u32, height: u32) -> io::Result<()> {
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":width,"height":height,"deviceScaleFactor":1,"mobile":false}),
    )?;
    Ok(())
}

pub fn handles(command: &str) -> bool {
    command == "test-slides-speaker-layout-browser"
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
    let mut errors = Vec::new();

    for (width, height) in [(1280, 720), (1200, 900)] {
        let mut page = browser.page()?;
        page.command("Page.enable", json!({}))?;
        page.command("Page.bringToFront", json!({}))?;
        page.command("Runtime.enable", json!({}))?;
        page.command(
            "Emulation.setDeviceMetricsOverride",
            json!({"width":1440,"height":1000,"deviceScaleFactor":1,"mobile":false}),
        )?;
        block_http(&mut page)?;
        page.command("Page.navigate", json!({"url":shell}))?;
        page.wait(BOOT)?;
        let load = format!(
            r#"(()=>{{const doc=JSON.parse(JSON.stringify(window.bento.doc));doc.size={size};doc.slides=[0,1,2].map((n)=>({{
                id:'slide-'+n,background:'#fff',elements:[{{id:'title-'+n,type:'text',x:80,y:80,w:500,h:80,rotation:0,opacity:1,
                html:'Slide '+(n+1),fontSize:40,color:'#1e2a3a',align:'left'}}],
                notes:Array.from({{length:12}},(_,i)=>'Point '+(i+1)+': leave enough room for the speaker to read these notes at a glance.').join(' ')
            }}));return !!window.bento.loadDoc(JSON.stringify(doc))}})()"#,
            size = json!({"width":width,"height":height})
        );
        page.evaluate(&load)?;
        thread::sleep(Duration::from_millis(400));
        let original = page
            .evaluate("JSON.stringify(window.bento.doc)")?
            .as_str()
            .unwrap_or("")
            .to_string();
        let main_id = page.target_id()?;
        let _ = click_selector(&mut page, ".ed-present-pill .ed-pill-caret")?;
        let _ = click_text(
            &mut page,
            ".ed-present-pill .ed-menu *",
            "Open speaker view",
        )?;
        let mut sp = browser.wait_for_popup("", &main_id, 15)?;
        block_http(&mut sp)?;
        viewport(&mut sp, 1200, 800)?;
        let start = |p: &mut Page, s: &mut Page| -> io::Result<()> {
            let _ = click_selector(p, ".ed-present-pill .ed-pill-caret")?;
            let _ = click_text(p, ".ed-present-pill .ed-menu *", "Present in this tab")?;
            let until = Instant::now() + Duration::from_secs(5);
            while Instant::now() < until {
                if s.evaluate("!!document.querySelector('.sv-view summary')")? == true {
                    return Ok(());
                }
                thread::sleep(Duration::from_millis(50));
            }
            Err(invalid("speaker view did not start"))
        };
        start(&mut page, &mut sp)?;
        let until = Instant::now() + Duration::from_secs(5);
        while Instant::now() < until {
            if sp.evaluate("(document.querySelector('.sv-nextbox .sv-frame')?.getBoundingClientRect().height??0)>0")? == true {
                break;
            }
            thread::sleep(Duration::from_millis(50));
        }
        let (iw, ih, iscroll) = metrics(&mut sp)?;
        check(
            &mut results,
            iscroll > ih,
            format!("{width}:{height}: the fixture starts with overflowing notes"),
        );
        let count = counter(&mut sp)?;
        check(
            &mut results,
            box_of(&mut sp, ".sv-nextbox .sv-frame")?.3 > 100.0,
            "Next preview is visible before any layout interaction",
        );
        drag(&mut sp, ".sv-splitter-columns", -250.0, 0.0)?;
        drag(&mut sp, ".sv-splitter-rows", 0.0, -100.0)?;
        let (rw, rh, _) = metrics(&mut sp)?;
        check(
            &mut results,
            rw > iw + 200.0 && rh > ih + 80.0,
            format!("both mouse drags increase the notes area ({iw:.0}×{ih:.0} → {rw:.0}×{rh:.0})"),
        );
        focus(&mut sp, ".sv-splitter-columns")?;
        key(&mut sp, "ArrowLeft", "ArrowLeft", 37, None)?;
        let (kw, _, _) = metrics(&mut sp)?;
        check(
            &mut results,
            kw > rw + 10.0,
            "keyboard splitter resizing changes rendered geometry",
        );
        focus(&mut sp, ".sv-splitter-rows")?;
        key(&mut sp, "b", "KeyB", 66, Some("b"))?;
        check(
            &mut results,
            is_black(&mut sp)?,
            "presenter shortcuts still work with a focused splitter",
        );
        key(&mut sp, "b", "KeyB", 66, Some("b"))?;
        let (sw, sh, _) = metrics(&mut sp)?;
        toggle(&mut sp, "next", false)?;
        check(
            &mut results,
            !visible(&mut sp, ".sv-splitter-rows")? && metrics(&mut sp)?.1 > sh + 40.0,
            "hiding Next reclaims its space and hides its splitter",
        );
        toggle(&mut sp, "current", false)?;
        toggle(&mut sp, "rail", false)?;
        let (nw, nh, nscroll) = metrics(&mut sp)?;
        check(
            &mut results,
            nw > 1100.0 && nh > 650.0 && nscroll <= nh,
            "notes-only view shows the full fixture without scrolling",
        );
        focus(&mut sp, ".sv-view input[value=\"rail\"]")?;
        key(&mut sp, " ", "Space", 32, Some(" "))?;
        check(
            &mut results,
            visible(&mut sp, ".sv-rail")? && counter(&mut sp)? == count,
            "Space toggles a View checkbox without navigating",
        );
        toggle(&mut sp, "current", true)?;
        toggle(&mut sp, "next", true)?;
        let (stw, sth, _) = metrics(&mut sp)?;
        check(
            &mut results,
            (stw - sw).abs() < 2.0 && (sth - sh).abs() < 2.0,
            "restoring panes preserves the chosen proportions",
        );
        key(&mut sp, "Escape", "Escape", 27, None)?;
        check(&mut results, !view_open(&mut sp)?, "Escape closes View");

        let next_before = box_of(&mut sp, ".sv-nextbox .sv-frame")?.3;
        toggle(&mut sp, "notes", false)?;
        check(
            &mut results,
            !visible(&mut sp, ".sv-notes-wrap")? && !visible(&mut sp, ".sv-splitter-rows")?
                && box_of(&mut sp, ".sv-nextbox .sv-frame")?.3 > next_before + 40.0,
            format!("hiding notes gives the next preview more space and hides its divider ({:.0} → {:.0}, notes {} rows {})",
                next_before, box_of(&mut sp, ".sv-nextbox .sv-frame")?.3,
                visible(&mut sp, ".sv-notes-wrap")?, visible(&mut sp, ".sv-splitter-rows")?),
        );
        toggle(&mut sp, "next", false)?;
        check(
            &mut results,
            !visible(&mut sp, ".sv-side")?
                && !visible(&mut sp, ".sv-splitter-columns")?
                && box_of(&mut sp, ".sv-current")?.2 > 1100.0,
            "hiding notes and Next gives the current preview the full width",
        );
        toggle(&mut sp, "current", false)?;
        check(
            &mut results,
            visible(&mut sp, ".sv-view summary")?,
            "View stays available with all content panes hidden",
        );
        toggle(&mut sp, "next", true)?;
        check(
            &mut results,
            box_of(&mut sp, ".sv-next-wrap")?.2 > 1100.0,
            "the next preview can fill the content area on its own",
        );
        toggle(&mut sp, "current", true)?;
        toggle(&mut sp, "notes", true)?;
        let (wt, ht, _) = metrics(&mut sp)?;
        check(
            &mut results,
            (wt - sw).abs() < 2.0 && (ht - sh).abs() < 2.0,
            "restoring notes and previews recovers the chosen proportions",
        );
        key(&mut sp, "Escape", "Escape", 27, None)?;

        let _ = click_selector(&mut sp, ".sv-btn[data-nav=\"next\"]")?;
        let middle = counter(&mut sp)?;
        check(
            &mut results,
            middle.starts_with("2 /"),
            "the splitter key check starts on a middle slide",
        );
        let mut leaked = Vec::new();
        for selector in [".sv-splitter-columns", ".sv-splitter-rows"] {
            for (name, code, vk) in [
                ("ArrowLeft", "ArrowLeft", 37),
                ("ArrowRight", "ArrowRight", 39),
                ("Home", "Home", 36),
                ("End", "End", 35),
            ] {
                focus(&mut sp, selector)?;
                key(&mut sp, name, code, vk, None)?;
                let now = counter(&mut sp)?;
                if now != middle {
                    leaked.push(format!("{selector} {name}: {now}"));
                    sp.evaluate("['first','next'].forEach((k)=>document.querySelector(`.sv-btn[data-nav=\"${k}\"]`).click());true")?;
                }
            }
        }
        check(
            &mut results,
            leaked.is_empty(),
            format!(
                "splitter keys do not move the presentation{}",
                if leaked.is_empty() {
                    String::new()
                } else {
                    format!(": {}", leaked.join("; "))
                }
            ),
        );
        let _ = click_selector(&mut sp, ".sv-btn[data-nav=\"prev\"]")?;

        for (vw, vh) in [(1600, 900), (400, 700), (900, 400), (700, 600)] {
            viewport(&mut sp, vw, vh)?;
            let until = Instant::now() + Duration::from_secs(5);
            while Instant::now() < until {
                if sp.evaluate(
                    "(()=>{const n=document.querySelector('.sv-notes'),p=document.querySelector('.sv-notes-wrap'),s=document.querySelector('.sv-side');return n.clientWidth>=120&&p.clientHeight>=Math.min(80,s.clientHeight*0.3)})()",
                )? == true {
                    break;
                }
                thread::sleep(Duration::from_millis(50));
            }
            for selector in [".sv-splitter-columns", ".sv-splitter-rows"] {
                focus(&mut sp, selector)?;
                key(&mut sp, "Home", "Home", 36, None)?;
                key(&mut sp, "End", "End", 35, None)?;
            }
            let bounds = sp.evaluate(&format!(
                r#"(()=>{{const rect=(s)=>document.querySelector(s).getBoundingClientRect();const notes=rect('.sv-notes'),rail=rect('.sv-rail');
                    return notes.width>0&&notes.height>0&&notes.right<=innerWidth+1&&notes.bottom<=rail.top+1
                    &&['.sv-current .sv-frame','.sv-nextbox .sv-frame'].every((s)=>{{const b=rect(s),pane=rect(s.startsWith('.sv-current')?'.sv-current':'.sv-nextbox'),text=document.querySelector(s+' [data-el-id]').getBoundingClientRect();
                    return b.width>0&&b.bottom<=pane.bottom+1&&b.right<=pane.right+1&&Math.abs(text.width-500*b.width/{width})<1}})}})()"#,
                width = width
            ))? == true;
            check(
                &mut results,
                bounds,
                format!("previews fit and notes stay usable at {vw}×{vh}, even at splitter limits"),
            );
        }

        let _ = click_selector(&mut sp, ".sv-view summary")?;
        key(&mut sp, "Escape", "Escape", 27, None)?;
        check(
            &mut results,
            !view_open(&mut sp)?,
            "Escape closes View before the clicker check",
        );
        key(&mut sp, "ArrowRight", "ArrowRight", 39, None)?;
        check(
            &mut results,
            counter(&mut sp)?.starts_with("2 /"),
            "after View closes with Escape, ArrowRight advances the show",
        );
        key(&mut sp, "b", "KeyB", 66, Some("b"))?;
        check(
            &mut results,
            is_black(&mut sp)?,
            "after View closes with Escape, B toggles the black screen",
        );
        key(&mut sp, "b", "KeyB", 66, Some("b"))?;
        key(&mut sp, "ArrowLeft", "ArrowLeft", 37, None)?;
        let _ = click_selector(&mut sp, ".sv-view summary")?;
        let _ = click_selector(&mut sp, ".sv-view summary")?;
        key(&mut sp, "ArrowRight", "ArrowRight", 39, None)?;
        check(
            &mut results,
            counter(&mut sp)?.starts_with("2 /"),
            "after View closes with a click, ArrowRight advances the show",
        );
        let _ = click_selector(&mut sp, ".sv-btn[data-nav=\"first\"]")?;
        let _ = click_selector(&mut sp, ".sv-btn[data-nav=\"next\"]")?;
        check(
            &mut results,
            counter(&mut sp)?.starts_with("2 /"),
            "normal slide navigation still works",
        );
        check(
            &mut results,
            page.evaluate("JSON.stringify(window.bento.doc)")?
                .as_str()
                .unwrap_or("")
                == original,
            "layout choices leave the document byte-identical",
        );

        toggle(&mut sp, "next", false)?;
        toggle(&mut sp, "notes", false)?;
        key(&mut page, "Escape", "Escape", 27, None)?;
        let until = Instant::now() + Duration::from_secs(5);
        while Instant::now() < until {
            if sp.evaluate("!!document.querySelector('.sv-idle')")? == true {
                break;
            }
            thread::sleep(Duration::from_millis(50));
        }
        start(&mut page, &mut sp)?;
        check(
            &mut results,
            !visible(&mut sp, ".sv-next-wrap")?
                && !visible(&mut sp, ".sv-notes-wrap")?
                && !visible(&mut sp, ".sv-side")?,
            "visibility choices, including hidden notes, survive restarting a show",
        );
        errors.extend(exceptions(&mut page));
        errors.extend(exceptions(&mut sp));
        sp.command("Page.close", json!({}))?;
        page.command("Page.close", json!({}))?;
    }
    check(
        &mut results,
        errors.is_empty(),
        format!(
            "no page errors{}",
            if errors.is_empty() {
                String::new()
            } else {
                format!(": {}", errors.join("; "))
            }
        ),
    );

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let total = results.len();
    if machine {
        println!(
            "{}",
            json!({"command":"test-slides-speaker-layout-browser","passed":passed,"checks":total,"failures":total-passed})
        );
    }
    println!("\n{passed}/{total} checks passed");
    if passed != total {
        return Err(invalid(format!("{} checks failed", total - passed)));
    }
    Ok(())
}
