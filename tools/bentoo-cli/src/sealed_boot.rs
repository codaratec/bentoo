// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native counterpart of the shared sealed TEST document helper
//! (`scripts/lib/sealed-boot.mjs`). The original build:sealtest shells are
//! compiled by the native frontend with `__BENTO_TEST_SEAL__` enabled and
//! packed for tests only; the key handoff, seal proof, IndexedDB scan and save
//! probe behave exactly as they do through Playwright.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use std::{
    fs, io,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

/// A fixed TEST document key. Never a real one: the bodies it seals are throwaway.
pub const TEST_KDOC: [u8; 32] = [
    3, 10, 17, 24, 31, 38, 45, 52, 59, 66, 73, 80, 87, 94, 101, 108, 115, 122, 129, 136, 143, 150,
    157, 164, 171, 178, 185, 192, 199, 206, 213, 220,
];

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}

pub fn sleep_ms(ms: u64) {
    thread::sleep(Duration::from_millis(ms));
}

pub struct Scratch(PathBuf);
impl Scratch {
    pub fn new(prefix: &str) -> io::Result<Self> {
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
    pub fn join(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
    pub fn path(&self) -> &Path {
        &self.0
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        if self.0.parent() == Some(std::env::temp_dir().as_path())
            && self
                .0
                .file_name()
                .is_some_and(|s| s.to_string_lossy().starts_with("bentoo-native-"))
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

pub fn file_url(path: &Path) -> io::Result<String> {
    reqwest::Url::from_file_path(path)
        .map_err(|_| invalid("invalid file path"))
        .map(|url| url.to_string())
}

/// Build an app's sealed test shell the way `npm run build:sealtest` does:
/// the native frontend with `__BENTO_TEST_SEAL__` enabled, packed through the
/// test-only packing path. The result is written under `dir`, never into
/// `dist-single`.
pub fn build_sealed_shell(root: &Path, app: &str, dir: &Path) -> io::Result<PathBuf> {
    if !matches!(app, "slides" | "spaces" | "dash" | "type") {
        return Err(invalid(format!("no sealed test shell for app {app}")));
    }
    let tools = crate::deps::prepare(root)?;
    let built = crate::frontend::build_frontend(
        root,
        app,
        &tools.esbuild,
        Some(&tools.modules),
        true,
    )?;
    let html = crate::pack::pack_sealtest_html(root, app, &built.html).map_err(invalid)?;
    fs::create_dir_all(dir)?;
    let name = format!("Bento_{}.bento.html", app[..1].to_uppercase() + &app[1..]);
    let path = dir.join(name);
    fs::write(&path, html)?;
    Ok(path)
}

/// The test shell with a fixed document in its `#bento-doc` block, written to a
/// temp file the same way `sealtestShellWith` does. Plaintext JSON, `<`-escaped
/// as every save writes it; the seal is still applied at boot by the handoff.
pub fn shell_with_doc(
    shell: &Path,
    doc_json: &str,
    dir: &Path,
    name: &str,
) -> io::Result<String> {
    let html = fs::read_to_string(shell)?;
    let open = "<script type=\"application/bento+json\" id=\"bento-doc\">";
    let close = concat!("</scr", "ipt>");
    let at = html
        .find(open)
        .ok_or_else(|| invalid("sealed-boot: no #bento-doc block in the test shell"))?;
    let body_start = at + open.len();
    let end = html[body_start..]
        .find(close)
        .map(|offset| offset + body_start)
        .ok_or_else(|| invalid("sealed-boot: no #bento-doc block in the test shell"))?;
    let text = doc_json.replace('<', "\\u003c");
    let out = format!("{}{}{}", &html[..body_start], text, &html[end..]);
    fs::create_dir_all(dir)?;
    let path = dir.join(format!("{name}.bento.html"));
    fs::write(&path, out)?;
    file_url(&path)
}

pub struct Request<'a> {
    pub sealed: bool,
    pub doc: Option<&'a str>,
    pub url: Option<&'a str>,
    pub allow_store_refusals: bool,
}
impl<'a> Request<'a> {
    pub fn sealed() -> Self {
        Self {
            sealed: true,
            doc: None,
            url: None,
            allow_store_refusals: false,
        }
    }
    pub fn unsealed() -> Self {
        Self {
            sealed: false,
            ..Self::sealed()
        }
    }
    pub fn doc(mut self, doc: &'a str) -> Self {
        self.doc = Some(doc);
        self
    }
    pub fn url(mut self, url: &'a str) -> Self {
        self.url = Some(url);
        self
    }
}

pub struct Session {
    pub page: Page,
    pub app: String,
    pub sealed: bool,
    pub allow_store_refusals: bool,
    pub errors: Vec<String>,
    pub url: String,
}

impl Session {
    pub fn add_init_script(&mut self, source: &str) -> io::Result<()> {
        self.page.command(
            "Page.addScriptToEvaluateOnNewDocument",
            json!({"source": source}),
        )?;
        Ok(())
    }
    pub fn reload_plain(&mut self) -> io::Result<()> {
        self.page.evaluate("window.__nativeBeforeReload = true")?;
        self.page.command("Page.reload", json!({}))?;
        let until = Instant::now() + Duration::from_secs(20);
        loop {
            let ready = self.page.evaluate(
                "!window.__nativeBeforeReload && document.readyState === 'complete'",
            )?;
            if ready == true {
                return Ok(());
            }
            if Instant::now() >= until {
                return Err(invalid("sealed-boot: plain reload did not finish"));
            }
            sleep_ms(50);
        }
    }
    pub fn collect_errors(&mut self) {
        for event in self.page.take_events() {
            if event["method"] == "Runtime.exceptionThrown" {
                let details = &event["params"]["exceptionDetails"];
                self.errors.push(
                    details["exception"]["description"]
                        .as_str()
                        .or_else(|| details["text"].as_str())
                        .unwrap_or("exception")
                        .to_string(),
                );
            }
        }
    }
    pub fn store_refusals(&mut self) -> io::Result<i64> {
        Ok(self
            .page
            .evaluate("globalThis.__bentoTestSealProbe?.storeRefusals?.() ?? 0")?
            .as_i64()
            .unwrap_or(0))
    }
    pub fn settle(&mut self) -> Result<(), String> {
        if !self.sealed || self.allow_store_refusals {
            return Ok(());
        }
        let n = self.store_refusals().map_err(|e| e.to_string())?;
        if n != 0 {
            return Err(format!(
                "sealed-boot: {} leaned on the kernel store's backstop {n} time(s): one of its own plaintext guards is missing",
                self.app
            ));
        }
        Ok(())
    }
    pub fn reload(&mut self) -> Result<(), String> {
        self.settle()?;
        self.page
            .evaluate("window.__nativeBeforeReload = true")
            .map_err(|e| e.to_string())?;
        self.page
            .command("Page.reload", json!({}))
            .map_err(|e| e.to_string())?;
        let until = Instant::now() + Duration::from_secs(20);
        loop {
            let ready = self
                .page
                .evaluate("!window.__nativeBeforeReload && document.readyState === 'complete' && !!window.bento?.doc")
                .map_err(|e| e.to_string())?;
            if ready == true {
                break;
            }
            if Instant::now() >= until {
                return Err("sealed-boot: reload did not reach a fresh booted document".into());
            }
            sleep_ms(50);
        }
        proven_state(&mut self.page, &self.app, self.sealed).map_err(|e| e.to_string())
    }
    /// End a page through the helper: throws when the kernel store had to
    /// refuse a plaintext read or write (the app's own guard is missing).
    pub fn close(mut self) -> Result<(), String> {
        let result = self.settle();
        let _ = self.page.command("Page.close", json!({}));
        result
    }
}

pub fn close_page(page: &mut Page) {
    let _ = page.command("Page.close", json!({}));
}

pub fn open_sealed(
    browser: &Browser,
    app: &str,
    shell: &Path,
    dir: &Path,
    tag: &str,
    request: Request<'_>,
) -> io::Result<Session> {
    let url = match (request.url, request.doc) {
        (Some(url), _) => url.to_string(),
        (None, Some(doc)) => shell_with_doc(shell, doc, dir, &format!("{app}-{tag}"))?,
        (None, None) => file_url(shell)?,
    };
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Page.bringToFront", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.set_mock_routes(vec![])?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1280,"height":900,"deviceScaleFactor":1,"mobile":false}),
    )?;
    if request.sealed {
        let key = TEST_KDOC
            .iter()
            .map(u8::to_string)
            .collect::<Vec<_>>()
            .join(",");
        page.command(
            "Page.addScriptToEvaluateOnNewDocument",
            json!({"source": format!("globalThis.__bentoTestSeal = new Uint8Array([{key}])")}),
        )?;
    }
    page.command("Page.navigate", json!({"url": url.as_str()}))?;
    proven_state(&mut page, app, request.sealed)?;
    // A first ResizeObserver/initial paint lands a frame or two after boot and
    // rebuilds the grid; typing that starts before it loses the edit. Two frames
    // settle the layout, as Playwright's actionability wait does for its rigs.
    page.evaluate("new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)))")?;
    sleep_ms(120);
    Ok(Session {
        page,
        app: app.to_string(),
        sealed: request.sealed,
        allow_store_refusals: request.allow_store_refusals,
        errors: vec![],
        url,
    })
}

/// Wait for boot, then prove the seal state matches `sealed`; throw otherwise.
fn proven_state(page: &mut Page, app: &str, sealed: bool) -> io::Result<()> {
    let until = Instant::now() + Duration::from_secs(30);
    loop {
        let booted = page.evaluate("!!window.bento?.doc")?;
        if booted == true {
            break;
        }
        if Instant::now() >= until {
            return Err(invalid(format!(
                "sealed-boot: {app} did not boot within 30s"
            )));
        }
        sleep_ms(50);
    }
    let state = page.evaluate(
        r#"(async () => {
        const p = globalThis.__bentoTestSealProbe
        if (!p) return { probe: false, handoffLeft: '__bentoTestSeal' in globalThis }
        let env = null
        try { env = JSON.parse(await p.body(window.bento.doc)) } catch {}
        return { probe: true, sealed: p.sealed(), kdf: env?.kdf ?? null, v: env?.v ?? null, handoffLeft: '__bentoTestSeal' in globalThis }
    })()"#,
    )?;
    if state["handoffLeft"].as_bool() == Some(true) {
        return Err(invalid(format!(
            "sealed-boot: {app} never consumed the key handoff (is this a build:sealtest shell?)"
        )));
    }
    if sealed {
        if state["probe"].as_bool() != Some(true) {
            return Err(invalid(format!(
                "sealed-boot: {app} has no seal probe: not a build:sealtest shell, or the seal was never consumed"
            )));
        }
        if state["sealed"].as_bool() != Some(true) {
            return Err(invalid(format!(
                "sealed-boot: {app} booted but isBodySealed() is false"
            )));
        }
        let kdf = match &state["kdf"] {
            Value::Null => "null".to_string(),
            value => value.to_string(),
        };
        let v = match &state["v"] {
            Value::Null => "null".to_string(),
            value => value.to_string(),
        };
        if state["kdf"].as_str() != Some("hkdf-kdoc") || state["v"].as_i64() != Some(1) {
            return Err(invalid(format!(
                "sealed-boot: {app}'s save would not write an identity-sealed v1 envelope (kdf={kdf}, v={v})"
            )));
        }
    } else if state["probe"].as_bool() == Some(true) {
        return Err(invalid(format!(
            "sealed-boot: {app} is sealed although no key was handed over"
        )));
    }
    Ok(())
}

pub struct SavedFile {
    pub file: String,
    pub body: String,
}

/// What a save would write: the whole file, its suggested name, and the
/// `#bento-doc` body. Sealed pages only.
pub fn saved_file(page: &mut Page) -> io::Result<SavedFile> {
    let value = page.evaluate(
        r#"(async () => {
        const p = globalThis.__bentoTestSealProbe
        return { file: await p.file(window.bento.doc), fileName: p.fileName(window.bento.doc), body: await p.body(window.bento.doc) }
    })()"#,
    )?;
    Ok(SavedFile {
        file: value["file"].as_str().unwrap_or("").to_string(),
        body: value["body"].as_str().unwrap_or("").to_string(),
    })
}

/// Every IndexedDB record in the page's origin whose JSON contains `marker`, as
/// `db/store` strings. Empty means no plaintext copy of the marker is on disk.
pub fn scan_indexed_db(page: &mut Page, marker: &str) -> io::Result<Vec<String>> {
    let value = page.evaluate(&format!(
        r#"(async (m) => {{
        const hits = []
        const dbs = (await indexedDB.databases()).map((d) => d.name).filter(Boolean)
        for (const name of dbs) {{
            const db = await new Promise((res, rej) => {{ const r = indexedDB.open(name); r.onsuccess = () => res(r.result); r.onerror = () => rej(r.error) }})
            for (const store of db.objectStoreNames) {{
                const all = await new Promise((res, rej) => {{
                    const r = db.transaction(store, 'readonly').objectStore(store).getAll()
                    r.onsuccess = () => res(r.result); r.onerror = () => rej(r.error)
                }})
                for (const rec of all) {{
                    let text
                    try {{ text = JSON.stringify(rec) }} catch {{ text = String(rec) }}
                    if (text.includes(m)) {{ hits.push(`${{name}}/${{store}}`); break }}
                }}
            }}
            db.close()
        }}
        return hits
    }})({})"#,
        json!(marker)
    ))?;
    Ok(value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_string)
        .collect())
}

pub fn wait_until(page: &mut Page, expression: &str, millis: u64) -> io::Result<bool> {
    let until = Instant::now() + Duration::from_millis(millis);
    loop {
        // Like Playwright's waitForFunction: an expression that throws while the
        // page is mid-navigation is just "not yet", not a failed wait.
        if let Ok(Value::Bool(true)) = page.evaluate(expression) {
            return Ok(true);
        }
        if Instant::now() >= until {
            return Ok(false);
        }
        thread::sleep(Duration::from_millis(50));
    }
}

fn modifier(name: &str) -> Option<(&'static str, &'static str, u32, u32)> {
    match name {
        "Shift" => Some(("Shift", "ShiftLeft", 16, 8)),
        "Control" => Some(("Control", "ControlLeft", 17, 2)),
        "Meta" => Some(("Meta", "MetaLeft", 91, 4)),
        "Alt" => Some(("Alt", "AltLeft", 18, 1)),
        _ => None,
    }
}

fn key_event(
    page: &mut Page,
    kind: &str,
    key: &str,
    code: &str,
    vk: u32,
    modifiers: u32,
) -> io::Result<()> {
    page.command(
        "Input.dispatchKeyEvent",
        json!({"type":kind,"key":key,"code":code,"windowsVirtualKeyCode":vk,"nativeVirtualKeyCode":vk,"modifiers":modifiers}),
    )?;
    Ok(())
}

fn hold_modifiers(page: &mut Page, names: &[&str]) -> io::Result<u32> {
    let mut mask = 0u32;
    for name in names {
        let (key, code, vk, bit) =
            modifier(name).ok_or_else(|| invalid(format!("unknown modifier {name}")))?;
        mask |= bit;
        key_event(page, "rawKeyDown", key, code, vk, mask)?;
    }
    Ok(mask)
}

fn release_modifiers(page: &mut Page, names: &[&str], mut mask: u32) {
    for name in names.iter().rev() {
        if let Some((key, code, vk, bit)) = modifier(name) {
            mask &= !bit;
            let _ = key_event(page, "keyUp", key, code, vk, mask);
        }
    }
}

fn char_key(character: char) -> io::Result<(String, String, u32, u32)> {
    let value = character.to_string();
    Ok(match character {
        'a'..='z' => (
            value,
            format!("Key{}", character.to_ascii_uppercase()),
            u32::from(character) - u32::from('a') + 65,
            0,
        ),
        'A'..='Z' => (
            value,
            format!("Key{character}"),
            u32::from(character) - u32::from('A') + 65,
            8,
        ),
        '0'..='9' => (value, format!("Digit{character}"), u32::from(character), 0),
        ' ' => (" ".into(), "Space".into(), 32, 0),
        '-' => ("-".into(), "Minus".into(), 189, 0),
        _ => return Err(invalid(format!("unsupported rig character: {character:?}"))),
    })
}

pub fn type_text(page: &mut Page, text: &str) -> io::Result<()> {
    for character in text.chars() {
        let (key, code, vk, modifiers) = char_key(character)?;
        let text = character.to_string();
        page.command(
            "Input.dispatchKeyEvent",
            json!({
                "type":"keyDown","key":key,"code":code,
                "windowsVirtualKeyCode":vk,"nativeVirtualKeyCode":vk,"modifiers":modifiers,
                "text":text,"unmodifiedText":text
            }),
        )?;
        page.command(
            "Input.dispatchKeyEvent",
            json!({
                "type":"keyUp","key":key,"code":code,
                "windowsVirtualKeyCode":vk,"nativeVirtualKeyCode":vk,"modifiers":0
            }),
        )?;
    }
    Ok(())
}

fn named_key(name: &str) -> Option<(&'static str, &'static str, u32)> {
    match name {
        "Enter" => Some(("Enter", "Enter", 13)),
        "Escape" => Some(("Escape", "Escape", 27)),
        "End" => Some(("End", "End", 35)),
        "Home" => Some(("Home", "Home", 36)),
        "Tab" => Some(("Tab", "Tab", 9)),
        _ => None,
    }
}

pub fn press(page: &mut Page, combo: &str) -> io::Result<()> {
    let parts: Vec<&str> = combo.split('+').collect();
    let (main, mods) = parts.split_last().unwrap();
    let mask = hold_modifiers(page, mods)?;
    if let Some((key, code, vk)) = named_key(main) {
        if *main == "Enter" {
            // Enter needs its carriage-return text to submit or activate.
            page.command(
                "Input.dispatchKeyEvent",
                json!({"type":"keyDown","key":key,"code":code,"windowsVirtualKeyCode":vk,"nativeVirtualKeyCode":vk,"text":"\r","unmodifiedText":"\r","modifiers":mask}),
            )?;
        } else {
            key_event(page, "rawKeyDown", key, code, vk, mask)?;
        }
        key_event(page, "keyUp", key, code, vk, mask)?;
    } else {
        let character = main.chars().next().ok_or_else(|| invalid("empty key"))?;
        let (key, code, vk, char_mods) = char_key(character)?;
        let full = mask | char_mods;
        // A printable key carries its text, or the page sees a keydown that
        // inserts nothing.
        let text = character.to_string();
        page.command(
            "Input.dispatchKeyEvent",
            json!({"type":"keyDown","key":key,"code":code,"windowsVirtualKeyCode":vk,"nativeVirtualKeyCode":vk,"text":text,"unmodifiedText":text,"modifiers":full}),
        )?;
        key_event(page, "keyUp", &key, &code, vk, full)?;
    }
    release_modifiers(page, mods, mask);
    Ok(())
}

/// Enter with its carriage-return text, so a focused button or form submits.
pub fn press_enter(page: &mut Page) -> io::Result<()> {
    page.command(
        "Input.dispatchKeyEvent",
        json!({"type":"keyDown","key":"Enter","code":"Enter","windowsVirtualKeyCode":13,"nativeVirtualKeyCode":13,"text":"\r","unmodifiedText":"\r","modifiers":0}),
    )?;
    key_event(page, "keyUp", "Enter", "Enter", 13, 0)?;
    Ok(())
}

pub fn mouse_click(page: &mut Page, x: f64, y: f64) -> io::Result<()> {
    page.command(
        "Input.dispatchMouseEvent",
        json!({"type":"mouseMoved","x":x,"y":y,"button":"none","buttons":0,"clickCount":0,"pointerType":"mouse"}),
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

pub fn point_expr(page: &mut Page, expression: &str) -> io::Result<Option<(f64, f64)>> {
    let until = Instant::now() + Duration::from_secs(8);
    loop {
        let point = page.evaluate(&format!(
            "(()=>{{const e={expression};if(!e)return null;const r=e.getBoundingClientRect();if(!r.width||!r.height||getComputedStyle(e).display==='none'||getComputedStyle(e).visibility==='hidden')return null;e.scrollIntoView({{block:'center',inline:'center'}});const q=e.getBoundingClientRect();return {{x:q.x+q.width/2,y:q.y+q.height/2}}}})()"
        ))?;
        if let (Some(x), Some(y)) = (point["x"].as_f64(), point["y"].as_f64()) {
            return Ok(Some((x, y)));
        }
        if Instant::now() >= until {
            return Ok(None);
        }
        thread::sleep(Duration::from_millis(50));
    }
}

pub fn click_expr(page: &mut Page, expression: &str) -> io::Result<()> {
    let (x, y) = point_expr(page, expression)?
        .ok_or_else(|| invalid(format!("missing visible element {expression}")))?;
    mouse_click(page, x, y)
}

pub fn click_sel(page: &mut Page, selector: &str) -> io::Result<()> {
    click_expr(page, &format!("document.querySelector({})", json!(selector)))?;
    thread::sleep(Duration::from_millis(30));
    Ok(())
}

/// Trusted click on the first element matching `selector` whose text contains
/// `needle`, found the way a locator with hasText matches.
pub fn click_text_first(page: &mut Page, selector: &str, needle: &str, what: &str) -> io::Result<()> {
    let expression = format!(
        "[...document.querySelectorAll({sel})].find((el)=>el.textContent.includes({needle}))",
        sel = json!(selector),
        needle = json!(needle)
    );
    match point_expr(page, &expression)? {
        Some((x, y)) => {
            mouse_click(page, x, y)?;
            thread::sleep(Duration::from_millis(30));
            Ok(())
        }
        None => Err(invalid(format!("missing visible element for {what}"))),
    }
}

pub fn click_nth(page: &mut Page, selector: &str, index: usize) -> io::Result<()> {
    click_expr(
        page,
        &format!("document.querySelectorAll({})[{index}]", json!(selector)),
    )?;
    thread::sleep(Duration::from_millis(30));
    Ok(())
}

pub fn fill_sel(page: &mut Page, selector: &str, value: &str) -> io::Result<()> {
    page.evaluate(&format!(
        r#"(()=>{{const el=document.querySelector({sel});if(!el)throw new Error('missing '+{sel});el.focus();const p=el.tagName==='TEXTAREA'?HTMLTextAreaElement.prototype:HTMLInputElement.prototype;Object.getOwnPropertyDescriptor(p,'value').set.call(el,{val});el.dispatchEvent(new Event('input',{{bubbles:true}}));return true}})()"#,
        sel = json!(selector),
        val = json!(value)
    ))?;
    Ok(())
}


pub fn count_at(page: &mut Page, selector: &str) -> io::Result<usize> {
    Ok(page
        .evaluate(&format!(
            "document.querySelectorAll({}).length",
            json!(selector)
        ))?
        .as_u64()
        .unwrap_or(0) as usize)
}
