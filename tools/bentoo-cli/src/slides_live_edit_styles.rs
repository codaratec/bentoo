// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides live-edit styles rig.
//! Two tabs share one origin; a trusted edit in the sender is checked on the
//! receiver's renderer and stylesheet while all remote fetches are blocked.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path, thread, time::Duration};

const SOURCE: &str = "scripts/test-live-edit-styles-browser.mjs";
const PIN: &str = "110ed6db851ea753b48325cb407aef86b3ddba9b19449c64e537681381417543";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
const OPEN: &str = "<script type=\"application/bento+json\" id=\"bento-doc\">";
const CLOSE: &str = concat!("</scr", "ipt>");
const FONT: &str = "data:font/woff2;base64,d09GMgABAAAAAA";
const PNG: &str = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNkYAAAAAYAAjCB0C8AAAAASUVORK5CYII=";
const R: &str = "https://example.invalid/";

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
        return Err(invalid("slides live-edit styles original source changed; review its complete body before updating the pin"));
    }
    let shell = root.join(SHELL).canonicalize().map_err(|_| {
        invalid("slides packaged shell is missing; build it with bentoo build --app slides")
    })?;
    let _ =
        reqwest::Url::from_file_path(&shell).map_err(|_| invalid("invalid packaged shell path"))?;
    Ok(())
}

fn check(results: &mut Vec<(bool, String)>, condition: bool, message: impl Into<String>) {
    let message = message.into();
    println!("  {}    {}", if condition { "ok" } else { "FAIL" }, message);
    results.push((condition, message));
}

fn exceptions(page: &mut Page) -> Vec<String> {
    page.take_events()
        .into_iter()
        .filter(|event| event["method"] == "Runtime.exceptionThrown")
        .map(|event| event["params"]["exceptionDetails"].to_string())
        .collect()
}

fn replace_block(html: &str, block: &str) -> io::Result<String> {
    let at = html
        .find(OPEN)
        .ok_or_else(|| invalid("no #bento-doc in shell"))?
        + OPEN.len();
    let end = html[at..]
        .find(CLOSE)
        .ok_or_else(|| invalid("no closing bento-doc script tag"))?
        + at;
    Ok(format!("{}{}{}", &html[..at], block, &html[end..]))
}

fn rows() -> Vec<(&'static str, String, Value)> {
    vec![
        ("a colour background", "d.slides[0].background = '#eeeeee'".into(),
            json!({"bg": "rgb(238, 238, 238)"})),
        ("a gradient background", "d.slides[0].background = 'linear-gradient(90deg, #ff0000, #0000ff)'".into(),
            json!({"bgImage": "linear-gradient"})),
        ("a font with a plain weight", "d.fonts = [{ family: 'RowFace', asset: 'f1', weight: '700' }]".into(),
            json!({"face": "font-weight:700"})),
        ("a background that loads", format!("d.slides[0].background = 'url({}bg.png)'", R), json!({})),
        ("a font weight followed by another rule",
            format!("d.fonts = [{{ family: 'RowFace', asset: 'f1', weight: '900}}body{{background:url({}font.png)}}' }}]", R),
            json!({"noRule": true})),
        ("a picture fit followed by another declaration",
            format!("d.slides[0].elements[0].fit = 'cover;background:url({}fit.png)'", R), json!({})),
    ]
}

fn open(browser: &Browser, url: &str, html: &[u8]) -> io::Result<Page> {
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Page.bringToFront", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.set_mock_routes(vec![
        (
            url.into(),
            200,
            "text/html; charset=utf-8".into(),
            html.to_vec(),
        ),
        (R.into(), 200, "image/png".into(), Vec::new()),
    ])?;
    page.command("Page.navigate", json!({"url":url}))?;
    Ok(page)
}

pub fn handles(command: &str) -> bool {
    command == "test-live-edit-styles-browser"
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
    let shell_html = fs::read_to_string(root.join(SHELL))?;
    let browser = Browser::launch()?;
    let mut results = Vec::new();
    let mut errors = Vec::new();

    let mut n = 0usize;
    for (what, edit, want) in rows() {
        n += 1;
        let doc = json!({
            "format": "bento/slides", "version": 1, "title": "live",
            "docId": format!("rig-live-edit-{n}-{}", std::process::id()),
            "size": {"width": 1280, "height": 720},
            "theme": {"background": "#ffffff", "color": "#111111", "accent": "#ff9e8a", "fontFamily": "sans-serif"},
            "assets": {"f1": FONT},
            "slides": [{"id": "s1", "background": "#ffffff", "elements": [
                {"id": "i1", "type": "image", "x": 100, "y": 100, "w": 300, "h": 200,
                 "rotation": 0, "opacity": 1, "fit": "cover", "src": PNG}
            ]}]
        });
        let block = serde_json::to_string(&doc)?.replace('<', "\\u003c");
        let html = replace_block(&shell_html, &block)?;
        let url = format!("https://deck.test/row-{n}.html");

        let mut receiver = open(&browser, &url, html.as_bytes())?;
        receiver.wait("!!window.bento?.doc")?;
        thread::sleep(Duration::from_millis(2500));
        let mut sender = open(&browser, &url, html.as_bytes())?;
        sender.wait("!!window.bento?.doc")?;
        thread::sleep(Duration::from_millis(2500));
        sender.evaluate(&format!(
            "new Function('d', {})(window.bento.doc);window.bento.sync.flush();true",
            json!(edit)
        ))?;
        thread::sleep(Duration::from_millis(3000));

        let got = receiver.evaluate("(()=>{const s=document.querySelector('.ed-stage-scale .bento-slide');const cs=s?getComputedStyle(s):null;return {bg:cs?.backgroundColor,bgImage:cs?.backgroundImage??'',rule:document.getElementById('bento-fonts')?.textContent??'',arrived:JSON.stringify(window.bento.doc).length}})()")?;
        let fetched: Vec<String> = receiver
            .take_mock_log()
            .into_iter()
            .filter(|u| u.contains("example.invalid"))
            .collect();
        errors.extend(exceptions(&mut receiver));
        errors.extend(exceptions(&mut sender));
        receiver.command("Page.close", json!({}))?;
        sender.command("Page.close", json!({}))?;

        if let Some(bg) = want["bg"].as_str() {
            check(
                &mut results,
                got["bg"] == bg,
                format!(
                    "{what}: drawn on the receiving canvas (got \"{}\")",
                    got["bg"]
                ),
            );
        }
        if let Some(bg_image) = want["bgImage"].as_str() {
            let image = got["bgImage"].as_str().unwrap_or("");
            check(
                &mut results,
                image.contains(bg_image),
                format!(
                    "{what}: drawn on the receiving canvas (got \"{}\")",
                    &image[..image.len().min(40)]
                ),
            );
        }
        if let Some(face) = want["face"].as_str() {
            let compact = got["rule"]
                .as_str()
                .unwrap_or("")
                .replace(char::is_whitespace, "");
            check(
                &mut results,
                compact.contains(face),
                format!("{what}: the face is in the receiving tab's stylesheet"),
            );
        }
        if want["noRule"] == true {
            let compact = got["rule"]
                .as_str()
                .unwrap_or("")
                .replace(char::is_whitespace, "");
            check(
                &mut results,
                !compact.contains("body{"),
                format!("{what}: no rule beyond the face reaches the stylesheet"),
            );
        }
        let egress = fetched.join(",");
        check(
            &mut results,
            fetched.is_empty(),
            format!("{what}: the receiving tab fetched nothing ({egress})"),
        );
    }
    check(
        &mut results,
        errors.is_empty(),
        format!("no runtime errors ({})", errors.join(" | ")),
    );

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let total = results.len();
    if machine {
        println!(
            "{}",
            json!({"command":"test-live-edit-styles-browser","passed":passed,"checks":total,"failures":total-passed})
        );
    }
    println!("\n{passed}/{total} checks passed");
    if passed != total {
        return Err(invalid(format!("{} checks failed", total - passed)));
    }
    Ok(())
}
