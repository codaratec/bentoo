// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native counterpart of the offline packaged draw PNG export rig.
//! The original wrapper is pinned; real downloads from the offline shell are
//! decoded in the page and measured in Rust for signature, IHDR dimensions,
//! painted pixels, page/selection flips, pixel budgets, failure recovery,
//! read-only content and password gating.
use crate::browser::{Browser, Page};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const SOURCE: &str = "scripts/test-draw-png-browser.mjs";
const PIN: &str = "5daa7af3c239034a4582bae8d0711a876a8dab3d3827161334f4c0b54fcac6a7";
const SHELL: &str = "draw/dist-single/Bento_Draw.bento.html";
const CLEAR: &str = "try{localStorage.clear();sessionStorage.clear()}catch{}";
const OPEN: &str = "<script type=\"application/bento+json\" id=\"bento-doc\">";
const DRAWING: &str = r##"{
  "format": "bento/draw", "version": 1, "router": 2, "docId": "png-fixture", "title": "PNG cases",
  "pages": [
    { "id": "first", "name": "First", "shapes": [{ "id": "wrong-page", "kind": "rect", "x": 0, "y": 0, "w": 1600, "h": 1000, "fill": "#E00000" }] },
    { "id": "current", "name": "Current", "bg": "#F0F4FF", "shapes": [
      { "id": "left", "kind": "rect", "x": -140, "y": -60, "w": 100, "h": 60, "fill": "#F06040", "text": "LEFT\n中文", "size": 18, "bold": true },
      { "id": "right", "kind": "rect", "x": 80, "y": 40, "w": 100, "h": 60, "rot": 30, "opacity": 0.75, "dash": "dashed", "fill": "#40A0F0", "text": "RIGHT", "size": 18 },
      { "id": "route", "kind": "edge", "from": { "el": "left", "side": "right" }, "to": { "el": "right", "side": "left" }, "route": "straight", "stroke": "#008000", "sw": 4, "text": "bridge" }
    ] },
    { "id": "blank", "name": "Blank", "shapes": [] },
    { "id": "blank-color", "name": "Blank color", "bg": "#123456", "shapes": [] },
    { "id": "large", "name": "Too wide", "shapes": [{ "id": "large-shape", "kind": "rect", "x": 0, "y": 0, "w": 9000, "h": 1 }] },
    { "id": "area", "name": "Too many pixels", "shapes": [{ "id": "area-shape", "kind": "rect", "x": 0, "y": 0, "w": 5000, "h": 5000 }] },
    { "id": "hostile", "name": "Hostile text", "bg": "url(https://example.invalid/background)", "shapes": [
      { "id": "hostile-shape", "kind": "rect", "x": 0, "y": 0, "w": 200, "h": 70, "fill": "url(https://example.invalid/image)", "text": "\"><image href=\"https://example.invalid/picture\">" }
    ] }
  ]
}"##;

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}

fn check(results: &mut Vec<(bool, String)>, condition: bool, message: impl Into<String>) {
    let message = message.into();
    println!(
        "  {}    {}",
        if condition { "ok" } else { "FAIL" },
        message
    );
    results.push((condition, message));
}

fn sleep(ms: u64) {
    thread::sleep(Duration::from_millis(ms));
}

fn approve(root: &Path) -> io::Result<String> {
    let source = fs::read_to_string(root.join(SOURCE))?;
    let pin = format!(
        "{:x}",
        Sha256::digest(source.replace("\r\n", "\n").as_bytes())
    );
    if pin != PIN {
        return Err(invalid(
            "draw PNG original source changed; review its complete body before updating the pin",
        ));
    }
    let shell = root.join(SHELL).canonicalize().map_err(|_| {
        invalid("draw packaged shell is missing; build it with bentoo build --app draw")
    })?;
    reqwest::Url::from_file_path(&shell)
        .map_err(|_| invalid("invalid packaged shell path"))
        .map(|url| url.to_string())
}

fn file_url(path: &Path) -> io::Result<String> {
    reqwest::Url::from_file_path(path)
        .map_err(|_| invalid("invalid file path"))
        .map(|url| url.to_string())
}

struct Scratch(PathBuf);
impl Scratch {
    fn new(prefix: &str) -> io::Result<Self> {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(invalid)?
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "bentoo-native-{prefix}-{}-{nonce}",
            std::process::id()
        ));
        fs::create_dir(&path)?;
        Ok(Self(path))
    }
    fn join(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        if self.0.parent() == Some(std::env::temp_dir().as_path())
            && self
                .0
                .file_name()
                .is_some_and(|s| s.to_string_lossy().starts_with("bentoo-native-draw-png-"))
        {
            for _ in 0..10 {
                if fs::remove_dir_all(&self.0).is_ok() {
                    break;
                }
                thread::sleep(Duration::from_millis(30));
            }
        }
    }
}

fn wait_for(page: &mut Page, expression: &str, secs: u64) -> io::Result<bool> {
    let until = Instant::now() + Duration::from_secs(secs);
    loop {
        if page.evaluate(expression)? == true {
            return Ok(true);
        }
        if Instant::now() >= until {
            return Ok(false);
        }
        sleep(50);
    }
}

fn mouse_click(page: &mut Page, x: f64, y: f64) -> io::Result<()> {
    page.command(
        "Input.dispatchMouseEvent",
        json!({"type":"mouseMoved","x":x,"y":y,"button":"none","buttons":0,"clickCount":0,"modifiers":0,"pointerType":"mouse"}),
    )?;
    page.command(
        "Input.dispatchMouseEvent",
        json!({"type":"mousePressed","x":x,"y":y,"button":"left","buttons":1,"clickCount":1,"modifiers":0,"pointerType":"mouse"}),
    )?;
    page.command(
        "Input.dispatchMouseEvent",
        json!({"type":"mouseReleased","x":x,"y":y,"button":"left","buttons":0,"clickCount":1,"modifiers":0,"pointerType":"mouse"}),
    )?;
    Ok(())
}

fn role_selector(role: &str) -> &'static str {
    match role {
        "button" => "button, [role=button]",
        "menuitem" => "[role=menuitem]",
        other => panic!("unsupported role {other}"),
    }
}

fn click_role(page: &mut Page, role: &str, name: &str, exact: bool) -> io::Result<()> {
    let selector = role_selector(role);
    let compare = if exact {
        format!("n==={}", json!(name))
    } else {
        format!("n.includes({})", json!(name))
    };
    let until = Instant::now() + Duration::from_secs(8);
    loop {
        let value = page.evaluate(&format!(
            r#"(()=>{{const acc=e=>((e.getAttribute('aria-label')||e.textContent||'').trim());const e=[...document.querySelectorAll({sel})].find(e=>{{const n=acc(e);return {cmp}&&(()=>{{const r=e.getBoundingClientRect();const c=getComputedStyle(e);return r.width>0&&r.height>0&&c.display!=='none'&&c.visibility!=='hidden'}})()}});if(!e)return null;e.scrollIntoView({{block:'center',inline:'center'}});const q=e.getBoundingClientRect();return {{x:q.x+q.width/2,y:q.y+q.height/2}}}})()"#,
            sel = json!(selector),
            cmp = compare
        ))?;
        if let (Some(x), Some(y)) = (value["x"].as_f64(), value["y"].as_f64()) {
            mouse_click(page, x, y)?;
            sleep(60);
            return Ok(());
        }
        if Instant::now() >= until {
            return Err(invalid(format!("missing visible {role} named {name}")));
        }
        sleep(50);
    }
}

fn role_attr(page: &mut Page, role: &str, name: &str, attr: &str) -> io::Result<Option<String>> {
    let value = page.evaluate(&format!(
        r#"(()=>{{const acc=e=>((e.getAttribute('aria-label')||e.textContent||'').trim());const e=[...document.querySelectorAll({sel})].find(e=>acc(e)==={name}&&(()=>{{const r=e.getBoundingClientRect();const c=getComputedStyle(e);return r.width>0&&r.height>0&&c.display!=='none'&&c.visibility!=='hidden'}})());return e?e.getAttribute({attr}):null}})()"#,
        sel = json!(role_selector(role)),
        name = json!(name),
        attr = json!(attr)
    ))?;
    Ok(value.as_str().map(|s| s.to_string()))
}

fn role_count(page: &mut Page, role: &str, name: &str) -> io::Result<usize> {
    Ok(page
        .evaluate(&format!(
            r#"(()=>{{const acc=e=>((e.getAttribute('aria-label')||e.textContent||'').trim());return [...document.querySelectorAll({sel})].filter(e=>acc(e)==={name}).length}})()"#,
            sel = json!(role_selector(role)),
            name = json!(name)
        ))?
        .as_u64()
        .unwrap_or(0) as usize)
}

fn wait_text(page: &mut Page, text: &str, secs: u64) -> io::Result<bool> {
    let until = Instant::now() + Duration::from_secs(secs);
    loop {
        let found = page.evaluate(&format!(
            r#"(()=>{{const t={text};return [...document.querySelectorAll('*')].some(e=>(e.textContent||'').trim()===t&&(()=>{{const r=e.getBoundingClientRect();return r.width>0&&r.height>0}})())}})()"#,
            text = json!(text)
        ))?;
        if found == true {
            return Ok(true);
        }
        if Instant::now() >= until {
            return Ok(false);
        }
        sleep(50);
    }
}

fn fill_selector(page: &mut Page, selector: &str, value: &str) -> io::Result<()> {
    let until = Instant::now() + Duration::from_secs(5);
    loop {
        let filled = page.evaluate(&format!(
            r#"(()=>{{const el=document.querySelector({sel});if(!el)return false;el.focus();const p=el.tagName==='TEXTAREA'?HTMLTextAreaElement.prototype:HTMLInputElement.prototype;Object.getOwnPropertyDescriptor(p,'value').set.call(el,{val});el.dispatchEvent(new Event('input',{{bubbles:true}}));return true}})()"#,
            sel = json!(selector),
            val = json!(value)
        ))?;
        if filled == true {
            return Ok(());
        }
        if Instant::now() >= until {
            return Err(invalid(format!("missing field {selector}")));
        }
        sleep(50);
    }
}

fn fill_label(page: &mut Page, label: &str, value: &str) -> io::Result<()> {
    let until = Instant::now() + Duration::from_secs(5);
    loop {
        let filled = page.evaluate(&format!(
            r#"(()=>{{const name={label};const l=[...document.querySelectorAll('label')].find(l=>(l.textContent||'').trim()===name);let el=l?(l.control||l.querySelector('input,textarea')):null;if(!el)el=[...document.querySelectorAll('[aria-label]')].find(e=>e.getAttribute('aria-label')===name)||null;if(!el)return false;el.focus();const p=el.tagName==='TEXTAREA'?HTMLTextAreaElement.prototype:HTMLInputElement.prototype;Object.getOwnPropertyDescriptor(p,'value').set.call(el,{val});el.dispatchEvent(new Event('input',{{bubbles:true}}));return true}})()"#,
            label = json!(label),
            val = json!(value)
        ))?;
        if filled == true {
            return Ok(());
        }
        if Instant::now() >= until {
            return Err(invalid(format!("missing field {label}")));
        }
        sleep(50);
    }
}

fn press_key(page: &mut Page, key: &str, code: &str, vk: u32) -> io::Result<()> {
    page.command(
        "Input.dispatchKeyEvent",
        json!({"type":"rawKeyDown","key":key,"code":code,"windowsVirtualKeyCode":vk,"nativeVirtualKeyCode":vk,"modifiers":0}),
    )?;
    page.command(
        "Input.dispatchKeyEvent",
        json!({"type":"keyUp","key":key,"code":code,"windowsVirtualKeyCode":vk,"nativeVirtualKeyCode":vk,"modifiers":0}),
    )?;
    Ok(())
}

fn snapshot(page: &mut Page) -> io::Result<Value> {
    page.evaluate(
        "({json:window.bento.serialize(),revision:window.bento.store.revision,dirty:window.bento.store.dirty,page:window.bento.store.pageId,selection:[...window.bento.store.selection]})",
    )
}

fn open_page(page: &mut Page, id: &str) -> io::Result<()> {
    page.evaluate(&format!(
        "(()=>{{window.bento.store.openPage({id});window.bento.canvas.setCamera({{x:100000,y:100000,z:0.4}});return true}})()",
        id = json!(id)
    ))?;
    Ok(())
}

fn more(page: &mut Page) -> io::Result<()> {
    click_role(page, "button", "More", true)
}

fn wait_download_file(dir: &Path, secs: u64) -> io::Result<Option<(String, Vec<u8>)>> {
    let until = Instant::now() + Duration::from_secs(secs);
    let mut last_size = 0u64;
    loop {
        if let Ok(entries) = fs::read_dir(dir) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                if name.ends_with(".crdownload") {
                    continue;
                }
                if let Ok(meta) = entry.metadata() {
                    let size = meta.len();
                    if meta.is_file()
                        && size > 0
                        && size == last_size
                        && !dir.join(format!("{name}.crdownload")).exists()
                    {
                        return Ok(Some((name, fs::read(entry.path())?)));
                    }
                    last_size = size;
                }
            }
        }
        if Instant::now() >= until {
            return Ok(None);
        }
        sleep(40);
    }
}

fn dir_has_file(dir: &Path) -> bool {
    fs::read_dir(dir)
        .ok()
        .is_some_and(|entries| entries.flatten().any(|entry| entry.path().is_file()))
}

struct Session {
    _browser: Browser,
    page: Page,
    requests: Vec<String>,
    errors: Vec<String>,
}

impl Session {
    fn new(shell: &str) -> io::Result<Self> {
        let browser = Browser::launch()?;
        let mut page = browser.page()?;
        page.command("Page.enable", json!({}))?;
        page.command("Page.bringToFront", json!({}))?;
        page.command("Runtime.enable", json!({}))?;
        page.command("Network.enable", json!({}))?;
        page.set_mock_routes(vec![])?;
        page.command(
            "Page.addScriptToEvaluateOnNewDocument",
            json!({"source":CLEAR}),
        )?;
        page.command(
            "Emulation.setDeviceMetricsOverride",
            json!({"width":1280,"height":900,"deviceScaleFactor":1,"mobile":false,"screenWidth":1280,"screenHeight":900}),
        )?;
        page.command("Emulation.setLocaleOverride", json!({"locale":"zh-CN"}))?;
        page.command("Page.navigate", json!({"url":shell}))?;
        wait_for(
            &mut page,
            "window.bento?.doc || window.bento?.locked || window.bento?.refused",
            20,
        )?;
        Ok(Self {
            _browser: browser,
            page,
            requests: vec![],
            errors: vec![],
        })
    }

    fn drain(&mut self) {
        for event in self.page.take_events() {
            match event["method"].as_str() {
                Some("Runtime.exceptionThrown") => {
                    let details = &event["params"]["exceptionDetails"];
                    let text = details["exception"]["description"]
                        .as_str()
                        .or_else(|| details["text"].as_str())
                        .unwrap_or("exception");
                    self.errors
                        .push(text.lines().next().unwrap_or(text).to_string());
                }
                Some("Network.requestWillBeSent") => {
                    if let Some(url) = event["params"]["request"]["url"].as_str() {
                        if !(url.starts_with("file:")
                            || url.starts_with("data:")
                            || url.starts_with("blob:"))
                        {
                            self.requests.push(url.to_string());
                        }
                    }
                }
                _ => {}
            }
        }
        if let Ok(value) = self.page.evaluate("window.__nativeBlockedWebSockets||[]") {
            if let Some(items) = value.as_array() {
                for item in items {
                    if let Some(url) = item.as_str() {
                        self.requests.push(url.to_string());
                    }
                }
            }
            let _ = self.page.evaluate(
                "(()=>{if(window.__nativeBlockedWebSockets)window.__nativeBlockedWebSockets.length=0;return true})()",
            );
        }
    }
}

struct Stats {
    orange: i64,
    blue: i64,
    green: i64,
    red: i64,
    dark: i64,
    opaque: i64,
    background: i64,
    corner: Vec<i64>,
}

struct PngResult {
    width: u32,
    height: u32,
    stats: Stats,
    view_box: Vec<f64>,
}

fn png_header(bytes: &[u8]) -> (bool, bool, u32, u32) {
    let signature = bytes.len() >= 8 && bytes[..8] == [137, 80, 78, 71, 13, 10, 26, 10];
    let ihdr = bytes.len() >= 24 && &bytes[12..16] == b"IHDR";
    let width = if bytes.len() >= 20 {
        u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]])
    } else {
        0
    };
    let height = if bytes.len() >= 24 {
        u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]])
    } else {
        0
    };
    (signature, ihdr, width, height)
}

fn pixel_stats(page: &mut Page, bytes: &[u8]) -> io::Result<Stats> {
    let encoded = STANDARD.encode(bytes);
    let value = page.evaluate(&format!(
        r#"(async()=>{{const image=new Image();await new Promise((resolve,reject)=>{{image.onload=resolve;image.onerror=reject;image.src=`data:image/png;base64,{data}`}});const canvas=document.createElement('canvas');canvas.width=image.naturalWidth;canvas.height=image.naturalHeight;const ctx=canvas.getContext('2d');ctx.drawImage(image,0,0);const data=ctx.getImageData(0,0,canvas.width,canvas.height).data;const colors={{orange:0,blue:0,green:0,red:0,dark:0,opaque:0,background:0}};for(let i=0;i<data.length;i+=4){{const [r,g,b,a]=data.subarray(i,i+4);if(!a)continue;colors.opaque++;if(r===240&&g===96&&b===64)colors.orange++;if(b>180&&b>r+80&&b>g+45&&g>100)colors.blue++;if(r===0&&g===128&&b===0)colors.green++;if(r===224&&g===0&&b===0)colors.red++;if(r<80&&g<80&&b<80)colors.dark++;if(r===240&&g===244&&b===255)colors.background++;}}return {{...colors,corner:[...data.subarray(0,4)]}};}})()"#,
        data = encoded
    ))?;
    let corner = value["corner"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| v.as_i64())
        .collect::<Vec<_>>();
    Ok(Stats {
        orange: value["orange"].as_i64().unwrap_or(0),
        blue: value["blue"].as_i64().unwrap_or(0),
        green: value["green"].as_i64().unwrap_or(0),
        red: value["red"].as_i64().unwrap_or(0),
        dark: value["dark"].as_i64().unwrap_or(0),
        opaque: value["opaque"].as_i64().unwrap_or(0),
        background: value["background"].as_i64().unwrap_or(0),
        corner,
    })
}

fn export_png(
    page: &mut Page,
    selection: bool,
    scratch: &Scratch,
    dir_index: &mut usize,
    downloads: &mut usize,
    results: &mut Vec<(bool, String)>,
) -> io::Result<PngResult> {
    let before = snapshot(page)?;
    let expected = page.evaluate(&format!(
        r#"(selection=>{{const svg=new DOMParser().parseFromString(window.bento.exportSvg(selection),'image/svg+xml').documentElement;return {{width:Math.ceil(Number(svg.getAttribute('width'))),height:Math.ceil(Number(svg.getAttribute('height'))),viewBox:svg.getAttribute('viewBox').split(' ').map(Number)}}}})({})"#,
        json!(selection)
    ))?;
    *dir_index += 1;
    let dir = scratch.0.join(format!("export-{dir_index}"));
    fs::create_dir_all(&dir)?;
    page.command(
        "Browser.setDownloadBehavior",
        json!({"behavior":"allow","downloadPath":dir}),
    )?;
    more(page)?;
    click_role(
        page,
        "menuitem",
        if selection {
            "Export selection as PNG"
        } else {
            "Export page as PNG"
        },
        true,
    )?;
    let (name, bytes) = wait_download_file(&dir, 15)?
        .ok_or_else(|| invalid("PNG download did not arrive"))?;
    *downloads += 1;
    let (signature, ihdr, width, height) = png_header(&bytes);
    check(
        results,
        signature,
        "download has the PNG signature",
    );
    check(results, ihdr, "the PNG starts with an IHDR chunk");
    check(
        results,
        name == "PNG cases.png",
        format!("the download is suggested as PNG cases.png ({name})"),
    );
    let expected_width = expected["width"].as_f64().unwrap_or(0.0);
    let expected_height = expected["height"].as_f64().unwrap_or(0.0);
    check(
        results,
        width as f64 == expected_width && height as f64 == expected_height,
        format!(
            "PNG uses the complete SVG bounds and padding ({width}x{height} vs {expected_width}x{expected_height})"
        ),
    );
    let stats = pixel_stats(page, &bytes)?;
    let after = snapshot(page)?;
    check(
        results,
        before == after,
        "export changes neither document, revision, dirty state, page nor selection",
    );
    let view_box = expected["viewBox"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| v.as_f64())
        .collect::<Vec<_>>();
    Ok(PngResult {
        width,
        height,
        stats,
        view_box,
    })
}

fn attempt_dir(scratch: &Scratch, dir_index: &mut usize, page: &mut Page) -> io::Result<PathBuf> {
    *dir_index += 1;
    let dir = scratch.0.join(format!("attempt-{dir_index}"));
    fs::create_dir_all(&dir)?;
    page.command(
        "Browser.setDownloadBehavior",
        json!({"behavior":"allow","downloadPath":dir}),
    )?;
    Ok(dir)
}

pub fn handles(command: &str) -> bool {
    command == "test-draw-png-browser"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(invalid(format!("unexpected argument: {other}"))),
        }
    }
    let shell_url = approve(root)?;
    let original_html = fs::read_to_string(root.join(SHELL))?;
    let scratch = Scratch::new("draw-png")?;
    let mut sessions: Vec<Session> = vec![];
    let mut results: Vec<(bool, String)> = vec![];
    let mut downloads = 0usize;
    let mut dir_index = 0usize;

    sessions.push(Session::new(&shell_url)?);
    let drawing: Value = serde_json::from_str(DRAWING).map_err(invalid)?;

    {
        let page = &mut sessions[0].page;
        page.evaluate(&format!(
            "window.bento.loadDoc({})",
            json!(serde_json::to_string(&drawing).map_err(invalid)?)
        ))?;
        open_page(page, "current")?;
        more(page)?;
        let disabled = role_attr(page, "menuitem", "Export selection as PNG", "aria-disabled")?;
        check(
            &mut results,
            disabled.as_deref() == Some("true"),
            format!("Export selection as PNG is disabled with no selection ({disabled:?})"),
        );
        press_key(page, "Escape", "Escape", 27)?;
        sleep(100);
        let full = export_png(
            page,
            false,
            &scratch,
            &mut dir_index,
            &mut downloads,
            &mut results,
        )?;
        check(
            &mut results,
            full.view_box.first().copied().unwrap_or(0.0) < 0.0
                && full.view_box.get(1).copied().unwrap_or(0.0) < 0.0,
            "negative coordinates are included",
        );
        check(
            &mut results,
            full.stats.orange > 500
                && full.stats.blue > 500
                && full.stats.green > 20
                && full.stats.dark > 50,
            format!(
                "both shapes including rotation/opacity, connector and text are rasterized (orange {}, blue {}, green {}, dark {})",
                full.stats.orange, full.stats.blue, full.stats.green, full.stats.dark
            ),
        );
        check(
            &mut results,
            full.stats.red == 0,
            format!(
                "the first page is not exported instead of the active page (red {})",
                full.stats.red
            ),
        );
        check(
            &mut results,
            full.stats.background > 1000,
            format!(
                "page background covers the padding too ({} background pixels)",
                full.stats.background
            ),
        );
        check(
            &mut results,
            full.stats.corner == [240, 244, 255, 255],
            format!(
                "page background covers the padding too, corner {:?}",
                full.stats.corner
            ),
        );
        page.evaluate("(()=>{window.bento.select(['left']);return true})()")?;
        let selection = export_png(
            page,
            true,
            &scratch,
            &mut dir_index,
            &mut downloads,
            &mut results,
        )?;
        check(
            &mut results,
            selection.width < full.width && selection.height < full.height,
            format!(
                "selection export is smaller ({}x{} vs {}x{})",
                selection.width, selection.height, full.width, full.height
            ),
        );
        check(
            &mut results,
            selection.stats.orange > 500
                && selection.stats.blue == 0
                && selection.stats.green == 0,
            format!(
                "selection export excludes the other shape and connector (orange {}, blue {}, green {})",
                selection.stats.orange, selection.stats.blue, selection.stats.green
            ),
        );

        // blank pages
        open_page(page, "blank")?;
        let empty = export_png(
            page,
            false,
            &scratch,
            &mut dir_index,
            &mut downloads,
            &mut results,
        )?;
        check(
            &mut results,
            (empty.width, empty.height, empty.stats.opaque) == (48, 48, 0),
            format!(
                "an empty transparent page remains a valid PNG ({}x{}, opaque {})",
                empty.width, empty.height, empty.stats.opaque
            ),
        );
        open_page(page, "blank-color")?;
        let colored = export_png(
            page,
            false,
            &scratch,
            &mut dir_index,
            &mut downloads,
            &mut results,
        )?;
        check(
            &mut results,
            colored.stats.corner == [18, 52, 86, 255],
            format!("a coloured blank page has its colour {:?}", colored.stats.corner),
        );
        check(
            &mut results,
            colored.stats.opaque == 48 * 48,
            format!(
                "a coloured blank page is {}x{} opaque (got {})",
                48,
                48,
                colored.stats.opaque
            ),
        );

        for id in ["large", "area"] {
            open_page(page, id)?;
            let before = snapshot(page)?;
            let dir = attempt_dir(&scratch, &mut dir_index, page)?;
            more(page)?;
            click_role(page, "menuitem", "Export page as PNG", true)?;
            let notice = wait_text(
                page,
                "This drawing is too large to export as PNG. Export SVG instead.",
                5,
            )?;
            check(
                &mut results,
                notice,
                format!("{id}: the oversize refusal is shown"),
            );
            sleep(300);
            check(
                &mut results,
                !dir_has_file(&dir),
                format!("{id}: oversize export downloads nothing"),
            );
            check(
                &mut results,
                snapshot(page)? == before,
                format!("{id}: oversize refusal preserves the document"),
            );
        }

        // paused encoding blocks both PNG exports, not SVG
        open_page(page, "current")?;
        page.evaluate("(()=>{window.__nativeToBlob=HTMLCanvasElement.prototype.toBlob;HTMLCanvasElement.prototype.toBlob=function(callback,type){window.__finishPng=()=>window.__nativeToBlob.call(this,callback,type)}})()")?;
        let dir = attempt_dir(&scratch, &mut dir_index, page)?;
        more(page)?;
        click_role(page, "menuitem", "Export page as PNG", true)?;
        wait_for(page, "!!window.__finishPng", 15)?;
        more(page)?;
        let page_disabled = role_attr(page, "menuitem", "Export page as PNG", "aria-disabled")?;
        check(
            &mut results,
            page_disabled.as_deref() == Some("true"),
            "while a PNG encode is pending the page PNG item is disabled",
        );
        let sel_disabled =
            role_attr(page, "menuitem", "Export selection as PNG", "aria-disabled")?;
        check(
            &mut results,
            sel_disabled.as_deref() == Some("true"),
            "while a PNG encode is pending the selection PNG item is disabled",
        );
        let svg_disabled = role_attr(page, "menuitem", "Export page as SVG", "aria-disabled")?;
        check(
            &mut results,
            svg_disabled.as_deref() != Some("true"),
            "while a PNG encode is pending SVG export stays available",
        );
        press_key(page, "Escape", "Escape", 27)?;
        // The menu Escape handler may run on keydown; give it a tick.
        sleep(80);
        page.evaluate("(()=>{HTMLCanvasElement.prototype.toBlob=window.__nativeToBlob;window.__finishPng()})()")?;
        let (_, bytes) = wait_download_file(&dir, 15)?
            .ok_or_else(|| invalid("paused PNG download did not arrive"))?;
        downloads += 1;
        let paused = pixel_stats(page, &bytes)?;
        check(
            &mut results,
            paused.orange > 500,
            format!(
                "the paused PNG finishes with painted pixels (orange {})",
                paused.orange
            ),
        );

        // encoding failure is reported and exits the pending state
        let before_failure = snapshot(page)?;
        let fail_dir = attempt_dir(&scratch, &mut dir_index, page)?;
        page.evaluate("(()=>{window.__nativeToBlob=HTMLCanvasElement.prototype.toBlob;HTMLCanvasElement.prototype.toBlob=function(callback){callback(null)}})()")?;
        more(page)?;
        click_role(page, "menuitem", "Export page as PNG", true)?;
        let failed_notice = wait_text(page, "Could not export PNG.", 5)?;
        check(
            &mut results,
            failed_notice,
            "a failed PNG encode says Could not export PNG.",
        );
        sleep(300);
        check(
            &mut results,
            !dir_has_file(&fail_dir),
            "a failed PNG encode downloads nothing",
        );
        check(
            &mut results,
            snapshot(page)? == before_failure,
            "a failed PNG encode preserves the document",
        );
        page.evaluate("(()=>{HTMLCanvasElement.prototype.toBlob=window.__nativeToBlob;return true})()")?;
        let _ = export_png(
            page,
            false,
            &scratch,
            &mut dir_index,
            &mut downloads,
            &mut results,
        )?;

        open_page(page, "hostile")?;
        let hostile = export_png(
            page,
            false,
            &scratch,
            &mut dir_index,
            &mut downloads,
            &mut results,
        )?;
        check(
            &mut results,
            hostile.stats.opaque > 0,
            format!(
                "hostile text and external URLs render offline ({} opaque pixels)",
                hostile.stats.opaque
            ),
        );
    }

    // read-only file
    let readonly = {
        let mut value = drawing.clone();
        value["version"] = json!(99);
        value["pages"] = json!([drawing["pages"][1].clone()]);
        serde_json::to_string(&value).map_err(invalid)?
    };
    let readonly_html = {
        let start = original_html
            .find(OPEN)
            .map(|i| i + OPEN.len())
            .ok_or_else(|| invalid("draw shell has no bento-doc block"))?;
        let end = original_html[start..]
            .find("</script>")
            .map(|i| i + start)
            .ok_or_else(|| invalid("draw shell has no closing script tag"))?;
        format!(
            "{}{}{}",
            &original_html[..start],
            readonly.replace('<', "\\u003c"),
            &original_html[end..]
        )
    };
    let readonly_path = scratch.join("readonly.bento.html");
    fs::write(&readonly_path, &readonly_html)?;
    sessions.push(Session::new(&file_url(&readonly_path)?)?);
    {
        let reader = &mut sessions[1].page;
        let read_only = reader.evaluate("window.bento.store.readOnly === true")? == true;
        check(
            &mut results,
            read_only,
            "read-only content is marked read-only",
        );
        let exported = export_png(
            reader,
            false,
            &scratch,
            &mut dir_index,
            &mut downloads,
            &mut results,
        )?;
        check(
            &mut results,
            exported.stats.orange > 500,
            format!(
                "read-only content can be exported (orange {})",
                exported.stats.orange
            ),
        );
    }

    // password gating
    let protected_path = scratch.join("protected.bento.html");
    {
        let page = &mut sessions[0].page;
        open_page(page, "current")?;
        let password = "png export test password";
        more(page)?;
        click_role(page, "menuitem", "Protect with a password…", true)?;
        fill_label(page, "New password", password)?;
        fill_label(page, "Repeat the password", password)?;
        click_role(page, "button", "Set password", true)?;
        wait_for(page, "!document.querySelector('[role=\"dialog\"]')", 15)?;
        let protected_html = page
            .evaluate("window.bento.file()")?
            .as_str()
            .ok_or_else(|| invalid("protected file is not a string"))?
            .to_string();
        fs::write(&protected_path, &protected_html)?;
    }
    sessions.push(Session::new(&file_url(&protected_path)?)?);
    {
        let locked = &mut sessions[2].page;
        let password = "png export test password";
        check(
            &mut results,
            locked.evaluate("window.bento.locked === true")? == true,
            "the protected file opens locked",
        );
        check(
            &mut results,
            locked.evaluate("typeof window.bento.exportPng")?
                == Value::String("undefined".into()),
            "locked content has no PNG export API",
        );
        check(
            &mut results,
            role_count(locked, "menuitem", "Export page as PNG")? == 0,
            "locked content offers no PNG export menu item",
        );
        fill_selector(locked, "input[type=\"password\"]", password)?;
        locked.command(
            "Input.dispatchKeyEvent",
            json!({"type":"keyDown","key":"Enter","code":"Enter","windowsVirtualKeyCode":13,"nativeVirtualKeyCode":13,"text":"\r","unmodifiedText":"\r","modifiers":0}),
        )?;
        locked.command(
            "Input.dispatchKeyEvent",
            json!({"type":"keyUp","key":"Enter","code":"Enter","windowsVirtualKeyCode":13,"nativeVirtualKeyCode":13,"modifiers":0}),
        )?;
        wait_for(locked, "!!window.bento?.doc", 20)?;
        open_page(locked, "current")?;
        let exported = export_png(
            locked,
            false,
            &scratch,
            &mut dir_index,
            &mut downloads,
            &mut results,
        )?;
        check(
            &mut results,
            exported.stats.blue > 500,
            format!(
                "PNG export becomes available only after successful unlock (blue {})",
                exported.stats.blue
            ),
        );
    }

    for session in &mut sessions {
        session.drain();
    }
    for session in &sessions {
        check(
            &mut results,
            session.requests.is_empty(),
            format!(
                "export made no external image/font/network requests ({:?})",
                session.requests
            ),
        );
        check(
            &mut results,
            session.errors.is_empty(),
            format!("no uncaught browser errors ({:?})", session.errors),
        );
    }

    println!(
        "draw PNG: {downloads} real downloads passed signature, dimensions, pixels, page/selection, limits, failure recovery, read-only and password checks offline"
    );
    let passed = results.iter().filter(|(ok, _)| *ok).count();
    println!();
    println!("{passed}/{} checks passed", results.len());
    if machine {
        println!(
            "{}",
            json!({"command":"test-draw-png-browser","passed":passed,"checks":results.len(),"failures":results.len()-passed})
        );
    }
    if passed != results.len() {
        return Err(invalid("draw PNG checks failed"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_draw_png_pins_the_complete_original() {
        let source = fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../scripts/test-draw-png-browser.mjs"
        ))
        .unwrap();
        let normalized = source.replace("\r\n", "\n");
        assert_eq!(format!("{:x}", Sha256::digest(normalized.as_bytes())), PIN);
        assert!(handles("test-draw-png-browser"));
        assert!(!handles("test-draw-png-browser-extra"));
    }
}
