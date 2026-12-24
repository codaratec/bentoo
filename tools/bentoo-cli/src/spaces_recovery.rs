// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native counterpart of the packaged spaces crash-recovery banner rig.
//! A bounded loopback Rust HTTP server, real IndexedDB recovery planting and
//! a host `store` message stub are driven over Chrome DevTools Protocol; no
//! Playwright, Node or JavaScript host process runs.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Read, Write},
    net::{Shutdown, SocketAddr, TcpListener, TcpStream},
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const SOURCE: &str = "scripts/test-spaces-recovery-browser.mjs";
const PIN: &str = "0b3e9179aed65cfe60ffcb657922ed942de5e63cc29c7395058a986017f8e486";
const SHELL: &str = "spaces/dist-single/Bento_Spaces.bento.html";
const DB: &str = "bento-spaces-autosave";
const OLDER: &str = "This recovered copy looks older than the file you opened. Keep the file unless you know it’s newer.";
const PLAIN: &str = "Unsaved changes from a previous session were found.";
const NOTICE: &str =
    "Crash recovery is off for this space — it’s too large to keep a backup copy. Save often.";
const CLOSE: &str = concat!("</scr", "ipt>");
const LIMIT: usize = 16 * 1024 * 1024;

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}

fn pin(source: &str) -> String {
    format!(
        "{:x}",
        Sha256::digest(source.replace("\r\n", "\n").as_bytes())
    )
}

struct Server {
    addr: SocketAddr,
    routes: Arc<Mutex<BTreeMap<String, String>>>,
    denied: Arc<Mutex<Vec<String>>>,
    stop: Arc<AtomicBool>,
    worker: Option<thread::JoinHandle<()>>,
}
impl Server {
    fn new(blank: String) -> io::Result<Self> {
        let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))?;
        let addr = listener.local_addr()?;
        listener.set_nonblocking(true)?;
        let mut initial = BTreeMap::new();
        initial.insert("/blank.html".into(), blank);
        let routes = Arc::new(Mutex::new(initial));
        let denied = Arc::new(Mutex::new(vec![]));
        let stop = Arc::new(AtomicBool::new(false));
        let (thread_stop, thread_routes, thread_denied) =
            (stop.clone(), routes.clone(), denied.clone());
        let worker = thread::spawn(move || {
            while !thread_stop.load(Ordering::Acquire) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let _ = respond(&mut stream, &thread_routes, &thread_denied);
                    }
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(5))
                    }
                    Err(_) => break,
                }
            }
        });
        Ok(Self {
            addr,
            routes,
            denied,
            stop,
            worker: Some(worker),
        })
    }
}
impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
fn respond(
    stream: &mut TcpStream,
    routes: &Mutex<BTreeMap<String, String>>,
    denied: &Mutex<Vec<String>>,
) -> io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_millis(200)))?;
    stream.set_write_timeout(Some(Duration::from_secs(3)))?;
    let mut request = vec![];
    let mut buffer = [0; 1024];
    let deadline = Instant::now() + Duration::from_secs(2);
    while !request.windows(4).any(|w| w == b"\r\n\r\n") {
        if Instant::now() >= deadline {
            return Ok(());
        }
        let n = match stream.read(&mut buffer) {
            Ok(0) | Err(_) => return Ok(()),
            Ok(n) => n,
        };
        request.extend_from_slice(&buffer[..n]);
        if request.len() > 16_384 {
            return Ok(());
        }
    }
    let request = std::str::from_utf8(&request).map_err(|_| invalid("non-UTF8 rig request"))?;
    let target = request
        .lines()
        .next()
        .unwrap_or("")
        .split_ascii_whitespace()
        .nth(1)
        .unwrap_or("");
    let path = if target.starts_with("http://") || target.starts_with("https://") {
        reqwest::Url::parse(target)
            .map(|u| u.path().to_string())
            .unwrap_or_default()
    } else {
        target.split(['?', '#']).next().unwrap_or("").to_string()
    };
    let body = {
        let map = routes.lock().map_err(|_| invalid("routes lock failed"))?;
        map.get(&path).cloned()
    };
    let (status, bytes) = match body {
        Some(html) => ("200 OK", html.into_bytes()),
        None => {
            let mut log = denied.lock().map_err(|_| invalid("denied lock failed"))?;
            if log.len() < 4096 {
                log.push(path);
            }
            ("404 Not Found", b"Not found".to_vec())
        }
    };
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        bytes.len()
    )?;
    stream.write_all(&bytes)?;
    stream.flush()?;
    stream.shutdown(Shutdown::Write)?;
    Ok(())
}

fn approve(root: &Path) -> io::Result<String> {
    let source = fs::read_to_string(root.join(SOURCE))?;
    if pin(&source) != PIN {
        return Err(invalid(
            "spaces recovery original source changed; review its complete body before updating the pin",
        ));
    }
    let shell = root.join(SHELL).canonicalize().map_err(|_| {
        invalid("spaces packaged shell is missing; build it with bentoo build --app spaces")
    })?;
    let data = fs::read(&shell)?;
    if data.len() > LIMIT {
        return Err(invalid("spaces shell exceeds the rig byte budget"));
    }
    String::from_utf8(data).map_err(|_| invalid("spaces shell is not UTF8"))
}

fn catalog(root: &Path, app: &str, loc: &str, key: &str) -> io::Result<Option<String>> {
    let prefix = format!("  \"{key}\": ");
    let source = fs::read_to_string(root.join(format!("{app}/src/i18n/{loc}.ts")))?;
    for line in source.lines() {
        if let Some(rest) = line.strip_prefix(&prefix) {
            let value = rest.trim_end().trim_end_matches(',');
            let parsed: Value = serde_json::from_str(value).map_err(invalid)?;
            return Ok(parsed.as_str().map(String::from));
        }
    }
    Ok(None)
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

fn setup(page: &mut Page, origin: &str) -> io::Result<()> {
    page.set_accept_dialogs(true);
    page.command("Page.bringToFront", json!({}))?;
    page.command("Page.enable", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command("Network.enable", json!({}))?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1440,"height":900,"deviceScaleFactor":1,"mobile":false}),
    )?;
    page.command(
        "Storage.clearDataForOrigin",
        json!({"origin":origin.trim_end_matches('/'),"storageTypes":"all"}),
    )?;
    page.allow_http_prefix(origin)?;
    Ok(())
}

fn banner(page: &mut Page) -> io::Result<Value> {
    page.evaluate(r#"(()=>{
      const b=[...document.querySelectorAll('.sp-banner')].find(x=>[...x.querySelectorAll('button')].some(y=>y.textContent!=='✕'));
      if(!b)return null;
      return {text:b.querySelector('span')?.textContent??'',
        buttons:[...b.querySelectorAll('button')].map(x=>x.textContent).filter(x=>x!=='✕'),
        primary:[...b.querySelectorAll('button.sp-primary')].map(x=>x.textContent),
        focused:b.contains(document.activeElement)?document.activeElement.textContent:null};
    })()"#)
}

fn held(page: &mut Page, id: &str) -> io::Result<Value> {
    page.evaluate(&format!(
        r#"(async()=>{{
          const d=await new Promise((res,rej)=>{{const r=indexedDB.open({});r.onsuccess=()=>res(r.result);r.onerror=()=>rej(r.error)}});
          const row=await new Promise((res)=>{{const tx=d.transaction('recovery','readonly');const g=tx.objectStore('recovery').get({});g.onsuccess=()=>res(g.result??null);g.onerror=()=>res(null)}});
          d.close();return row?{{at:row.at,title:row.title}}:null;
        }})()"#,
        json!(DB),
        json!(id)
    ))
}

fn click_banner(page: &mut Page, label: &str) -> io::Result<()> {
    page.evaluate(&format!(
        "[...document.querySelectorAll('.sp-banner button')].find(x=>x.textContent==={})?.click()??false",
        json!(label)
    ))?;
    Ok(())
}

fn host_init(refuse: bool, lang: Option<&str>) -> String {
    format!(
        r#"(()=>{{
          {language}
          window.__bentoHost={{ops:['store']}};window.__sets=0;window.__notices=[];
          const CH='__bento_tray__';
          window.addEventListener('message',(ev)=>{{
            const d=ev.data;if(!d||d[CH]!==true||d.dir!=='req')return;
            let result={{ok:true}};
            if(d.op==='store.set'&&d.payload?.name==='recovery'){{window.__sets++;result={refuse}?{{ok:false,reason:'too-large'}}:{{ok:true}}}}
            if(d.op==='store.get')result={{ok:true,bytes:null}};
            if(d.op==='store.list')result={{ok:true,names:[]}};
            window.postMessage({{[CH]:true,dir:'res',id:d.id,result}},'*');
          }});
          new MutationObserver((ms)=>{{
            for(const m of ms){{
              const s=m.target.nodeType===1?m.target.closest?.('.sp-status'):m.target.parentElement?.closest('.sp-status');
              if(s&&m.type==='childList'&&s.textContent)window.__notices.push(s.textContent);
            }}
          }}).observe(document,{{subtree:true,childList:true}});
        }})()"#,
        language = lang
            .map(|l| format!(
                "try{{localStorage.setItem('bento-lang',{})}}catch{{}}",
                json!(l)
            ))
            .unwrap_or_default(),
        refuse = if refuse { "true" } else { "false" }
    )
}

fn edit_title(page: &mut Page, text: &str) -> io::Result<()> {
    let point = page.evaluate("(()=>{const e=document.querySelector('.sp-doctitle');if(!e)return null;const r=e.getBoundingClientRect();return {x:r.x+r.width/2,y:r.y+r.height/2}})()")?;
    let (Some(x), Some(y)) = (point["x"].as_f64(), point["y"].as_f64()) else {
        return Err(invalid("spaces document title field is missing"));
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
    let modifier = if page.evaluate("/Mac|iPhone|iPad/.test(navigator.platform)")? == true {
        4
    } else {
        2
    };
    for kind in ["rawKeyDown", "keyUp"] {
        page.command(
            "Input.dispatchKeyEvent",
            json!({"type":kind,"key":"a","code":"KeyA","windowsVirtualKeyCode":65,"nativeVirtualKeyCode":65,"modifiers":if kind=="rawKeyDown" {modifier} else {0}}),
        )?;
    }
    page.command("Input.insertText", json!({"text":text}))?;
    for kind in ["rawKeyDown", "keyUp"] {
        page.command(
            "Input.dispatchKeyEvent",
            json!({"type":kind,"key":"Tab","code":"Tab","windowsVirtualKeyCode":9,"nativeVirtualKeyCode":9,"modifiers":0}),
        )?;
    }
    Ok(())
}

pub fn handles(command: &str) -> bool {
    command == "test-spaces-recovery-browser"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(invalid(format!("unexpected argument: {other}"))),
        }
    }
    let shell = approve(root)?;
    let ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
        - 2 * 86_400_000;
    let modified = iso_from_millis(ms);
    let server = Server::new(shell.clone())?;
    let origin = format!("http://{}/", server.addr);
    let browser = Browser::launch_with_proxy(&server.addr)?;
    let mut results = vec![];

    let mut maker = browser.page()?;
    setup(&mut maker, &origin)?;
    maker.command(
        "Page.navigate",
        json!({"url":format!("{origin}blank.html")}),
    )?;
    let until = Instant::now() + Duration::from_secs(20);
    while maker.evaluate("!!window.bento?.doc")? != true {
        if Instant::now() >= until {
            let state = maker.evaluate("({url:location.href,ready:document.readyState,title:document.title,text:document.body?.innerText?.slice(0,200)})")?;
            let denied = server
                .denied
                .lock()
                .map_err(|_| invalid("denied lock failed"))?
                .clone();
            return Err(invalid(format!(
                "spaces blank boot timed out: {state}; denied: {denied:?}; exceptions: {:?}",
                exceptions(&mut maker)
            )));
        }
        thread::sleep(Duration::from_millis(50));
    }
    let doc = maker.evaluate(&format!(
        "(()=>{{const d=JSON.parse(JSON.stringify(window.bento.doc));d.docId='rig-recovery-space';d.modified={};delete d.collab;return d}})()",
        json!(modified)
    ))?;
    let open = "<script type=\"application/bento+json\" id=\"bento-doc\">".to_string();
    let start = shell
        .find(&open)
        .ok_or_else(|| invalid("spaces shell has no plaintext bento-doc block"))?
        + open.len();
    let end = shell[start..]
        .find(CLOSE)
        .ok_or_else(|| invalid("spaces shell bento-doc block is unterminated"))?
        + start;
    let spliced = format!(
        "{}{}{}{}",
        &shell[..start],
        serde_json::to_string(&doc)
            .map_err(invalid)?
            .replace('<', "\\u003c"),
        CLOSE,
        &shell[end + CLOSE.len()..]
    );
    server
        .routes
        .lock()
        .map_err(|_| invalid("routes lock failed"))?
        .insert("/space.html".into(), spliced);
    maker.command("Page.close", json!({}))?;

    let with_snapshot = |at: u64, lang: Option<&str>| -> io::Result<(Page, Vec<String>)> {
        let mut page = browser.page()?;
        setup(&mut page, &origin)?;
        if let Some(loc) = lang {
            page.command(
                "Page.addScriptToEvaluateOnNewDocument",
                json!({"source":format!("try{{localStorage.setItem('bento-lang',{})}}catch{{}}", json!(loc))}),
            )?;
        }
        page.command(
            "Page.navigate",
            json!({"url":format!("{origin}space.html")}),
        )?;
        page.wait("!!window.bento?.doc")?;
        page.evaluate(&format!(
            r#"(async()=>{{
              const doc=await (async()=>{{
                const d=JSON.parse(document.getElementById('bento-doc').textContent);
                return d;
              }})();
              const db=await new Promise((res,rej)=>{{
                const r=indexedDB.open({},1);
                r.onupgradeneeded=()=>{{
                  if(!r.result.objectStoreNames.contains('recovery'))r.result.createObjectStore('recovery',{{keyPath:'docId'}});
                  if(!r.result.objectStoreNames.contains('versions'))r.result.createObjectStore('versions',{{keyPath:'id',autoIncrement:true}}).createIndex('docId','docId',{{unique:false}});
                }};
                r.onsuccess=()=>res(r.result);r.onerror=()=>rej(r.error);
              }});
              const snap=JSON.parse(JSON.stringify(doc));snap.title='Recovered edits';
              await new Promise((res,rej)=>{{
                const tx=db.transaction('recovery','readwrite');
                tx.objectStore('recovery').put({{docId:doc.docId,at:{},title:snap.title,json:JSON.stringify(snap)}});
                tx.oncomplete=res;tx.onerror=()=>rej(tx.error);
              }});
              db.close();return true;
            }})()"#,
            json!(DB),
            at
        ))?;
        page.evaluate("window.__nativeSpacesOldContext=true")?;
        page.command("Page.reload", json!({"ignoreCache":true}))?;
        wait_ready(
            &mut page,
            "!window.__nativeSpacesOldContext && !!window.bento?.doc",
        )?;
        let until = Instant::now() + Duration::from_secs(8);
        while page.evaluate("!!document.querySelector('.sp-banner')")? != true
            && Instant::now() < until
        {
            thread::sleep(Duration::from_millis(50));
        }
        thread::sleep(Duration::from_millis(300));
        let errs = exceptions(&mut page);
        Ok((page, errs))
    };

    println!("an older snapshot: the warning banner");
    {
        let (mut page, errs) = with_snapshot(ms - 3_600_000, None)?;
        let b = banner(&mut page)?;
        check(
            &mut results,
            b["text"] == OLDER,
            format!("the banner warns the copy looks older ({})", b["text"]),
        );
        check(
            &mut results,
            b["buttons"] == json!(["Keep the file", "Restore anyway"]),
            format!(
                "\"Keep the file\" first, then \"Restore anyway\" ({})",
                b["buttons"]
            ),
        );
        check(
            &mut results,
            b["primary"] == json!(["Keep the file"]),
            "\"Keep the file\" is the one primary button",
        );
        check(
            &mut results,
            b["focused"] == "Keep the file",
            "keeping the file is the default: it has focus",
        );
        click_banner(&mut page, "Keep the file")?;
        thread::sleep(Duration::from_millis(300));
        let kept = page.evaluate(
            "({gone:!document.querySelector('.sp-banner'),title:window.bento.doc.title})",
        )?;
        let snap = held(&mut page, "rig-recovery-space")?;
        check(
            &mut results,
            kept["gone"] == true && kept["title"] == doc["title"],
            "Keep the file closes the banner and keeps the file",
        );
        check(
            &mut results,
            snap["title"] == "Recovered edits",
            "…without deleting the planted snapshot (a clock-skewed \"older\" must never cost work)",
        );
        let mut all_errors = errs;
        all_errors.extend(exceptions(&mut page));
        check(
            &mut results,
            all_errors.is_empty(),
            format!(
                "no page errors{}",
                if all_errors.is_empty() {
                    String::new()
                } else {
                    format!(": {}", all_errors.join("; "))
                }
            ),
        );
        page.command("Page.close", json!({}))?;
    }
    {
        let (mut page, _) = with_snapshot(ms - 3_600_000, None)?;
        click_banner(&mut page, "Restore anyway")?;
        thread::sleep(Duration::from_millis(400));
        let title = page.evaluate("window.bento.doc.title")?;
        check(
            &mut results,
            title == "Recovered edits",
            "\"Restore anyway\" restores the older snapshot",
        );
        page.command("Page.close", json!({}))?;
    }

    println!("a snapshot that is not older: the plain banner");
    let plain_words = regex::Regex::new("(?i)newer|older|safe").unwrap();
    for (at, what) in [(ms + 3_600_000, "newer"), (ms, "equal-time")] {
        let (mut page, _) = with_snapshot(at, None)?;
        let b = banner(&mut page)?;
        let text = b["text"].as_str().unwrap_or("").to_string();
        let buttons = b["buttons"].as_str().unwrap_or("").to_string();
        check(
            &mut results,
            b["text"] == PLAIN,
            format!("{what}: spaces' plain banner (\"{text}\")"),
        );
        check(
            &mut results,
            !plain_words.is_match(&format!("{text} {buttons}")),
            format!("{what}: it claims nothing about newer, older or safe"),
        );
        check(
            &mut results,
            b["buttons"] == json!(["Restore", "Discard"]),
            format!("{what}: Restore then Discard"),
        );
        check(
            &mut results,
            b["primary"] == json!(["Restore"]),
            format!("{what}: Restore is the one primary button"),
        );
        check(
            &mut results,
            b["focused"].is_null(),
            format!("{what}: no banner button takes focus, as in slides"),
        );
        page.command("Page.close", json!({}))?;
    }

    println!("slides' words, in Portuguese and German");
    for loc in ["pt", "de"] {
        let (mut page, _) = with_snapshot(ms - 3_600_000, Some(loc))?;
        let b = banner(&mut page)?;
        let want_text = catalog(root, "slides", loc, OLDER)?;
        let want_keep = catalog(root, "slides", loc, "Keep the file")?;
        let want_anyway = catalog(root, "slides", loc, "Restore anyway")?;
        check(
            &mut results,
            want_text.is_some() && b["text"] == want_text.as_deref().unwrap_or(""),
            format!("{loc}: the warning is slides'"),
        );
        check(
            &mut results,
            want_keep.is_some()
                && want_anyway.is_some()
                && b["buttons"] == json!([want_keep, want_anyway])
                && b["focused"] == want_keep.as_deref().unwrap_or(""),
            format!("{loc}: the buttons are slides', the first focused"),
        );
        page.command("Page.close", json!({}))?;
    }

    fn wait_ready(page: &mut Page, expression: &str) -> io::Result<()> {
        let until = Instant::now() + Duration::from_secs(20);
        loop {
            match page.evaluate(expression) {
                Ok(value) if value == true => return Ok(()),
                Ok(_) => {}
                // Page.reload returns before the new document commits; an evaluate
                // landing in that window is retried rather than failing the rig.
                Err(error)
                    if error
                        .to_string()
                        .contains("Inspected target navigated or closed") => {}
                Err(error) => return Err(error),
            }
            if Instant::now() >= until {
                return Err(invalid(format!(
                    "browser condition timed out: {expression}"
                )));
            }
            thread::sleep(Duration::from_millis(50));
        }
    }

    fn pump(page: &mut Page, ms: u64) -> io::Result<()> {
        let until = Instant::now() + Duration::from_millis(ms);
        while Instant::now() < until {
            page.evaluate("new Promise(r=>setTimeout(r,50))")?;
        }
        Ok(())
    }
    let hosted = |refuse: bool,
                  lang: Option<&str>|
     -> io::Result<(Value, bool, Value, Vec<String>)> {
        let mut page = browser.page()?;
        setup(&mut page, &origin)?;
        page.command(
            "Page.addScriptToEvaluateOnNewDocument",
            json!({"source":host_init(refuse, lang)}),
        )?;
        page.command(
            "Page.navigate",
            json!({"url":format!("{origin}space.html")}),
        )?;
        page.wait("!!window.bento?.doc && !!document.querySelector('.sp-doctitle')")?;
        let mut errs = exceptions(&mut page);
        edit_title(&mut page, "First edit")?;
        pump(&mut page, 3300)?;
        let first = page.evaluate("(()=>{const s=document.querySelector('.sp-status');return {text:s?.textContent??'',shown:!!s?.classList.contains('sp-on'),sets:window.__sets}})()")?;
        pump(&mut page, 2500)?;
        let still_up = page
            .evaluate("!!document.querySelector('.sp-status')?.classList.contains('sp-on')")?
            == true;
        edit_title(&mut page, "Second edit")?;
        pump(&mut page, 500)?;
        let second = page.evaluate(&format!(
            "({{sets:window.__sets,notices:window.__notices.filter(x=>x.startsWith({})).length}})",
            json!(&NOTICE[..12])
        ))?;
        errs.extend(exceptions(&mut page));
        page.command("Page.close", json!({}))?;
        Ok((first, still_up, second, errs))
    };

    println!("a host that refuses the recovery copy");
    {
        let (first, still_up, second, errs) = hosted(true, None)?;
        check(
            &mut results,
            first["sets"].as_u64().unwrap_or(0) >= 1,
            "the app asked the host to keep a recovery copy",
        );
        check(
            &mut results,
            first["shown"] == true && first["text"] == NOTICE,
            "the save status says recovery is off",
        );
        check(&mut results, still_up, "and holds it long enough to read");
        check(
            &mut results,
            second["sets"].as_u64().unwrap_or(0) >= 1 && second["notices"] == 1,
            "said ONCE: a later autosave stays quiet",
        );
        check(&mut results, errs.is_empty(), "no page errors");
    }
    println!("a host that keeps it (the control)");
    {
        let (first, _, second, _) = hosted(false, None)?;
        check(
            &mut results,
            first["sets"].as_u64().unwrap_or(0) >= 1
                && second["notices"] == 0
                && first["text"] != NOTICE,
            "no recovery-off message",
        );
    }
    for loc in ["pt", "de"] {
        let (first, _, _, _) = hosted(true, Some(loc))?;
        let want = catalog(root, "spaces", loc, NOTICE)?;
        check(
            &mut results,
            want.is_some() && first["text"] == want.as_deref().unwrap_or(""),
            format!("{loc}: the notice is the catalog's"),
        );
    }
    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let total = results.len();
    if machine {
        println!(
            "{}",
            json!({"command":"test-spaces-recovery-browser","passed":passed,"checks":total,"failures":total-passed})
        );
    }
    println!("\n{passed}/{total} checks passed");
    if passed != total {
        return Err(invalid(format!("{} checks failed", total - passed)));
    }
    Ok(())
}

fn iso_from_millis(millis: u64) -> String {
    let millis = millis as i128;
    let seconds = millis.div_euclid(1000);
    let remainder = millis.rem_euclid(1000);
    let days = seconds.div_euclid(86_400);
    let secs_of_day = seconds.rem_euclid(86_400);
    // Howard Hinnant's civil_from_days.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z",
        y,
        m,
        d,
        secs_of_day / 3600,
        (secs_of_day % 3600) / 60,
        secs_of_day % 60,
        remainder
    )
}
