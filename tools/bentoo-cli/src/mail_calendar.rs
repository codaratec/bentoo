// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native counterpart of bento/mail's calendar browser rig. The original
//! wrapper is pinned; the view is driven with a mouse and a keyboard under a
//! fixed clock and stated zones, with hostile .ics files injected the way
//! Playwright sets in-memory files, through export/import round trips, dark and
//! light themes and a phone viewport.
use crate::browser::{Browser, Page};
use crate::sealed_boot::{self, Scratch};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path};

const SOURCE: &str = "scripts/test-mail-calendar-browser.mjs";
const PIN: &str = "e0ace9e8d27e0231d1fece54e786c93225f780e4ec24185b39125c053ef74ccb";
const SHELL: &str = "mail/dist-single/Bento_Mail.bento.html";
const PWN: &str = "<img src=https://evil.example/x onerror=window.PWNED=1>";
const HOUR: f64 = 48.0;

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}

/// Fixed clock: 2026-12-02T09:00:00Z, a Wednesday, 10:00 in Berlin.
fn fixed_millis() -> i64 {
    // days_from_civil (Howard Hinnant's algorithm)
    fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
        let y = if m <= 2 { y - 1 } else { y };
        let era = if y >= 0 { y } else { y - 399 } / 400;
        let yoe = y - era * 400;
        let mp = if m > 2 { m - 3 } else { m + 9 };
        let doy = (153 * mp + 2) / 5 + d - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        era * 146_097 + doe - 719_468
    }
    days_from_civil(2026, 12, 2) * 86_400_000 + 9 * 3_600_000
}

/// `clock.setFixedTime`: a Date whose no-argument construction and now() are
/// pinned, with everything else inherited.
const DATE_STUB_HEAD: &str = r#"(()=>{
  const FIXED = "#;
const DATE_STUB_TAIL: &str = r#";
  const Real = Date;
  const Fixed = class extends Real {
    constructor(...a) { if (a.length === 0) { super(FIXED) } else { super(...a) } }
    static now() { return FIXED }
  }
  window.Date = Fixed;
  window.__dateStubMark = true;
  return true
})()"#;

fn ics_hostile() -> String {
    let pwn = PWN;
    let pwn_no_eq = PWN.replace('=', "");
    [
        "BEGIN:VCALENDAR",
        "VERSION:2.0",
        "PRODID:-//x//EN",
        &format!("X-WR-CALNAME:{pwn}"),
        "BEGIN:VEVENT",
        "UID:hostile@evil.example",
        "DTSTAMP:20261201T080000Z",
        "DTSTART;TZID=Europe/Berlin:20261203T140000",
        "DURATION:PT2H",
        &format!("SUMMARY:{pwn}title"),
        &format!("DESCRIPTION:{pwn}<script>window.PWNED=2</script>notes"),
        &format!("LOCATION:{pwn}place"),
        &format!("ORGANIZER;CN=\"{pwn_no_eq}\":mailto:mallory@evil.example"),
        "ATTENDEE;CN=\"<b>bold</b>\";PARTSTAT=ACCEPTED:mailto:bob@evil.example",
        "URL:javascript:window.PWNED=3",
        "ATTACH:https://evil.example/attachment",
        "END:VEVENT",
        "END:VCALENDAR",
        "",
    ]
    .join("\r\n")
}

fn approve(root: &Path) -> io::Result<()> {
    let source = fs::read_to_string(root.join(SOURCE))?;
    let pin = format!(
        "{:x}",
        Sha256::digest(source.replace("\r\n", "\n").as_bytes())
    );
    if pin != PIN {
        return Err(invalid(
            "mail calendar original source changed; review its complete body before updating the pin",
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

struct Rig {
    page: Page,
    errors: Vec<String>,
    requests: Vec<String>,
}

impl Rig {
    fn drain(&mut self) {
        for event in self.page.take_events() {
            match event["method"].as_str().unwrap_or("") {
                "Runtime.exceptionThrown" => {
                    let details = &event["params"]["exceptionDetails"];
                    self.errors.push(
                        details["exception"]["description"]
                            .as_str()
                            .or_else(|| details["text"].as_str())
                            .unwrap_or("exception")
                            .to_string(),
                    );
                }
                "Network.requestWillBeSent" => {
                    if let Some(url) = event["params"]["request"]["url"].as_str() {
                        if url.starts_with("http://") || url.starts_with("https://") {
                            self.requests.push(url.to_string());
                        }
                    }
                }
                _ => {}
            }
        }
        if let Ok(sockets) = self.page.evaluate(
            "(()=>{const s=window.__nativeBlockedWebSockets||[];window.__nativeBlockedWebSockets=[];return s})()",
        ) {
            if let Some(items) = sockets.as_array() {
                self.requests
                    .extend(items.iter().filter_map(|item| item.as_str().map(str::to_string)));
            }
        }
    }
}

/// A mailbox with no messages and these events in the first calendar; the
/// calendar view shown.
fn load(rig: &mut Rig, events: &[Value]) -> io::Result<()> {
    rig.page.evaluate(&format!(
        "(()=>{{const d=JSON.parse(window.bento.serialize());for(const f of d.folders)f.messages=[];d.calendars=[{{...d.calendars[0],name:'Home',tz:'Europe/Berlin',events:{events}}}];window.bento.loadDoc(JSON.stringify(d));window.bento.show('calendar');return true}})()",
        events = json!(events)
    ))?;
    sealed_boot::sleep_ms(300);
    Ok(())
}

fn events(rig: &mut Rig) -> io::Result<Value> {
    rig.page
        .evaluate("window.bento.doc.calendars.flatMap((c)=>c.events)")
}

fn event_by_id(rig: &mut Rig, id: &str) -> io::Result<Value> {
    let all = events(rig)?;
    Ok(all
        .as_array()
        .and_then(|items| {
            items
                .iter()
                .find(|event| event["id"].as_str() == Some(id))
                .cloned()
        })
        .unwrap_or(Value::Null))
}

fn mode(rig: &mut Rig, m: &str) -> io::Result<()> {
    sealed_boot::click_sel(&mut rig.page, &format!("[data-mode=\"{m}\"]"))?;
    sealed_boot::sleep_ms(50);
    Ok(())
}

fn fill_field(rig: &mut Rig, field: &str, value: &str) -> io::Result<()> {
    let selector = format!(".cal-editor [data-field=\"{field}\"]");
    sealed_boot::fill_sel(&mut rig.page, &selector, value)?;
    // The date/time fields commit on input; dispatch change too so any
    // change-committed field behaves as a user blur would.
    rig.page.evaluate(&format!(
        "(()=>{{const el=document.querySelector({sel});if(el)el.dispatchEvent(new Event('change',{{bubbles:true}}));return true}})()",
        sel = json!(selector)
    ))?;
    Ok(())
}

fn field_value(rig: &mut Rig, field: &str) -> io::Result<String> {
    Ok(rig
        .page
        .evaluate(&format!(
            "document.querySelector('.cal-editor [data-field={f}]')?.value ?? ''",
            f = json!(field)
        ))?
        .as_str()
        .unwrap_or("")
        .to_string())
}

fn box_of(rig: &mut Rig, selector: &str) -> io::Result<Value> {
    rig.page.evaluate(&format!(
        "(()=>{{const e=document.querySelector({sel});if(!e)return null;const r=e.getBoundingClientRect();return {{x:r.x,y:r.y,width:r.width,height:r.height,right:r.right}}}})()",
        sel = json!(selector)
    ))
}

fn drag(rig: &mut Rig, x0: f64, y0: f64, x1: f64, y1: f64) -> io::Result<()> {
    let page = &mut rig.page;
    page.command(
        "Input.dispatchMouseEvent",
        json!({"type":"mouseMoved","x":x0,"y":y0,"button":"none","buttons":0,"clickCount":0,"pointerType":"mouse"}),
    )?;
    page.command(
        "Input.dispatchMouseEvent",
        json!({"type":"mousePressed","x":x0,"y":y0,"button":"left","buttons":1,"clickCount":1,"modifiers":0,"pointerType":"mouse"}),
    )?;
    let mid = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    for step in 1..=4 {
        let t = step as f64 / 4.0;
        let (x, y) = (x0 + (mid.0 - x0) * t, y0 + (mid.1 - y0) * t);
        page.command(
            "Input.dispatchMouseEvent",
            json!({"type":"mouseMoved","x":x,"y":y,"button":"left","buttons":1,"clickCount":0,"pointerType":"mouse"}),
        )?;
    }
    for step in 1..=4 {
        let t = step as f64 / 4.0;
        let (x, y) = (mid.0 + (x1 - mid.0) * t, mid.1 + (y1 - mid.1) * t);
        page.command(
            "Input.dispatchMouseEvent",
            json!({"type":"mouseMoved","x":x,"y":y,"button":"left","buttons":1,"clickCount":0,"pointerType":"mouse"}),
        )?;
    }
    page.command(
        "Input.dispatchMouseEvent",
        json!({"type":"mouseReleased","x":x1,"y":y1,"button":"left","buttons":0,"clickCount":1,"modifiers":0,"pointerType":"mouse"}),
    )?;
    sealed_boot::sleep_ms(100);
    Ok(())
}

/// Set an in-memory file on the hidden import input the way Playwright's
/// setInputFiles with a buffer does.
fn set_ics_file(rig: &mut Rig, name: &str, content: &str) -> io::Result<()> {
    let b64 = STANDARD.encode(content.as_bytes());
    rig.page.evaluate(&format!(
        r#"(()=>{{
        const input=document.querySelector('[data-act="import-file"]');
        if(!input)throw new Error('missing the import input');
        const bytes=Uint8Array.from(atob({b64}),(c)=>c.charCodeAt(0));
        const dt=new DataTransfer();
        dt.items.add(new File([bytes],{name},{{type:'text/calendar'}}));
        input.files=dt.files;
        input.dispatchEvent(new Event('input',{{bubbles:true}}));
        input.dispatchEvent(new Event('change',{{bubbles:true}}));
        return true
    }})()"#,
        b64 = json!(b64),
        name = json!(name)
    ))?;
    Ok(())
}

fn editor_visible(rig: &mut Rig) -> io::Result<bool> {
    sealed_boot::wait_until(
        &mut rig.page,
        "!!document.querySelector('.cal-editor')",
        5_000,
    )
}

fn editor_gone(rig: &mut Rig) -> io::Result<bool> {
    sealed_boot::wait_until(
        &mut rig.page,
        "!document.querySelector('.cal-editor')",
        5_000,
    )
}

fn made_elements(rig: &mut Rig, extra: &str) -> io::Result<i64> {
    rig.page
        .evaluate(&format!(
            "document.querySelectorAll('#app img, #app script, #app b, #app a[href], body > img{extra}').length"
        ))?
        .as_i64()
        .ok_or_else(|| invalid("no element count"))
}

/// The exported file's name as the kernel writes it: the markup characters
/// dropped, `.ics` kept.
/// The next `.ics` download the run has not already consumed, read once its
/// size is stable.
fn wait_export(
    rig: &mut Rig,
    dir: &Path,
    seen: &mut Vec<String>,
    secs: u64,
) -> io::Result<(String, String)> {
    let until = std::time::Instant::now() + std::time::Duration::from_secs(secs);
    let mut last_size = 0u64;
    loop {
        rig.drain();
        let entries = std::fs::read_dir(dir).map_err(invalid)?;
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !name.ends_with(".ics")
                || name.ends_with(".crdownload")
                || seen.iter().any(|past| past == &name)
            {
                continue;
            }
            if let Ok(meta) = entry.metadata() {
                let size = meta.len();
                if meta.is_file()
                    && size > 0
                    && size == last_size
                    && !dir.join(format!("{name}.crdownload")).exists()
                {
                    seen.push(name.clone());
                    let bytes = fs::read(entry.path())?;
                    return Ok((name, String::from_utf8_lossy(&bytes).into_owned()));
                }
                last_size = size;
            }
        }
        if std::time::Instant::now() >= until {
            return Err(invalid("no fresh .ics download appeared"));
        }
        sealed_boot::sleep_ms(100);
    }
}

pub fn handles(command: &str) -> bool {
    command == "test-mail-calendar-browser"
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
    let scratch = Scratch::new("mail-calendar")?;
    let shell_path = root.join(SHELL);
    let shell_url = sealed_boot::file_url(&shell_path)?;
    let browser = Browser::launch()?;
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Page.bringToFront", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command("Network.enable", json!({}))?;
    page.set_mock_routes(vec![])?;
    page.command(
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source": format!("{DATE_STUB_HEAD}{}{DATE_STUB_TAIL}", fixed_millis())}),
    )?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1280,"height":900,"deviceScaleFactor":1,"mobile":false}),
    )?;
    page.command("Emulation.setTimezoneOverride", json!({"timezoneId":"Europe/Berlin"}))?;
    page.command("Emulation.setLocaleOverride", json!({"locale":"en-GB"}))?;
    page.set_auto_dismiss_dialogs(true);
    let dl_dir = scratch.join("dl");
    fs::create_dir_all(&dl_dir)?;
    page.command(
        "Browser.setDownloadBehavior",
        json!({"behavior":"allow","downloadPath":dl_dir}),
    )?;
    page.command("Page.navigate", json!({"url": shell_url}))?;
    if !sealed_boot::wait_until(&mut page, "!!window.bento?.doc", 15_000)? {
        return Err(invalid("mail calendar boot did not reach a document"));
    }
    let baseline = browser.page_target_urls()?;
    let mut rig = Rig {
        page,
        errors: vec![],
        requests: vec![],
    };
    let mut results: Vec<(bool, String)> = vec![];
    let mut seen_exports: Vec<String> = vec![];
    let j = |value: &Value| value.to_string();

    h("create");
    load(&mut rig, &[])?;
    mode(&mut rig, "week")?;
    sealed_boot::click_sel(&mut rig.page, "[data-act=\"new\"]")?;
    if !editor_visible(&mut rig)? {
        return Err(invalid("the editor dialog never opened"));
    }
    let title_focused = rig
        .page
        .evaluate("document.activeElement?.getAttribute('data-field') === 'title'")?;
    check(
        &mut results,
        title_focused == true,
        "New event opens the dialog with the title focused",
    );
    sealed_boot::type_text(&mut rig.page, "Typed by hand")?;
    fill_field(&mut rig, "startDate", "2026-12-03")?;
    fill_field(&mut rig, "startTime", "11:15")?;
    fill_field(&mut rig, "endTime", "12:00")?;
    fill_field(&mut rig, "location", "Room 4")?;
    sealed_boot::press_enter(&mut rig.page)?;
    if !editor_gone(&mut rig)? {
        return Err(invalid("the editor dialog never closed on Enter"));
    }
    let all = events(&mut rig)?;
    let first = all.as_array().and_then(|items| items.first()).cloned().unwrap_or(Value::Null);
    check(
        &mut results,
        all.as_array().map(|items| items.len() as i64) == Some(1)
            && first["title"].as_str() == Some("Typed by hand")
            && first["start"].as_str() == Some("2026-12-03T11:15")
            && first["tz"].as_str() == Some("Europe/Berlin")
            && first["dur"].as_str() == Some("PT45M")
            && first["location"].as_str() == Some("Room 4"),
        format!(
            "saved as typed, in the viewer's zone, Enter saving ({})",
            j(&json!(all
                .as_array()
                .map(|items| items
                    .iter()
                    .map(|e| [e["title"].clone(), e["start"].clone(), e["tz"].clone(), e["dur"].clone()])
                    .collect::<Vec<_>>())
                .unwrap_or_default()))
        ),
    );
    sealed_boot::click_sel(&mut rig.page, "[data-act=\"new\"]")?;
    sealed_boot::type_text(&mut rig.page, "Thrown away")?;
    sealed_boot::press(&mut rig.page, "Escape")?;
    let editor_count = sealed_boot::count_at(&mut rig.page, ".cal-editor")?;
    let remaining = events(&mut rig)?.as_array().map(|items| items.len() as i64);
    check(
        &mut results,
        editor_count == 0 && remaining == Some(1),
        "Esc closes the dialog and creates nothing",
    );

    let col = box_of(&mut rig, ".cal-daycol[data-day=\"2026-12-04\"]")?;
    let col_x = col["x"].as_f64().unwrap_or(0.0);
    let col_y = col["y"].as_f64().unwrap_or(0.0);
    let at = |hour: f64| col_y + hour * HOUR;
    drag(&mut rig, col_x + 60.0, at(10.0) + 2.0, col_x + 60.0, at(11.5))?;
    if !editor_visible(&mut rig)? {
        return Err(invalid("the drag never opened the editor"));
    }
    fill_field(&mut rig, "title", "Dragged out")?;
    sealed_boot::click_sel(&mut rig.page, ".cal-editor [data-act=\"save\"]")?;
    if !editor_gone(&mut rig)? {
        return Err(invalid("the editor never closed after the drag save"));
    }
    let all = events(&mut rig)?;
    let dragged = all
        .as_array()
        .and_then(|items| {
            items
                .iter()
                .find(|e| e["title"].as_str() == Some("Dragged out"))
                .cloned()
        })
        .unwrap_or(Value::Null);
    check(
        &mut results,
        dragged["start"].as_str() == Some("2026-12-04T10:00") && dragged["dur"].as_str() == Some("PT1H30M"),
        format!(
            "dragging from 10:00 to 11:30 makes that event ({}, {})",
            dragged["start"].as_str().unwrap_or(""),
            dragged["dur"].as_str().unwrap_or("")
        ),
    );
    rig.drain();

    h("edit");
    let dragged_id = dragged["id"].as_str().unwrap_or("").to_string();
    let block_sel = format!(".cal-block[data-ev=\"{dragged_id}\"]");
    rig.page.evaluate(&format!(
        "(()=>{{const e=document.querySelector({sel});if(!e)throw new Error('missing block');e.focus();return true}})()",
        sel = json!(block_sel)
    ))?;
    sealed_boot::press_enter(&mut rig.page)?;
    if !editor_visible(&mut rig)? {
        return Err(invalid("Enter never opened the focused event"));
    }
    let title_now = field_value(&mut rig, "title")?;
    check(
        &mut results,
        title_now == "Dragged out",
        "Enter on a focused event opens it",
    );
    fill_field(&mut rig, "endTime", "09:00")?;
    sealed_boot::click_sel(&mut rig.page, ".cal-editor [data-act=\"save\"]")?;
    let error_visible = sealed_boot::wait_until(
        &mut rig.page,
        "(()=>{const e=document.querySelector('.cal-error');if(!e)return false;const r=e.getBoundingClientRect();return r.width>0&&r.height>0})()",
        5_000,
    )?;
    let dur_kept = event_by_id(&mut rig, &dragged_id)?["dur"].as_str().unwrap_or("").to_string();
    check(
        &mut results,
        error_visible && dur_kept == "PT1H30M",
        "an end before the start is refused, and nothing is saved",
    );
    fill_field(&mut rig, "endTime", "12:00")?;
    fill_field(&mut rig, "title", "Renamed")?;
    fill_field(&mut rig, "notes", "Bring the plan")?;
    sealed_boot::click_sel(&mut rig.page, ".cal-editor [data-act=\"save\"]")?;
    if !editor_gone(&mut rig)? {
        return Err(invalid("the editor never closed after the edit"));
    }
    let renamed = event_by_id(&mut rig, &dragged_id)?;
    check(
        &mut results,
        renamed["title"].as_str() == Some("Renamed")
            && renamed["dur"].as_str() == Some("PT2H")
            && renamed["notes"].as_str() == Some("Bring the plan"),
        format!(
            "the edit is saved ({}, {})",
            renamed["title"].as_str().unwrap_or(""),
            renamed["dur"].as_str().unwrap_or("")
        ),
    );
    rig.page.evaluate("(()=>{window.bento.store.undo();return true})()")?;
    let undone = event_by_id(&mut rig, &dragged_id)?["title"].as_str().unwrap_or("").to_string();
    check(
        &mut results,
        undone == "Dragged out",
        "one undo takes the whole edit back",
    );

    h("move and resize by dragging");
    load(
        &mut rig,
        &[json!({"id":"e-ny","uid":"ny@x","title":"New York call","start":"2026-12-03T04:00","tz":"America/New_York","dur":"PT1H","allDay":false,"seq":0})],
    )?;
    mode(&mut rig, "week")?;
    let b0 = box_of(&mut rig, ".cal-block[data-ev=\"e-ny\"]")?;
    let fri = box_of(&mut rig, ".cal-daycol[data-day=\"2026-12-04\"]")?;
    let thu = box_of(&mut rig, ".cal-daycol[data-day=\"2026-12-03\"]")?;
    let drawn_at = b0["y"].as_f64().unwrap_or(0.0) - thu["y"].as_f64().unwrap_or(0.0);
    check(
        &mut results,
        (drawn_at - 10.0 * HOUR).abs() < 3.0,
        "04:00 in New York is drawn at 10:00 in Berlin",
    );
    let b0_x = b0["x"].as_f64().unwrap_or(0.0);
    let b0_y = b0["y"].as_f64().unwrap_or(0.0);
    let b0_w = b0["width"].as_f64().unwrap_or(0.0);
    drag(
        &mut rig,
        b0_x + 20.0,
        b0_y + 10.0,
        fri["x"].as_f64().unwrap_or(0.0) + 20.0,
        b0_y + 10.0 + 1.5 * HOUR,
    )?;
    let moved = event_by_id(&mut rig, "e-ny")?;
    let b1 = box_of(&mut rig, ".cal-block[data-ev=\"e-ny\"]")?;
    let b1_x = b1["x"].as_f64().unwrap_or(0.0);
    let b1_y = b1["y"].as_f64().unwrap_or(0.0);
    check(
        &mut results,
        moved["start"].as_str() == Some("2026-12-04T05:30")
            && moved["tz"].as_str() == Some("America/New_York")
            && moved["dur"].as_str() == Some("PT1H"),
        format!(
            "moved one day and 1:30 later, still New York's clock ({} {} {})",
            moved["start"].as_str().unwrap_or(""),
            moved["tz"].as_str().unwrap_or(""),
            moved["dur"].as_str().unwrap_or("")
        ),
    );
    let dx = b1_x - b0_x;
    let dy = b1_y - b0_y - 1.5 * HOUR;
    check(
        &mut results,
        dx > b0_w / 2.0 && dy.abs() < 3.0,
        format!("and the block is really drawn there ({}, {} px)", dx.round() as i64, dy.round() as i64),
    );
    drag(
        &mut rig,
        b1_x + 20.0,
        b1_y + b1["height"].as_f64().unwrap_or(0.0) - 2.0,
        b1_x + 20.0,
        b1_y + b1["height"].as_f64().unwrap_or(0.0) - 2.0 + HOUR,
    )?;
    let resized = event_by_id(&mut rig, "e-ny")?;
    let b2 = box_of(&mut rig, ".cal-block[data-ev=\"e-ny\"]")?;
    let grew = b2["height"].as_f64().unwrap_or(0.0) - b1["height"].as_f64().unwrap_or(0.0);
    check(
        &mut results,
        resized["dur"].as_str() == Some("PT2H")
            && resized["start"].as_str() == Some("2026-12-04T05:30")
            && (grew - HOUR).abs() < 3.0,
        format!(
            "dragging its lower edge an hour makes it an hour longer ({}, {} px)",
            resized["dur"].as_str().unwrap_or(""),
            grew.round() as i64
        ),
    );
    rig.drain();

    h("one date of a series");
    load(
        &mut rig,
        &[json!({"id":"e-s","uid":"s@x","title":"Series","start":"2026-11-30T09:00","tz":"Europe/Berlin","dur":"PT1H","allDay":false,"seq":0,"rrule":"FREQ=DAILY;COUNT=5"})],
    )?;
    mode(&mut rig, "week")?;
    let thu_block = box_of(&mut rig, ".cal-daycol[data-day=\"2026-12-03\"] .cal-block")?;
    let thu_x = thu_block["x"].as_f64().unwrap_or(0.0);
    let thu_y = thu_block["y"].as_f64().unwrap_or(0.0);
    drag(&mut rig, thu_x + 20.0, thu_y + 10.0, thu_x + 20.0, thu_y + 10.0 + 2.0 * HOUR)?;
    if !sealed_boot::wait_until(&mut rig.page, "!!document.querySelector('.cal-ask')", 5_000)? {
        return Err(invalid("the series question never appeared"));
    }
    sealed_boot::press(&mut rig.page, "Escape")?;
    sealed_boot::sleep_ms(100);
    let back = box_of(&mut rig, ".cal-daycol[data-day=\"2026-12-03\"] .cal-block")?;
    let series0 = event_by_id(&mut rig, "e-s")?;
    check(
        &mut results,
        series0["overrides"].as_object().map(|m| m.len() as i64).unwrap_or(0) == 0
            && (back["y"].as_f64().unwrap_or(0.0) - thu_y).abs() < 1.0,
        "dismissing the question changes nothing, and the block goes back",
    );
    drag(&mut rig, thu_x + 20.0, thu_y + 10.0, thu_x + 20.0, thu_y + 10.0 + 2.0 * HOUR)?;
    if !sealed_boot::wait_until(&mut rig.page, "!!document.querySelector('.cal-ask')", 5_000)? {
        return Err(invalid("the series question never appeared again"));
    }
    sealed_boot::click_sel(&mut rig.page, ".cal-ask [data-choice=\"one\"]")?;
    sealed_boot::sleep_ms(100);
    let series = event_by_id(&mut rig, "e-s")?;
    let overrides = series["overrides"].as_object().cloned().unwrap_or_default();
    let first_override = overrides.values().next().cloned().unwrap_or(Value::Null);
    check(
        &mut results,
        series["start"].as_str() == Some("2026-11-30T09:00")
            && overrides.len() == 1
            && first_override["start"].as_str() == Some("2026-12-03T11:00"),
        format!("\"This event\" writes one override and leaves the series alone ({})", j(&json!(series["overrides"]))),
    );
    rig.drain();

    h("an untrusted .ics");
    load(&mut rig, &[])?;
    set_ics_file(&mut rig, "<img src=x onerror=window.PWNED=4>.ics", &ics_hostile())?;
    if !sealed_boot::wait_until(
        &mut rig.page,
        "window.bento.doc.calendars.some((c)=>c.events.length)",
        8_000,
    )? {
        return Err(invalid("the hostile import never landed"));
    }
    let hostile = events(&mut rig)?
        .as_array()
        .and_then(|items| items.first())
        .cloned()
        .unwrap_or(Value::Null);
    check(
        &mut results,
        hostile["title"].as_str() == Some(&format!("{PWN}title"))
            && hostile["notes"].as_str().unwrap_or("").contains("<script>"),
        "control: the markup really arrived in the event",
    );
    for m in ["month", "week", "agenda"] {
        mode(&mut rig, m)?;
        let seen = rig
            .page
            .evaluate("document.querySelector('.cal-stage [data-ev] .cal-ev-title, .cal-stage [data-ev]')?.textContent ?? ''")?
            .as_str()
            .unwrap_or("")
            .to_string();
        let made = made_elements(&mut rig, "")?;
        check(
            &mut results,
            seen.contains(&format!("{PWN}title")) && made == 0,
            format!("{m}: the title is shown as its characters, and made no element ({made})"),
        );
    }
    sealed_boot::click_sel(&mut rig.page, ".cal-stage [data-ev]")?;
    if !editor_visible(&mut rig)? {
        return Err(invalid("the hostile event dialog never opened"));
    }
    let shown_title = field_value(&mut rig, "title")?;
    let shown_notes = field_value(&mut rig, "notes")?;
    let shown_place = field_value(&mut rig, "location")?;
    let people = rig.page.evaluate(
        "[...document.querySelectorAll('.cal-person-name')].map((el)=>el.textContent.trim())",
    )?;
    let people: Vec<String> = people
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
        shown_title == format!("{PWN}title")
            && shown_notes.contains("<script>window.PWNED=2</script>")
            && shown_place == format!("{PWN}place")
            && people.iter().any(|x| x.contains("<b>bold</b>")),
        format!("the dialog shows them all as text ({})", j(&json!(people))),
    );
    let editor_elements = rig
        .page
        .evaluate("document.querySelectorAll('.cal-editor img, .cal-editor script, .cal-editor b').length")?
        .as_i64()
        .unwrap_or(-1);
    check(
        &mut results,
        editor_elements == 0,
        "and the dialog made no element from them",
    );
    sealed_boot::press(&mut rig.page, "Escape")?;
    sealed_boot::sleep_ms(200);
    rig.drain();
    let pwned = rig.page.evaluate("typeof window.PWNED")?;
    let popups: Vec<String> = browser
        .page_target_urls()?
        .into_iter()
        .filter(|url| !baseline.iter().any(|known| known == url))
        .collect();
    check(
        &mut results,
        pwned.as_str() == Some("undefined") && rig.requests.is_empty() && popups.is_empty(),
        format!(
            "nothing ran, was requested or opened ({})",
            j(&json!(rig.requests))
        ),
    );

    // The names.
    fn made_count(rig: &mut Rig) -> io::Result<i64> {
        made_elements(rig, ", #app a[href]")
    }
    let file_name = "<img src=x onerror=window.PWNED=5>.ics";
    set_ics_file(
        &mut rig,
        file_name,
        "BEGIN:VCALENDAR\r\nEND:VCALENDAR\r\n",
    )?;
    if !sealed_boot::wait_until(
        &mut rig.page,
        &format!(
            "(document.querySelector('.cal-notes')?.textContent ?? '').includes({})",
            json!(file_name)
        ),
        8_000,
    )? {
        return Err(invalid("the hostile file name never appeared in the import notes"));
    }
    check(
        &mut results,
        made_count(&mut rig)? == 0,
        "a file name that is markup is shown in the import notes as its characters",
    );
    rig.page.evaluate(&format!(
        "(()=>{{window.bento.store.commit((d)=>{{d.calendars[0].name={name}}});return true}})()",
        name = json!(format!("{PWN}cal"))
    ))?;
    mode(&mut rig, "agenda")?;
    let names = rig.page.evaluate(
        "(()=>({side:document.querySelector('.cal-cal-name')?.textContent,agenda:document.querySelector('.cal-ag-cal')?.textContent}))()",
    )?;
    let want_cal = format!("{PWN}cal");
    check(
        &mut results,
        names["side"].as_str() == Some(want_cal.as_str())
            && names["agenda"].as_str() == Some(want_cal.as_str())
            && made_count(&mut rig)? == 0,
        format!(
            "so is a calendar name, in the sidebar and the agenda ({})",
            j(&names)
        ),
    );
    sealed_boot::click_sel(&mut rig.page, ".cal-stage [data-ev]")?;
    if !editor_visible(&mut rig)? {
        return Err(invalid("the event dialog never opened for the calendar name"));
    }
    let picked = rig
        .page
        .evaluate("document.querySelector('.cal-editor [data-field=\"calendar\"] option')?.textContent ?? ''")?
        .as_str()
        .unwrap_or("")
        .to_string();
    sealed_boot::press(&mut rig.page, "Escape")?;
    sealed_boot::click_sel(&mut rig.page, "[data-act=\"export\"]")?;
    let item = rig
        .page
        .evaluate(
            "(()=>{const items=[...document.querySelectorAll('.cal-menu [data-act^=\"export-\"]')];return items.length?items[items.length-1].textContent:''})()",
        )?
        .as_str()
        .unwrap_or("")
        .to_string();
    check(
        &mut results,
        picked == want_cal && item == want_cal && made_count(&mut rig)? == 0,
        "and in the event dialog and the export menu",
    );
    // Export the hostile-named calendar: the file name drops the markup.
    let export_item_sel = ".cal-menu [data-act^=\"export-\"]";
    let items_count = sealed_boot::count_at(&mut rig.page, export_item_sel)?;
    if items_count == 0 {
        return Err(invalid("no export menu item to click"));
    }
    sealed_boot::click_nth(&mut rig.page, export_item_sel, items_count - 1)?;
    let (saved_name, _saved_text) = wait_export(&mut rig, &dl_dir, &mut seen_exports, 15)?;
    let markup = saved_name
        .chars()
        .any(|ch| "<>\"=:/\\".contains(ch));
    check(
        &mut results,
        !markup && saved_name.ends_with(".ics"),
        format!(
            "and the exported file's name drops the markup characters ({saved_name})"
        ),
    );
    let inside = rig.page.evaluate(
        "(()=>({names:window.bento.doc.calendars.map((c)=>c.name)}))()",
    )?;
    let inside_names: Vec<String> = inside["names"]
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
        ics_hostile().contains("X-WR-CALNAME:")
            && inside_names.len() == 1
            && inside_names.first().map(String::as_str) == Some(want_cal.as_str()),
        "the calendar name inside the imported .ics (control: it has one) made no calendar and renamed none",
    );
    sealed_boot::sleep_ms(200);
    rig.drain();
    let pwned = rig.page.evaluate("typeof window.PWNED")?;
    let popups: Vec<String> = browser
        .page_target_urls()?
        .into_iter()
        .filter(|url| !baseline.iter().any(|known| known == url))
        .collect();
    check(
        &mut results,
        pwned.as_str() == Some("undefined") && rig.requests.is_empty() && popups.is_empty(),
        format!(
            "still nothing ran, was requested or opened ({})",
            j(&json!(rig.requests))
        ),
    );

    h("export and import");
    let two = [
        json!({"id":"e-1","uid":"one@x","title":"Plain; with, marks","start":"2026-12-03T10:00","tz":"America/New_York","dur":"PT1H30M","allDay":false,"seq":2,"location":"Here","notes":"Line one\nLine two"}),
        json!({"id":"e-2","uid":"two@x","title":"Weekly","start":"2026-12-01T09:00","tz":"Europe/Berlin","dur":"PT30M","allDay":false,"seq":0,"rrule":"FREQ=WEEKLY;BYDAY=TU"}),
        json!({"id":"e-3","uid":"three@x","title":"Two days off","start":"2026-12-05","tz":"","dur":"P2D","allDay":true,"seq":0}),
    ];
    let essence = |list: &Value| -> String {
        let mut rows: Vec<String> = list
            .as_array()
            .map(|items| {
                items
                    .iter()
                    .map(|e| {
                        json!([
                            e["uid"].clone(), e["title"].clone(), e["start"].clone(), e["tz"].clone(),
                            e["dur"].clone(), e["allDay"].clone(), e["seq"].clone(),
                            e["rrule"].as_str().unwrap_or("").to_string(),
                            e["location"].as_str().unwrap_or("").to_string(),
                            e["notes"].as_str().unwrap_or("").to_string(),
                        ])
                        .to_string()
                    })
                    .collect()
            })
            .unwrap_or_default();
        rows.sort();
        json!(rows).to_string()
    };
    load(&mut rig, &two)?;
    let before = essence(&events(&mut rig)?);
    sealed_boot::click_sel(&mut rig.page, "[data-act=\"export\"]")?;
    sealed_boot::click_sel(&mut rig.page, "[data-act=\"export-all\"]")?;
    let (file_name, text) = wait_export(&mut rig, &dl_dir, &mut seen_exports, 15)?;
    check(
        &mut results,
        file_name.ends_with(".ics")
            && text.contains("BEGIN:VCALENDAR")
            && text.contains("TZID=America/New_York"),
        format!("Export writes a calendar file ({file_name}, {} bytes)", text.len()),
    );
    load(&mut rig, &[])?;
    set_ics_file(&mut rig, "back.ics", &text)?;
    if !sealed_boot::wait_until(
        &mut rig.page,
        "window.bento.doc.calendars.some((c)=>c.events.length)",
        8_000,
    )? {
        return Err(invalid("the round-trip import never landed"));
    }
    let after = essence(&events(&mut rig)?);
    check(
        &mut results,
        after == before,
        format!(
            "importing it gives the same three events ({})",
            if after == before { "equal".to_string() } else { format!("{after} / {before}") }
        ),
    );
    rig.drain();

    h("dark theme");
    mode(&mut rig, "week")?;
    let paint = |rig: &mut Rig| -> io::Result<Value> {
        rig.page.evaluate(
            r#"(()=>{
        const rgb=(s)=>{const c=document.createElement('canvas');c.width=c.height=1;const g=c.getContext('2d');g.fillStyle=s;g.fillRect(0,0,1,1);return Array.from(g.getImageData(0,0,1,1).data)};
        const behind=(e)=>{for(;e;e=e.parentElement){const c=rgb(getComputedStyle(e).backgroundColor);if(c[3]===255)return c}return [255,255,255,255]};
        const lum=(c)=>{const [r,g,b]=c.slice(0,3).map((v)=>{v/=255;return v<=0.03928?v/12.92:((v+0.055)/1.055)**2.4});return 0.2126*r+0.7152*g+0.0722*b};
        const out={stage:behind(document.querySelector('.cal-stage')).slice(0,3),ratios:{}};
        for(const q of ['.cal-period','.cal-hourlabel','.cal-block .cal-ev-title','.cal-block .cal-ev-time']){
          const e=document.querySelector(q);
          if(!e){out.ratios[q]=0;continue}
          const a=lum(rgb(getComputedStyle(e).color)),b=lum(behind(e));
          out.ratios[q]=Math.round(((Math.max(a,b)+0.05)/(Math.min(a,b)+0.05))*100)/100;
        }
        return out
    })()"#,
        )
    };
    let theme = |rig: &mut Rig, color_scheme: &str| -> io::Result<Value> {
        rig.page.command(
            "Emulation.setEmulatedMedia",
            json!({"features":[{"name":"prefers-color-scheme","value":color_scheme}]}),
        )?;
        sealed_boot::sleep_ms(300);
        paint(rig)
    };
    let light = theme(&mut rig, "light")?;
    let dark = theme(&mut rig, "dark")?;
    let light_stage = light["stage"].as_array().cloned().unwrap_or_default();
    let dark_stage = dark["stage"].as_array().cloned().unwrap_or_default();
    let light_red = light_stage.first().and_then(|v| v.as_f64()).unwrap_or(0.0);
    let dark_red = dark_stage.first().and_then(|v| v.as_f64()).unwrap_or(0.0);
    check(
        &mut results,
        light_red > 200.0 && dark_red < 80.0,
        format!(
            "the grid is light in the light theme and dark in the dark one ({}, {})",
            j(&json!(light["stage"])),
            j(&json!(dark["stage"]))
        ),
    );
    for (name, t) in [("light", &light), ("dark", &dark)] {
        let ratios = t["ratios"].as_object().cloned().unwrap_or_default();
        let all_ok = ratios.values().all(|r| r.as_f64().unwrap_or(0.0) >= 4.5);
        check(
            &mut results,
            all_ok,
            format!(
                "{name}: text has at least 4.5:1 contrast ({})",
                j(&json!(t["ratios"]))
            ),
        );
    }

    h("phone width");
    rig.page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":390,"height":800,"deviceScaleFactor":1,"mobile":false}),
    )?;
    sealed_boot::sleep_ms(300);
    for m in ["month", "week", "agenda"] {
        mode(&mut rig, m)?;
        let w = rig.page.evaluate(
            r#"(()=>{
        const r=document.querySelector('.cal-bar').getBoundingClientRect();
        const out=Array.from(document.querySelectorAll('.cal-bar button')).filter((b)=>{const q=b.getBoundingClientRect();return q.width&&(q.right>innerWidth+1||q.left<-1)}).length;
        return {page:document.documentElement.scrollWidth,bar:r.right,out}
    })()"#,
        )?;
        check(
            &mut results,
            w["page"].as_f64().unwrap_or(0.0) <= 390.0
                && w["bar"].as_f64().unwrap_or(0.0) <= 391.0
                && w["out"].as_i64() == Some(0),
            format!(
                "{m}: no sideways page scroll, and every toolbar button is on screen ({})",
                j(&w)
            ),
        );
    }
    sealed_boot::click_sel(&mut rig.page, "[data-act=\"new\"]")?;
    if !editor_visible(&mut rig)? {
        return Err(invalid("the phone dialog never opened"));
    }
    let fit = box_of(&mut rig, ".cal-editor")?;
    let fit_ok = fit["x"].as_f64().unwrap_or(0.0) >= 0.0
        && fit["x"].as_f64().unwrap_or(0.0) + fit["width"].as_f64().unwrap_or(0.0) <= 391.0
        && fit["y"].as_f64().unwrap_or(0.0) >= 0.0
        && fit["y"].as_f64().unwrap_or(0.0) + fit["height"].as_f64().unwrap_or(0.0) <= 801.0;
    check(
        &mut results,
        fit_ok,
        format!("the dialog fits ({})", j(&fit)),
    );
    fill_field(&mut rig, "title", "From a phone")?;
    rig.page.evaluate(
        "(()=>{const e=document.querySelector('.cal-editor [data-act=\"save\"]');if(e)e.scrollIntoViewIfNeeded();return true})()",
    )?;
    sealed_boot::click_sel(&mut rig.page, ".cal-editor [data-act=\"save\"]")?;
    if !editor_gone(&mut rig)? {
        return Err(invalid("the phone dialog never closed after saving"));
    }
    let created = events(&mut rig)?
        .as_array()
        .map(|items| {
            items
                .iter()
                .any(|e| e["title"].as_str() == Some("From a phone"))
        })
        .unwrap_or(false);
    check(
        &mut results,
        created,
        "and creating an event works there",
    );

    rig.drain();
    let popups: Vec<String> = browser
        .page_target_urls()?
        .into_iter()
        .filter(|url| !baseline.iter().any(|known| known == url))
        .collect();
    check(
        &mut results,
        rig.requests.is_empty() && popups.is_empty(),
        format!(
            "the whole run made no request and opened nothing ({})",
            j(&json!(rig.requests))
        ),
    );
    check(
        &mut results,
        rig.errors.is_empty(),
        format!("no page error ({})", j(&json!(rig.errors))),
    );

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    println!();
    println!("{passed}/{} checks passed", results.len());
    if machine {
        println!(
            "{}",
            json!({"command":"test-mail-calendar-browser","passed":passed,"checks":results.len(),"failures":results.len()-passed})
        );
    }
    if passed != results.len() {
        return Err(invalid("mail calendar checks failed"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_mail_calendar_pins_the_complete_original() {
        let source = fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../scripts/test-mail-calendar-browser.mjs"
        ))
        .unwrap();
        let normalized = source.replace("\r\n", "\n");
        assert_eq!(format!("{:x}", Sha256::digest(normalized.as_bytes())), PIN);
        assert!(handles("test-mail-calendar-browser"));
        assert!(!handles("test-mail-calendar-browser-extra"));
    }
}
