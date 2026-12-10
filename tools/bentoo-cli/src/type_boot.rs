// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged bento/type boot browser rig. The
//! original wrapper is pinned; every assertion is driven through the real
//! editor in Chrome/CDP, without Playwright or a JavaScript host process.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path, thread, time::Duration};

const SOURCE: &str = "scripts/test-type-boot-browser.mjs";
const PIN: &str = "7dbcf9230840ca98217bfc7a8c93b37783abe00d81eb9d552b0b5eb21bb65812";
const SHELL: &str = "type/dist-single/Bento_Type.bento.html";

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
            "type boot original source changed; review its complete body before updating the pin",
        ));
    }
    let shell = root.join(SHELL).canonicalize().map_err(|_| {
        invalid(
            "type packaged shell is missing; build it with bentoo build --app type --single before running this rig",
        )
    })?;
    let shell_hash = format!("{:x}", Sha256::digest(fs::read(&shell)?));
    Ok((shell.to_string_lossy().into_owned(), shell_hash))
}

fn exceptions(events: Vec<Value>) -> Vec<String> {
    events
        .into_iter()
        .filter(|event| event["method"] == "Runtime.exceptionThrown")
        .map(|event| event["params"]["exceptionDetails"].to_string())
        .collect()
}

fn arrive(browser: &Browser, shell: &str) -> io::Result<Page> {
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1440,"height":900,"deviceScaleFactor":1,"mobile":false}),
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
    page.wait(
        "!!window.bento?.doc && !!window.bento.loader && !!document.querySelector('#paper')",
    )?;
    Ok(page)
}

fn click(page: &mut Page, point: &str, what: &str) -> io::Result<()> {
    let location = page.evaluate(point)?;
    let (Some(x), Some(y)) = (location["x"].as_f64(), location["y"].as_f64()) else {
        return Err(invalid(format!("{what} is not visible or has no box")));
    };
    page.command(
        "Input.dispatchMouseEvent",
        json!({"type":"mouseMoved","x":x,"y":y}),
    )?;
    for kind in ["mousePressed", "mouseReleased"] {
        page.command(
            "Input.dispatchMouseEvent",
            json!({"type":kind,"x":x,"y":y,"button":"left",
                   "buttons":if kind == "mousePressed" { 1 } else { 0 },
                   "clickCount":1}),
        )?;
    }
    Ok(())
}

fn check(results: &mut Vec<(bool, String)>, condition: bool, message: String) {
    println!("  {}    {}", if condition { "ok" } else { "FAIL" }, message);
    results.push((condition, message));
}

fn run_scenarios(page: &mut Page) -> io::Result<Vec<(bool, String)>> {
    let mut results = Vec::new();
    let loader = page.evaluate("window.bento.loader")?;
    let boot_errors = exceptions(page.take_events());
    check(
        &mut results,
        loader["path"] == "inline" && boot_errors.is_empty(),
        format!(
            "the boot takes the loader's inline path with no page error (path {}; tried {}; errors {})",
            loader["path"],
            loader["tried"],
            serde_json::to_string(&boot_errors).map_err(invalid)?
        ),
    );

    let long = r#"(()=>{const d=JSON.parse(JSON.stringify(window.bento.doc));const para=(i,text)=>({id:`p${i}`,kind:'para',text});const body=[para(0,'Pages: ')];for(let i=1;i<90;i++)body.push(para(i,`Paragraph ${i}. `+'The quick brown fox jumps over the lazy dog. '.repeat(4)));body.push(para(90,'This is page '));body[0].fields=[{at:7,name:'pages'}];body[90].fields=[{at:13,name:'page'}];d.body=body;d.footnotes={};return window.bento.loadDoc(JSON.stringify(d))})()"#;
    if page.evaluate(long)? != true {
        return Err(invalid("type boot rig could not load its long document"));
    }
    page.wait("!!document.querySelector('#paper [data-field=\"page\"]') && !!document.querySelector('#paper [data-field=\"pages\"]')")?;
    page.evaluate("(()=>window.bento.paginate().pages.length)()")?;
    thread::sleep(Duration::from_millis(1200));
    let fields = page.evaluate(
        r#"({page:document.querySelector('#paper [data-field="page"]')?.textContent?.trim(),pages:document.querySelector('#paper [data-field="pages"]')?.textContent?.trim()})"#,
    )?;
    let page_number = fields["page"].as_str().unwrap_or("");
    let page_count = fields["pages"].as_str().unwrap_or("");
    let pages = page_count.parse::<u32>().unwrap_or(0);
    check(
        &mut results,
        pages >= 3,
        format!("a \"pages\" field shows the page count ({page_count})"),
    );
    check(
        &mut results,
        page_number.parse::<u32>().is_ok_and(|n| n >= 3 && n == pages),
        format!("a \"page\" field on the last page shows that page, not 1 ({page_number} of {page_count})"),
    );

    let short = r#"(()=>{const d=JSON.parse(JSON.stringify(window.bento.doc));d.title='Quarterly report';d.body=[{id:'t1',kind:'para',text:'Title: {{title}}.'}];return window.bento.loadDoc(JSON.stringify(d))})()"#;
    if page.evaluate(short)? != true {
        return Err(invalid("type boot rig could not load its token document"));
    }
    thread::sleep(Duration::from_millis(300));
    click(
        page,
        "(()=>{const e=document.querySelector('#more');if(!e)return null;const r=e.getBoundingClientRect();return r.width&&r.height?{x:r.x+r.width/2,y:r.y+r.height/2}:null})()",
        "the more button",
    )?;
    page.wait("!document.querySelector('#moreMenu').hidden")?;
    click(
        page,
        r#"(()=>{const e=Array.from(document.querySelectorAll('#moreMenu button, #moreMenu [role="menuitem"]')).find(n=>n.textContent.includes('Turn {{…}} tokens into fields'));if(!e)return null;const r=e.getBoundingClientRect();return r.width&&r.height?{x:r.x+r.width/2,y:r.y+r.height/2}:null})()"#,
        "the tokens-into-fields menu item",
    )?;
    thread::sleep(Duration::from_millis(400));
    let bound = page.evaluate("(()=>{const b=window.bento.doc.body[0];return {text:b.text,fields:(b.fields||[]).map(x=>x.name)}})()")?;
    let names = bound["fields"]
        .as_array()
        .map(|values| {
            values
                .iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join(",")
        })
        .unwrap_or_default();
    let text = bound["text"].as_str().unwrap_or("");
    check(
        &mut results,
        names == "title" && !text.contains("{{"),
        format!(
            "\"Turn {{{{…}}}} tokens into fields\" binds the token (text {}, fields [{}])",
            serde_json::to_string(text).map_err(invalid)?,
            names
        ),
    );

    let later_errors = exceptions(page.take_events());
    check(
        &mut results,
        later_errors.is_empty(),
        format!(
            "no page errors after loading and menu actions {}",
            serde_json::to_string(&later_errors).map_err(invalid)?
        ),
    );
    Ok(results)
}

pub fn handles(command: &str) -> bool {
    command == "test-type-boot-browser"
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
                "command":"test-type-boot-browser",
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
        return Err(invalid(format!("{failed} type boot browser checks failed")));
    }
    println!("bento/type boots on the inline loader, resolves page fields and binds tokens");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_type_boot_pins_the_complete_original() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(handles("test-type-boot-browser"));
        assert!(!handles("test-slides-backslash-browser"));
        assert_eq!(normalized_hash(&root.join(SOURCE)).unwrap(), PIN);
    }
}
