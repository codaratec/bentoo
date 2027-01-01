// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides inspector-look browser rig.
//! The original wrapper is pinned; three locales, every showcase element and
//! all inspector tabs are measured in Chrome via Rust/CDP without Playwright
//! or a JavaScript host process.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    fs, io,
    path::Path,
    thread,
    time::Duration,
};

const SOURCE: &str = "scripts/test-slides-inspector-look-browser.mjs";
const PIN: &str = "24615e2e34e66ebcdf7b0409622d016f646d1bc46c10a777b05ffc5da62b5cac";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
const LOCALES: [&str; 3] = ["en-US", "pt-BR", "de-DE"];

const REFUSE_POINTER_LOCK: &str = "Element.prototype.requestPointerLock = function () { return Promise.reject(new Error('rig: pointer lock refused')) };";

const MEASURE: &str = r#"(() => {
  const h = document.querySelector('.ed-props'), pr = h.getBoundingClientRect()
  const name = (c) => (c.closest('.ed-row')?.firstElementChild?.textContent || c.textContent || c.tagName).trim().slice(0, 32)
  const o = [...h.querySelectorAll('button, select, input, span, label, p')].filter((c) => c.offsetParent && c.getBoundingClientRect().right > pr.right - 1).map(name)
  const m = document.createElement('canvas').getContext('2d')
  const t = [...h.querySelectorAll('select')].filter((s) => s.offsetParent && !s.parentElement.classList.contains('ed-row-stack')).filter((s) => {
    m.font = getComputedStyle(s).font
    return m.measureText(s.options[s.selectedIndex]?.text ?? '').width > s.clientWidth - 20
  }).map((s) => `${name(s)}: ${s.options[s.selectedIndex]?.text}`)
  const lap = [...h.querySelectorAll('.ed-mini')].filter((x) => x.offsetParent).filter((x) => {
    const sp = x.querySelector(':scope > span'), inp = x.querySelector('input')
    if (!sp || !inp) return false
    const l = sp.getBoundingClientRect(), f = inp.getBoundingClientRect()
    return l.right > f.left + parseFloat(getComputedStyle(inp).paddingLeft) + 0.5
  }).map((x) => x.querySelector(':scope > span').textContent)
  return { o, t, lap }
})()"#;

const LOAD_BOXES: &str = r#"(() => {
  const d = JSON.parse(JSON.stringify(window.bento.doc))
  const box = (id, x) => ({ id, type: 'shape', shape: 'rect', x, y: 200, w: 160, h: 100, rotation: 0, opacity: 1, fill: '#5E7699' })
  d.slides = [{ id: 's1', background: '#ffffff', notes: '', elements: [box('a', 100), box('b', 500), box('c', 900)] }]
  window.bento.loadDoc(JSON.stringify(d))
})()"#;

const PICK: &str = r#"(ids) => { for (const [i, id] of ids.entries()) document.querySelector(`.ed-layer[data-id="${id}"]`)?.dispatchEvent(new MouseEvent('click', { bubbles: true, shiftKey: i > 0 })) }"#;

const KIT: &str = r#"(() => {
  const bs = [...document.querySelectorAll('.ed-props .ed-layer-block .ed-toolbar .ed-tool')]
  const f = (x) => x.getBoundingClientRect()
  const host = document.querySelector('.ed-props').getBoundingClientRect()
  const rs = bs.map(f)
  return {
    n: bs.length,
    icons: bs.every((b) => b.querySelector('svg') && !b.textContent.trim() && b.title && b.getAttribute('aria-label')),
    rows: new Set(rs.map((r) => Math.round(r.top))).size,
    clear: rs.every((r, i) => r.left >= host.left && r.right <= host.right &&
      rs.every((o, j) => j === i || r.right <= o.left + 0.5 || o.right <= r.left + 0.5 || r.bottom <= o.top + 0.5 || o.bottom <= r.top + 0.5)),
  }
})()"#;

const INSIDE: &str = r#"(() => {
  const m = [...document.querySelectorAll('.ed-props .ed-mini')].find((x) => x.querySelector('span')?.textContent === 'X')
  if (!m) return false
  const inp = m.querySelector('input'), f = inp.getBoundingClientRect(), l = m.querySelector('span').getBoundingClientRect()
  return l.left >= f.left && l.right <= f.right && l.top >= f.top && l.bottom <= f.bottom &&
    parseFloat(getComputedStyle(inp).paddingLeft) >= l.right - f.left
})()"#;

const FILL_SCOPE: &str = ".ed-props .ed-section[data-key=\"Fill\"] + .ed-section-body";
const STROKE_SCOPE: &str = ".ed-props .ed-section[data-key=\"Stroke\"] + .ed-section-body";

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
            "slides inspector-look original source changed; review its complete body before updating the pin",
        ));
    }
    let shell = root.join(SHELL).canonicalize().map_err(|_| {
        invalid(
            "slides packaged shell is missing; build it with bentoo build --app slides before running this rig",
        )
    })?;
    let shell_hash = format!("{:x}", Sha256::digest(fs::read(&shell)?));
    Ok((shell.to_string_lossy().into_owned(), shell_hash))
}

fn custom_words(root: &Path) -> io::Result<Vec<String>> {
    let dir = root.join("slides/src/i18n");
    let re = regex::Regex::new(r#""Custom…":\s*"([^"]*)""#).map_err(invalid)?;
    let mut paths = Vec::new();
    let mut files: Vec<_> = fs::read_dir(&dir)?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension().and_then(|ext| ext.to_str()) == Some("ts")
                && path.file_name().and_then(|name| name.to_str()) != Some("packed.ts")
        })
        .collect();
    files.sort();
    paths.extend(files);
    let packs = dir.join("packs");
    if packs.is_dir() {
        let mut entries: Vec<_> = fs::read_dir(&packs)?
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.is_file())
            .collect();
        entries.sort();
        paths.extend(entries);
    }
    let mut words = Vec::new();
    for path in paths {
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        let Some(caps) = re.captures(&text) else {
            continue;
        };
        let Some(value) = caps.get(1) else {
            continue;
        };
        let word = value.as_str().trim_end_matches('…');
        if !word.is_empty() {
            words.push(word.to_string());
        }
    }
    Ok(words)
}

fn check(results: &mut Vec<(bool, String)>, condition: bool, message: impl Into<String>) {
    let message = message.into();
    println!("  {}    {}", if condition { "ok" } else { "FAIL" }, message);
    results.push((condition, message));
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
            "type": kind,
            "x": x,
            "y": y,
            "button": button,
            "buttons": buttons,
            "clickCount": 1,
            "pointerType": "mouse"
        }),
    )?;
    Ok(())
}

fn click_at(page: &mut Page, x: f64, y: f64) -> io::Result<()> {
    mouse(page, "mouseMoved", x, y, "none", 0)?;
    mouse(page, "mousePressed", x, y, "left", 1)?;
    mouse(page, "mouseReleased", x, y, "left", 0)?;
    Ok(())
}

fn click_expr(page: &mut Page, expression: &str) -> io::Result<()> {
    let point = page.evaluate(&format!(
        "(()=>{{const e={expression};if(!e)return null;e.scrollIntoView({{block:'center',inline:'nearest'}});const r=e.getBoundingClientRect();if(!r.width||!r.height)return null;return {{x:r.x+r.width/2,y:r.y+r.height/2}}}})()"
    ))?;
    let (Some(x), Some(y)) = (point["x"].as_f64(), point["y"].as_f64()) else {
        return Err(invalid(format!("missing element {expression}")));
    };
    click_at(page, x, y)?;
    Ok(())
}

fn click_selector(page: &mut Page, selector: &str) -> io::Result<()> {
    click_expr(page, &format!("document.querySelector({})", json!(selector)))
}

fn key(
    page: &mut Page,
    name: &str,
    code: &str,
    vk: u32,
    modifiers: u32,
    text: Option<&str>,
) -> io::Result<()> {
    for kind in ["rawKeyDown", "keyUp"] {
        let mut params = json!({
            "type": kind,
            "key": name,
            "code": code,
            "windowsVirtualKeyCode": vk,
            "nativeVirtualKeyCode": vk,
            "modifiers": if kind == "keyUp" { 0 } else { modifiers }
        });
        if kind == "rawKeyDown" {
            if let Some(value) = text {
                params["text"] = json!(value);
                params["unmodifiedText"] = json!(value);
            }
        }
        page.command("Input.dispatchKeyEvent", params)?;
    }
    Ok(())
}

fn escape(page: &mut Page) -> io::Result<()> {
    key(page, "Escape", "Escape", 27, 0, None)
}

fn enter(page: &mut Page) -> io::Result<()> {
    key(page, "Enter", "Enter", 13, 0, Some("\r"))
}

fn fill_expr(page: &mut Page, expression: &str, text: &str, with_enter: bool) -> io::Result<()> {
    let focused = page.evaluate(&format!(
        "(()=>{{const e={expression};if(!e)return false;e.scrollIntoView({{block:'center',inline:'nearest'}});e.focus();e.select?.();return true}})()"
    ))? == true;
    if !focused {
        return Err(invalid(format!("missing input {expression}")));
    }
    page.command(
        "Input.dispatchKeyEvent",
        json!({"type":"rawKeyDown","key":"a","code":"KeyA","windowsVirtualKeyCode":65,"nativeVirtualKeyCode":65,"modifiers":2}),
    )?;
    page.command(
        "Input.dispatchKeyEvent",
        json!({"type":"keyUp","key":"a","code":"KeyA","windowsVirtualKeyCode":65,"nativeVirtualKeyCode":65,"modifiers":0}),
    )?;
    page.command("Input.insertText", json!({"text": text}))?;
    if with_enter {
        enter(page)?;
    }
    Ok(())
}

fn element_box(page: &mut Page, expression: &str) -> io::Result<(f64, f64, f64, f64)> {
    let value = page.evaluate(&format!(
        "(()=>{{const e={expression};if(!e)return null;e.scrollIntoView({{block:'center',inline:'nearest'}});const r=e.getBoundingClientRect();if(!r.width||!r.height)return null;return {{x:r.x,y:r.y,w:r.width,h:r.height}}}})()"
    ))?;
    let (Some(x), Some(y), Some(w), Some(h)) = (
        value["x"].as_f64(),
        value["y"].as_f64(),
        value["w"].as_f64(),
        value["h"].as_f64(),
    ) else {
        return Err(invalid(format!("missing element box {expression}")));
    };
    Ok((x, y, w, h))
}

fn drag_horizontal(
    page: &mut Page,
    from_x: f64,
    to_x: f64,
    y: f64,
    steps: u32,
    release: bool,
) -> io::Result<f64> {
    mouse(page, "mouseMoved", from_x, y, "none", 0)?;
    mouse(page, "mousePressed", from_x, y, "left", 1)?;
    let mut last_in_view = from_x;
    for step in 1..=steps {
        let t = step as f64 / steps as f64;
        let x = from_x + (to_x - from_x) * t;
        if x >= 0.0 {
            mouse(page, "mouseMoved", x, y, "none", 1)?;
            last_in_view = x;
        } else {
            // headless Chrome drops CDP mouse moves left of the viewport; the
            // scrub's own window pointermove listener takes the same coordinates
            page.evaluate(&format!(
                "(()=>{{window.dispatchEvent(new PointerEvent('pointermove',{{clientX:{x},clientY:{y},bubbles:true}}));return true}})()"
            ))?;
        }
    }
    if release {
        mouse(page, "mouseReleased", last_in_view, y, "left", 0)?;
    }
    Ok(last_in_view)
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

fn errors(page: &mut Page) -> Vec<String> {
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

fn arrive(browser: &Browser, shell: &str, locale: &str) -> io::Result<Page> {
    let lang = match locale {
        "pt-BR" => "pt",
        "de-DE" => "de",
        _ => "en",
    };
    let init = format!(
        "{REFUSE_POINTER_LOCK}try{{localStorage.setItem('bento-lang',{lang})}}catch(e){{}}",
        lang = json!(lang)
    );
    let mut page = browser.page()?;
    page.set_auto_dismiss_dialogs(true);
    page.command("Page.enable", json!({}))?;
    page.command("Page.bringToFront", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1440,"height":1000,"deviceScaleFactor":1,"mobile":false}),
    )?;
    page.command("Emulation.setLocaleOverride", json!({"locale": locale}))?;
    page.command(
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source": init}),
    )?;
    page.command(
        "Fetch.enable",
        json!({"patterns":[
            {"urlPattern":"http://*","requestStage":"Request"},
            {"urlPattern":"https://*","requestStage":"Request"}
        ]}),
    )?;
    let url =
        reqwest::Url::from_file_path(shell).map_err(|_| invalid("invalid packaged shell path"))?;
    page.command("Page.navigate", json!({"url": url.as_str()}))?;
    page.wait("!!window.bento?.doc && !!document.querySelector('.ed-props .ed-tabs')")?;
    Ok(page)
}

fn measure(
    page: &mut Page,
    over: &mut BTreeSet<String>,
    cut: &mut BTreeSet<String>,
    lap: &mut BTreeSet<String>,
) -> io::Result<()> {
    let value = page.evaluate(MEASURE)?;
    over.extend(strings(&value["o"]));
    cut.extend(strings(&value["t"]));
    lap.extend(strings(&value["lap"]));
    Ok(())
}

fn kit(page: &mut Page) -> io::Result<Value> {
    page.evaluate(KIT)
}

fn fill_hex(page: &mut Page, value: &str) -> io::Result<()> {
    fill_expr(
        page,
        &format!("document.querySelector({})", json!(format!("{FILL_SCOPE} .ed-color-hex"))),
        value,
        true,
    )?;
    thread::sleep(Duration::from_millis(200));
    Ok(())
}

fn fill_value(page: &mut Page) -> io::Result<String> {
    let value = page.evaluate("window.bento.doc.slides[0].elements[0].fill")?;
    Ok(value.as_str().unwrap_or("").to_lowercase())
}

fn stroke_width(page: &mut Page) -> io::Result<Value> {
    page.evaluate("window.bento.doc.slides[0].elements[0].strokeWidth")
}

fn stroke_head_label(page: &mut Page) -> io::Result<String> {
    let value = page.evaluate(
        "document.querySelector('.ed-props .ed-section[data-key=\"Stroke\"] .ed-sec-act:not(.ed-sec-cat)')?.getAttribute('aria-label') ?? ''",
    )?;
    Ok(value.as_str().unwrap_or("").to_string())
}

fn alpha_value(page: &mut Page) -> io::Result<String> {
    let value = page.evaluate(&format!(
        "document.querySelector({})?.value ?? ''",
        json!(format!("{STROKE_SCOPE} .ed-color-alpha input"))
    ))?;
    Ok(value.as_str().unwrap_or("").to_string())
}

fn english_section(page: &mut Page, results: &mut Vec<(bool, String)>) -> io::Result<()> {
    page.evaluate(LOAD_BOXES)?;
    thread::sleep(Duration::from_millis(400));
    let pick = |page: &mut Page, ids: &[&str]| -> io::Result<()> {
        page.evaluate(&format!("({PICK})({})", json!(ids)))?;
        thread::sleep(Duration::from_millis(200));
        Ok(())
    };
    click_expr(
        page,
        "document.querySelector('.ed-props .ed-tabs [role=tab]')",
    )?;
    pick(page, &["a"])?;
    let k = kit(page)?;
    check(
        results,
        k["icons"] == true,
        "every toolbar button is an icon with a hint and a name",
    );
    check(
        results,
        k["n"] == 9 && k["rows"] == 1 && k["clear"] == true,
        format!(
            "one element: align, flip and the order menu on ONE line, none covered ({} tools, {} lines)",
            k["n"], k["rows"]
        ),
    );
    pick(page, &["a", "b"])?;
    let k = kit(page)?;
    check(
        results,
        k["n"] == 16 && k["clear"] == true,
        format!(
            "two: match width/height, Group and the four booleans join, none covered ({})",
            k["n"]
        ),
    );
    pick(page, &["a", "b", "c"])?;
    let k = kit(page)?;
    check(
        results,
        k["n"] == 18 && k["clear"] == true,
        format!(
            "three: even gaps join them, none covered or out of the panel ({})",
            k["n"]
        ),
    );
    pick(page, &["a"])?;
    check(
        results,
        page.evaluate(INSIDE)? == true,
        "a numeric pair carries its label inside the field",
    );

    click_expr(
        page,
        "document.querySelector('.ed-props .ed-tabs [role=tab]')",
    )?;
    let hex_state = page.evaluate(&format!(
        "(()=>{{const row=document.querySelector({scope});const els=row?row.querySelectorAll('.ed-color-hex'):[];return {{count:els.length,value:els[0]?.value??''}}}})()",
        scope = json!(FILL_SCOPE)
    ))?;
    let hex_count = hex_state["count"].as_u64().unwrap_or(0);
    let hex_value = hex_state["value"].as_str().unwrap_or("").to_string();
    let valid_hex = hex_value.len() == 6
        && hex_value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    check(
        results,
        hex_count == 1 && valid_hex,
        format!("the Fill section shows its hex value ({hex_value})"),
    );
    fill_hex(page, "ff0000")?;
    let fill = fill_value(page)?;
    check(
        results,
        fill == "#ff0000",
        format!("typing a hex sets the colour ({fill})"),
    );
    fill_hex(page, "0f0")?;
    check(
        results,
        fill_value(page)? == "#00ff00",
        "a three-digit hex is understood",
    );
    fill_hex(page, "nope")?;
    let fill = fill_value(page)?;
    let after_nonsense = page.evaluate(&format!(
        "document.querySelector({})?.value ?? ''",
        json!(format!("{FILL_SCOPE} .ed-color-hex"))
    ))?;
    check(
        results,
        fill == "#00ff00" && after_nonsense == json!("00ff00"),
        "nonsense is refused and the field shows the colour again",
    );

    check(
        results,
        stroke_head_label(page)? == "Add stroke",
        "a box with no stroke offers + Add stroke on the header",
    );
    click_expr(
        page,
        "document.querySelector('.ed-props .ed-section[data-key=\"Stroke\"] .ed-sec-act:not(.ed-sec-cat)')",
    )?;
    thread::sleep(Duration::from_millis(250));
    check(
        results,
        stroke_width(page)?.as_f64().unwrap_or(0.0) > 0.0,
        "and + adds one",
    );
    let before = alpha_value(page)?;
    let (px, py, pw, ph) = element_box(
        page,
        &format!("document.querySelector({})", json!(format!("{STROKE_SCOPE} .ed-color-alpha .ed-unit"))),
    )?;
    let start_x = px + pw / 2.0;
    let center_y = py + ph / 2.0;
    drag_horizontal(page, start_x, start_x - 40.0, center_y, 6, true)?;
    thread::sleep(Duration::from_millis(250));
    let after = alpha_value(page)?;
    let before_num: f64 = before.parse().unwrap_or(0.0);
    let after_num: f64 = after.parse().unwrap_or(0.0);
    check(
        results,
        after_num < before_num,
        format!("the % inside the field scrubs the opacity ({before} → {after})"),
    );
    fill_expr(
        page,
        &format!(
            "document.querySelector({})",
            json!(format!("{STROKE_SCOPE} .ed-color-alpha input"))
        ),
        "0",
        true,
    )?;
    thread::sleep(Duration::from_millis(250));
    let at0 = page.evaluate(&format!(
        "(()=>{{const field=document.querySelector({});return {{field:field?field.value:null,width:window.bento.doc.slides[0].elements[0].strokeWidth}}}})()",
        json!(format!("{STROKE_SCOPE} .ed-color-alpha input"))
    ))?;
    check(
        results,
        at0["field"] == json!("0") && at0["width"].as_f64().is_some_and(|width| width > 0.0),
        format!(
            "a stroke at 0% opacity keeps its row and its weight ({})",
            serde_json::to_string(&at0).map_err(invalid)?
        ),
    );
    check(
        results,
        stroke_head_label(page)? != "Add stroke",
        "and the header does not offer to add a first stroke over it",
    );
    click_expr(
        page,
        &format!(
            "document.querySelector({})",
            json!(format!("{STROKE_SCOPE} .ed-paint-remove"))
        ),
    )?;
    thread::sleep(Duration::from_millis(250));
    check(
        results,
        stroke_width(page)?.as_f64() == Some(0.0),
        "the row’s − takes the stroke away",
    );

    let swatch = page.evaluate(&format!(
        "(()=>{{const b=document.querySelector({scope});if(!b)return {{sw:0,vis:false}};const sw=b.querySelectorAll('.ed-swatch').length;const p=b.querySelector('.ed-palette');let vis=false;if(p){{const r=p.getBoundingClientRect();vis=(r.width>0||r.height>0)&&getComputedStyle(p).visibility!=='hidden'}}return {{sw,vis}}}})()",
        scope = json!(FILL_SCOPE)
    ))?;
    check(
        results,
        swatch["sw"].as_u64() == Some(0) || swatch["vis"] != true,
        "the theme colours are not strewn above the field",
    );
    click_selector(
        page,
        ".ed-props .ed-section[data-key=\"Fill\"] .ed-sec-cat",
    )?;
    thread::sleep(Duration::from_millis(150));
    let items = page.evaluate(
        "(()=>{const it=document.querySelectorAll('.ed-tokpick-opt');return {n:it.length,first:(it[0]?.textContent??'').trim()}})()",
    )?;
    let item_count = items["n"].as_u64().unwrap_or(0);
    let first_text = items["first"].as_str().unwrap_or("");
    check(
        results,
        item_count >= 3 && !first_text.is_empty(),
        format!("the Fill ⠿ opens the theme's colours, named ({item_count})"),
    );
    click_expr(page, "document.querySelectorAll('.ed-tokpick-opt')[2]")?;
    thread::sleep(Duration::from_millis(250));
    let linked = page.evaluate(
        "JSON.stringify(window.bento.doc.slides[0].elements[0].themeRefs ?? null)",
    )?;
    let token = page.evaluate(&format!(
        "(()=>{{const t=document.querySelector({sel});return {{count:t?1:0,text:t?.textContent??''}}}})()",
        sel = json!(format!("{FILL_SCOPE} .ed-color-token"))
    ))?;
    let linked_ok = linked.as_str() != Some("null");
    let token_text = token["text"].as_str().unwrap_or("");
    check(
        results,
        linked_ok && token["count"].as_u64() == Some(1),
        format!(
            "a theme colour is recorded as one, and the field shows its name ({token_text})"
        ),
    );
    click_expr(
        page,
        &format!(
            "document.querySelector({})",
            json!(format!("{FILL_SCOPE} .ed-color-token .ed-color-detach"))
        ),
    )?;
    thread::sleep(Duration::from_millis(250));
    let detached = page.evaluate(&format!(
        "(()=>({{linked:!!window.bento.doc.slides[0].elements[0].themeRefs?.fill,hex:document.querySelectorAll({hex}).length}}))()",
        hex = json!(format!("{FILL_SCOPE} .ed-color-hex"))
    ))?;
    check(
        results,
        detached["linked"] == false && detached["hex"].as_u64() == Some(1),
        "detaching makes it a plain colour again",
    );

    escape(page)?;
    click_at(page, 5.0, 500.0)?;
    thread::sleep(Duration::from_millis(250));
    let tiles = page.evaluate(
        "(()=>{const bs=[...document.querySelectorAll('.ed-props .ed-page-tile')];return {n:bs.length,shapes:bs.map(b=>{const r=b.querySelector('.ed-page-shape')?.getBoundingClientRect();return r?Math.round(r.width/r.height*100)/100:0})}})()",
    )?;
    let tile_count = tiles["n"].as_u64().unwrap_or(0);
    let shapes: Vec<f64> = tiles["shapes"]
        .as_array()
        .map(|array| array.iter().filter_map(Value::as_f64).collect())
        .unwrap_or_default();
    let shapes_text = shapes
        .iter()
        .map(|value| {
            if (value.fract()).abs() < f64::EPSILON {
                format!("{}", *value as i64)
            } else {
                format!("{value}")
            }
        })
        .collect::<Vec<_>>()
        .join(" ");
    check(
        results,
        tile_count == 7
            && shapes.first().is_some_and(|value| *value > 1.7)
            && shapes.get(3).is_some_and(|value| *value < 0.6),
        format!("seven tiles, each drawn at its proportions ({shapes_text})"),
    );
    click_expr(page, "document.querySelectorAll('.ed-props .ed-page-tile')[1]")?;
    thread::sleep(Duration::from_millis(250));
    let size = page.evaluate("window.bento.doc.size.width + 'x' + window.bento.doc.size.height")?;
    check(
        results,
        size == json!("960x720"),
        "one click sets 4:3",
    );
    let chosen = page.evaluate(
        "document.querySelector('.ed-props .ed-page-tile[aria-checked=\"true\"]')?.getAttribute('aria-label') ?? ''",
    )?;
    check(
        results,
        chosen == json!("Classic 4:3"),
        "and the tile shows it is chosen",
    );
    let last = tile_count.saturating_sub(1);
    click_expr(
        page,
        &format!("document.querySelectorAll('.ed-props .ed-page-tile')[{last}]"),
    )?;
    thread::sleep(Duration::from_millis(150));
    let visible = page.evaluate(
        "(()=>{const e=document.querySelector('.ed-props .ed-page-tiles + .ed-grid2 .ed-mini');if(!e)return false;const r=e.getBoundingClientRect();return (r.width>0||r.height>0)&&getComputedStyle(e).visibility!=='hidden'})()",
    )?;
    check(
        results,
        visible == true,
        "Custom opens W and H",
    );
    let (wx, wy, _ww, wh) = element_box(
        page,
        "document.querySelector('.ed-props .ed-page-tiles + .ed-grid2 .ed-mini span')",
    )?;
    let wy = wy + wh / 2.0;
    let last_x = drag_horizontal(page, wx + 3.0, wx - 2000.0, wy, 40, false)?;
    let width_value = page.evaluate(
        "document.querySelector('.ed-props .ed-page-tiles + .ed-grid2 .ed-mini input')?.value ?? ''",
    )?;
    check(
        results,
        width_value == json!("320"),
        format!("a width drag stops at 320 ({})", value_text(&width_value)),
    );
    mouse(page, "mouseReleased", last_x, wy, "left", 0)?;    thread::sleep(Duration::from_millis(250));
    let deck_width = page.evaluate("window.bento.doc.size.width")?;
    check(
        results,
        deck_width.as_f64() == Some(320.0),
        "and the deck agrees",
    );
    Ok(())
}

fn value_text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

fn german_section(
    page: &mut Page,
    words: &[String],
    results: &mut Vec<(bool, String)>,
) -> io::Result<()> {
    escape(page)?;
    click_at(page, 5.0, 500.0)?;
    thread::sleep(Duration::from_millis(250));
    click_expr(
        page,
        "document.querySelector('.ed-props .ed-tabs [role=tab]')",
    )?;
    thread::sleep(Duration::from_millis(150));
    let cut = page.evaluate(&format!(
        "((words) => {{ const cap = document.querySelector('.ed-props .ed-page-tile:last-child > span:last-child'); if (!cap?.clientWidth) return ['(the tile is not showing)']; const keep = cap.textContent; const bad = words.filter((w) => {{ cap.textContent = w; return cap.scrollWidth > cap.clientWidth + 0.5 }}); cap.textContent = keep; return bad; }})({})",
        json!(words)
    ))?;
    let cut = strings(&cut);
    check(
        results,
        words.len() > 20 && cut.is_empty(),
        format!(
            "the Custom tile reads in full in all {} languages{}",
            words.len(),
            if cut.is_empty() {
                String::new()
            } else {
                format!(" (cut: {})", cut.join(", "))
            }
        ),
    );
    Ok(())
}

fn run_locale(
    shell: &str,
    locale: &str,
    words: &[String],
    results: &mut Vec<(bool, String)>,
) -> io::Result<()> {
    let browser = Browser::launch()?;
    let mut page = arrive(&browser, shell, locale)?;
    let tag = format!("[{locale}]");
    let width = page.evaluate(
        "Math.round(document.querySelector('.ed-props').getBoundingClientRect().width)",
    )?;
    let mut over = BTreeSet::new();
    let mut cut = BTreeSet::new();
    let mut lap = BTreeSet::new();
    let slides = page
        .evaluate("window.bento.doc.slides.length")?
        .as_u64()
        .unwrap_or(0);
    for slide in 0..slides {
        page.evaluate(&format!(
            "document.querySelectorAll('.ed-sidebar .ed-thumb')[{slide}]?.click()"
        ))?;
        thread::sleep(Duration::from_millis(120));
        let ids_value = page.evaluate(&format!(
            "window.bento.doc.slides[{slide}].elements.map((e) => e.id)"
        ))?;
        let mut ids: Vec<Value> = vec![Value::Null];
        if let Some(array) = ids_value.as_array() {
            ids.extend(array.iter().cloned());
        }
        for id in ids {
            if id.is_null() {
                escape(&mut page)?;
            } else {
                let id = id.as_str().unwrap_or("");
                page.evaluate(&format!(
                    "document.querySelector({})?.click()",
                    json!(format!(".ed-layer[data-id=\"{id}\"]"))
                ))?;
            }
            thread::sleep(Duration::from_millis(60));
            let tab_count = page
                .evaluate("document.querySelectorAll('.ed-props .ed-tabs [role=tab]').length")?
                .as_u64()
                .unwrap_or(0);
            for tab in 0..tab_count {
                click_expr(
                    &mut page,
                    &format!(
                        "document.querySelectorAll('.ed-props .ed-tabs [role=tab]')[{tab}]"
                    ),
                )?;
                measure(&mut page, &mut over, &mut cut, &mut lap)?;
                thread::sleep(Duration::from_millis(60));
            }
        }
    }
    check(
        results,
        width.as_f64().is_some_and(|value| value <= 270.0),
        format!(
            "{tag} measured at the default width ({}px)",
            value_text(&width)
        ),
    );
    let over_text = over.iter().cloned().collect::<Vec<_>>().join(" | ");
    check(
        results,
        over.is_empty(),
        format!(
            "{tag} nothing reaches past the panel's edge{}",
            if over.is_empty() {
                String::new()
            } else {
                format!(": {over_text}")
            }
        ),
    );
    let cut_text = cut.iter().cloned().collect::<Vec<_>>().join(" | ");
    check(
        results,
        cut.is_empty(),
        format!(
            "{tag} no dropdown cuts off its value{}",
            if cut.is_empty() {
                String::new()
            } else {
                format!(": {cut_text}")
            }
        ),
    );
    let lap_text = lap.iter().cloned().collect::<Vec<_>>().join(" | ");
    check(
        results,
        lap.is_empty(),
        format!(
            "{tag} no in-field label runs into its value{}",
            if lap.is_empty() {
                String::new()
            } else {
                format!(": {lap_text}")
            }
        ),
    );
    if locale == "en-US" {
        english_section(&mut page, results)?;
    }
    if locale == "de-DE" {
        german_section(&mut page, words, results)?;
    }
    let page_errors = errors(&mut page);
    check(
        results,
        page_errors.is_empty(),
        format!(
            "{tag} no page errors{}",
            if page_errors.is_empty() {
                String::new()
            } else {
                format!(": {}", page_errors.join(" | "))
            }
        ),
    );
    page.command("Page.close", json!({}))?;
    drop(browser);
    Ok(())
}

pub fn handles(command: &str) -> bool {
    command == "test-slides-inspector-look-browser"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(io::Error::other(format!("unexpected argument: {other}"))),
        }
    }
    let (shell, shell_hash) = approve(root)?;
    let words = custom_words(root)?;
    let mut results = Vec::new();
    for locale in LOCALES {
        println!("\n[{locale}]\n");
        run_locale(&shell, locale, &words, &mut results)?;
    }
    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let total = results.len();
    let failed = total - passed;
    if machine {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "command": "test-slides-inspector-look-browser",
                "shell_sha256": shell_hash,
                "original_source_sha256": PIN,
                "custom_words": words.len(),
                "checks": total,
                "passed": passed,
                "failed": failed
            }))
            .map_err(invalid)?
        );
    }
    println!("\n{passed}/{total} checks passed");
    if failed > 0 {
        return Err(invalid(format!(
            "{failed} slides inspector-look browser checks failed"
        )));
    }
    println!("slides inspector: the panel fits its column in every language");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_inspector_look_pins_the_complete_original() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(handles("test-slides-inspector-look-browser"));
        assert!(!handles("test-slides-inspector-tabs-browser"));
        assert_eq!(normalized_hash(&root.join(SOURCE)).unwrap(), PIN);
        let words = custom_words(&root).unwrap();
        assert!(words.len() > 20);
        assert!(words.iter().any(|word| word == "Benutzerdefiniert"));
    }
}
