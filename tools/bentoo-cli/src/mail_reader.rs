// SPDX-License-Identifier: MIT
//! Native counterpart of bento/mail's hostile-message reader browser rig.
//! Pinned MIME/hostile oracles, real CDP OOPIF frame attachment, screenshot
//! pixel counting and Fetch request audit drive the packaged shell; no
//! Playwright, Node or JavaScript host process runs.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use std::{
    collections::BTreeSet,
    fs, io,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

const SOURCE: &str = "scripts/test-mail-reader-browser.mjs";
const PIN: &str = "c37506f886ce0f6f969829b503bed1ef63eaeb01cd9cd03fd87fa8b08b7e5685";
const SHELL: &str = "mail/dist-single/bentoo_mail.bento.html";
const BOOT: &str = "!!window.bento?.doc";
const LIST_BOUND_MS: u128 = 150;
const SUBJECT: &str = "<img src=x onerror=window.PWNED=20>";
const SENDER: &str = "<script>window.PWNED=21</script>";
const LABEL: &str = "<b onmouseover=window.PWNED=22>label</b>";

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}

fn check(results: &mut Vec<(bool, String)>, condition: bool, message: impl Into<String>) {
    let message = message.into();
    println!("  {}    {}", if condition { "ok" } else { "FAIL" }, message);
    results.push((condition, message));
}

fn approve(root: &Path) -> io::Result<(PathBuf, Value)> {
    let source = fs::read_to_string(root.join(SOURCE))?;
    if crate::mail_oracle::pin(&source) != PIN {
        return Err(invalid(
            "mail reader original source changed; review its complete body before updating the pin",
        ));
    }
    let shell = root.join(SHELL).canonicalize().map_err(|_| {
        invalid("mail packaged shell is missing; build it with bentoo build --app mail")
    })?;
    let oracle = crate::mail_oracle::reference_oracle(root)?;
    Ok((shell, json!(oracle)))
}

fn url(path: &Path) -> io::Result<String> {
    reqwest::Url::from_file_path(path.canonicalize()?)
        .map(|u| u.to_string())
        .map_err(|_| invalid("cannot form local shell URL"))
}

fn exceptions(page: &mut Page) -> Vec<String> {
    page.take_events()
        .into_iter()
        .filter(|event| event["method"] == "Runtime.exceptionThrown")
        .map(|event| event["params"]["exceptionDetails"].to_string())
        .collect()
}

/// Every http(s) Fetch request observed on this target, matching Playwright's
/// context.route: both fulfilled and blocked attempts are recorded.
fn collect_fetch(page: &mut Page, set: &mut BTreeSet<String>) {
    let _ = page.evaluate("true");
    for url in page.take_mock_log() {
        if url.starts_with("http://") || url.starts_with("https://") {
            set.insert(url);
        }
    }
    for event in page.take_events() {
        if event["method"] == "Fetch.requestPaused" {
            if let Some(url) = event["params"]["request"]["url"].as_str() {
                if url.starts_with("http://") || url.starts_with("https://") {
                    set.insert(url.to_string());
                }
            }
        }
    }
}

fn seen_requests(page: &mut Page) -> Vec<String> {
    let mut set = BTreeSet::new();
    collect_fetch(page, &mut set);
    set.into_iter().collect()
}

fn wait(page: &mut Page, expression: &str, seconds: u64) -> io::Result<()> {
    let until = Instant::now() + Duration::from_secs(seconds);
    loop {
        if page.evaluate(expression)? == true {
            return Ok(());
        }
        if Instant::now() >= until {
            return Err(invalid(format!("condition timed out: {expression}")));
        }
        thread::sleep(Duration::from_millis(50));
    }
}

fn dispatch_click(page: &mut Page, x: f64, y: f64, modifiers: i32, button: &str) -> io::Result<()> {
    let (cdp_button, press_buttons) = match button {
        "middle" => ("middle", 4),
        _ => ("left", 1),
    };
    for (kind, buttons) in [("mouseMoved", 0), ("mousePressed", press_buttons), ("mouseReleased", 0)] {
        page.command(
            "Input.dispatchMouseEvent",
            json!({
                "type":kind,"x":x,"y":y,"modifiers":modifiers,
                "button":if kind == "mouseMoved" { "none" } else { cdp_button },
                "buttons":buttons,"clickCount":if button == "middle" { 0 } else { 1 },
                "pointerType":"mouse"
            }),
        )?;
    }
    Ok(())
}

/// paintedClick: settle scrolling and compositor geometry before dispatching the pointer.
fn painted_click_expr(page: &mut Page, expr: &str, modifiers: i32, button: &str) -> io::Result<bool> {
    let full = format!(
        "(()=>{{const e=({});if(!e)return null;e.scrollIntoView({{block:'center'}});return new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>{{const b=e.getBoundingClientRect();r({{x:b.x+b.width/2,y:b.y+b.height/2}})}})))}})()",
        expr
    );
    let value = page.evaluate(&full)?;
    let (Some(x), Some(y)) = (value["x"].as_f64(), value["y"].as_f64()) else {
        return Ok(false);
    };
    dispatch_click(page, x, y, modifiers, button)?;
    Ok(true)
}

fn painted_click(page: &mut Page, selector: &str) -> io::Result<bool> {
    painted_click_expr(page, &format!("document.querySelector({})", json!(selector)), 0, "left")
}

fn painted_click_text(page: &mut Page, parent: &str, needle: &str) -> io::Result<bool> {
    let expr = format!(
        "[...document.querySelectorAll({})].find(x=>x.textContent.includes({}))",
        json!(parent),
        json!(needle)
    );
    painted_click_expr(page, &expr, 0, "left")
}

fn key(page: &mut Page, name: &str, code: &str, vk: i32, text: Option<&str>) -> io::Result<()> {
    for kind in ["rawKeyDown", "keyUp"] {
        let mut params = json!({
            "type":kind,"key":name,"code":code,"windowsVirtualKeyCode":vk,"nativeVirtualKeyCode":vk,"modifiers":0
        });
        if let Some(text) = text {
            params["text"] = json!(text);
            params["unmodifiedText"] = json!(text);
        }
        page.command("Input.dispatchKeyEvent", params)?;
    }
    Ok(())
}

fn frame_eval(browser: &Browser, expression: &str) -> io::Result<Value> {
    browser.attach_frame("about:srcdoc")?.evaluate(expression)
}

fn wait_frame(browser: &Browser, expression: &str, seconds: u64) -> io::Result<()> {
    let until = Instant::now() + Duration::from_secs(seconds);
    loop {
        match browser
            .attach_frame("about:srcdoc")
            .and_then(|mut frame| frame.evaluate(expression))
        {
            Ok(value) if value == true => return Ok(()),
            Ok(_) => {}
            Err(error)
                if error.to_string().contains("expected sandboxed iframe target")
                    || error.to_string().contains("Execution context was destroyed") => {}
            Err(error) => return Err(error),
        }
        if Instant::now() >= until {
            return Err(invalid(format!("message frame condition timed out: {expression}")));
        }
        thread::sleep(Duration::from_millis(50));
    }
}

fn frame_click_link(
    browser: &Browser,
    page: &mut Page,
    needle: &str,
    modifiers: i32,
    button: &str,
) -> io::Result<bool> {
    let outer = page.evaluate(
        "(()=>{const r=document.querySelector('iframe.m-frame').getBoundingClientRect();return {x:r.x,y:r.y}})()",
    )?;
    let (Some(ox), Some(oy)) = (outer["x"].as_f64(), outer["y"].as_f64()) else {
        return Ok(false);
    };
    let expr = format!(
        "(()=>{{const a=[...document.querySelectorAll('a')].find(x=>x.textContent.includes({}));if(!a)return null;a.scrollIntoView({{block:'center'}});return new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>{{const b=a.getBoundingClientRect();r({{x:b.x+b.width/2,y:b.y+b.height/2}})}})))}})()",
        json!(needle)
    );
    let value = match browser.attach_frame("about:srcdoc").and_then(|mut f| f.evaluate(&expr)) {
        Ok(value) => value,
        Err(_) => return Ok(false),
    };
    let (Some(x), Some(y)) = (value["x"].as_f64(), value["y"].as_f64()) else {
        return Ok(false);
    };
    dispatch_click(page, ox + x, oy + y, modifiers, button)?;
    Ok(true)
}

fn green_pixels(page: &mut Page) -> io::Result<u64> {
    let clip = page.evaluate(
        "(()=>{const r=document.querySelector('iframe.m-frame').getBoundingClientRect();return {x:r.x,y:r.y,width:r.width,height:r.height,scale:1}})()",
    )?;
    let shot = page.command(
        "Page.captureScreenshot",
        json!({"format":"png","clip":clip,"captureBeyondViewport":false}),
    )?;
    let png = shot["data"]
        .as_str()
        .ok_or_else(|| invalid("screenshot returned no PNG data"))?;
    Ok(crate::mail_oracle::green_pixels(page, png)?
        .as_u64()
        .unwrap_or(0))
}

fn load_for_message(page: &mut Page, browser: &Browser) -> io::Result<()> {
    painted_click_text(page, ".mv-notice[data-kind=\"remote\"] button", "Load for this message")?;
    wait_frame(browser, "!!document.querySelector('img[src^=\"https://img.example/\"]')", 5)?;
    thread::sleep(Duration::from_millis(600));
    Ok(())
}

fn open_msg(
    browser: &Browser,
    page: &mut Page,
    subject: &str,
    text: &str,
    hostile_subject: &str,
) -> io::Result<Vec<String>> {
    let _ = page.take_events();
    let _ = painted_click_text(page, ".mv-row", subject);
    if subject == hostile_subject
        && page.evaluate("!!document.querySelector('.mv-msg[data-id=\"m-hostile\"][data-open=\"false\"] .mv-from')")? == true
    {
        painted_click(page, ".mv-msg[data-id=\"m-hostile\"][data-open=\"false\"] .mv-from")?;
    }
    wait_frame(browser, &format!("document.body.innerText.includes({})", json!(text)), 8)?;
    thread::sleep(Duration::from_millis(400));
    Ok(seen_requests(page))
}

fn set_hidden_file(page: &mut Page, selector: &str, path: &Path) -> io::Result<()> {
    let root = page.command("DOM.getDocument", json!({"depth":-1}))?;
    let node = page.command(
        "DOM.querySelector",
        json!({"nodeId":root["root"]["nodeId"],"selector":selector}),
    )?;
    let desc = page.command(
        "DOM.describeNode",
        json!({"nodeId":node["nodeId"]}),
    )?;
    let backend = desc["node"]["backendNodeId"]
        .as_i64()
        .ok_or_else(|| invalid(format!("missing hidden file input: {selector}")))?;
    page.command(
        "DOM.setFileInputFiles",
        json!({"backendNodeId":backend,"files":[path.to_string_lossy()]}),
    )?;
    Ok(())
}

fn stable_download(dir: &Path, consumed: &mut BTreeSet<String>, timeout_ms: u64) -> io::Result<PathBuf> {
    let until = Instant::now() + Duration::from_millis(timeout_ms);
    let mut last_size: Option<u64> = None;
    let mut stable = 0u8;
    loop {
        let mut best: Option<(PathBuf, u64)> = None;
        if let Ok(entries) = fs::read_dir(dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                let name = entry.file_name().to_string_lossy().into_owned();
                if !name.ends_with(".bento.html")
                    || name.ends_with(".crdownload")
                    || consumed.contains(&name)
                {
                    continue;
                }
                let size = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
                if size > 0 && best.as_ref().is_none_or(|(_, prev)| size > *prev) {
                    best = Some((path, size));
                }
            }
        }
        if let Some((path, size)) = best {
            if last_size == Some(size) {
                stable += 1;
                if stable >= 2 {
                    let name = path.file_name().unwrap().to_string_lossy().into_owned();
                    consumed.insert(name);
                    return Ok(path);
                }
            } else {
                last_size = Some(size);
                stable = 0;
            }
        } else {
            last_size = None;
            stable = 0;
        }
        if Instant::now() >= until {
            return Err(invalid("timed out waiting for a stable saved .bento.html download"));
        }
        thread::sleep(Duration::from_millis(100));
    }
}

fn picture(id: &str, from: &str, subject: &str) -> (String, String) {
    let raw = [
        format!("From: {from}"),
        "To: you@example.com".into(),
        format!("Subject: {subject}"),
        "Date: Sun, 29 Nov 2026 10:00:00 +0000".into(),
        format!("Message-ID: <{id}@x.example>"),
        "MIME-Version: 1.0".into(),
        "Content-Type: text/html; charset=utf-8".into(),
        String::new(),
        format!("<p>Visible text of {id}.</p><img src=\"https://img.example/{id}.png\" width=\"300\" height=\"80\">"),
        String::new(),
    ]
    .join("\r\n");
    (id.to_string(), raw)
}

pub fn handles(command: &str) -> bool {
    command == "test-mail-reader-browser"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(invalid(format!("unexpected argument: {other}"))),
        }
    }
    let (shell, oracle) = approve(root)?;
    let hostile = crate::mail_oracle::hostile_raw(root)?;
    let shell_url = url(&shell)?;
    let dir = std::env::temp_dir().join(format!("bento-mail-reader-{}", std::process::id()));
    fs::create_dir_all(&dir)?;
    let browser = Browser::launch()?;
    let mut results = Vec::new();
    let mut popups_baseline = vec![];

    let mut page = browser.page()?;
    page.set_auto_dismiss_dialogs(true);
    page.command("Page.enable", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1440,"height":900,"deviceScaleFactor":1,"mobile":false}),
    )?;
    page.command("Page.addScriptToEvaluateOnNewDocument", json!({"source":oracle}))?;
    page.set_mock_routes(vec![])?;
    page.command("Page.navigate", json!({"url":shell_url.clone()}))?;
    wait(&mut page, BOOT, 20)?;
    popups_baseline = browser.page_target_urls()?;

    let (_, same_raw) = picture("same-sender", "mallory@evil.example", "Same sender");
    let (_, other_raw) = picture("other-sender", "trent@else.example", "Other sender");
    let doc = json!({
        "format":"bento/mail","version":1,
        "labels":[{"id":"l-x","name":LABEL,"color":"#E5484D"}],
    });
    // Build the hostile document from the real serialized shell document.
    page.evaluate(&format!(
        r#"(()=>{{const d=JSON.parse(window.bento.serialize());
          for(const f of d.folders)f.messages=[];
          for(const c of d.calendars)c.events=[];
          d.labels=[{{id:'l-x',name:{label},color:'#E5484D'}}];
          d.folders.find(f=>f.role==='inbox').messages=[
            {{id:'m-hostile',raw:{hostile},sum:window.__mailRef.summarize({hostile}),flags:{{}},labels:['l-x'],added:1}},
            {{id:'same-sender',raw:{same},sum:window.__mailRef.summarize({same}),flags:{{}},labels:[],added:1}},
            {{id:'other-sender',raw:{other},sum:window.__mailRef.summarize({other}),flags:{{}},labels:[],added:1}}
          ];
          window.bento.loadDoc(JSON.stringify(d));return true}})()"#,
        label = json!(LABEL),
        hostile = json!(hostile),
        same = json!(same_raw),
        other = json!(other_raw),
    ))?;
    drop(doc);
    wait(&mut page, "document.querySelectorAll('.mv-row').length===3", 10)?;
    check(&mut results, page.evaluate("document.querySelectorAll('.mv-row').length")? == 3,
        "the document loads and the list shows its three conversations");
    painted_click_text(&mut page, ".mv-row", SUBJECT)?;
    wait_frame(&browser, "document.body.innerText.includes('Visible text of the message.')", 8)?;
    thread::sleep(Duration::from_millis(400));
    let requests = seen_requests(&mut page);
    check(&mut results, requests.is_empty(),
        format!("opening the message makes no network request ({requests:?})"));

    let outside = page.evaluate(
        "(()=>{const f=document.querySelector('iframe.m-frame');return {sandbox:f.getAttribute('sandbox'),reachable:f.contentDocument!==null,height:f.getBoundingClientRect().height}})()",
    )?;
    let frame = frame_eval(&browser,
        "(()=>{const d=document,all=Array.from(d.querySelectorAll('*'));const css=Array.from(d.querySelectorAll('style')).map(s=>s.textContent).join('\\n')+all.map(e=>e.getAttribute('style')??'').join('\\n');return {
          csp:d.querySelector('meta[http-equiv=\"Content-Security-Policy\"]')?.getAttribute('content')??'',
          count:Object.fromEntries(['script','form','input','button','svg','math','iframe','object','embed','link','meta[http-equiv=\"refresh\" i]','base[href]'].map(s=>[s,d.querySelectorAll(s).length])),
          handlers:all.flatMap(e=>Array.from(e.attributes).filter(a=>/^on/i.test(a.name)).map(a=>`${e.localName}@${a.name}`)),
          jsLinks:Array.from(d.querySelectorAll('[href], [src], [action], [background]')).map(e=>e.getAttribute('href')??e.getAttribute('src')??e.getAttribute('action')??e.getAttribute('background')).filter(v=>/^\\s*javascript:/i.test(v)||(/^https?:/i.test(v)&&!/^https:\\/\\/evil\\.example\\/login$/.test(v))),
          hasImport:/@import/i.test(css),hasUrl:/url\\s*\\(/i.test(css),keptRule:/\\.keep\\s*\\{/.test(css),
          text:d.body.textContent,framePwned:typeof window.PWNED,
          hrefs:d.querySelectorAll('[href]').length,origin:String(window.origin)}})()"
    )?;
    check(&mut results,
        outside["sandbox"] == "" && frame["origin"] == "null" && outside["reachable"] == false,
        format!("the frame's sandbox is empty, its origin is opaque, and the app cannot reach into it ({}, {}, {})",
            outside["sandbox"], frame["origin"], outside["reachable"]));
    check(&mut results, outside["height"].as_f64().unwrap_or(0.0) >= 240.0,
        format!("the frame has a readable fixed height ({}px)", outside["height"]));
    check(&mut results, frame["hrefs"] == 0, format!("nothing in the frame has an href ({})", frame["hrefs"]));
    let csp = frame["csp"].as_str().unwrap_or("");
    check(&mut results,
        csp.contains("default-src 'none'") && !csp.contains("script-src") && !csp.contains("unsafe-eval") && !csp.contains("http:") && !csp.contains("https:"),
        format!("the frame runs under a CSP with default-src 'none' and no network source ({csp})"));
    for (sel, count) in frame["count"].as_object().unwrap() {
        check(&mut results, count == 0, format!("no <{sel}> in the frame ({count})"));
    }
    check(&mut results, frame["handlers"] == json!([]), format!("no on* attribute in the frame ({})", frame["handlers"]));
    check(&mut results, frame["jsLinks"] == json!([]), format!("no javascript: link and no remote src, action or background in the frame ({})", frame["jsLinks"]));
    check(&mut results,
        frame["hasImport"] == false && frame["hasUrl"] == false,
        "no @import and no url() in any style in the frame");
    check(&mut results,
        frame["keptRule"] == true && frame["text"].as_str().unwrap_or("").contains("Visible text of the message."),
        "the harmless rule and the message text are still there");
    let pwned = page.evaluate("[typeof window.PWNED, typeof window.top.PWNED]")?;
    check(&mut results,
        pwned == json!(["undefined", "undefined"]) && frame["framePwned"] == "undefined",
        format!("no payload ran: PWNED is undefined in the app and in the frame ({pwned}, {})", frame["framePwned"]));

    let notices = page.evaluate(
        "Object.fromEntries([...document.querySelectorAll('.mv-notice')].map(n=>[n.dataset.kind,n.querySelector('.mv-notice-text').textContent]))",
    )?;
    check(&mut results, notices["remote"] == "2 remote images were not loaded",
        format!("the notice counts the blocked images ({})", notices["remote"]));
    check(&mut results, notices["trackers"] == "1 tracking image was removed",
        format!("the tracking pixel is reported as removed ({})", notices["trackers"]));
    check(&mut results,
        notices["replyto"].as_str().unwrap_or("").starts_with("Replies go to a different address: other@evil.example"),
        format!("a different Reply-To is shown ({})", notices["replyto"]));
    check(&mut results, notices.get("first").is_none(), "a sender with two messages here is not marked as new");
    let shown = page.evaluate("document.querySelector('.mv-msg .mv-from').textContent")?;
    check(&mut results, shown.as_str().unwrap_or("").contains("<mallory@evil.example>"),
        format!("the sender's address is on screen beside the name ({shown})"));

    // ── the deceptive link
    let popups_now = || -> io::Result<Vec<String>> {
        Ok(browser.page_target_urls()?.into_iter().filter(|u| !popups_baseline.contains(u)).collect())
    };
    for (modifiers, button) in [(0, "left"), (2, "left"), (8, "left"), (0, "middle")] {
        frame_click_link(&browser, &mut page, "mybank", modifiers, button)?;
        thread::sleep(Duration::from_millis(80));
    }
    thread::sleep(Duration::from_millis(300));
    let frame_href = frame_eval(&browser, "location.href")?;
    let no_pops = popups_now()?.is_empty();
    let no_reqs = seen_requests(&mut page).is_empty();
    let no_dlg = page.evaluate("document.querySelectorAll('.mv-linkdlg').length")? == 0;
    check(&mut results,
        page.evaluate("location.href")? == json!(shell_url) && no_pops && no_reqs && frame_href == "about:srcdoc" && no_dlg,
        format!("clicking the link in the frame, four ways, goes nowhere ({}, {:?}, {})", popups_now()?.len(), seen_requests(&mut page), frame_href));
    let listed = page.evaluate("[...document.querySelectorAll('.mv-link-item')].map(x=>x.textContent)")?;
    let listed = listed.as_array().map(|a| a.iter().filter_map(Value::as_str).collect::<Vec<_>>()).unwrap_or_default();
    check(&mut results,
        listed.len() == 2 && listed[0].contains("evil.example") && listed[1].contains("someone@example.com"),
        format!("the reader lists the web link and the mailto: one with where each really goes, and not the javascript: one ({listed:?})"));
    painted_click(&mut page, ".mv-link-item")?;
    wait(&mut page, "!!document.querySelector('.mv-linkdlg')", 5)?;
    let dlg = page.evaluate(
        "({host:document.querySelector('.mv-link-host')?.textContent,url:document.querySelector('.mv-link-url')?.textContent,warns:[...document.querySelectorAll('.mv-link-warn')].map(n=>n.textContent)})",
    )?;
    check(&mut results,
        dlg["host"] == "evil.example" && dlg["url"] == "https://evil.example/login",
        format!("the dialog shows where the link really goes ({}, {})", dlg["host"], dlg["url"]));
    let warns = dlg["warns"].as_array().map(|a| a.iter().filter_map(Value::as_str).collect::<Vec<_>>()).unwrap_or_default();
    check(&mut results, warns.iter().any(|w| w.contains("names a different site")),
        format!("with the warning that the text names another site ({warns:?})"));
    check(&mut results,
        page.evaluate("location.href")? == json!(shell_url) && popups_now()?.is_empty() && seen_requests(&mut page).is_empty(),
        "and nothing navigated, opened or was requested");
    key(&mut page, "Escape", "Escape", 27, None)?;
    check(&mut results, page.evaluate("document.querySelectorAll('.mv-linkdlg').length")? == 0, "Esc closes the dialog");

    // ── opening a link, only on the dialog's own button
    page.evaluate("(()=>{const real=window.open;window.__opens=[];window.open=(...a)=>{window.__opens.push(a);return real.apply(window,a)};return true})()")?;
    painted_click(&mut page, ".mv-link-item")?;
    wait(&mut page, "!!document.querySelector('.mv-linkdlg')", 5)?;
    check(&mut results,
        page.evaluate("window.__opens.length")? == 0 && popups_now()?.is_empty(),
        "choosing a link in the list opens nothing yet");
    let tid = page.target_id()?;
    let popup = painted_click_text(&mut page, ".mv-linkdlg button", "Open");
    let mut popup_seen = false;
    let mut opener_null = false;
    if popup? {
        // wait_for_popup only matches a live page target whose url starts with
        // https://evil.example/login; after the blocked DNS lookup Chrome may
        // reset that target to about:blank, so assert the observed target and
        // the noopener guarantee carried by window.open's features string.
        if let Ok(mut opened) = browser.wait_for_popup("https://evil.example/login", &tid, 5) {
            popup_seen = true;
            opener_null = opened.evaluate("window.opener===null")? == true;
            opened.command("Page.close", json!({}))?;
        }
    }
    let opens = page.evaluate("window.__opens")?;
    check(&mut results,
        opens == json!([["https://evil.example/login", "_blank", "noopener,noreferrer"]]),
        format!("Open asks for exactly the shown address, with noopener and noreferrer ({opens})"));
    check(&mut results,
        popup_seen && opener_null,
        format!("the new page is that address and has no opener (target {popup_seen}, opener null {opener_null})"));
    let _ = page.take_events();
    if page.evaluate("!!document.querySelector('.mv-linkdlg')")? == true {
        key(&mut page, "Escape", "Escape", 27, None)?;
    }

    // ── the message really rendered: pixels, not markup
    let green = green_pixels(&mut page)?;
    check(&mut results, green > 8000,
        format!("the message's green block is on screen ({green} pixels of its colour)"));

    // ── reading with the keyboard
    check(&mut results,
        page.evaluate("document.querySelector('iframe.m-frame').title")? == "Message",
        "the frame has a title");
    page.evaluate("[...document.querySelectorAll('.mv-msg-side button')].at(-1)?.focus()")?;
    let mut tabs = 0;
    while tabs < 12 && page.evaluate("document.activeElement?.matches('iframe.m-frame')")? != true {
        key(&mut page, "Tab", "Tab", 9, None)?;
        tabs += 1;
    }
    let reached = page.evaluate("document.activeElement?.matches('iframe.m-frame')")? == true;
    let y0 = frame_eval(&browser, "document.scrollingElement.scrollTop")?.as_u64().unwrap_or(0);
    key(&mut page, "PageDown", "PageDown", 34, None)?;
    thread::sleep(Duration::from_millis(500));
    let y1 = frame_eval(&browser, "document.scrollingElement.scrollTop")?.as_u64().unwrap_or(0);
    check(&mut results, reached && y0 == 0 && y1 > 100,
        format!("Tab reaches the message ({reached}, {tabs} presses) and Page Down scrolls it ({y0} to {y1})"));
    frame_click_link(&browser, &mut page, "javascript", 0, "left")?;
    thread::sleep(Duration::from_millis(150));
    check(&mut results,
        page.evaluate("document.querySelectorAll('.mv-linkdlg').length")? == 0
            && page.evaluate("location.href")? == json!(shell_url)
            && page.evaluate("typeof window.PWNED")? == "undefined",
        "the javascript: link is dead text: no dialog, no navigation, nothing ran");

    // ── message-derived strings are text in the app document
    let app = page.evaluate(
        "(()=>{const all=[...document.querySelectorAll('#app *, .mv-overlay *, .mv-menu *')];return {
          imgs:document.querySelectorAll('img').length,bolds:document.querySelectorAll('#app b').length,
          scripts:document.querySelectorAll('#app script').length,
          handlers:all.filter(e=>[...e.attributes].some(a=>/^on/i.test(a.name))).length,
          rowSubject:document.querySelector('.mv-row-subject').textContent,
          readSubject:document.querySelector('.mv-subject').textContent,
          rowFrom:document.querySelector('.mv-row-from').textContent,
          label:document.querySelector('.mv-side-item[data-label] .mv-side-name').textContent,
          att:document.querySelector('.mv-att-name').textContent}})()",
    )?;
    check(&mut results,
        app["imgs"] == 0 && app["bolds"] == 0 && app["scripts"] == 0 && app["handlers"] == 0,
        format!("no element in the app document was made from message text (img {}, b {}, script {}, on* {})",
            app["imgs"], app["bolds"], app["scripts"], app["handlers"]));
    check(&mut results, app["rowSubject"] == SUBJECT && app["readSubject"] == SUBJECT,
        format!("a subject that is markup is shown as its characters ({})", app["rowSubject"]));
    check(&mut results, app["rowFrom"] == SENDER.replace('"', ""),
        format!("so is a sender name ({})", app["rowFrom"]));
    check(&mut results, app["label"] == LABEL, format!("and a label name ({})", app["label"]));
    check(&mut results, app["att"].as_str().unwrap_or("").contains("img src=x onerror"),
        format!("and an attachment's file name, made safe to save under ({})", app["att"]));
    check(&mut results, page.evaluate("typeof window.PWNED")? == "undefined", "and still nothing ran");

    // ── loading images, on request
    load_for_message(&mut page, &browser)?;
    let asked = seen_requests(&mut page);
    let allowed = frame_eval(&browser,
        "(()=>{const d=document,all=[...d.querySelectorAll('*')];const css=[...d.querySelectorAll('style')].map(s=>s.textContent).join('\\n')+all.map(e=>e.getAttribute('style')??'').join('\\n');return {
          imgs:[...d.querySelectorAll('img[src]')].map(i=>i.getAttribute('src')).sort(),
          cssFetch:(/@import/i.test(css)||/url\\s*\\(/i.test(css))}})()")?;
    let imgs: Vec<String> = allowed["imgs"].as_array()
        .map(|a| a.iter().filter_map(Value::as_str).map(String::from).collect())
        .unwrap_or_default();
    let css_fetch = allowed["cssFetch"] == true;
    check(&mut results,
        asked.is_empty()
            && imgs == ["https://img.example/one.png", "https://img.example/two.png"]
            && !css_fetch,
        format!("\"Load for this message\" allows exactly the two pictures: not the tracking pixel, and nothing from any style (network {asked:?}, frame images {imgs:?}, cssFetch {css_fetch})"));
    check(&mut results,
        page.evaluate("document.querySelectorAll('.mv-notice[data-kind=\"remote\"]').length")? == 0
            && page.evaluate("document.querySelectorAll('.mv-notice[data-kind=\"trackers\"]').length")? == 1,
        "the blocked-images notice is gone; the tracker stays removed");
    let notice_buttons = page.evaluate("[...document.querySelectorAll('.mv-notice button')].map(x=>x.textContent)")?;
    let notice_buttons = notice_buttons.as_array().map(|a| a.iter().filter_map(Value::as_str).collect::<Vec<_>>()).unwrap_or_default();
    check(&mut results, !notice_buttons.iter().any(|s| s.to_lowercase().contains("sender")),
        "no choice is offered for a sender");

    // ── a reply and a forward, written while that message's images are allowed
    page.evaluate("localStorage.setItem('bento-mail-from','Me <you@example.com>')")?;
    let no_markup = |text: &str| {
        !regex::Regex::new(r"(?i)https?://(?:img|track|evil)\.example|<img|<a\s|href\s*=|<style|style\s*=|url\(|@import|javascript:")
            .unwrap()
            .is_match(text)
    };
    let quoted_re = regex::Regex::new(r"=([0-9A-F]{2})").unwrap();
    for (key_name, prefix) in [("r", "Re:"), ("f", "Fwd:")] {
        painted_click(&mut page, ".mv-subject")?;
        let _ = page.take_events();
        key(&mut page, key_name, &key_name.to_uppercase(), key_name.as_bytes()[0] as i32, Some(key_name))?;
        wait(&mut page, "!!document.querySelector('.mv-compose')", 5)?;
        let composer = page.evaluate(
            "(()=>{const c=document.querySelector('.mv-compose');return {text:c.querySelector('textarea').value,made:c.querySelectorAll('img, iframe, a, style, link, script, svg:not([aria-hidden]) script, object, embed').length}})()",
        )?;
        let text = composer["text"].as_str().unwrap_or("");
        let body = text.split('\n').filter(|l| {
            !(l.starts_with("Subject: ") || l.starts_with("From: ") || l.starts_with("Date: ") || l.starts_with("To: "))
        }).collect::<Vec<_>>().join("\n");
        check(&mut results,
            text.contains("Visible text of the message.") && no_markup(&body) && composer["made"] == 0,
            format!("{prefix} the composer quotes the message's text, with no address, style or element from its HTML ({})", composer["made"]));
        let had = page.evaluate("window.bento.doc.folders.find(f=>f.role==='drafts')?.messages.length ?? 0")?.as_u64().unwrap_or(0) as usize;
        painted_click_text(&mut page, ".mv-compose button", "Save draft")?;
        wait(&mut page, "!document.querySelector('.mv-compose')", 5)?;
        let saved = page.evaluate(
            "window.bento.doc.folders.find(f=>f.role==='drafts')?.messages.slice(0).map(m=>({raw:m.raw,subject:m.sum.subject})) ?? []",
        )?;
        let saved = saved.as_array().cloned().unwrap_or_default();
        let new = &saved[had.min(saved.len())..];
        let raw = new.first().and_then(|m| m["raw"].as_str()).unwrap_or("");
        let decoded = raw.replace("\r\n", "\n").replace("=\n", "");
        let decoded = quoted_re.replace_all(&decoded, |caps: &regex::Captures| {
            let byte = u8::from_str_radix(caps.get(1).unwrap().as_str(), 16).unwrap_or(0);
            (byte as char).to_string()
        }).into_owned();
        let content = decoded.split_once("\n\n").map(|(_, rest)| rest).unwrap_or("")
            .split('\n').filter(|l| {
                !(l.starts_with("Subject: ") || l.starts_with("From: ") || l.starts_with("Date: ")
                    || l.starts_with("To: ") || l.starts_with("Content-") || l.contains("filename"))
            }).collect::<Vec<_>>().join("\n");
        check(&mut results,
            new.len() == 1 && raw.contains("text/plain") && !raw.to_lowercase().contains("text/html")
                && content.contains("Visible text of the message.") && no_markup(&content),
            format!("{prefix} the saved draft is plain text: no HTML part, remote address, href or style"));
        thread::sleep(Duration::from_millis(300));
        let reqs = seen_requests(&mut page);
        check(&mut results, reqs.is_empty(), format!("{prefix} writing and saving it requested nothing ({reqs:?})"));
    }

    // ── import
    let imported_raw = hostile
        .replace("<hostile@evil.example>", "<imported@evil.example>")
        .replace("Reply-To: other@evil.example\r\n", "")
        .replacen(&format!("Subject: {SUBJECT}"), "Subject: Imported hostile", 1);
    let import_path = dir.join("hostile.eml");
    fs::write(&import_path, imported_raw.as_bytes())?;
    let _ = page.take_events();
    set_hidden_file(&mut page, ".mv-file", &import_path)?;
    wait(&mut page, "[...document.querySelectorAll('.mv-row')].some(x=>x.textContent.includes('Imported hostile'))", 8)?;
    thread::sleep(Duration::from_millis(300));
    let imported_quiet = seen_requests(&mut page);
    let imported_open = open_msg(&browser, &mut page, "Imported hostile", "Visible text of the message.", SUBJECT)?;
    let imported_frame = page.evaluate("document.querySelector('iframe.m-frame').getAttribute('sandbox')")?;
    check(&mut results,
        imported_quiet.is_empty() && imported_open.is_empty() && imported_frame == ""
            && page.evaluate("typeof window.PWNED")? == "undefined",
        format!("importing a hostile .eml and opening it requests nothing and runs nothing ({imported_quiet:?}, {imported_open:?})"));

    // ── the choice covers one message while it is open: no sender, nothing saved
    let same = open_msg(&browser, &mut page, "Same sender", "Visible text of same-sender.", SUBJECT)?;
    check(&mut results, same.is_empty(), format!("another message from the same From address still loads nothing ({same:?})"));
    let other = open_msg(&browser, &mut page, "Other sender", "Visible text of other-sender.", SUBJECT)?;
    check(&mut results,
        page.evaluate("document.querySelector('.mv-notice[data-kind=\"first\"]').textContent")? == "First message from this address",
        "a first-time sender is marked");
    check(&mut results, other.is_empty(), format!("and so does a different sender's ({other:?})"));
    let again = open_msg(&browser, &mut page, SUBJECT, "Visible text of the message.", SUBJECT)?;
    check(&mut results,
        again.is_empty() && page.evaluate("document.querySelectorAll('.mv-notice[data-kind=\"remote\"]').length")? == 1,
        format!("opening the allowed message again asks again ({again:?})"));

    load_for_message(&mut page, &browser)?;
    let head_selector = ".mv-msg[data-id=\"m-hostile\"] .mv-from";
    painted_click(&mut page, head_selector)?;
    wait(&mut page, "!document.querySelector('iframe.m-frame')", 5)?;
    let _ = page.take_events();
    painted_click(&mut page, head_selector)?;
    wait_frame(&browser, "document.body.innerText.includes('Visible text of the message.')", 8)?;
    thread::sleep(Duration::from_millis(400));
    let folded_reqs = seen_requests(&mut page);
    check(&mut results,
        folded_reqs.is_empty() && page.evaluate("document.querySelectorAll('.mv-notice[data-kind=\"remote\"]').length")? == 1,
        format!("folding and unfolding it asks again ({folded_reqs:?})"));

    // ── save, close and reopen; an older build's sender list is ignored and removed
    load_for_message(&mut page, &browser)?;
    let legacy = page.evaluate(
        "(()=>{const k=`bento-mail-remote-${window.bento.doc.docId}`;localStorage.setItem(k,JSON.stringify(['mallory@evil.example']));delete window.showSaveFilePicker;return k})()",
    )?.as_str().unwrap_or("").to_string();
    let downloads = dir.join("dl");
    fs::create_dir_all(&downloads)?;
    page.command("Browser.setDownloadBehavior", json!({"behavior":"allow","downloadPath":downloads,"eventsEnabled":true}))?;
    page.command("Runtime.evaluate", json!({"expression":"void window.bento.save()","awaitPromise":true}))?;
    let mut consumed = BTreeSet::new();
    let saved_file = stable_download(&downloads, &mut consumed, 10_000)?;

    let mut q = browser.page()?;
    q.set_auto_dismiss_dialogs(true);
    q.command("Page.enable", json!({}))?;
    q.command("Runtime.enable", json!({}))?;
    q.command("Emulation.setDeviceMetricsOverride", json!({"width":1440,"height":900,"deviceScaleFactor":1,"mobile":false}))?;
    q.command("Page.addScriptToEvaluateOnNewDocument", json!({"source":format!(
        "(()=>{{if(window===top&&!sessionStorage.planted){{sessionStorage.planted='1';localStorage.setItem({},JSON.stringify(['mallory@evil.example']))}}}})()",
        json!(legacy)
    )}))?;
    q.command("Page.addScriptToEvaluateOnNewDocument", json!({"source":oracle}))?;
    q.set_mock_routes(vec![])?;
    q.command("Page.navigate", json!({"url":url(&saved_file)?}))?;
    q.wait("document.querySelectorAll('.mv-row').length>0")?;
    let planted = q.evaluate("sessionStorage.planted")?;
    for (subject, text) in [(SUBJECT, "Visible text of the message."), ("Same sender", "Visible text of same-sender.")] {
        let asked2 = open_msg(&browser, &mut q, subject, text, SUBJECT)?;
        check(&mut results,
            asked2.is_empty() && q.evaluate("document.querySelectorAll('.mv-notice[data-kind=\"remote\"]').length")? == 1,
            format!("after saving, closing and reopening the file, {text:?} still loads nothing ({asked2:?})"));
    }
    check(&mut results,
        planted == "1" && q.evaluate(&format!("localStorage.getItem({})", json!(legacy)))? == Value::Null,
        "and an earlier build's list of senders is ignored and removed");
    let errors = exceptions(&mut page);
    check(&mut results, errors.is_empty(), format!("no page error ({errors:?})"));
    q.command("Page.close", json!({}))?;

    // ── a large mailbox draws within the bound
    let big = page.evaluate(
        "(()=>{const out=[];for(let i=0;i<5000;i++){const reply=i%3!==0;out.push({id:`m-${i}`,raw:window.__mailRef.buildMessage({
          from:{name:`Sender ${i%40}`,addr:`sender${i%40}@example.org`},to:[{name:'',addr:'you@example.com'}],
          subject:`Subject ${reply?i-(i%3):i}`,text:`Message number ${i}.\\nA second line of text for the snippet.\\n`,
          date:Date.UTC(2026,0,1)+i*600000,messageId:`big-${i}@example.org`,inReplyTo:reply?`big-${i-1}@example.org`:undefined
        }),sum:null,flags:{seen:i%4===0},labels:[],added:1})}return out})()",
    )?;
    let before = seen_requests(&mut page).len();
    let timing = page.evaluate(&format!(
        r#"(async()=>{{const messages={};const d=JSON.parse(window.bento.serialize());
          for(const f of d.folders)f.messages=[];
          for(const c of d.calendars)c.events=[];
          d.labels=[];
          d.folders.find(f=>f.role==='inbox').messages=messages.map(m=>({{...m,sum:window.__mailRef.summarize(m.raw)}}));
          const json=JSON.stringify(d);
          const t0=performance.now();window.bento.loadDoc(json);
          const rows=document.querySelectorAll('.mv-row').length;
          const built=performance.now()-t0;
          await new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)));
          return {{rows,built,painted:performance.now()-t0,count:document.querySelector('.mv-list-count').textContent,bytes:json.length}}}})()"#,
        json!(big)
    ))?;
    check(&mut results,
        timing["rows"] == 200 && timing["count"] == "1,667 conversations",
        format!("5,000 messages: the list draws a window of rows over all the conversations ({} rows, {})", timing["rows"], timing["count"]));
    let painted = timing["painted"].as_f64().unwrap_or(f64::MAX);
    let built = timing["built"].as_f64().unwrap_or(0.0);
    let mb = timing["bytes"].as_f64().unwrap_or(0.0) / 1e6;
    check(&mut results, (painted as u128) < LIST_BOUND_MS,
        format!("from loadDoc to a painted list in {painted:.0} ms (rows built in {built:.0} ms; bound {LIST_BOUND_MS} ms; {mb:.1} MB document)"));
    page.evaluate("(()=>{const b=document.querySelector('.mv-rows');b.scrollTop=b.scrollHeight})()")?;
    wait(&mut page, "document.querySelectorAll('.mv-row').length>200", 5)?;
    check(&mut results, page.evaluate("document.querySelectorAll('.mv-row').length")? == 400,
        "scrolling to the end draws the next window of rows");
    check(&mut results, seen_requests(&mut page).len() == before, "and a large mailbox makes no request either");
    page.command("Page.close", json!({}))?;

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let failed = results.len() - passed;
    if machine {
        println!(
            "{}",
            json!({"command":"test-mail-reader-browser","checks":results.len(),"passed":passed,"failed":failed})
        );
    }
    println!("\n{passed}/{} checks passed", results.len());
    if failed > 0 {
        return Err(invalid(format!("{failed} mail reader browser checks failed")));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_mail_reader_pins_the_complete_original() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(handles("test-mail-reader-browser"));
        assert!(!handles("test-mail-reader-local-browser"));
        assert_eq!(crate::mail_oracle::pin(&fs::read_to_string(root.join(SOURCE)).unwrap()), PIN);
        assert_eq!(SUBJECT, "<img src=x onerror=window.PWNED=20>");
        assert_eq!(SENDER, "<script>window.PWNED=21</script>");
        assert_eq!(LABEL, "<b onmouseover=window.PWNED=22>label</b>");
    }
}
