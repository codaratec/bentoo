// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native counterpart of bento/mail's loopback image-consent browser rig.
//! A bounded Rust HTTP server counts actual image requests while real keyboard
//! and mouse input drive the packaged editor over Chrome DevTools Protocol.
use crate::browser::{Browser, Page};
use serde_json::json;
use std::{
    fs, io,
    net::{Shutdown, SocketAddr, TcpListener, TcpStream},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};

const SOURCE: &str = "scripts/test-mail-reader-local-browser.mjs";
const PIN: &str = "472f2e7ccf6ac1eb9ff51bc98ed84c2a07be6472303340f102713eb2c43c933e";
const SHELL: &str = "mail/dist-single/bentoo_mail.bento.html";
const PNG: &[u8] = b"iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVQIHWP4z8DwHwAFgAI/ScLbtAAAAABJRU5ErkJggg==";
const BOOT: &str = "!!window.bento?.doc";

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}

fn check(results: &mut Vec<(bool, String)>, condition: bool, message: impl Into<String>) {
    let message = message.into();
    println!("  {}    {}", if condition { "ok" } else { "FAIL" }, message);
    results.push((condition, message));
}

struct Server {
    addr: SocketAddr,
    requests: Arc<Mutex<Vec<String>>>,
    stop: Arc<AtomicBool>,
    worker: Option<thread::JoinHandle<()>>,
}
impl Server {
    fn new() -> io::Result<Self> {
        let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))?;
        let addr = listener.local_addr()?;
        listener.set_nonblocking(true)?;
        let requests = Arc::new(Mutex::new(vec![]));
        let stop = Arc::new(AtomicBool::new(false));
        let (thread_requests, thread_stop) = (requests.clone(), stop.clone());
        let worker = thread::spawn(move || {
            while !thread_stop.load(Ordering::Acquire) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let _ = respond(&mut stream, &thread_requests);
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
            requests,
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
fn respond(stream: &mut TcpStream, requests: &Mutex<Vec<String>>) -> io::Result<()> {
    use io::{Read, Write};
    stream.set_read_timeout(Some(Duration::from_millis(200)))?;
    stream.set_write_timeout(Some(Duration::from_secs(3)))?;
    let mut buffer = [0; 1024];
    let n = stream.read(&mut buffer)?;
    if n == 0 {
        return Ok(());
    }
    let request = String::from_utf8_lossy(&buffer[..n]);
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
    requests
        .lock()
        .map_err(|_| invalid("requests lock failed"))?
        .push(path);
    let bytes =
        base64::Engine::decode(&base64::engine::general_purpose::STANDARD, PNG).map_err(invalid)?;
    write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        bytes.len()
    )?;
    stream.write_all(&bytes)?;
    stream.flush()?;
    stream.shutdown(Shutdown::Write)?;
    Ok(())
}

fn approve(root: &Path) -> io::Result<PathBuf> {
    let source = fs::read_to_string(root.join(SOURCE))?;
    if crate::mail_oracle::pin(&source) != PIN {
        return Err(invalid(
            "mail reader local original source changed; review its complete body before updating the pin",
        ));
    }
    root.join(SHELL).canonicalize().map_err(|_| {
        invalid("mail packaged shell is missing; build it with bentoo build --app mail")
    })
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

fn pump(page: &mut Page, ms: u64) -> io::Result<()> {
    let until = Instant::now() + Duration::from_millis(ms);
    while Instant::now() < until {
        page.evaluate("new Promise(r=>setTimeout(r,50))")?;
    }
    Ok(())
}

fn click(page: &mut Page, selector: &str) -> io::Result<()> {
    let point = page.evaluate(&format!(
        "(()=>{{const e=document.querySelector({});if(!e)return null;const r=e.getBoundingClientRect();return {{x:r.x+r.width/2,y:r.y+r.height/2}}}})()",
        json!(selector)
    ))?;
    let (Some(x), Some(y)) = (point["x"].as_f64(), point["y"].as_f64()) else {
        return Err(invalid(format!("missing element: {selector}")));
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
    Ok(())
}

fn click_text(page: &mut Page, label: &str) -> io::Result<()> {
    let point = page.evaluate(&format!(
        "(()=>{{const e=[...document.querySelectorAll('button')].find(x=>x.textContent.trim()==={});if(!e)return null;e.scrollIntoView({{block:'center'}});const r=e.getBoundingClientRect();return {{x:r.x+r.width/2,y:r.y+r.height/2}}}})()",
        json!(label)
    ))?;
    let (Some(x), Some(y)) = (point["x"].as_f64(), point["y"].as_f64()) else {
        return Err(invalid(format!("missing button: {label}")));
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
    Ok(())
}

fn key(page: &mut Page, name: &str, code: &str, vk: i32) -> io::Result<()> {
    for kind in ["rawKeyDown", "keyUp"] {
        page.command(
            "Input.dispatchKeyEvent",
            json!({"type":kind,"key":name,"code":code,"windowsVirtualKeyCode":vk,"nativeVirtualKeyCode":vk,"modifiers":0}),
        )?;
    }
    Ok(())
}

fn wait_frame(browser: &Browser, expression: &str) -> io::Result<()> {
    let until = Instant::now() + Duration::from_secs(10);
    loop {
        match browser
            .attach_frame("about:srcdoc")
            .and_then(|mut frame| frame.evaluate(expression))
        {
            Ok(value) if value == true => return Ok(()),
            Ok(_) => {}
            Err(error)
                if error
                    .to_string()
                    .contains("expected sandboxed iframe target")
                    || error
                        .to_string()
                        .contains("Execution context was destroyed") => {}
            Err(error) => return Err(error),
        }
        if Instant::now() >= until {
            return Err(invalid(format!(
                "message frame condition timed out: {expression}"
            )));
        }
        thread::sleep(Duration::from_millis(50));
    }
}

pub fn handles(command: &str) -> bool {
    command == "test-mail-reader-local-browser"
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
    let oracle = crate::mail_oracle::reference_oracle(root)?;
    let server = Server::new()?;
    let origin = format!("http://{}/", server.addr);
    let raw = [
        "From: sender@example.test",
        "To: reader@example.test",
        "Subject: Image consent and keyboard",
        "MIME-Version: 1.0",
        "Content-Type: text/html; charset=utf-8",
        "",
        &format!(
            "<p>Reader fixture</p><img src=\"{origin}one.png\" width=\"80\" height=\"80\"><img src=\"{origin}two.png\" width=\"80\" height=\"80\"><img src=\"{origin}tracker.png\" width=\"1\" height=\"1\"><div style=\"background:url({origin}style.png)\">blocked background</div><div style=\"height:2000px\"></div>"
        ),
    ]
    .join("\r\n");
    let browser = Browser::launch()?;
    let mut results = vec![];

    let mut page = browser.page()?;
    page.set_accept_dialogs(true);
    page.command("Page.enable", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1280,"height":900,"deviceScaleFactor":1,"mobile":false}),
    )?;
    page.command(
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source":oracle}),
    )?;
    page.set_mock_routes(vec![])?;
    page.command("Page.navigate", json!({"url":url(&shell)?}))?;
    page.wait(BOOT)?;
    page.evaluate(&format!(
        r#"(()=>{{const d=JSON.parse(window.bento.serialize());
          for(const folder of d.folders)folder.messages=[];
          const raw={};
          d.folders.find(f=>f.role==='inbox').messages.push({{id:'consent',raw,sum:window.__mailRef.summarize(raw),flags:{{}},labels:[],added:1}});
          window.bento.loadDoc(JSON.stringify(d));return true;}})()"#,
        json!(raw)
    ))?;
    click(&mut page, ".mv-row")?;
    wait_frame(
        &browser,
        "document.body.innerText.includes('Reader fixture')",
    )?;
    pump(&mut page, 100)?;
    let requests = server
        .requests
        .lock()
        .map_err(|_| invalid("requests lock failed"))?
        .clone();
    check(
        &mut results,
        requests.is_empty(),
        format!(
            "neither remote pictures, tracking pixels nor CSS fetch before consent ({requests:?})"
        ),
    );

    page.evaluate("[...document.querySelectorAll('.mv-msg-side button')].at(-1)?.focus()")?;
    let mut entered = false;
    for _ in 0..6 {
        key(&mut page, "Tab", "Tab", 9)?;
        if page.evaluate("document.activeElement?.matches('iframe.m-frame')")? == true {
            entered = true;
            break;
        }
    }
    check(
        &mut results,
        entered,
        "Tab enters an opaque scriptless message",
    );
    key(&mut page, "PageDown", "PageDown", 34)?;
    pump(&mut page, 150)?;
    let scrolled = wait_frame(&browser, "document.scrollingElement.scrollTop > 100");
    check(
        &mut results,
        scrolled.is_ok(),
        format!("Page Down scrolls the actual message ({scrolled:?})"),
    );

    page.evaluate("new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)))")?;
    click_text(&mut page, "Load for this message")?;
    let until = Instant::now() + Duration::from_secs(5);
    loop {
        let count = server
            .requests
            .lock()
            .map_err(|_| invalid("requests lock failed"))?
            .len();
        if count >= 2 || Instant::now() >= until {
            break;
        }
        pump(&mut page, 25)?;
    }
    let mut requests = server
        .requests
        .lock()
        .map_err(|_| invalid("requests lock failed"))?
        .clone();
    requests.sort();
    check(
        &mut results,
        requests == ["/one.png", "/two.png"],
        format!("the user gesture requests only the two permitted images ({requests:?})"),
    );
    click(&mut page, ".mv-row")?;
    click(&mut page, ".mv-row")?;
    pump(&mut page, 100)?;
    let count = server
        .requests
        .lock()
        .map_err(|_| invalid("requests lock failed"))?
        .len();
    let errors = exceptions(&mut page);
    check(
        &mut results,
        count == 2,
        format!("reopening does not remember consent ({count} requests)"),
    );
    check(
        &mut results,
        errors.is_empty(),
        format!("no page errors ({errors:?})"),
    );
    page.command("Page.close", json!({}))?;

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let total = results.len();
    if machine {
        println!(
            "{}",
            json!({"command":"test-mail-reader-local-browser","passed":passed,"checks":total,"failures":total-passed})
        );
    }
    println!("\n{passed}/{total} checks passed");
    if passed != total {
        return Err(invalid(format!("{} checks failed", total - passed)));
    }
    Ok(())
}
