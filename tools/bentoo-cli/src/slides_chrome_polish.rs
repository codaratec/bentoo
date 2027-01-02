// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides Chrome-polish browser rig.
//! The original wrapper is pinned; every drag, hover, keystroke, tab switch,
//! token edit and speaker popup runs in Chrome over CDP against the packaged
//! shell, with the exact DOM and geometry assertions of the original.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path, thread, time::Duration};

const SOURCE: &str = "scripts/test-slides-chrome-polish-browser.mjs";
const PIN: &str = "0a9a2ce35fbdd9bab263fab24b4a67eeda1014332fb95180724e026e0aff3eb2";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
const BOOT: &str = "!!window.bento?.doc && !!document.querySelector('.ed-props .ed-tabs')";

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

fn approve(root: &Path) -> io::Result<String> {
    if normalized_hash(&root.join(SOURCE))? != PIN {
        return Err(invalid(
            "slides chrome polish original source changed; review its complete body before updating the pin",
        ));
    }
    let shell = root.join(SHELL).canonicalize().map_err(|_| {
        invalid("slides packaged shell is missing; build it with bentoo build --app slides")
    })?;
    Ok(reqwest::Url::from_file_path(&shell)
        .map_err(|_| invalid("invalid slides shell path"))?
        .to_string())
}

fn check(results: &mut Vec<(bool, String)>, condition: bool, message: impl Into<String>) {
    let message = message.into();
    println!("  {}    {}", if condition { "ok" } else { "FAIL" }, message);
    results.push((condition, message));
}

fn sleep(millis: u64) {
    thread::sleep(Duration::from_millis(millis));
}

fn rect(id: &str, x: u32, extra: Value) -> Value {
    let mut v = json!({
        "id": id, "type": "shape", "shape": "rect", "x": x, "y": 100,
        "w": 200, "h": 100, "rotation": 0, "opacity": 1,
        "fill": "#ff0000", "stroke": "transparent", "strokeWidth": 0, "radius": 0
    });
    if let (Some(obj), Some(extra)) = (v.as_object_mut(), extra.as_object()) {
        for (k, val) in extra {
            obj.insert(k.clone(), val.clone());
        }
    }
    v
}

fn slide(id: &str, elements: Vec<Value>, extra: Value) -> Value {
    let mut v = json!({
        "id": id, "background": "#ffffff", "transition": "none", "notes": "", "elements": elements
    });
    if let (Some(obj), Some(extra)) = (v.as_object_mut(), extra.as_object()) {
        for (k, val) in extra {
            obj.insert(k.clone(), val.clone());
        }
    }
    v
}

struct Open {
    _browser: Browser,
    page: Page,
}

impl Open {
    fn exceptions(&mut self) -> Vec<String> {
        self.page
            .take_events()
            .into_iter()
            .filter(|event| event["method"] == "Runtime.exceptionThrown")
            .map(|event| {
                event["params"]["exceptionDetails"]["exception"]["description"]
                    .as_str()
                    .or_else(|| event["params"]["exceptionDetails"]["text"].as_str())
                    .unwrap_or("page error")
                    .split('\n')
                    .next()
                    .unwrap_or("page error")
                    .to_string()
            })
            .collect()
    }
}

fn open(
    shell_url: &str,
    locale: &str,
    width: u32,
    slides: Option<&Value>,
    storage: &[(&str, String)],
) -> io::Result<Open> {
    let browser = Browser::launch()?;
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command("Page.bringToFront", json!({}))?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":width,"height":900,"deviceScaleFactor":1,"mobile":false}),
    )?;
    page.command("Emulation.setLocaleOverride", json!({"locale":locale}))?;
    let lang = locale.split('-').next().unwrap_or("en");
    let mut init = format!(
        "try{{localStorage.setItem('bento-slideshow-started','1');localStorage.setItem('bento-lang',{});",
        json!(lang)
    );
    for (key, value) in storage {
        init.push_str(&format!(
            "localStorage.setItem({},{});",
            json!(key),
            json!(value)
        ));
    }
    init.push_str(&format!(
        "}}catch(e){{}}try{{Object.defineProperty(navigator,'language',{{configurable:true,get:()=>{}}});Object.defineProperty(navigator,'languages',{{configurable:true,get:()=>[{}]}})}}catch(e){{}}",
        json!(locale),
        json!(locale)
    ));
    page.command(
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source":init}),
    )?;
    page.set_mock_routes(vec![])?;
    let nav = page.command("Page.navigate", json!({"url":shell_url}))?;
    if !nav["errorText"].is_null() {
        return Err(invalid(format!("navigation failed: {}", nav["errorText"])));
    }
    page.wait(BOOT)?;
    if let Some(slides) = slides {
        page.evaluate(&format!(
            "(()=>{{const d=JSON.parse(JSON.stringify(window.bento.doc));d.slides={};delete d.theme.palette;delete d.theme.tokens;window.bento.loadDoc(JSON.stringify(d));return true}})()",
            slides
        ))?;
        sleep(400);
    }
    Ok(Open { _browser: browser, page })
}

fn mouse(page: &mut Page, kind: &str, x: f64, y: f64, buttons: i32, modifiers: u32) -> io::Result<()> {
    page.command(
        "Input.dispatchMouseEvent",
        json!({
            "type":kind,"x":x,"y":y,"modifiers":modifiers,
            "button":if buttons > 0 || kind == "mouseReleased" { "left" } else { "none" },
            "buttons":buttons,"clickCount":1,"pointerType":"mouse"
        }),
    )?;
    Ok(())
}

fn move_steps(
    page: &mut Page,
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
    steps: u32,
    buttons: i32,
) -> io::Result<()> {
    for i in 1..=steps {
        let t = f64::from(i) / f64::from(steps);
        mouse(page, "mouseMoved", x0 + (x1 - x0) * t, y0 + (y1 - y0) * t, buttons, 0)?;
    }
    Ok(())
}

fn box_of_expr(page: &mut Page, expr: &str) -> io::Result<Option<(f64, f64, f64, f64)>> {
    let value = page.evaluate(&format!(
        "(()=>{{const e={expr};if(!e)return null;const r=e.getBoundingClientRect();return [r.x,r.y,r.width,r.height]}})()"
    ))?;
    let Some(arr) = value.as_array() else {
        return Ok(None);
    };
    Ok(Some((
        arr[0].as_f64().unwrap_or(0.0),
        arr[1].as_f64().unwrap_or(0.0),
        arr[2].as_f64().unwrap_or(0.0),
        arr[3].as_f64().unwrap_or(0.0),
    )))
}

fn box_of(page: &mut Page, selector: &str) -> io::Result<Option<(f64, f64, f64, f64)>> {
    box_of_expr(page, &format!("document.querySelector({})", json!(selector)))
}

fn click_at(page: &mut Page, x: f64, y: f64) -> io::Result<()> {
    mouse(page, "mouseMoved", x, y, 0, 0)?;
    mouse(page, "mousePressed", x, y, 1, 0)?;
    mouse(page, "mouseReleased", x, y, 0, 0)?;
    Ok(())
}

fn click_expr(page: &mut Page, expr: &str, after: u64) -> io::Result<bool> {
    let Some((x, y, w, h)) = box_of_expr(page, expr)? else {
        return Ok(false);
    };
    click_at(page, x + w / 2.0, y + h / 2.0)?;
    sleep(after);
    Ok(true)
}

fn click_selector(page: &mut Page, selector: &str, after: u64) -> io::Result<bool> {
    click_expr(page, &format!("document.querySelector({})", json!(selector)), after)
}

fn click_nth(page: &mut Page, selector: &str, n: usize, after: u64) -> io::Result<bool> {
    click_expr(
        page,
        &format!("document.querySelectorAll({})[{n}]", json!(selector)),
        after,
    )
}

fn click_text(page: &mut Page, selector: &str, needle: &str, after: u64) -> io::Result<bool> {
    click_expr(
        page,
        &format!(
            "[...document.querySelectorAll({})].find((e)=>e.textContent.includes({}))",
            json!(selector),
            json!(needle)
        ),
        after,
    )
}

fn drag_expr(page: &mut Page, expr: &str, dx: f64, dy: f64, steps: u32, after: u64) -> io::Result<bool> {
    let Some((x, y, w, h)) = box_of_expr(page, expr)? else {
        return Ok(false);
    };
    let (sx, sy) = (x + w / 2.0, y + h / 2.0);
    mouse(page, "mouseMoved", sx, sy, 0, 0)?;
    mouse(page, "mousePressed", sx, sy, 1, 0)?;
    move_steps(page, sx, sy, sx + dx, sy + dy, steps, 1)?;
    mouse(page, "mouseReleased", sx + dx, sy + dy, 0, 0)?;
    sleep(after);
    Ok(true)
}

fn raw_key(page: &mut Page, name: &str, code: &str, vk: u32, modifiers: u32) -> io::Result<()> {
    for kind in ["rawKeyDown", "keyUp"] {
        page.command(
            "Input.dispatchKeyEvent",
            json!({
                "type":kind,"key":name,"code":code,
                "windowsVirtualKeyCode":vk,"nativeVirtualKeyCode":vk,
                "modifiers":if kind == "rawKeyDown" { modifiers } else { 0 }
            }),
        )?;
    }
    Ok(())
}

fn char_key(page: &mut Page, name: &str, code: &str, vk: u32, modifiers: u32, text: &str) -> io::Result<()> {
    for kind in ["keyDown", "keyUp"] {
        let mut params = json!({
            "type":kind,"key":name,"code":code,
            "windowsVirtualKeyCode":vk,"nativeVirtualKeyCode":vk,
            "modifiers":if kind == "keyDown" { modifiers } else { 0 }
        });
        if kind == "keyDown" {
            params["text"] = json!(text);
            params["unmodifiedText"] = json!(text);
        }
        page.command("Input.dispatchKeyEvent", params)?;
    }
    Ok(())
}

fn fill_expr(page: &mut Page, selector: &str, text: &str) -> io::Result<bool> {
    let ok = page.evaluate(&format!(
        "(()=>{{const e=document.querySelector({});if(!e)return false;e.focus();e.select?.();return true}})()",
        json!(selector)
    ))? == true;
    if !ok {
        return Ok(false);
    }
    page.command("Input.insertText", json!({"text":text}))?;
    Ok(true)
}

fn count(page: &mut Page, selector: &str) -> io::Result<u64> {
    Ok(page
        .evaluate(&format!("document.querySelectorAll({}).length", json!(selector)))?
        .as_u64()
        .unwrap_or(0))
}

fn text_of(page: &mut Page, selector: &str) -> io::Result<String> {
    Ok(page
        .evaluate(&format!("document.querySelector({})?.textContent??''", json!(selector)))?
        .as_str()
        .unwrap_or("")
        .to_string())
}

fn attr_of(page: &mut Page, selector: &str, name: &str) -> io::Result<Option<String>> {
    Ok(page
        .evaluate(&format!(
            "document.querySelector({})?.getAttribute({})??null",
            json!(selector),
            json!(name)
        ))?
        .as_str()
        .map(str::to_string))
}

fn order(page: &mut Page) -> io::Result<String> {
    Ok(page
        .evaluate("JSON.stringify(window.bento.doc.slides.map((s)=>s.id))")?
        .as_str()
        .unwrap_or("")
        .to_string())
}

fn section_drag(shell: &str, results: &mut Vec<(bool, String)>) -> io::Result<()> {
    let deck = json!([
        slide("a", vec![], json!({})),
        slide("b", vec![], json!({})),
        slide("b1", vec![], json!({"stateOf":"b"})),
        slide("c", vec![], json!({})),
        slide("d", vec![], json!({})),
    ]);
    let mut o = open(shell, "en-US", 1440, Some(&deck), &[])?;
    let p = &mut o.page;
    let thumb = |i: usize| format!("document.querySelector('.ed-thumbs .ed-thumb[data-index=\"{i}\"]')");
    let line = |p: &mut Page| -> io::Result<Value> {
        p.evaluate("(()=>{const g=document.querySelector('.ed-thumbs .ed-insertgap.drop');if(!g)return null;const cs=getComputedStyle(g,'::before');return {at:g.getAttribute('data-at'),h:parseFloat(cs.height),bg:cs.backgroundColor,op:getComputedStyle(g).opacity,vis:getComputedStyle(g).visibility}})()")
    };
    let a = box_of_expr(p, &thumb(0))?.ok_or_else(|| invalid("missing thumb 0"))?;
    mouse(p, "mouseMoved", a.0 + a.2 / 2.0, a.1 + a.3 / 2.0, 0, 0)?;
    mouse(p, "mousePressed", a.0 + a.2 / 2.0, a.1 + a.3 / 2.0, 1, 0)?;
    let b = box_of_expr(p, &thumb(1))?.ok_or_else(|| invalid("missing thumb 1"))?;
    move_steps(p, a.0 + a.2 / 2.0, a.1 + a.3 / 2.0, b.0 + b.2 / 2.0, b.1 + b.3 * 0.8, 6, 1)?;
    sleep(80);
    let l = line(p)?;
    check(results, l["at"] == "3", format!("below b's middle the line sits after b and its state (before c) — at {}", l["at"]));
    let h = l["h"].as_f64().unwrap_or(0.0);
    check(results, h >= 3.0 && l["op"] == "1" && l["vis"] == "visible", format!("and it is a thick, visible line ({h}px)"));
    let accent = p.evaluate("getComputedStyle(document.documentElement).getPropertyValue('--accent').trim()")?
        .as_str().unwrap_or("").to_string();
    let bg = l["bg"].as_str().unwrap_or("").to_string();
    check(results, bg != "rgba(0, 0, 0, 0)", format!("in a solid colour ({bg}; accent {accent})"));
    let d4 = box_of_expr(p, &thumb(4))?.ok_or_else(|| invalid("missing thumb 4"))?;
    move_steps(p, b.0 + b.2 / 2.0, b.1 + b.3 * 0.8, d4.0 + d4.2 / 2.0, d4.1 + d4.3 * 0.2, 6, 1)?;
    sleep(80);
    let l = line(p)?;
    check(results, l["at"] == "4", format!("above d's middle it moves to before d — at {}", l["at"]));
    let a2 = box_of_expr(p, &thumb(0))?.ok_or_else(|| invalid("missing thumb 0"))?;
    move_steps(p, d4.0 + d4.2 / 2.0, d4.1 + d4.3 * 0.2, a2.0 + a2.2 / 2.0, a2.1 + a2.3 * 0.3, 8, 1)?;
    sleep(80);
    let l0 = line(p)?;
    check(results, l0.is_null(), format!("over its own place there is no line (the drop would change nothing) — {l0}"));
    let d = box_of_expr(p, &thumb(4))?.ok_or_else(|| invalid("missing thumb 4"))?;
    move_steps(p, a2.0 + a2.2 / 2.0, a2.1 + a2.3 * 0.3, d.0 + d.2 / 2.0, d.1 + d.3 * 0.9, 6, 1)?;
    sleep(80);
    let l = line(p)?;
    check(results, l["at"] == "5", format!("below the last slide's middle the line is at the end — at {}", l["at"]));
    mouse(p, "mouseReleased", d.0 + d.2 / 2.0, d.1 + d.3 * 0.9, 0, 0)?;
    sleep(300);
    let got = order(p)?;
    check(results, got == r#"["b","b1","c","d","a"]"#, format!("the drop lands at the end ({got})"));
    check(results, line(p)?.is_null() && count(p, ".ed-thumbs-dragging")? == 0, "and the line is gone");
    let errors = o.exceptions();
    check(results, errors.is_empty(), format!("no page errors{}", if errors.is_empty() { String::new() } else { format!(": {}", errors.join(" | ")) }));
    Ok(())
}

const BARS: &str = "(()=>[...document.querySelectorAll('.ed-sidebar .ed-icon-tabs, .ed-props .ed-icon-tabs, .ed-props .ed-tabs')].filter((b,i,a)=>a.indexOf(b)===i).map((bar)=>{const r=bar.getBoundingClientRect();const panel=bar.closest('.ed-sidebar, .ed-props').getBoundingClientRect();const tabs=[...bar.querySelectorAll(':scope > button')].map((b)=>{const br=b.getBoundingClientRect();const n=b.querySelector('.ed-tab-name');const shown=!!n&&getComputedStyle(n).display!=='none';return {l:br.left,r:br.right,on:b.getAttribute('aria-selected')==='true',glyph:!!b.querySelector('svg'),shown,cut:shown&&n.scrollWidth>n.clientWidth+1,named:!!(b.getAttribute('aria-label')||b.title)}});return {side:!!bar.closest('.ed-sidebar'),w:Math.round(panel.width),l:r.left,r:r.right,tabs}}))()";

fn section_narrow_tabs(shell: &str, results: &mut Vec<(bool, String)>) -> io::Result<()> {
    for locale in ["en-US", "pt-BR", "de-DE"] {
        let mut o = open(shell, locale, 1280, None, &[])?;
        let p = &mut o.page;
        p.evaluate("document.querySelector('.ed-stage-scale [data-el-id]')?.dispatchEvent(new MouseEvent('click',{bubbles:true}));true")?;
        sleep(300);
        for (i, dx) in [(0, -600.0), (1, 600.0)] {
            drag_expr(p, &format!("document.querySelectorAll('.ed-resizer')[{i}]"), dx, 0.0, 8, 250)?;
        }
        let bars = p.evaluate(BARS)?.as_array().cloned().unwrap_or_default();
        check(results, bars.len() == 2, format!("{locale}: one icon-tab bar on each side ({})", bars.len()));
        for bar in bars {
            let where_ = format!("{locale} {} tabs at {}px", if bar["side"] == true { "side" } else { "inspector" }, bar["w"]);
            let w = bar["w"].as_f64().unwrap_or(0.0);
            let tabs = bar["tabs"].as_array().cloned().unwrap_or_default();
            let nums = |t: &Value, key: &str| t[key].as_f64().unwrap_or(0.0);
            let l = bar["l"].as_f64().unwrap_or(0.0);
            let r = bar["r"].as_f64().unwrap_or(0.0);
            check(results, w > 0.0 && w < 400.0, format!("{where_}: the drag stopped at the panel's minimum"));
            check(results, tabs.iter().all(|t| t["glyph"] == true), format!("{where_}: every tab has its glyph"));
            let inside = tabs.iter().all(|t| nums(t, "l") >= l - 0.5 && nums(t, "r") <= r + 0.5)
                && tabs.iter().enumerate().all(|(i, t)| i == 0 || nums(t, "l") >= nums(&tabs[i - 1], "r") - 0.5);
            check(results, inside, format!("{where_}: no tab over another or outside the bar"));
            let sel = tabs.iter().find(|t| t["on"] == true);
            check(results, sel.is_some_and(|t| t["shown"] == true && t["cut"] == false), format!("{where_}: the chosen tab's name shows whole"));
            let others: Vec<&Value> = tabs.iter().filter(|t| t["on"] != true).collect();
            let named = others.iter().all(|t| t["shown"] == true && t["cut"] == false)
                || others.iter().all(|t| t["shown"] != true);
            check(results, named, format!("{where_}: the other tabs are all named or all glyphs — never a cut word"));
            check(results, tabs.iter().all(|t| t["named"] == true), format!("{where_}: every tab keeps its full name for the hint and screen readers"));
        }
    }
    let mut o = open(shell, "pt-BR", 1440, None, &[])?;
    let p = &mut o.page;
    let tabs = p.evaluate("[...document.querySelectorAll('.ed-props .ed-tabs > button')].map((b)=>({glyph:!!b.querySelector('svg'),on:b.getAttribute('aria-selected')==='true',name:getComputedStyle(b.querySelector('.ed-tab-name')??b).display!=='none'}))")?
        .as_array().cloned().unwrap_or_default();
    check(results, tabs.len() == 3 && tabs.iter().all(|t| t["glyph"] == true), "the inspector tabs carry glyphs, like the side column");
    let named = tabs.iter().find(|t| t["on"] == true).is_some_and(|t| t["name"] == true)
        && (tabs.iter().all(|t| t["name"] == true) || tabs.iter().filter(|t| t["name"] == true).count() == 1);
    check(results, named, "the chosen tab says its name; the others all do or none do");
    let eb = box_of_expr(p, "[...document.querySelectorAll('.ed-resizer')].at(-1)")?
        .ok_or_else(|| invalid("missing resize edge"))?;
    let y = (eb.1 + 24.0).round() as i64;
    mouse(p, "mouseMoved", eb.0 + eb.2 / 2.0, eb.1 + 24.0, 0, 0)?;
    sleep(800);
    let over = p.evaluate(&format!(
        "(()=>{{const y={y};const t=document.querySelector('.ed-tip:not([hidden])')?.getBoundingClientRect();if(!t)return 'no hint';if(t.top<0)return `off the top of the window (${{Math.round(t.top)}})`;if(Math.abs((t.top+t.bottom)/2-y)>30)return `away from the pointer (${{Math.round(t.top)}}–${{Math.round(t.bottom)}}, pointer ${{y}})`;const hit=[...document.querySelectorAll('.ed-tabs')].find((bar)=>{{const r=bar.getBoundingClientRect();return t.left<r.right&&t.right>r.left&&t.top<r.bottom&&t.bottom>r.top}});return hit?`over the tabs (tip ${{Math.round(t.left)}}..${{Math.round(t.right)}} x ${{Math.round(t.top)}}..${{Math.round(t.bottom)}}, bar ${{Math.round(hit.getBoundingClientRect().left)}}..${{Math.round(hit.getBoundingClientRect().right)}} x ${{Math.round(hit.getBoundingClientRect().top)}}..${{Math.round(hit.getBoundingClientRect().bottom)}})`:'clear'}})()"
    ))?.as_str().unwrap_or("").to_string();
    check(results, over == "clear", format!("the resize edge's hint sits beside the pointer, clear of the tabs ({over})"));
    Ok(())
}

fn pill_off(p: &mut Page) -> io::Result<Value> {
    p.evaluate("[...document.querySelectorAll('.ed-sidebar .ed-icon-tabs, .ed-props .ed-icon-tabs')].map((bar)=>{const on=bar.querySelector(':scope > [aria-selected=\"true\"]');const ps=getComputedStyle(bar,'::before');const m=/matrix\\(([^)]+)\\)/.exec(ps.transform);const x=m?parseFloat(m[1].split(',')[4]):0;const b=bar.getBoundingClientRect(),r=on.getBoundingClientRect();return {side:bar.closest('.ed-sidebar')?'side':'inspector',dx:Math.abs(b.left+bar.clientLeft+x-r.left),dw:Math.abs(parseFloat(ps.width)-r.width)}})")
}

fn pill_fine(rs: &Value) -> (bool, String) {
    let items = rs.as_array().cloned().unwrap_or_default();
    let fine = items.len() == 2 && items.iter().all(|r| r["dx"].as_f64().unwrap_or(999.0) <= 0.5 && r["dw"].as_f64().unwrap_or(999.0) <= 0.5);
    let say = items.iter().map(|r| format!("{} ±{:.1}/{:.1}", r["side"].as_str().unwrap_or("?"), r["dx"].as_f64().unwrap_or(0.0), r["dw"].as_f64().unwrap_or(0.0))).collect::<Vec<_>>().join(", ");
    (fine, say)
}

fn section_pill(shell: &str, results: &mut Vec<(bool, String)>) -> io::Result<()> {
    for locale in ["en-US", "pt-BR", "de-DE"] {
        for (w, panels) in [
            ("narrow", json!({"left":110,"right":190})),
            ("default", json!({"left":232,"right":264})),
            ("wide", json!({"left":330,"right":440})),
        ] {
            let mut o = open(shell, locale, 1440, None, &[("bento-ed-panels", panels.to_string())])?;
            let p = &mut o.page;
            p.evaluate("document.querySelector('.ed-stage-scale [data-el-id]')?.dispatchEvent(new MouseEvent('click',{bubbles:true}));true")?;
            sleep(500);
            let where_ = format!("{locale} {w}");
            let (fine, say) = pill_fine(&pill_off(p)?);
            check(results, fine, format!("{where_}: after load the pill sits on the chosen tab ({say})"));
            p.evaluate("(()=>{const s=document.createElement('style');s.textContent='.ed-icon-tabs button { font-family: Georgia, serif; font-size: 13px; letter-spacing: .04em; }';document.head.appendChild(s);return true})()")?;
            sleep(400);
            let (fine, say) = pill_fine(&pill_off(p)?);
            check(results, fine, format!("{where_}: after the tabs' font changes under it ({say})"));
            for (i, dx) in [(0, -600.0), (1, 600.0)] {
                drag_expr(p, &format!("document.querySelectorAll('.ed-resizer')[{i}]"), dx, 0.0, 6, 0)?;
            }
            sleep(400);
            let (fine, say) = pill_fine(&pill_off(p)?);
            check(results, fine, format!("{where_}: after resizing past the names' threshold ({say})"));
            click_nth(p, ".ed-sidebar .ed-icon-tabs > button", 1, 0)?;
            click_nth(p, ".ed-props .ed-icon-tabs > button", 1, 0)?;
            sleep(400);
            let (fine, say) = pill_fine(&pill_off(p)?);
            check(results, fine, format!("{where_}: after switching tabs ({say})"));
        }
    }
    let deck = json!([slide("s1", vec![
        rect("r", 100, json!({})),
        json!({"id":"t","type":"text","x":500,"y":100,"w":300,"h":80,"rotation":0,"opacity":1,"html":"Hello","fontSize":32,"fontFamily":"system-ui","fontWeight":400,"color":"#111111","align":"left","valign":"top","lineHeight":1.2}),
    ], json!({}))]);
    for locale in ["en-US", "pt-BR"] {
        let mut o = open(shell, locale, 1440, Some(&deck), &[])?;
        let p = &mut o.page;
        click_selector(p, ".ed-side-tabs [data-view=\"layers\"]", 250)?;
        let pick = |p: &mut Page, id: &str| -> io::Result<()> {
            p.evaluate(&format!("document.querySelector('.ed-layer[data-id=\"{id}\"]')?.dispatchEvent(new MouseEvent('click',{{bubbles:true}}));true"))?;
            sleep(350);
            Ok(())
        };
        let steps = [
            "selecting a shape",
            "deselecting",
            "selecting a text box",
            "switching the inspector tab",
            "selecting the shape again",
        ];
        for (i, what) in steps.iter().enumerate() {
            match i {
                0 | 4 => pick(p, "r")?,
                1 => { click_at(p, 5.0, 450.0)?; sleep(350); }
                2 => pick(p, "t")?,
                _ => { click_nth(p, ".ed-props .ed-icon-tabs > button", 1, 350)?; }
            }
            let (fine, say) = pill_fine(&pill_off(p)?);
            check(results, fine, format!("{locale}: after {what}, with no resizing, the pill sits on the chosen tab ({say})"));
        }
    }
    Ok(())
}

fn section_speaker(shell: &str, results: &mut Vec<(bool, String)>) -> io::Result<()> {
    let deck = json!([slide("a", vec![rect("r", 100, json!({}))], json!({})), slide("b", vec![], json!({}))]);
    let mut o = open(shell, "en-US", 1440, Some(&deck), &[])?;
    let main_id = o.page.target_id()?;
    raw_key(&mut o.page, "F5", "F5", 116, 0)?;
    sleep(900);
    char_key(&mut o.page, "s", "KeyS", 83, 0, "s")?;
    let mut sp = o._browser.wait_for_popup("", &main_id, 10)?;
    sp.set_mock_routes(vec![])?;
    sp.wait("!!document.querySelector('.sv-btn')")?;
    let btn = "[...document.querySelectorAll('.sv-btn[data-nav=\"laser\"], .sv-btn')][0]";
    let name = attr_of(&mut sp, ".sv-btn[data-nav=\"laser\"], .sv-btn", "aria-label")?.unwrap_or_default();
    let b = box_of_expr(&mut sp, btn)?.ok_or_else(|| invalid("missing speaker button"))?;
    mouse(&mut sp, "mouseMoved", b.0 + b.2 / 2.0, b.1 + b.3 / 2.0, 0, 0)?;
    sleep(150);
    let early = sp.evaluate("(()=>{const t=document.querySelector('.ed-tip');return !!t&&!t.hidden})()")? == true;
    sleep(600);
    let tip = sp.evaluate("(()=>{const t=document.querySelector('.ed-tip');return t&&!t.hidden?{text:t.textContent,keys:t.querySelectorAll('kbd').length}:null})()")?;
    let titled = attr_of(&mut sp, ".sv-btn[data-nav=\"laser\"], .sv-btn", "title")?;
    check(results, !early, "the hint waits for the pointer to rest (not shown at 150ms)");
    check(results, tip["text"].as_str().is_some_and(|s| !s.is_empty()), format!("then the app's hint shows ({}) for \"{name}\"", tip["text"].as_str().unwrap_or("none")));
    check(results, titled.is_none(), format!("and the native title is borrowed while it shows, so the browser draws no second tooltip (title={:?})", titled));
    if count(&mut sp, ".sv-btn[title*=\"(\"]")? > 0 {
        mouse(&mut sp, "mouseMoved", 0.0, 0.0, 0, 0)?;
        sleep(400);
        let kb = ".sv-btn[title*=\"(\"]";
        if let Some((x, y, w, h)) = box_of(&mut sp, kb)? {
            mouse(&mut sp, "mouseMoved", x + w / 2.0, y + h / 2.0, 0, 0)?;
        }
        sleep(700);
        let k = sp.evaluate("document.querySelectorAll('.ed-tip:not([hidden]) kbd').length")?.as_u64().unwrap_or(0);
        check(results, k > 0, "a button with a shortcut shows it as a key chip");
    }
    let errors = o.exceptions();
    check(results, errors.is_empty(), format!("no page errors{}", if errors.is_empty() { String::new() } else { format!(": {}", errors.join(" | ")) }));
    Ok(())
}

fn section_tokens(shell: &str, results: &mut Vec<(bool, String)>) -> io::Result<()> {
    let deck = json!([slide("s1", vec![rect("r", 100, json!({}))], json!({})), slide("s2", vec![], json!({}))]);
    let mut o = open(shell, "en-US", 1440, Some(&deck), &[])?;
    let p = &mut o.page;
    let el = |p: &mut Page| -> io::Result<Value> {
        p.evaluate("JSON.parse(JSON.stringify(window.bento.doc.slides[0].elements[0]))")
    };
    let undo = |p: &mut Page| -> io::Result<()> { p.evaluate("window.bento.undo();true")?; sleep(250); Ok(()) };
    p.evaluate("window.bento.store?.select?.([]);true")?;
    click_at(p, 5.0, 450.0)?;
    sleep(300);
    let theme = p.evaluate("(()=>{const head=[...document.querySelectorAll('.ed-props .ed-section')].find((h)=>h.dataset.key==='Theme');const body=head?.nextElementSibling;return head?{colours:body?.querySelectorAll('input[type=color]').length??0,link:!!body?.querySelector('.ed-theme-tokens')}:null})()")?;
    check(results, theme["colours"] == 0 && theme["link"] == true, format!("the slide's Theme section lists no colours, only the way to Tokens ({theme})"));
    check(results, count(p, ".ed-props .ed-section[data-key=\"Code colors\"]")? == 0, "a deck with no code has no Code colors section");
    click_selector(p, ".ed-props .ed-theme-tokens", 250)?;
    check(results, attr_of(p, ".ed-sidebar", "data-view")?.as_deref() == Some("tokens"), "its link opens the Tokens view");
    let builtins = p.evaluate("[...document.querySelectorAll('.ed-tokens-group[data-type=\"color\"] .ed-token-builtin')].map((r)=>r.dataset.slot)")?
        .as_array().map(|a| a.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(",")).unwrap_or_default();
    check(results, builtins == "bg1,tx1,accent1", format!("Theme lists Background, Text, Accent 1 ({builtins})"));
    check(results, count(p, ".ed-token-badge")? == 0, "no per-row Theme badge — the group says it");
    click_selector(p, ".ed-tokens-sub .ed-tokens-subadd", 150)?;
    click_text(p, ".ed-ctxmenu button, .ed-ctxmenu [role=menuitem]", "Accent 3", 300)?;
    let has_accent3 = p.evaluate("!!window.bento.doc.theme.palette?.accent3")? == true;
    check(results, has_accent3, "Theme ＋ adds Accent 3 to the palette");
    p.evaluate("document.querySelector('.ed-layer[data-id=\"r\"], .ed-side-layers [data-id=\"r\"]')?.dispatchEvent(new MouseEvent('click',{bubbles:true}));true")?;
    p.evaluate("(()=>{const r=document.querySelector('.ed-stage-scale [data-el-id=\"r\"]');r?.dispatchEvent(new MouseEvent('mousedown',{bubbles:true,clientX:0,clientY:0}));return true})()")?;
    p.evaluate("window.bento.select?.(['r'])??null;true")?;
    sleep(300);
    if count(p, ".ed-props .ed-section[data-key=\"Fill\"] .ed-sec-cat")? == 0 {
        click_selector(p, ".ed-stage-scale [data-el-id=\"r\"]", 300)?;
    }
    click_selector(p, ".ed-props .ed-section[data-key=\"Fill\"] .ed-sec-cat", 250)?;
    let groups = p.evaluate("[...document.querySelectorAll('.ed-tokpick .ed-morph-pick-h')].map((h)=>h.textContent)")?
        .as_array().map(|a| a.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(" · ")).unwrap_or_default();
    check(results, groups.starts_with("Theme"), format!("the colour picker opens on the Theme group ({groups})"));
    check(results, count(p, ".ed-tokpick input[type=search]")? > 0 && count(p, ".ed-tokpick-foot")? > 0, "with a search box, and its actions as a list at the foot");
    fill_expr(p, ".ed-tokpick input[type=search]", "accent 3")?;
    check(results, count(p, ".ed-tokpick-opt:not([hidden])")? == 1, "typing filters the rows");
    raw_key(p, "ArrowDown", "ArrowDown", 40, 0)?;
    char_key(p, "Enter", "Enter", 13, 0, "\r")?;
    sleep(300);
    let r = el(p)?;
    let accent3 = p.evaluate("window.bento.doc.theme.palette.accent3.toLowerCase()")?.as_str().unwrap_or("").to_string();
    let fill = r["fill"].as_str().unwrap_or("").to_lowercase();
    check(results, r["themeRefs"]["fill"] == "accent3" && fill.starts_with(&accent3), format!("picking Accent 3 makes the fill follow it ({}, {})", r["themeRefs"]["fill"], r["fill"]));
    let pill = p.evaluate("[...document.querySelectorAll('.ed-props .ed-color-token-name')].some((e)=>e.textContent.includes('Accent 3'))")? == true;
    check(results, pill, "the field shows Accent 3 as a pill");
    undo(p)?;
    let r = el(p)?;
    check(results, r["themeRefs"]["fill"].is_null() && r["fill"] == "#ff0000", "one undo lets go of it");
    p.evaluate("window.bento.redo();true")?;
    sleep(250);
    click_selector(p, ".ed-side-tabs [data-view=\"tokens\"]", 250)?;
    click_selector(p, ".ed-token-builtin[data-slot=\"accent3\"] .ed-token-value", 0)?;
    let field = count(p, ".ed-token-builtin[data-slot=\"accent3\"] input.ed-edit-field")?;
    check(results, field == 1, "a click on the value turns the text into a field");
    fill_expr(p, ".ed-token-builtin[data-slot=\"accent3\"] input.ed-edit-field", "123456")?;
    char_key(p, "Enter", "Enter", 13, 0, "\r")?;
    sleep(400);
    check(results, count(p, ".ed-side-tokens input.ed-edit-field")? == 0, "Enter commits and the field is text again");
    let r = el(p)?;
    check(results, r["fill"].as_str().unwrap_or("").to_lowercase().starts_with("#123456"), format!("the shape follows the new Accent 3 ({})", r["fill"]));
    undo(p)?;
    let r = el(p)?;
    check(results, !r["fill"].as_str().unwrap_or("").to_lowercase().starts_with("#123456") && r["themeRefs"]["fill"] == "accent3", "one undo puts Accent 3 and the shape back");
    p.evaluate("(()=>{const d=window.bento.doc;d.theme.tokens={set:{'space.md':{type:'number',values:{default:24}}}};window.bento.store?.emit?.('doc');return true})()")?;
    let radius = ".ed-props .ed-mini:has(input[aria-label=\"Corner radius\"]) .ed-token-dot";
    if count(p, radius)? > 0 {
        p.evaluate(&format!("document.querySelector({})?.click();true", json!(radius)))?;
        sleep(250);
        check(results, count(p, ".ed-tokpick")? > 0, "a number field's dot opens the same picker");
        click_text(p, ".ed-tokpick-act", "token from this value", 300)?;
        let r = el(p)?;
        check(results, r["themeRefs"]["radius"].as_str().is_some_and(|s| s.starts_with('$')), format!("\"Make a token from this value\" binds the field to a new token ({})", r["themeRefs"]["radius"]));
        let toast = text_of(p, ".ed-toast")?;
        check(results, r["themeRefs"]["radius"] == "$radius.corner" && toast.contains("— 1 use follows it"), format!("the token is named for the field and its one use reads as one ({}; \"{toast}\")", r["themeRefs"]["radius"]));
        click_selector(p, ".ed-props .ed-token-pill-name", 250)?;
        check(results, count(p, ".ed-tokpick-opt[aria-selected=\"true\"]")? > 0, "the pill reopens the picker with its token checked");
        raw_key(p, "Escape", "Escape", 27, 0)?;
    } else {
        check(results, false, "the corner radius field has a token dot");
    }
    click_selector(p, ".ed-side-tabs [data-view=\"tokens\"]", 250)?;
    let nm = ".ed-token-row[data-token] .ed-token-name";
    let before = text_of(p, nm)?;
    click_selector(p, nm, 0)?;
    fill_expr(p, ".ed-token-row[data-token] input.ed-edit-field", "space.lg")?;
    char_key(p, "Enter", "Enter", 13, 0, "\r")?;
    sleep(350);
    let renamed = count(p, ".ed-side-tokens input.ed-edit-field")? == 0
        && text_of(p, ".ed-token-row[data-token=\"space.lg\"] .ed-token-name")? == "space.lg";
    check(results, renamed, format!("a renamed token reads as text again ({before} → space.lg)"));
    let errors = o.exceptions();
    check(results, errors.is_empty(), format!("no page errors{}", if errors.is_empty() { String::new() } else { format!(": {}", errors.join(" | ")) }));
    Ok(())
}

fn section_grammar(shell: &str, results: &mut Vec<(bool, String)>) -> io::Result<()> {
    for (w, left) in [("default", 188), ("wide", 330)] {
        let panels = json!({"left":left,"right":264});
        let mut o = open(shell, "en-US", 1440, None, &[("bento-ed-panels", panels.to_string())])?;
        let p = &mut o.page;
        p.evaluate("(()=>{const d=JSON.parse(JSON.stringify(window.bento.doc));d.theme.tokens={set:{'space.md':{type:'number',values:{default:16}},'color.brand.primary':{type:'color',values:{default:'#e0457b'}},'font.body':{type:'fontFamily',values:{default:'Georgia, serif'}}}};window.bento.loadDoc(JSON.stringify(d));return true})()")?;
        sleep(400);
        click_selector(p, ".ed-side-tabs [data-view=\"tokens\"]", 300)?;
        let g = p.evaluate("(()=>{const rows=[...document.querySelectorAll('.ed-side-tokens .ed-tokens-group .ed-token-row:not(.ed-token-adding)')];const edge=(r,sel,side)=>{const e=r.querySelector(sel);if(!e)return null;const b=e.getBoundingClientRect();return Math.round((side==='r'?b.right:b.left)*2)/2};const col=(sel,side)=>[...new Set(rows.map((r)=>edge(r,sel,side)).filter((x)=>x!==null))];const insp=document.querySelector('.ed-props .ed-section'),tok=document.querySelector('.ed-side-tokens .ed-tokens-group > .ed-section');const st=(e)=>{if(!e)return 'none';const c=getComputedStyle(e);return [c.fontSize,c.fontWeight,c.letterSpacing,c.textTransform].join(' ')};const sub=document.querySelector('.ed-side-tokens .ed-tokens-sub');const side=document.querySelector('.ed-sidebar').getBoundingClientRect();return {rows:rows.length,valueRight:col('.ed-token-value','r'),lead:col(':scope > :first-child','l'),name:col('.ed-token-name','l'),uses:col('.ed-token-uses','l'),more:col('.ed-token-more, .ed-token-more-none','l'),header:[st(tok),st(insp)],sub:sub&&tok?[parseFloat(getComputedStyle(sub).fontSize),parseFloat(getComputedStyle(tok).fontSize),getComputedStyle(sub).color,getComputedStyle(tok).color]:[0,0,'',''],types:[...document.querySelectorAll('.ed-side-tokens .ed-tokens-group')].filter((gr)=>gr.querySelector(':scope > .ed-section .ed-sec-act')).map((gr)=>gr.dataset.type).join(','),addRow:!!document.querySelector('.ed-side-tokens .ed-tokens-addrow'),fill:rows.every((r)=>{const b=r.getBoundingClientRect();return b.width>=side.width-24-16}),modesInTitle:!!document.querySelector('.ed-side-tokens .ed-tokens-head .ed-tokens-modes')}})()")?;
        let where_ = format!("Tokens view, {w}");
        let cols = |key: &str| -> String {
            g[key].as_array().map(|a| a.iter().map(|v| v.to_string()).collect::<Vec<_>>().join(", ")).unwrap_or_default()
        };
        check(results, g["rows"].as_u64().unwrap_or(0) >= 5, format!("{where_}: rows to measure ({})", g["rows"]));
        check(results, g["valueRight"].as_array().is_some_and(|a| a.len() == 1), format!("{where_}: every value ends on the same right edge ({})", cols("valueRight")));
        let aligned = ["lead", "name", "uses", "more"].iter().all(|k| g[*k].as_array().is_some_and(|a| a.len() == 1));
        check(results, aligned, format!("{where_}: preview, name, uses and ⋯ start at the same x on every row ({})", ["lead", "name", "uses", "more"].iter().map(|k| cols(k)).collect::<Vec<_>>().join(" · ")));
        check(results, g["header"][0] == g["header"][1], format!("{where_}: a type group's header is the inspector's section header ({} vs {})", g["header"][0], g["header"][1]));
        check(results, g["sub"][0].as_f64().unwrap_or(0.0) < g["sub"][1].as_f64().unwrap_or(0.0) && g["sub"][2] != g["sub"][3], format!("{where_}: the Theme subheading is smaller and quieter ({}px vs {}px)", g["sub"][0], g["sub"][1]));
        check(results, g["types"] == "color,number,fontSize,opacity,fontFamily,shadow" && g["addRow"] != true, format!("{where_}: every token type is its own section with a fold and + — no link row ({})", g["types"]));
        check(results, g["fill"] == true, format!("{where_}: rows use the column's full width"));
        check(results, g["modesInTitle"] == true, format!("{where_}: the modes sit on the title line"));
        let errors = o.exceptions();
        check(results, errors.is_empty(), format!("no page errors{}", if errors.is_empty() { String::new() } else { format!(": {}", errors.join(" | ")) }));
    }
    Ok(())
}

fn section_bind(shell: &str, results: &mut Vec<(bool, String)>) -> io::Result<()> {
    let deck = json!([slide("s1", vec![
        rect("a", 100, json!({"fill":"#ff9e8a"})),
        rect("b", 400, json!({"fill":"#ff9e8a"})),
        rect("c", 700, json!({})),
    ], json!({}))]);
    let mut o = open(shell, "en-US", 1440, Some(&deck), &[])?;
    let p = &mut o.page;
    p.evaluate("window.bento.doc.theme.accent='#ff9e8a';true")?;
    let els = |p: &mut Page| -> io::Result<Vec<Value>> {
        Ok(p.evaluate("JSON.parse(JSON.stringify(window.bento.doc.slides[0].elements))")?.as_array().cloned().unwrap_or_default())
    };
    let pick_layers = |p: &mut Page, ids: &[&str]| -> io::Result<()> {
        let expr = ids.iter().enumerate().map(|(i, id)| format!("document.querySelector('.ed-layer[data-id=\"{id}\"]')?.dispatchEvent(new MouseEvent('click',{{bubbles:true,shiftKey:{}}}));", i > 0)).collect::<String>();
        p.evaluate(&format!("(()=>{{{expr}return true}})()"))?;
        sleep(300);
        Ok(())
    };
    let acts = |p: &mut Page| -> io::Result<Vec<String>> {
        Ok(p.evaluate("[...document.querySelectorAll('.ed-tokpick-act')].map((e)=>e.textContent)")?
            .as_array().map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect()).unwrap_or_default())
    };
    let undo = |p: &mut Page| -> io::Result<()> { p.evaluate("window.bento.undo();true")?; sleep(250); Ok(()) };
    pick_layers(p, &["a"])?;
    click_selector(p, ".ed-props .ed-section[data-key=\"Fill\"] .ed-sec-cat", 250)?;
    let a = acts(p)?;
    let acts_joined = a.join(" / ");
    check(results, a.iter().any(|x| x.contains("Bind 2 uses to Accent 1")) && !a.iter().any(|x| x.contains("Make a token")), format!("a colour equal to Accent 1 offers to bind its uses to Accent 1 ({acts_joined})"));
    click_text(p, ".ed-tokpick-act", "Bind 2 uses", 300)?;
    let e = els(p)?;
    let no_tokens = p.evaluate("Object.keys(window.bento.doc.theme.tokens?.set??{}).length")?.as_u64().unwrap_or(1);
    check(results, e[0]["themeRefs"]["fill"] == "accent1" && e[1]["themeRefs"]["fill"] == "accent1" && no_tokens == 0, "both uses now follow Accent 1, and no duplicate token was made");
    undo(p)?;
    let e = els(p)?;
    check(results, e[0]["themeRefs"]["fill"].is_null() && e[1]["themeRefs"]["fill"].is_null(), "one undo takes it back");
    p.evaluate("window.bento.doc.slides[0].elements[1].fill='#123456';true")?;
    pick_layers(p, &["c"])?;
    pick_layers(p, &["a"])?;
    click_selector(p, ".ed-props .ed-section[data-key=\"Fill\"] .ed-sec-cat", 250)?;
    let one = acts(p)?.into_iter().find(|x| x.trim().starts_with("Bind")).unwrap_or_default();
    click_text(p, ".ed-tokpick-act", "Bind", 300)?;
    let said = text_of(p, ".ed-toast")?;
    check(results, one.contains("Bind 1 use to Accent 1") && said.contains("1 use now follows Accent 1"), format!("one use reads as one ({}; \"{said}\")", one.trim()));
    undo(p)?;
    p.evaluate("window.bento.doc.slides[0].elements[1].fill='#ff9e8a';true")?;
    pick_layers(p, &["a", "b", "c"])?;
    let btn = ".ed-props [data-shared=\"fill\"] button[aria-label=\"Colors & tokens\"]";
    check(results, count(p, btn)? == 1, "a multi-selection's Fill has the token picker");
    click_selector(p, btn, 250)?;
    click_selector(p, ".ed-tokpick-opt[data-key=\"accent1\"]", 300)?;
    let e = els(p)?;
    check(results, e.iter().all(|x| x["themeRefs"]["fill"] == "accent1"), "picking Accent 1 binds all three");
    let shared = p.evaluate("[...document.querySelectorAll('.ed-props [data-shared=\"fill\"] .ed-color-token-name')].some((e)=>e.textContent.includes('Accent 1'))")? == true;
    check(results, shared, "and the shared field shows the Accent 1 pill");
    undo(p)?;
    let e = els(p)?;
    check(results, e.iter().all(|x| x["themeRefs"]["fill"].is_null()), "one undo lets go of all three");
    let errors = o.exceptions();
    check(results, errors.is_empty(), format!("no page errors{}", if errors.is_empty() { String::new() } else { format!(": {}", errors.join(" | ")) }));
    Ok(())
}

fn section_code_colors(shell: &str, results: &mut Vec<(bool, String)>) -> io::Result<()> {
    let code = json!({"id":"c","type":"code","x":100,"y":100,"w":400,"h":200,"rotation":0,"opacity":1,"code":"let x = 1","lang":"js","fontSize":18,"fontFamily":"monospace"});
    let deck = json!([slide("s1", vec![code], json!({}))]);
    let mut o = open(shell, "en-US", 1440, Some(&deck), &[])?;
    click_at(&mut o.page, 5.0, 450.0)?;
    sleep(300);
    let sec = o.page.evaluate("(()=>{const h=[...document.querySelectorAll('.ed-props .ed-section')].find((x)=>x.dataset.key==='Code colors');return h?{closed:h.classList.contains('closed'),rows:h.nextElementSibling?.querySelectorAll('input[type=color]').length}:null})()")?;
    check(results, sec["closed"] == true && sec["rows"].as_u64().unwrap_or(0) > 0, format!("a deck with code has its own Code colors section, folded ({sec})"));
    Ok(())
}

pub fn handles(command: &str) -> bool {
    command == "test-slides-chrome-polish-browser"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let json_out = args.iter().any(|a| a == "--json");
    let shell = approve(root)?;
    println!("slides Chrome polish: drag insertion line, narrow tabs, speaker hints, theme and token pickers");
    let mut results = Vec::new();
    section_drag(&shell, &mut results)?;
    section_narrow_tabs(&shell, &mut results)?;
    section_pill(&shell, &mut results)?;
    section_speaker(&shell, &mut results)?;
    section_tokens(&shell, &mut results)?;
    section_grammar(&shell, &mut results)?;
    section_bind(&shell, &mut results)?;
    section_code_colors(&shell, &mut results)?;
    let failures = results.iter().filter(|(ok, _)| !ok).count();
    if json_out {
        println!("{}", json!({"checks":results.len(),"failures":failures,"results":results}));
    } else {
        println!("\n{}/{} checks passed", results.len() - failures, results.len());
    }
    if failures > 0 {
        return Err(invalid(format!("slides chrome polish: {failures} of {} checks failed", results.len())));
    }
    Ok(())
}
