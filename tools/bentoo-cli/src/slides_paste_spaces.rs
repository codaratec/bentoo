// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides paste-spaces browser rig. The
//! original wrapper is pinned; every assertion is driven through the real
//! editor with trusted Chrome/CDP mouse and key events, without Playwright or
//! a JavaScript host process.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path, thread, time::Duration};

const SOURCE: &str = "scripts/test-slides-paste-spaces-browser.mjs";
const PIN: &str = "025b7774cfa2c8c96dec58e3680373cbd0bb762dc3fa1ecf5758e52c7ed9b804";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
const CANVAS: &str = ".ed-stage-scale [data-el-id=\"a\"]";
const PLAIN: &str = "a\u{a0}\u{a0} b<br>\u{a0}\u{a0}\u{a0}\u{a0}deep";
const PLAIN_LINE: &str = "a\u{a0}\u{a0} b";
const PRE: &str = "x\u{a0}\u{a0} y<br>\u{a0}\u{a0}z";
const PRE_WRAP: &str = "p\u{a0}\u{a0} q";
const NO_BOX: &str = "k\u{a0}\u{a0}\u{a0} v";

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}

fn normalized_hash(path: &Path) -> io::Result<String> {
    let source = fs::read_to_string(path)?;
    Ok(format!(
        "{:x}",
        Sha256::digest(source.replace("\r\n", "\n").as_bytes())
    ))
}

fn approve(root: &Path) -> io::Result<(String, String)> {
    let source_hash = normalized_hash(&root.join(SOURCE))?;
    if source_hash != PIN {
        return Err(invalid(
            "slides paste-spaces original source changed; review its complete body before updating the pin",
        ));
    }
    let shell = root.join(SHELL).canonicalize().map_err(|_| {
        invalid(
            "slides packaged shell is missing; build it with bentoo build --app slides --single before running this rig",
        )
    })?;
    let shell_hash = format!("{:x}", Sha256::digest(fs::read(&shell)?));
    Ok((shell.to_string_lossy().into_owned(), shell_hash))
}

fn arrive(browser: &Browser, shell: &str) -> io::Result<Page> {
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1440,"height":1000,"deviceScaleFactor":1,"mobile":false}),
    )?;
    page.command(
        "Fetch.enable",
        json!({"patterns":[
            {"urlPattern":"http://*","requestStage":"Request"},
            {"urlPattern":"https://*","requestStage":"Request"}
        ]}),
    )?;
    let url =
        reqwest::Url::from_file_path(shell).map_err(|_| invalid("invalid packaged shell path"))?;
    page.command("Page.navigate", json!({"url":url.as_str()}))?;
    page.wait("!!window.bento?.doc && !!document.querySelector('.ed-stage-scale')")?;
    Ok(page)
}

fn load(page: &mut Page) -> io::Result<()> {
    // Chrome on this host resolves generic `monospace`'s NBSP through a
    // double-width fallback, so pin a concrete monospace face. The assertion
    // still measures five equal cells on the canvas, as the original does.
    let expression = "(()=>{const d=JSON.parse(JSON.stringify(window.bento.doc));const text=(id,i)=>({id,type:'text',x:120,y:60+i*180,w:800,h:120,rotation:0,opacity:1,html:'x',fontSize:28,fontFamily:'Courier New',color:'#1E2A3A',align:'left'});d.slides=[{id:'s1',background:'#ffffff',elements:['a','b','c'].map(text)}];return !!window.bento.loadDoc(JSON.stringify(d))})()";
    if page.evaluate(expression)? != true {
        return Err(invalid(
            "slides paste-spaces rig could not load its document",
        ));
    }
    thread::sleep(Duration::from_millis(400));
    Ok(())
}

fn platform_modifier(page: &mut Page) -> io::Result<u32> {
    if page.evaluate("/Mac|iPhone|iPad/.test(navigator.platform)")? == true {
        Ok(4)
    } else {
        Ok(2)
    }
}

fn click_count(page: &mut Page, point: &str, what: &str, count: u32) -> io::Result<()> {
    let location = page.evaluate(point)?;
    let (Some(x), Some(y)) = (location["x"].as_f64(), location["y"].as_f64()) else {
        return Err(invalid(format!("{what} is not visible or has no box")));
    };
    page.command(
        "Input.dispatchMouseEvent",
        json!({"type":"mouseMoved","x":x,"y":y}),
    )?;
    for n in 1..=count {
        for kind in ["mousePressed", "mouseReleased"] {
            page.command(
                "Input.dispatchMouseEvent",
                json!({"type":kind,"x":x,"y":y,"button":"left",
                       "buttons":if kind == "mousePressed" { 1 } else { 0 },
                       "clickCount":n}),
            )?;
        }
    }
    Ok(())
}

fn key(
    page: &mut Page,
    key: &str,
    code: &str,
    number: u32,
    modifiers: u32,
    text: Option<&str>,
) -> io::Result<()> {
    dispatch(page, "keyDown", key, code, number, modifiers, text)
}

fn press(
    page: &mut Page,
    key: &str,
    code: &str,
    number: u32,
    modifiers: u32,
    text: Option<&str>,
) -> io::Result<()> {
    let down = if text.is_some() {
        "keyDown"
    } else {
        "rawKeyDown"
    };
    dispatch(page, down, key, code, number, modifiers, text)
}

fn dispatch(
    page: &mut Page,
    down: &str,
    key: &str,
    code: &str,
    number: u32,
    modifiers: u32,
    text: Option<&str>,
) -> io::Result<()> {
    for kind in [down, "keyUp"] {
        let mut params = json!({
            "type":kind,
            "key":key,
            "code":code,
            "windowsVirtualKeyCode":number,
            "nativeVirtualKeyCode":number,
            "modifiers":if kind == "keyUp" { 0 } else { modifiers }
        });
        if kind == down {
            if let Some(value) = text {
                params["text"] = json!(value);
                params["unmodifiedText"] = json!(value);
            }
        }
        page.command("Input.dispatchKeyEvent", params)?;
    }
    Ok(())
}

fn edit(page: &mut Page, id: &str, modifier: u32) -> io::Result<()> {
    let point = format!(
        "(()=>{{const e=document.querySelector('.ed-stage-scale [data-el-id=\"{id}\"]');if(!e)return null;const r=e.getBoundingClientRect();return r.width&&r.height?{{x:r.x+30,y:r.y+20}}:null}})()"
    );
    click_count(page, &point, "the text element", 2)?;
    thread::sleep(Duration::from_millis(200));
    page.wait(&format!(
        "!!document.querySelector('[data-el-id=\"{id}\"] [contenteditable=\"true\"]')"
    ))?;
    key(page, "a", "KeyA", 65, modifier, None)?;
    press(page, "Delete", "Delete", 46, 0, None)
}

fn leave(page: &mut Page, id: &str) -> io::Result<()> {
    press(page, "Escape", "Escape", 27, 0, None)?;
    thread::sleep(Duration::from_millis(250));
    page.wait(&format!(
        "!document.querySelector('[data-el-id=\"{id}\"] [contenteditable=\"true\"]')"
    ))
}

fn paste(page: &mut Page, data: &Value) -> io::Result<()> {
    let data = serde_json::to_string(data).map_err(invalid)?;
    let expression = format!(
        "((d)=>{{const dt=new DataTransfer();for(const [k,v] of Object.entries(d))dt.setData(k,v);const el=document.activeElement;if(!el)return false;el.dispatchEvent(new ClipboardEvent('paste',{{clipboardData:dt,bubbles:true,cancelable:true}}));return true}})({data})"
    );
    if page.evaluate(&expression)? != true {
        return Err(invalid(
            "paste-spaces rig could not deliver a clipboard event to the focused box",
        ));
    }
    Ok(())
}

fn saved_html(page: &mut Page, id: &str) -> io::Result<String> {
    let value = page.evaluate(&format!(
        "window.bento.doc.slides[0].elements.find(e=>e.id==='{id}').html"
    ))?;
    value
        .as_str()
        .map(|html| html.replace("&nbsp;", "\u{a0}"))
        .ok_or_else(|| invalid(format!("{id} has no saved html")))
}

fn width_of(page: &mut Page, selector: &str, needle: &str) -> io::Result<f64> {
    let selector = serde_json::to_string(selector).map_err(invalid)?;
    let needle = serde_json::to_string(needle).map_err(invalid)?;
    let expression = format!(
        "(([s,n])=>{{const root=document.querySelector(s);const w=document.createTreeWalker(root,NodeFilter.SHOW_TEXT);for(let t=w.nextNode();t;t=w.nextNode()){{const i=t.data.indexOf(n);if(i>=0){{const r=document.createRange();r.setStart(t,i);r.setEnd(t,i+n.length);return r.getBoundingClientRect().width}}}}return -1}})([{selector},{needle}])"
    );
    page.evaluate(&expression)?
        .as_f64()
        .ok_or_else(|| invalid("the canvas width measurement returned no number"))
}

fn thumbnail(page: &mut Page) -> io::Result<String> {
    let value = page.evaluate(
        r#"[...document.querySelectorAll('[data-el-id="a"]')].filter(e=>!e.closest('.ed-stage-scale')).map(e=>e.textContent).join('|')"#,
    )?;
    value
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| invalid("the sidebar thumbnail returned no text"))
}

fn click_empty_canvas(page: &mut Page) -> io::Result<()> {
    for kind in ["mouseMoved", "mousePressed", "mouseReleased"] {
        page.command(
            "Input.dispatchMouseEvent",
            json!({"type":kind,"x":1300,"y":900,"button":"left",
                   "buttons":if kind == "mousePressed" { 1 } else { 0 },
                   "clickCount":1}),
        )?;
    }
    page.evaluate("document.activeElement?.blur?.()")?;
    Ok(())
}

fn paste_without_box(page: &mut Page) -> io::Result<()> {
    let expression = "(()=>{const dt=new DataTransfer();dt.setData('text/plain','k    v');document.dispatchEvent(new ClipboardEvent('paste',{clipboardData:dt,bubbles:true,cancelable:true}));return true})()";
    if page.evaluate(expression)? != true {
        return Err(invalid("paste-spaces rig could not paste on the document"));
    }
    thread::sleep(Duration::from_millis(300));
    Ok(())
}

fn added_html(page: &mut Page) -> io::Result<String> {
    let value = page.evaluate(
        "window.bento.doc.slides[0].elements.map(e=>e.html).find(h=>h&&h.startsWith('k'))",
    )?;
    value
        .as_str()
        .map(|html| html.replace("&nbsp;", "\u{a0}"))
        .ok_or_else(|| invalid("pasting with no box open created no text element"))
}

fn collapsed(html: &str) -> bool {
    let Some(start) = html.find('m') else {
        return false;
    };
    let Some(end) = html[start + 1..].find('n').map(|offset| start + 1 + offset) else {
        return false;
    };
    end > start + 1 && html[start + 1..end].chars().all(|c| c == ' ')
}

fn exceptions(page: &mut Page) -> Vec<String> {
    page.take_events()
        .into_iter()
        .filter(|event| event["method"] == "Runtime.exceptionThrown")
        .map(|event| event["params"]["exceptionDetails"].to_string())
        .collect()
}

fn check(results: &mut Vec<(bool, String)>, condition: bool, message: String) {
    println!("  {}    {}", if condition { "ok" } else { "FAIL" }, message);
    results.push((condition, message));
}

fn run_scenarios(page: &mut Page) -> io::Result<Vec<(bool, String)>> {
    let mut results = Vec::new();
    let modifier = platform_modifier(page)?;

    load(page)?;

    edit(page, "a", modifier)?;
    paste(page, &json!({"text/plain":"a   b\n    deep"}))?;
    leave(page, "a")?;
    let plain = saved_html(page, "a")?;
    check(
        &mut results,
        plain == PLAIN,
        format!("plain paste keeps the runs ({plain:?})"),
    );

    let full = width_of(page, CANVAS, PLAIN_LINE)?;
    let one = width_of(page, CANVAS, "a")?;
    let ratio = full / one;
    check(
        &mut results,
        full > 0.0 && one > 0.0 && (ratio - 5.0).abs() < 0.2,
        format!("monospace: \"a   b\" is five cells wide on the canvas ({ratio:.2})"),
    );
    let thumb = thumbnail(page)?;
    check(
        &mut results,
        thumb.contains(PLAIN_LINE),
        "the sidebar thumbnail paints the same spaces".into(),
    );

    edit(page, "b", modifier)?;
    paste(
        page,
        &json!({"text/plain":"ignored","text/html":"<pre>x   y\n  z\n</pre>"}),
    )?;
    leave(page, "b")?;
    let pre = saved_html(page, "b")?;
    check(
        &mut results,
        pre == PRE,
        format!("a <pre> keeps spaces and line breaks ({pre:?})"),
    );

    edit(page, "b", modifier)?;
    paste(
        page,
        &json!({"text/html":"<span style=\"white-space: pre-wrap\">p   q</span>"}),
    )?;
    leave(page, "b")?;
    let pre_wrap = saved_html(page, "b")?;
    check(
        &mut results,
        pre_wrap == PRE_WRAP,
        format!("white-space: pre-wrap keeps spaces ({pre_wrap:?})"),
    );

    edit(page, "c", modifier)?;
    paste(page, &json!({"text/html":"<p>m   n</p>"}))?;
    leave(page, "c")?;
    let ordinary = saved_html(page, "c")?;
    check(
        &mut results,
        collapsed(&ordinary),
        format!("non-preformatted html is untouched ({ordinary:?})"),
    );

    click_empty_canvas(page)?;
    paste_without_box(page)?;
    let added = added_html(page)?;
    check(
        &mut results,
        added == NO_BOX,
        format!("pasting with no box open keeps them ({added:?})"),
    );

    let errors = exceptions(page);
    check(
        &mut results,
        errors.is_empty(),
        format!(
            "no page errors{}",
            if errors.is_empty() {
                String::new()
            } else {
                format!(": {}", errors.join("; "))
            }
        ),
    );
    Ok(results)
}

pub fn handles(command: &str) -> bool {
    command == "test-slides-paste-spaces-browser"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(invalid(format!("unexpected argument: {other}"))),
        }
    }
    let (shell, shell_hash) = approve(root)?;
    let browser = Browser::launch()?;
    let mut page = arrive(&browser, &shell)?;
    let results = run_scenarios(&mut page)?;
    page.command("Page.close", json!({}))?;
    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let failed = results.len() - passed;
    if machine {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "command":"test-slides-paste-spaces-browser",
                "shell":shell,
                "shell_sha256":shell_hash,
                "original_source_sha256":PIN,
                "checks":results.len(),
                "passed":passed,
                "failed":failed
            }))
            .map_err(invalid)?
        );
    }
    println!("\n{passed}/{} checks passed", results.len());
    if failed > 0 {
        return Err(invalid(format!(
            "{failed} slides paste-spaces browser checks failed"
        )));
    }
    println!("slides paste spaces: plain and preformatted runs survive in the real editor");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_paste_spaces_pins_the_complete_original() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(handles("test-slides-paste-spaces-browser"));
        assert!(!handles("test-slides-bullet-indent-browser"));
        assert_eq!(normalized_hash(&root.join(SOURCE)).unwrap(), PIN);
        assert_eq!(PLAIN.matches('\u{a0}').count(), 6);
        assert_eq!(NO_BOX.matches('\u{a0}').count(), 3);
    }
}
