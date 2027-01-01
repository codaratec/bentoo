// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The Bento authors
//! Native counterpart of the packaged slides inspector-craft browser rig.
//! The original wrapper is pinned; the packaged editor is driven over CDP with
//! real pointer clicks and keys, without Playwright, Node or a JavaScript host.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::Path,
    thread,
    time::{Duration, Instant},
};

const SOURCE: &str = "scripts/test-slides-ux-craft-browser.mjs";
const PIN: &str = "8a1a175a6673446474dedb43bf09d79caeaf8e200c7be8d382cb40a578c1519f";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";

const FIXTURE: &str = r#"(() => {
  const d = JSON.parse(JSON.stringify(window.bento.doc))
  const all = d.slides.flatMap((s) => s.elements)
  const first = (pred) => JSON.parse(JSON.stringify(all.find(pred)))
  const at = (el, id, x, y, w, h) => Object.assign(el, { id, x, y, w, h, rotation: 0, parentId: undefined, groupId: undefined, fx: undefined, hidden: undefined, locked: undefined })
  const chart = at(first((e) => e.type === 'chart'), 'chart', 40, 40, 300, 200)
  chart.preset = 'bar'
  const table = at(first((e) => e.type === 'table'), 'table', 380, 40, 300, 200)
  const code = at(first((e) => e.type === 'code'), 'code', 720, 40, 300, 200)
  const base = { rotation: 0, opacity: 1 }
  const els = [chart, table, code,
    { ...base, id: 'frame', type: 'shape', shape: 'rect', x: 40, y: 300, w: 300, h: 160, fill: '#eeeeee', stroke: 'transparent', strokeWidth: 0, radius: 0,
      layout: { dir: 'row', gap: 16, pad: [16, 16, 16, 16] } },
    { ...base, id: 'kid', type: 'shape', shape: 'rect', parentId: 'frame', x: 56, y: 316, w: 80, h: 80, fill: '#88aaee', stroke: 'transparent', strokeWidth: 0, radius: 0 },
    { ...base, id: 'box', type: 'shape', shape: 'rect', x: 400, y: 300, w: 200, h: 160, fill: '#ffcc88', stroke: '#1e2a3a', strokeWidth: 4, radius: 8 },
    { ...base, id: 'num', type: 'text', x: 680, y: 300, w: 300, h: 80, html: 'Revenue 42%', fontSize: 32, fontFamily: 'system-ui', fontWeight: 400, color: '#1e2a3a', align: 'left', valign: 'top', lineHeight: 1.2 },
    { ...base, id: 'line', type: 'shape', shape: 'line', x: 680, y: 450, w: 300, h: 10, fill: '#1e2a3a', stroke: '#1e2a3a', strokeWidth: 3, radius: 0 },
  ]
  d.slides = [{ id: 's1', background: '#ffffff', transition: 'fade', notes: '', elements: els }]
  window.bento.loadDoc(JSON.stringify(d))
  return true
})()"#;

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
            "slides ux craft original source changed; review its complete body before updating the pin",
        ));
    }
    let shell = root.join(SHELL).canonicalize().map_err(|_| {
        invalid("slides packaged shell is missing; build it with bentoo build --app slides")
    })?;
    reqwest::Url::from_file_path(&shell)
        .map(|url| url.to_string())
        .map_err(|_| invalid("cannot form local shell URL"))
}

fn check(results: &mut Vec<(bool, String)>, condition: bool, message: impl Into<String>) {
    let message = message.into();
    println!("  {}    {}", if condition { "ok" } else { "FAIL" }, message);
    results.push((condition, message));
}

fn sleep(millis: u64) {
    thread::sleep(Duration::from_millis(millis));
}

fn mouse(
    page: &mut Page,
    kind: &str,
    x: f64,
    y: f64,
    button: &str,
    buttons: i32,
) -> io::Result<()> {
    page.command(
        "Input.dispatchMouseEvent",
        json!({
            "type":kind,"x":x,"y":y,"button":button,"buttons":buttons,
            "clickCount":1,"pointerType":"mouse"
        }),
    )?;
    Ok(())
}

fn click_xy(page: &mut Page, x: f64, y: f64) -> io::Result<()> {
    mouse(page, "mouseMoved", x, y, "none", 0)?;
    mouse(page, "mousePressed", x, y, "left", 1)?;
    mouse(page, "mouseReleased", x, y, "left", 0)?;
    Ok(())
}

fn center(page: &mut Page, expression: &str) -> io::Result<Option<(f64, f64)>> {
    let value = page.evaluate(&format!(
        "(()=>{{const e={expression};if(!e)return null;e.scrollIntoView({{block:'center',inline:'nearest'}});const r=e.getBoundingClientRect();if(!r.width||!r.height)return null;return {{x:r.x+r.width/2,y:r.y+r.height/2}}}})()"
    ))?;
    Ok(match (value["x"].as_f64(), value["y"].as_f64()) {
        (Some(x), Some(y)) => Some((x, y)),
        _ => None,
    })
}

fn click_expression(page: &mut Page, expression: &str, millis: u64) -> io::Result<()> {
    let until = Instant::now() + Duration::from_millis(millis);
    loop {
        if let Some((x, y)) = center(page, expression)? {
            return click_xy(page, x, y);
        }
        if Instant::now() >= until {
            return Err(invalid(format!("missing element {expression}")));
        }
        sleep(50);
    }
}

fn click_selector(page: &mut Page, selector: &str) -> io::Result<()> {
    click_expression(
        page,
        &format!("document.querySelector({})", json!(selector)),
        4000,
    )
}

fn press_escape(page: &mut Page) -> io::Result<()> {
    for kind in ["rawKeyDown", "keyUp"] {
        page.command(
            "Input.dispatchKeyEvent",
            json!({
                "type":kind,"key":"Escape","code":"Escape",
                "windowsVirtualKeyCode":27,"nativeVirtualKeyCode":27,"modifiers":0
            }),
        )?;
    }
    Ok(())
}

fn exceptions(page: &mut Page) -> Vec<String> {
    page.take_events()
        .into_iter()
        .filter(|event| event["method"] == "Runtime.exceptionThrown")
        .map(|event| {
            let details = &event["params"]["exceptionDetails"];
            details["exception"]["description"]
                .as_str()
                .or_else(|| details["text"].as_str())
                .unwrap_or("page error")
                .split('\n')
                .next()
                .unwrap_or("page error")
                .to_string()
        })
        .collect()
}

fn boot(shell_url: &str, locale: &str, theme: Option<&str>) -> io::Result<(Browser, Page)> {
    let browser = Browser::launch()?;
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command("Page.bringToFront", json!({}))?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1280,"height":800,"deviceScaleFactor":1,"mobile":false}),
    )?;
    page.command("Emulation.setLocaleOverride", json!({"locale": locale}))?;
    if let Some(theme) = theme {
        page.command(
            "Page.addScriptToEvaluateOnNewDocument",
            json!({"source": format!("try{{localStorage.setItem('bento-theme',{})}}catch(e){{}}", json!(theme))}),
        )?;
    }
    page.set_mock_routes(vec![])?;
    let nav = page.command("Page.navigate", json!({"url": shell_url}))?;
    if !nav["errorText"].is_null() {
        return Err(invalid(format!("navigation failed: {}", nav["errorText"])));
    }
    page.wait("!!window.bento?.doc && !!document.querySelector('.ed-stage-scale [data-el-id]')")?;
    page.evaluate(FIXTURE)?;
    sleep(500);
    Ok((browser, page))
}

fn select(page: &mut Page, id: &str) -> io::Result<()> {
    let layers_visible = page.evaluate(
        "(()=>{const e=document.querySelector('.ed-side-layers');if(!e)return false;const r=e.getBoundingClientRect();return !!(r.width||r.height)&&getComputedStyle(e).visibility!=='hidden'})()",
    )? == true;
    if !layers_visible {
        click_selector(page, ".ed-side-tabs [data-view=\"layers\"]")?;
        sleep(150);
    }
    click_expression(
        page,
        &format!(
            "document.querySelector({})",
            json!(format!(".ed-side-layers .ed-layer[data-id=\"{id}\"]"))
        ),
        4000,
    )?;
    sleep(250);
    Ok(())
}

fn deselect(page: &mut Page) -> io::Result<()> {
    let rect = page.evaluate(
        "(()=>{const e=document.querySelector('.ed-stage-scale');if(!e)return null;const r=e.getBoundingClientRect();return {x:r.x,y:r.y}})()",
    )?;
    if let (Some(x), Some(y)) = (rect["x"].as_f64(), rect["y"].as_f64()) {
        click_xy(page, x + 2.0, y + 2.0)?;
    }
    press_escape(page)?;
    sleep(250);
    Ok(())
}

fn tab(page: &mut Page, index: usize) -> io::Result<()> {
    click_expression(
        page,
        &format!("document.querySelectorAll('.ed-props .ed-tabs [role=\"tab\"]')[{index}]"),
        4000,
    )?;
    sleep(200);
    Ok(())
}

fn picker_in(page: &mut Page, caption: &str) -> io::Result<Value> {
    page.evaluate(&format!(
        r#"((c)=>{{const row=[...document.querySelectorAll('.ed-props .ed-row')].find((r)=>r.querySelector(':scope > span:first-child')?.textContent===c&&r.offsetParent);const ctl=row?.querySelector(':scope > :not(span:first-child)');if(!ctl)return null;return {{tag:ctl.tagName,seg:ctl.classList.contains('ed-seg'),glyphs:ctl.querySelectorAll(':scope > button > svg').length,buttons:ctl.querySelectorAll(':scope > button').length,named:[...ctl.querySelectorAll(':scope > button')].every((b)=>b.getAttribute('aria-label'))}}}})({})"#,
        json!(caption)
    ))
}

fn is_picker(value: &Value) -> bool {
    value.is_object()
        && value["seg"] == json!(true)
        && value["glyphs"] == value["buttons"]
        && value["buttons"].as_u64().is_some_and(|count| count > 1)
        && value["named"] == json!(true)
}

fn strings(value: &Value) -> Vec<String> {
    value
        .as_array()
        .map(|array| {
            array
                .iter()
                .map(|item| item.as_str().unwrap_or("").to_string())
                .collect()
        })
        .unwrap_or_default()
}

fn number_text(value: &Value) -> String {
    match value.as_f64() {
        Some(number) if number.fract() == 0.0 && number.abs() < 1e15 => {
            format!("{}", number as i64)
        }
        Some(number) => format!("{number}"),
        None => "undefined".to_string(),
    }
}

fn close(browser: &mut Option<Browser>, page: &mut Page) -> io::Result<()> {
    page.command("Page.close", json!({}))?;
    *browser = None;
    Ok(())
}

pub fn handles(command: &str) -> bool {
    command == "test-slides-ux-craft-browser"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(io::Error::other(format!("unexpected argument: {other}"))),
        }
    }
    let shell_url = approve(root)?;
    let mut results: Vec<(bool, String)> = Vec::new();

    println!("\n1 · icon pickers (en)\n");
    {
        let (browser, mut page) = boot(&shell_url, "en-US", None)?;
        let mut browser = Some(browser);
        select(&mut page, "frame")?;
        check(
            &mut results,
            is_picker(&picker_in(&mut page, "Direction")?),
            "auto-layout Direction is glyphs (row · column · grid)",
        );
        let pad = strings(&page.evaluate(
            "[...document.querySelectorAll('.ed-props .ed-mini .ed-mini-icon')].map((x) => x.getAttribute('aria-label'))",
        )?);
        check(
            &mut results,
            ["Gap", "Top padding", "Left padding"]
                .iter()
                .all(|name| pad.iter().any(|item| item == name)),
            format!(
                "gap and padding are labelled by glyphs, named in words ({})",
                pad.iter().take(6).cloned().collect::<Vec<_>>().join(", ")
            ),
        );
        let cells: Vec<i64> = page
            .evaluate("[...document.querySelectorAll('.ed-align-matrix button')].map((b) => Math.round(b.getBoundingClientRect().height))")?
            .as_array()
            .map(|array| array.iter().filter_map(Value::as_i64).collect())
            .unwrap_or_default();
        let one_height = cells.len() == 9 && cells.iter().all(|cell| *cell == cells[0]);
        check(
            &mut results,
            one_height,
            format!(
                "the alignment box's nine cells are one height ({})",
                cells
                    .iter()
                    .map(|cell| cell.to_string())
                    .collect::<Vec<_>>()
                    .join("/")
            ),
        );

        select(&mut page, "box")?;
        let pos = page.evaluate(
            r#"(()=>{const ctl=document.querySelector('.ed-props .ed-seg[aria-label="Stroke position"]');return ctl&&{tag:ctl.tagName,seg:true,glyphs:ctl.querySelectorAll(':scope > button > svg').length,buttons:ctl.querySelectorAll(':scope > button').length,named:[...ctl.querySelectorAll(':scope > button')].every((b)=>b.getAttribute('aria-label'))}})()"#,
        )?;
        check(
            &mut results,
            is_picker(&pos),
            "Stroke position is glyphs (inside · center · outside)",
        );
        let style = page.evaluate(
            r#"(()=>{const s=document.querySelector('.ed-props [aria-label="Line style"]');return s&&{seg:s.classList.contains('ed-seg'),glyphs:s.querySelectorAll('button > svg').length}})()"#,
        )?;
        check(
            &mut results,
            style["seg"] == json!(true) && style["glyphs"].as_u64() == Some(4),
            format!(
                "Line style is four glyphs, not a dropdown ({})",
                serde_json::to_string(&style).map_err(invalid)?
            ),
        );
        let geo = page.evaluate(
            "(()=>{const lock=document.querySelector('.ed-props .ed-ratio-lock');const w=lock?.closest('.ed-mini, .ed-has-lock');const grid=w?.parentElement;const [a,b]=[...(grid?.children??[])].map((x)=>x.getBoundingClientRect());const l=lock?.getBoundingClientRect(),wr=w?.getBoundingClientRect();return a&&b&&l&&wr&&{aw:Math.round(a.width),bw:Math.round(b.width),gap:Math.round(b.left-a.right),inside:l.left>=wr.left&&l.right<=wr.right}})()",
        )?;
        check(
            &mut results,
            geo.is_object()
                && geo["aw"].as_f64().is_some()
                && geo["aw"].as_f64() == geo["bw"].as_f64()
                && geo["gap"].as_f64().is_some_and(|gap| gap <= 4.0)
                && geo["inside"] == json!(true),
            format!(
                "W and H split the row equally with the padlock inside W ({})",
                serde_json::to_string(&geo).map_err(invalid)?
            ),
        );
        let wide = page.evaluate(
            "(()=>{const g=document.querySelector('.ed-props .ed-grid-wide');const [a,b]=[...(g?.children??[])].map((x)=>Math.round(x.getBoundingClientRect().width));return [a,b]})()",
        )?;
        let wide_values: Vec<Value> = wide
            .as_array()
            .map(|array| array.iter().filter_map(Value::as_f64).map(|v| json!(v)).collect())
            .unwrap_or_default();
        check(
            &mut results,
            wide_values.len() >= 2
                && wide[0].as_f64().is_some_and(|v| v > 0.0)
                && wide[0] == wide[1],
            format!(
                "blend · opacity split the row like every other pair ({})",
                wide_values
                    .iter()
                    .map(number_text)
                    .collect::<Vec<_>>()
                    .join(" · ")
            ),
        );
        let tools: Vec<i64> = page
            .evaluate("[...new Set([...document.querySelectorAll('.ed-props .ed-toolbar .ed-tool')].map((t) => Math.round(t.getBoundingClientRect().height)))]")?
            .as_array()
            .map(|array| array.iter().filter_map(Value::as_i64).collect())
            .unwrap_or_default();
        check(
            &mut results,
            tools.len() == 1 && tools[0] == 26,
            format!(
                "the toolbar's tools are 26 high, like every field ({})",
                tools
                    .iter()
                    .map(|tool| tool.to_string())
                    .collect::<Vec<_>>()
                    .join("/")
            ),
        );

        select(&mut page, "line")?;
        let ends: Vec<bool> = page
            .evaluate("[...document.querySelectorAll('.ed-props .ed-tip-btn')].map((b) => !!b.querySelector('svg') && !!b.getAttribute('aria-label'))")?
            .as_array()
            .map(|array| array.iter().map(|item| item == &json!(true)).collect())
            .unwrap_or_default();
        check(
            &mut results,
            ends.len() == 2 && ends.iter().all(|ok| *ok),
            "line start and end are glyph buttons, named",
        );
        check(
            &mut results,
            page.evaluate("document.querySelectorAll('.ed-props [aria-label=\"Swap ends\"]').length")?
                .as_u64()
                == Some(1),
            "and a swap between them",
        );

        select(&mut page, "chart")?;
        check(
            &mut results,
            is_picker(&picker_in(&mut page, "Type")?),
            "chart Type is glyphs (bar · line · pie · scatter)",
        );
        select(&mut page, "table")?;
        let columns = picker_in(&mut page, "Columns")?;
        check(
            &mut results,
            columns["tag"] == json!("INPUT"),
            "a table's column count is a field you can type, not ± buttons",
        );
        let edge: Vec<i64> = page
            .evaluate("[...document.querySelectorAll('.ed-props .ed-row > .ed-toggle')].filter((x) => x.offsetParent).map((x) => Math.round(x.parentElement.getBoundingClientRect().right - x.getBoundingClientRect().right))")?
            .as_array()
            .map(|array| array.iter().filter_map(Value::as_i64).collect())
            .unwrap_or_default();
        check(
            &mut results,
            !edge.is_empty() && edge.iter().all(|distance| *distance >= 0),
            format!(
                "switches end inside the panel's edge ({} px to spare)",
                edge.iter()
                    .map(|distance| distance.to_string())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        );
        select(&mut page, "code")?;
        check(
            &mut results,
            page.evaluate("[...document.querySelectorAll('.ed-props .ed-row > span:first-child')].every((s) => s.textContent !== 'Size (pt)')")?
                == true,
            "a code block's size is in-field, as on a text box — not a labelled row",
        );

        select(&mut page, "box")?;
        tab(&mut page, 1)?;
        check(
            &mut results,
            is_picker(&picker_in(&mut page, "Entrance")?),
            "Entrance is glyphs (none · fade · fly), not eight word chips",
        );
        check(
            &mut results,
            page.evaluate("[...document.querySelectorAll('.ed-props .ed-row > span:first-child')].some((s) => s.offsetParent && s.textContent === 'Count up numbers')")?
                == false,
            "Count up is not offered on a rectangle with no number in it",
        );
        select(&mut page, "num")?;
        check(
            &mut results,
            page.evaluate("[...document.querySelectorAll('.ed-props .ed-row > span:first-child')].some((s) => s.offsetParent && s.textContent === 'Count up numbers')")?
                == true,
            "…and is on text that has one",
        );
        let pan = page.evaluate(
            "(()=>{const r=[...document.querySelectorAll('.ed-props .ed-row')].find((x) => x.querySelector('span')?.textContent === 'Pan & zoom');return Boolean(r?.querySelector('input[type=\"checkbox\"]'))})()",
        )?;
        check(
            &mut results,
            pan == json!(true),
            "Pan & zoom is a switch, not a None/Ken Burns dropdown",
        );
        deselect(&mut page)?;
        check(
            &mut results,
            page.evaluate("window.bento.selection.length === 0")? == true,
            "nothing selected: the slide's own panel",
        );
        tab(&mut page, 1)?;
        let trans = page.evaluate(
            "(()=>{const s=document.querySelector('.ed-props [aria-label=\"Transition\"].ed-seg');return s&&{glyphs:s.querySelectorAll('button > svg').length,captioned:[...document.querySelectorAll('.ed-props .ed-row > span:first-child')].some((c)=>c.offsetParent&&c.textContent==='Transition')}})()",
        )?;
        check(
            &mut results,
            trans["glyphs"].as_u64() == Some(5) && trans["captioned"] == json!(false),
            format!(
                "the slide's Transition is five glyphs under its section, not labelled twice ({})",
                serde_json::to_string(&trans).map_err(invalid)?
            ),
        );
        tab(&mut page, 0)?;
        select(&mut page, "box")?;
        let heads = strings(&page.evaluate(
            "[...document.querySelectorAll('.ed-props > .ed-section')].filter((h) => h.offsetParent).map((h) => h.textContent)",
        )?);
        check(
            &mut results,
            heads.iter().any(|head| head == "Placeholder role")
                && !heads.iter().any(|head| head == "Layout"),
            format!(
                "the role section is named for what it holds ({})",
                heads.join(", ")
            ),
        );
        let errors = exceptions(&mut page);
        check(
            &mut results,
            errors.is_empty(),
            format!("no page error ({})", errors.join(" | ")),
        );
        close(&mut browser, &mut page)?;
    }

    println!("\n3 · captions fit (en, de, pt at 1280)\n");
    for locale in ["en-US", "de-DE", "pt-BR"] {
        let (browser, mut page) = boot(&shell_url, locale, None)?;
        let mut browser = Some(browser);
        let mut worst_lines = 0i64;
        let mut worst_text = String::new();
        for id in ["frame", "kid", "box", "num", "line", "chart", "table", "code"] {
            select(&mut page, id)?;
            for tab_index in [0usize, 1, 2] {
                tab(&mut page, tab_index)?;
                let value = page.evaluate(
                    "(()=>{let best={lines:0,text:''};for(const s of document.querySelectorAll('.ed-props .ed-row > span:first-child')){if(!s.offsetParent||s.parentElement.classList.contains('ed-row-stack'))continue;const line=parseFloat(getComputedStyle(s).lineHeight)||14;const lines=Math.round(s.offsetHeight/line);if(lines>best.lines)best={lines,text:s.textContent}}return best})()",
                )?;
                let lines = value["lines"].as_i64().unwrap_or(0);
                if lines > worst_lines {
                    worst_lines = lines;
                    worst_text = value["text"].as_str().unwrap_or("").to_string();
                }
            }
        }
        check(
            &mut results,
            worst_lines <= 2,
            format!(
                "[{locale}] no caption beside its control takes more than two lines (worst: {worst_lines} — \"{worst_text}\")"
            ),
        );
        close(&mut browser, &mut page)?;
    }

    println!("\n4 · side tabs never cut a word (8 core locales)\n");
    for locale in [
        "en-US", "de-DE", "es-ES", "fr-FR", "it-IT", "ja-JP", "pt-BR", "zh-CN",
    ] {
        let (browser, mut page) = boot(&shell_url, locale, None)?;
        let mut browser = Some(browser);
        let mut cut: Vec<String> = Vec::new();
        for view in ["slides", "layers", "tokens"] {
            click_selector(&mut page, &format!(".ed-side-tabs [data-view=\"{view}\"]"))?;
            sleep(150);
            let found = page.evaluate(
                "[...document.querySelectorAll('.ed-side-tabs button')].flatMap((b) => { const shownText = [...b.querySelectorAll('*'), b].filter((n) => n.childNodes.length && [...n.childNodes].some((c) => c.nodeType === 3 && c.textContent.trim())); return shownText.filter((n) => n.offsetParent && n.scrollWidth > n.clientWidth + 1).map(() => b.getAttribute('aria-label') || b.textContent) })",
            )?;
            cut.extend(strings(&found));
        }
        let named = page.evaluate(
            "[...document.querySelectorAll('.ed-side-tabs button')].every((b) => b.getAttribute('aria-label'))",
        )? == true;
        check(
            &mut results,
            cut.is_empty() && named,
            format!(
                "[{locale}] no side tab is cut short, and each is named ({})",
                if cut.is_empty() {
                    "none cut".to_string()
                } else {
                    cut.join(", ")
                }
            ),
        );
        close(&mut browser, &mut page)?;
    }

    println!("\n5 · dark mode: a control's edge reads\n");
    {
        let (browser, mut page) = boot(&shell_url, "en-US", Some("dark"))?;
        let mut browser = Some(browser);
        select(&mut page, "box")?;
        let c = page.evaluate(
            "(()=>{const rgb=(s)=>s.match(/\\d+(\\.\\d+)?/g).slice(0,3).map(Number);const lum=([r,g,b])=>{const f=(v)=>{v/=255;return v<=0.03928?v/12.92:((v+0.055)/1.055)**2.4};return 0.2126*f(r)+0.7152*f(g)+0.0722*f(b)};const ratio=(a,b)=>{const [x,y]=[lum(a),lum(b)].sort((m,n)=>n-m);return (x+0.05)/(y+0.05)};const field=document.querySelector('.ed-props input.ed-num');const panel=rgb(getComputedStyle(document.querySelector('.ed-props')).backgroundColor);const hot=rgb(getComputedStyle(document.documentElement).getPropertyValue('--field-line-hot').trim().replace(/^#(..)(..)(..)$/,(_,r,g,b)=>`rgb(${parseInt(r,16)},${parseInt(g,16)},${parseInt(b,16)})`));return {theme:document.documentElement.dataset.theme,rest:Math.round(ratio(rgb(getComputedStyle(field).borderTopColor),panel)*100)/100,hot:Math.round(ratio(hot,panel)*100)/100}})()",
        )?;
        let rest = c["rest"].as_f64().unwrap_or(0.0);
        let hot = c["hot"].as_f64().unwrap_or(0.0);
        check(
            &mut results,
            c["theme"] == json!("dark") && rest >= 1.3 && hot >= 3.0,
            format!(
                "a field's edge is quiet but present at rest ({}:1) and ≥3:1 under the pointer ({}:1) on the dark panel",
                number_text(&c["rest"]),
                number_text(&c["hot"])
            ),
        );
        close(&mut browser, &mut page)?;
    }

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let total = results.len();
    let failed = total - passed;
    if machine {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "command":"test-slides-ux-craft-browser",
                "original_source_sha256":PIN,
                "checks":total,
                "passed":passed,
                "failed":failed
            }))
            .map_err(invalid)?
        );
    }
    println!("\n{passed}/{total} checks passed");
    if failed > 0 {
        return Err(invalid(format!(
            "{failed} slides ux craft browser checks failed"
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_ux_craft_pins_the_complete_original() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(handles("test-slides-ux-craft-browser"));
        assert!(!handles("test-slides-inspector-look-browser"));
        assert_eq!(normalized_hash(&root.join(SOURCE)).unwrap(), PIN);
    }
}
