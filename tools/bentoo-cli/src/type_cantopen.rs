// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged type can't-open message rig.
//! The original wrapper is pinned; hostile document blocks are spliced into
//! the shell and checked as literal text, with no live elements or egress.
use crate::browser::{Browser, Page};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::{Path, PathBuf},
    thread,
    time::Duration,
};

const SOURCE: &str = "scripts/test-type-cantopen-browser.mjs";
const PIN: &str = "9db15090ddaa3e6456c26d9945e6b40047334919e79d7c928b736d3f0c116449";
const SHELL: &str = "type/dist-single/Bento_Type.bento.html";
const OPEN: &str = "<script type=\"application/bento+json\" id=\"bento-doc\">";
const CLOSE: &str = concat!("</scr", "ipt>");
const MARKUP: &str = "<img src=x onerror=\"window.__fired=1\"><b>bold</b>";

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
        return Err(invalid("type can't-open original source changed; review its complete body before updating the pin"));
    }
    let shell = root.join(SHELL).canonicalize().map_err(|_| {
        invalid("type packaged shell is missing; build it with bentoo build --app type")
    })?;
    let _ =
        reqwest::Url::from_file_path(&shell).map_err(|_| invalid("invalid packaged shell path"))?;
    Ok(())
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

fn open(browser: &Browser, path: &Path) -> io::Result<Page> {
    let url = reqwest::Url::from_file_path(path)
        .map_err(|_| invalid("invalid spliced file path"))?
        .to_string();
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Page.bringToFront", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.set_mock_routes(vec![
        ("http://".into(), 200, "image/png".into(), Vec::new()),
        ("https://".into(), 200, "image/png".into(), Vec::new()),
    ])?;
    page.command("Page.navigate", json!({"url":url}))?;
    Ok(page)
}

fn splice(shell: &str, block: &str) -> io::Result<String> {
    let at = shell
        .find(OPEN)
        .ok_or_else(|| invalid("no #bento-doc in shell"))?
        + OPEN.len();
    let end = shell[at..]
        .find(CLOSE)
        .ok_or_else(|| invalid("no closing bento-doc script tag"))?
        + at;
    let html = format!(
        "{}\n{}\n{}{}",
        &shell[..at],
        block.replace('<', "\\u003c"),
        CLOSE,
        &shell[end + CLOSE.len()..]
    );
    if html == shell {
        return Err(invalid("splice failed"));
    }
    Ok(html)
}

pub fn handles(command: &str) -> bool {
    command == "test-type-cantopen-browser"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(io::Error::other(format!("unexpected argument: {other}"))),
        }
    }
    approve(root)?;
    let dir: PathBuf =
        std::env::temp_dir().join(format!("bentoo-type-cantopen-{}", std::process::id()));
    fs::create_dir_all(&dir)?;
    let shell = fs::read_to_string(root.join(SHELL))?;
    let browser = Browser::launch()?;
    let mut results = Vec::new();

    let cases = [
        ("a format holding markup", "fmt.html", format!("{}", json!({"format":MARKUP,"body":[]})), Some("<img src=x onerror=")),
        ("markup that is not JSON", "json.html", format!("{MARKUP} {{"), None),
        ("an unsupported identity-sealed (bento/enc) document", "enc.html",
         json!({"format":"bento/enc","v":1,"kdf":"hkdf-kdoc","it":300000,"salt":"AAAA","iv":"AAAA","data":"AAAA"}).to_string(),
         Some("this file is a bento/enc document")),
    ];
    let outside_re = regex::Regex::new("onerror|__fired|<img|<b>|bold").map_err(invalid)?;
    for (name, file, block, literal) in cases {
        let path = dir.join(file);
        fs::write(&path, splice(&shell, &block)?)?;
        let mut page = open(&browser, &path)?;
        let _ = page.wait("document.body.textContent.includes('This file could not be opened')");
        thread::sleep(Duration::from_millis(800));
        let r = page.evaluate("(()=>{const h1=[...document.querySelectorAll('h1')].find((h)=>h.textContent==='This file could not be opened');const card=h1?.parentElement;return {shown:!!card,detail:card?.querySelectorAll('p')[0]?.textContent??'',fromFile:document.querySelectorAll('body img, body b').length,fired:window.__fired===1,published:JSON.stringify({format:window.bento?.format,refused:window.bento?.refused,doc:!!window.bento?.doc}),messages:[...document.querySelectorAll('h1')].filter((h)=>h.textContent==='This file could not be opened').length,startCard:document.body.textContent.includes('This file could not start'),outside:[...document.body.querySelectorAll('*')].filter((e)=>!card?.contains(e)&&!e.contains(card)&&!e.closest('script, style')).map((e)=>e.textContent).join(' ')}})()")?;
        let published = r["published"].as_str().unwrap_or("").to_string();
        let detail = r["detail"].as_str().unwrap_or("").to_string();
        let outside = r["outside"].as_str().unwrap_or("").to_string();
        let messages = r["messages"].as_u64().unwrap_or(0);
        let start_card = r["startCard"] == true;
        let from_file = r["fromFile"].as_u64().unwrap_or(0);
        let fired = r["fired"] == true;
        let egress = page.take_mock_log();
        let _ = exceptions(&mut page);
        page.command("Page.close", json!({}))?;

        check(
            &mut results,
            r["shown"] == true,
            format!("{name}: the can't-open message is shown"),
        );
        check(
            &mut results,
            published == "{\"format\":\"bento/type\",\"refused\":true,\"doc\":false}",
            format!("{name}: the refusal is published for the shell loader ({published})"),
        );
        check(&mut results, messages == 1 && !start_card,
            format!("{name}: exactly one message, and no \"could not start\" card over it ({messages} message(s), start card {start_card})"));
        if let Some(expected) = literal {
            check(
                &mut results,
                detail.contains(expected),
                format!(
                    "{name}: the detail reads as literal text (\"{}\")",
                    detail.chars().take(70).collect::<String>()
                ),
            );
        }
        check(
            &mut results,
            !outside_re.is_match(&outside),
            format!("{name}: no text from the file appears anywhere outside the message"),
        );
        check(&mut results, from_file == 0 && !fired && egress.is_empty(),
            format!("{name}: nothing from the file became an element ({from_file}) and its handler never ran ({fired})"));
    }

    {
        let mut page = open(&browser, root.join(SHELL).as_path())?;
        page.wait("!!window.bento?.doc")?;
        let r = page.evaluate(&format!(
            "(()=>{{const before=JSON.stringify(window.bento.doc);try{{window.bento.loadDoc(JSON.stringify({{format:{},body:[]}}));return {{threw:false}}}}catch(e){{return {{threw:true,message:String(e.message),detail:String(e.detail??''),unchanged:JSON.stringify(window.bento.doc)===before}}}}}})()",
            json!(MARKUP)
        ))?;
        let message = r["message"].as_str().unwrap_or("").to_string();
        let detail = r["detail"].as_str().unwrap_or("").to_string();
        check(
            &mut results,
            r["threw"] == true
                && message == "bentoo/type: the document could not be read (format)"
                && !message.contains("onerror")
                && !message.contains("<img")
                && !message.contains("bold"),
            format!(
                "bento.loadDoc refuses with a fixed message carrying no file text ({})",
                json!(message)
            ),
        );
        check(
            &mut results,
            detail.contains("<img src=x onerror="),
            "and the detail is still there for a scripting caller, on its own property",
        );
        check(
            &mut results,
            r["unchanged"] == true,
            "and the open document is untouched",
        );
        page.command("Page.close", json!({}))?;
    }

    let _ = fs::remove_dir_all(&dir);
    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let total = results.len();
    if machine {
        println!(
            "{}",
            json!({"command":"test-type-cantopen-browser","passed":passed,"checks":total,"failures":total-passed})
        );
    }
    println!("\n{passed}/{total} checks passed");
    if passed != total {
        return Err(invalid(format!("{} checks failed", total - passed)));
    }
    Ok(())
}
