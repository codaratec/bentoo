// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native counterpart of bento/mail's outgoing-token browser rig. The original
//! wrapper is pinned; the real mail main.ts is bundled with the native esbuild
//! around a grants test hook, served from a local one-page server, and every
//! way out is driven over CDP with real downloads and a fake file picker.
use crate::browser::{Browser, Page};
use crate::sealed_boot::{self, Scratch};
use base64::{engine::general_purpose::STANDARD, Engine};
use regex::Regex;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    io::{Read as _, Write as _},
    net::TcpListener,
    path::{Path, PathBuf},
    process::Command,
    thread,
    time::Duration,
};

const SOURCE: &str = "scripts/test-mail-outgoing-browser.mjs";
const PIN: &str = "8ea8c0546004b533da1a413f8dda865d9cee314542dd9089e58b07ce5b92af77";
const ENTRY: &str = "__outgoing_entry.ts";

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}

fn approve(root: &Path) -> io::Result<()> {
    let source = fs::read_to_string(root.join(SOURCE))?;
    let pin = format!(
        "{:x}",
        Sha256::digest(source.replace("\r\n", "\n").as_bytes())
    );
    if pin != PIN {
        return Err(invalid(
            "mail outgoing original source changed; review its complete body before updating the pin",
        ));
    }
    Ok(())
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

fn h(heading: &str) {
    println!("\n=== {heading} ===");
}

/// The test bundle entry: the real app plus a hook on the same grants module.
/// The hook is not in the shipped app. The file lives only for the esbuild
/// call and is removed on drop.
struct EntryGuard {
    path: PathBuf,
}

impl EntryGuard {
    fn write(root: &Path) -> io::Result<Self> {
        let path = root.join("mail/src").join(ENTRY);
        fs::write(
            &path,
            "import './main.ts'; import * as grants from './grants.ts'; window.__grants = grants\n",
        )?;
        Ok(Self { path })
    }
}

impl Drop for EntryGuard {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

/// The fake file picker the original registers per page. With `fake` false the
/// Save falls through to the download path.
const PICKER_STUB: &str = r#"(()=>{
  window.__picks = 0; window.__written = []
  delete window.showSaveFilePicker; delete Window.prototype.showSaveFilePicker
  if (!__FAKE__) return
  let disk = ''
  window.showSaveFilePicker = async () => {
    window.__picks++
    if (window.__onPick) await window.__onPick()
    return {
      kind: 'file', name: 'saved.bento.html',
      queryPermission: async () => 'granted', requestPermission: async () => 'granted', isSameEntry: async () => true,
      getFile: async () => new File([disk], 'saved.bento.html', { lastModified: window.__written.length }),
      createWritable: async () => {
        let buf = ''
        const take = async (d) => { const v = d && typeof d === 'object' && 'data' in d ? d.data : d; buf += typeof v === 'string' ? v : await new Blob([v]).text() }
        return { write: take, truncate: async () => {}, seek: async () => {}, abort: async () => {}, close: async () => { disk = buf; window.__written.push(buf) } }
      },
    }
  }
})()"#;

const CONSOLE_WRAP: &str = r#"(()=>{
  const logs = window.__nativeConsoleLogs = []
  for (const m of ['log','info','warn','error','debug']) {
    const orig = console[m]
    console[m] = function (...a) {
      try { logs.push(a.map((x) => typeof x === 'string' ? x : JSON.stringify(x)).join(' ')) } catch {}
      orig.apply(console, a)
    }
  }
  return true
})()"#;

struct Saved {
    name: String,
    content: String,
}

struct State {
    page: Page,
    dir: PathBuf,
    downloads: Vec<Saved>,
}

/// Every download this page has produced so far, oldest name first.
fn collect_downloads(state: &mut State) {
    let Ok(entries) = fs::read_dir(&state.dir) else { return };
    let mut names: Vec<String> = entries
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    for name in names {
        if state.downloads.iter().any(|saved| saved.name == name) {
            continue;
        }
        if name.ends_with(".crdownload") {
            continue;
        }
        if let Ok(bytes) = fs::read(state.dir.join(&name)) {
            state.downloads.push(Saved {
                name,
                content: String::from_utf8_lossy(&bytes).into_owned(),
            });
        }
    }
}

/// Wait for one more stable download than the page has recorded, and return it.
fn wait_download(state: &mut State, secs: u64) -> io::Result<Saved> {
    let before = state.downloads.len();
    let until = std::time::Instant::now() + Duration::from_secs(secs);
    loop {
        collect_downloads(state);
        if state.downloads.len() > before {
            return Ok(Saved {
                name: state.downloads[before].name.clone(),
                content: state.downloads[before].content.clone(),
            });
        }
        if std::time::Instant::now() >= until {
            return Err(invalid("no download appeared"));
        }
        thread::sleep(Duration::from_millis(100));
    }
}

/// Page exceptions and every request to an origin that is not the rig's own
/// server.
fn drain(page: &mut Page, errors: &mut Vec<String>, strays: &mut Vec<String>, base: &str) {
    for event in page.take_events() {
        match event["method"].as_str().unwrap_or("") {
            "Runtime.exceptionThrown" => {
                let details = &event["params"]["exceptionDetails"];
                errors.push(
                    details["exception"]["description"]
                        .as_str()
                        .or_else(|| details["text"].as_str())
                        .unwrap_or("exception")
                        .to_string(),
                );
            }
            "Network.requestWillBeSent" => {
                if let Some(url) = event["params"]["request"]["url"].as_str() {
                    if (url.starts_with("http://") || url.starts_with("https://"))
                        && !url.starts_with(base)
                    {
                        strays.push(url.to_string());
                    }
                }
            }
            _ => {}
        }
    }
    if let Ok(sockets) = page.evaluate(
        "(()=>{const s=window.__nativeBlockedWebSockets||[];window.__nativeBlockedWebSockets=[];return s})()",
    ) {
        if let Some(items) = sockets.as_array() {
            strays.extend(items.iter().filter_map(|item| item.as_str().map(str::to_string)));
        }
    }
}

/// A fresh app. `fake`: a fake file picker that records what is written.
fn start(
    browser: &Browser,
    base: &str,
    page_html: &str,
    scratch: &Path,
    fake: bool,
    name: &str,
) -> io::Result<State> {
    let dir = scratch.join(format!("dl-{name}"));
    fs::create_dir_all(&dir)?;
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Page.bringToFront", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command("Network.enable", json!({}))?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1440,"height":1000,"deviceScaleFactor":1,"mobile":false}),
    )?;
    page.set_mock_routes(vec![(
        base.to_string(),
        200,
        "text/html; charset=utf-8".to_string(),
        page_html.as_bytes().to_vec(),
    )])?;
    page.command(
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source": PICKER_STUB.replace("__FAKE__", if fake { "true" } else { "false" })}),
    )?;
    page.command(
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source": CONSOLE_WRAP}),
    )?;
    page.set_auto_dismiss_dialogs(true);
    page.command(
        "Browser.setDownloadBehavior",
        json!({"behavior":"allow","downloadPath":dir}),
    )?;
    page.command("Page.navigate", json!({"url": base}))?;
    if !sealed_boot::wait_until(
        &mut page,
        "!!window.bento?.doc && !!window.__grants",
        15_000,
    )? {
        return Err(invalid("the outgoing page never booted with the grants hook"));
    }
    Ok(State {
        page,
        dir,
        downloads: vec![],
    })
}

fn hold(page: &mut Page, token: &str) -> io::Result<()> {
    page.evaluate(&format!(
        "(async()=>{{window.__g=new window.__grants.Grants('doc-x',window.__grants.memoryBackend());await window.__g.put('acc-1',{{token:{token},kind:'bearer',obtained:1}});return true}})()",
        token = json!(token)
    ))?;
    Ok(())
}

fn plant(page: &mut Page, token: &str, where_: &str) -> io::Result<()> {
    // The token carries a backslash, so it is interpolated as a JSON string
    // literal, never through a template literal (whose invalid escapes are a
    // SyntaxError).
    let t = json!(token);
    let body = match where_ {
        "title" => format!("d.title = 'About ' + {t}"),
        "field name" => format!("d['x-' + {t}] = 1"),
        "event" => format!("d.calendars[0].events[0].notes = 'notes ' + {t}"),
        _ => format!(
            "d.accounts.push({{id:'acc-file',kind:'jmap',name:'Planted account',token:{t},deep:{{refreshToken:{t}}}}})"
        ),
    };
    page.evaluate(&format!(
        "(()=>{{window.bento.store.commit((d)=>{{{body}}},'plant');return true}})()"
    ))?;
    Ok(())
}

fn shown(page: &mut Page) -> io::Result<Value> {
    page.evaluate(
        "(()=>{return {text:document.querySelector('.m-alert-text')?.textContent ?? '',up:!document.querySelector('.m-alert')?.hidden,dirty:window.bento.store.dirty,page:document.body.textContent}})()",
    )
}

fn settle() {
    sealed_boot::sleep_ms(300);
}

/// A download that the rig does not wait for explicitly: poll briefly, and
/// report 0 when nothing lands (the refusal rows are judged on that zero).
fn count_made(state: &mut State, n: usize, secs: u64) -> i64 {
    let until = std::time::Instant::now() + Duration::from_secs(secs);
    loop {
        collect_downloads(state);
        if state.downloads.len() > n {
            return (state.downloads.len() - n) as i64;
        }
        if std::time::Instant::now() >= until {
            return 0;
        }
        thread::sleep(Duration::from_millis(150));
    }
}

fn stopped(
    results: &mut Vec<(bool, String)>,
    page: &mut Page,
    what: &str,
    place: &str,
    quiet: bool,
    pieces: &[String],
) -> io::Result<()> {
    let s = shown(page)?;
    let text = s["text"].as_str().unwrap_or("").to_string();
    let leaked = pieces.iter().any(|piece| text.contains(piece));
    check(
        results,
        quiet
            && s["up"].as_bool() == Some(true)
            && text.contains(place)
            && !leaked
            && s["dirty"].as_bool() == Some(true),
        format!(
            "{what}: nothing is written, the document stays unsaved, and the message names {place:?} and never the token"
        ),
    );
    Ok(())
}

fn save_js(page: &mut Page, copy: bool) -> io::Result<()> {
    if copy {
        page.evaluate("(()=>{window.bento.save(true);return true})()")?;
    } else {
        page.evaluate("(()=>{window.bento.save();return true})()")?;
    }
    Ok(())
}

fn clear_alert(page: &mut Page) -> io::Result<()> {
    page.evaluate("(()=>{document.querySelector('.m-alert-x').click();return true})()")?;
    Ok(())
}

/// Trusted click on the first VISIBLE element matching `selector` - a page
/// can carry hidden duplicates (an overflow menu holds its own copy), and the
/// bare querySelector would grab the hidden one.
fn click_visible(page: &mut Page, selector: &str, what: &str) -> io::Result<()> {
    let expression = format!(
        "[...document.querySelectorAll({sel})].find((el)=>{{if(!el)return false;const r=el.getBoundingClientRect();return r.width>0&&r.height>0&&getComputedStyle(el).display!=='none'}})",
        sel = json!(selector)
    );
    match sealed_boot::point_expr(page, &expression)? {
        Some((x, y)) => {
            sealed_boot::mouse_click(page, x, y)?;
            sealed_boot::sleep_ms(30);
            Ok(())
        }
        None => Err(invalid(format!("missing visible element for {what}"))),
    }
}

fn last_button(page: &mut Page, selector: &str) -> io::Result<()> {
    let count = sealed_boot::count_at(page, selector)?;
    if count == 0 {
        return Err(invalid(format!("no {selector} button to click")));
    }
    sealed_boot::click_nth(page, selector, count - 1)
}

fn wait_composer(page: &mut Page) -> io::Result<()> {
    if !sealed_boot::wait_until(page, "!!document.querySelector('.mv-compose')", 5_000)? {
        return Err(invalid("the composer never opened"));
    }
    Ok(())
}

pub fn handles(command: &str) -> bool {
    command == "test-mail-outgoing-browser"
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
    let scratch = Scratch::new("mail-outgoing")?;
    let tools = crate::deps::prepare(root)?;
    let entry = EntryGuard::write(root)?;
    let out_dir = scratch.join("bundle");
    fs::create_dir_all(&out_dir)?;
    let out_js = out_dir.join("bundle.js");
    let out_css = out_dir.join("bundle.css");
    let mut command = Command::new(&tools.esbuild);
    command
        .current_dir(root.join("mail/src"))
        .args([
            ENTRY,
            "--bundle",
            "--format=iife",
            "--target=es2022",
            "--log-level=warning",
        ])
        .arg("--define:__APP_VERSION__=\"0.0.0\"")
        .arg("--define:__BENTO_TEST_SEAL__=false")
        .arg(format!("--outfile={}", out_js.display()));
    command.env_remove("NODE_PATH").env_remove("NODE_OPTIONS");
    let result = command.output()?;
    drop(entry);
    if !result.status.success() {
        return Err(invalid(format!(
            "native esbuild failed for the outgoing page: {}",
            String::from_utf8_lossy(&result.stderr)
        )));
    }
    let js = fs::read_to_string(&out_js)?;
    let css = fs::read_to_string(&out_css).unwrap_or_default();
    let script_re = Regex::new(r"(?i)</script").map_err(|e| invalid(e.to_string()))?;
    let js = script_re.replace_all(&js, r"<\/script").into_owned();
    let index = fs::read_to_string(root.join("mail/index.html"))?;
    let page0 = index
        .replacen("</head>", &format!("<style>{css}</style></head>"), 1)
        .replacen(
            "<script type=\"module\" src=\"/src/main.ts\"></script>",
            &format!("<script>{js}</script>"),
            1,
        );

    let listener = TcpListener::bind("127.0.0.1:0")?;
    let port = listener.local_addr()?.port();
    let base = format!("http://127.0.0.1:{port}");
    {
        let page_html = page0.clone();
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut stream = stream;
                let mut buf = Vec::new();
                let mut tmp = [0u8; 4096];
                loop {
                    match stream.read(&mut tmp) {
                        Ok(0) => break,
                        Ok(n) => {
                            buf.extend_from_slice(&tmp[..n]);
                            if buf.windows(4).any(|window| window == b"\r\n\r\n") {
                                break;
                            }
                        }
                        Err(_) => break,
                    }
                }
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    page_html.len()
                );
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.write_all(page_html.as_bytes());
                let _ = stream.flush();
            }
        });
    }

    // Quotes, a backslash, a slash and length: JSON escapes it, .ics escapes
    // and folds it.
    let token = format!(
        "fake-\"quoted\"\\slash/;comma,-{}-end",
        "0123456789".repeat(9)
    );
    let json_token = serde_json::to_string(&token).unwrap_or_default();
    let pieces = vec![
        token.clone(),
        json_token[1..json_token.len() - 1].to_string(),
        "0123456789".repeat(3),
    ];

    let browser = Browser::launch()?;
    let mut errors: Vec<String> = vec![];
    let mut strays: Vec<String> = vec![];
    let mut results: Vec<(bool, String)> = vec![];

    h("save as a download");
    let mut p = start(&browser, &base, &page0, scratch.path(), false, "dl0")?;
    hold(&mut p.page, &token)?;
    plant(&mut p.page, &token, "account")?;
    // The token is looked up the way the original does: in its JSON-escaped
    // spelling, because that is what JSON.stringify of the document shows.
    let in_memory = p.page.evaluate(&format!(
        "JSON.stringify(window.bento.doc).includes({escaped})",
        escaped = json!(&pieces[1])
    ))?;
    drain(&mut p.page, &mut errors, &mut strays, &base);
    save_js(&mut p.page, false)?;
    let first = wait_download(&mut p, 15)?;
    check(
        &mut results,
        in_memory == true
            && first.content.contains("Planted account")
            && !pieces.iter().any(|piece| first.content.contains(piece)),
        "a token on an account is in memory (control), is removed, and the save goes on",
    );
    plant(&mut p.page, &token, "title")?;
    for (what, go) in [
        ("bento.save()", 0),
        ("the Save button", 1),
        ("Cmd/Ctrl+S", 2),
    ] {
        clear_alert(&mut p.page)?;
        let n = p.downloads.len();
        match go {
            0 => save_js(&mut p.page, false)?,
            1 => sealed_boot::click_sel(&mut p.page, ".m-save")?,
            _ => sealed_boot::press(&mut p.page, "Control+s")?,
        }
        settle();
        stopped(
            &mut results,
            &mut p.page,
            &format!("{what}, as a download"),
            "title",
            p.downloads.len() == n,
            &pieces,
        )?;
    }
    let ser = p.page.evaluate(
        "(()=>{try{return {text:window.bento.serialize()}}catch(e){return {name:e.name,place:e.place,message:e.message}}})()",
    )?;
    let ser_message = ser["message"].as_str().unwrap_or("").to_string();
    check(
        &mut results,
        ser["name"].as_str() == Some("HeldTokenError")
            && ser["place"].as_str() == Some("title")
            && !pieces.iter().any(|piece| ser_message.contains(piece)),
        format!(
            "bento.serialize() throws, naming the place and not the token ({}, {})",
            ser["name"].as_str().unwrap_or(""),
            ser["place"].as_str().unwrap_or("")
        ),
    );
    p.page.evaluate(
        "(()=>{window.bento.store.commit((d)=>{d.title='Clean again'});return true})()",
    )?;
    let n1 = p.downloads.len();
    save_js(&mut p.page, false)?;
    let _ = wait_download(&mut p, 15)?;
    let s1 = shown(&mut p.page)?;
    check(
        &mut results,
        p.downloads.len() == n1 + 1
            && s1["up"].as_bool() == Some(false)
            && s1["dirty"].as_bool() == Some(false),
        "with the token taken out, the same save works, the message goes, and the document is saved",
    );
    plant(&mut p.page, &token, "field name")?;
    let n2 = p.downloads.len();
    save_js(&mut p.page, false)?;
    settle();
    stopped(
        &mut results,
        &mut p.page,
        "a token in a field name",
        "a field name",
        p.downloads.len() == n2,
        &pieces,
    )?;
    p.page.evaluate("(()=>{return window.__g.forget('acc-1').then(()=>true)})()")?;
    save_js(&mut p.page, false)?;
    let _ = wait_download(&mut p, 15)?;
    check(
        &mut results,
        p.downloads.len() == n2 + 1,
        "control: once the token is forgotten it is no longer a token this page holds, and the save works",
    );
    drain(&mut p.page, &mut errors, &mut strays, &base);
    drop(p);

    h("save in place, and Save as");
    let mut p = start(&browser, &base, &page0, scratch.path(), true, "dl1")?;
    hold(&mut p.page, &token)?;
    save_js(&mut p.page, false)?;
    settle();
    let w = p.page.evaluate("(()=>[window.__picks,window.__written.length])()")?;
    check(
        &mut results,
        w == json!([1, 1]),
        format!(
            "control: a clean first save asks for a file once and writes it ({w})"
        ),
    );
    plant(&mut p.page, &token, "title")?;
    for (what, as_copy) in [("save in place", false), ("Save as", true)] {
        save_js(&mut p.page, as_copy)?;
        settle();
        let w2 = p.page.evaluate("(()=>[window.__picks,window.__written.length])()")?;
        stopped(
            &mut results,
            &mut p.page,
            what,
            "title",
            w2 == json!([1, 1]),
            &pieces,
        )?;
    }
    drain(&mut p.page, &mut errors, &mut strays, &base);
    drop(p);

    h("a token that arrives while the file picker is open (a regression row)");
    let mut p = start(&browser, &base, &page0, scratch.path(), true, "dl2")?;
    hold(&mut p.page, &token)?;
    let t = json!(token);
    p.page.evaluate(&format!(
        "(()=>{{window.__onPick=async()=>{{window.bento.store.commit((d)=>{{d.folders[0].name='late '+{t};d.title='late '+{t}}})}};return true}})()"
    ))?;
    save_js(&mut p.page, false)?;
    settle();
    let late = p.page.evaluate(
        "(()=>({written:window.__written,title:window.bento.doc.title,dirty:window.bento.store.dirty}))()",
    )?;
    let written: Vec<String> = late["written"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    check(
        &mut results,
        written.len() == 1
            && late["title"].as_str().unwrap_or("").starts_with("late")
            && !pieces
                .iter()
                .any(|piece| written.first().is_some_and(|file| file.contains(piece)))
            && late["dirty"].as_bool() == Some(true),
        "a token that arrives while the file picker is open is in the document (control), not in the file, and the document stays unsaved",
    );
    drain(&mut p.page, &mut errors, &mut strays, &base);
    drop(p);

    h(".ics export");
    let mut p = start(&browser, &base, &page0, scratch.path(), false, "dl3")?;
    hold(&mut p.page, &token)?;
    p.page.evaluate("(()=>{window.bento.show('calendar');return true})()")?;
    sealed_boot::sleep_ms(300);
    let one = p
        .page
        .evaluate("(()=>'export-'+window.bento.doc.calendars[0].id)()")?
        .as_str()
        .unwrap_or("")
        .to_string();
    let export_by = |p: &mut State, act: &str| -> io::Result<i64> {
        let n = p.downloads.len();
        click_visible(&mut p.page, "[data-act=\"export\"]", "the export control")?;
        click_visible(&mut p.page, &format!("[data-act=\"{act}\"]"), act)?;
        Ok(count_made(p, n, 4))
    };
    let all_made = export_by(&mut p, "export-all")?;
    let one_made = export_by(&mut p, &one)?;
    check(
        &mut results,
        all_made == 1 && one_made == 1,
        "control: clean calendars export, all of them and one",
    );
    plant(&mut p.page, &token, "event")?;
    for act in ["export-all", one.as_str()] {
        let made = export_by(&mut p, act)?;
        stopped(
            &mut results,
            &mut p.page,
            &format!(
                ".ics export ({}), a token that .ics escapes and folds",
                if act == one { "one calendar" } else { "all" }
            ),
            "calendar.events[0].notes",
            made == 0,
            &pieces,
        )?;
    }
    drain(&mut p.page, &mut errors, &mut strays, &base);
    drop(p);

    h(".eml and attachments, with the token hidden by base64");
    let b64 = |t: &str| -> String {
        let encoded = STANDARD.encode(t.as_bytes());
        encoded
            .as_bytes()
            .chunks(76)
            .map(|chunk| std::str::from_utf8(chunk).unwrap_or(""))
            .collect::<Vec<_>>()
            .join("\r\n")
    };
    let eml = |body: &str, file: &str| -> String {
        [
            "From: a@example.com",
            "To: you@example.com",
            "Subject: Encoded",
            "Message-ID: <enc@x>",
            "MIME-Version: 1.0",
            "Content-Type: multipart/mixed; boundary=\"b\"",
            "",
            "--b",
            "Content-Type: text/plain",
            "Content-Transfer-Encoding: base64",
            "",
            &b64(body),
            "--b",
            "Content-Type: application/octet-stream",
            "Content-Disposition: attachment; filename=\"f.bin\"",
            "Content-Transfer-Encoding: base64",
            "",
            &b64(file),
            "--b--",
            "",
        ]
        .join("\r\n")
    };
    let open_eml = |page: &mut Page, raw: &str| -> io::Result<()> {
        page.evaluate(&format!(
            "(()=>{{const d=JSON.parse(JSON.stringify(window.bento.doc));for(const f of d.folders)f.messages=[];d.folders.find((f)=>f.role==='inbox').messages.push({{id:'m-enc',raw:{raw},sum:{{from:'a@example.com',fromName:'',to:[],subject:'Encoded',date:1,snippet:'',msgid:'enc@x',refs:[],att:1,cal:false}},flags:{{seen:true}},labels:[],added:1}});window.bento.loadDoc(JSON.stringify(d));localStorage.setItem('bento-mail-from','Me <you@example.com>');window.bento.show('mail');return true}})()",
            raw = json!(raw)
        ))?;
        sealed_boot::click_sel(page, ".mv-row")?;
        if !sealed_boot::wait_until(page, "!!document.querySelector('.mv-att')", 8_000)? {
            return Err(invalid("the attachment row never appeared"));
        }
        Ok(())
    };
    let mut p = start(&browser, &base, &page0, scratch.path(), false, "dl4")?;
    hold(&mut p.page, &token)?;
    {
        let raw = eml("clean body", "clean file");
        open_eml(&mut p.page, &raw)?;
        let n = p.downloads.len();
        clear_alert(&mut p.page)?;
        last_button(&mut p.page, ".mv-msg-side button")?;
        sealed_boot::click_text_first(&mut p.page, ".mv-menu-item", "Export .eml", "Export .eml")?;
        let eml_made = count_made(&mut p, n, 4);
        let n2 = p.downloads.len();
        clear_alert(&mut p.page)?;
        sealed_boot::click_sel(&mut p.page, ".mv-att")?;
        let att_made = count_made(&mut p, n2, 4);
        check(
            &mut results,
            eml_made == 1 && att_made == 1,
            "control: a clean message and a clean attachment are saved",
        );
    }
    {
        let raw = eml(&format!("body {token}"), &format!("file {token}"));
        open_eml(&mut p.page, &raw)?;
        let hidden = p.page.evaluate(&format!(
            "(()=>!window.bento.doc.folders.some((f)=>f.messages.some((m)=>m.raw.includes({token}))))()",
            token = json!(token)
        ))?;
        for (what, place) in [
            ("a message as .eml", "message.decoded"),
            ("an attachment", "attachment.content"),
        ] {
            let n = p.downloads.len();
            clear_alert(&mut p.page)?;
            if what == "a message as .eml" {
                last_button(&mut p.page, ".mv-msg-side button")?;
                sealed_boot::click_text_first(
                    &mut p.page,
                    ".mv-menu-item",
                    "Export .eml",
                    "Export .eml",
                )?;
            } else {
                sealed_boot::click_sel(&mut p.page, ".mv-att")?;
            }
            settle();
            let made = p.downloads.len() as i64 - n as i64;
            let alert = shown(&mut p.page)?;
            let text = alert["text"].as_str().unwrap_or("").to_string();
            check(
                &mut results,
                hidden == true
                    && made == 0
                    && alert["up"].as_bool() == Some(true)
                    && text.contains(place)
                    && !pieces.iter().any(|piece| text.contains(piece)),
                format!(
                    "{what}: the token is only there once decoded, and nothing is saved ({place})"
                ),
            );
        }
    }
    {
        let n = p.downloads.len();
        clear_alert(&mut p.page)?;
        sealed_boot::click_sel(&mut p.page, ".mv-subject")?;
        sealed_boot::press(&mut p.page, "c")?;
        wait_composer(&mut p.page)?;
        sealed_boot::fill_sel(&mut p.page, ".mv-compose textarea", "a clean draft \u{fc}")?;
        sealed_boot::click_text_first(
            &mut p.page,
            ".mv-compose button",
            "Download .eml",
            "Download .eml",
        )?;
        let made = count_made(&mut p, n, 4);
        check(&mut results, made == 1, "control: a clean draft downloads");
        sealed_boot::fill_sel(
            &mut p.page,
            ".mv-compose textarea",
            &format!("a draft \u{fc} {token}"),
        )?;
        let n2 = p.downloads.len();
        clear_alert(&mut p.page)?;
        sealed_boot::click_text_first(
            &mut p.page,
            ".mv-compose button",
            "Download .eml",
            "Download .eml",
        )?;
        settle();
        let made = p.downloads.len() as i64 - n2 as i64;
        let alert = shown(&mut p.page)?;
        let text = alert["text"].as_str().unwrap_or("").to_string();
        check(
            &mut results,
            made == 0
                && alert["up"].as_bool() == Some(true)
                && text.contains("message")
                && !pieces.iter().any(|piece| text.contains(piece))
                && sealed_boot::count_at(&mut p.page, ".mv-compose")? == 1,
            "a draft as .eml: not downloaded, and the draft stays open",
        );
        let on_top = p.page.evaluate(
            "(()=>{const r=document.querySelector('.m-alert-text').getBoundingClientRect();return !!document.elementFromPoint(r.left+r.width/2,r.top+r.height/2)?.closest('.m-alert')})()",
        )?;
        check(
            &mut results,
            on_top == true,
            "and the message is really on top of the open draft, not behind it",
        );
    }
    drain(&mut p.page, &mut errors, &mut strays, &base);
    drop(p);

    h("ordinary mail is never stopped");
    let mut p = start(&browser, &base, &page0, scratch.path(), false, "dl5")?;
    hold(&mut p.page, &token)?;
    p.page.evaluate(
        "(()=>{window.bento.store.commit((d)=>{const jwt='eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.dBjftJeZ4CVPmB92K27uhbUJU1p1r_wW1gFWFOEjXk';d.folders[0].messages.push({id:'m-words',raw:'Subject: password\\r\\n\\r\\nAuthorization: Bearer abcdefghijklmnopqrstuvwxyz0123456789\\r\\naccess_token='+jwt+'\\r\\nfake-\"quoted\"',sum:{from:'it@example.com',fromName:'',to:[],subject:'password',date:1,snippet:jwt,msgid:'',refs:[],att:0,cal:false},flags:{},labels:[],added:1})},'x');return true})()",
    )?;
    save_js(&mut p.page, false)?;
    let saved = wait_download(&mut p, 15)?;
    let up = shown(&mut p.page)?["up"].as_bool().unwrap_or(true);
    check(
        &mut results,
        saved.content.contains("abcdefghijklmnopqrstuvwxyz0123456789") && !up,
        "mail with a bearer header, a JWT and the first part of the held token still saves, unchanged",
    );
    let serializes = p
        .page
        .evaluate("(()=>window.bento.serialize().includes('Bearer abcdefghij'))()")?;
    check(&mut results, serializes == true, "and serializes");
    drain(&mut p.page, &mut errors, &mut strays, &base);
    drop(p);

    let mut logs_page = browser.page()?;
    let logs = logs_page.evaluate("(()=>{const s=window.__nativeConsoleLogs||[];return s})()")?;
    sealed_boot::close_page(&mut logs_page);
    let leaked_log = logs
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|line| line.as_str())
                .any(|line| pieces.iter().any(|piece| line.contains(piece)))
        })
        .unwrap_or(false);
    check(
        &mut results,
        strays.is_empty(),
        format!(
            "no request to anywhere but the rig's own server ({})",
            json!(strays)
        ),
    );
    check(
        &mut results,
        errors.is_empty(),
        format!("no page error ({})", json!(errors)),
    );
    check(
        &mut results,
        !leaked_log,
        format!(
            "the console never showed the token ({} lines)",
            logs.as_array().map(Vec::len).unwrap_or(0)
        ),
    );

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    println!();
    println!("{passed}/{} checks passed", results.len());
    if machine {
        println!(
            "{}",
            json!({"command":"test-mail-outgoing-browser","passed":passed,"checks":results.len(),"failures":results.len()-passed})
        );
    }
    if passed != results.len() {
        return Err(invalid("mail outgoing checks failed"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_mail_outgoing_pins_the_complete_original() {
        let source = fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../scripts/test-mail-outgoing-browser.mjs"
        ))
        .unwrap();
        let normalized = source.replace("\r\n", "\n");
        assert_eq!(format!("{:x}", Sha256::digest(normalized.as_bytes())), PIN);
        assert!(handles("test-mail-outgoing-browser"));
        assert!(!handles("test-mail-outgoing-browser-extra"));
    }
}
