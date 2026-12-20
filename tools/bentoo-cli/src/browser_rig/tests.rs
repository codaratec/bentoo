// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Controls of the browser channel: what it does, and everything it refuses.
//! Each Chrome control runs a synthetic rig through the real worker, the real
//! host page and the real channel, and reads the verdict and the evidence.
use base64::{engine::general_purpose::STANDARD, Engine};
use regex::Regex;
use serde_json::{json, Value};
use std::{
    collections::BTreeSet,
    io,
    path::{Path, PathBuf},
    time::Duration,
};

use super::*;
use crate::browser::Browser;

const TOKEN: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

#[test]
fn keys_are_spelled_as_playwright_spells_them() {
    let key = |spec: &str| keys::parse(spec).unwrap();
    assert_eq!(key("a").code, "KeyA");
    assert_eq!(key("a").code_number, 65);
    assert_eq!(key("a").text.as_deref(), Some("a"));
    // A character is a key of its own: a capital or a shifted symbol reports
    // no Shift, exactly as the key Playwright's layout gives it does. What a
    // key reports is what is down when it is sent.
    assert_eq!(key("A").modifiers, 0);
    assert_eq!(key("A").text.as_deref(), Some("A"));
    assert_eq!(key("Enter").text.as_deref(), Some("\r"));
    assert_eq!(key("Shift+Tab").modifiers, keys::SHIFT);
    assert_eq!(key("Shift+Tab").text, None);
    let (names, bare) = keys::split("ControlOrMeta+Shift+ArrowLeft").unwrap();
    assert_eq!(names, ["ControlOrMeta", "Shift"]);
    assert_eq!(bare.key, "ArrowLeft");
    assert_eq!(bare.modifiers, 0);
    let (names, alone) = keys::split("Shift").unwrap();
    assert!(names.is_empty());
    assert_eq!(alone.modifiers, keys::SHIFT);
    assert_eq!(alone.text, None);
    assert_eq!(
        key("ControlOrMeta+a").modifiers,
        if cfg!(target_os = "macos") {
            keys::META
        } else {
            keys::CONTROL
        }
    );
    // A held Control, Alt or Meta types nothing.
    assert_eq!(key("Control+a").text, None);
    assert_eq!(key("+").key, "+");
    assert_eq!(key("+").modifiers, 0);
    // The shifted digits, on the keys a US layout puts them.
    assert_eq!(key("!").code, "Digit1");
    assert_eq!(key(")").code, "Digit0");
    assert_eq!(key(")").code_number, 48);
    assert_eq!(key("!").modifiers, 0);
    for symbol in "!@#$%^&*()".chars() {
        let symbol = symbol.to_string();
        assert_eq!(key(&symbol).text.as_deref(), Some(symbol.as_str()));
    }
    assert_eq!(key("é").text.as_deref(), Some("é"));
    assert_eq!(key(" ").code, "Space");
    assert_eq!(key("F5").code_number, 116);
    assert_eq!(key("F5").text, None);
    // Character keys by the name of their code, alone and in a shortcut.
    assert_eq!(key("Minus").key, "-");
    assert_eq!(key("Minus").text.as_deref(), Some("-"));
    assert_eq!(key("Digit0").code, "Digit0");
    assert_eq!(key("KeyM").code, "KeyM");
    assert_eq!(key("ControlOrMeta+Minus").key, "-");
    assert_eq!(key("ControlOrMeta+Minus").text, None);
    for unknown in ["", "Foo", "ab", "Control+"] {
        assert!(keys::parse(unknown).is_none(), "{unknown}");
    }
}

#[test]
fn a_matcher_keeps_its_flags_and_needs_no_escaped_slash() {
    let https = compile(r"^https?:\/", "").unwrap();
    assert!(https.is_match("https://bento.page/x") && https.is_match("http://127.0.0.1/"));
    assert!(!https.is_match("file:///x"));
    assert!(compile("BENTO", "i").unwrap().is_match("bento.page"));
    assert!(compile("(", "").is_err());
}

#[test]
fn a_page_becomes_only_what_the_rig_declared() {
    let root = crate::default_root().unwrap();
    let shell = shell(&root.join("README.md")).unwrap();
    let files = vec![root.join("AGENTS.md").canonicalize().unwrap()];
    let url = |path: &std::path::Path| reqwest::Url::from_file_path(path).unwrap().to_string();
    assert!(allowed(&[shell], &files, &url(&root.join("README.md"))));
    assert!(allowed(&[], &files, &url(&root.join("AGENTS.md"))));
    assert!(!allowed(&[], &files, &url(&root.join("LICENSE"))));
    assert!(!allowed(&[], &files, &url(&root.join("missing.html"))));
    for url in [
        "data:text/html,<p>x",
        "about:blank",
        "blob:null/1",
        "https://bento.page/",
        "http://127.0.0.1:5173/",
        "file:///C:/Windows/win.ini",
        "not a url",
    ] {
        assert_eq!(
            allowed(&[], &[], url),
            matches!(url, "data:text/html,<p>x" | "about:blank" | "blob:null/1"),
            "{url}"
        );
    }
}

#[test]
fn the_stand_in_sends_only_what_the_channel_executes() {
    let pattern = Regex::new(
        r"'(page|context|browser|chromium|firefox|webkit|route|dialog|websocket|keyboard|mouse|locator)\.([A-Za-z]+)'",
    )
    .unwrap();
    let sent: BTreeSet<String> = pattern
        .captures_iter(STAND_IN)
        .map(|found| format!("{}.{}", &found[1], &found[2]))
        .collect();
    assert!(sent.len() > 60, "{} methods sent", sent.len());
    for method in &sent {
        assert!(
            METHODS.contains(&method.as_str()),
            "the stand-in sends {method}, which the channel does not execute"
        );
    }
    // Sent through a computed name, so named here instead.
    for method in [
        "page.route",
        "context.route",
        "chromium.launch",
        "firefox.launch",
        "webkit.launch",
    ] {
        assert!(METHODS.contains(&method));
    }
    assert!(METHODS.windows(2).all(|pair| pair[0] != pair[1]));
}

#[test]
fn the_stand_in_and_its_bootstrap_reach_the_rig_by_no_other_way() {
    for source in [STAND_IN, CHANNEL] {
        for forbidden in [
            "setTimeout(",
            "setInterval(",
            "fetch(",
            "new WebSocket(",
            "XMLHttpRequest",
            "postMessage(",
            "import(",
        ] {
            assert!(!source.contains(forbidden), "{forbidden} in the stand-in");
        }
    }
    let stand_in = stand_in(TOKEN);
    assert!(stand_in.contains(&format!("const TOKEN = \"{TOKEN}\"")));
    assert!(!stand_in.contains("__BENTOO_BROWSER_TOKEN__"));
    let environment = seam_environment(&stand_in);
    assert!(environment.starts_with("{\"PLAYWRIGHT_MODULE\": (() => { const source = "));
    assert!(environment.contains("URL.createObjectURL(new Blob([source]"));
}

#[test]
fn the_channel_verdict_names_a_refusal_and_an_unused_channel() {
    World::validate(&json!({"refused": [], "launched": [{}]})).unwrap();
    let refused = World::validate(&json!({"refused": ["page.screenshot"], "launched": [{}]}))
        .unwrap_err()
        .to_string();
    assert!(refused.contains("browser channel refused a call: page.screenshot"));
    let unused = World::validate(&json!({"refused": [], "launched": []}))
        .unwrap_err()
        .to_string();
    assert!(unused.contains("never launched"));
    assert!(World::validate(&json!({})).is_err());
}

/// A synthetic rig in the shape of the real ones: the same seam, the same
/// launch, the same `checks`/`failures` and the same manual completion.
fn rig(body: &str) -> String {
    format!(
        "const {{ chromium }} = await import(process.env.PLAYWRIGHT_MODULE || 'playwright')\n\
let checks = 0, failures = 0\n\
const ok = (condition, what) => {{ checks++; if (!condition) {{ failures++; console.log('  FAIL  ' + what) }} }}\n\
const browser = await chromium.launch({{ executablePath: process.env.CHROME_PATH, headless: true }})\n\
try {{\n{body}\n}} finally {{ await browser.close() }}\n\
console.log(`${{checks - failures}}/${{checks}} checks passed`)\n\
__bentooDone({{checks, failures}})\n"
    )
}

struct Run {
    result: Value,
    verdict: io::Result<()>,
}

fn run(body: &str, files: Vec<PathBuf>) -> Run {
    let apps = Browser::launch_with_proxy_for_pages(&"127.0.0.1:9".parse().unwrap()).unwrap();
    let host = Browser::launch().unwrap();
    let stage = crate::frontend::Stage::new().unwrap();
    let session = Session {
        app_browser: &apps,
        shells: vec![],
        files,
        deadline: Duration::from_secs(240),
    };
    let audit = crate::script_tests::WorkerAudit {
        terminal_token: None,
        trusted_bootstrap: "",
        audit_token: Some(TOKEN),
        reviewed_skip_note: None,
    };
    let (result, verdict) = crate::script_tests::execute_worker_with_browser(
        &host,
        &stage.path,
        &rig(body),
        1,
        audit,
        &session,
    )
    .unwrap();
    Run { result, verdict }
}

fn report(run: &Run) -> String {
    let verdict = match &run.verdict {
        Ok(()) => "ok".to_string(),
        Err(error) => error.to_string(),
    };
    format!("{verdict}\n{}", run.result["results"][0]["logs"])
}

#[test]
#[ignore = "requires Chrome; drives a page through the channel, end to end"]
fn a_rig_drives_a_page_through_the_channel() {
    let run = run(
        r#"
const context = await browser.newContext({ viewport: { width: 640, height: 480 } })
const page = await context.newPage()
const errors = []
page.on('pageerror', (error) => errors.push(error.message))
const requested = []
page.on('request', (request) => requested.push(request.url()))
ok((await page.evaluate(() => 6 * 7)) === 42, 'evaluate returns a value')
ok(await page.evaluate(() => typeof setTimeout === 'function'), 'the page is a real page')
const open = '<scr' + 'ipt>'
const shut = '</scr' + 'ipt>'
await page.route('https://rig.test/**', (route) => route.fulfill({ status: 200, contentType: 'text/html',
  body: '<button id="go">Go</button><input id="name"><input id="hue" type="range" min="0" max="360" step="1"><input id="day" type="date"><input id="on" type="checkbox"><div id="out"></div>' + open + 'window.hueEvents = []; for (const kind of ["input", "change"]) document.getElementById("hue").addEventListener(kind, (event) => window.hueEvents.push(kind + " " + event.target.value)); window.hits = 0; document.getElementById("go").addEventListener("click", () => { window.hits++; document.getElementById("out").textContent = "hit " + hits }); document.getElementById("name").addEventListener("input", (event) => { window.typed = event.target.value })' + shut }))
const response = await page.goto('https://rig.test/shell')
ok(response.status() === 200, 'a routed navigation is answered by the route')
ok(requested.filter((url) => url === 'https://rig.test/shell').length === 1, 'a routed request is reported once: ' + requested.join(','))
ok((await page.locator('#go').count()) === 1, 'a locator counts')
await page.locator('#go').click()
await page.waitForFunction(() => window.hits === 1)
ok((await page.locator('#out').textContent()) === 'hit 1', 'a click reached the page')
await page.locator('#name').fill('bentoo')
await page.keyboard.type('!')
await page.waitForFunction(() => window.typed === 'bentoo!')
ok((await page.locator('#name').inputValue()) === 'bentoo!', 'fill and type reach an input')
// Playwright sets the value of a slider, a colour or a date — an input
// event, then a change — and refuses what it cannot fill, by name.
await page.locator('#hue').fill(' 200 ')
const hueEvents = await page.evaluate(() => window.hueEvents.join(','))
ok((await page.locator('#hue').inputValue()) === '200' && hueEvents === 'input 200,change 200', 'a slider is filled by setting its value: ' + hueEvents)
const outcome = (what) => what.then(() => 'filled', (error) => error.message)
const day = await outcome(page.locator('#day').fill('2026-12-20'))
ok(day === 'filled' && (await page.locator('#day').inputValue()) === '2026-12-20', 'a date takes a date: ' + (await page.locator('#day').inputValue()))
ok((await outcome(page.locator('#day').fill('soon'))) === 'Malformed value', 'a date refuses what is not one: ' + (await outcome(page.locator('#day').fill('soon'))))
ok((await outcome(page.locator('#on').fill('x'))) === 'Input of type "checkbox" cannot be filled', 'a checkbox is refused by name')
ok((await outcome(page.locator('#go').fill('x'))) === 'Element is not an <input>, <textarea> or [contenteditable] element', 'a button is refused')
ok((await page.getByRole('button', { name: 'Go' }).count()) === 1, 'a role locator resolves')
await page.waitForSelector('#out', { timeout: 2000 })
// Playwright's own pseudo-classes are filters the page's CSS engine lacks.
ok((await page.locator('#go:visible').count()) === 1, ':visible keeps what is shown')
ok((await page.locator('div:has-text("hit 1")').count()) === 1, ':has-text reads everything inside')
ok((await page.locator('#out:text("hit 1")').count()) === 1, ':text quoted is exact')
ok((await page.locator('#out:text(HIT)').count()) === 1, ':text unquoted is neither')
ok((await page.locator('body >> nth=0').count()) === 1 && (await page.locator('#go >> nth=5').count()) === 0, '>> nth= picks a match')
ok((await page.locator('body:visible > div').count()) === 1, 'what follows a pseudo is queried from its matches')
ok((await page.locator('div', { hasText: 'hit' }).count()) === 1 && (await page.locator('div', { hasText: 'nothing' }).count()) === 0, 'a locator option filters what it matches')
// Playwright's page defaults.
const defaults = await page.evaluate(() => [document.hasFocus(), navigator.language, innerWidth, innerHeight])
ok(defaults[0] === true && defaults[1] === 'en-US', 'a page is focused and speaks en-US: ' + defaults.join(','))
ok(defaults[2] === 640 && defaults[3] === 480, 'the viewport is the one the context asked for: ' + defaults.slice(2).join('x'))
ok((await (await browser.newPage()).evaluate(() => [innerWidth, innerHeight])).join('x') === '1280x720', 'a context without a viewport gets 1280x720')
ok((await page.locator('#go').locator('*', { hasNotText: 'Go' }).count()) === 0, 'a chained locator takes the options too')
ok((await page.locator('#go').evaluate((element) => element.id)) === 'go', 'a locator evaluates on its element')
ok((await page.locator('#go').evaluate((element, extra) => element.id + extra, '!')) === 'go!', 'with the argument it was given')
// Arguments cross as values: a string arrives without its JSON quotes, an
// object as an object.
ok((await page.evaluate((scope) => document.querySelector('#go').closest(scope) !== null, '#go')) === true, 'a string argument is the string itself')
ok((await page.evaluate((deck) => deck.slides[0].elements.length + deck.title, { title: 'Q3', slides: [{ elements: [1, 2, 3] }] })) === '3Q3', 'an object argument is the object')
ok((await page.locator('div').nth(0).boundingBox()).height > 0, 'an nth locator reads its own box')
ok((await page.textContent('#out')) === 'hit 1' && (await page.inputValue('#name')) === 'bentoo!', 'the page-level reads wait for their element')
ok((await page.waitForSelector('div', { state: 'attached' })) !== null, 'a page-level wait is not strict')
// A touch context: one tap, as a touch, with the keys the rig holds.
const touch = await (await browser.newContext({ hasTouch: true })).newPage()
await touch.route('https://rig.test/touch', (route) => route.fulfill({ status: 200, contentType: 'text/html',
  body: '<button id="t" style="width:240px;height:120px">T</button>' + open + 'const seen = []; window.seen = seen; for (const type of ["pointerdown", "touchstart", "click"]) document.getElementById("t").addEventListener(type, (event) => seen.push(type + ":" + (event.pointerType || event.type) + ":" + event.shiftKey))' + shut }))
await touch.goto('https://rig.test/touch')
await touch.keyboard.down('Shift')
await touch.touchscreen.tap(120, 60)
await touch.keyboard.up('Shift')
await touch.waitForFunction(() => window.seen.length === 3)
const touches = await touch.evaluate(() => [window.seen.join(' '), navigator.maxTouchPoints])
ok(touches[0] === 'pointerdown:touch:true touchstart:touchstart:true click:touch:true', 'a tap is a touch with the held Shift, click included: ' + touches[0])
ok(await touch.evaluate(() => navigator.language) === 'en-US', 'a touch context speaks the default language too')
ok(touches[1] === 1, 'the page knows one touch point: ' + touches[1])
ok((await page.$$eval('button, input', (elements, extra) => elements.length + extra, 5)) === 10, '$$eval forwards its argument')
ok((await page.locator('button, input').evaluateAll((elements) => elements.length)) === 5, 'evaluateAll receives every match')
ok((await page.locator('#missing').or(page.locator('#go')).count()) === 1, 'or unions two locators')
ok((await page.locator('button').and(page.locator('#go')).count()) === 1 && (await page.locator('input').and(page.locator('#go')).count()) === 0, 'and intersects two locators')
ok((await page.url()) === 'https://rig.test/shell', 'the page reports its URL')
// The waiter is asked for before the page throws, as Playwright's own
// event emitters have no memory of what they emitted earlier.
const thrown = page.waitForEvent('pageerror', { timeout: 5000 })
await page.evaluate(() => setTimeout(() => { throw new Error('boom') }, 0))
const seen = await thrown
ok(seen.message === 'boom' && errors.join(';') === 'boom', 'a page error reaches the listener and a waiter: ' + errors.join('; '))
await page.waitForTimeout(20)
ok(true, 'waitForTimeout returns')
await context.close()
// An init script is a function called with its argument, in every document
// of what it was added to: one already open, and everyone to come.
const seeded = await browser.newContext({ viewport: { width: 320, height: 240 } })
const opened = await seeded.newPage()
await seeded.addInitScript((theme) => { window.rigTheme = theme }, 'dark')
await seeded.addInitScript('window.rigPlain = 1')
await opened.addInitScript((name) => { window.rigPage = name }, { first: true })
await opened.goto('data:text/html,<p>seeded</p>')
const first = await opened.evaluate(() => [window.rigTheme, window.rigPlain, JSON.stringify(window.rigPage)].join(' '))
const later = await seeded.newPage()
await later.goto('data:text/html,<p>seeded</p>')
const second = await later.evaluate(() => [window.rigTheme, typeof window.rigPage].join(' '))
ok(first === 'dark 1 {"first":true}', 'a context init script reaches an open page and a page one takes its argument: ' + first)
ok(second === 'dark undefined', 'and every page to come, the page one only its own: ' + second)
await seeded.close()
// `nth` binds where it is written: what follows `.first()` is looked up
// inside the first match, not used to pick among its own.
const rowsContext = await browser.newContext({ viewport: { width: 320, height: 240 } })
const rows = await rowsContext.newPage()
await rows.route('https://rig.test/rows', (route) => route.fulfill({ status: 200, contentType: 'text/html',
  body: '<div class="row"><button class="x">1</button></div><div class="row"><button class="x">2</button><button class="x">3</button></div>' }))
await rows.goto('https://rig.test/rows')
const firstRow = await rows.locator('.row').first().locator('.x').count()
const lastRow = await rows.locator('.row').last().locator('.x').allTextContents()
const picked = await rows.locator('.row').nth(1).locator('.x').first().textContent()
ok(firstRow === 1 && lastRow.join() === '2,3' && picked === '2', 'a chained locator looks inside the match nth picked: ' + firstRow + ' ' + lastRow.join() + ' ' + picked)
await rowsContext.close()
"#,
        vec![],
    );
    assert!(run.verdict.is_ok(), "{}", report(&run));
    let browser = &run.result["browser"];
    assert_eq!(run.result["results"][0]["failures"], 0);
    assert!(browser["calls"].as_u64().unwrap() >= 15);
    assert!(browser["refused"].as_array().unwrap().is_empty());
    assert_eq!(browser["navigations"][0]["url"], "https://rig.test/shell");
    assert_eq!(
        browser["launched"][0]["options"]["executablePath"],
        Value::Null
    );
}

#[test]
#[ignore = "requires Chrome; the channel's refusals, each with its positive"]
fn the_channel_refuses_what_the_rig_did_not_declare() {
    // A navigation no shell, input or route answers is refused and recorded.
    let outside = run(
        r#"
const page = await browser.newPage()
const https = await page.goto('https://outside.test/').then(() => 'resolved', (error) => error.message)
ok(/ERR_ACCESS_DENIED/.test(https), 'an undeclared navigation is refused: ' + https)
const local = await page.goto('file:///C:/Windows/win.ini').then(() => 'resolved', (error) => error.message)
ok(/ERR_ACCESS_DENIED/.test(local), 'an undeclared file is refused: ' + local)
const heard = []
page.on('request', (request) => heard.push(request.url()))
const leaked = await page.evaluate(() => fetch('https://outside.test/x').then(() => 'resolved', () => 'refused'))
ok(leaked === 'resolved' || leaked === 'refused', 'a fetch from the page is answered: ' + leaked)
ok(heard.includes('https://outside.test/x'), 'a request the rule refused is still reported: ' + heard.join(','))
"#,
        vec![],
    );
    assert!(outside.verdict.is_ok(), "{}", report(&outside));
    let verdict = World::validate(&outside.result["browser"])
        .unwrap_err()
        .to_string();
    assert!(
        verdict.contains("browser channel refused a call: page.goto(https://outside.test/)"),
        "{verdict}"
    );
    let refusals = outside.result["browser"]["refused"].to_string();
    assert!(
        refusals.contains("page.goto(https://outside.test/)")
            && refusals.contains("page.goto(file:///C:/Windows/win.ini)"),
        "every refusal is kept: {refusals}"
    );
    assert!(
        outside.result["browser"]["requestsBlocked"]
            .as_array()
            .unwrap()
            .iter()
            .any(|url| url == "https://outside.test/x"),
        "a fetch to the network is blocked and kept: {}",
        outside.result["browser"]["requestsBlocked"]
    );

    // A call with a token that is not the registration fails the rig.
    let forged = run(
        r#"
const forged = await globalThis.__bentooBrowser.call('f'.repeat(64), 'page.url', { page: 1 }).then(() => 'resolved', (error) => error.message)
ok(true, 'the control reached its end: ' + forged)
"#,
        vec![],
    );
    let forged = forged.verdict.unwrap_err().to_string();
    assert!(
        forged.contains("browser call authentication failed"),
        "{forged}"
    );

    // Every call the channel executed is one its list names, and the list is
    // closed where a name arrives.
    let by_method = outside.result["browser"]["byMethod"].as_object().unwrap();
    assert!(!by_method.is_empty());
    assert!(by_method
        .keys()
        .all(|method| METHODS.contains(&method.as_str())));
    assert!(!METHODS.contains(&"page.screenshot"));
}

#[test]
#[ignore = "requires Chrome; a socket and a dialog never leave the page"]
fn a_socket_and_a_dialog_never_leave_the_page() {
    let run = run(
        r#"
const page = await browser.newPage()
await page.routeWebSocket(/.*/, () => {})
await page.setContent('<input id="i">')
const parked = await page.evaluate(async () => {
  const socket = new WebSocket('wss://relay.test/x')
  await new Promise((resolve) => setTimeout(resolve, 120))
  return socket.readyState
})
ok(parked === 1, 'a routed socket is a mock the handler opened: ' + parked)
// A page without the route: its socket reaches nothing and is refused there.
const bare = await browser.newPage()
const refused = await bare.evaluate(async () => {
  const events = []
  const socket = new WebSocket('ws://relay.test/y')
  socket.onerror = () => events.push('error')
  socket.onclose = (event) => events.push('close:' + event.code)
  await new Promise((resolve) => setTimeout(resolve, 120))
  return [socket.readyState, events.join(',')]
})
ok(refused[0] === 3 && refused[1] === 'error,close:1006', 'an unrouted socket is refused in the page: ' + refused)
let seen = ''
page.on('dialog', async (dialog) => { seen = dialog.type() + ':' + dialog.message(); await dialog.accept('answer') })
const answer = await page.evaluate(() => prompt('Question?', 'default'))
ok(seen === 'prompt:Question?' && answer === 'answer', 'a dialog reaches its listener and its answer returns: ' + seen + ' / ' + answer)
const dismissed = await bare.evaluate(() => confirm('Sure?'))
ok(dismissed === false, 'a dialog without a listener is dismissed: ' + dismissed)
"#,
        vec![],
    );
    assert!(run.verdict.is_ok(), "{}", report(&run));
    let blocked = run.result["browser"]["requestsBlocked"].clone();
    assert!(
        blocked
            .as_array()
            .unwrap()
            .iter()
            .all(|url| !url.as_str().unwrap_or("").contains("relay.test")),
        "a socket never became a request: {blocked}"
    );
}

#[test]
#[ignore = "requires Chrome; the call budget is enforced where it is counted"]
fn the_call_budget_fails_the_rig_that_exceeds_it() {
    let run = run(
        r#"
const page = await browser.newPage()
for (let at = 0; at < 10020; at++) await page.waitForTimeout(0)
ok(true, 'UNREACHED: the budget did not stop the rig')
"#,
        vec![],
    );
    let over = run.verdict.as_ref().unwrap_err().to_string();
    assert!(
        over.contains("browser call budget exceeded"),
        "{over}\n{}",
        report(&run)
    );
    assert!(run.result["results"][0]["logs"]
        .as_array()
        .is_none_or(Vec::is_empty));
}

/// Two inputs of a rig, in a directory of their own that goes away with them.
struct Inputs {
    root: PathBuf,
    html: PathBuf,
    png: PathBuf,
}

impl Inputs {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "bentoo-browser-rig-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let html = root.join("page.html");
        let png = root.join("dot.png");
        std::fs::write(
            &html,
            "<title>plain</title><p id=\"x\">ok</p><img id=\"dot\">",
        )
        .unwrap();
        std::fs::write(
            &png,
            STANDARD.decode(
                "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==",
            )
            .unwrap(),
        )
        .unwrap();
        Self { root, html, png }
    }

    fn url(path: &Path) -> String {
        reqwest::Url::from_file_path(path).unwrap().to_string()
    }
}

impl Drop for Inputs {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

#[test]
#[ignore = "requires Chrome; a command never waits on what only the driver can let go"]
fn a_command_never_waits_on_the_request_it_reports() {
    let inputs = Inputs::new();
    let files = vec![
        inputs.html.canonicalize().unwrap(),
        inputs.png.canonicalize().unwrap(),
    ];
    let html = Inputs::url(&inputs.html);
    let png = Inputs::url(&inputs.png);
    let run = run(
        &format!(
            r#"
const page = await browser.newPage()
// A document no route claims: the rule lets it go inside the very
// navigation that waits on it.
const response = await page.goto('{html}')
ok(response.status() === 200, 'an unrouted document answers its navigation')
ok((await page.title()) === 'plain', 'the document loaded: ' + await page.title())
// A subresource the rule allows, waited on by the evaluation itself.
const loaded = await page.evaluate(() => new Promise((resolve) => {{ const image = new Image(); image.onload = () => resolve('loaded'); image.onerror = () => resolve('error'); image.src = '{png}' }}))
ok(loaded === 'loaded', 'a declared input loads under a waiting evaluation: ' + loaded)
// A request a route claims waits for the rig, and the evaluation that
// waits on it is served while the command that runs it has no answer yet.
await page.route('**/data.json', (route) => route.fulfill({{ status: 200, contentType: 'application/json', headers: {{ 'access-control-allow-origin': '*' }}, body: '{{"ok":1}}' }}))
const data = await page.evaluate(() => fetch('https://mock.test/data.json').then((response) => response.json()))
ok(data.ok === 1, 'an evaluation waits on a route the driver serves meanwhile: ' + JSON.stringify(data))
// Neither claimed nor allowed: failed in the page, by the channel.
const refused = await page.evaluate(() => fetch('https://mock.test/other.json').then(() => 'resolved', () => 'refused'))
ok(refused === 'refused', 'a request no route claims and no rule allows fails: ' + refused)
"#
        ),
        files,
    );
    assert!(run.verdict.is_ok(), "{}", report(&run));
    assert_eq!(run.result["results"][0]["failures"], 0, "{}", report(&run));
    let browser = &run.result["browser"];
    let blocked = browser["requestsBlocked"].to_string();
    assert!(
        blocked.contains("https://mock.test/other.json"),
        "{blocked}"
    );
    assert!(
        !blocked.contains(&html),
        "a declared document is let go, never refused: {blocked}"
    );
    assert!(
        browser["requestsContinued"].as_u64().unwrap() >= 2,
        "{browser}"
    );
    assert_eq!(browser["navigations"][0]["url"], html);
}

#[test]
#[ignore = "requires Chrome; a non-blocking socket reports nothing, then reads"]
fn a_page_that_read_nothing_reads_what_comes_later() {
    let apps = Browser::launch_with_proxy(&"127.0.0.1:9".parse().unwrap()).unwrap();
    let mut page = apps.page().unwrap();
    page.nonblocking().unwrap();
    assert!(page.arrived(999).unwrap().is_none());
    let id = page
        .send(
            "Runtime.evaluate",
            json!({"expression": "40 + 2", "returnByValue": true}),
        )
        .unwrap();
    let until = Instant::now() + Duration::from_secs(20);
    let mut reads = 0;
    loop {
        reads += 1;
        if let Some(result) = page.arrived(id).unwrap() {
            assert_eq!(result.unwrap()["result"]["value"], 42);
            break;
        }
        assert!(Instant::now() < until, "Chrome never answered");
        thread::sleep(Duration::from_millis(1));
    }
    assert!(reads >= 2, "the first read was expected to find nothing");
    let version = page.command("Browser.getVersion", json!({})).unwrap();
    assert!(version["product"]
        .as_str()
        .unwrap_or("")
        .starts_with("Chrome/"));
    let (released, denied) = page.answered();
    assert_eq!((released, denied.len()), (0, 0));
}

#[test]
#[ignore = "requires Chrome; a wait that runs out of time says what it waited for"]
fn a_wait_that_runs_out_of_time_says_what_it_waited_for() {
    let run = run(
        r##"
const context = await browser.newContext({ viewport: { width: 640, height: 480 } })
const page = await context.newPage()
await page.route('https://rig.test/**', (route) => route.fulfill({ status: 200, contentType: 'text/html',
  body: '<button id="under" style="position:absolute;left:10px;top:10px;width:120px;height:40px">Under</button><div id="over" class="veil" style="position:absolute;left:0;top:0;width:300px;height:100px;background:#eee">Over</div><button id="off" style="display:none">Off</button>' }))
await page.goto('https://rig.test/shell')
const why = async (what) => { try { await what(); return 'no error' } catch (error) { return error.message } }
const missing = await why(() => page.locator('#missing').click({ timeout: 250 }))
ok(missing === 'locator("#missing"): Timeout 250ms exceeded.\nCall log:\n  - waiting for locator("#missing")\n  - element(s) not found', 'a missing element is named: ' + missing)
const covered = await why(() => page.locator('#under').click({ timeout: 250 }))
ok(covered === 'locator("#under"): Timeout 250ms exceeded.\nCall log:\n  - waiting for locator("#under")\n  - <div#over.veil> intercepts pointer events', 'the element in the way is named: ' + covered)
const hidden = await why(() => page.locator('#off').click({ timeout: 250 }))
ok(hidden.endsWith("\n  - element is not visible"), 'a hidden element is named: ' + hidden)
const strict = await why(() => page.locator('#under, #off').click({ timeout: 250 }))
ok(strict.endsWith("resolved to 2 elements"), 'a strict locator is named: ' + strict)
await context.close()
"##,
        vec![],
    );
    assert!(run.verdict.is_ok(), "{}", report(&run));
    assert_eq!(run.result["results"][0]["failures"], 0, "{}", report(&run));
}

#[test]
#[ignore = "requires Chrome; a key reports only the modifiers that are down"]
fn a_key_never_reports_a_modifier_that_is_not_down() {
    let run = run(
        r##"
const context = await browser.newContext({ viewport: { width: 640, height: 480 } })
const page = await context.newPage()
const open = '<scr' + 'ipt>'
const shut = '</scr' + 'ipt>'
await page.route('https://rig.test/**', (route) => route.fulfill({ status: 200, contentType: 'text/html',
  body: '<input id="name"><div id="pad" style="position:absolute;left:0;top:200px;width:300px;height:100px;background:#eee"></div>' + open + 'window.seen = []; for (const type of ["keydown", "keyup", "mousedown"]) document.addEventListener(type, (event) => window.seen.push([type, event.key || event.target.id, event.shiftKey ? "S" : "", event.metaKey ? "M" : "", event.ctrlKey ? "C" : ""].join(":")), true)' + shut }))
await page.goto('https://rig.test/shell')
await page.locator('#name').click()
await page.keyboard.type('Ab', { delay: 5 })
await page.keyboard.press('Shift+A')
await page.keyboard.press('Meta+z')
await page.keyboard.down('Control')
await page.keyboard.type('a')
await page.keyboard.up('Control')
await page.mouse.click(50, 250)
const seen = await page.evaluate(() => window.seen.join(' '))
ok(seen === 'mousedown:name::: keydown:A::: keyup:A::: keydown:b::: keyup:b::: keydown:Shift:S:: keydown:A:S:: keyup:A:S:: keyup:Shift::: keydown:Meta::M: keydown:z::M: keyup:z::M: keyup:Meta::: keydown:Control:::C keydown:a:::C keyup:a:::C keyup:Control::: mousedown:pad:::', 'every key reports what is down, and nothing stays down: ' + seen)
ok((await page.locator('#name').inputValue()) === 'AbA', 'a capital is its own key, and a key under Control types nothing: ' + await page.locator('#name').inputValue())
await context.close()
"##,
        vec![],
    );
    assert!(run.verdict.is_ok(), "{}", report(&run));
    assert_eq!(run.result["results"][0]["failures"], 0, "{}", report(&run));
}

#[test]
#[ignore = "requires Chrome; a pointer driven past the viewport keeps its position"]
fn a_pointer_driven_past_the_edge_of_the_viewport_keeps_its_position() {
    let run = run(
        r#"
const context = await browser.newContext({ viewport: { width: 640, height: 480 } })
const page = await context.newPage()
const open = '<scr' + 'ipt>'
const shut = '</scr' + 'ipt>'
await page.route('https://rig.test/**', (route) => route.fulfill({ status: 200, contentType: 'text/html',
  body: '<div style="position:fixed;inset:0;background:#eee"></div>' + open + 'window.x = null; addEventListener("pointermove", (event) => { window.x = event.clientX })' + shut }))
await page.goto('https://rig.test/shell')
// A scrub dragged off the left edge of the page reads the pointer's own
// position on every move, as it does under Playwright: the viewport is the
// page's whole world, and the window behind it does not clip what it reads.
await page.mouse.move(200, 100)
await page.mouse.down()
await page.mouse.move(-400, 100, { steps: 8 })
ok((await page.evaluate(() => window.x)) === -400, 'the last move past the edge reports where it is: ' + await page.evaluate(() => window.x))
await page.mouse.up()
await context.close()
"#,
        vec![],
    );
    assert!(run.verdict.is_ok(), "{}", report(&run));
    assert_eq!(run.result["results"][0]["failures"], 0, "{}", report(&run));
}

#[test]
#[ignore = "requires Chrome; a click keeps the element its selector found"]
fn a_click_keeps_the_element_its_selector_found() {
    let run = run(
        r##"
const context = await browser.newContext({ viewport: { width: 640, height: 480 } })
const page = await context.newPage()
const open = '<scr' + 'ipt>'
const shut = '</scr' + 'ipt>'
// As the editor's hints do: the page takes a control's title when the pointer
// reaches it, so a selector by title finds nothing once the pointer is on it;
// and a cover that shows for a moment under the arriving pointer.
await page.route('https://rig.test/**', (route) => route.fulfill({ status: 200, contentType: 'text/html',
  body: '<button id="loan" title="Accent 1" style="position:absolute;left:20px;top:20px;width:80px;height:40px">One</button><button id="flash" title="Accent 2" style="position:absolute;left:20px;top:120px;width:80px;height:40px">Two</button>' + open + 'window.seen = []; document.addEventListener("pointerover", (event) => { const button = event.target.closest("button"); if (!button) return; if (button.id === "loan" && button.title) { window.seen.push("borrow"); button.removeAttribute("title") } if (button.id === "flash" && !window.veiled) { window.veiled = true; const veil = document.createElement("div"); veil.style.cssText = "position:absolute;left:0;top:100px;width:200px;height:80px;background:#eee"; document.body.append(veil); setTimeout(() => veil.remove(), 60) } }, true); document.addEventListener("click", (event) => window.seen.push("click " + event.target.id), true)' + shut }))
await page.goto('https://rig.test/shell')
await page.locator('button[title="Accent 1"]').click({ timeout: 2000 })
await page.locator('button[title="Accent 2"]').click({ timeout: 2000 })
const seen = await page.evaluate(() => window.seen.join(', '))
ok(seen === 'borrow, click loan, click flash', 'a click reaches the element its selector found, past the hover that changed it and a cover that went away: ' + seen)
ok((await page.locator('button[title]').count()) === 1, 'the title the page borrowed stays gone: ' + await page.locator('button[title]').count())
await context.close()
"##,
        vec![],
    );
    assert!(run.verdict.is_ok(), "{}", report(&run));
    assert_eq!(run.result["results"][0]["failures"], 0, "{}", report(&run));
}
