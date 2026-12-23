// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides code-fence browser rig.
//! The original wrapper is pinned; every character, Enter, Escape, select-all
//! and paste comes from Rust/CDP, without Playwright or a JavaScript host.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};

fn field<'a>(elements: &'a [Value], index: usize, key: &str) -> &'a Value {
    elements
        .get(index)
        .map(|element| &element[key])
        .unwrap_or(&Value::Null)
}
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path, thread, time::Duration};

const SOURCE: &str = "scripts/test-slides-code-fence-browser.mjs";
const PIN: &str = "f52f6af8c67dbc950a76c91a0b4738c1c4252fa89f3abc99b9a8375423b5560e";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
const BOOT: &str = "!!window.bento?.doc && !!document.querySelector('.ed-stage-scale')";
const ELEMENTS: &str = "window.bento.doc.slides[0].elements.map((e)=>({id:e.id,type:e.type,y:e.y,h:e.h,x:e.x,w:e.w,morphId:e.morphId,content:e.content,grammarName:e.grammarName,html:e.html}))";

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
            "slides code-fence original source changed; review its complete body before updating the pin",
        ));
    }
    let shell = root.join(SHELL).canonicalize().map_err(|_| {
        invalid(
            "slides packaged shell is missing; build it with bentoo build --app slides before running this rig",
        )
    })?;
    let shell_hash = format!("{:x}", Sha256::digest(fs::read(&shell)?));
    let url = reqwest::Url::from_file_path(&shell)
        .map(|url| url.to_string())
        .map_err(|_| invalid("invalid packaged shell path"))?;
    Ok((url, shell_hash))
}

fn key(
    page: &mut Page,
    key: &str,
    code: &str,
    number: u32,
    modifiers: u32,
    text: Option<&str>,
) -> io::Result<()> {
    for kind in ["keyDown", "keyUp"] {
        let mut params = json!({
            "type":kind,
            "key":key,
            "code":code,
            "windowsVirtualKeyCode":number,
            "nativeVirtualKeyCode":number,
            "modifiers":if kind == "keyUp" { 0 } else { modifiers }
        });
        if kind == "keyDown" {
            if let Some(value) = text {
                params["text"] = json!(value);
                params["unmodifiedText"] = json!(value);
            }
        }
        page.command("Input.dispatchKeyEvent", params)?;
    }
    Ok(())
}

/// Playwright's `keyboard.type`: one trusted key event per character, so the
/// editor sees each insertion and its markdown autoformat separately.
fn type_text(page: &mut Page, text: &str) -> io::Result<()> {
    for character in text.chars() {
        let value = character.to_string();
        let (key_name, code, number, modifiers) = match character {
            'a'..='z' => (
                value.clone(),
                format!("Key{}", character.to_ascii_uppercase()),
                u32::from(character) - u32::from('a') + 65,
                0,
            ),
            'A'..='Z' => (
                value.clone(),
                format!("Key{character}"),
                u32::from(character) - u32::from('A') + 65,
                8,
            ),
            '0'..='9' => (
                value.clone(),
                format!("Digit{}", character),
                u32::from(character),
                0,
            ),
            ' ' => (" ".into(), "Space".into(), 32, 0),
            '`' => ("`".into(), "Backquote".into(), 192, 0),
            '=' => ("=".into(), "Equal".into(), 187, 0),
            '(' => ("(".into(), "Digit9".into(), 57, 8),
            ')' => (")".into(), "Digit0".into(), 48, 8),
            ':' => (":".into(), "Semicolon".into(), 186, 8),
            '.' => (".".into(), "Period".into(), 190, 0),
            '-' => ("-".into(), "Minus".into(), 189, 0),
            '\'' => ("'".into(), "Quote".into(), 222, 0),
            '"' => ("\"".into(), "Quote".into(), 222, 8),
            other => return Err(invalid(format!("unsupported rig character: {other:?}"))),
        };
        key(page, &key_name, &code, number, modifiers, Some(&value))?;
    }
    Ok(())
}

fn type_lines(page: &mut Page, lines: &[&str]) -> io::Result<()> {
    for (i, line) in lines.iter().enumerate() {
        if i > 0 {
            key(page, "Enter", "Enter", 13, 0, Some("\r"))?;
        }
        type_text(page, line)?;
    }
    Ok(())
}

fn click_xy(page: &mut Page, x: f64, y: f64, click_count: i32) -> io::Result<()> {
    page.command(
        "Input.dispatchMouseEvent",
        json!({"type":"mouseMoved","x":x,"y":y}),
    )?;
    for count in 1..=click_count {
        for kind in ["mousePressed", "mouseReleased"] {
            page.command(
                "Input.dispatchMouseEvent",
                json!({"type":kind,"x":x,"y":y,"button":"left",
                       "buttons":if kind == "mousePressed" { 1 } else { 0 },
                       "clickCount":count,"pointerType":"mouse"}),
            )?;
        }
    }
    Ok(())
}

fn arrive(browser: &Browser, shell_url: &str, html: &str) -> io::Result<Page> {
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Page.bringToFront", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command(
        "Fetch.enable",
        json!({"patterns":[
            {"urlPattern":"http://*","requestStage":"Request"},
            {"urlPattern":"https://*","requestStage":"Request"}
        ]}),
    )?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1600,"height":1000,"deviceScaleFactor":1,"mobile":false}),
    )?;
    page.command("Page.navigate", json!({"url":shell_url}))?;
    page.wait(BOOT)?;
    let base = page.evaluate("JSON.parse(JSON.stringify(window.bento.doc))")?;
    let mut slide = base["slides"][0].clone();
    slide["id"] = json!("fence-slide");
    if let Some(map) = slide.as_object_mut() {
        map.remove("stateOf");
    }
    slide["elements"] = json!([{
        "id":"tx","type":"text","x":200,"y":150,"w":880,"h":300,"rotation":0,"opacity":1,
        "html":html,"fontSize":32,"fontFamily":"Inter, sans-serif","fontWeight":400,
        "color":"#1E2A3A","align":"left","valign":"top","lineHeight":1.2,"morphId":"keep-me"
    }]);
    let mut doc = base;
    doc["slides"] = json!([slide]);
    let accepted = page.evaluate(&format!(
        "!!window.bento.loadDoc({})",
        json!(serde_json::to_string(&doc).map_err(invalid)?)
    ))?;
    if accepted != true {
        return Err(invalid("slides code-fence rig could not load its document"));
    }
    thread::sleep(Duration::from_millis(300));
    Ok(page)
}

fn edit(page: &mut Page) -> io::Result<()> {
    let point = page.evaluate(
        "(()=>{const e=document.querySelector('.ed-stage-scale [data-el-id=\"tx\"]');if(!e)return null;const r=e.getBoundingClientRect();return {x:r.x+30,y:r.y+20}})()",
    )?;
    let (Some(x), Some(y)) = (point["x"].as_f64(), point["y"].as_f64()) else {
        return Err(invalid("text box has no bounding box"));
    };
    click_xy(page, x, y, 2)?;
    page.wait("!!document.querySelector('.ed-stage-scale .bento-editing')")
}

fn commit(page: &mut Page) -> io::Result<()> {
    key(page, "Escape", "Escape", 27, 0, None)?;
    thread::sleep(Duration::from_millis(300));
    Ok(())
}

fn els(page: &mut Page) -> io::Result<Vec<Value>> {
    Ok(page
        .evaluate(ELEMENTS)?
        .as_array()
        .cloned()
        .unwrap_or_default())
}

fn exceptions(page: &mut Page) -> Vec<String> {
    page.take_events()
        .into_iter()
        .filter(|event| event["method"] == "Runtime.exceptionThrown")
        .map(|event| event["params"]["exceptionDetails"].to_string())
        .collect()
}

fn check(results: &mut Vec<(bool, String)>, condition: bool, message: impl Into<String>) {
    let message = message.into();
    println!("  {}    {}", if condition { "ok" } else { "FAIL" }, message);
    results.push((condition, message));
}

fn paste(page: &mut Page, selector: &str, text: &str) -> io::Result<()> {
    page.evaluate(&format!(
        "(()=>{{const dt=new DataTransfer();dt.setData('text/plain',{});document.querySelector({}).dispatchEvent(new ClipboardEvent('paste',{{clipboardData:dt,bubbles:true,cancelable:true}}));return true}})()",
        json!(text),
        json!(selector)
    ))?;
    Ok(())
}

pub fn handles(command: &str) -> bool {
    command == "test-slides-code-fence-browser"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(io::Error::other(format!("unexpected argument: {other}"))),
        }
    }
    let (shell_url, shell_hash) = approve(root)?;
    let browser = Browser::launch()?;
    let mut results = Vec::new();

    println!("\n1 · a box that is only a fence → a Code element in place\n");
    {
        let mut page = arrive(&browser, &shell_url, "Old text")?;
        edit(&mut page)?;
        type_lines(
            &mut page,
            &["```js", "const a = `hi`", "const b = 2", "```"],
        )?;
        commit(&mut page)?;
        let e = els(&mut page)?;
        let types = e
            .iter()
            .map(|el| el["type"].as_str().unwrap_or(""))
            .collect::<Vec<_>>()
            .join(", ");
        check(
            &mut results,
            e.len() == 1 && field(&e, 0, "type") == "code",
            format!(
                "one element, now code ({types}, html={})",
                field(&e, 0, "html")
            ),
        );
        check(
            &mut results,
            field(&e, 0, "id") == "tx" && field(&e, 0, "morphId") == "keep-me",
            "same id and morph key — it still pairs across slides",
        );
        check(
            &mut results,
            field(&e, 0, "grammarName") == "js",
            format!(
                "language from the info string ({})",
                field(&e, 0, "grammarName")
            ),
        );
        check(
            &mut results,
            field(&e, 0, "content") == "const a = `hi`\nconst b = 2",
            format!(
                "the code exactly as typed, backticks kept ({})",
                serde_json::to_string(field(&e, 0, "content")).map_err(invalid)?
            ),
        );
        let found = exceptions(&mut page);
        check(
            &mut results,
            found.is_empty(),
            if found.is_empty() {
                "no page errors".to_string()
            } else {
                format!("no page errors: {}", found.join("; "))
            },
        );
        page.command("Page.close", json!({}))?;
    }

    println!("\n2 · text around the fence → text / code / text, stacked\n");
    {
        let mut page = arrive(&browser, &shell_url, "Old text")?;
        edit(&mut page)?;
        type_lines(
            &mut page,
            &["Intro line", "```python", "print(1)", "```", "After line"],
        )?;
        commit(&mut page)?;
        let e = els(&mut page)?;
        let types = e
            .iter()
            .map(|el| el["type"].as_str().unwrap_or(""))
            .collect::<Vec<_>>()
            .join(",");
        check(
            &mut results,
            types == "text,code,text",
            format!("three parts in order ({types})"),
        );
        let first_html = field(&e, 0, "html").as_str().unwrap_or("");
        check(
            &mut results,
            field(&e, 0, "id") == "tx"
                && first_html.contains("Intro line")
                && !first_html.contains("```"),
            "the first part keeps the box (id) and holds the text before",
        );
        check(
            &mut results,
            field(&e, 1, "content") == "print(1)"
                && field(&e, 1, "grammarName") == "py"
                && field(&e, 1, "id") != "tx",
            format!(
                "the code part: content, language python→py ({})",
                field(&e, 1, "grammarName")
            ),
        );
        check(
            &mut results,
            field(&e, 2, "html")
                .as_str()
                .unwrap_or("")
                .contains("After line"),
            "the last part holds the text after",
        );
        check(
            &mut results,
            field(&e, 1, "morphId").is_null() && field(&e, 2, "morphId").is_null(),
            "new parts do not copy the morph key (unique per slide)",
        );
        let ys = e
            .iter()
            .map(|el| el["y"].as_f64().unwrap_or(-1.0))
            .collect::<Vec<_>>();
        check(
            &mut results,
            e.len() == 3
                && ys[0] < ys[1]
                && ys[1] < ys[2]
                && e.iter().all(|el| el["x"] == 200 && el["w"] == 880),
            format!(
                "stacked top to bottom in the box's column (y {})",
                ys.iter()
                    .map(|y| y.to_string())
                    .collect::<Vec<_>>()
                    .join(" < ")
            ),
        );
        let heights = e
            .iter()
            .map(|el| el["h"].as_f64().unwrap_or(-1.0))
            .collect::<Vec<_>>();
        check(
            &mut results,
            e.len() == 3
                && ys[0] == 150.0
                && ys[1] >= ys[0] + heights[0] - 2.0
                && ys[2] >= ys[1] + heights[1] - 2.0,
            "starting at the box top, without overlapping",
        );
        page.command("Page.close", json!({}))?;
    }

    println!("\n3 · an unclosed fence stays text\n");
    {
        let mut page = arrive(&browser, &shell_url, "Old text")?;
        edit(&mut page)?;
        type_lines(&mut page, &["```", "not closed"])?;
        commit(&mut page)?;
        let e = els(&mut page)?;
        check(
            &mut results,
            e.len() == 1
                && field(&e, 0, "type") == "text"
                && field(&e, 0, "html")
                    .as_str()
                    .unwrap_or("")
                    .contains("not closed"),
            "still one text box",
        );
        page.command("Page.close", json!({}))?;
    }

    println!("\n4 · typing ``` on entering a box replaces, it does not wrap\n");
    {
        let mut page = arrive(&browser, &shell_url, "Old text")?;
        edit(&mut page)?;
        type_text(&mut page, "`x`")?;
        commit(&mut page)?;
        let e = els(&mut page)?;
        let html = field(&e, 0, "html").as_str().unwrap_or("");
        check(
            &mut results,
            !html.contains("Old text") && !html.contains("<code>Old text"),
            format!("the old text was replaced, not wrapped ({html})"),
        );
        page.command("Page.close", json!({}))?;
    }

    println!("\n5 · select lines, press ` → each line wrapped in <code>; again → unwrapped\n");
    {
        let mut page = arrive(&browser, &shell_url, "Old text")?;
        edit(&mut page)?;
        type_lines(&mut page, &["alpha one", "beta two"])?;
        key(&mut page, "a", "KeyA", 65, 2, None)?;
        key(&mut page, "`", "Backquote", 192, 0, Some("`"))?;
        commit(&mut page)?;
        let e = els(&mut page)?;
        let html = field(&e, 0, "html").as_str().unwrap_or("");
        let codes = html.matches("<code>").count();
        check(
            &mut results,
            field(&e, 0, "type") == "text" && codes == 2,
            format!("two lines, two <code> runs ({html})"),
        );
        check(
            &mut results,
            html.contains("<code>alpha one</code>") && html.contains("<code>beta two</code>"),
            "each line wrapped whole, text unchanged",
        );
        edit(&mut page)?;
        key(&mut page, "a", "KeyA", 65, 2, None)?;
        key(&mut page, "`", "Backquote", 192, 0, Some("`"))?;
        commit(&mut page)?;
        let e = els(&mut page)?;
        let html = field(&e, 0, "html").as_str().unwrap_or("");
        check(
            &mut results,
            !html.contains("<code>") && html.contains("alpha one") && html.contains("beta two"),
            format!("pressed again on code: unwrapped ({html})"),
        );
        page.command("Page.close", json!({}))?;
    }

    println!("\n6 · pasted fences\n");
    {
        let mut page = arrive(&browser, &shell_url, "Old text")?;
        edit(&mut page)?;
        paste(
            &mut page,
            ".ed-stage-scale .bento-editing .bento-text-inner",
            "```ts\nlet n: number = `x`.length\n```",
        )?;
        commit(&mut page)?;
        let e = els(&mut page)?;
        check(
            &mut results,
            e.len() == 1
                && field(&e, 0, "type") == "code"
                && field(&e, 0, "grammarName") == "ts"
                && field(&e, 0, "content") == "let n: number = `x`.length",
            format!(
                "pasted into a box being edited → code on commit ({})",
                serde_json::to_string(field(&e, 0, "content")).map_err(invalid)?
            ),
        );
        let point = page.evaluate(
            "(()=>{const e=document.querySelector('.ed-scroll');if(!e)return null;const r=e.getBoundingClientRect();return {x:r.x+8,y:r.y+8}})()",
        )?;
        let (Some(x), Some(y)) = (point["x"].as_f64(), point["y"].as_f64()) else {
            return Err(invalid("editor scroll surface is missing"));
        };
        click_xy(&mut page, x, y, 1)?;
        paste(&mut page, "body", "Steps\n```bash\nnpm ci\nnpm test\n```")?;
        thread::sleep(Duration::from_millis(300));
        let e = els(&mut page)?;
        let added = e.get(1..).unwrap_or(&[]);
        let types = added
            .iter()
            .map(|el| el["type"].as_str().unwrap_or(""))
            .collect::<Vec<_>>()
            .join(",");
        check(
            &mut results,
            added.len() == 2
                && types == "text,code"
                && field(added, 1, "grammarName") == "sh"
                && field(added, 1, "content") == "npm ci\nnpm test",
            format!(
                "pasted onto the canvas → a text box and a Code element ({types}, {})",
                field(added, 1, "grammarName")
            ),
        );
        page.command("Page.close", json!({}))?;
    }

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let failed = results.len() - passed;
    if machine {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "command":"test-slides-code-fence-browser",
                "shell":shell_url,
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
            "{failed} slides code-fence browser checks failed"
        )));
    }
    println!("slides code fences: real keyboard typing, splitting, wrapping and pasting");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_code_fence_pins_the_complete_original() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(handles("test-slides-code-fence-browser"));
        assert!(!handles("test-slides-reveal-preview-browser"));
        assert_eq!(normalized_hash(&root.join(SOURCE)).unwrap(), PIN);
        assert!(ELEMENTS.contains("grammarName"));
    }
}
