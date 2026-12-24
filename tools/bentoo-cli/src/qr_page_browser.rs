// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native counterpart of the QR page hostile-deck browser rig.
//! The page is assembled by the native QR builder and served from a bounded
//! Rust loopback HTTP server, driven over Chrome DevTools Protocol.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, Read, Write},
    net::{Shutdown, SocketAddr, TcpListener, TcpStream},
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    thread,
    time::{Duration, Instant},
};

const SOURCE: &str = "scripts/test-qr-page-browser.mjs";
const PIN: &str = "e49390041dd2de1c7f7bd0ea87a163dd70e18649ff9d6d0dcc03cbdc1abcd049";
const CSP: &str = "window.__rowCsp=[];document.addEventListener('securitypolicyviolation',e=>window.__rowCsp.push(e.violatedDirective))";
const MARK: &str = "window.__rowMark=1";
const R: &str = "http://example.invalid/";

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
    stop: Arc<AtomicBool>,
    worker: Option<thread::JoinHandle<()>>,
}
impl Server {
    fn new(html: Arc<String>) -> io::Result<Self> {
        let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))?;
        let addr = listener.local_addr()?;
        listener.set_nonblocking(true)?;
        let stop = Arc::new(AtomicBool::new(false));
        let (thread_stop, thread_html) = (stop.clone(), html);
        let worker = thread::spawn(move || {
            while !thread_stop.load(Ordering::Acquire) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let _ = respond(&mut stream, &thread_html);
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
fn respond(stream: &mut TcpStream, html: &str) -> io::Result<()> {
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
    let bytes = html.as_bytes();
    write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        bytes.len()
    )?;
    stream.write_all(bytes)?;
    stream.flush()?;
    stream.shutdown(Shutdown::Write)?;
    Ok(())
}

fn approve(root: &Path) -> io::Result<()> {
    let source = fs::read_to_string(root.join(SOURCE))?;
    let pin = format!(
        "{:x}",
        Sha256::digest(source.replace("\r\n", "\n").as_bytes())
    );
    if pin != PIN {
        return Err(invalid(
            "qr page original source changed; review its complete body before updating the pin",
        ));
    }
    Ok(())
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

fn move_to(page: &mut Page, x: f64, y: f64) -> io::Result<()> {
    page.command(
        "Input.dispatchMouseEvent",
        json!({"type":"mouseMoved","x":x,"y":y,"modifiers":0,"button":"none","buttons":0,"pointerType":"mouse"}),
    )?;
    Ok(())
}

fn one(el: Value, slide: Value) -> Value {
    let mut element = json!({"type":"text","x":96,"y":170,"w":800,"h":260,"html":"x"});
    if let (Some(map), Some(over)) = (element.as_object_mut(), el.as_object()) {
        for (key, value) in over {
            map.insert(key.clone(), value.clone());
        }
    }
    let mut s = slide;
    s["elements"] = json!([element]);
    json!({"slides":[s]})
}

fn frag(doc: &Value) -> io::Result<String> {
    let json = serde_json::to_string(doc).map_err(invalid)?;
    crate::qr_page::compress_document(&json)
}

pub fn handles(command: &str) -> bool {
    command == "test-qr-page-browser"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(invalid(format!("unexpected argument: {other}"))),
        }
    }
    approve(root)?;
    let (html, _) = crate::qr_page::generate(root)?;
    let server = Server::new(Arc::new(html))?;
    let origin = format!("http://{}/", server.addr);
    let base = format!("{origin}q/");
    let browser = Browser::launch_with_proxy(&server.addr)?;
    let mut results = vec![];

    let open = |hash: &str| -> io::Result<Page> {
        let mut page = browser.page()?;
        page.set_accept_dialogs(true);
        page.command("Page.enable", json!({}))?;
        page.command("Runtime.enable", json!({}))?;
        page.command(
            "Emulation.setDeviceMetricsOverride",
            json!({"width":1280,"height":720,"deviceScaleFactor":1,"mobile":false}),
        )?;
        page.command(
            "Page.addScriptToEvaluateOnNewDocument",
            json!({"source":CSP}),
        )?;
        page.allow_http_prefix(&origin)?;
        page.command("Page.navigate", json!({"url":format!("{base}{hash}")}))?;
        Ok(page)
    };
    let remote_of = |page: &mut Page| -> Vec<String> {
        page.take_events()
            .into_iter()
            .filter(|event| event["method"] == "Fetch.requestPaused")
            .filter_map(|event| event["params"]["request"]["url"].as_str().map(String::from))
            .filter(|u| {
                (u.starts_with("http://") || u.starts_with("https://"))
                    && !u.starts_with(&base)
                    && *u != format!("http://{}/favicon.ico", server.addr)
            })
            .collect()
    };

    // control: the built-in deck plays
    {
        let mut page = open("")?;
        page.wait("!!document.querySelector('#play')")?;
        click(&mut page, "#play")?;
        pump(&mut page, 800)?;
        check(
            &mut results,
            page.evaluate("document.querySelector('#stage').textContent.includes('You scanned')")?
                == true,
            "the built-in deck plays (control)",
        );
        page.command("Page.close", json!({}))?;
    }
    // control: formatting survives
    {
        let hash = frag(&one(
            json!({"html":"<b>bold</b> and <i>italic</i><br>two"}),
            json!({}),
        ))?;
        let mut page = open(&format!("#{hash}"))?;
        pump(&mut page, 1200)?;
        let got = page.evaluate("({b:!!document.querySelector('#stage b'),i:!!document.querySelector('#stage i'),br:!!document.querySelector('#stage br'),text:document.querySelector('#stage').textContent})")?;
        check(
            &mut results,
            got["b"] == true
                && got["i"] == true
                && got["br"] == true
                && got["text"]
                    .as_str()
                    .unwrap_or("")
                    .contains("bold and italictwo"),
            "a text box keeps bold, italic and a line break (control)",
        );
        let csp = page.evaluate("window.__rowCsp")?;
        check(
            &mut results,
            csp.as_array().is_some_and(Vec::is_empty),
            format!("the page's own script runs under its policy ({csp})"),
        );
        page.command("Page.close", json!({}))?;
    }
    let rows: Vec<(&str, Value)> = vec![
        (
            "an image with an error handler",
            one(
                json!({"html":format!("<img src=x onerror=\"{MARK}\">")}),
                json!({}),
            ),
        ),
        (
            "an svg with a load handler",
            one(
                json!({"html":format!("<svg onload=\"{MARK}\"></svg>")}),
                json!({}),
            ),
        ),
        (
            "a frame",
            one(
                json!({"html":"<iframe srcdoc=\"<script>parent.__rowMark=1<\\/script>\"></iframe>"}),
                json!({}),
            ),
        ),
        (
            "a bold tag with a handler",
            one(
                json!({"html":format!("<b onmouseover=\"{MARK}\" style=\"background:url({R}b.png)\">hover</b>")}),
                json!({}),
            ),
        ),
        (
            "a script element",
            one(
                json!({"html":format!("<script>{MARK}<\\/script>")}),
                json!({}),
            ),
        ),
        (
            "a position that adds a declaration",
            one(
                json!({"x":format!("1px;background:url({R}x.png);y:"),"html":"pos"}),
                json!({}),
            ),
        ),
        (
            "a slide background that loads",
            one(
                json!({"html":"bg"}),
                json!({"background":format!("url({R}bg.png)")}),
            ),
        ),
    ];
    for (what, doc) in rows {
        let hash = frag(&doc)?;
        let mut page = open(&format!("#{hash}"))?;
        pump(&mut page, 1200)?;
        let box_point = page.evaluate("(()=>{const r=document.querySelector('#stage .el')?.getBoundingClientRect();return r?{x:r.x+r.width/2,y:r.y+r.height/2}:null})()")?;
        if let (Some(x), Some(y)) = (box_point["x"].as_f64(), box_point["y"].as_f64()) {
            move_to(&mut page, x, y)?;
            pump(&mut page, 200)?;
        }
        let got = page.evaluate(r#"(()=>({
          mark:window.__rowMark===1,
          foreign:[...document.querySelectorAll('#stage .el *')].filter(e=>!['B','STRONG','I','EM','U','S','CODE','BR','SPAN','SUB','SUP'].includes(e.tagName)||e.attributes.length).map(e=>e.tagName),
          drawn:!!document.querySelector('#stage .el')}))()"#)?;
        let remote = remote_of(&mut page);
        check(
            &mut results,
            got["drawn"] == true,
            format!("{what}: the slide is drawn"),
        );
        check(
            &mut results,
            got["mark"] != true,
            format!("{what}: nothing ran"),
        );
        check(
            &mut results,
            got["foreign"] == json!([]),
            format!(
                "{what}: no other element or attribute reached the page ({})",
                got["foreign"]
            ),
        );
        check(
            &mut results,
            remote.is_empty(),
            format!("{what}: nothing was fetched ({}: {remote:?})", remote.len()),
        );
        page.command("Page.close", json!({}))?;
    }

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let total = results.len();
    if machine {
        println!(
            "{}",
            json!({"command":"test-qr-page-browser","passed":passed,"checks":total,"failures":total-passed})
        );
    }
    println!("\n{passed}/{total} checks passed");
    if passed != total {
        return Err(invalid(format!("{} checks failed", total - passed)));
    }
    Ok(())
}
