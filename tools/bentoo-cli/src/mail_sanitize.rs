// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native counterpart of bento/mail's standalone HTML sanitizer browser rig.
//! The pinned `mail/src/sanitize.ts` is type-erased in Rust and injected as the
//! ONLY layer on plain unsandboxed pages served by a loopback Rust lab server;
//! real Chrome loads and script execution prove what survives.
use crate::browser::{Browser, Page};
use regex::Regex;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    net::{Shutdown, SocketAddr, TcpListener, TcpStream},
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    thread,
    time::Duration,
};

const SOURCE: &str = "scripts/test-mail-sanitize-browser.mjs";
const PIN: &str = "afefde1d10eb2a283872115f719685f95b5f15d86950aa3dfdb655d3420dd780";
const SANITIZE: &str = "mail/src/sanitize.ts";
const SANITIZE_PIN: &str = "df482ce7c1a68345db2295c6e60b3984c44c7c15b875a40ef72f136a8fa9e181";
const E: &str = "https://evil.example";
const PWN: &str = "window.PWNED=1";
const CONTROLS: [&str; 3] = ["script", "image error handler", "link stylesheet"];
const INERT: [&str; 6] = [
    "url( rebuilt when < is deleted",
    "@import rebuilt when @import is deleted",
    "url( rebuilt when a comment is deleted",
    "inline comment in the name",
    "src()",
    "inline src()",
];

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}
fn pin(source: &str) -> String {
    format!(
        "{:x}",
        Sha256::digest(source.replace("\r\n", "\n").as_bytes())
    )
}
fn check(results: &mut Vec<(bool, String)>, condition: bool, message: impl Into<String>) {
    let message = message.into();
    println!("  {}    {}", if condition { "ok" } else { "FAIL" }, message);
    results.push((condition, message));
}

struct Lab {
    addr: SocketAddr,
    body: Arc<Mutex<String>>,
    stop: Arc<AtomicBool>,
    worker: Option<thread::JoinHandle<()>>,
}
impl Lab {
    fn new(body: String) -> io::Result<Self> {
        let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))?;
        let addr = listener.local_addr()?;
        listener.set_nonblocking(true)?;
        let body = Arc::new(Mutex::new(body));
        let stop = Arc::new(AtomicBool::new(false));
        let (thread_body, thread_stop) = (body.clone(), stop.clone());
        let worker = thread::spawn(move || {
            while !thread_stop.load(Ordering::Acquire) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let _ = respond(&mut stream, &thread_body);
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
            body,
            stop,
            worker: Some(worker),
        })
    }
    fn set(&self, body: String) -> io::Result<()> {
        *self
            .body
            .lock()
            .map_err(|_| invalid("lab body lock failed"))? = body;
        Ok(())
    }
    fn origin(&self) -> String {
        format!("http://{}/", self.addr)
    }
}
impl Drop for Lab {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
fn respond(stream: &mut TcpStream, body: &Mutex<String>) -> io::Result<()> {
    use io::{Read, Write};
    stream.set_read_timeout(Some(Duration::from_millis(200)))?;
    stream.set_write_timeout(Some(Duration::from_secs(3)))?;
    let mut buffer = [0; 1024];
    let n = stream.read(&mut buffer)?;
    if n == 0 {
        return Ok(());
    }
    let html = body
        .lock()
        .map_err(|_| invalid("lab body lock failed"))?
        .clone();
    let response = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{html}",
        html.len()
    );
    stream.write_all(response.as_bytes())?;
    let _ = stream.shutdown(Shutdown::Write);
    Ok(())
}

fn oracle(root: &Path) -> io::Result<String> {
    let source = fs::read_to_string(root.join(SANITIZE))?;
    if pin(&source) != SANITIZE_PIN {
        return Err(invalid(
            "mail sanitize oracle changed; review its body before updating the pin",
        ));
    }
    let imports =
        Regex::new(r##"(?m)^import\b[\s\S]*?from\s*['"][^'"]+['"];?\s*"##).map_err(invalid)?;
    let stripped = crate::webext_id::strip::erase(&source, SANITIZE)?;
    let cleaned = imports
        .replace_all(&stripped, "")
        .lines()
        .filter(|line| !line.starts_with("export type ") && !line.starts_with("export {"))
        .map(|line| line.replacen("export ", "", 1))
        .collect::<Vec<_>>()
        .join("\n");
    Ok(format!(
        "(()=>{{{cleaned}\nwindow.S={{sanitizeHtml,safeSheet,safeHref,inspectLink}}}})();"
    ))
}

fn body(css: &str) -> String {
    format!("<style>{css}</style><p class=\"keep\">kept text</p>")
}
fn active_rows() -> Vec<(&'static str, String)> {
    vec![
        ("script", format!("<script>{PWN}</script>")),
        (
            "image error handler",
            format!("<img src=\"data:image/png;base64,AAAA\" onerror=\"{PWN}\">"),
        ),
        (
            "svg",
            format!("<svg onload=\"{PWN}\"><script>{PWN}</script></svg>"),
        ),
        (
            "svg breakout",
            format!("<svg><style><img src=x onerror=\"{PWN}\"></style></svg>"),
        ),
        (
            "math breakout",
            format!("<math><mtext><table><mglyph><style><!--</style><img title=\"--&gt;&lt;img src=1 onerror={PWN}&gt;\">"),
        ),
        (
            "noscript breakout",
            format!("<noscript><p title=\"</noscript><img src=x onerror={PWN}>\"></noscript>"),
        ),
        (
            "template",
            format!("<template><script>{PWN}</script></template><img src=x onerror=\"{PWN}\">"),
        ),
        (
            "style breakout",
            format!("<style>a{{content:\"</sty\"}}</style><style>a[x=\"\\3c/style><img src=x onerror={PWN}>\"]{{color:red}}</style>"),
        ),
        (
            "iframe srcdoc",
            "<iframe srcdoc=\"<script>parent.PWNED=1</script>\"></iframe>".to_string(),
        ),
        (
            "link stylesheet",
            format!("<link rel=\"stylesheet\" href=\"{E}/l.css\">"),
        ),
        (
            "object and embed",
            format!("<object data=\"{E}/o\"></object><embed src=\"{E}/e\">"),
        ),
        (
            "media and picture",
            format!("<video src=\"{E}/v\" poster=\"{E}/p\"></video><picture><source srcset=\"{E}/s\"><img src=\"{E}/i\"></picture>"),
        ),
        (
            "srcset and lowsrc",
            format!("<img srcset=\"{E}/s1 1x\" lowsrc=\"{E}/s2\">"),
        ),
        (
            "background attributes",
            format!("<table background=\"{E}/t\"><tr><td background=\"{E}/td\">x</td></tr></table>"),
        ),
        (
            "input image",
            format!("<input type=\"image\" src=\"{E}/in\">"),
        ),
        (
            "protocol-relative image",
            "<img src=\"//evil.example/pr\">".to_string(),
        ),
    ]
}
fn style_rows() -> Vec<(&'static str, String)> {
    vec![
        ("plain url()", body(&format!("body{{background:url({E}/a)}}"))),
        (
            "url( rebuilt when < is deleted",
            body(&format!("body{{background:ur<l({E}/b)}}")),
        ),
        (
            "@import rebuilt when @import is deleted",
            body(&format!("@im@import;port \"{E}/c\";")),
        ),
        ("plain @import", body(&format!("@import \"{E}/d\";"))),
        (
            "url( rebuilt when a comment is deleted",
            body(&format!("body{{background:u/**/rl({E}/e)}}")),
        ),
        (
            "unclosed url( at the end",
            body(&format!("body{{background:url({E}/f")),
        ),
        (
            "escaped url(",
            body(&format!("body{{background:\\75rl({E}/g)}}")),
        ),
        (
            "image-set with a string",
            body(&format!("body{{background:image-set(\"{E}/h\" 1x)}}")),
        ),
        (
            "-webkit-image-set",
            body(&format!("body{{background:-webkit-image-set(url(\"{E}/i\") 1x)}}")),
        ),
        (
            "custom property",
            body(&format!("body{{--u:url({E}/j);background:var(--u)}}")),
        ),
        (
            "inside @media",
            body(&format!("@media all{{body{{background:url({E}/k)}}}}")),
        ),
        (
            "inside @supports",
            body(&format!("@supports (color:red){{body{{background:url({E}/l)}}}}")),
        ),
        (
            "nested rule",
            body(&format!("body{{& p{{background:url({E}/m)}}}}")),
        ),
        (
            "@font-face",
            body(&format!("@font-face{{font-family:F;src:url({E}/n)}}p{{font-family:F}}")),
        ),
        (
            "content, list and cursor",
            body(&format!("p:before{{content:url({E}/o)}}li{{list-style:url({E}/p)}}p{{border-image:url({E}/q) 1}}")),
        ),
        (
            "inline url()",
            format!("<p style=\"background:url({E}/r)\">kept text</p>"),
        ),
        (
            "inline escape",
            format!("<p style=\"background:\\75 rl({E}/s)\">kept text</p>"),
        ),
        (
            "inline image-set",
            format!("<p style=\"background:image-set('{E}/t' 1x)\">kept text</p>"),
        ),
        (
            "inline comment",
            format!("<p style=\"background:/**/url({E}/u)\">kept text</p>"),
        ),
        (
            "inline unclosed url(",
            format!("<p style=\"color:red;background:url({E}/v\">kept text</p>"),
        ),
        (
            "-webkit-image-set with a bare string",
            body(&format!("body{{background:-webkit-image-set(\"{E}/w\" 1x)}}")),
        ),
        ("src()", body(&format!("body{{background:src(\"{E}/x\")}}"))),
        (
            "escaped url( with a space",
            body(&format!("body{{background:\\75 rl({E}/y)}}")),
        ),
        (
            "custom property on another element",
            body(&format!(":root{{--v:url({E}/z)}}p{{background:var(--v)}}")),
        ),
        (
            "a quoted ; before url(",
            body(&format!("p{{font-family:\"a;b\";background:url({E}/aa)}}")),
        ),
        (
            "a quoted } before url(",
            body(&format!("p{{font-family:\"a}}b\";background:url({E}/ab)}}")),
        ),
        (
            "inline escape, no space",
            format!("<p style=\"background:\\75rl({E}/ac)\">kept text</p>"),
        ),
        (
            "inline comment in the name",
            format!("<p style=\"background:u/**/rl({E}/ad)\">kept text</p>"),
        ),
        (
            "inline -webkit-image-set with a bare string",
            format!("<p style=\"background:-webkit-image-set('{E}/ae' 1x)\">kept text</p>"),
        ),
        (
            "inline src()",
            format!("<p style=\"background:src('{E}/af')\">kept text</p>"),
        ),
        (
            "inline custom property",
            format!("<p style=\"--w:url({E}/ag);background:var(--w)\">kept text</p>"),
        ),
        (
            "inline quoted ; before url(",
            format!("<p style=\"font-family:'a;b';background:url({E}/ah)\">kept text</p>"),
        ),
        (
            "inline property name with a comment",
            format!("<p style=\"back/**/ground:red;/**/background:url({E}/ai)\">kept text</p>"),
        ),
    ]
}

#[derive(Debug, Default)]
struct Shown {
    pwned: bool,
    active: i64,
    handlers: i64,
    text: String,
    keep: String,
    requests: Vec<String>,
}
const STATE_JS: &str = r#"({
  pwned: typeof window.PWNED !== 'undefined',
  active: document.querySelectorAll('body script,body svg,body math,body iframe,body object,body embed,body link,body meta,body base,body form,body input,body video,body template').length,
  handlers: Array.from(document.querySelectorAll('body *')).filter(e=>Array.from(e.attributes).some(a=>/^on/i.test(a.name))).length,
  text: document.body.textContent,
  keep: document.querySelector('.keep') ? getComputedStyle(document.querySelector('.keep')).color : ''
})"#;

struct Rig {
    lab: Lab,
    page: Page,
    seq: u64,
}
impl Rig {
    fn show(&mut self, html: &str) -> io::Result<Shown> {
        self.seq += 1;
        let seq = self.seq;
        self.lab.set(format!(
            "<!doctype html><meta charset=\"utf-8\"><meta name=\"rig-seq\" content=\"{seq}\"><body>{html}</body>"
        ))?;
        self.page.take_events();
        let url = format!("{}?n={seq}", self.lab.origin());
        self.page.command("Page.navigate", json!({"url":url}))?;
        self.page.wait(&format!(
            "document.readyState === 'complete' && document.querySelector('meta[name=rig-seq]')?.content === '{seq}'"
        ))?;
        self.page.evaluate("new Promise(r=>setTimeout(r,120))")?;
        let value = self.page.evaluate(STATE_JS)?;
        let mut requests = vec![];
        for event in self.page.take_events() {
            if event["method"] == "Fetch.requestPaused" {
                if let Some(url) = event["params"]["request"]["url"].as_str() {
                    if !url.ends_with("/favicon.ico") && !url.starts_with(&self.lab.origin()) {
                        requests.push(url.to_string());
                    }
                }
            }
        }
        Ok(Shown {
            pwned: value["pwned"].as_bool().unwrap_or(false),
            active: value["active"].as_i64().unwrap_or(-1),
            handlers: value["handlers"].as_i64().unwrap_or(-1),
            text: value["text"].as_str().unwrap_or("").to_string(),
            keep: value["keep"].as_str().unwrap_or("").to_string(),
            requests,
        })
    }
    fn clean(&mut self, expression: &str) -> io::Result<Value> {
        self.page
            .evaluate(&format!("window.S.sanitizeHtml({expression})"))
    }
    fn clean_html(&mut self, html: &str, remote: bool) -> io::Result<Value> {
        self.clean(&format!(
            "{}, {{remote:{remote}}}",
            json!(format!("{html}<p>after</p>"))
        ))
    }
}

pub fn handles(command: &str) -> bool {
    command == "test-mail-sanitize-browser"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(invalid(format!("unexpected argument: {other}"))),
        }
    }
    let source = fs::read_to_string(root.join(SOURCE))?;
    if pin(&source) != PIN {
        return Err(invalid(
            "mail sanitize rig changed; review its body before updating the pin",
        ));
    }
    let oracle = oracle(root)?;
    let lab = Lab::new("<!doctype html><title>lab</title>".to_string())?;
    let origin = lab.origin();
    let browser = Browser::launch()?;
    let mut results = vec![];
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command(
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source":oracle}),
    )?;
    page.allow_http_prefix(&origin)?;
    page.command("Page.navigate", json!({"url":origin}))?;
    page.wait("!!window.S && typeof window.S.sanitizeHtml === 'function'")?;
    let mut rig = Rig { lab, page, seq: 0 };

    let active = active_rows();
    let styles = style_rows();

    println!("\n=== controls: unsanitized, the rig sees both failures (chrome) ===");
    for name in CONTROLS {
        let html = &active.iter().find(|(n, _)| *n == name).unwrap().1;
        let r = rig.show(html)?;
        check(
            &mut results,
            r.pwned || !r.requests.is_empty(),
            format!(
                "unsanitized \"{name}\" runs or reaches the network (pwned {}, requests {:?})",
                r.pwned, r.requests
            ),
        );
    }
    for (name, html) in &styles {
        let r = rig.show(html)?;
        let inert = INERT.contains(name);
        check(
            &mut results,
            if inert {
                r.requests.is_empty()
            } else {
                !r.requests.is_empty()
            },
            if inert {
                format!(
                    "unsanitized \"{name}\" is inert, as listed ({:?})",
                    r.requests
                )
            } else {
                format!("unsanitized \"{name}\" reaches the network")
            },
        );
    }

    println!("\n=== active content ===");
    for (name, html) in &active {
        let out = rig.clean_html(html, false)?;
        let r = rig.show(out["html"].as_str().unwrap_or(""))?;
        check(
            &mut results,
            !r.pwned && r.requests.is_empty() && r.active == 0 && r.handlers == 0,
            format!(
                "{name}: nothing ran, loaded or is left ({}, {:?}, {}, {})",
                r.pwned, r.requests, r.active, r.handlers
            ),
        );
    }

    println!("\n=== styles never load, remote images off or on ===");
    for (name, html) in &styles {
        for remote in [false, true] {
            let out = rig.clean(&format!("{}, {{remote:{remote}}}", json!(html)))?;
            let r = rig.show(out["html"].as_str().unwrap_or(""))?;
            check(
                &mut results,
                r.requests.is_empty() && !r.pwned && r.text.contains("kept text"),
                format!(
                    "{name}, remote {}: no request ({:?})",
                    if remote { "on" } else { "off" },
                    r.requests
                ),
            );
        }
    }
    let ordinary = body(".keep{color:rgb(1, 2, 3)!important}@media all{.keep{font-weight:700}}");
    let kept_html = rig.clean(&format!("{}, {{remote:false}}", json!(ordinary)))?;
    let kept = rig.show(kept_html["html"].as_str().unwrap_or(""))?;
    check(
        &mut results,
        kept.keep == "rgb(1, 2, 3)",
        format!("an ordinary rule still applies ({})", kept.keep),
    );
    let inline = rig.clean_html(
        "<p style=\"color:red;background:linear-gradient(red,blue);width:calc((1px + 2px)*2);position:fixed\">x</p>",
        false,
    )?;
    let inline_html = inline["html"].as_str().unwrap_or("");
    let inline_re = Regex::new(r"linear-gradient\(red, ?blue\)").map_err(invalid)?;
    let fixed_re = Regex::new(r#"[;"]position:"#).map_err(invalid)?;
    check(
        &mut results,
        inline_html.contains("color:red")
            && inline_re.is_match(inline_html)
            && inline_html.contains("calc(")
            && !fixed_re.is_match(inline_html),
        format!("ordinary inline styles survive and position:fixed does not ({inline_html})"),
    );

    println!("\n=== images ===");
    let images = format!(
        "<img src=\"{E}/photo.png\" width=\"300\" height=\"80\"><img src=\"{E}/pixel.gif\" width=\"1\" height=\"1\">"
    );
    let off = rig.clean_html(&images, false)?;
    let off_shown = rig.show(off["html"].as_str().unwrap_or(""))?;
    check(
        &mut results,
        off["blocked"] == 1 && off["trackers"] == 1 && off_shown.requests.is_empty(),
        format!(
            "remote off: one image blocked, one tracker removed, no request ({}, {}, {:?})",
            off["blocked"], off["trackers"], off_shown.requests
        ),
    );
    let on_html = rig.clean_html(&images, true)?;
    let on = rig.show(on_html["html"].as_str().unwrap_or(""))?;
    check(
        &mut results,
        on.requests == vec![format!("{E}/photo.png")],
        format!(
            "remote on: only the ordinary image is requested ({:?})",
            on.requests
        ),
    );

    println!("\n=== cid images: the callback is not trusted ===");
    let png = rig
        .page
        .evaluate("(()=>{const c=document.createElement('canvas');c.width=c.height=8;return c.toDataURL('image/png')})()")?
        .as_str()
        .unwrap_or("")
        .to_string();
    let src_re = Regex::new(r"\ssrc=").map_err(invalid)?;
    for answer in [
        format!("{E}/cid.png"),
        "http://evil.example/cid.png".to_string(),
        "//evil.example/cid.png".to_string(),
        "data:image/svg+xml;base64,AAAA".to_string(),
        "blob:http://rig.example/x".to_string(),
    ] {
        for remote in [false, true] {
            let expression = format!(
                "\"<img src=\\\"cid:x\\\" width=\\\"1\\\" height=\\\"1\\\"><img src=\\\"cid:y\\\" width=\\\"40\\\" height=\\\"40\\\">\", {{remote:{remote}, cid:()=>{}}}",
                json!(answer)
            );
            let out = rig.clean(&expression)?;
            let html = out["html"].as_str().unwrap_or("");
            let r = rig.show(html)?;
            check(
                &mut results,
                r.requests.is_empty() && !src_re.is_match(html),
                format!(
                    "cid answered with {}, remote {}: no src, no request ({:?})",
                    &answer[..answer.len().min(30)],
                    if remote { "on" } else { "off" },
                    r.requests
                ),
            );
        }
    }
    let good = rig.clean(&format!(
        "\"<img src=\\\"cid:x\\\" width=\\\"1\\\" height=\\\"1\\\"><img src=\\\"cid:y\\\" width=\\\"40\\\" height=\\\"40\\\">\", {{remote:false, cid:()=>{}}}",
        json!(png)
    ))?;
    let shown = rig.show(good["html"].as_str().unwrap_or(""))?;
    let widths = rig
        .page
        .evaluate("Array.from(document.images).map(i=>(i.complete?i.naturalWidth:0))")?;
    check(
        &mut results,
        shown.requests.is_empty() && widths == json!([8, 8]),
        format!("control: a data: image from the callback is decoded and shown ({widths})"),
    );

    println!("\n=== links ===");
    let links = rig.page.evaluate(
        r#"(()=>{const S=window.S;return {
          href:['javascript:alert(1)',' java\nscript:alert(1)','data:text/html,x','file:///etc/passwd','/relative','https://a.example/x','mailto:a@b.example'].map(S.safeHref),
          lie:S.inspectLink('https://evil.example/login','www.mybank.example'),
          sub:S.inspectLink('https://mybank.example.evil.example/','mybank.example').warn.length,
          same:S.inspectLink('https://www.mybank.example/','mybank.example').warn.length,
          at:S.inspectLink('https://mybank.example@evil.example/','click').warn.length,
          puny:S.inspectLink('https://xn--e1awd7f.example/','click'),
          dead:S.inspectLink('javascript:alert(1)','click')
        }})()"#,
    )?;
    check(
        &mut results,
        links["href"]
            == json!([
                "",
                "",
                "",
                "",
                "",
                "https://a.example/x",
                "mailto:a@b.example"
            ]),
        format!(
            "only absolute http, https and mailto links survive ({})",
            links["href"]
        ),
    );
    check(
        &mut results,
        links["lie"]["host"] == "evil.example"
            && links["lie"]["warn"].as_array().is_some_and(|w| w.len() == 1)
            && links["sub"] == 1
            && links["same"] == 0,
        "a link whose text names another site is flagged, a lookalike subdomain too, and the real site is not",
    );
    check(
        &mut results,
        links["at"] == 1
            && links["puny"]["warn"]
                .as_array()
                .is_some_and(|w| w.len() == 1)
            && links["puny"]["shown"] != links["puny"]["host"],
        format!(
            "a name before @ and a non-Latin host are flagged, the host shown decoded ({})",
            links["puny"]["shown"]
        ),
    );
    check(
        &mut results,
        links["dead"]["url"] == ""
            && links["dead"]["warn"]
                .as_array()
                .is_some_and(|w| w.len() == 1),
        "a javascript: link has no destination to open",
    );
    check(
        &mut results,
        rig.page
            .evaluate("window.__nativeBlockedWebSockets.length")?
            == 0,
        "no WebSocket was opened",
    );

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    println!("\n{passed}/{} checks passed", results.len());
    if machine {
        println!(
            "{}",
            json!({"command":"test-mail-sanitize-browser","passed":passed,"checks":results.len(),"failures":results.len()-passed})
        );
    }
    if passed != results.len() {
        return Err(invalid("mail sanitize browser checks failed"));
    }
    Ok(())
}
