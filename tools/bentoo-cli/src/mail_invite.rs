// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native counterpart of bento/mail's invitation-card browser rig. The
//! original wrapper is pinned; every invitation row is driven through the
//! packaged shell over CDP with the frozen MIME reference oracle building the
//! messages in the page, under the Europe/Berlin clock the card is written for.
use crate::browser::{Browser, Page};
use crate::sealed_boot::{self};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path};

const SOURCE: &str = "scripts/test-mail-invite-browser.mjs";
const PIN: &str = "faf8aa0f23689f0194cfb6ef0462ba0d93fe6784c2eb8a3c8963cdf6e05d9379";
const SHELL: &str = "mail/dist-single/Bento_Mail.bento.html";
const ORG: &str = "chidi@example.com";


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
            "mail invite original source changed; review its complete body before updating the pin",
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

/// The iCalendar body the original builds, with its exact CRLF folding.
struct Ics<'a> {
    from: &'a str,
    name: &'a str,
    method: &'a str,
    start: &'a str,
    seq: i64,
    title: &'a str,
    place: &'a str,
    notes: Option<&'a str>,
    rule: Option<&'a str>,
    one_date: Option<&'a str>,
    org_name: &'a str,
    org: &'a str,
}

impl Default for Ics<'static> {
    fn default() -> Self {
        Self {
            from: ORG,
            name: "Chidi",
            method: "REQUEST",
            start: "20261203T100000",
            seq: 0,
            title: "Planning",
            place: "Room 4",
            notes: None,
            rule: None,
            one_date: None,
            org_name: "Chidi",
            org: ORG,
        }
    }
}

fn ics(o: &Ics<'_>) -> String {
    let mut lines = vec![
        "BEGIN:VCALENDAR".to_string(),
        "VERSION:2.0".to_string(),
        "PRODID:-//x//EN".to_string(),
        format!("METHOD:{}", o.method),
        "BEGIN:VEVENT".to_string(),
        "UID:ev-1@example.com".to_string(),
        "DTSTAMP:20261201T080000Z".to_string(),
        format!("DTSTART;TZID=Europe/Berlin:{}", o.start),
        "DURATION:PT1H".to_string(),
        format!("SEQUENCE:{}", o.seq),
        format!("SUMMARY:{}", o.title),
        format!("LOCATION:{}", o.place),
    ];
    if let Some(notes) = o.notes {
        lines.push(format!("DESCRIPTION:{notes}"));
    }
    if let Some(rule) = o.rule {
        lines.push(format!("RRULE:{rule}"));
    }
    if let Some(one) = o.one_date {
        lines.push(format!("RECURRENCE-ID;TZID=Europe/Berlin:{one}"));
    }
    lines.push(format!(
        "ORGANIZER;CN={}:mailto:{}",
        o.org_name, o.org
    ));
    lines.push("ATTENDEE;PARTSTAT=NEEDS-ACTION:mailto:you@example.com".to_string());
    lines.push("END:VEVENT".to_string());
    lines.push("END:VCALENDAR".to_string());
    lines.push(String::new());
    lines.join("\r\n")
}

/// `mail(o)`: the invitation message, built in the page by the frozen MIME
/// reference the same way the original imports `buildMessage` from mime.ts.
fn mail_raw(page: &mut Page, o: &Ics<'_>) -> io::Result<String> {
    Ok(page
        .evaluate(&format!(
            "window.__mailRef.buildMessage({{from:{{name:{name},addr:{from}}},to:[{{name:'',addr:'you@example.com'}}],subject:'Invitation',text:'Please answer.',date:Date.UTC(2026,11,1),messageId:'inv@example.com',calendar:{{method:{method},text:{text}}}}})",
            name = json!(o.name),
            from = json!(o.from),
            method = json!(o.method),
            text = json!(ics(o)),
        ))?
        .as_str()
        .unwrap_or("")
        .to_string())
}

/// `stored(o)`: the event already in the calendar.
fn stored(overrides: &[(&str, Value)]) -> Value {
    let mut value = json!({
        "id": "e-mine", "uid": "ev-1@example.com", "title": "Planning",
        "start": "2026-12-03T10:00", "tz": "Europe/Berlin", "dur": "PT1H", "allDay": false,
        "seq": 0, "location": "Room 4",
        "organizer": {"addr": ORG, "name": "Chidi"},
        "attendees": [{"addr": "you@example.com", "name": "", "status": "accepted"}],
    });
    for (key, override_value) in overrides {
        value[key] = override_value.clone();
    }
    value
}

/// A mailbox with one message and these events in the first of two calendars;
/// the message open on its invitation card.
fn open(page: &mut Page, raw: &str, events: &[Value]) -> io::Result<()> {
    page.evaluate(&format!(
        "(()=>{{const raw={raw};const d=JSON.parse(window.bento.serialize());for(const f of d.folders)f.messages=[];d.folders.find((f)=>f.role==='inbox').messages.push({{id:'m-'+Math.random().toString(36).slice(2),raw,sum:window.__mailRef.summarize(raw),flags:{{seen:true}},labels:[],added:1}});d.calendars=[{{id:'c-home',name:'Home',color:'#3B82F6',tz:'Europe/Berlin',events:{events}}},{{id:'c-work',name:'Work',color:'#E5484D',tz:'Europe/Berlin',events:[]}}];window.bento.loadDoc(JSON.stringify(d));window.bento.show('mail');return true}})()",
        raw = json!(raw),
        events = json!(events)
    ))?;
    sealed_boot::click_sel(page, ".mv-row")?;
    if !sealed_boot::wait_until(page, "!!document.querySelector('.iv-card')", 8_000)? {
        return Err(invalid("the invitation card never appeared"));
    }
    Ok(())
}

fn state(page: &mut Page) -> io::Result<Value> {
    page.evaluate(
        "(()=>{const events=window.bento.doc.calendars.flatMap((c)=>c.events.map((e)=>({cal:c.id,title:e.title,start:e.start,notes:e.notes??'',place:e.location??'',rule:e.rrule??'',overrides:Object.keys(e.overrides??{}).length,mine:e.attendees?.find((a)=>a.addr==='you@example.com')?.status})));const drafts=(window.bento.doc.folders.find((f)=>f.role==='drafts')?.messages??[]).map((m)=>m.sum.subject);return {events,drafts}})()",
    )
}

fn click_button(page: &mut Page, selector: &str, name: &str) -> io::Result<()> {
    let expression = format!(
        "[...document.querySelectorAll({sel})].find((b)=>(b.textContent||'').trim()==={name})",
        sel = json!(selector),
        name = json!(name)
    );
    match sealed_boot::point_expr(page, &expression)? {
        Some((x, y)) => {
            sealed_boot::mouse_click(page, x, y)?;
            sealed_boot::sleep_ms(30);
            Ok(())
        }
        None => Err(invalid(format!("missing button {name} in {selector}"))),
    }
}

fn dialog(page: &mut Page) -> io::Result<Value> {
    page.evaluate(
        "(()=>{const d=document.querySelector('.iv-confirm');return d?{text:d.textContent,lines:Array.from(d.querySelectorAll('.iv-change')).map((n)=>n.textContent)}:null})()",
    )
}

fn texts_at(page: &mut Page, selector: &str) -> io::Result<Vec<String>> {
    let value = page.evaluate(&format!(
        "[...document.querySelectorAll({sel})].map((el)=>el.textContent.trim())",
        sel = json!(selector)
    ))?;
    Ok(value
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default())
}

fn escape_key(page: &mut Page) -> io::Result<()> {
    sealed_boot::press(page, "Escape")
}

/// The http(s) requests this page made (all blocked and recorded), plus any
/// WebSocket the page tried to open.
fn requests_made(page: &mut Page) -> io::Result<Vec<String>> {
    let mut requests: Vec<String> = page
        .take_events()
        .iter()
        .filter(|event| event["method"] == "Network.requestWillBeSent")
        .filter_map(|event| {
            event["params"]["request"]["url"]
                .as_str()
                .map(str::to_string)
        })
        .collect();
    let sockets = page.evaluate(
        "(()=>{const s=window.__nativeBlockedWebSockets||[];window.__nativeBlockedWebSockets=[];return s})()",
    )?;
    if let Some(items) = sockets.as_array() {
        requests.extend(items.iter().filter_map(|item| item.as_str().map(str::to_string)));
    }
    Ok(requests)
}

fn drain_errors(page: &mut Page, errors: &mut Vec<String>) {
    for event in page.take_events() {
        if event["method"] == "Runtime.exceptionThrown" {
            let details = &event["params"]["exceptionDetails"];
            errors.push(
                details["exception"]["description"]
                    .as_str()
                    .or_else(|| details["text"].as_str())
                    .unwrap_or("exception")
                    .to_string(),
            );
        }
    }
}

pub fn handles(command: &str) -> bool {
    command == "test-mail-invite-browser"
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
    let shell_path = root.join(SHELL);
    let oracle = crate::mail_oracle::reference_oracle(root)?;
    let browser = Browser::launch()?;
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Page.bringToFront", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.set_mock_routes(vec![])?;
    page.command(
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source": oracle}),
    )?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1440,"height":1000,"deviceScaleFactor":1,"mobile":false}),
    )?;
    page.command("Emulation.setTimezoneOverride", json!({"timezoneId":"Europe/Berlin"}))?;
    page.command("Emulation.setLocaleOverride", json!({"locale":"en-GB"}))?;
    page.set_auto_dismiss_dialogs(true);
    page.command("Page.navigate", json!({"url": sealed_boot::file_url(&shell_path)?}))?;
    if !sealed_boot::wait_until(&mut page, "!!window.bento?.doc", 15_000)? {
        return Err(invalid("mail invite boot did not reach a document"));
    }
    page.evaluate("(()=>{localStorage.setItem('bento-mail-from','You <you@example.com>');return true})()")?;
    // The launch tab (about:blank) and this page are the baseline; anything
    // beyond them at the end is a popup.
    let baseline = browser.page_target_urls()?;
    let mut errors: Vec<String> = vec![];
    let mut results: Vec<(bool, String)> = vec![];
    let j = |value: &Value| value.to_string();

    h("a new invitation");
    for (button, status, subject, n) in [
        ("Accept", "accepted", "Accepted: Planning", 1),
        ("Maybe", "tentative", "Tentative: Planning", 1),
        ("Decline", "none", "Declined: Planning", 0),
    ] {
        let raw = mail_raw(&mut page, &Ics {
                ..Default::default()
             })?;
        open(&mut page, &raw, &[])?;
        let s0 = state(&mut page)?;
        if button == "Accept" {
            check(
                &mut results,
                s0["events"].as_array().map(|items| items.len() as i64) == Some(0)
                    && s0["drafts"].as_array().map(|items| items.len() as i64) == Some(0),
                "opening the invitation adds nothing",
            );
            let card = page
                .evaluate("document.querySelector('.iv-card')?.textContent ?? ''")?
                .as_str()
                .unwrap_or("")
                .to_string();
            check(
                &mut results,
                card.contains(&format!("Chidi <{ORG}>"))
                    && card.contains(&format!("says it is from {ORG}"))
                    && card.contains("The sender is not verified."),
                "the card shows the organiser's address and says the sender is not verified",
            );
        }
        click_button(&mut page, ".iv-card .iv-btn", button)?;
        sealed_boot::sleep_ms(150);
        let s = state(&mut page)?;
        let events_len = s["events"].as_array().map(|items| items.len() as i64).unwrap_or(-1);
        let mine = s["events"]
            .as_array()
            .and_then(|items| items.first())
            .and_then(|event| event["mine"].as_str())
            .unwrap_or("")
            .to_string();
        let drafts = j(&s["drafts"]);
        let dialog_none = dialog(&mut page)?.is_null();
        let expected_mine = if status == "none" { "" } else { status };
        check(
            &mut results,
            events_len == n
                && (n == 0 || mine == expected_mine)
                && drafts == j(&json!([subject]))
                && dialog_none,
            format!(
                "{button}: one click, {} and the reply draft ({drafts})",
                if n == 0 { "no event" } else { "the event" }
            ),
        );
    }

    h("an update to an event already in the calendar");
    let update = mail_raw(&mut page, &Ics {
            seq: 2,
            start: "20261203T140000",
            place: "Room 9",
            ..Default::default()
         })?;
    let mine = stored(&[("notes", json!("my own note"))]);
    let expect = [
        "Starts: 2026-12-03T10:00 → 2026-12-03T14:00",
        "Where: Room 4 → Room 9",
        "Notes: my own note → (empty)",
    ];
    open(&mut page, &update, std::slice::from_ref(&mine))?;
    let before = state(&mut page)?;
    let on_card = texts_at(&mut page, ".iv-diff .iv-change")?;
    let mut on_sorted = on_card.clone();
    on_sorted.sort();
    let mut expect_sorted = expect.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    expect_sorted.sort();
    check(
        &mut results,
        on_sorted == expect_sorted,
        format!(
            "the card lists every change before any click, the person's own note included ({})",
            j(&json!(on_card))
        ),
    );
    click_button(&mut page, ".iv-card .iv-btn", "Accept")?;
    let d1 = dialog(&mut page)?;
    let lines_sorted = {
        let mut lines: Vec<String> = d1["lines"]
            .as_array()
            .map(|items| {
                items
                    .iter()
                    .filter_map(|item| item.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        lines.sort();
        lines
    };
    check(
        &mut results,
        !d1.is_null()
            && lines_sorted == expect_sorted
            && d1["text"].as_str().unwrap_or("").contains("The sender is not verified.")
            && state(&mut page)? == before,
        "Accept asks first, with the same list and the sender warning, and has changed nothing",
    );
    escape_key(&mut page)?;
    check(
        &mut results,
        dialog(&mut page)?.is_null() && state(&mut page)? == before,
        "Esc: nothing changed",
    );
    click_button(&mut page, ".iv-card .iv-btn", "Accept")?;
    click_button(&mut page, ".iv-confirm button", "Change")?;
    sealed_boot::sleep_ms(150);
    let s2 = state(&mut page)?;
    let first = s2["events"].as_array().and_then(|items| items.first()).cloned().unwrap_or(Value::Null);
    check(
        &mut results,
        s2["events"].as_array().map(|items| items.len() as i64) == Some(1)
            && first["start"].as_str() == Some("2026-12-03T14:00")
            && first["place"].as_str() == Some("Room 9")
            && s2["drafts"].as_array().map(|items| items.len() as i64) == Some(1),
        format!("the second click applies it ({})", j(&s2["events"])),
    );
    page.evaluate("(()=>{window.bento.store.undo();return true})()")?;
    check(
        &mut results,
        state(&mut page)? == before,
        "and one undo takes back the event and the reply together",
    );

        let raw = mail_raw(&mut page, &Ics { from: ORG, name: "Chidi", ..Default::default() })?;
    open(&mut page, &raw, &[stored(&[])], )?;
    check(
        &mut results,
        sealed_boot::count_at(&mut page, ".iv-diff")? == 0,
        "control: the same version, with nothing different, lists no change",
    );
    click_button(&mut page, ".iv-card .iv-btn", "Maybe")?;
    sealed_boot::sleep_ms(150);
    let s3 = state(&mut page)?;
    let s3_first = s3["events"].as_array().and_then(|items| items.first()).cloned().unwrap_or(Value::Null);
    check(
        &mut results,
        dialog(&mut page)?.is_null() && s3_first["mine"].as_str() == Some("tentative"),
        "and changing only the answer does not ask",
    );
        let raw = mail_raw(&mut page, &Ics { from: ORG, name: "Chidi", ..Default::default() })?;
    open(&mut page, &raw, &[stored(&[])], )?;
    page.evaluate("(()=>{const el=document.querySelector('.iv-pick');if(!el)throw new Error('missing .iv-pick');el.value='c-work';el.dispatchEvent(new Event('change',{bubbles:true}));return true})()")?;
    click_button(&mut page, ".iv-card .iv-btn", "Accept")?;
    let d2 = dialog(&mut page)?;
    let d2_first = d2["lines"]
        .as_array()
        .and_then(|items| items.first())
        .and_then(|line| line.as_str())
        .unwrap_or("")
        .to_string();
    let s_cal = state(&mut page)?;
    let s_cal_first = s_cal["events"].as_array().and_then(|items| items.first()).cloned().unwrap_or(Value::Null);
    check(
        &mut results,
        d2_first == "Moves from Home to Work"
            && s_cal_first["cal"].as_str() == Some("c-home"),
        format!(
            "choosing another calendar says it moves the event ({d2_first})"
        ),
    );
    click_button(&mut page, ".iv-confirm button", "Change")?;
    sealed_boot::sleep_ms(150);
    let cals = state(&mut page)?["events"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|event| event["cal"].as_str())
                .collect::<Vec<_>>()
                .join(",")
        })
        .unwrap_or_default();
    check(
        &mut results,
        cals == "c-work",
        "and then it does",
    );
        let raw = mail_raw(&mut page, &Ics { from: ORG, name: "Chidi", ..Default::default() })?;
    open(&mut page, &raw, &[stored(&[]), stored(&[("id", json!("e-two"))])], )?;
    click_button(&mut page, ".iv-card .iv-btn", "Accept")?;
    let d_two = dialog(&mut page)?;
    let d_two_has = d_two["lines"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|line| line.as_str())
                .any(|line| line.contains("Replaces 2 copies with one"))
        })
        .unwrap_or(false);
    check(
        &mut results,
        d_two_has,
        "two stored copies: it says they become one",
    );
    escape_key(&mut page)?;
        let raw = mail_raw(&mut page, &Ics { from: ORG, name: "Chidi", ..Default::default() })?;
    open(&mut page, &raw, &[stored(&[])], )?;
    click_button(&mut page, ".iv-card .iv-btn", "Decline")?;
    let d3 = dialog(&mut page)?;
    let d3_lines = d3["lines"].as_array().cloned().unwrap_or_default();
    let d3_first = d3_lines
        .first()
        .and_then(|line| line.as_str())
        .unwrap_or("")
        .to_string();
    check(
        &mut results,
        d3_lines.len() == 1
            && d3_first.starts_with("Removes \u{201c}Planning\u{201d} (")
            && d3_first.ends_with(") from Home")
            && state(&mut page)?["events"].as_array().map(|items| items.len() as i64) == Some(1),
        format!("declining an event you have says it removes it, first ({})", j(&d3["lines"])),
    );
    click_button(&mut page, ".iv-confirm button", "Remove")?;
    sealed_boot::sleep_ms(150);
    let s4 = state(&mut page)?;
    check(
        &mut results,
        s4["events"].as_array().map(|items| items.len() as i64) == Some(0)
            && s4["drafts"] == json!(["Declined: Planning"]),
        "and then removes it, with the reply",
    );

    h("the calendar changes while the dialog is open");
    open(&mut page, &update, std::slice::from_ref(&mine))?;
    click_button(&mut page, ".iv-card .iv-btn", "Accept")?;
    if !sealed_boot::wait_until(&mut page, "!!document.querySelector('.iv-confirm')", 5_000)? {
        return Err(invalid("the confirm dialog never appeared"));
    }
    page.evaluate(
        "(()=>{window.bento.store.commit((d)=>{d.calendars[0].events[0].notes='a newer note'});return true})()",
    )?;
    click_button(&mut page, ".iv-confirm button", "Change")?;
    sealed_boot::sleep_ms(150);
    let s5 = state(&mut page)?;
    let s5_first = s5["events"].as_array().and_then(|items| items.first()).cloned().unwrap_or(Value::Null);
    check(
        &mut results,
        s5_first["notes"].as_str() == Some("a newer note")
            && s5_first["start"].as_str() == Some("2026-12-03T10:00")
            && s5["drafts"].as_array().map(|items| items.len() as i64) == Some(0),
        format!("what was shown no longer holds, so nothing is done ({})", j(&s5["events"])),
    );

    h("a cancellation");
        let raw = mail_raw(&mut page, &Ics {
                method: "CANCEL",
                seq: 3,
                ..Default::default()
             })?;
    open(&mut page, &raw, &[stored(&[])], )?;
    let lines = texts_at(&mut page, ".iv-diff .iv-change")?;
    check(
        &mut results,
        lines.len() == 1 && lines.first().is_some_and(|line| line.starts_with("Removes \u{201c}Planning\u{201d}")),
        format!("the card says what it would remove ({})", j(&json!(lines))),
    );
    click_button(&mut page, ".iv-card .iv-btn", "Remove from calendar")?;
    let d4 = dialog(&mut page)?;
    let d4_lines: Vec<String> = d4["lines"]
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
        d4_lines == lines && state(&mut page)?["events"].as_array().map(|items| items.len() as i64) == Some(1),
        "the first click only asks",
    );
    escape_key(&mut page)?;
    check(
        &mut results,
        state(&mut page)?["events"].as_array().map(|items| items.len() as i64) == Some(1),
        "Esc keeps the event",
    );
    click_button(&mut page, ".iv-card .iv-btn", "Remove from calendar")?;
    click_button(&mut page, ".iv-confirm button", "Remove")?;
    sealed_boot::sleep_ms(150);
    check(
        &mut results,
        state(&mut page)?["events"].as_array().map(|items| items.len() as i64) == Some(0),
        "the second click removes it",
    );

    h("someone else");
    for method in ["REQUEST", "CANCEL"] {
                let raw = mail_raw(&mut page, &Ics {
                    method: if method == "CANCEL" { "CANCEL" } else { "REQUEST" },
                    seq: 9,
                    from: "mallory@evil.example",
                    org: ORG,
                    ..Default::default()
                })?;
        open(&mut page, &raw, &[stored(&[])], )?;
        let labels = texts_at(&mut page, ".iv-card .iv-btn")?;
        let text = page
            .evaluate("document.querySelector('.iv-card')?.textContent ?? ''")?
            .as_str()
            .unwrap_or("")
            .to_string();
        let acts = labels.iter().any(|label| {
            label == "Accept" || label == "Maybe" || label == "Decline" || label == "Remove"
        });
        check(
            &mut results,
            !acts
                && text.contains("not from the organiser")
                && text.contains("says it is from mallory@evil.example")
                && state(&mut page)?["events"].as_array().map(|items| items.len() as i64) == Some(1),
            format!(
                "{method} from another address: no button acts, and the real address is shown ({})",
                j(&json!(labels))
            ),
        );
    }

        let raw = mail_raw(&mut page, &Ics {
                seq: 9,
                from: "mallory@evil.example",
                org: "mallory@evil.example",
                start: "20261203T140000",
                ..Default::default()
            })?;
    open(&mut page, &raw, &[stored(&[])], )?;
    let labels = texts_at(&mut page, ".iv-card .iv-btn")?;
    let acts = labels.iter().any(|label| {
        label == "Accept" || label == "Maybe" || label == "Decline" || label == "Remove"
    });
    let self_named = state(&mut page)?["events"]
        .as_array()
        .and_then(|items| items.first())
        .and_then(|event| event["start"].as_str())
        .unwrap_or("")
        .to_string();
    check(
        &mut results,
        !acts && self_named == "2026-12-03T10:00",
        "naming yourself organiser of somebody else's event gives no button either",
    );

    h("a forged From, which the rules cannot tell from the organiser");
    for (method, button, word) in
        [("REQUEST", "Accept", "Change"), ("CANCEL", "Remove from calendar", "Remove")]
    {
                let raw = mail_raw(&mut page, &Ics {
                    method,
                    seq: 5,
                    start: "20261203T230000",
                    ..Default::default()
                 })?;
        open(&mut page, &raw, &[stored(&[])], )?;
        sealed_boot::sleep_ms(300);
        let opened = state(&mut page)?;
        let said = page
            .evaluate("document.querySelector('.iv-card')?.textContent ?? ''")?
            .as_str()
            .unwrap_or("")
            .to_string()
            .contains("The sender is not verified.");
        let listed = sealed_boot::count_at(&mut page, ".iv-diff .iv-change")?;
        click_button(&mut page, ".iv-card .iv-btn", button)?;
        let asked = dialog(&mut page)?;
        check(
            &mut results,
            said
                && listed > 0
                && asked["text"].as_str().unwrap_or("").contains("The sender is not verified.")
                && state(&mut page)? == opened
                && opened["drafts"].as_array().map(|items| items.len() as i64) == Some(0)
                && opened["events"]
                    .as_array()
                    .and_then(|items| items.first())
                    .and_then(|event| event["start"].as_str())
                    == Some("2026-12-03T10:00"),
            format!(
                "{method}: opening it and the first click change nothing and write no reply; both the card and the dialog say the sender is not verified and list the change"
            ),
        );
        let word_count = page.evaluate(&format!(
            "[...document.querySelectorAll('.iv-confirm button')].filter((b)=>(b.textContent||'').trim()==={word}).length",
            word = json!(word)
        ))?;
        check(
            &mut results,
            word_count.as_i64() == Some(1),
            format!("{method}: only a second click on {word} would act"),
        );
        escape_key(&mut page)?;
    }

    h("opening a message never acts, whatever its method");
    for method in ["REQUEST", "CANCEL", "PUBLISH", "REPLY", "COUNTER", "ADD", "REFRESH", "DECLINECOUNTER"] {
                let raw = mail_raw(&mut page, &Ics {
                    method: if method == "REQUEST" { "REQUEST" } else { method },
                    seq: 7,
                    start: "20261203T230000",
                    from: ORG, name: "Chidi", ..Default::default()
                })?;
        open(&mut page, &raw, &[stored(&[])], )?;
        sealed_boot::sleep_ms(150);
        let now = state(&mut page)?;
        let now_first = now["events"].as_array().and_then(|items| items.first()).cloned().unwrap_or(Value::Null);
        check(
            &mut results,
            now["events"].as_array().map(|items| items.len() as i64) == Some(1)
                && now_first["start"].as_str() == Some("2026-12-03T10:00")
                && now_first["mine"].as_str() == Some("accepted")
                && now["drafts"].as_array().map(|items| items.len() as i64) == Some(0),
            format!("{method}: the event and your answer are as they were, and there is no reply draft"),
        );
    }

    h("a repeating event");
    let weekly_rule = "FREQ=WEEKLY;BYDAY=TH";
        let raw = mail_raw(&mut page, &Ics {
                rule: Some(weekly_rule),
                ..Default::default()
             })?;
    open(&mut page, &raw, &[], )?;
    let card_text = page
        .evaluate("document.querySelector('.iv-card')?.textContent ?? ''")?
        .as_str()
        .unwrap_or("")
        .to_string();
    click_button(&mut page, ".iv-card .iv-btn", "Accept")?;
    sealed_boot::sleep_ms(150);
    let w1 = state(&mut page)?;
    let w1_first = w1["events"].as_array().and_then(|items| items.first()).cloned().unwrap_or(Value::Null);
    check(
        &mut results,
        card_text.contains("Repeats")
            && w1["events"].as_array().map(|items| items.len() as i64) == Some(1)
            && w1_first["rule"].as_str() == Some(weekly_rule),
        format!("the card says it repeats, and accepting stores one series ({})", j(&w1["events"])),
    );
    let weekly = stored(&[("rrule", json!(weekly_rule))]);
        let raw = mail_raw(&mut page, &Ics {
                seq: 1,
                rule: Some("FREQ=DAILY"),
                ..Default::default()
             })?;
    open(&mut page, &raw, std::slice::from_ref(&weekly), )?;
    click_button(&mut page, ".iv-card .iv-btn", "Accept")?;
    let d6 = dialog(&mut page)?;
    let d6_lines: Vec<String> = d6["lines"]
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
        d6_lines == vec![format!("Repeats: {weekly_rule} → FREQ=DAILY")]
            && state(&mut page)?["events"]
                .as_array()
                .and_then(|items| items.first())
                .and_then(|event| event["rule"].as_str())
                == Some(weekly_rule),
        format!("a changed repeat rule is listed before anything changes ({})", j(&d6["lines"])),
    );
    escape_key(&mut page)?;
        let raw = mail_raw(&mut page, &Ics {
                seq: 1,
                ..Default::default()
             })?;
    open(&mut page, &raw, std::slice::from_ref(&weekly), )?;
    click_button(&mut page, ".iv-card .iv-btn", "Accept")?;
    let d7 = dialog(&mut page)?;
    let d7_lines: Vec<String> = d7["lines"]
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
        d7_lines == vec![format!("Repeats: {weekly_rule} → (empty)")],
        format!("so is an update that would end the series ({})", j(&d7["lines"])),
    );
    escape_key(&mut page)?;
    for method in ["REQUEST", "CANCEL"] {
                let raw = mail_raw(&mut page, &Ics {
                    method,
                    seq: 4,
                    one_date: Some("20261210T100000"),
                    start: "20261210T150000",
                    ..Default::default()
                 })?;
        open(&mut page, &raw, std::slice::from_ref(&weekly), )?;
        let labels = texts_at(&mut page, ".iv-card .iv-btn")?;
        let now = state(&mut page)?;
        let now_first = now["events"].as_array().and_then(|items| items.first()).cloned().unwrap_or(Value::Null);
        let acts = labels.iter().any(|label| {
            label == "Accept" || label == "Maybe" || label == "Decline" || label == "Remove"
        });
        let one_date_said = page
            .evaluate("document.querySelector('.iv-card')?.textContent ?? ''")?
            .as_str()
            .unwrap_or("")
            .to_string()
            .contains("one date of a repeating event");
        check(
            &mut results,
            one_date_said
                && !acts
                && now["events"].as_array().map(|items| items.len() as i64) == Some(1)
                && now_first["rule"].as_str() == Some(weekly_rule)
                && now_first["overrides"].as_i64() == Some(0),
            format!(
                "{method} for one date, from the organiser: refused with the reason, no button acts, the series is untouched ({})",
                j(&json!(labels))
            ),
        );
    }
        let raw = mail_raw(&mut page, &Ics {
                method: "CANCEL",
                seq: 4,
                rule: Some(weekly_rule),
                ..Default::default()
             })?;
    open(&mut page, &raw, &[weekly], )?;
    click_button(&mut page, ".iv-card .iv-btn", "Remove from calendar")?;
    let series_state_events = state(&mut page)?["events"].as_array().map(Vec::len);
    let series_dialog_lines = dialog(&mut page)?["lines"].as_array().map(Vec::len);
    check(
        &mut results,
        series_state_events == Some(1) && series_dialog_lines == Some(1),
        "cancelling the whole series asks first",
    );
    click_button(&mut page, ".iv-confirm button", "Remove")?;
    sealed_boot::sleep_ms(150);
    check(
        &mut results,
        state(&mut page)?["events"].as_array().map(|items| items.len() as i64) == Some(0),
        "and then removes it",
    );

    h("markup in every field");
    let x = "<img src=https://evil.example/x onerror=window.PWNED=1>";
        let raw = mail_raw(&mut page, &Ics {
                seq: 2,
                title: &format!("{x}title"),
                place: &format!("{x}place"),
                notes: Some(&format!("{x}notes")),
                org_name: "\"<b>org</b>\"",
                from: ORG, name: "Chidi", ..Default::default()
            })?;
    open(&mut page, &raw, &[stored(&[])], )?;
    let shown_text = page
        .evaluate("document.querySelector('.iv-card')?.textContent ?? ''")?
        .as_str()
        .unwrap_or("")
        .to_string();
    click_button(&mut page, ".iv-card .iv-btn", "Accept")?;
    let d5 = dialog(&mut page)?;
    let made = page
        .evaluate(
            "document.querySelectorAll('.iv-card img, .iv-card b, .iv-card script, .iv-confirm img, .iv-confirm b, .iv-confirm script').length",
        )?
        .as_i64()
        .unwrap_or(-1);
    check(
        &mut results,
        shown_text.contains(&format!("{x}title"))
            && shown_text.contains("<b>org</b>")
            && d5["lines"]
                .as_array()
                .map(|items| {
                    items
                        .iter()
                        .filter_map(|line| line.as_str())
                        .any(|line| line.contains(&format!("{x}notes")))
                })
                .unwrap_or(false)
            && made == 0,
        format!("it is shown as its characters, on the card and in the dialog ({made} elements)"),
    );
    escape_key(&mut page)?;
    sealed_boot::sleep_ms(300);
    let pwned = page.evaluate("typeof window.PWNED")?;
    let requests = requests_made(&mut page)?;
    let popups: Vec<String> = browser
        .page_target_urls()?
        .into_iter()
        .filter(|url| !baseline.iter().any(|known| known == url))
        .collect();
    drain_errors(&mut page, &mut errors);
    check(
        &mut results,
        pwned.as_str() == Some("undefined") && requests.is_empty() && popups.is_empty(),
        format!(
            "nothing ran, was requested or opened ({})",
            j(&json!(requests))
        ),
    );
    check(
        &mut results,
        errors.is_empty(),
        format!("no page error ({})", j(&json!(errors))),
    );

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    println!();
    println!("{passed}/{} checks passed", results.len());
    if machine {
        println!(
            "{}",
            json!({"command":"test-mail-invite-browser","passed":passed,"checks":results.len(),"failures":results.len()-passed})
        );
    }
    if passed != results.len() {
        return Err(invalid("mail invite checks failed"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_mail_invite_pins_the_complete_original() {
        let source = fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../scripts/test-mail-invite-browser.mjs"
        ))
        .unwrap();
        let normalized = source.replace("\r\n", "\n");
        assert_eq!(format!("{:x}", Sha256::digest(normalized.as_bytes())), PIN);
        assert!(handles("test-mail-invite-browser"));
        assert!(!handles("test-mail-invite-browser-extra"));
    }
}
